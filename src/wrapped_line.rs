//! App-side wrapped-line type.
//!
//! Upstream GPUI 0.3.0 shapes text into WrappedLine values whose layout is
//! crate-private to GPUI, and offers uniform row heights only. Moeka's
//! editor needs per-row heights (tall inline math, headings, table cells),
//! layout swapping for atomic-placeholder measuring, and rewrapping at
//! narrower widths. This wrapper owns the layout Arc plus decoration runs
//! rebuilt from the shaping TextRuns, and reimplements the row geometry,
//! rewrap boundary computation, and wrapped painting on public GPUI APIs.
//!
//! The row-geometry and painting logic is adapted from GPUI's text system
//! (Apache-2.0, zed-industries/gpui) and from Moeka's former vendored fork
//! extensions, which were Moeka-authored.

use std::collections::HashSet;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use gpui::{
    Bounds, DecorationRun, LineLayout, Pixels, Point, Result, SharedString, Size,
    StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, WrapBoundary,
    WrappedLineLayout, point, px, size,
};
use smallvec::SmallVec;

/// A shaped, wrapped line with editable layout and per-row heights.
#[derive(Clone, Debug)]
pub(crate) struct WrappedLine {
    /// The layout (glyphs, wrap boundaries, wrap width). Replacing this Arc
    /// is how measuring passes swap in atomic-placeholder layouts.
    pub layout: Arc<WrappedLineLayout>,
    /// The text that was shaped for this line.
    pub text: SharedString,
    /// Decoration runs covering text, rebuilt from the shaping TextRuns.
    pub decoration_runs: Vec<DecorationRun>,
    row_heights: Vec<Pixels>,
}

impl Default for WrappedLine {
    fn default() -> Self {
        Self {
            layout: Arc::new(WrappedLineLayout::default()),
            text: SharedString::default(),
            decoration_runs: Vec::new(),
            row_heights: Vec::new(),
        }
    }
}

impl Deref for WrappedLine {
    type Target = WrappedLineLayout;

    fn deref(&self) -> &Self::Target {
        &self.layout
    }
}

impl DerefMut for WrappedLine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::get_mut(&mut self.layout).expect("wrapped line layout exclusively owned")
    }
}

impl WrappedLine {
    /// Build from an upstream WrappedLine plus the TextRuns it was shaped
    /// with (used to rebuild decoration runs GPUI keeps private).
    pub(crate) fn from_upstream(
        upstream: gpui::WrappedLine,
        runs: &[TextRun],
        byte_range: std::ops::Range<usize>,
    ) -> Self {
        let layout = Arc::new(WrappedLineLayout {
            unwrapped_layout: upstream.unwrapped_layout.clone(),
            wrap_boundaries: upstream.wrap_boundaries.clone(),
            wrap_width: upstream.wrap_width,
        });
        Self {
            layout,
            text: upstream.text.clone(),
            decoration_runs: decoration_runs_for(runs, byte_range),
            row_heights: Vec::new(),
        }
    }

    /// Pixel position for a byte index, honoring per-row heights.
    /// An index exactly at a wrap boundary belongs to the preceding row's end.
    pub(crate) fn position_for_index(
        &self,
        index: usize,
        line_height: Pixels,
    ) -> Option<Point<Pixels>> {
        let mut line_start_ix = 0;
        let line_end_indices = self
            .layout
            .wrap_boundaries
            .iter()
            .map(|wrap_boundary| {
                let run = &self.layout.unwrapped_layout.runs[wrap_boundary.run_ix];
                let glyph = &run.glyphs[wrap_boundary.glyph_ix];
                glyph.index
            })
            .chain([self.layout.len()])
            .enumerate();
        for (ix, line_end_ix) in line_end_indices {
            if index < line_start_ix {
                break;
            } else if index > line_end_ix {
                line_start_ix = line_end_ix;
                continue;
            } else {
                let line_start_x = self.layout.unwrapped_layout.x_for_index(line_start_ix);
                let x = self.layout.unwrapped_layout.x_for_index(index) - line_start_x;
                return Some(point(x, self.row_top(ix, line_height)));
            }
        }
        None
    }

    pub(crate) fn closest_index_for_position(
        &self,
        position: Point<Pixels>,
        line_height: Pixels,
    ) -> Result<usize, usize> {
        self.index_for_position_inner(position, line_height, true)
    }

