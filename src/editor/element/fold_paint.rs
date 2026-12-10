// Front-matter/fold gutter helpers, callout icons, and device-pixel
// painting primitives, split out of element.rs (Phase 2 file-size
// reduction; behaviour unchanged).
use super::*;

/// Shared by prepaint and the uncached hit-test/IME shaping path. Reserve the
/// column on continuation rows too; source indentation stays inside the text.
pub(crate) fn front_matter_content_geometry(
    is_front_matter_line: bool,
    content_left: f32,
    wrap_width: f32,
    column_width: f32,
) -> (f32, f32) {
    FrontMatterControl::content_geometry(
        is_front_matter_line,
        content_left,
        wrap_width,
        column_width,
    )
}

pub(super) fn front_matter_fold_hit_bounds(
    left: f32,
    content_left: f32,
    top: f32,
    height: f32,
    viewport: Bounds<Pixels>,
) -> Bounds<Pixels> {
    Bounds::new(
        point(px(left), px(top)),
        size(px((content_left - left).max(0.0)), px(height)),
    )
    .intersect(&viewport)
}

pub(super) fn markdown_fold_hit_bounds(
    icon_left: f32,
    left_padding: f32,
    hit_padding: f32,
    content_left: f32,
    top: f32,
    height: f32,
) -> Bounds<Pixels> {
    let left = icon_left - left_padding - hit_padding;
    let right = content_left - hit_padding;
    Bounds::new(
        point(px(left), px(top)),
        size(px((right - left).max(0.0)), px(height)),
    )
}

#[cfg(test)]
#[test]
pub(super) fn front_matter_column_preserves_right_edge_and_source_indent_at_every_zoom() {
    for scale in [0.75, 1.0, 1.5, 2.0] {
        let (left, width) = front_matter_content_geometry(true, 100.0, 400.0, 24.0 * scale);
        assert_eq!(left + width, 500.0);
        assert_eq!(left, 100.0 + 24.0 * scale);
        // Nested keys keep their source indent after the fixed icon column.
        let source_indent = 12.0 * scale;
        assert_eq!((left + source_indent) - left, source_indent);
        assert_eq!(
            front_matter_content_geometry(false, 100.0, 400.0, 24.0 * scale),
            (100.0, 400.0),
        );
    }
    assert_eq!(
        front_matter_content_geometry(true, 0.0, 10.0, 24.0),
        (24.0, 1.0)
    );
}

#[cfg(test)]
#[test]
pub(super) fn front_matter_delimiters_and_summary_use_left_edge_and_fold_hits_stay_in_gutter() {
    let decorations = crate::markdown::parse_decorations("---\ntitle: '中'\n---\nBody");
    for scale in [0.75, 1.0, 1.5, 2.0] {
        for line in [0, 2] {
            let table = decorations[line].table_info.as_ref().unwrap();
            assert_eq!(
                front_matter_content_geometry(
                    table.is_front_matter && !table.is_separator,
                    100.0,
                    400.0,
                    24.0 * scale
                ),
                (100.0, 400.0)
            );
        }
        let viewport = Bounds::new(point(px(85.0), px(50.0)), size(px(400.0), px(200.0)));
        let hit = front_matter_fold_hit_bounds(80.0, 100.0, 45.0, 25.0, viewport);
        assert_eq!(hit.left(), viewport.left());
        assert_eq!(hit.top(), viewport.top());
        assert_eq!(hit.right(), px(100.0));
        assert!(hit.contains(&point(px(95.0), px(60.0))));
        assert!(!hit.contains(&point(px(101.0), px(60.0))));
    }
}

#[cfg(test)]
#[test]
pub(super) fn markdown_fold_hit_bounds_stop_before_the_heading_hash() {
    let content_left = 100.0;
    let icon_left = 78.0;
    let hit = markdown_fold_hit_bounds(icon_left, 0.0, 3.0, content_left, 20.0, 24.0);
    assert_eq!(hit.left(), px(icon_left - 3.0));
    assert_eq!(hit.right(), px(content_left - 3.0));
    assert!(!hit.contains(&point(px(content_left), px(32.0))));
    // The former offset-expanded area extended 7px into the first source byte.
    assert!(icon_left + 16.0 + 3.0 + 10.0 > content_left);
    let with_left_padding = markdown_fold_hit_bounds(78.0, 2.0, 3.0, 100.0, 20.0, 24.0);
    assert_eq!(with_left_padding.left(), px(73.0));
    assert_eq!(with_left_padding.right(), px(97.0));
}

pub(super) fn table_group_expands_neighboring_rows(
    table: &TableLineInfo,
    cursor_line: usize,
) -> bool {
    !table.is_front_matter && (table.table_start_line..table.table_end_line).contains(&cursor_line)
}

