//! Folding ranges for source documents: front matter, headings,
//! code fences/blocks, brace and indent regions, plus search-
//! unfold anchors and fold-anchor remapping after edits.

use std::ops::Range;

use moeka_markdown::incremental::leading_front_matter_line_range;
use moeka_markdown::markdown::{BlockType, LineDecoration};
use moeka_text::buffer::Buffer;
use moeka_text::cursor::Cursor;
/// Row zero remains the source anchor. This is semantic ownership, not the
/// presentation hide range: the opener and summary retain geometry, while the
/// closer leaves the layout when unfocused (`front_matter_line_is_hidden`).
pub fn front_matter_fold_range(
    decorations: &[LineDecoration],
    line: usize,
) -> Option<Range<usize>> {
    let table = decorations.get(line)?.table_info.as_ref()?;
    (table.is_front_matter
        && line == table.table_start_line
        && table.table_end_line > line + 1
        && table.table_end_line <= decorations.len())
    .then_some(line + 1..table.table_end_line)
}

/// Empty/comment-only metadata is valid but the Markdown detector deliberately
/// ignores it. Give it the same editor-only geometry as populated metadata.
pub fn decorate_empty_front_matter(buffer: &Buffer, decorations: &mut [LineDecoration]) {
    if decorations
        .first()
        .is_none_or(|d| d.table_info.as_ref().is_some_and(|t| t.is_front_matter))
        || buffer.line_content(0).trim_start_matches('\u{feff}').trim() != "---"
    {
        return;
    }
    let Some(end) = (1..buffer.line_count())
        .find(|&line| matches!(buffer.line_content(line).trim_end(), "---" | "..."))
    else {
        return;
    };
    if end >= decorations.len()
        || !(1..end).all(|line| {
            let source = buffer.line_content(line).trim();
            source.is_empty() || source.starts_with('#') || source == "{}"
        })
    {
        return;
    }
    let metadata = &buffer.text()[buffer.line_start(1)..buffer.line_start(end)];
    let empty = match serde_yaml_ng::from_str::<serde_yaml_ng::Value>(metadata) {
        Ok(serde_yaml_ng::Value::Null) => true,
        Ok(serde_yaml_ng::Value::Mapping(mapping)) => mapping.is_empty(),
        _ => false,
    };
    if !empty {
        return;
    }
    for (line, decoration) in decorations.iter_mut().enumerate().take(end + 1) {
        *decoration = LineDecoration::default();
        decoration.block_type = BlockType::Table;
        decoration.table_info = Some(moeka_markdown::markdown::TableLineInfo {
            cells: Vec::new(),
            cell_ranges: Vec::new(),
            column_alignments: Vec::new(),
            is_header: false,
            is_separator: line == 0 || line == end,
            is_front_matter: true,
            table_start_line: 0,
            table_end_line: end + 1,
            column_widths: vec![3, 0],
        });
    }
}

pub fn front_matter_entry_count(buffer: &Buffer, decorations: &[LineDecoration]) -> usize {
    let Some(range) = front_matter_fold_range(decorations, 0) else {
        return 0;
    };
    let start = buffer.line_start(range.start);
    let end = buffer.line_start(range.end - 1);
    if let Ok(serde_yaml_ng::Value::Mapping(mapping)) =
        serde_yaml_ng::from_str(&buffer.text()[start..end])
    {
        return mapping.len();
    }
    // Incomplete YAML and duplicate keys can still have editable metadata.
    // Its lexical ranges exclude scalar bodies and nested flow contents.
    let keys = range.start..range.end.saturating_sub(1);
    let keys: Vec<_> = keys
        .filter_map(|line| {
            let key = decorations
                .get(line)?
                .front_matter
                .as_ref()?
                .key_range
                .as_ref()?;
            buffer.line_content(line)[..key.start]
                .chars()
                .all(char::is_whitespace)
                .then_some(key.start)
        })
        .collect();
    if let Some(root_indent) = keys.iter().min() {
        return keys.iter().filter(|indent| *indent == root_indent).count();
    }
    0
}

pub fn front_matter_fold_summary_line(range: &Range<usize>) -> usize {
    // Empty metadata has no body row, so its fallback summary stays on the opener.
    if range.end > range.start + 1 {
        range.start
    } else {
        range.start - 1
    }
}

/// Only interior rows collapse. The summary row and both delimiters keep their
/// measured geometry, so the summary is always visible and source mapping holds.
pub fn front_matter_fold_hidden_rows(range: &Range<usize>) -> Range<usize> {
    let summary = front_matter_fold_summary_line(range);
    summary + 1..(range.end - 1).max(summary + 1)
}

pub fn front_matter_fold_line_is_hidden(range: &Range<usize>, line: usize) -> bool {
    front_matter_fold_hidden_rows(range).contains(&line)
}

pub fn front_matter_is_closing_delimiter_line(decorations: &[LineDecoration], line: usize) -> bool {
    let Some(block) = decorations
        .first()
        .and_then(|d| d.table_info.as_ref())
        .filter(|table| table.is_front_matter)
    else {
        return false;
    };
    line > block.table_start_line
        && line + 1 == block.table_end_line
        && decorations
            .get(line)
            .and_then(|d| d.table_info.as_ref())
            .is_some_and(|table| table.is_front_matter && table.is_separator)
}

/// The control never sits on a delimiter: it marks the summary row when collapsed,
/// otherwise the first visible property row.
pub fn front_matter_fold_control_line(
    decorations: &[LineDecoration],
    collapsed: bool,
) -> Option<usize> {
    let range = front_matter_fold_range(decorations, 0)?;
    if collapsed || range.end == 2 {
        return Some(front_matter_fold_summary_line(&range));
    }
    (range.start..range.end - 1)
        .find(|&line| {
            decorations[line]
                .front_matter
                .as_ref()
                .is_some_and(|info| info.key_range.is_some())
        })
        .or_else(|| (range.start..range.end - 1).next())
}

/// The opener keeps its source fold range for keyboard folding, but the visible
/// control lives on the summary or first property row instead.
pub fn front_matter_opener_hides_fold_control(
    decorations: &[LineDecoration],
    line: usize,
    control_line: Option<usize>,
) -> bool {
    control_line != Some(line) && front_matter_fold_range(decorations, line).is_some()
}

pub fn front_matter_hidden_navigation_offset(
    buffer: &Buffer,
    previous: usize,
    current: usize,
    hidden: impl Fn(usize) -> bool,
) -> Option<usize> {
    let line = buffer.offset_to_line_col(current).0;
    if current == previous || !hidden(line) {
        return None;
    }
    let target = if current < previous {
        (0..line)
            .rev()
            .find(|&line| !hidden(line))
            .map(|line| buffer.line_end(line))
    } else {
        (line + 1..buffer.line_count())
            .find(|&line| !hidden(line))
            .map(|line| buffer.line_start(line))
    };
    Some(target.unwrap_or(previous))
}

fn front_matter_fold_crossing_offset(
    buffer: &Buffer,
    hidden_lines: &Range<usize>,
    previous: usize,
    current: usize,
) -> Option<usize> {
    if !hidden_lines.contains(&buffer.offset_to_line_col(current).0) {
        return None;
    }
    Some(if current < previous {
        buffer.line_end(hidden_lines.start - 1)
    } else {
        buffer.line_start(hidden_lines.end)
    })
}

/// Caret movement past a folded block. A block that ends the document has no line
/// to enter, so downward movement stays on the opener instead of reaching EOF.
pub fn front_matter_fold_navigation_offset(
    buffer: &Buffer,
    hidden_lines: &Range<usize>,
    previous: usize,
    current: usize,
) -> Option<usize> {
    let target = front_matter_fold_crossing_offset(buffer, hidden_lines, previous, current)?;
    Some(
        if current >= previous && hidden_lines.end >= buffer.line_count() {
            buffer.line_end(hidden_lines.start - 1)
        } else {
            target
        },
    )
}

pub fn skip_front_matter_selection_head(
    buffer: &Buffer,
    hidden: &Range<usize>,
    previous: usize,
    cursor: &mut Cursor,
) -> bool {
    if cursor.offset == previous {
        return false;
    }
    let Some(offset) = front_matter_fold_crossing_offset(buffer, hidden, previous, cursor.offset)
    else {
        return false;
    };
    cursor.select_to(offset, buffer);
    true
}

