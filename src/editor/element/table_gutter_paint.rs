// Precise table layout, wrap-boundary positions, gutter line-number
// labels, and indent guides, split out of element.rs (Phase 2 file-size
// reduction; behaviour unchanged).
use super::*;

pub(super) fn build_precise_table_layout(
    window: &mut Window,
    buffer: &Buffer,
    decorations: &[LineDecoration],
    image_cache: &HashMap<String, Option<Arc<RenderImage>>>,
    table_start: usize,
    table_end: usize,
    text_width: f32,
    cell_padding_x: f32,
    cell_padding_y: f32,
    base_char_width: f32,
    line_height: f32,
    _body_space_width: f32,
    task_prefix_columns: usize,
    task_source_indent_step_chars: usize,
    body_font: &Font,
    body_cjk_font: &Font,
    monospace_font: &Font,
    heading_font: &Font,
    heading_cjk_font: &Font,
    italic_font: &Font,
    italic_cjk_font: &Font,
    font_size: f32,
    letter_spacing: f32,
    superscript_scale_factor: f32,
    subscript_scale_factor: f32,
    theme: &Theme,
    list_marker_text_color: Hsla,
    list_marker_font_weight: FontWeight,
    heading_marker_text_color: Hsla,
    syntax_focus: &helpers::TableCellSyntaxFocus,
) -> helpers::TableLayout {
    let mut layout = helpers::compute_table_layout(
        buffer,
        decorations,
        table_start,
        table_end,
        text_width,
        cell_padding_x,
        cell_padding_y,
        base_char_width,
        line_height,
    );
    let cell_padding_x = layout.cell_padding_x;
    let prepare_cell = |content: &str,
                        decoration: &LineDecoration,
                        active_ranges: &[Range<usize>],
                        is_header: bool| {
        let (folded, d2b, b2d, collapsed) = helpers::build_display_text(
            content,
            decoration,
            active_ranges,
            false,
            None,
            0,
            task_prefix_columns,
            task_prefix_columns,
            task_source_indent_step_chars,
            0,
            superscript_scale_factor,
            subscript_scale_factor,
            superscript_scale_factor,
        );
        let range =
            helpers::table_cell_display_range(&folded, content, decoration, &b2d, active_ranges);
        let display = folded[range.clone()].to_string();
        let d2b = d2b[range.clone()].to_vec();
        let b2d = b2d
            .iter()
            .map(|index| index.saturating_sub(range.start).min(range.len()))
            .collect::<Vec<_>>();
        let mut runs = helpers::build_text_runs_for_display(
            &display,
            content,
            &d2b,
            decoration,
            active_ranges,
            false,
            collapsed,
            body_font,
            body_cjk_font,
            monospace_font,
            heading_font,
            heading_cjk_font,
            italic_font,
            italic_cjk_font,
            0,
            font_size,
            theme,
            theme.link,
            FontWeight::BOLD,
            list_marker_text_color,
            list_marker_font_weight,
            heading_marker_text_color,
            None,
            false,
        );
        if is_header {
            for run in &mut runs {
                run.font.weight = FontWeight::BOLD;
            }
        }
        (display, d2b, b2d, collapsed, runs)
    };

    // Measure the rendered hard lines, not Markdown source length. Use the
    // inactive presentation so revealing link/math syntax never resizes columns.
    let mut desired_widths = vec![base_char_width; layout.col_count];
    let mut cell_sources = Vec::with_capacity(layout.visual_row_count);
    for (vi, cells) in layout.cells.iter_mut().enumerate() {
        let source_line = layout.visual_row_to_line[vi];
        let row_decoration = &decorations[source_line];
        let mut sources = Vec::with_capacity(cells.len());
        for cell in cells {
            let Some(info) = row_decoration.table_info.as_ref() else {
                continue;
            };
            let (content, range) = super::table_cell_render::content_with_range(
                info,
                buffer.line_content(source_line),
                cell.col,
            );
            cell.cell_range = range;
            let decoration =
                helpers::table_cell_decoration(row_decoration, &content, &cell.cell_range);
            let (display, _, b2d, _, runs) =
                prepare_cell(&content, &decoration, &[], layout.is_header[vi]);
            if let Ok(mut lines) = window.text_system().shape_wrapped(
                if display.is_empty() {
                    " ".into()
                } else {
                    display.clone().into()
                },
                px(font_size),
                &runs,
                None,
                None,
            ) {
                for ((line, range), fragment) in lines
                    .iter_mut()
                    .zip(helpers::hard_line_byte_ranges(&display))
                    .zip(&decoration.table_cell_fragments)
                {
                    helpers::apply_letter_spacing(line, letter_spacing);
                    let measured_end = super::table_cell_render::intrinsic_line_end(
                        &content, fragment, &b2d, &range,
                    );
                    let width = f32::from(line.unwrapped_layout.x_for_index(measured_end)).ceil();
                    desired_widths[cell.col] = desired_widths[cell.col].max(width);
                }
            }
            sources.push((content, decoration));
        }
        cell_sources.push(sources);
    }
    let total_padding = cell_padding_x * 2.0 * layout.col_count as f32;
    let available_content = (text_width - total_padding).max(layout.col_count as f32);
    let column_widths = super::table_column_widths::allocate(
        &desired_widths,
        available_content,
        base_char_width.max(1.0),
    );
    for cells in &mut layout.cells {
        let mut x = 0.0;
        for cell in cells {
            cell.x = x;
            cell.width = column_widths[cell.col] + cell_padding_x * 2.0;
            x += cell.width;
        }
    }
    layout.total_width = column_widths.iter().sum::<f32>() + total_padding;

    let mut row_heights = vec![line_height + cell_padding_y * 2.0; layout.visual_row_count];
    for vi in 0..layout.visual_row_count {
        let Some(source_line) = layout.visual_row_to_line.get(vi).copied() else {
            continue;
        };
        let line_start_offset = buffer.line_start(source_line);
        let mut row_height = line_height + cell_padding_y * 2.0;

        if let Some(row_cells) = layout.cells.get_mut(vi) {
            for cell_layout in row_cells.iter_mut() {
                let Some((cell_content, cell_decoration)) = cell_sources[vi].get(cell_layout.col)
                else {
                    continue;
                };
                let mut cell_active_ranges = helpers::table_cell_active_ranges(
                    line_start_offset,
                    &cell_layout.cell_range,
                    syntax_focus,
                    cell_decoration,
                );
                let inner_width = (cell_layout.width - cell_padding_x * 2.0).max(1.0);
                if let Ok(prepared) = super::table_cell_render::prepare_cell(
                    window,
                    cell_content,
                    cell_decoration,
                    &mut cell_active_ranges,
                    inner_width,
                    font_size,
                    letter_spacing,
                    line_height,
                    image_cache,
                    |active| {
                        prepare_cell(
                            cell_content,
                            cell_decoration,
                            active,
                            layout.is_header.get(vi).copied().unwrap_or(false)
                                && !layout.is_front_matter,
                        )
                    },
                ) {
                    let (display, d2b, b2d, prefix_collapsed, _) = prepared.display;
                    cell_layout.display_text = display;
                    cell_layout.prefix_collapsed = prefix_collapsed;
                    cell_layout.display_to_buffer = d2b;
                    cell_layout.buffer_to_display = b2d;
                    let cell_text_height = prepared
                        .lines
                        .iter()
                        .map(|line| f32::from(line.size(px(line_height)).height))
                        .sum::<f32>();
                    row_height = row_height.max(cell_text_height + cell_padding_y * 2.0);
                }
            }
        }

        row_heights[vi] = row_height;
    }

    let mut current_y = 0.0_f32;
    for (vi, row) in layout.cells.iter_mut().enumerate() {
        let row_height = row_heights
            .get(vi)
            .copied()
            .unwrap_or(line_height + cell_padding_y * 2.0);
        for cell in row.iter_mut() {
            cell.y = current_y;
            cell.height = row_height;
        }
        current_y += row_height;
    }
    layout.row_heights = row_heights;
    layout.total_height = current_y;
    layout
}