    fn index_for_position_inner(
        &self,
        position: Point<Pixels>,
        line_height: Pixels,
        closest: bool,
    ) -> Result<usize, usize> {
        let wrapped_line_ix = self.row_for_y(position.y, line_height);

        let wrapped_line_start_index;
        let wrapped_line_start_x;
        if wrapped_line_ix > 0 {
            let Some(line_start_boundary) = self.layout.wrap_boundaries.get(wrapped_line_ix - 1)
            else {
                return Err(0);
            };
            let run = &self.layout.unwrapped_layout.runs[line_start_boundary.run_ix];
            let glyph = &run.glyphs[line_start_boundary.glyph_ix];
            wrapped_line_start_index = glyph.index;
            wrapped_line_start_x = glyph.position.x;
        } else {
            wrapped_line_start_index = 0;
            wrapped_line_start_x = Pixels::ZERO;
        };

        let wrapped_line_end_index;
        let wrapped_line_end_x;
        if wrapped_line_ix < self.layout.wrap_boundaries.len() {
            let next_wrap_boundary_ix = wrapped_line_ix;
            let next_wrap_boundary = self.layout.wrap_boundaries[next_wrap_boundary_ix];
            let run = &self.layout.unwrapped_layout.runs[next_wrap_boundary.run_ix];
            let glyph = &run.glyphs[next_wrap_boundary.glyph_ix];
            wrapped_line_end_index = glyph.index;
            wrapped_line_end_x = glyph.position.x;
        } else {
            wrapped_line_end_index = self.layout.unwrapped_layout.len;
            wrapped_line_end_x = self.layout.unwrapped_layout.width;
        };

        let mut position_in_unwrapped_line = position;
        position_in_unwrapped_line.x += wrapped_line_start_x;
        if position_in_unwrapped_line.x < wrapped_line_start_x {
            Err(wrapped_line_start_index)
        } else if position_in_unwrapped_line.x >= wrapped_line_end_x {
            Err(wrapped_line_end_index)
        } else if closest {
            Ok(self
                .layout
                .unwrapped_layout
                .closest_index_for_x(position_in_unwrapped_line.x))
        } else {
            Ok(self
                .layout
                .unwrapped_layout
                .index_for_x(position_in_unwrapped_line.x)
                .unwrap())
        }
    }
    fn valid_row_heights(&self) -> &[Pixels] {
        if self.row_heights.len() == self.layout.wrap_boundaries.len() + 1
            && self
                .row_heights
                .iter()
                .try_fold(Pixels::ZERO, |top, height| {
                    let bottom = top + *height;
                    (f32::from(*height).is_finite()
                        && *height > Pixels::ZERO
                        && f32::from(bottom).is_finite())
                    .then_some(bottom)
                })
                .is_some()
        {
            &self.row_heights
        } else {
            &[]
        }
    }

    /// The height of a soft-wrapped row, or fallback when no valid metadata exists.
    pub(crate) fn row_height(&self, row: usize, fallback: Pixels) -> Pixels {
        self.valid_row_heights()
            .get(row)
            .copied()
            .unwrap_or(fallback)
    }

    /// The top of a soft-wrapped row, relative to this layout's origin.
    pub(crate) fn row_top(&self, row: usize, fallback: Pixels) -> Pixels {
        let row = row.min(self.layout.wrap_boundaries.len() + 1);
        let row_heights = self.valid_row_heights();
        if row_heights.is_empty() {
            fallback * row
        } else {
            row_heights[..row]
                .iter()
                .copied()
                .fold(Pixels::ZERO, |top, height| top + height)
        }
    }

    /// The row containing y, relative to this layout's origin.
    pub(crate) fn row_for_y(&self, y: Pixels, fallback: Pixels) -> usize {
        if y <= Pixels::ZERO {
            return 0;
        }
        let row_count = self.layout.wrap_boundaries.len() + 1;
        let row_heights = self.valid_row_heights();
        if row_heights.is_empty() {
            if y >= fallback * row_count {
                return row_count;
            }
            let mut row = ((y / fallback) as usize).min(row_count - 1);
            if y < fallback * row {
                row = row.saturating_sub(1);
            } else if y >= fallback * (row + 1) {
                row += 1;
            }
            return row;
        }
        let mut bottom = Pixels::ZERO;
        for (row, height) in row_heights.iter().enumerate() {
            bottom += *height;
            if y < bottom {
                return row;
            }
        }
        row_count
    }

