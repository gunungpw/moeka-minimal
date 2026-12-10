// Code-block geometry, prepaint line records, and the line-drag ghost,
// split out of element.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

pub(super) struct CodeBlockGroupBounds {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) width: f32,
    pub(super) bottom: f32,
}

pub(super) fn code_block_text_viewport_geometry(
    background_left: f32,
    background_width: f32,
    left_inset: f32,
    right_padding: f32,
) -> (f32, f32, f32) {
    let left = background_left + left_inset;
    let right = (background_left + background_width - right_padding).max(left + 1.0);
    (left, (right - left).max(1.0), right)
}

pub(super) fn code_block_text_clip_right(
    background_right: f32,
    content_right: f32,
    word_wrap: bool,
) -> f32 {
    if word_wrap {
        background_right
    } else {
        content_right
    }
}

#[cfg(test)]
#[test]
fn code_block_text_viewport_keeps_right_padding_with_or_without_line_numbers() {
    let (_, width_without_numbers, right_without_numbers) =
        code_block_text_viewport_geometry(100.0, 500.0, 20.0, 20.0);
    let (_, width_with_numbers, right_with_numbers) =
        code_block_text_viewport_geometry(100.0, 500.0, 52.0, 20.0);

    assert_eq!(right_without_numbers, 580.0);
    assert_eq!(right_with_numbers, 580.0);
    assert_eq!(width_without_numbers, 460.0);
    assert_eq!(width_with_numbers, 428.0);
    assert_eq!(
        helpers::code_block_soft_wrap_width(width_without_numbers, 8.0),
        452.0
    );
    assert_eq!(
        helpers::code_block_soft_wrap_width(width_with_numbers, 8.0),
        420.0
    );
    assert_eq!(code_block_text_clip_right(600.0, 580.0, true), 600.0);
    assert_eq!(code_block_text_clip_right(600.0, 580.0, false), 580.0);
}

pub(super) fn non_markdown_horizontal_max_offset(
    unwrapped_width: f32,
    viewport_width: f32,
    right_padding: f32,
    caret_width: f32,
) -> f32 {
    (unwrapped_width + right_padding + caret_width - viewport_width).max(0.0)
}

#[cfg(test)]
#[test]
fn code_block_horizontal_thumb_aligns_with_background_edges() {
    let (left, width, travel) = code_block_horizontal_thumb_geometry(20.0, 200.0, 300.0, 0.0, 36.0);
    assert_eq!(left, 20.0);
    assert_eq!(width, 80.0);
    assert_eq!(travel, 120.0);

    let (left, width, _) = code_block_horizontal_thumb_geometry(20.0, 200.0, 300.0, 300.0, 36.0);
    assert_eq!(left + width, 220.0);

    let margin = 3.0;
    let background_left = 20.0;
    let background_width = 200.0;
    let track_left = background_left + margin;
    let track_width = background_width - margin * 2.0;
    let (left, _, _) =
        code_block_horizontal_thumb_geometry(track_left, track_width, 300.0, 0.0, 36.0);
    assert_eq!(left, background_left + margin);
    let (left, width, _) =
        code_block_horizontal_thumb_geometry(track_left, track_width, 300.0, 300.0, 36.0);
    assert_eq!(left + width, background_left + background_width - margin);
}

#[cfg(test)]
#[test]
fn non_markdown_horizontal_extent_keeps_right_padding_and_caret_visible() {
    assert_eq!(
        non_markdown_horizontal_max_offset(500.0, 320.0, 20.0, 2.0),
        202.0
    );
    assert_eq!(
        non_markdown_horizontal_max_offset(200.0, 320.0, 20.0, 2.0),
        0.0
    );
    // Source retains Markdown quote/list insets within the global text clip.
    let content_inset = 48.0;
    let width = 500.0;
    let max_offset = non_markdown_horizontal_max_offset(content_inset + width, 320.0, 20.0, 2.0);
    assert_eq!(max_offset, 250.0);
    assert_eq!(content_inset + width - max_offset + 20.0 + 2.0, 320.0);
}

#[derive(Clone)]
pub(super) struct PrepaintLine {
    pub(super) wrapped: WrappedLine,
    /// Baseline-adjusted paint origin, never used for caret/IME/hit geometry.
    pub(super) origin: Point<Pixels>,
    pub(super) line_height: Pixels,
    pub(super) clip_bounds: Option<Bounds<Pixels>>,
    /// Per-visual-line shaped segments for indented painting.
    pub(super) segments: Option<Vec<(WrappedLine, Point<Pixels>)>>,
    /// True if this line is a table row rendered via per-cell block mode.
    pub(super) is_table_block: bool,
}