/// Movement and Shift movement share direction-aware targets, not anchor semantics.
pub fn skip_front_matter_navigation_head(
    buffer: &Buffer,
    collapsed: Option<&Range<usize>>,
    hidden: impl Fn(usize) -> bool,
    previous: usize,
    cursor: &mut Cursor,
    selecting: bool,
) -> bool {
    if selecting && let Some(range) = collapsed {
        return skip_front_matter_selection_head(buffer, range, previous, cursor);
    }
    if cursor.offset == previous {
        return false;
    }
    let offset = if let Some(range) = collapsed {
        front_matter_fold_navigation_offset(buffer, range, previous, cursor.offset)
    } else {
        front_matter_hidden_navigation_offset(buffer, previous, cursor.offset, hidden)
    };
    let Some(offset) = offset else {
        return false;
    };
    if selecting {
        cursor.select_to(offset, buffer);
    } else {
        cursor.move_to(offset, buffer);
    }
    true
}

pub fn folded_range_containing_line(ranges: &[Range<usize>], line: usize) -> Option<Range<usize>> {
    let mut merged = ranges.iter().filter(|range| range.contains(&line)).fold(
        None,
        |merged: Option<Range<usize>>, range| {
            Some(match merged {
                Some(current) => current.start.min(range.start)..current.end.max(range.end),
                None => range.clone(),
            })
        },
    )?;

    loop {
        let previous = merged.clone();
        for range in ranges {
            if range.start <= merged.end && range.end >= merged.start {
                merged.start = merged.start.min(range.start);
                merged.end = merged.end.max(range.end);
            }
        }
        if merged == previous {
            return Some(merged);
        }
    }
}

pub fn collapsed_fold_navigation_offset(
    buffer: &Buffer,
    ranges: &[Range<usize>],
    previous: usize,
    current: usize,
    selecting: bool,
) -> Option<usize> {
    if current == previous {
        return None;
    }
    let line = buffer.offset_to_line_col(current).0;
    let hidden = folded_range_containing_line(ranges, line)?;
    let opener = hidden.start.checked_sub(1)?;
    Some(if current < previous {
        buffer.line_end(opener)
    } else if hidden.end >= buffer.line_count() {
        if selecting {
            buffer.len()
        } else {
            buffer.line_end(opener)
        }
    } else {
        buffer.line_start(hidden.end)
    })
}

pub fn skip_collapsed_fold_navigation(
    buffer: &Buffer,
    ranges: &[Range<usize>],
    previous: usize,
    cursor: &mut Cursor,
    selecting: bool,
) -> bool {
    let Some(offset) =
        collapsed_fold_navigation_offset(buffer, ranges, previous, cursor.offset, selecting)
    else {
        return false;
    };
    if selecting {
        cursor.select_to(offset, buffer);
    } else {
        cursor.move_to(offset, buffer);
    }
    true
}

/// Scalar subset of the editor's pending line-display transfer
/// used for fold-anchor remapping. The full transfer type stays
/// in the editor with the line display cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoldAnchorTransfer {
    pub fold_line_swap: Option<usize>,
    pub replaced_start_line: bool,
    pub start_line: usize,
    pub replaced_start_offset: usize,
    pub replaced_end_offset: usize,
    pub inserted_len: usize,
    pub old_end_line_exclusive: usize,
    pub new_end_line_exclusive: usize,
}
pub fn remapped_fold_anchor_offset(
    line: usize,
    offset: usize,
    transfer: &FoldAnchorTransfer,
    buffer: &Buffer,
) -> Option<usize> {
    if let Some(first_line) = transfer.fold_line_swap {
        return Some(remapped_fold_line_after_swap(line, first_line));
    }
    if transfer.replaced_start_line && line == transfer.start_line {
        return None;
    }
    let start = transfer.replaced_start_offset;
    let end = transfer.replaced_end_offset;
    let mapped = if start == end {
        offset.checked_add(usize::from(offset >= start) * transfer.inserted_len)?
    } else if offset < start {
        offset
    } else if offset >= end {
        offset
            .checked_sub(end - start)?
            .checked_add(transfer.inserted_len)?
    } else {
        return None;
    };
    Some(buffer.offset_to_line_col(mapped.min(buffer.len())).0)
}

pub type FoldedAnchorOffsets = (
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
);

pub fn remap_fold_end(offset: usize, range: &Range<usize>, inserted_len: usize) -> usize {
    if offset <= range.start {
        offset
    } else if offset >= range.end {
        offset - (range.end - range.start) + inserted_len
    } else {
        range.start
    }
}

pub struct FoldEditMap {
    ordered: Vec<(Range<usize>, usize)>,
}

impl FoldEditMap {
    pub fn new(edits: &[(Range<usize>, usize)]) -> Self {
        let mut ordered = edits.to_vec();
        ordered.sort_unstable_by_key(|(range, _)| range.start);
        Self { ordered }
    }

    pub fn end(&self, mut offset: usize) -> usize {
        for (range, inserted_len) in self.ordered.iter().rev() {
            offset = remap_fold_end(offset, range, *inserted_len);
        }
        offset
    }

    pub fn anchor(&self, offset: usize) -> Option<usize> {
        let mut delta = 0isize;
        for (range, inserted_len) in &self.ordered {
            if range.is_empty() {
                if range.start <= offset {
                    delta += *inserted_len as isize;
                }
            } else if range.end <= offset {
                delta += *inserted_len as isize - (range.end - range.start) as isize;
            } else if range.start <= offset {
                if range.start != offset {
                    return None;
                }
                return Some((range.start as isize + delta).max(0) as usize);
            } else {
                break;
            }
        }
        Some((offset as isize + delta).max(0) as usize)
    }
}

pub fn remap_offset_after_sequential_edit(
    offset: usize,
    range: Range<usize>,
    inserted_len: usize,
) -> Option<usize> {
    if range.is_empty() {
        Some(if range.start <= offset {
            offset.checked_add(inserted_len)?
        } else {
            offset
        })
    } else if range.end <= offset {
        offset
            .checked_sub(range.end - range.start)?
            .checked_add(inserted_len)
    } else if range.start <= offset {
        (range.start == offset).then_some(range.start)
    } else {
        Some(offset)
    }
}

pub fn remapped_fold_line_after_swap(line: usize, first_line: usize) -> usize {
    match line {
        line if line == first_line => first_line + 1,
        line if line == first_line + 1 => first_line,
        _ => line,
    }
}

const CODE_FOLD_TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RegionMarker {
    Start,
    End,
}

fn leading_indent_columns(line: &str) -> usize {
    let mut columns = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => columns += 1,
            '\t' => columns += CODE_FOLD_TAB_WIDTH - (columns % CODE_FOLD_TAB_WIDTH),
            _ => break,
        }
    }
    columns
}

fn marker_keyword_matches(text: &str, keyword: &str) -> bool {
    let Some(rest) = text.strip_prefix(keyword) else {
        return false;
    };
    match rest.chars().next() {
        None => true,
        Some(ch) => ch.is_whitespace() || matches!(ch, ':' | '-' | '/' | '*'),
    }
}

fn classify_region_marker(trimmed: &str) -> Option<RegionMarker> {
    let normalized = trimmed.trim_start_matches(|ch: char| {
        ch.is_whitespace() || matches!(ch, '/' | '#' | '*' | ';' | '<' | '!' | '-')
    });
    let lower = normalized.to_ascii_lowercase();
    if marker_keyword_matches(&lower, "endregion") || marker_keyword_matches(&lower, "#endregion") {
        Some(RegionMarker::End)
    } else if marker_keyword_matches(&lower, "region") || marker_keyword_matches(&lower, "#region")
    {
        Some(RegionMarker::Start)
    } else {
        None
    }
}

fn region_fold_range_for_line<'a, F>(
    line_count: usize,
    line: usize,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> Option<&'a str>,
{
    if line + 1 >= line_count {
        return None;
    }
    if classify_region_marker(line_content(line)?.trim()) != Some(RegionMarker::Start) {
        return None;
    }

    let mut depth = 1usize;
    for candidate_line in line + 1..line_count {
        let Some(content) = line_content(candidate_line) else {
            break;
        };
        match classify_region_marker(content.trim()) {
            Some(RegionMarker::Start) => depth += 1,
            Some(RegionMarker::End) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (candidate_line + 1 > line + 1).then_some(line + 1..candidate_line + 1);
                }
            }
            None => {}
        }
    }

    None
}

