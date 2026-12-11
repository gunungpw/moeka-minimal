//! Occurrence reveal ranges and sliced scanning for in-editor
//! search. The matcher itself lives in moeka-fs::search.

use std::ops::Range;

use moeka_fs::search::{find_search_matches, is_word_boundary};
use moeka_markdown::markdown::{BlockType, LineDecoration};
use moeka_text::buffer::Buffer;
use moeka_text::cursor::Cursor;
/// Buffers at or below this size are scanned in one go; the streaming path only
/// pays off once a full scan stops fitting in a frame.
pub const SEARCH_SYNC_SCAN_LIMIT: usize = 256 * 1024;
/// Bytes consumed per slice before the scan yields back to the run loop.
pub const SEARCH_SCAN_SLICE_BYTES: usize = 512 * 1024;
/// How far a regex match is allowed to reach past the slice it started in.
pub const SEARCH_SCAN_REGEX_OVERLAP_BYTES: usize = 64 * 1024;

pub enum SearchScanStep {
    Continue(usize),
    Done,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct OccurrenceReveal {
    pub tab_id: Option<String>,
    pub range: Range<usize>,
}

pub fn current_occurrence_source_range(
    text: &str,
    tab_id: Option<&str>,
    cursor: Cursor,
    reveal: Option<&OccurrenceReveal>,
) -> Option<Range<usize>> {
    let reveal = reveal?;
    (reveal.tab_id.as_deref() == tab_id
        && !reveal.range.is_empty()
        && cursor.selection_range() == reveal.range
        && text.get(reveal.range.clone()).is_some())
    .then(|| reveal.range.clone())
}

pub fn current_search_source_range(
    text: &str,
    visible: bool,
    matches: &[Range<usize>],
    current: Option<usize>,
) -> Option<Range<usize>> {
    let range = matches.get(current?)?;
    (visible && range.start < range.end && text.get(range.clone()).is_some()).then(|| range.clone())
}

pub fn search_match_lines(buffer: &Buffer, range: &Range<usize>) -> Range<usize> {
    let start = buffer.offset_to_line_col(range.start).0;
    let end = buffer.offset_to_line_col(range.end.saturating_sub(1)).0 + 1;
    start..end
}

pub fn search_reveal_range_on_line(
    buffer: &Buffer,
    range: &Range<usize>,
    line: usize,
) -> Option<Range<usize>> {
    if line >= buffer.line_count() || !search_match_lines(buffer, range).contains(&line) {
        return None;
    }
    let start = buffer.line_start(line);
    let len = buffer.line_content(line).len();
    Some(range.start.saturating_sub(start).min(len)..range.end.saturating_sub(start).min(len))
}

pub fn search_reveals_code_fence_group(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    range: &Range<usize>,
    line: usize,
) -> bool {
    let is_code = |line: usize| {
        decorations.get(line).is_some_and(|decoration| {
            matches!(
                decoration.block_type,
                BlockType::CodeBlock | BlockType::CodeBlockFence
            )
        })
    };
    if !is_code(line) {
        return false;
    }
    let lines = search_match_lines(buffer, range);
    if lines.contains(&line) {
        return true;
    }
    // Walk only toward the match, stopping at the first non-code row. Avoid
    // scanning a huge fence to both ends for every visible source line.
    if line < lines.start {
        (line + 1..=lines.start).all(is_code)
    } else {
        (lines.end - 1..line).rev().all(is_code)
    }
}

pub fn search_replacements(
    text: &str,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
) -> Result<Vec<(Range<usize>, String)>, regex::Error> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if !use_regex {
        return Ok(
            find_search_matches(text, query, case_sensitive, whole_word, false)
                .into_iter()
                .map(|range| (range, replacement.to_string()))
                .collect(),
        );
    }
    let regex = regex::RegexBuilder::new(query)
        .case_insensitive(!case_sensitive)
        .build()?;
    Ok(regex
        .captures_iter(text)
        .filter_map(|captures| {
            let found = captures.get(0)?;
            if found.is_empty()
                || (whole_word
                    && (!is_word_boundary(text, found.start())
                        || !is_word_boundary(text, found.end())))
            {
                return None;
            }
            let mut expanded = String::new();
            captures.expand(replacement, &mut expanded);
            Some((found.range(), expanded))
        })
        .collect())
}

/// Rounds `offset` up to the next line start so slices never split a line.
/// Keeping slices line-aligned is also what makes whole-word matching correct at
/// a slice's leading edge: the byte before it is always a newline.
pub fn next_search_slice_boundary(text: &str, offset: usize) -> usize {
    if offset >= text.len() {
        return text.len();
    }
    // The requested offset is a raw byte count and can land inside a multi-byte
    // character, so walk forward to the next boundary before slicing.
    let mut offset = offset;
    while offset < text.len() && !text.is_char_boundary(offset) {
        offset += 1;
    }
    if offset >= text.len() {
        return text.len();
    }
    match text[offset..].find('\n') {
        Some(position) => offset + position + 1,
        None => text.len(),
    }
}

/// Matches that begin inside `[start, slice_end)`, reading up to `overlap` bytes
/// past the boundary so a match straddling it is still found whole.
#[allow(clippy::too_many_arguments)]
pub fn search_slice_matches(
    text: &str,
    start: usize,
    slice_end: usize,
    overlap: usize,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
) -> Vec<Range<usize>> {
    let overlap_end = next_search_slice_boundary(text, slice_end.saturating_add(overlap));
    find_search_matches(
        &text[start..overlap_end],
        query,
        case_sensitive,
        whole_word,
        use_regex,
    )
    .into_iter()
    .map(|range| start + range.start..start + range.end)
    .take_while(|range| range.start < slice_end)
    .collect()
}
