// Per-line paint helpers: bounds insets, checkbox/bullet markers, and
// inline highlight/code backgrounds, split out of element.rs (Phase 2
// file-size reduction; behaviour unchanged).
use super::*;

/// Text viewport clipping is horizontal within the editor's vertical viewport.
/// A row-height mask would cut off tall fallback glyphs after baseline alignment.
/// Selection/background masks remain tied to their original logical row boxes.
pub(super) fn horizontal_text_clip_bounds(
    mut clip_bounds: Bounds<Pixels>,
    viewport_bounds: Bounds<Pixels>,
) -> Bounds<Pixels> {
    clip_bounds.origin.y = viewport_bounds.origin.y;
    clip_bounds.size.height = viewport_bounds.size.height;
    clip_bounds
}

#[cfg(test)]
#[test]
fn text_clip_preserves_horizontal_scroll_limits_without_clipping_to_a_row() {
    let row_clip = Bounds::new(point(px(40.0), px(100.0)), size(px(200.0), px(20.0)));
    let viewport = Bounds::new(point(px(10.0), px(30.0)), size(px(400.0), px(300.0)));
    assert_eq!(
        horizontal_text_clip_bounds(row_clip, viewport),
        Bounds::new(point(px(40.0), px(30.0)), size(px(200.0), px(300.0))),
    );
}

pub(super) fn inset_bounds_vertically(bounds: Bounds<Pixels>, inset: Pixels) -> Bounds<Pixels> {
    let inset = f32::from(inset).max(0.0);
    if inset <= 0.0 {
        return bounds;
    }

    let height = f32::from(bounds.size.height);
    let inset = inset.min(height / 2.0);
    Bounds::new(
        point(bounds.origin.x, px(f32::from(bounds.origin.y) + inset)),
        size(bounds.size.width, px((height - inset * 2.0).max(0.0))),
    )
}

pub(super) fn pad_bounds_horizontally(bounds: Bounds<Pixels>, padding: Pixels) -> Bounds<Pixels> {
    let padding = f32::from(padding).max(0.0);
    if padding <= 0.0 {
        return bounds;
    }

    Bounds::new(
        point(px(f32::from(bounds.origin.x) - padding), bounds.origin.y),
        size(
            px(f32::from(bounds.size.width) + padding * 2.0),
            bounds.size.height,
        ),
    )
}

pub(super) fn cursor_aligned_vertical_inset(editor: &EditorView, line_height: f32) -> Pixels {
    let cursor_height = line_height * editor.styles.cursor.cursor_height_factor.clamp(0.1, 1.0);
    px(((line_height - cursor_height) / 2.0).max(0.0))
}

pub(super) fn push_cursor_aligned_highlight_quads(
    quads: &mut Vec<PaintQuad>,
    editor: &EditorView,
    display_text: &str,
    runs: &[TextRun],
    wrapped: &WrappedLine,
    disp_start: usize,
    disp_end: usize,
    content_x: f32,
    text_line_top: f32,
    line_height: f32,
    font_size: f32,
    indent_px: f32,
    leading_padding_px: f32,
    color: Hsla,
    letter_spacing: f32,
    window: &mut Window,
) {
    for bounds in helpers::build_highlight_bounds(
        display_text,
        runs,
        wrapped,
        disp_start,
        disp_end,
        content_x,
        text_line_top,
        line_height,
        font_size,
        indent_px,
        leading_padding_px,
        letter_spacing,
        window,
    ) {
        let vertical_inset = cursor_aligned_vertical_inset(editor, f32::from(bounds.size.height));
        quads.push(fill(inset_bounds_vertically(bounds, vertical_inset), color));
    }
}

pub(super) fn push_link_underline(bounds: Bounds<Pixels>, color: Hsla, quads: &mut Vec<PaintQuad>) {
    quads.push(fill(
        Bounds::new(
            point(bounds.left(), bounds.bottom() - px(2.0)),
            size(bounds.size.width, px(1.5)),
        ),
        color,
    ));
}