fn markup_tag_delta(line: &str, tag: &str) -> isize {
    let mut delta = 0isize;
    let mut index = 0usize;

    while let Some(relative) = line[index..].find('<') {
        let start = index + relative;
        let rest = &line[start + 1..];
        if rest.starts_with("!--") {
            if let Some(comment_end) = line[start + 4..].find("-->") {
                index = start + 4 + comment_end + 3;
            } else {
                break;
            }
            continue;
        }
        if rest.starts_with('!') || rest.starts_with('?') {
            index = start + 2;
            continue;
        }

        let closing = rest.starts_with('/');
        let name_start = start + 1 + usize::from(closing);
        let name_rest = &line[name_start..];
        let name_len = name_rest
            .find(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, ':' | '_' | '-'))
            .unwrap_or(name_rest.len());
        if name_len == 0 {
            index = name_start + 1;
            continue;
        }

        let name = &name_rest[..name_len];
        let tag_matches = name.eq_ignore_ascii_case(tag);
        let token_end = line[name_start + name_len..]
            .find('>')
            .map(|offset| name_start + name_len + offset + 1)
            .unwrap_or(line.len());
        let token = &line[start..token_end];
        let self_closing = !closing && token.trim_end().ends_with("/>");

        if tag_matches {
            if closing {
                delta -= 1;
            } else if !self_closing {
                delta += 1;
            }
        }

        index = token_end.max(start + 1);
    }

    delta
}

fn opening_markup_tag_name(trimmed: &str) -> Option<String> {
    let trimmed = trimmed.trim_start();
    if !trimmed.starts_with('<')
        || trimmed.starts_with("</")
        || trimmed.starts_with("<!--")
        || trimmed.starts_with("<!")
        || trimmed.starts_with("<?")
    {
        return None;
    }

    let rest = &trimmed[1..];
    let name_len = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, ':' | '_' | '-'))
        .unwrap_or(rest.len());
    if name_len == 0 {
        return None;
    }

    let tag = &rest[..name_len];
    (markup_tag_delta(trimmed, tag) > 0).then(|| tag.to_ascii_lowercase())
}

fn markup_fold_range_for_line<'a, F>(
    line_count: usize,
    line: usize,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> Option<&'a str>,
{
    if line + 1 >= line_count {
        return None;
    }

    let tag = opening_markup_tag_name(line_content(line)?.trim_end())?;
    let mut depth = markup_tag_delta(line_content(line)?, &tag);
    for candidate_line in line + 1..line_count {
        let Some(content) = line_content(candidate_line) else {
            break;
        };
        depth += markup_tag_delta(content, &tag);
        if depth <= 0 {
            return (candidate_line + 1 > line + 1).then_some(line + 1..candidate_line + 1);
        }
    }

    None
}

fn brace_fold_range_for_line_impl<'a, F>(
    line_count: usize,
    line: usize,
    trimmed: &str,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> Option<&'a str>,
{
    let (open, close) = if trimmed.ends_with('{') {
        ('{', '}')
    } else if trimmed.ends_with('[') {
        ('[', ']')
    } else if trimmed.ends_with('(') {
        ('(', ')')
    } else {
        return None;
    };

    let mut depth = 1usize;
    for candidate_line in line + 1..line_count {
        let Some(candidate) = line_content(candidate_line) else {
            break;
        };
        for ch in candidate.chars() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (candidate_line + 1 > line + 1).then_some(line + 1..candidate_line + 1);
                }
            }
        }
    }

    None
}

fn indent_fold_range_for_line<'a, F>(
    line_count: usize,
    line: usize,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> Option<&'a str>,
{
    if line + 1 >= line_count {
        return None;
    }

    let indent = leading_indent_columns(line_content(line)?);
    let mut next_line = line + 1;
    while line_content(next_line)?.trim().is_empty() {
        next_line += 1;
        if next_line >= line_count {
            return None;
        }
    }
    if leading_indent_columns(line_content(next_line)?) <= indent {
        return None;
    }

    let end = (next_line..line_count)
        .find(|&idx| {
            line_content(idx).is_none_or(|candidate| {
                !candidate.trim().is_empty() && leading_indent_columns(candidate) <= indent
            })
        })
        .unwrap_or(line_count);

    (end > line + 1).then_some(line + 1..end)
}

pub fn generic_code_fold_range_for_line_impl<'a, F>(
    line_count: usize,
    line: usize,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> &'a str + std::marker::Copy,
{
    bounded_code_fold_range_for_line(line_count, line, |idx| Some(line_content(idx)))
}

/// `None` is a structural boundary, not an empty row. This lets Source reuse
/// code folding without scanning for the end of a code block on every row.
pub fn bounded_code_fold_range_for_line<'a, F>(
    line_count: usize,
    line: usize,
    line_content: F,
) -> Option<Range<usize>>
where
    F: Fn(usize) -> Option<&'a str> + std::marker::Copy,
{
    if line + 1 >= line_count {
        return None;
    }

    let content = line_content(line)?;
    let trimmed = content.trim_end();
    if trimmed.trim().is_empty() {
        return None;
    }

    region_fold_range_for_line(line_count, line, line_content)
        .or_else(|| brace_fold_range_for_line_impl(line_count, line, trimmed, line_content))
        .or_else(|| markup_fold_range_for_line(line_count, line, line_content))
        .or_else(|| indent_fold_range_for_line(line_count, line, line_content))
}

/// Source folds hide complete source rows, never a rich preview or metadata
/// summary. Heading boundaries are cached by the outline collector; only a
/// candidate block opener or a code-fold candidate scans its own body.
pub fn source_fold_range_for_line(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    outline: &crate::outline::SourceOutline,
    line: usize,
) -> Option<Range<usize>> {
    let headings = &outline.headings;
    let math_ranges = &outline.math_ranges;
    let line_count = buffer.line_count();
    let decoration = decorations.get(line)?;
    if let Some(range) = front_matter_fold_range(decorations, line) {
        return Some(range);
    }
    if let Ok(index) = headings.binary_search_by_key(&line, |heading| heading.line) {
        let level = headings[index].level;
        let end = headings[index + 1..]
            .iter()
            .find(|heading| heading.level <= level)
            .map_or(line_count, |heading| heading.line);
        return heading_fold_content_range(buffer, line + 1, end);
    }
    let math_index = math_ranges.partition_point(|range| range.end <= line);
    if let Some(range) = math_ranges.get(math_index)
        && range.contains(&line)
    {
        return (range.start == line && range.end > line + 1).then_some(line + 1..range.end);
    }
    if let Ok(index) = outline
        .code_ranges
        .binary_search_by_key(&line, |range| range.start)
    {
        let end = outline.code_ranges[index].end;
        return (end > line + 1).then_some(line + 1..end);
    }
    match decoration.block_type {
        // Closing fences can have quote/list syntax ranges too; those do not
        // make them openers. The cached source spans own that distinction.
        BlockType::CodeBlockFence => None,
        BlockType::CodeBlock => bounded_code_fold_range_for_line(line_count, line, |row| {
            decorations
                .get(row)
                .filter(|decoration| decoration.block_type == BlockType::CodeBlock)
                .map(|_| buffer.line_content(row))
        }),
        BlockType::UnorderedList | BlockType::OrderedList | BlockType::TaskList(_) => {
            indent_fold_range_for_line(line_count, line, |row| Some(buffer.line_content(row)))
        }
        BlockType::Blockquote => {
            let end = (line + 1..line_count)
                .find(|&row| !buffer.line_content(row).trim_start().starts_with('>'))
                .unwrap_or(line_count);
            (end > line + 1).then_some(line + 1..end)
        }
        _ => None,
    }
}