pub(super) fn folded_heading_dot_bounds(
    origin: Point<Pixels>,
    row_height: f32,
    indicator_size: f32,
) -> [Bounds<Pixels>; 3] {
    let dot_size = indicator_size.max(0.0) / 5.0;
    std::array::from_fn(|index| {
        Bounds::new(
            point(
                origin.x + px(index as f32 * dot_size * 2.0),
                origin.y + px((row_height - dot_size) * 0.5),
            ),
            size(px(dot_size), px(dot_size)),
        )
    })
}

#[cfg(test)]
#[test]
fn folded_heading_dots_follow_the_final_visual_row_and_scaled_size() {
    let dots = folded_heading_dot_bounds(point(px(120.0), px(84.0)), 30.0, 15.0);
    assert_eq!(dots[0].origin, point(px(120.0), px(97.5)));
    assert_eq!(dots[1].origin.x, px(126.0));
    assert_eq!(dots[2].right(), px(135.0));
    assert_eq!(dots[0].size, size(px(3.0), px(3.0)));
}

pub(super) fn compute_wrap_boundary_upstream_xs(
    window: &mut Window,
    wrapped: &WrappedLine,
    display_text: &str,
    runs: &[TextRun],
    font_size: f32,
    line_height: f32,
    letter_spacing: f32,
) -> HashMap<usize, f32> {
    let mut upstream_xs = HashMap::new();
    let mut segment_start = 0;

    for boundary in helpers::wrap_boundary_byte_indices(wrapped, display_text) {
        let segment_text = &display_text[segment_start..boundary];
        if segment_text.contains('\u{a0}') {
            upstream_xs.insert(
                boundary,
                f32::from(
                    wrapped.unwrapped_layout.x_for_index(boundary)
                        - wrapped.unwrapped_layout.x_for_index(segment_start),
                ),
            );
            segment_start = boundary;
            continue;
        }
        let segment_runs = helpers::extract_runs_for_range(runs, segment_start, boundary);
        let segment_shared: SharedString = if segment_text.is_empty() {
            " ".into()
        } else {
            segment_text.to_string().into()
        };

        if let Ok(segment_lines) = window.text_system().shape_wrapped(
            segment_shared,
            px(font_size),
            &segment_runs,
            None,
            None,
        ) && let Some(mut segment_wrapped) = segment_lines.into_iter().next()
        {
            if letter_spacing != 0.0 {
                helpers::apply_letter_spacing(&mut segment_wrapped, letter_spacing);
            }
            let segment_end_x = segment_wrapped
                .position_for_index(segment_text.len(), px(line_height))
                .map(|pos| f32::from(pos.x))
                .unwrap_or(0.0);
            upstream_xs.insert(boundary, segment_end_x);
        }

        segment_start = boundary;
    }

    upstream_xs
}

