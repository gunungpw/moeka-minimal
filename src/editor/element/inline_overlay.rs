// Inline text overlays and hovered-link range computation, split out of
// element.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

pub(super) fn inline_overlay_prefers_latin_font(ch: char) -> bool {
    matches!(
        ch,
        '\u{0000}'..='\u{024F}'
            | '\u{1E00}'..='\u{1EFF}'
            | '\u{2000}'..='\u{206F}'
            | '\u{20A0}'..='\u{20CF}'
    )
}

pub(super) fn inline_overlay_runs(
    text: &str,
    latin_font: &Font,
    cjk_font: &Font,
    color: Hsla,
) -> Vec<TextRun> {
    text.chars()
        .map(|ch| TextRun {
            len: ch.len_utf8(),
            font: if inline_overlay_prefers_latin_font(ch) {
                latin_font.clone()
            } else {
                cjk_font.clone()
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(super) enum InlineOverlayVerticalAlign {
    Top(f32),
    Bottom(f32),
    Offset(f32),
}

pub(super) fn push_inline_text_overlay(
    overlays: &mut Vec<(ShapedLine, Point<Pixels>, Pixels)>,
    window: &mut Window,
    wrapped: &WrappedLine,
    overlay_text: &str,
    visible_range: Range<usize>,
    latin_font: &Font,
    cjk_font: &Font,
    color: Hsla,
    font_size: f32,
    scale: f32,
    vertical_align: InlineOverlayVerticalAlign,
    anchor_right: bool,
    content_x: f32,
    text_line_top: f32,
    indent_px: f32,
    line_height: f32,
) -> Option<Bounds<Pixels>> {
    if visible_range.start >= visible_range.end || overlay_text.is_empty() {
        return None;
    }

    let Some(mut pos_start) = wrapped.position_for_index(visible_range.start, px(line_height))
    else {
        return None;
    };
    if let Some(next) = wrapped.position_for_index(visible_range.start + 1, px(line_height))
        && next.y != pos_start.y
    {
        pos_start = point(
            next.x
                - (wrapped
                    .unwrapped_layout
                    .x_for_index(visible_range.start + 1)
                    - wrapped.unwrapped_layout.x_for_index(visible_range.start)),
            next.y,
        );
    }
    let Some(pos_end) = wrapped.position_for_index(visible_range.end, px(line_height)) else {
        return None;
    };
    if pos_start.y != pos_end.y {
        return None;
    }

    let overlay_runs = inline_overlay_runs(overlay_text, latin_font, cjk_font, color);
    let overlay_font_size = (font_size * scale).max(8.0);
    let shaped = window.text_system().shape_line(
        SharedString::from(overlay_text.to_string()),
        px(overlay_font_size),
        &overlay_runs,
        None,
    );
    let indent_start = helpers::indent_for_y(indent_px, pos_start.y, line_height);
    let reserved_width = f32::from(pos_end.x - pos_start.x).max(0.0);
    let overlay_width = f32::from(shaped.width);
    let horizontal_offset = if anchor_right {
        (reserved_width - overlay_width).max(0.0)
    } else {
        0.0
    };
    let overlay_line_height = px((overlay_font_size * 1.15).max(overlay_font_size + 1.0));
    let line_top = text_line_top + f32::from(pos_start.y);
    let row_height = f32::from(wrapped.row_height(
        wrapped.row_for_y(pos_start.y, px(line_height)),
        px(line_height),
    ));
    let line_bottom = line_top + row_height;
    let overlay_origin_y = match vertical_align {
        InlineOverlayVerticalAlign::Top(inset) => line_top + inset,
        InlineOverlayVerticalAlign::Bottom(inset) => {
            line_bottom - f32::from(overlay_line_height) - inset
        }
        InlineOverlayVerticalAlign::Offset(offset) => {
            line_top + (row_height - line_height) / 2.0 + offset
        }
    };
    let overlay_origin = point(
        px(content_x + indent_start + horizontal_offset) + pos_start.x,
        px(overlay_origin_y),
    );
    let bounds = Bounds::new(overlay_origin, size(shaped.width, overlay_line_height));
    overlays.push((shaped, overlay_origin, overlay_line_height));
    Some(bounds)
}

pub(super) fn expanded_link_url_range(
    decoration: &crate::markdown::LineDecoration,
    span: &crate::markdown::InlineSpan,
    line_content: &str,
    active_ranges: &[Range<usize>],
) -> Option<Range<usize>> {
    let syntax = decoration.syntax_ranges.iter().find(|syntax| {
        syntax.range.start == span.range.end
            && line_content
                .get(syntax.range.clone())
                .is_some_and(|text| text.starts_with("](") && text.ends_with(')'))
            && helpers::active_ranges_intersect(active_ranges, &syntax.trigger_range)
    })?;
    let start = span.range.end + 2;
    let content = line_content.get(start..syntax.range.end - 1)?;
    let leading = content.len() - content.trim_start().len();
    let start = start + leading;
    let content = &content[leading..];
    if content.starts_with('<') {
        let end = content.find('>')?;
        return (end > 1).then_some(start + 1..start + end);
    }
    let mut depth = 0usize;
    let mut escaped = false;
    let mut end = content.len();
    for (index, ch) in content.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
        } else if ch.is_whitespace() && depth == 0 {
            end = index;
            break;
        }
    }
    (end > 0).then_some(start..start + end)
}

pub(super) fn hovered_link_ranges(
    editor: &EditorView,
    decoration: &crate::markdown::LineDecoration,
    line_content: &str,
    column: usize,
    active_ranges: &[Range<usize>],
) -> Vec<Range<usize>> {
    if let Some(span) = decoration.inline_spans.iter().find(|span| {
        span.kind == crate::markdown::InlineKind::Link
            && crate::markdown::inline_span_source_range(decoration, span)
                .unwrap_or_else(|| span.range.clone())
                .contains(&column)
    }) {
        let mut ranges = vec![span.range.clone()];
        if let Some(url) = expanded_link_url_range(decoration, span, line_content, active_ranges) {
            ranges.push(url);
        }
        return ranges;
    }
    if let Some(link) = decoration.wiki_links.iter().find(|link| {
        link.full_range.contains(&column) && editor.markdown_target_is_navigable(&link.target_path)
    }) {
        return vec![
            if helpers::active_ranges_intersect(active_ranges, &link.full_range) {
                link.full_range.clone()
            } else {
                link.collapsed_range.clone()
            },
        ];
    }
    decoration
        .footnote_references
        .iter()
        .find(|reference| {
            reference.full_range.contains(&column)
                && editor
                    .find_footnote_definition_line(&reference.label)
                    .is_some()
        })
        .map(|reference| {
            vec![
                if helpers::active_ranges_intersect(active_ranges, &reference.full_range) {
                    reference.full_range.clone()
                } else {
                    reference.collapsed_range.clone()
                },
            ]
        })
        .unwrap_or_default()
}