/// Search needs source ownership (including the anchor), not just hidden rows.
/// Keep this separate from the presentation fold range used by ordinary layout.
fn search_fold_source_range(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    anchor: usize,
    headings: Option<&[(usize, u8)]>,
    fallback: impl FnOnce() -> Option<Range<usize>>,
) -> Option<Range<usize>> {
    let decoration = decorations.get(anchor)?;
    if let Some(range) = front_matter_fold_range(decorations, anchor) {
        return Some(anchor..range.end);
    }
    let heading_level = if let Some(headings) = headings {
        headings
            .binary_search_by_key(&anchor, |&(line, _)| line)
            .ok()
            .map(|index| headings[index].1)
    } else if let BlockType::Heading(level) = decoration.block_type {
        Some(level)
    } else {
        None
    };
    if let Some(level) = heading_level {
        let end = if let Some(headings) = headings {
            headings[headings.partition_point(|&(line, _)| line <= anchor)..]
                .iter()
                .find(|&&(_, next_level)| next_level <= level)
                .map_or(buffer.line_count(), |&(line, _)| line)
        } else {
            fallback().map_or(anchor + 1, |range| range.end)
        };
        return Some(anchor..end);
    }
    if headings.is_some() && matches!(decoration.block_type, BlockType::Heading(_)) {
        // A locally parsed fake heading inside a long math block is not a
        // structural heading merely because its opener was outside that chunk.
        return None;
    }
    if decoration.block_type == BlockType::Blockquote {
        // Lazy decorations can stop halfway through a quote. Explicit quoted
        // source rows remain its container even when their chunks are unparsed.
        let end = (anchor + 1..buffer.line_count())
            .find(|&line| !buffer.line_content(line).trim_start().starts_with('>'))
            .unwrap_or(buffer.line_count());
        return Some(anchor..end);
    }
    fallback().map(|range| anchor..range.end)
}

pub fn search_fold_anchors_to_unfold(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    anchors: &[usize],
    lines: &Range<usize>,
    headings: Option<&[(usize, u8)]>,
    mut fold_range: impl FnMut(usize) -> Option<Range<usize>>,
) -> Vec<usize> {
    if lines.is_empty() {
        return Vec::new();
    }
    anchors
        .iter()
        .copied()
        .filter(|&anchor| anchor < lines.end)
        .filter(|&anchor| {
            search_fold_source_range(buffer, decorations, anchor, headings, || fold_range(anchor))
                .is_some_and(|range| range.start < lines.end && lines.start < range.end)
        })
        .collect()
}

pub fn cursor_fold_reveal_range(buffer: &Buffer, cursor: &Cursor) -> Range<usize> {
    let selection = cursor.selection_range();
    let last = selection
        .end
        .saturating_sub(usize::from(!selection.is_empty()));
    buffer.offset_to_line_col(selection.start).0..buffer.offset_to_line_col(last).0 + 1
}

pub fn cursor_range_is_fold_anchor_only(lines: &Range<usize>, anchor: usize) -> bool {
    lines.start == anchor && lines.end == anchor.saturating_add(1)
}

pub fn heading_fold_content_range(
    buffer: &Buffer,
    start: usize,
    mut end: usize,
) -> Option<Range<usize>> {
    if end == buffer.line_count() && end > start && buffer.line_content(end - 1).is_empty() {
        end -= 1;
    }
    (end > start).then_some(start..end)
}

pub fn folded_edit_exit_offset(buffer: &Buffer, hidden: &Range<usize>) -> usize {
    buffer.line_end(hidden.end.saturating_sub(1))
}

pub fn saved_fold_range(buffer: &Buffer, anchor: usize, end: usize) -> Option<Range<usize>> {
    let end_line = buffer.offset_to_line_col(end.min(buffer.len())).0 + 1;
    (end_line > anchor + 1).then_some(anchor + 1..end_line)
}

fn folded_source_range(buffer: &Buffer, hidden: &Range<usize>) -> Range<usize> {
    buffer.line_start(hidden.start)..if hidden.end < buffer.line_count() {
        buffer.line_start(hidden.end)
    } else {
        buffer.len()
    }
}

pub fn clip_cursor_selection_at_fold(
    buffer: &Buffer,
    hidden_lines: &Range<usize>,
    cursor: &mut Cursor,
) -> bool {
    if !cursor.has_selection() {
        return false;
    }
    let hidden = folded_source_range(buffer, hidden_lines);
    let selection = cursor.selection_range();
    if selection.start >= hidden.end || selection.end <= hidden.start {
        return false;
    }
    let opener_end = buffer.line_end(hidden_lines.start.saturating_sub(1));
    let exit = buffer.line_start(hidden_lines.end);
    let target = if cursor.offset >= cursor.anchor {
        opener_end
    } else {
        exit
    };
    let anchor_is_hidden = hidden.contains(&cursor.anchor);
    if anchor_is_hidden {
        cursor.move_to(target, buffer);
    } else {
        cursor.select_to(target, buffer);
    }
    true
}

pub fn folded_delete_boundary_target(
    buffer: &Buffer,
    hidden: &Range<usize>,
    current: usize,
    backwards: bool,
) -> Option<usize> {
    let opener = hidden.start.checked_sub(1)?;
    let after_fold = if hidden.end < buffer.line_count() {
        buffer.line_start(hidden.end)
    } else {
        buffer.len()
    };
    let opener_end =
        buffer.line_start(opener) + buffer.line_content(opener).trim_end_matches('\r').len();
    let (boundary, target) = if backwards {
        (after_fold, opener_end)
    } else {
        (opener_end, after_fold)
    };
    (current == boundary || (!backwards && current == buffer.line_end(opener))).then_some(target)
}

pub fn empty_line_after_fold_delete_range(
    buffer: &Buffer,
    hidden: &Range<usize>,
    cursor: Cursor,
) -> Option<Range<usize>> {
    if cursor.has_selection() || hidden.end >= buffer.line_count() {
        return None;
    }
    let line = hidden.end;
    let start = buffer.line_start(line);
    if cursor.offset != start || !buffer.line_content(line).trim_end_matches('\r').is_empty() {
        return None;
    }
    if line + 1 < buffer.line_count() {
        Some(start..buffer.line_start(line + 1))
    } else {
        let previous_end = buffer.line_end(line - 1);
        let separator_start =
            previous_end - usize::from(buffer.line_content(line - 1).ends_with('\r'));
        Some(separator_start..buffer.len())
    }
}

pub fn folded_blank_line_delete_plan(
    buffer: &Buffer,
    hidden: &Range<usize>,
    cursor: Cursor,
) -> Option<(moeka_markdown::edit_plans::Edit, usize)> {
    let range = empty_line_after_fold_delete_range(buffer, hidden, cursor)?;
    let opener = hidden.start.checked_sub(1)?;
    let target =
        buffer.line_start(opener) + buffer.line_content(opener).trim_end_matches('\r').len();
    Some((
        moeka_markdown::edit_plans::Edit::new(range, String::new()),
        target,
    ))
}

pub fn folded_delete_cursor_targets(
    buffer: &Buffer,
    targets: &[(usize, bool)],
    edits: &[(Range<usize>, usize)],
) -> Vec<(Cursor, bool)> {
    let edits = FoldEditMap::new(edits);
    targets
        .iter()
        .filter_map(|&(offset, primary)| {
            let offset = edits.anchor(offset)?;
            let offset = buffer.clamp_offset(offset);
            Some((
                Cursor {
                    anchor: offset,
                    offset,
                },
                primary,
            ))
        })
        .collect()
}

pub fn folded_delete_overrides(
    buffer: &Buffer,
    hidden_ranges: &[Range<usize>],
    plans: &mut [(Cursor, bool, moeka_markdown::edit_plans::Edit)],
    action: moeka_markdown::edit_plans::DeleteAction,
) -> Option<Vec<Option<usize>>> {
    use moeka_markdown::edit_plans::{DeleteAction, Edit};

    let backwards = match action {
        DeleteAction::Backward => true,
        DeleteAction::Forward => false,
        DeleteAction::Word { backwards } => backwards,
        DeleteAction::LineBoundary { to_start, .. } => to_start,
        DeleteAction::Line => return None,
    };
    let mut ranges: Vec<_> = hidden_ranges.iter().collect();
    ranges.sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
    let mut changed = false;
    let targets = plans
        .iter_mut()
        .map(|(cursor, _, edit)| {
            if cursor.has_selection() {
                return None;
            }
            for hidden in &ranges {
                if backwards {
                    if let Some((plan, target)) =
                        folded_blank_line_delete_plan(buffer, hidden, *cursor)
                    {
                        *edit = plan;
                        changed = true;
                        return Some(target);
                    }
                }
                if let Some(target) =
                    folded_delete_boundary_target(buffer, hidden, cursor.offset, backwards)
                {
                    *edit = Edit::new(cursor.offset..cursor.offset, String::new());
                    changed = true;
                    return Some(target);
                }
            }
            None
        })
        .collect();
    changed.then_some(targets)
}