pub(super) fn raw_offset_to_display_offset(
    buffer_to_display: &[usize],
    raw_offset: usize,
) -> usize {
    buffer_to_display
        .get(raw_offset)
        .copied()
        .or_else(|| buffer_to_display.last().copied())
        .unwrap_or(0)
}

pub(super) fn push_task_checkbox_paint(
    editor: &EditorView,
    block_type: &BlockType,
    prefix_collapsed: bool,
    display_text: &str,
    wrapped: &WrappedLine,
    font_size: f32,
    line_height: f32,
    content_x: f32,
    text_line_top: f32,
    line_top: f32,
    total_line_height: f32,
    collapsed_task_prefix_display_columns: usize,
    mapped_prefix_bytes: Option<usize>,
    checkbox_text_gap_px: f32,
    hit_line_idx: Option<usize>,
    window: &mut Window,
    gutter_quads: &mut Vec<PaintQuad>,
    gutter_svgs: &mut Vec<(Bounds<Pixels>, &'static str, Hsla)>,
    checkbox_hit_areas: &mut Vec<(Bounds<Pixels>, usize)>,
) {
    if !prefix_collapsed {
        return;
    }
    let BlockType::TaskList(checked) = block_type else {
        return;
    };

    let checkbox_styles = &editor.styles.checkbox;
    let checkbox_size = font_size * checkbox_styles.checkbox_size_factor;
    let prefix_bytes = mapped_prefix_bytes
        .unwrap_or_else(|| {
            helpers::compute_display_prefix_bytes(
                display_text,
                block_type,
                prefix_collapsed,
                collapsed_task_prefix_display_columns,
            )
        })
        .min(display_text.len());
    let text_start_x = wrapped
        .position_for_index(prefix_bytes, px(line_height))
        .map(|pos| f32::from(pos.x))
        .unwrap_or(0.0);
    let checkbox_x = content_x + text_start_x - checkbox_text_gap_px - checkbox_size;
    let first_row_height = f32::from(wrapped.row_height(0, px(line_height)));
    let checkbox_y = text_line_top + (first_row_height - checkbox_size) / 2.0;
    let checkbox_bounds = Bounds::new(
        point(px(checkbox_x), px(checkbox_y)),
        size(px(checkbox_size), px(checkbox_size)),
    );
    let hit = hit_line_idx
        .filter(|_| !editor.active_tab_is_read_only())
        .map(|line_idx| {
            let hit_padding = editor.scaled(checkbox_styles.checkbox_hit_padding_px);
            (
                Bounds::new(
                    point(px(checkbox_x - hit_padding), px(line_top)),
                    size(px(checkbox_size + hit_padding * 2.0), px(total_line_height)),
                ),
                line_idx,
            )
        });
    push_checkbox_visuals(
        editor,
        *checked,
        checkbox_bounds,
        hit,
        window,
        gutter_quads,
        gutter_svgs,
    );
    if let Some((hit_bounds, line_idx)) = hit {
        checkbox_hit_areas.push((hit_bounds, line_idx));
    }
}

pub(super) fn checkbox_is_hovered(
    hit: Option<(Bounds<Pixels>, usize)>,
    hovered_bounds: Option<Bounds<Pixels>>,
    hovered_line: Option<usize>,
) -> bool {
    hit.is_some_and(|(bounds, line)| hovered_line == Some(line) && hovered_bounds == Some(bounds))
}

#[cfg(test)]
#[test]
fn checkbox_hover_identifies_individual_cells_and_rejects_read_only_hits() {
    let first = Bounds::new(point(px(10.0), px(20.0)), size(px(16.0), px(20.0)));
    let second = Bounds::new(point(px(80.0), px(20.0)), size(px(16.0), px(20.0)));
    assert!(checkbox_is_hovered(Some((first, 4)), Some(first), Some(4)));
    assert!(!checkbox_is_hovered(
        Some((second, 4)),
        Some(first),
        Some(4)
    ));
    assert!(!checkbox_is_hovered(Some((first, 5)), Some(first), Some(4)));
    assert!(!checkbox_is_hovered(None, Some(first), Some(4)));
    assert!(!checkbox_is_hovered(Some((first, 4)), None, None));
}

pub(super) fn push_checkbox_visuals(
    editor: &EditorView,
    checked: bool,
    checkbox_bounds: Bounds<Pixels>,
    hit: Option<(Bounds<Pixels>, usize)>,
    window: &mut Window,
    gutter_quads: &mut Vec<PaintQuad>,
    gutter_svgs: &mut Vec<(Bounds<Pixels>, &'static str, Hsla)>,
) {
    let checkbox_styles = &editor.styles.checkbox;
    let checkbox_size = f32::from(checkbox_bounds.size.width);
    let checkbox_x = f32::from(checkbox_bounds.origin.x);
    let checkbox_y = f32::from(checkbox_bounds.origin.y);
    let corner_radius = px(editor.scaled(checkbox_styles.checkbox_radius_px));
    let hovered = checkbox_is_hovered(
        hit,
        editor.hovering_checkbox_bounds,
        editor.hovering_checkbox_line,
    );
    let hover = crate::ui::motion::hover_progress(
        "checkbox",
        checkbox_bounds,
        hovered,
        editor
            .styles
            .ui
            .spec
            .motion_duration(editor.styles.ui.spec.hover_motion_duration),
        editor.styles.ui.spec.easing,
        window,
    );
    let checkbox_opacity = checkbox_styles.checkbox_default_opacity
        + (checkbox_styles.checkbox_hover_opacity - checkbox_styles.checkbox_default_opacity)
            * hover;

    if hover > 0.0 {
        let padding = px(editor.scaled(checkbox_styles.checkbox_hit_padding_px));
        let background = Bounds::new(
            checkbox_bounds.origin - point(padding, padding),
            checkbox_bounds.size + size(padding * 2.0, padding * 2.0),
        );
        gutter_quads.push(quad(
            background,
            Corners::all(corner_radius + padding),
            crate::ui::motion::interpolate_color(
                gpui::transparent_black(),
                checkbox_styles.checkbox_hover_bg,
                hover,
            ),
            px(0.0),
            gpui::transparent_black(),
            BorderStyle::default(),
        ));
    }

    if checked {
        let mut checkbox_bg = checkbox_styles.checkbox_checked_bg;
        checkbox_bg.a *= checkbox_opacity;
        gutter_quads.push(quad(
            checkbox_bounds,
            Corners::all(corner_radius),
            checkbox_bg,
            px(0.0),
            gpui::transparent_black(),
            BorderStyle::default(),
        ));
        let icon_size = checkbox_size * checkbox_styles.checkbox_check_icon_scale;
        let icon_offset = (checkbox_size - icon_size) / 2.0;
        let mut icon_color = checkbox_styles.checkbox_check_icon_color;
        icon_color.a *= checkbox_opacity;
        gutter_svgs.push((
            Bounds::new(
                point(px(checkbox_x + icon_offset), px(checkbox_y + icon_offset)),
                size(px(icon_size), px(icon_size)),
            ),
            CHECK_SVG_PATH,
            icon_color,
        ));
    } else {
        let mut border_color = checkbox_styles.checkbox_border_color;
        border_color.a *= checkbox_opacity;
        gutter_quads.push(quad(
            checkbox_bounds,
            Corners::all(corner_radius),
            gpui::transparent_black(),
            px(editor.scaled(checkbox_styles.checkbox_border_width_px)),
            border_color,
            BorderStyle::default(),
        ));
    }
}

pub(super) fn push_unordered_list_marker_paint(
    editor: &EditorView,
    line_content: &str,
    block_type: &BlockType,
    prefix_collapsed: bool,
    wrapped: &WrappedLine,
    buffer_to_display: &[usize],
    font_size: f32,
    line_height: f32,
    content_x: f32,
    base_content_x: f32,
    text_line_top: f32,
    monospace_font: &Font,
    window: &mut Window,
    unordered_list_markers: &mut Vec<(WrappedLine, Point<Pixels>, Pixels)>,
) {
    if *block_type != BlockType::UnorderedList || !prefix_collapsed {
        return;
    }

    let marker_text = editor
        .unordered_list_display_marker_for_line(line_content)
        .trim_end()
        .to_string();
    if marker_text.is_empty() {
        return;
    }

    let marker_font_size = font_size
        + editor.scaled(
            editor
                .styles
                .editor
                .editor_unordered_list_marker_font_size_offset_px,
        );
    let mut marker_run = TextRun {
        len: marker_text.len(),
        font: monospace_font.clone(),
        color: editor.styles.editor.editor_list_marker_text_color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    marker_run.font.weight = editor.styles.editor.editor_list_marker_font_weight;
    if let Ok(mut marker_wrapped_lines) = window.text_system().shape_wrapped(
        marker_text.into(),
        px(marker_font_size),
        &[marker_run],
        None,
        None,
    ) && let Some(marker_wrapped) = marker_wrapped_lines.pop()
    {
        // The `>` prefix of a quoted list is concealed, so the marker's source
        // column is not its display column; map through the display index.
        let marker_display_index = raw_offset_to_display_offset(
            buffer_to_display,
            helpers::list_marker_indent(line_content),
        );
        let marker_anchor_x = if marker_display_index == 0 {
            base_content_x
        } else {
            content_x
                + f32::from(
                    wrapped
                        .position_for_index(marker_display_index, px(line_height))
                        .unwrap_or_default()
                        .x,
                )
        };
        let marker_offset = editor.scaled(
            editor
                .styles
                .editor
                .editor_unordered_list_marker_font_size_offset_px,
        );
        // Align the visible glyph, not its advance cell. Keep the hidden
        // prefix unchanged so child markers still align with their parent's text.
        let marker_ink_left = marker_wrapped
            .unwrapped_layout
            .runs
            .iter()
            .flat_map(|run| {
                run.glyphs
                    .iter()
                    .filter_map(|glyph| {
                        let character = marker_wrapped.text.get(glyph.index..)?.chars().next()?;
                        let bounds = window
                            .text_system()
                            .typographic_bounds(run.font_id, px(marker_font_size), character)
                            .ok()?;
                        Some(f32::from(glyph.position.x + bounds.origin.x))
                    })
                    .collect::<Vec<_>>()
            })
            .reduce(f32::min)
            .unwrap_or(0.0);
        let marker_x =
            super::text_layout::unordered_list_marker_origin_x(marker_anchor_x, marker_ink_left);
        let marker_line_height = f32::from(wrapped.row_height(0, px(line_height)))
            + editor.scaled(
                editor
                    .styles
                    .editor
                    .editor_unordered_list_marker_line_height_offset_px,
            );
        unordered_list_markers.push((
            marker_wrapped,
            point(px(marker_x), px(text_line_top - marker_offset * 0.35)),
            px(marker_line_height),
        ));
    }
}

pub(super) fn push_inline_highlight_quads(
    quads: &mut Vec<PaintQuad>,
    spans: &[Range<usize>],
    display_text: &str,
    line_content_len: usize,
    buffer_to_display: &[usize],
    runs: &[TextRun],
    wrapped: &WrappedLine,
    content_x: f32,
    text_line_top: f32,
    line_height: f32,
    font_size: f32,
    indent_px: f32,
    fill_color: Hsla,
    border_color: Hsla,
    border_width_px: f32,
    horizontal_padding: Pixels,
    radius: Pixels,
    vertical_inset: Pixels,
    letter_spacing: f32,
    window: &mut Window,
) {
    if spans.is_empty() {
        return;
    }

    for span in spans {
        let start = span.start.min(line_content_len);
        let end = span.end.min(line_content_len);
        if start >= end {
            continue;
        }

        let disp_start = helpers::buffer_to_display_offset(buffer_to_display, start);
        let disp_end = helpers::buffer_to_display_offset(buffer_to_display, end);
        for bounds in helpers::build_highlight_bounds(
            display_text,
            runs,
            wrapped,
            disp_start,
            disp_end,
            content_x,
            text_line_top,
            line_height,
            font_size,
            indent_px,
            0.0,
            letter_spacing,
            window,
        ) {
            let bounds = pad_bounds_horizontally(bounds, horizontal_padding);
            let bounds = inset_bounds_vertically(bounds, vertical_inset);
            quads.push(quad(
                bounds,
                Corners::all(radius),
                fill_color,
                px(0.0),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));
            quads.push(quad(
                bounds,
                Corners::all(radius),
                gpui::transparent_black(),
                px(border_width_px),
                border_color,
                BorderStyle::default(),
            ));
        }
    }
}

pub(super) fn quote_block_colors(editor: &EditorView, kind: Option<CalloutKind>) -> (Hsla, Hsla) {
    let styles = &editor.styles.quote_block;
    match kind {
        Some(CalloutKind::Note) => (
            styles.quote_block_note_bg,
            styles.quote_block_note_border_color,
        ),
        Some(CalloutKind::Tip) => (
            styles.quote_block_tip_bg,
            styles.quote_block_tip_border_color,
        ),
        Some(CalloutKind::Important) => (
            styles.quote_block_important_bg,
            styles.quote_block_important_border_color,
        ),
        Some(CalloutKind::Warning) => (
            styles.quote_block_warning_bg,
            styles.quote_block_warning_border_color,
        ),
        Some(CalloutKind::Caution) => (
            styles.quote_block_caution_bg,
            styles.quote_block_caution_border_color,
        ),
        None => (styles.quote_block_bg, styles.quote_block_border_color),
    }
}

pub(super) fn push_inline_code_background_quads(
    quads: &mut Vec<PaintQuad>,
    decoration: &crate::markdown::LineDecoration,
    display_text: &str,
    line_content_len: usize,
    buffer_to_display: &[usize],
    runs: &[TextRun],
    wrapped: &WrappedLine,
    content_x: f32,
    text_line_top: f32,
    line_height: f32,
    font_size: f32,
    indent_px: f32,
    fill_color: Hsla,
    horizontal_padding: Pixels,
    radius: Pixels,
    vertical_inset: Pixels,
    letter_spacing: f32,
    window: &mut Window,
) {
    for range in decoration
        .inline_spans
        .iter()
        .filter(|span| span.kind == crate::markdown::InlineKind::InlineCode)
        .map(|span| &span.range)
    {
        let start = range.start.min(line_content_len);
        let end = range.end.min(line_content_len);
        if start >= end {
            continue;
        }

        let disp_start = helpers::buffer_to_display_offset(buffer_to_display, start);
        let disp_end = helpers::buffer_to_display_offset(buffer_to_display, end);
        for bounds in helpers::build_highlight_bounds(
            display_text,
            runs,
            wrapped,
            disp_start,
            disp_end,
            content_x,
            text_line_top,
            line_height,
            font_size,
            indent_px,
            0.0,
            letter_spacing,
            window,
        ) {
            let bounds = pad_bounds_horizontally(bounds, horizontal_padding);
            let bounds = inset_bounds_vertically(bounds, vertical_inset);
            quads.push(quad(
                bounds,
                Corners::all(radius),
                fill_color,
                px(0.0),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));
        }
    }
}