pub(super) fn upstream_wrap_boundary_position(
    wrapped: &WrappedLine,
    display_text: &str,
    disp_col: usize,
    upstream_xs: &HashMap<usize, f32>,
    line_height: f32,
) -> Option<Point<Pixels>> {
    let upstream_x = *upstream_xs.get(&disp_col)?;
    let previous_boundary = display_text[..disp_col]
        .char_indices()
        .next_back()
        .map(|(index, _)| index)
        .unwrap_or(0);
    let previous_pos = wrapped.position_for_index(previous_boundary, px(line_height))?;
    Some(point(px(upstream_x), previous_pos.y))
}

pub(crate) fn downstream_wrap_boundary_position(
    wrapped: &WrappedLine,
    display_text: &str,
    disp_col: usize,
    line_height: f32,
) -> Option<Point<Pixels>> {
    let downstream_visual_idx = helpers::wrap_boundary_byte_indices(wrapped, display_text)
        .iter()
        .position(|boundary| *boundary == disp_col)?
        + 1;
    Some(point(
        px(0.0),
        wrapped.row_top(downstream_visual_idx, px(line_height)),
    ))
}

pub(super) fn push_gutter_line_number_label(
    gutter_labels: &mut Vec<(ShapedLine, Point<Pixels>, Pixels)>,
    window: &mut Window,
    line_number: usize,
    is_active: bool,
    font: &Font,
    font_size: f32,
    gutter_right_x: f32,
    text_line_top: f32,
    line_height: f32,
    vertical_offset: f32,
    right_gap: f32,
    text_color: Hsla,
    active_text_color: Hsla,
) {
    let line_number = line_number.to_string();
    let line_number_run = TextRun {
        len: line_number.len(),
        font: font.clone(),
        color: if is_active {
            active_text_color
        } else {
            text_color
        },
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        line_number.into(),
        px(font_size),
        &[line_number_run],
        None,
    );
    let label_x = gutter_right_x - right_gap - f32::from(shaped.width);
    let label_y = (text_line_top - vertical_offset).round();
    gutter_labels.push((shaped, point(px(label_x), px(label_y)), px(line_height)));
}