fn source_fold_structural_content(content: &str) -> Option<(&str, usize)> {
    let leading = content.bytes().take_while(|byte| *byte == b' ').count();
    if leading > 3 {
        return None;
    }
    let mut content = &content[leading..];
    let mut quote_depth = 0;
    while let Some(rest) = content.strip_prefix('>') {
        quote_depth += 1;
        content = rest.strip_prefix([' ', '\t']).unwrap_or(rest);
        let leading = content.bytes().take_while(|byte| *byte == b' ').count();
        if leading > 3 {
            return None;
        }
        content = &content[leading..];
    }
    Some((content, quote_depth))
}

/// Strip only the containers that owned the opener. Additional `>` characters
/// inside a fence are literal code, not permission to close a different fence.
fn source_fold_quote_content(mut content: &str, quote_depth: usize) -> Option<&str> {
    for _ in 0..quote_depth {
        let leading = content.bytes().take_while(|byte| *byte == b' ').count();
        if leading > 3 {
            return None;
        }
        content = content[leading..].strip_prefix('>')?;
        content = content.strip_prefix([' ', '\t']).unwrap_or(content);
    }
    Some(content)
}

#[derive(Clone, Copy)]
struct SourceCodeFence {
    marker: u8,
    run: usize,
    indent: usize,
    quote_depth: usize,
    start: usize,
}

fn search_fold_list_prefix_len(content: &str) -> usize {
    if content
        .as_bytes()
        .first()
        .is_some_and(|byte| matches!(byte, b'-' | b'*' | b'+'))
        && content
            .as_bytes()
            .get(1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        content.len() - content[1..].trim_start_matches([' ', '\t']).len()
    } else {
        moeka_markdown::markdown::ordered_list_prefix_len(content)
    }
}

fn search_fold_code_fence(content: &str) -> Option<(u8, usize)> {
    let marker = *content.as_bytes().first()?;
    if !matches!(marker, b'`' | b'~') {
        return None;
    }
    let run = content.bytes().take_while(|byte| *byte == marker).count();
    (run >= 3).then_some((marker, run))
}

/// The outline cache cannot supply these boundaries unchanged: it tracks code
/// fences, but YAML/math can contain both fake headings and fake code fences.
/// Scan source structure only; never decorate the anchor-to-match interval or
/// publish context-filtered headings into the shared incremental outline cache.
pub fn search_fold_heading_boundaries(
    buffer: &Buffer,
    decorations: &[LineDecoration],
) -> Vec<(usize, u8)> {
    source_fold_structure(buffer, decorations).0
}