pub(crate) struct LineDragGhost {
    pub(crate) bounds: Bounds<Pixels>,
    lines: Vec<PrepaintLine>,
    wrapped: Vec<(WrappedLine, Point<Pixels>, Pixels)>,
    shaped: Vec<(ShapedLine, Point<Pixels>, Pixels)>,
    backgrounds: Vec<PaintQuad>,
    foregrounds: Vec<PaintQuad>,
    svgs: Vec<(Bounds<Pixels>, &'static str, Hsla)>,
    images: Vec<(
        Bounds<Pixels>,
        Arc<RenderImage>,
        Pixels,
        Option<Bounds<Pixels>>,
    )>,
    rules: Vec<(f32, f32, f32, bool)>,
    rule_color: Hsla,
}

impl LineDragGhost {
    pub(super) fn capture(
        state: &EditorPrepaintState,
        bounds: Bounds<Pixels>,
        rule_color: Hsla,
    ) -> Self {
        let intersects =
            |other: Bounds<Pixels>| other.bottom() > bounds.top() && other.top() < bounds.bottom();
        let contains_y =
            |origin: Point<Pixels>| origin.y >= bounds.top() && origin.y < bounds.bottom();
        Self {
            bounds,
            lines: state
                .lines
                .iter()
                .filter(|line| !line.is_table_block && contains_y(line.origin))
                .cloned()
                .collect(),
            wrapped: state
                .table_cell_texts
                .iter()
                .chain(&state.unordered_list_markers)
                .filter(|(_, origin, _)| contains_y(*origin))
                .cloned()
                .collect(),
            shaped: state
                .gutter_labels
                .iter()
                .chain(&state.inline_overlays)
                .filter(|(_, origin, _)| contains_y(*origin) && origin.x >= bounds.left())
                .cloned()
                .collect(),
            backgrounds: state
                .quote_block_bgs
                .iter()
                .chain(&state.code_block_bgs)
                .chain(&state.table_bgs)
                .chain(&state.gutter_quads)
                .chain(&state.indent_guide_quads)
                .filter(|quad| intersects(quad.bounds))
                .cloned()
                .collect(),
            foregrounds: state
                .table_borders
                .iter()
                .chain(&state.image_borders)
                .chain(&state.link_underlines)
                .filter(|quad| intersects(quad.bounds))
                .cloned()
                .collect(),
            svgs: state
                .gutter_svgs
                .iter()
                .chain(&state.inline_svgs)
                .filter(|(rect, _, _)| intersects(*rect))
                .cloned()
                .collect(),
            images: state
                .image_previews
                .iter()
                .filter(|(rect, _, _, _)| intersects(*rect))
                .cloned()
                .collect(),
            rules: state
                .hr_lines
                .iter()
                .filter(|(y, _, _, _)| px(*y) >= bounds.top() && px(*y) < bounds.bottom())
                .cloned()
                .collect(),
            rule_color,
        }
    }

    pub(crate) fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let offset = origin - self.bounds.origin;
        let translate = |mut bounds: Bounds<Pixels>| {
            bounds.origin += offset;
            bounds
        };
        window.with_content_mask(
            Some(ContentMask {
                bounds: Bounds::new(origin, self.bounds.size),
            }),
            |window| {
                for quad in &self.backgrounds {
                    let mut quad = quad.clone();
                    quad.bounds = translate(quad.bounds);
                    window.paint_quad(quad);
                }
                for (rect, path, color) in &self.svgs {
                    window
                        .paint_svg(
                            translate(*rect),
                            (*path).into(),
                            None,
                            TransformationMatrix::default(),
                            *color,
                            cx,
                        )
                        .ok();
                }
                for (shaped, position, height) in &self.shaped {
                    shaped
                        .paint(
                            *position + offset,
                            *height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        )
                        .ok();
                }
                for (wrapped, position, height) in &self.wrapped {
                    wrapped
                        .paint(
                            *position + offset,
                            *height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        )
                        .ok();
                }
                for line in &self.lines {
                    let mask = line.clip_bounds.map(|bounds| ContentMask {
                        bounds: translate(bounds),
                    });
                    window.with_content_mask(mask, |window| {
                        if let Some(segments) = &line.segments {
                            for (wrapped, position) in segments {
                                wrapped
                                    .paint(
                                        *position + offset,
                                        line.line_height,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    )
                                    .ok();
                            }
                        } else {
                            line.wrapped
                                .paint(
                                    line.origin + offset,
                                    line.line_height,
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                )
                                .ok();
                        }
                    });
                }
                for (rect, image, radius, clip) in &self.images {
                    window.with_content_mask(
                        clip.map(|bounds| ContentMask {
                            bounds: translate(bounds),
                        }),
                        |window| {
                            window
                                .paint_image(
                                    translate(*rect),
                                    translate(*rect),
                                    Corners::all(*radius),
                                    image.clone(),
                                    0,
                                    false,
                                )
                                .ok();
                        },
                    );
                }
                for quad in &self.foregrounds {
                    let mut quad = quad.clone();
                    quad.bounds = translate(quad.bounds);
                    window.paint_quad(quad);
                }
                for (y, left, width, dashed) in &self.rules {
                    let mut x = *left;
                    while x < left + width {
                        let length = if *dashed {
                            6.0_f32.min(left + width - x)
                        } else {
                            *width
                        };
                        window.paint_quad(fill(
                            Bounds::new(point(px(x), px(*y)) + offset, size(px(length), px(1.0))),
                            self.rule_color,
                        ));
                        x += if *dashed { 10.0 } else { *width };
                    }
                }
            },
        );
    }
}