pub(super) fn push_code_block_line_number_label(
    gutter_labels: &mut Vec<(ShapedLine, Point<Pixels>, Pixels)>,
    window: &mut Window,
    line_number: usize,
    is_active: bool,
    font: &Font,
    font_size: f32,
    left_x: f32,
    text_line_top: f32,
    line_height: f32,
    vertical_offset: f32,
    text_color: Hsla,
    active_text_color: Hsla,
) {
    let line_number = line_number.to_string();
    let line_number_run = TextRun {
        len: line_number.len(),
        font: font.clone(),
        color: if is_active {
            active_text_color
        } else {
            text_color
        },
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        line_number.into(),
        px(font_size),
        &[line_number_run],
        None,
    );
    let label_y = (text_line_top - vertical_offset).round();
    gutter_labels.push((shaped, point(px(left_x), px(label_y)), px(line_height)));
}

fn leading_indent_columns(line: &str) -> usize {
    let mut columns = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => columns += 1,
            '\t' => columns += 4 - (columns % 4),
            _ => break,
        }
    }
    columns
}

pub(crate) fn detect_indent_guide_step(buffer: &crate::buffer::Buffer, line_count: usize) -> usize {
    detect_indent_guide_step_in_range(buffer, 0, line_count)
}

pub(super) fn detect_indent_guide_step_in_range(
    buffer: &crate::buffer::Buffer,
    start_line: usize,
    end_line: usize,
) -> usize {
    let mut previous_indent = None;
    let mut detected_step = usize::MAX;

    for line_idx in start_line..end_line.min(buffer.line_count()) {
        let line = buffer.line_content(line_idx);
        if line.trim().is_empty() {
            continue;
        }

        let indent = leading_indent_columns(line);
        if let Some(previous) = previous_indent
            && indent > previous
        {
            detected_step = detected_step.min(indent - previous);
        }
        previous_indent = Some(indent);
    }

    if detected_step == usize::MAX {
        4
    } else {
        detected_step.clamp(1, 8)
    }
}

pub(super) fn push_indent_guide_quads(
    quads: &mut Vec<PaintQuad>,
    line_content: &str,
    content_x: f32,
    line_top: f32,
    total_line_height: f32,
    char_width: f32,
    indent_step_columns: usize,
    guide_width: f32,
    dash_len: f32,
    gap_len: f32,
    guide_color: Hsla,
) {
    if indent_step_columns == 0 || line_content.trim().is_empty() {
        return;
    }

    let indent_columns = leading_indent_columns(line_content);
    let guide_count = indent_columns / indent_step_columns;
    if guide_count == 0 {
        return;
    }

    let level_width = indent_step_columns as f32 * char_width;
    if gap_len <= 0.0 {
        for level in 0..guide_count {
            let guide_x = content_x + level as f32 * level_width;
            quads.push(fill(
                Bounds::new(
                    point(px(guide_x), px(line_top)),
                    size(px(guide_width), px(total_line_height.max(0.0))),
                ),
                guide_color,
            ));
        }
        return;
    }

    let segment_step = (dash_len + gap_len).max(1.0);
    for level in 0..guide_count {
        let guide_x = content_x + level as f32 * level_width;
        let mut y = line_top;
        let line_bottom = line_top + total_line_height;
        while y < line_bottom {
            let height = dash_len.min(line_bottom - y);
            quads.push(fill(
                Bounds::new(point(px(guide_x), px(y)), size(px(guide_width), px(height))),
                guide_color,
            ));
            y += segment_step;
        }
    }
}