/// A cached Source index also needs closed math spans: a viewport fragment can
/// end before the closer, and its local parser metadata is not a block boundary.
pub fn source_fold_structure(
    buffer: &Buffer,
    decorations: &[LineDecoration],
) -> (Vec<(usize, u8)>, Vec<Range<usize>>, Vec<Range<usize>>) {
    let mut headings = Vec::new();
    let mut math_ranges = Vec::new();
    let mut code_ranges = Vec::new();
    let mut code_fence: Option<SourceCodeFence> = None;
    let mut math: Option<(&str, usize, usize)> = None;
    let mut previous_text_line = None;
    let first_line = front_matter_fold_range(decorations, 0).map_or_else(
        || {
            // Line zero need not have been visited yet. Resolve only a closed
            // leading metadata block, never the gap to an offscreen heading.
            let Some(range) = leading_front_matter_line_range(buffer) else {
                return 0;
            };
            if range.end < 2 {
                return 0;
            }
            let closer = buffer.line_content(range.end - 1).trim_end();
            let compact = buffer.line_content(0).trim_start_matches('\u{feff}').trim() == "-";
            if !(if compact {
                closer == "-"
            } else {
                matches!(closer, "---" | "...")
            }) {
                return 0;
            }
            let end = if range.end < buffer.line_count() {
                buffer.line_start(range.end)
            } else {
                buffer.len()
            };
            let mut leading = moeka_markdown::markdown::parse_decorations(&buffer.text()[..end]);
            decorate_empty_front_matter(buffer, &mut leading);
            front_matter_fold_range(&leading, 0).map_or(0, |range| range.end)
        },
        |range| range.end,
    );
    let body_start = buffer.line_start(first_line);
    let body = &buffer.text()[body_start..];
    let pending_tilde = moeka_markdown::markdown::unclosed_code_fence_marker_span(body)
        .filter(|range| {
            &body[range.clone()] == "~~~~"
                && body[range.start..]
                    .lines()
                    .next()
                    .is_some_and(|line| line.trim_end() == "~~~~")
        })
        .map(|range| buffer.offset_to_line_col(body_start + range.start).0);
    let html_ranges: Vec<_> = if body.contains('<') {
        pulldown_cmark::Parser::new(body)
            .into_offset_iter()
            .filter_map(|(event, range)| {
                matches!(event, pulldown_cmark::Event::Html(_)).then(|| {
                    buffer.offset_to_line_col(body_start + range.start).0
                        ..buffer
                            .offset_to_line_col(body_start + range.end.saturating_sub(1))
                            .0
                            + 1
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    for line in first_line..buffer.line_count() {
        let html_index = html_ranges.partition_point(|range| range.end <= line);
        if html_ranges
            .get(html_index)
            .is_some_and(|range| range.contains(&line))
        {
            previous_text_line = None;
            continue;
        }
        let source = buffer.line_content(line);
        let structural = source_fold_structural_content(source);
        let content = if pending_tilde == Some(line) {
            Some("text")
        } else {
            structural.map(|(content, _)| content)
        };
        if let Some(fence) = code_fence {
            let body = source_fold_quote_content(source, fence.quote_depth);
            let container_ended = body.is_none_or(|body| {
                !body.trim().is_empty()
                    && body.len() - body.trim_start_matches(' ').len() < fence.indent
            });
            if container_ended {
                code_ranges.push(fence.start..line);
                code_fence = None;
            } else {
                let closer = body
                    .filter(|_| pending_tilde != Some(line))
                    .and_then(|body| {
                        let content = body.get(fence.indent..)?;
                        let leading = content.bytes().take_while(|byte| *byte == b' ').count();
                        (leading <= 3).then_some(&content[leading..])
                    });
                if let Some(content) = closer
                    && search_fold_code_fence(content)
                        .is_some_and(|(next, count)| next == fence.marker && count >= fence.run)
                    && content
                        .trim_end_matches([' ', '\t', '\r'])
                        .bytes()
                        .all(|byte| byte == fence.marker)
                {
                    code_ranges.push(fence.start..line + 1);
                    code_fence = None;
                }
                previous_text_line = None;
                continue;
            }
        }
        if let Some((closer, heading_count, start)) = math {
            if source.trim() == closer {
                headings.truncate(heading_count);
                math_ranges.push(start..line + 1);
                math = None;
                previous_text_line = None;
                continue;
            }
            // Remember candidate headings until a closer proves this really is
            // math. An unmatched opener must not swallow subsequent sections.
        }
        if let Some(content) = content {
            let list_prefix = search_fold_list_prefix_len(content);
            let fence_content = &content[list_prefix..];
            if let Some((marker, run)) = search_fold_code_fence(fence_content)
                && (marker != b'`' || !fence_content[run..].contains('`'))
            {
                let quote_depth = structural.map_or(0, |(_, depth)| depth);
                let body = source_fold_quote_content(source, quote_depth).unwrap_or(source);
                let indent = if list_prefix == 0 {
                    0
                } else {
                    body.len() - body.trim_start_matches(' ').len() + list_prefix
                };
                code_fence = Some(SourceCodeFence {
                    marker,
                    run,
                    indent,
                    quote_depth,
                    start: line,
                });
                previous_text_line = None;
                continue;
            }
        }
        if math.is_none() {
            if matches!(source.trim(), "$$" | "\\[") {
                math = Some((
                    if source.trim() == "$$" { "$$" } else { "\\]" },
                    headings.len(),
                    line,
                ));
                previous_text_line = None;
                continue;
            }
        }
        let Some(content) = content else {
            previous_text_line = None;
            continue;
        };
        let list_prefix = search_fold_list_prefix_len(content);
        let heading_content = &content[list_prefix..];
        let marker_len = heading_content
            .bytes()
            .take_while(|byte| *byte == b'#')
            .count();
        if (1..=6).contains(&marker_len)
            && heading_content
                .as_bytes()
                .get(marker_len)
                .is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\r'))
        {
            let level = marker_len as u8;
            if list_prefix == 0
                || moeka_markdown::markdown::parse_decorations_fragment(source)
                    .first()
                    .is_some_and(|row| row.block_type == BlockType::Heading(level))
            {
                headings.push((line, level));
            }
            previous_text_line = None;
            continue;
        }
        let trimmed = content.trim();
        let setext_level = if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte == b'=') {
            Some(1)
        } else if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte == b'-') {
            Some(2)
        } else {
            None
        };
        if let Some(level) = setext_level {
            if let Some(previous) = previous_text_line.take() {
                // Validate only two rows, never an arbitrarily long paragraph.
                let candidate = format!("{}\n{}", buffer.line_content(previous), source);
                if moeka_markdown::markdown::parse_decorations_fragment(&candidate)
                    .first()
                    .is_some_and(|row| row.block_type == BlockType::Heading(level))
                {
                    // Decorations expose each content row of a multiline
                    // setext heading as a possible fold anchor.
                    headings.extend((previous..line).map(|row| (row, level)));
                }
            }
            continue;
        }
        let list_item = content
            .as_bytes()
            .first()
            .is_some_and(|byte| matches!(byte, b'-' | b'*' | b'+'))
            && content
                .as_bytes()
                .get(1)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
            || moeka_markdown::markdown::ordered_list_prefix_len(content) > 0;
        if trimmed.is_empty() || list_item {
            previous_text_line = None;
        } else {
            previous_text_line.get_or_insert(line);
        }
    }
    if let Some(fence) = code_fence {
        code_ranges.push(fence.start..buffer.line_count());
    }
    (headings, math_ranges, code_ranges)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moeka_markdown::markdown::{TableLineInfo, parse_decorations};

    fn table_decoration(
        is_front_matter: bool,
        is_separator: bool,
        start: usize,
        end: usize,
    ) -> LineDecoration {
        let mut decoration = LineDecoration::default();
        decoration.table_info = Some(TableLineInfo {
            cells: Vec::new(),
            cell_ranges: Vec::new(),
            column_alignments: Vec::new(),
            is_header: false,
            is_separator,
            is_front_matter,
            table_start_line: start,
            table_end_line: end,
            column_widths: Vec::new(),
        });
        decoration
    }

    fn code_fold(lines: &[&str], line: usize) -> Option<Range<usize>> {
        bounded_code_fold_range_for_line(lines.len(), line, |idx| lines.get(idx).copied())
    }

    fn caret(offset: usize) -> Cursor {
        Cursor {
            offset,
            anchor: offset,
        }
    }

    #[test]
    fn front_matter_fold_range_requires_the_opener_row() {
        let decorations = vec![
            table_decoration(true, true, 0, 4),
            table_decoration(true, false, 0, 4),
            table_decoration(true, false, 0, 4),
            table_decoration(true, true, 0, 4),
        ];
        assert_eq!(front_matter_fold_range(&decorations, 0), Some(1..4));
        // Only the opener row owns the range.
        assert_eq!(front_matter_fold_range(&decorations, 1), None);
        assert_eq!(front_matter_fold_range(&decorations, 99), None);
    }

    #[test]
    fn front_matter_fold_range_rejects_degenerate_tables() {
        // End not past the opener's next row.
        let short = vec![table_decoration(true, true, 0, 1)];
        assert_eq!(front_matter_fold_range(&short, 0), None);
        // Not front matter at all.
        let table = vec![
            table_decoration(false, true, 0, 2),
            table_decoration(false, true, 0, 2),
        ];
        assert_eq!(front_matter_fold_range(&table, 0), None);
        // End beyond the decoration slice.
        let dangling = vec![table_decoration(true, true, 0, 9)];
        assert_eq!(front_matter_fold_range(&dangling, 0), None);
        // No decorations.
        assert_eq!(front_matter_fold_range(&[], 0), None);
    }

    #[test]
    fn front_matter_summary_and_hidden_rows() {
        // Non-empty metadata: summary is the first interior row.
        assert_eq!(front_matter_fold_summary_line(&(1..4)), 1);
        assert_eq!(front_matter_fold_hidden_rows(&(1..4)), 2..3);
        assert!(front_matter_fold_line_is_hidden(&(1..4), 2));
        assert!(!front_matter_fold_line_is_hidden(&(1..4), 1));
        assert!(!front_matter_fold_line_is_hidden(&(1..4), 3));
        // Empty metadata (range of one interior row): summary falls back to
        // the opener and nothing is hidden.
        assert_eq!(front_matter_fold_summary_line(&(1..2)), 0);
        assert_eq!(front_matter_fold_hidden_rows(&(1..2)), 1..1);
        assert!(!front_matter_fold_line_is_hidden(&(1..2), 1));
        assert_eq!(front_matter_fold_summary_line(&(2..3)), 1);
        assert_eq!(front_matter_fold_hidden_rows(&(2..3)), 2..2);
    }

    #[test]
    fn decorate_empty_front_matter_marks_comment_only_metadata() {
        let buffer = Buffer::from_text("---\n# comment\n---\nbody\n");
        let mut decorations = vec![LineDecoration::default(); 4];
        decorate_empty_front_matter(&buffer, &mut decorations);
        for line in 0..3 {
            let table = decorations[line].table_info.as_ref().unwrap();
            assert!(table.is_front_matter, "line {line}");
            assert_eq!(table.table_start_line, 0);
            assert_eq!(table.table_end_line, 3);
            assert_eq!(table.is_separator, line != 1, "line {line}");
            assert_eq!(decorations[line].block_type, BlockType::Table);
        }
        assert!(decorations[3].table_info.is_none());
    }

    #[test]
    fn decorate_empty_front_matter_leaves_populated_metadata_alone() {
        let buffer = Buffer::from_text("---\ntitle: x\n---\n");
        let mut decorations = vec![LineDecoration::default(); 3];
        decorate_empty_front_matter(&buffer, &mut decorations);
        assert!(decorations.iter().all(|d| d.table_info.is_none()));
    }

    #[test]
    fn decorate_empty_front_matter_without_closer_is_a_noop() {
        let buffer = Buffer::from_text("---\n# only a comment\nbody\n");
        let mut decorations = vec![LineDecoration::default(); 3];
        decorate_empty_front_matter(&buffer, &mut decorations);
        assert!(decorations.iter().all(|d| d.table_info.is_none()));
    }

    #[test]
    fn front_matter_entry_count_parses_the_mapping() {
        let buffer = Buffer::from_text("---\ntitle: x\nauthor: y\n---\nbody\n");
        let decorations: Vec<LineDecoration> = (0..5)
            .map(|line| table_decoration(true, line == 0 || line == 3, 0, 4))
            .collect();
        assert_eq!(front_matter_entry_count(&buffer, &decorations), 2);
        let plain = vec![LineDecoration::default(); 5];
        assert_eq!(front_matter_entry_count(&buffer, &plain), 0);
    }

    #[test]
    fn folded_range_containing_line_merges_overlaps() {
        assert_eq!(folded_range_containing_line(&[], 0), None);
        assert_eq!(folded_range_containing_line(&[2..5], 3), Some(2..5));
        // End is exclusive.
        assert_eq!(folded_range_containing_line(&[2..5], 5), None);
        assert_eq!(folded_range_containing_line(&[2..5], 1), None);
        // Overlapping ranges merge.
        assert_eq!(
            folded_range_containing_line(&[1..3, 2..6, 10..12], 2),
            Some(1..6)
        );
        // Ranges merely touching at the boundary also merge in the fixpoint.
        assert_eq!(folded_range_containing_line(&[1..3, 3..5], 2), Some(1..5));
        // A disjoint range does not extend the merge.
        assert_eq!(folded_range_containing_line(&[5..8, 1..3], 2), Some(1..3));
    }

    #[test]
    fn remap_fold_end_boundaries() {
        let range = 2..5;
        assert_eq!(remap_fold_end(0, &range, 10), 0);
        assert_eq!(remap_fold_end(2, &range, 10), 2);
        // Strictly inside collapses to the range start.
        assert_eq!(remap_fold_end(3, &range, 10), 2);
        assert_eq!(remap_fold_end(4, &range, 10), 2);
        // At/past the end shifts by the length delta.
        assert_eq!(remap_fold_end(5, &range, 10), 12);
        assert_eq!(remap_fold_end(9, &range, 1), 7);
    }

    #[test]
    fn fold_edit_map_end_and_anchor() {
        let empty = FoldEditMap::new(&[]);
        assert_eq!(empty.end(7), 7);
        assert_eq!(empty.anchor(7), Some(7));

        let insert = FoldEditMap::new(&[(2..2, 3)]);
        assert_eq!(insert.end(1), 1);
        assert_eq!(insert.end(2), 2);
        assert_eq!(insert.anchor(1), Some(1));
        // Insertion at the offset pushes the anchor past the inserted text.
        assert_eq!(insert.anchor(2), Some(5));

        let replace = FoldEditMap::new(&[(2..5, 1)]);
        assert_eq!(replace.end(2), 2);
        assert_eq!(replace.end(3), 2);
        assert_eq!(replace.end(5), 3);
        assert_eq!(replace.anchor(2), Some(2));
        // Interior anchors of a replaced range are dropped.
        assert_eq!(replace.anchor(3), None);
        assert_eq!(replace.anchor(5), Some(3));
        assert_eq!(replace.anchor(9), Some(7));
    }

    #[test]
    fn fold_edit_map_sorts_edits_by_start() {
        let map = FoldEditMap::new(&[(5..5, 10), (0..2, 1)]);
        assert_eq!(map.anchor(0), Some(0));
        assert_eq!(map.anchor(5), Some(14));
        assert_eq!(map.end(0), 0);
        // Unlike anchor(), end() keeps an offset at an insertion point before
        // the inserted text (remap_fold_end's `offset <= start` branch wins).
        assert_eq!(map.end(5), 4);
    }

    #[test]
    fn remap_offset_after_sequential_edit_cases() {
        // Empty range (insertion).
        assert_eq!(remap_offset_after_sequential_edit(5, 3..3, 2), Some(7));
        assert_eq!(remap_offset_after_sequential_edit(2, 3..3, 2), Some(2));
        assert_eq!(remap_offset_after_sequential_edit(3, 3..3, 2), Some(5));
        // Replacement range.
        assert_eq!(remap_offset_after_sequential_edit(1, 2..5, 1), Some(1));
        assert_eq!(remap_offset_after_sequential_edit(2, 2..5, 1), Some(2));
        assert_eq!(remap_offset_after_sequential_edit(3, 2..5, 1), None);
        assert_eq!(remap_offset_after_sequential_edit(5, 2..5, 1), Some(3));
        assert_eq!(remap_offset_after_sequential_edit(9, 2..5, 1), Some(7));
    }

    #[test]
    fn remapped_fold_line_after_swap_only_touches_the_pair() {
        assert_eq!(remapped_fold_line_after_swap(3, 3), 4);
        assert_eq!(remapped_fold_line_after_swap(4, 3), 3);
        assert_eq!(remapped_fold_line_after_swap(5, 3), 5);
        assert_eq!(remapped_fold_line_after_swap(0, 3), 0);
    }

    #[test]
    fn remapped_fold_anchor_offset_cases() {
        let buffer = Buffer::from_text("a\nb\nc\nd\ne\nf\ng\nh");
        // Swap short-circuits to the swapped line.
        let swap = FoldAnchorTransfer {
            fold_line_swap: Some(1),
            ..FoldAnchorTransfer::default()
        };
        assert_eq!(remapped_fold_anchor_offset(1, 0, &swap, &buffer), Some(2));
        assert_eq!(remapped_fold_anchor_offset(2, 0, &swap, &buffer), Some(1));
        assert_eq!(remapped_fold_anchor_offset(4, 0, &swap, &buffer), Some(4));

        // Replaced start line has no anchor.
        let replaced = FoldAnchorTransfer {
            replaced_start_line: true,
            start_line: 2,
            ..FoldAnchorTransfer::default()
        };
        assert_eq!(remapped_fold_anchor_offset(2, 4, &replaced, &buffer), None);

        // Pure insertion at byte 3.
        let insert = FoldAnchorTransfer {
            replaced_start_offset: 3,
            replaced_end_offset: 3,
            inserted_len: 2,
            ..FoldAnchorTransfer::default()
        };
        assert_eq!(remapped_fold_anchor_offset(0, 2, &insert, &buffer), Some(1));
        assert_eq!(remapped_fold_anchor_offset(0, 3, &insert, &buffer), Some(2));
        assert_eq!(
            remapped_fold_anchor_offset(0, 10, &insert, &buffer),
            Some(6)
        );

        // Replacement of bytes 5..8 with one byte.
        let replace = FoldAnchorTransfer {
            replaced_start_offset: 5,
            replaced_end_offset: 8,
            inserted_len: 1,
            ..FoldAnchorTransfer::default()
        };
        assert_eq!(
            remapped_fold_anchor_offset(0, 4, &replace, &buffer),
            Some(2)
        );
        assert_eq!(remapped_fold_anchor_offset(0, 6, &replace, &buffer), None);
        assert_eq!(
            remapped_fold_anchor_offset(0, 8, &replace, &buffer),
            Some(3)
        );
    }

    #[test]
    fn brace_code_folds() {
        assert_eq!(code_fold(&["fn f() {", "  a();", "}"], 0), Some(1..3));
        assert_eq!(code_fold(&["{", "{", "}", "}"], 0), Some(1..4));
        assert_eq!(code_fold(&["[", "1,", "2", "]"], 0), Some(1..4));
        assert_eq!(code_fold(&["fn f()", "{"], 0), None);
        // Unmatched opener.
        assert_eq!(code_fold(&["{", "x"], 0), None);
        // Opener must be the last non-whitespace char of the trimmed line.
        assert_eq!(code_fold(&["fn f() { a(); }", "x"], 0), None);
    }

    #[test]
    fn indent_code_folds() {
        let lines = ["def f():", "    a", "    b", "c"];
        assert_eq!(code_fold(&lines, 0), Some(1..3));
        // Blank rows inside an indented block do not end it.
        let lines = ["def f():", "    a", "", "    b", "c"];
        assert_eq!(code_fold(&lines, 0), Some(1..4));
        // No deeper-indented next row.
        assert_eq!(code_fold(&["x", "y"], 0), None);
        // Blank opener line.
        assert_eq!(code_fold(&["", "    a"], 0), None);
        // Last line can never open a fold.
        assert_eq!(code_fold(&["    a"], 0), None);
        // Tab indent counts as width 4 columns.
        let lines = ["def f():", "\ta", "b"];
        assert_eq!(code_fold(&lines, 0), Some(1..2));
    }

    #[test]
    fn region_marker_folds() {
        assert_eq!(
            code_fold(&["// #region", "x", "// #endregion"], 0),
            Some(1..3)
        );
        // Nested regions need the matching end marker.
        let lines = ["#region", "#region", "x", "#endregion", "y", "#endregion"];
        assert_eq!(code_fold(&lines, 0), Some(1..6));
        assert_eq!(code_fold(&lines, 1), Some(2..4));
        // "regions" is not the region keyword.
        assert_eq!(
            code_fold(&["// regions are", "x", "// #endregion"], 0),
            None
        );
        // Unclosed region.
        assert_eq!(code_fold(&["#region", "x"], 0), None);
    }

    #[test]
    fn markup_tag_folds() {
        assert_eq!(code_fold(&["<div>", "x", "</div>"], 0), Some(1..3));
        assert_eq!(
            code_fold(&["<div>", "<div>", "</div>", "</div>"], 0),
            Some(1..4)
        );
        // Self-closing tags do not open a fold.
        assert_eq!(code_fold(&["<div />", "x"], 0), None);
        // Case-insensitive tag matching.
        assert_eq!(code_fold(&["<DIV>", "x", "</div>"], 0), Some(1..3));
        // Unclosed tag.
        assert_eq!(code_fold(&["<div>", "x"], 0), None);
    }

    #[test]
    fn heading_fold_content_range_trims_only_a_trailing_blank_row() {
        let buffer = Buffer::from_text("h\nx\ny");
        assert_eq!(heading_fold_content_range(&buffer, 1, 3), Some(1..3));
        let buffer = Buffer::from_text("h\nx\n");
        assert_eq!(buffer.line_count(), 3);
        assert_eq!(heading_fold_content_range(&buffer, 1, 3), Some(1..2));
        assert_eq!(heading_fold_content_range(&buffer, 2, 2), None);
        assert_eq!(heading_fold_content_range(&buffer, 3, 2), None);
    }

    #[test]
    fn cursor_fold_reveal_range_covers_the_selection_lines() {
        let buffer = Buffer::from_text("a\nb\nc");
        // Caret on line 1.
        assert_eq!(cursor_fold_reveal_range(&buffer, &caret(2)), 1..2);
        // Selection from line 0 to the start of line 2 (offset 4 is 'c'):
        // the selection covers bytes 0..4, i.e. lines 0 and 1 only.
        let selection = Cursor {
            offset: 4,
            anchor: 0,
        };
        assert_eq!(cursor_fold_reveal_range(&buffer, &selection), 0..2);
        // Selection ending exactly at a line start excludes that line.
        let to_line_start = Cursor {
            offset: 2,
            anchor: 0,
        };
        assert_eq!(cursor_fold_reveal_range(&buffer, &to_line_start), 0..1);
    }

    #[test]
    fn cursor_range_is_fold_anchor_only_cases() {
        assert!(cursor_range_is_fold_anchor_only(&(3..4), 3));
        assert!(cursor_range_is_fold_anchor_only(&(0..1), 0));
        assert!(!cursor_range_is_fold_anchor_only(&(3..5), 3));
        assert!(!cursor_range_is_fold_anchor_only(&(3..4), 2));
        assert!(!cursor_range_is_fold_anchor_only(&(3..3), 3));
    }

    #[test]
    fn saved_fold_range_needs_a_line_past_the_anchor() {
        let buffer = Buffer::from_text("a\nb\nc\nd");
        assert_eq!(saved_fold_range(&buffer, 0, 4), Some(1..3));
        assert_eq!(saved_fold_range(&buffer, 0, 0), None);
        assert_eq!(saved_fold_range(&buffer, 0, 1), None);
        // End is clamped to the buffer length.
        assert_eq!(saved_fold_range(&buffer, 0, 999), Some(1..4));
    }

    #[test]
    fn folded_edit_exit_offset_is_the_last_hidden_line_end() {
        let buffer = Buffer::from_text("a\nb\nc");
        assert_eq!(folded_edit_exit_offset(&buffer, &(1..2)), 3);
        assert_eq!(folded_edit_exit_offset(&buffer, &(0..1)), 1);
        assert_eq!(folded_edit_exit_offset(&buffer, &(1..3)), 5);
    }

    #[test]
    fn collapsed_fold_navigation_skips_in_both_directions() {
        let buffer = Buffer::from_text("l0\nl1\nl2\nl3\nl4");
        let ranges = [1..3];
        // Forward into the fold lands at the first visible line after it.
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 0, 3, false),
            Some(9)
        );
        // Backward into the fold lands at the opener line end.
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 9, 6, false),
            Some(2)
        );
        // No movement, or movement that never enters the fold.
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 3, 3, false),
            None
        );
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 0, 2, false),
            None
        );
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 9, 10, false),
            None
        );
    }

    #[test]
    fn collapsed_fold_navigation_at_document_end_differs_when_selecting() {
        let buffer = Buffer::from_text("l0\nl1\nl2\nl3\nl4");
        let ranges = [3..5];
        // Non-selecting forward movement stays on the opener line end.
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 6, 12, false),
            Some(8)
        );
        // Selecting movement may extend to EOF.
        assert_eq!(
            collapsed_fold_navigation_offset(&buffer, &ranges, 6, 12, true),
            Some(14)
        );
    }

    #[test]
    fn skip_collapsed_fold_navigation_moves_the_cursor() {
        let buffer = Buffer::from_text("l0\nl1\nl2\nl3\nl4");
        let mut cursor = caret(3);
        assert!(skip_collapsed_fold_navigation(
            &buffer,
            &[1..3],
            0,
            &mut cursor,
            false
        ));
        assert_eq!(cursor.offset, 9);
        // No entry into the fold: cursor untouched.
        let mut cursor = caret(0);
        assert!(!skip_collapsed_fold_navigation(
            &buffer,
            &[1..3],
            0,
            &mut cursor,
            false
        ));
        assert_eq!(cursor.offset, 0);
    }

    #[test]
    fn front_matter_fold_navigation_offsets() {
        let buffer = Buffer::from_text("l0\nl1\nl2\nl3\nl4");
        let hidden = 1..3;
        assert_eq!(
            front_matter_fold_navigation_offset(&buffer, &hidden, 0, 3),
            Some(9)
        );
        assert_eq!(
            front_matter_fold_navigation_offset(&buffer, &hidden, 9, 6),
            Some(2)
        );
        // Visible target line: no skip.
        assert_eq!(
            front_matter_fold_navigation_offset(&buffer, &hidden, 0, 2),
            None
        );
        // Generic hidden-line predicate variant.
        assert_eq!(
            front_matter_hidden_navigation_offset(&buffer, 0, 3, |line| (1..3).contains(&line)),
            Some(9)
        );
        // Already there.
        assert_eq!(
            front_matter_hidden_navigation_offset(&buffer, 3, 3, |line| (1..3).contains(&line)),
            None
        );
    }

    #[test]
    fn source_fold_structure_finds_headings_and_code_fences() {
        let buffer =
            Buffer::from_text("# Title\n\n```rust\n# not a heading\n```\n## Sub\ntext\n---\n");
        let (headings, math, code) = source_fold_structure(&buffer, &[]);
        assert_eq!(headings, vec![(0, 1), (5, 2), (6, 2)]);
        assert_eq!(math, Vec::<Range<usize>>::new());
        assert_eq!(code, vec![2..5]);
    }

    #[test]
    fn source_fold_structure_discards_headings_inside_math() {
        let buffer = Buffer::from_text("$$\n# fake\n$$\n# Real\n");
        let (headings, math, code) = source_fold_structure(&buffer, &[]);
        assert_eq!(headings, vec![(3, 1)]);
        assert_eq!(math, vec![0..3]);
        assert!(code.is_empty());
    }

    #[test]
    fn source_fold_structure_unclosed_fence_runs_to_eof() {
        let buffer = Buffer::from_text("```\ncode\nmore");
        let (headings, _math, code) = source_fold_structure(&buffer, &[]);
        assert!(headings.is_empty());
        assert_eq!(code, vec![0..3]);
    }

    #[test]
    fn source_fold_structure_empty_buffer_has_no_structure() {
        let buffer = Buffer::from_text("");
        let (headings, math, code) = source_fold_structure(&buffer, &[]);
        assert!(headings.is_empty());
        assert!(math.is_empty());
        assert!(code.is_empty());
    }

    #[test]
    fn source_fold_range_for_line_by_block_kind() {
        let text = "# H\nx\ny\n## S\nz\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        let outline = crate::outline::source_outline_data(&buffer, &decorations, false);
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 0),
            Some(1..5)
        );
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 3),
            Some(4..5)
        );
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 1),
            None
        );
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 99),
            None
        );
    }

    #[test]
    fn source_fold_range_for_line_math_and_fence() {
        let text = "$$\nx\n$$\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        let outline = crate::outline::source_outline_data(&buffer, &decorations, false);
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 0),
            Some(1..3)
        );
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 1),
            None
        );

        let text = "```\ncode\n```\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        let outline = crate::outline::source_outline_data(&buffer, &decorations, false);
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 0),
            Some(1..3)
        );
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 1),
            None
        );
    }

    #[test]
    fn source_fold_range_for_line_blockquote() {
        let text = "> a\n> b\nc\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        let outline = crate::outline::source_outline_data(&buffer, &decorations, false);
        assert_eq!(
            source_fold_range_for_line(&buffer, &decorations, &outline, 0),
            Some(1..2)
        );
    }

    #[test]
    fn search_fold_anchors_to_unfold_filters_by_overlap() {
        let text = "# H\nx\ny\nz\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        // Empty match lines never unfold anything.
        assert!(
            search_fold_anchors_to_unfold(&buffer, &decorations, &[0], &(1..1), None, |_| Some(
                1..3
            ))
            .is_empty()
        );
        // Heading source range reaches the fallback end and overlaps line 2.
        assert_eq!(
            search_fold_anchors_to_unfold(&buffer, &decorations, &[0], &(2..3), None, |_| Some(
                1..3
            )),
            vec![0]
        );
        // Without a fallback range the heading range ends at the next line.
        assert!(
            search_fold_anchors_to_unfold(&buffer, &decorations, &[0], &(2..3), None, |_| None)
                .is_empty()
        );
        // Anchors at/after the match window end are filtered out.
        assert!(
            search_fold_anchors_to_unfold(&buffer, &decorations, &[7], &(0..2), None, |_| Some(
                1..3
            ))
            .is_empty()
        );
    }
}