pub(super) fn line_format_trigger_left(
    content_left: f32,
    format_size: f32,
    fold_size: Option<f32>,
    icon_gap: f32,
    content_gap: f32,
) -> f32 {
    content_left - content_gap - format_size - fold_size.map_or(0.0, |size| size + icon_gap)
}

pub(super) fn markdown_fold_opacity(
    fold_hovered: bool,
    row_hovered: bool,
    row_opacity: f32,
    persistent_opacity: f32,
    hover_opacity: f32,
) -> f32 {
    if fold_hovered {
        hover_opacity
    } else if row_hovered {
        row_opacity
    } else {
        persistent_opacity
    }
}

#[cfg(test)]
#[test]
pub(super) fn front_matter_fold_buttons_are_hidden_until_row_or_button_hover() {
    assert_eq!(markdown_fold_opacity(false, false, 0.34, 0.0, 0.9), 0.0);
    assert_eq!(markdown_fold_opacity(false, true, 0.34, 0.0, 0.9), 0.34);
    assert_eq!(
        markdown_fold_opacity(true, false, 0.34, 0.0, 0.9),
        selection_toolbar::FORMAT_TRIGGER_HOVER_OPACITY
    );
    // Other folded Markdown blocks retain their existing persistent affordance.
    assert_eq!(markdown_fold_opacity(false, false, 0.34, 0.5, 0.9), 0.5);
}

pub(super) fn animated_fold_color(
    editor: &EditorView,
    line: usize,
    markdown: bool,
    folded: bool,
    resting_opacity: f32,
    row_hovered: bool,
    icon_hovered: bool,
    window: &mut Window,
) -> Hsla {
    let hover_duration = editor
        .styles
        .ui
        .spec
        .motion_duration(editor.styles.ui.spec.hover_motion_duration);
    let hover_easing = editor.styles.ui.spec.easing;
    let row = crate::ui::motion::hover_progress_id(
        ("fold-row", line),
        row_hovered,
        hover_duration,
        hover_easing,
        window,
    );
    let icon = crate::ui::motion::hover_progress_id(
        ("fold-icon", line),
        icon_hovered,
        hover_duration,
        hover_easing,
        window,
    );
    let styles = &editor.styles.self_drawn;
    let row_opacity = if markdown {
        editor.format_trigger_opacity
    } else if folded {
        resting_opacity
    } else {
        styles.gutter_fold_hover_opacity * editor.gutter_fold_reveal.max(0.0)
    };
    let icon_opacity = if markdown {
        styles.format_trigger_hover_opacity
    } else {
        row_opacity
    };
    let alpha = resting_opacity + (row_opacity - resting_opacity) * row;
    let normal = if folded {
        styles.colors.gutter_fold_folded_color
    } else {
        styles.colors.gutter_fold_hover_color
    };
    let hovered = if markdown {
        editor.styles.format_toolbar.format_toolbar_icon_color
    } else {
        normal
    };
    let mut color = crate::ui::motion::interpolate_color(normal, hovered, row);
    color.a = alpha + (icon_opacity - alpha) * icon;
    color
}

pub(super) fn gutter_fold_row_hovered(
    gutter_hovered: bool,
    pointer_y: Pixels,
    top: f32,
    height: f32,
) -> bool {
    gutter_hovered && (top..top + height).contains(&f32::from(pointer_y))
}

pub(crate) fn gutter_fold_hover_x_contains(
    pointer_x: Pixels,
    column_left: f32,
    column_width: f32,
    hit_padding: f32,
) -> bool {
    let pointer_x = f32::from(pointer_x);
    (column_left - hit_padding..=column_left + column_width + hit_padding).contains(&pointer_x)
}

#[cfg(test)]
#[test]
pub(super) fn gutter_hover_reveals_only_the_current_row() {
    for (top, height, expected) in [
        (100.0, 20.0, false),
        (120.0, 80.0, true),
        (200.0, 20.0, false),
    ] {
        assert_eq!(
            gutter_fold_row_hovered(true, px(150.0), top, height),
            expected
        );
    }
    assert!(!gutter_fold_row_hovered(false, px(150.0), 120.0, 80.0));
    assert!(!gutter_fold_row_hovered(true, px(200.0), 120.0, 80.0));
    assert!(gutter_fold_row_hovered(true, px(200.0), 200.0, 20.0));
}

#[cfg(test)]
#[test]
pub(super) fn gutter_fold_hover_stays_inside_icon_column_and_hit_padding() {
    let left = 50.0;
    let width = 32.0;
    let padding = 3.0;
    for x in [47.0, 50.0, 66.0, 82.0, 85.0] {
        assert!(gutter_fold_hover_x_contains(px(x), left, width, padding));
    }
    for x in [46.9, 85.1, 87.0] {
        assert!(!gutter_fold_hover_x_contains(px(x), left, width, padding));
    }
    // Code-gutter layouts place the first source character after this gap.
    assert!(!gutter_fold_hover_x_contains(
        px(87.0),
        left,
        width,
        padding
    ));
    // Markdown layouts start source text at 40px while the icon column ends at 32px.
    assert!(!gutter_fold_hover_x_contains(px(40.0), 0.0, 32.0, padding));
}