    /// The size of the whole wrapped text, using line_height as uniform fallback.
    pub(crate) fn size(&self, line_height: Pixels) -> Size<Pixels> {
        Size {
            width: self.width(),
            height: self.row_top(self.layout.wrap_boundaries.len() + 1, line_height),
        }
    }

    /// Set per-row heights. Empty uses the fallback height everywhere;
    /// invalid metadata (wrong count, non-positive) is cleared.
    /// Rewrapping clears these heights.
    pub(crate) fn set_row_heights(&mut self, row_heights: Vec<Pixels>) {
        self.row_heights = row_heights;
        if self.valid_row_heights().len() != self.row_heights.len() {
            self.row_heights.clear();
        }
    }

    /// Installed per-row heights (empty when unset or invalid).
    #[cfg(test)]
    pub(crate) fn row_heights(&self) -> &[Pixels] {
        &self.row_heights
    }

    /// Swap in a new layout, clearing per-row heights that belonged to the old one.
    pub(crate) fn replace_layout(&mut self, layout: Arc<WrappedLineLayout>) {
        self.layout = layout;
        self.row_heights.clear();
    }

    /// Recompute wrap boundaries for a new width from the existing glyphs,
    /// clearing per-row heights (same contract as the former vendored fork).
    pub(crate) fn rewrap(&mut self, wrap_width: Pixels) {
        let boundaries =
            compute_wrap_boundaries(&self.layout.unwrapped_layout, &self.text, wrap_width);
        self.layout = Arc::new(WrappedLineLayout {
            unwrapped_layout: self.layout.unwrapped_layout.clone(),
            wrap_boundaries: boundaries,
            wrap_width: Some(wrap_width),
        });
        self.row_heights.clear();
    }

    pub(crate) fn paint(
        &self,
        origin: Point<Pixels>,
        line_height: Pixels,
        align: TextAlign,
        bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Result<()> {
        self.paint_with_opacity(origin, line_height, align, bounds, 1.0, window, cx)
    }

    pub(crate) fn paint_with_opacity(
        &self,
        origin: Point<Pixels>,
        line_height: Pixels,
        align: TextAlign,
        bounds: Option<Bounds<Pixels>>,
        opacity: f32,
        window: &mut Window,
        _cx: &mut gpui::App,
    ) -> Result<()> {
        let align_width = match bounds {
            Some(bounds) => Some(bounds.size.width),
            None => self.layout.wrap_width,
        };
        paint_line(
            origin,
            &self.layout.unwrapped_layout,
            line_height,
            align,
            align_width,
            &self.decoration_runs,
            &self.layout.wrap_boundaries,
            opacity,
            window,
            &mut |_, origin, width, style, window| {
                let mut style = style.clone();
                if let Some(color) = &mut style.color {
                    color.a *= opacity;
                }
                window.paint_underline(origin, width, &style)
            },
        )
    }
}

/// Merge and clip TextRuns into DecorationRuns covering byte_range of the
/// text they were shaped from. Mirrors GPUI's own run merging.
pub(crate) fn decoration_runs_for(
    runs: &[TextRun],
    byte_range: std::ops::Range<usize>,
) -> Vec<DecorationRun> {
    let mut out: Vec<DecorationRun> = Vec::new();
    let mut run_start = 0usize;
    for run in runs {
        let run_end = run_start + run.len;
        let start = run_start.max(byte_range.start);
        let end = run_end.min(byte_range.end);
        if end > start {
            let len = (end - start) as u32;
            let merged = out.last_mut().is_some_and(|last: &mut DecorationRun| {
                if last.color == run.color
                    && last.underline == run.underline
                    && last.strikethrough == run.strikethrough
                    && last.background_color == run.background_color
                {
                    last.len += len;
                    true
                } else {
                    false
                }
            });
            if !merged {
                out.push(DecorationRun {
                    len,
                    color: run.color,
                    background_color: run.background_color,
                    underline: run.underline,
                    strikethrough: run.strikethrough,
                });
            }
        }
        run_start = run_end;
    }
    out
}

/// Shape text like TextSystem::shape_text, returning app-side WrappedLines
/// with decoration runs rebuilt from runs. Implemented for TextSystem so
/// call sites read like the upstream API.
pub(crate) trait ShapeWrappedExt {
    fn shape_wrapped(
        &self,
        text: SharedString,
        font_size: Pixels,
        runs: &[TextRun],
        wrap_width: Option<Pixels>,
        line_clamp: Option<usize>,
    ) -> Result<Vec<WrappedLine>>;
}

impl ShapeWrappedExt for gpui::WindowTextSystem {
    fn shape_wrapped(
        &self,
        text: SharedString,
        font_size: Pixels,
        runs: &[TextRun],
        wrap_width: Option<Pixels>,
        line_clamp: Option<usize>,
    ) -> Result<Vec<WrappedLine>> {
        let upstream = self.shape_text(text, font_size, runs, wrap_width, line_clamp)?;
        let mut offset = 0usize;
        let mut lines = Vec::with_capacity(upstream.len());
        for line in upstream {
            let range = offset..offset + line.text.len();
            offset = range.end + 1;
            lines.push(WrappedLine::from_upstream(line, runs, range));
        }
        Ok(lines)
    }
}

/// Port of GPUI's LineLayout::compute_wrap_boundaries (max_lines = None),
/// using icu_segmenter line-break opportunities exactly as upstream does.
fn compute_wrap_boundaries(
    layout: &LineLayout,
    text: &str,
    wrap_width: Pixels,
) -> SmallVec<[WrapBoundary; 1]> {
    let mut boundaries = SmallVec::new();
    let mut current_segment: Option<std::ops::Range<usize>> = None;
    let mut last_candidate_ix = None;
    let mut last_candidate_x = px(0.);
    let mut last_boundary = WrapBoundary {
        run_ix: 0,
        glyph_ix: 0,
    };
    let mut last_boundary_x = px(0.);

    let glyph_indices: HashSet<usize> = layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
        .collect();
    let break_indices: Vec<usize> =
        icu_segmenter::LineSegmenter::new_for_non_complex_scripts(Default::default())
            .segment_str(text)
            .filter(|index| glyph_indices.contains(index))
            .collect();

    let mut glyphs: Vec<(WrapBoundary, usize, Pixels)> = Vec::new();
    for (run_ix, run) in layout.runs.iter().enumerate() {
        for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
            if glyphs
                .last()
                .is_some_and(|(_, previous_index, _)| *previous_index == glyph.index)
            {
                continue;
            }
            glyphs.push((
                WrapBoundary { run_ix, glyph_ix },
                glyph.index,
                glyph.position.x,
            ));
        }
    }

