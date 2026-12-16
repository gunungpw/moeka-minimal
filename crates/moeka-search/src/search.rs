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

#[cfg(test)]
mod tests {
    use super::*;
    use moeka_markdown::markdown::parse_decorations;

    fn caret(offset: usize) -> Cursor {
        Cursor {
            offset,
            anchor: offset,
        }
    }

    #[test]
    fn replacements_literal_case_modes() {
        let text = "Foo foo FOO";
        let insensitive = search_replacements(text, "foo", "bar", false, false, false).unwrap();
        assert_eq!(
            insensitive,
            vec![
                (0..3, "bar".to_string()),
                (4..7, "bar".to_string()),
                (8..11, "bar".to_string())
            ]
        );
        let sensitive = search_replacements(text, "foo", "bar", true, false, false).unwrap();
        assert_eq!(sensitive, vec![(4..7, "bar".to_string())]);
    }

    #[test]
    fn replacements_empty_query_and_no_match() {
        assert!(
            search_replacements("abc", "", "x", false, false, false)
                .unwrap()
                .is_empty()
        );
        assert!(
            search_replacements("abc", "", "x", false, false, true)
                .unwrap()
                .is_empty()
        );
        assert!(
            search_replacements("abc", "zzz", "x", false, false, false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn replacements_whole_word_literal() {
        let text = "cat scatter cat";
        let replacements = search_replacements(text, "cat", "dog", true, true, false).unwrap();
        assert_eq!(
            replacements,
            vec![(0..3, "dog".to_string()), (12..15, "dog".to_string())]
        );
    }

    #[test]
    fn replacements_non_overlapping_literal() {
        let replacements = search_replacements("aaaa", "aa", "b", true, false, false).unwrap();
        assert_eq!(
            replacements,
            vec![(0..2, "b".to_string()), (2..4, "b".to_string())]
        );
    }

    #[test]
    fn replacements_unicode_case_insensitive() {
        let text = "Äpfel äPFEL";
        let replacements = search_replacements(text, "äpfel", "x", false, false, false).unwrap();
        assert_eq!(
            replacements,
            vec![(0..6, "x".to_string()), (7..13, "x".to_string())]
        );
    }

    #[test]
    fn replacements_regex_expands_captures() {
        let replacements =
            search_replacements("a1 b22 c333", r"\d+", "[$0]", true, false, true).unwrap();
        assert_eq!(
            replacements,
            vec![
                (1..2, "[1]".to_string()),
                (4..6, "[22]".to_string()),
                (8..11, "[333]".to_string())
            ]
        );
        let swapped =
            search_replacements("John Smith", r"(\w+) (\w+)", "$2 $1", true, false, true).unwrap();
        assert_eq!(swapped, vec![(0..10, "Smith John".to_string())]);
    }

    #[test]
    fn replacements_regex_case_and_empty_matches() {
        let replacements =
            search_replacements("Foo fOO", "foo", "bar", false, false, true).unwrap();
        assert_eq!(replacements.len(), 2);
        // Empty regex matches are filtered out.
        assert!(
            search_replacements("ab", "x*", "y", true, false, true)
                .unwrap()
                .is_empty()
        );
        // Whole-word applies to regex matches too.
        let whole = search_replacements("cat scatter cat", "cat", "dog", true, true, true).unwrap();
        assert_eq!(
            whole,
            vec![(0..3, "dog".to_string()), (12..15, "dog".to_string())]
        );
    }

    #[test]
    fn replacements_invalid_regex_is_an_error() {
        assert!(search_replacements("abc", "(", "x", true, false, true).is_err());
    }

    #[test]
    fn next_search_slice_boundary_rounds_to_line_end() {
        let text = "ab\ncd\nef";
        assert_eq!(next_search_slice_boundary(text, 0), 3);
        assert_eq!(next_search_slice_boundary(text, 2), 3);
        assert_eq!(next_search_slice_boundary(text, 3), 6);
        assert_eq!(next_search_slice_boundary(text, 7), 8);
        assert_eq!(next_search_slice_boundary(text, 8), 8);
        assert_eq!(next_search_slice_boundary(text, 99), 8);
        // Empty text.
        assert_eq!(next_search_slice_boundary("", 0), 0);
        // Offset inside a multi-byte char walks to its end first.
        let text = "ä\nb";
        assert_eq!(next_search_slice_boundary(text, 1), 3);
        assert_eq!(next_search_slice_boundary(text, 2), 3);
    }

    #[test]
    fn search_slice_matches_excludes_matches_starting_at_slice_end() {
        let text = "foo\nbarfoo\nfoo";
        // Slice covers the first two lines ([0,11)); the match starting
        // exactly at 11 belongs to the next slice.
        let matches = search_slice_matches(text, 0, 11, 0, "foo", true, false, false);
        assert_eq!(matches, vec![0..3, 7..10]);
    }

    #[test]
    fn search_slice_matches_overlap_finds_straddling_match_whole() {
        let text = "abcdef";
        // "cd" (2..4) starts inside the slice and straddles its end; the
        // overlap lets it be found whole.
        let matches = search_slice_matches(text, 0, 3, 3, "cd", true, false, false);
        assert_eq!(matches, vec![2..4]);
        // Even with zero overlap the read window rounds up to the line end,
        // so on a single-line text the whole line is searched either way.
        assert_eq!(
            search_slice_matches(text, 0, 3, 0, "cd", true, false, false),
            vec![2..4]
        );
        // A match starting exactly at slice_end belongs to the next slice.
        assert!(search_slice_matches(text, 0, 3, 3, "de", true, false, false).is_empty());
    }

    #[test]
    fn current_search_source_range_guards() {
        let text = "hello";
        let matches = vec![0..2, 3..5];
        assert_eq!(
            current_search_source_range(text, true, &matches, Some(1)),
            Some(3..5)
        );
        assert_eq!(
            current_search_source_range(text, false, &matches, Some(1)),
            None
        );
        assert_eq!(
            current_search_source_range(text, true, &matches, None),
            None
        );
        assert_eq!(
            current_search_source_range(text, true, &matches, Some(9)),
            None
        );
        // Empty and out-of-bounds ranges are rejected.
        assert_eq!(
            current_search_source_range(text, true, &[2..2], Some(0)),
            None
        );
        assert_eq!(
            current_search_source_range(text, true, &[90..99], Some(0)),
            None
        );
    }

    #[test]
    fn current_occurrence_source_range_requires_the_same_selection() {
        let text = "hello";
        let reveal = OccurrenceReveal {
            tab_id: Some("tab-a".to_string()),
            range: 1..3,
        };
        let selected = Cursor {
            offset: 3,
            anchor: 1,
        };
        assert_eq!(
            current_occurrence_source_range(text, Some("tab-a"), selected, Some(&reveal)),
            Some(1..3)
        );
        // Different tab.
        assert_eq!(
            current_occurrence_source_range(text, Some("tab-b"), selected, Some(&reveal)),
            None
        );
        // Caret elsewhere.
        assert_eq!(
            current_occurrence_source_range(text, Some("tab-a"), caret(0), Some(&reveal)),
            None
        );
        // No reveal at all.
        assert_eq!(
            current_occurrence_source_range(text, Some("tab-a"), selected, None),
            None
        );
        // Empty reveal range never matches.
        let empty = OccurrenceReveal {
            tab_id: Some("tab-a".to_string()),
            range: 2..2,
        };
        assert_eq!(
            current_occurrence_source_range(text, Some("tab-a"), caret(2), Some(&empty)),
            None
        );
    }

    #[test]
    fn search_match_lines_spans_match_lines() {
        let buffer = Buffer::from_text("a\nbb\nccc");
        assert_eq!(search_match_lines(&buffer, &(2..4)), 1..2);
        assert_eq!(search_match_lines(&buffer, &(0..3)), 0..2);
        // Empty range at a line start collapses to that line's start.
        assert_eq!(search_match_lines(&buffer, &(5..5)), 2..2);
    }

    #[test]
    fn search_reveal_range_on_line_clamps_to_the_line() {
        let buffer = Buffer::from_text("a\nbb\nccc");
        assert_eq!(search_reveal_range_on_line(&buffer, &(2..4), 1), Some(0..2));
        // Line not touched by the match.
        assert_eq!(search_reveal_range_on_line(&buffer, &(2..4), 0), None);
        assert_eq!(search_reveal_range_on_line(&buffer, &(2..4), 99), None);
        // Match spanning several lines projects onto each line clamped.
        assert_eq!(search_reveal_range_on_line(&buffer, &(0..6), 2), Some(0..1));
        assert_eq!(search_reveal_range_on_line(&buffer, &(0..6), 0), Some(0..1));
    }

    #[test]
    fn search_reveals_code_fence_group_walks_toward_the_match() {
        let text = "before\n```\ncode\n```\nafter\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        // Match on the code row (line 2): fence rows reveal with it.
        let range = 11..15;
        assert!(search_reveals_code_fence_group(
            &buffer,
            &decorations,
            &range,
            1
        ));
        assert!(search_reveals_code_fence_group(
            &buffer,
            &decorations,
            &range,
            2
        ));
        assert!(search_reveals_code_fence_group(
            &buffer,
            &decorations,
            &range,
            3
        ));
        // Rows outside the fence do not.
        assert!(!search_reveals_code_fence_group(
            &buffer,
            &decorations,
            &range,
            0
        ));
        assert!(!search_reveals_code_fence_group(
            &buffer,
            &decorations,
            &range,
            4
        ));
    }
}