pub(super) fn callout_icon_path(kind: CalloutKind) -> &'static str {
    match kind {
        CalloutKind::Note => FMT_CALLOUT_NOTE_SVG,
        CalloutKind::Tip => FMT_CALLOUT_TIP_SVG,
        CalloutKind::Important => FMT_CALLOUT_IMPORTANT_SVG,
        CalloutKind::Warning => FMT_CALLOUT_WARNING_SVG,
        CalloutKind::Caution => FMT_CALLOUT_CAUTION_SVG,
    }
}

pub(super) fn callout_icon_placeholder_len(display_text: &str) -> usize {
    display_text
        .char_indices()
        .find_map(|(index, character)| (!character.is_whitespace()).then_some(index))
        .unwrap_or(display_text.len())
}

pub(super) fn callout_icon_size(
    available_width: f32,
    font_size: f32,
    line_height: f32,
    size_factor: f32,
    min_size: f32,
    max_line_height_factor: f32,
) -> f32 {
    let desired_size = (font_size * size_factor).max(min_size);
    let line_height_limit = (line_height * max_line_height_factor).max(min_size);
    desired_size
        .min(line_height_limit)
        .min(available_width.max(0.0))
}

pub(super) fn uses_table_cell_selection(
    block_type: &BlockType,
    decoration: &crate::markdown::LineDecoration,
) -> bool {
    matches!(block_type, BlockType::Table)
        && decoration
            .table_info
            .as_ref()
            .is_some_and(|table_info| !table_info.is_front_matter)
}

#[cfg(test)]
#[test]
pub(super) fn callout_icon_placeholder_excludes_default_title() {
    let placeholder = "\u{2003}\u{2003}\u{2003}\u{2003}";
    assert_eq!(callout_icon_placeholder_len(placeholder), placeholder.len());
    assert_eq!(
        callout_icon_placeholder_len(&format!("{placeholder}WARNING")),
        placeholder.len()
    );
}

#[cfg(test)]
#[test]
pub(super) fn callout_icon_minimum_size_overrides_line_height_limit() {
    assert_eq!(
        callout_icon_size(60.0, 15.0, 22.5, 2.175, 28.0, 1.5),
        32.625
    );
}

#[cfg(test)]
#[test]
pub(super) fn markdown_tables_use_only_cell_selection_rendering() {
    let decorations = crate::markdown::parse_decorations("| A | B |\n| --- | --- |\n| 1 | 2 |");
    assert!(uses_table_cell_selection(
        &BlockType::Table,
        &decorations[0],
    ));

    let front_matter = crate::markdown::parse_decorations("---\ntitle: Moeka\n---");
    assert!(!uses_table_cell_selection(
        &BlockType::Table,
        &front_matter[1],
    ));

    let decorations = crate::markdown::parse_decorations(
        "| 功能 | 快捷键 |\n| --- | --- |\n| 加粗 | `Command / Ctrl + B` |",
    );
    assert!(uses_table_cell_selection(
        &BlockType::Table,
        &decorations[2],
    ));
    let row = decorations[2].table_info.as_ref().unwrap();
    let cell = helpers::table_cell_decoration(&decorations[2], &row.cells[1], &row.cell_ranges[1]);
    assert!(
        cell.inline_spans
            .iter()
            .any(|span| span.kind == crate::markdown::InlineKind::InlineCode)
    );
}

pub(super) fn snap_to_device_pixel(value: f32, window: &Window) -> f32 {
    let scale_factor = window.scale_factor().max(1.0);
    (value * scale_factor).round() / scale_factor
}

pub(super) fn snap_pixel_width(value: f32, window: &Window) -> f32 {
    if value <= 0.0 {
        0.0
    } else {
        snap_to_device_pixel(value, window).max(1.0)
    }
}

pub(super) fn snap_bounds_to_device_pixels(
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    window: &Window,
) -> Bounds<Pixels> {
    let right = snap_to_device_pixel(left + width, window);
    let bottom = snap_to_device_pixel(top + height, window);
    let left = snap_to_device_pixel(left, window);
    let top = snap_to_device_pixel(top, window);
    Bounds::new(
        point(px(left), px(top)),
        size(px((right - left).max(0.0)), px((bottom - top).max(0.0))),
    )
}

pub(super) fn paint_quads_with_optional_mask(
    quads: &mut Vec<PaintQuad>,
    mask: Option<Bounds<Pixels>>,
    window: &mut Window,
) {
    if let Some(bounds) = mask {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for quad in quads.drain(..) {
                window.paint_quad(quad);
            }
        });
    } else {
        for quad in quads.drain(..) {
            window.paint_quad(quad);
        }
    }
}