    for (i, (boundary, index, x)) in glyphs.iter().copied().enumerate() {
        let byte = text.as_bytes()[index];
        if byte == b'\n' {
            continue;
        }

        if byte != b' '
            && current_segment
                .as_ref()
                .is_none_or(|segment| !segment.contains(&index))
        {
            let segment = break_indices.partition_point(|break_index| *break_index <= index);
            if current_segment.is_some() {
                last_candidate_ix = Some(boundary);
                last_candidate_x = x;
            }
            let start = segment
                .checked_sub(1)
                .and_then(|previous| break_indices.get(previous))
                .copied()
                .unwrap_or(0);
            let end = break_indices.get(segment).copied().unwrap_or(text.len());
            current_segment = Some(start..end);
        }

        let next_x = glyphs.get(i + 1).map_or(layout.width, |(_, _, x)| *x);
        let width = next_x - last_boundary_x;

        if width > wrap_width && boundary > last_boundary {
            if let Some(last_candidate_ix) = last_candidate_ix.take() {
                last_boundary = last_candidate_ix;
                last_boundary_x = last_candidate_x;
            } else {
                last_boundary = boundary;
                last_boundary_x = x;
            }
            boundaries.push(last_boundary);
        }
    }

    boundaries
}

fn aligned_origin_x(
    origin: Point<Pixels>,
    align_width: Pixels,
    last_glyph_x: Pixels,
    align: &TextAlign,
    layout: &LineLayout,
    wrap_boundary: Option<&&WrapBoundary>,
) -> Pixels {
    let end_of_line = if let Some(WrapBoundary { run_ix, glyph_ix }) = wrap_boundary {
        layout.runs[*run_ix].glyphs[*glyph_ix].position.x
    } else {
        layout.width
    };
    let line_width = end_of_line - last_glyph_x;
    match align {
        TextAlign::Left => origin.x,
        TextAlign::Center => (origin.x * 2.0 + align_width - line_width) / 2.0,
        TextAlign::Right => origin.x + align_width - line_width,
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_line(
    origin: Point<Pixels>,
    layout: &LineLayout,
    line_height: Pixels,
    align: TextAlign,
    align_width: Option<Pixels>,
    decoration_runs: &[DecorationRun],
    wrap_boundaries: &[WrapBoundary],
    opacity: f32,
    window: &mut Window,
    paint_underline: &mut dyn FnMut(
        std::ops::Range<usize>,
        Point<Pixels>,
        Pixels,
        &UnderlineStyle,
        &mut Window,
    ),
) -> Result<()> {
    window.paint_layer(|window| {
        let padding_top = (line_height - layout.ascent - layout.descent) / 2.;
        let baseline_offset = point(px(0.), padding_top + layout.ascent);
        let underline_y_offset =
            gpui::underline_y_offset(line_height, layout.ascent, layout.descent);
        let mut decoration_runs = decoration_runs.iter();
        let mut wraps = wrap_boundaries.iter().peekable();
        let mut run_end = 0;
        let mut color = gpui::black();
        let mut current_underline: Option<(Point<Pixels>, UnderlineStyle, std::ops::Range<usize>)> =
            None;
        let mut current_strikethrough: Option<(Point<Pixels>, StrikethroughStyle)> = None;
        let text_system = window.text_system().clone();
        let mut glyph_origin = point(
            aligned_origin_x(
                origin,
                align_width.unwrap_or(layout.width),
                px(0.0),
                &align,
                layout,
                wraps.peek(),
            ),
            origin.y,
        );
        let mut anchor_x = glyph_origin.x;
        let mut anchor_position = px(0.);
        let mut max_glyph_size = size(px(0.), px(0.));
        let mut first_glyph_x = origin.x;
        for (run_ix, run) in layout.runs.iter().enumerate() {
            max_glyph_size = text_system.bounding_box(run.font_id, layout.font_size).size;

            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                glyph_origin.x = anchor_x + (glyph.position.x - anchor_position);
                if glyph_ix == 0 && run_ix == 0 {
                    first_glyph_x = glyph_origin.x;
                }

                if wraps.peek() == Some(&&WrapBoundary { run_ix, glyph_ix }) {
                    wraps.next();
                    if let Some((underline_origin, underline_style, underline_range)) =
                        current_underline.as_mut()
                    {
                        if glyph_origin.x == underline_origin.x {
                            underline_origin.x -= max_glyph_size.width / 2.0;
                        };
                        paint_underline(
                            underline_range.clone(),
                            *underline_origin,
                            glyph_origin.x - underline_origin.x,
                            underline_style,
                            window,
                        );
                        if glyph.index < run_end {
                            underline_origin.x = origin.x;
                            underline_origin.y += line_height;
                        } else {
                            current_underline = None;
                        }
                    }
                    if let Some((strikethrough_origin, strikethrough_style)) =
                        current_strikethrough.as_mut()
                    {
                        if glyph_origin.x == strikethrough_origin.x {
                            strikethrough_origin.x -= max_glyph_size.width / 2.0;
                        };
                        window.paint_strikethrough(
                            *strikethrough_origin,
                            glyph_origin.x - strikethrough_origin.x,
                            strikethrough_style,
                        );
                        if glyph.index < run_end {
                            strikethrough_origin.x = origin.x;
                            strikethrough_origin.y += line_height;
                        } else {
                            current_strikethrough = None;
                        }
                    }

                    glyph_origin.x = aligned_origin_x(
                        origin,
                        align_width.unwrap_or(layout.width),
                        glyph.position.x,
                        &align,
                        layout,
                        wraps.peek(),
                    );
                    glyph_origin.y += line_height;
                    anchor_x = glyph_origin.x;
                    anchor_position = glyph.position.x;
                }

                let mut finished_underline: Option<(
                    Point<Pixels>,
                    UnderlineStyle,
                    std::ops::Range<usize>,
                )> = None;
                let mut finished_strikethrough: Option<(Point<Pixels>, StrikethroughStyle)> = None;
                if glyph.index >= run_end {
                    let mut style_run = decoration_runs.next();

                    while let Some(run) = style_run {
                        if glyph.index < run_end + (run.len as usize) {
                            break;
                        }
                        run_end += run.len as usize;
                        style_run = decoration_runs.next();
                    }

                    if let Some(style_run) = style_run {
                        let style_run_start = run_end;
                        if let Some((_, underline_style, underline_range)) = &mut current_underline
                        {
                            if style_run.underline.as_ref() != Some(underline_style) {
                                finished_underline = current_underline.take();
                            } else {
                                underline_range.end = style_run_start + style_run.len as usize;
                            }
                        }
                        if let Some(run_underline) = style_run.underline.as_ref() {
                            current_underline.get_or_insert((
                                point(glyph_origin.x, glyph_origin.y + underline_y_offset),
                                UnderlineStyle {
                                    color: Some(run_underline.color.unwrap_or(style_run.color)),
                                    thickness: run_underline.thickness,
                                    wavy: run_underline.wavy,
                                },
                                style_run_start..style_run_start + style_run.len as usize,
                            ));
                        }
                        if let Some((_, strikethrough_style)) = &mut current_strikethrough
                            && style_run.strikethrough.as_ref() != Some(strikethrough_style)
                        {
                            finished_strikethrough = current_strikethrough.take();
                        }
                        if let Some(run_strikethrough) = style_run.strikethrough.as_ref() {
                            current_strikethrough.get_or_insert((
                                point(
                                    glyph_origin.x,
                                    glyph_origin.y
                                        + (((layout.ascent * 0.5) + baseline_offset.y) * 0.5),
                                ),
                                StrikethroughStyle {
                                    color: Some(run_strikethrough.color.unwrap_or(style_run.color)),
                                    thickness: run_strikethrough.thickness,
                                },
                            ));
                        }

                        run_end += style_run.len as usize;
                        color = style_run.color;
                        color.a *= opacity;
                    } else {
                        run_end = layout.len;
                        finished_underline = current_underline.take();
                        finished_strikethrough = current_strikethrough.take();
                    }
                }

                if let Some((mut underline_origin, underline_style, underline_range)) =
                    finished_underline
                {
                    if underline_origin.x == glyph_origin.x {
                        underline_origin.x -= max_glyph_size.width / 2.0;
                    };
                    paint_underline(
                        underline_range,
                        underline_origin,
                        glyph_origin.x - underline_origin.x,
                        &underline_style,
                        window,
                    );
                }

                if let Some((mut strikethrough_origin, strikethrough_style)) =
                    finished_strikethrough
                {
                    if strikethrough_origin.x == glyph_origin.x {
                        strikethrough_origin.x -= max_glyph_size.width / 2.0;
                    };
                    window.paint_strikethrough(
                        strikethrough_origin,
                        glyph_origin.x - strikethrough_origin.x,
                        &strikethrough_style,
                    );
                }

                let max_glyph_bounds = Bounds {
                    origin: glyph_origin,
                    size: max_glyph_size,
                };

                let content_mask = window.content_mask();
                if max_glyph_bounds.intersects(&content_mask.bounds) {
                    let vertical_offset = point(px(0.0), glyph.position.y);
                    if glyph.is_emoji {
                        window.paint_emoji(
                            glyph_origin + baseline_offset + vertical_offset,
                            run.font_id,
                            glyph.id,
                            layout.font_size,
                        )?;
                    } else {
                        window.paint_glyph(
                            glyph_origin + baseline_offset + vertical_offset,
                            run.font_id,
                            glyph.id,
                            layout.font_size,
                            color,
                        )?;
                    }
                }
            }
        }

        let mut last_line_end_x = first_glyph_x + layout.width;
        if let Some(boundary) = wrap_boundaries.last() {
            let run = &layout.runs[boundary.run_ix];
            let glyph = &run.glyphs[boundary.glyph_ix];
            last_line_end_x -= glyph.position.x;
        }

        if let Some((mut underline_start, underline_style, underline_range)) =
            current_underline.take()
        {
            if last_line_end_x == underline_start.x {
                underline_start.x -= max_glyph_size.width / 2.0
            };
            paint_underline(
                underline_range,
                underline_start,
                last_line_end_x - underline_start.x,
                &underline_style,
                window,
            );
        }

        if let Some((mut strikethrough_start, strikethrough_style)) = current_strikethrough.take() {
            if last_line_end_x == strikethrough_start.x {
                strikethrough_start.x -= max_glyph_size.width / 2.0
            };
            window.paint_strikethrough(
                strikethrough_start,
                last_line_end_x - strikethrough_start.x,
                &strikethrough_style,
            );
        }

        Ok(())
    })
}
