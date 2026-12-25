use std::ops::Range;

use crate::{buffer::Buffer, cursor::Cursor};

use super::*;

#[cfg(test)]
pub(crate) use moeka_markdown::source_context::{
    SOURCE_CLOSER_LOOKAHEAD_LINES, SOURCE_CONTEXT_CHECKPOINT_LINES, SourceEditPlan,
    source_backspace_plan, source_context_boundary_before, source_enter_plan,
    source_html_tag_assistance_allowed, source_input_context_before, source_list_prefix,
};
pub(crate) use moeka_markdown::source_context::{
    SourceContextCache, SourceInputContext, apply_offset_delta, code_fence_enter_closer,
    is_auto_closing_delimiter, source_input_context,
};

struct MultiCursorImeEdit {
    start: usize,
    selection_start: usize,
    selection_end: usize,
    marked_range: Option<Range<usize>>,
    is_primary: bool,
    delta: isize,
}

struct MultiCursorImeReplacement {
    cursor: Cursor,
    extra_cursors: Vec<Cursor>,
    marked_range: Option<Range<usize>>,
    extra_marked_ranges: Vec<Range<usize>>,
    range_spans_multiple_lines: bool,
}

fn multi_cursor_ime_targets_desc(
    buffer: &Buffer,
    cursor: Cursor,
    extra_cursors: &[Cursor],
    marked_range: Option<Range<usize>>,
    extra_marked_ranges: &[Range<usize>],
    primary_override_range: Option<Range<usize>>,
    source_mode: bool,
) -> Vec<(Range<usize>, bool)> {
    let primary_range = primary_override_range
        .or(marked_range)
        .unwrap_or_else(|| cursor.selection_range());
    let mut all = Vec::with_capacity(1 + extra_cursors.len());
    all.push((
        primary_range.start.min(primary_range.end)..primary_range.end.max(primary_range.start),
        true,
    ));
    for (index, cursor) in extra_cursors.iter().enumerate() {
        let range = extra_marked_ranges
            .get(index)
            .cloned()
            .unwrap_or_else(|| cursor.selection_range());
        all.push((
            range.start.min(range.end)..range.end.max(range.start),
            false,
        ));
    }
    if source_mode {
        // Resolve explicit replacements and active marks FIRST. Normalizing the
        // visible selections instead would still permit overlapping mutations.
        // Native ranges may split a grapheme at a valid character boundary.
        all = super::source_input::normalize_native_targets(
            all.into_iter()
                .map(|(range, primary)| {
                    (
                        Cursor {
                            anchor: range.start,
                            offset: range.end,
                        },
                        primary,
                    )
                })
                .collect(),
            buffer,
        )
        .into_iter()
        .map(|(cursor, primary)| (cursor.selection_range(), primary))
        .collect();
    }
    all.sort_by(|left, right| {
        right
            .0
            .start
            .cmp(&left.0.start)
            .then_with(|| right.0.end.cmp(&left.0.end))
    });
    all
}

fn replace_multi_cursor_ime_targets(
    buffer: &mut Buffer,
    targets: Vec<(Range<usize>, bool)>,
    new_text: &str,
    new_selected_range_utf16: Option<&Range<usize>>,
    keep_marked_ranges: bool,
    source_mode: bool,
) -> MultiCursorImeReplacement {
    let selection_relative = new_selected_range_utf16
        .map(|range| {
            (
                EditorView::utf8_offset_in_text_for_utf16(new_text, range.start),
                EditorView::utf8_offset_in_text_for_utf16(new_text, range.end),
            )
        })
        .unwrap_or((new_text.len(), new_text.len()));
    let mut result = MultiCursorImeReplacement {
        cursor: Cursor::new(),
        extra_cursors: Vec::new(),
        marked_range: None,
        extra_marked_ranges: Vec::new(),
        range_spans_multiple_lines: false,
    };
    let mut edits = Vec::with_capacity(targets.len());
    for (range, is_primary) in targets {
        let (start_line, _) = buffer.offset_to_line_col(range.start);
        let (end_line, _) = buffer.offset_to_line_col(range.end);
        result.range_spans_multiple_lines |= start_line != end_line;
        let before_len = buffer.len();
        buffer.replace(range.clone(), new_text);
        let mark_start = range.start;
        let mark_end = mark_start + new_text.len();
        edits.push(MultiCursorImeEdit {
            start: range.start,
            selection_start: mark_start + selection_relative.0,
            selection_end: mark_start + selection_relative.1,
            marked_range: (keep_marked_ranges && !new_text.is_empty())
                .then_some(mark_start..mark_end),
            is_primary,
            delta: buffer.len() as isize - before_len as isize,
        });
    }
    edits.sort_by_key(|edit| edit.start);
    let mut cumulative_delta = 0isize;
    for edit in edits {
        let anchor = clamp_ime_offset(buffer, edit.selection_start, cumulative_delta);
        let offset = clamp_ime_offset(buffer, edit.selection_end, cumulative_delta);
        let marked_range = edit.marked_range.map(|range| {
            if source_mode {
                // Native marks may own only part of a grapheme. Snapping them
                // to its start would make a later commit replace adjacent text.
                buffer.clamp_offset(apply_offset_delta(range.start, cumulative_delta))
                    ..buffer.clamp_offset(apply_offset_delta(range.end, cumulative_delta))
            } else {
                clamp_ime_offset(buffer, range.start, cumulative_delta)
                    ..clamp_ime_offset(buffer, range.end, cumulative_delta)
            }
        });
        if edit.is_primary {
            result.cursor = Cursor { offset, anchor };
            result.marked_range = marked_range;
        } else {
            result.extra_cursors.push(Cursor { offset, anchor });
            if let Some(marked_range) = marked_range {
                result.extra_marked_ranges.push(marked_range);
            }
        }
        cumulative_delta += edit.delta;
    }
    result
}

pub(crate) fn paired_delimiter(input: &str) -> Option<(&'static str, &'static str)> {
    match input {
        "[" => Some(("[", "]")),
        "{" => Some(("{", "}")),
        "(" => Some(("(", ")")),
        "<" => Some(("<", ">")),
        "\"" => Some(("\"", "\"")),
        "'" => Some(("'", "'")),
        "［" => Some(("［", "］")),
        "【" => Some(("【", "】")),
        "｛" => Some(("｛", "｝")),
        "（" => Some(("（", "）")),
        "＜" => Some(("＜", "＞")),
        "《" => Some(("《", "》")),
        "〈" => Some(("〈", "〉")),
        "「" => Some(("「", "」")),
        "『" => Some(("『", "』")),
        "＂" => Some(("＂", "＂")),
        "＇" => Some(("＇", "＇")),
        "“" => Some(("“", "”")),
        "‘" => Some(("‘", "’")),
        _ => None,
    }
}

pub(crate) fn paired_delimiter_at(
    text: &str,
    cursor_offset: usize,
    input: &str,
) -> Option<(&'static str, &'static str)> {
    let previous = text[..cursor_offset].chars().next_back();
    let next = text[cursor_offset..].chars().next();
    let at_line_start = text[..cursor_offset]
        .rsplit_once('\n')
        .map(|(_, line)| line.trim().is_empty())
        .unwrap_or_else(|| text[..cursor_offset].trim().is_empty());
    let previous_is_escape = previous == Some('\\');
    let next_is_word = next.is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
    let previous_is_word = previous.is_some_and(|ch| ch.is_alphanumeric() || ch == '_');

    match input {
        "<" => {
            if previous_is_escape || at_line_start || next_is_word {
                None
            } else {
                Some(("<", ">"))
            }
        }
        "'" | "\"" => {
            if previous_is_escape || previous_is_word || next_is_word {
                None
            } else {
                paired_delimiter(input)
            }
        }
        "[" | "{" | "(" => {
            // Don't auto-close brackets right before a word/number — the user is
            // almost always wrapping what follows (e.g. typing "(" before "abc"
            // wants "(abc)", not "()abc"). Closing is still inserted at line/word
            // boundaries.
            if next_is_word
                || paired_delimiter(input).is_some_and(|(open, close)| {
                    previous == open.chars().next() && next == close.chars().next()
                })
            {
                None
            } else {
                paired_delimiter(input)
            }
        }
        _ => paired_delimiter(input),
    }
}

fn clamp_ime_offset(buffer: &Buffer, offset: usize, cumulative_delta: isize) -> usize {
    buffer.clamp_grapheme_offset(apply_offset_delta(offset, cumulative_delta))
}

pub(crate) fn missing_wiki_link_closer(text: &str, cursor_offset: usize) -> &'static str {
    let existing = text
        .get(cursor_offset..)
        .map(|suffix| suffix.chars().take_while(|ch| *ch == ']').take(2).count())
        .unwrap_or(0);
    match existing {
        0 => "]]",
        1 => "]",
        _ => "",
    }
}

pub(super) fn slash_menu_trigger(content: &str, column: usize, in_code: bool) -> bool {
    !in_code && content.trim() == "/" && column == content.len()
}

fn source_offset_in_code_context(
    buffer: &Buffer,
    offset: usize,
    context_cache: &mut SourceContextCache,
) -> bool {
    source_input_context(buffer, offset, context_cache) != SourceInputContext::Markdown
}

fn auto_paired_backspace_range(text: &str, cursor: Cursor) -> Option<Range<usize>> {
    if cursor.has_selection() {
        return None;
    }
    let offset = cursor.offset;
    if offset >= 2
        && text.get(offset - 2..offset) == Some("[[")
        && text.get(offset..offset + 2) == Some("]]")
    {
        return Some(offset - 2..offset + 2);
    }
    let (start, open) = text.get(..offset)?.char_indices().next_back()?;
    let close = text.get(offset..)?.chars().next()?;
    auto_paired_delimiter_matches(open, close).then_some(start..offset + close.len_utf8())
}

fn auto_paired_delimiter_matches(open: char, close: char) -> bool {
    matches!(
        (open, close),
        ('[', ']')
            | ('{', '}')
            | ('(', ')')
            | ('<', '>')
            | ('"', '"')
            | ('\'', '\'')
            | ('［', '］')
            | ('【', '】')
            | ('｛', '｝')
            | ('（', '）')
            | ('＜', '＞')
            | ('《', '》')
            | ('〈', '〉')
            | ('「', '」')
            | ('『', '』')
            | ('＂', '＂')
            | ('＇', '＇')
            | ('“', '”')
            | ('‘', '’')
    )
}

/// Only a slash on an otherwise blank Markdown line owns a live command query.
/// The offsets are UTF-8 byte offsets into the buffer, not character indices.
pub(super) fn slash_menu_query<'a>(
    text: &'a str,
    start: usize,
    end: usize,
    markdown: bool,
    in_code: bool,
) -> Option<&'a str> {
    if !markdown
        || in_code
        || end <= start
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return None;
    }
    let before = text.get(..start)?;
    if !before.rsplit('\n').next()?.trim().is_empty() || text.get(start..start + 1)? != "/" {
        return None;
    }
    let query = text.get(start + 1..end)?;
    (!query.contains('\n')).then_some(query)
}

impl EditorView {
    /// Whether `offset` sits in literal syntax. Source additionally protects
    /// math, YAML Front Matter, raw HTML and inline destinations.
    pub(crate) fn offset_in_code_context(&self, offset: usize) -> bool {
        if self.source_mode && self.active_file_kind().is_some_and(FileKind::is_markdown) {
            return source_offset_in_code_context(
                &self.buffer,
                offset,
                &mut self.source_syntax_context.borrow_mut(),
            );
        }
        let (line, col) = self.buffer.offset_to_line_col(offset);
        let Some(decoration) = self.decorations.get(line) else {
            return false;
        };
        if matches!(
            decoration.block_type,
            BlockType::CodeBlock | BlockType::CodeBlockFence
        ) {
            return true;
        }
        decoration.inline_spans.iter().any(|span| {
            span.kind == crate::markdown::InlineKind::InlineCode
                && span.range.start <= col
                && col <= span.range.end
        })
    }

    pub(crate) fn should_skip_auto_closing_delimiter(&self, new_text: &str) -> bool {
        if !self.app_settings.auto_pairing || !is_auto_closing_delimiter(new_text) {
            return false;
        }

        self.buffer
            .text()
            .get(self.cursor.offset..self.cursor.offset + new_text.len())
            == Some(new_text)
    }

    pub(crate) fn auto_paired_backspace_range(&self) -> Option<Range<usize>> {
        if !self.app_settings.auto_pairing {
            return None;
        }
        auto_paired_backspace_range(self.buffer.text(), self.cursor)
    }

    pub(crate) fn begin_ime_composition(&mut self) {
        if self.ime_composition_snapshot.is_none() {
            self.ime_composition_snapshot = Some(self.current_snapshot());
        }
    }

    pub(crate) fn collect_multi_cursor_ime_targets_desc(
        &self,
        primary_override_range: Option<Range<usize>>,
    ) -> Vec<(Range<usize>, bool)> {
        multi_cursor_ime_targets_desc(
            &self.buffer,
            self.cursor,
            &self.extra_cursors,
            self.marked_range.clone(),
            &self.extra_marked_ranges,
            primary_override_range,
            self.source_mode,
        )
    }

    pub(crate) fn apply_multi_cursor_ime_replace(
        &mut self,
        primary_override_range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<&Range<usize>>,
        keep_marked_ranges: bool,
    ) -> bool {
        let targets = self.collect_multi_cursor_ime_targets_desc(primary_override_range);
        let result = replace_multi_cursor_ime_targets(
            &mut self.buffer,
            targets,
            new_text,
            new_selected_range_utf16,
            keep_marked_ranges,
            self.source_mode,
        );
        self.clear_marked_ranges();
        self.cursor = result.cursor;
        self.extra_cursors = result.extra_cursors;
        self.marked_range = result.marked_range;
        self.extra_marked_ranges = result.extra_marked_ranges;
        result.range_spans_multiple_lines
    }

    pub(crate) fn finish_ime_composition(&mut self) {
        let Some(snapshot) = self.ime_composition_snapshot.take() else {
            return;
        };

        self.format_table_source_before_ime_commit();
        let changed = snapshot.text.as_ref() != self.buffer.text()
            || snapshot.cursor_offset != self.cursor.offset
            || snapshot.cursor_anchor != self.cursor.anchor
            || snapshot.extra_cursors
                != self
                    .extra_cursors
                    .iter()
                    .map(|cursor| (cursor.offset, cursor.anchor))
                    .collect::<Vec<_>>();
        if changed {
            self.push_undo_snapshot(snapshot);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use crate::cursor::Cursor;

    fn ime_state(
        primary: Range<usize>,
        extras: &[Range<usize>],
    ) -> super::MultiCursorImeReplacement {
        super::MultiCursorImeReplacement {
            cursor: Cursor {
                anchor: primary.start,
                offset: primary.end,
            },
            extra_cursors: extras
                .iter()
                .map(|range| Cursor {
                    anchor: range.start,
                    offset: range.end,
                })
                .collect(),
            marked_range: None,
            extra_marked_ranges: Vec::new(),
            range_spans_multiple_lines: false,
        }
    }

    fn ime_replace(
        buffer: &mut Buffer,
        state: &super::MultiCursorImeReplacement,
        override_range: Option<Range<usize>>,
        text: &str,
        selection_utf16: Option<&Range<usize>>,
        marked: bool,
    ) -> super::MultiCursorImeReplacement {
        let targets = super::multi_cursor_ime_targets_desc(
            buffer,
            state.cursor,
            &state.extra_cursors,
            state.marked_range.clone(),
            &state.extra_marked_ranges,
            override_range,
            true,
        );
        super::replace_multi_cursor_ime_targets(
            buffer,
            targets,
            text,
            selection_utf16,
            marked,
            true,
        )
    }

    #[test]
    fn source_ime_overlapping_composition_updates_and_commit_replace_the_union_once() {
        let mut buffer = Buffer::from_text("abcdefgh");
        let initial = ime_state(1..5, &[3..6]);
        let targets = super::multi_cursor_ime_targets_desc(
            &buffer,
            initial.cursor,
            &initial.extra_cursors,
            None,
            &[],
            None,
            true,
        );
        assert_eq!(targets, vec![(1..6, true)]);
        assert_eq!(buffer.text(), "abcdefgh");
        let preedit = ime_replace(&mut buffer, &initial, None, "X", Some(&(1..1)), true);
        assert_eq!(buffer.text(), "aXgh");
        assert_eq!(
            preedit.cursor,
            Cursor {
                anchor: 2,
                offset: 2
            }
        );
        assert_eq!(preedit.marked_range, Some(1..2));
        assert!(preedit.extra_cursors.is_empty());
        assert!(preedit.extra_marked_ranges.is_empty());
        let update = ime_replace(&mut buffer, &preedit, None, "YZ", Some(&(1..1)), true);
        assert_eq!(buffer.text(), "aYZgh");
        assert_eq!(
            update.cursor,
            Cursor {
                anchor: 2,
                offset: 2
            }
        );
        assert_eq!(update.marked_range, Some(1..3));
        let commit = ime_replace(&mut buffer, &update, None, "語", None, false);
        assert_eq!(buffer.text(), "a語gh");
        assert_eq!(
            commit.cursor,
            Cursor {
                anchor: 4,
                offset: 4
            }
        );
        assert!(commit.marked_range.is_none());
        assert!(commit.extra_cursors.is_empty());
        assert!(commit.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_surviving_extra_marks_follow_their_cursors_after_merges() {
        let mut buffer = Buffer::from_text("0123456789abcdef");
        let initial = ime_state(5..9, &[11..13, 0..2, 7..10, 12..14]);
        let preedit = ime_replace(&mut buffer, &initial, None, "X", None, true);
        assert_eq!(buffer.text(), "X234XaXef");
        assert_eq!(
            preedit.cursor,
            Cursor {
                anchor: 5,
                offset: 5
            }
        );
        assert_eq!(preedit.marked_range, Some(4..5));
        assert_eq!(
            preedit.extra_cursors,
            vec![
                Cursor {
                    anchor: 1,
                    offset: 1
                },
                Cursor {
                    anchor: 7,
                    offset: 7
                }
            ]
        );
        assert_eq!(preedit.extra_marked_ranges, vec![0..1, 6..7]);
        let update = ime_replace(&mut buffer, &preedit, None, "語🙂", Some(&(1..3)), true);
        assert_eq!(buffer.text(), "語🙂234語🙂a語🙂ef");
        assert_eq!(
            update.cursor,
            Cursor {
                anchor: 13,
                offset: 17
            }
        );
        assert_eq!(update.marked_range, Some(10..17));
        assert_eq!(
            update.extra_cursors,
            vec![
                Cursor {
                    anchor: 3,
                    offset: 7
                },
                Cursor {
                    anchor: 21,
                    offset: 25
                }
            ]
        );
        assert_eq!(update.extra_marked_ranges, vec![0..7, 18..25]);
        for (cursor, mark) in update.extra_cursors.iter().zip(&update.extra_marked_ranges) {
            assert_eq!(&buffer.text()[mark.clone()], "語🙂");
            assert_eq!(&buffer.text()[cursor.selection_range()], "🙂");
        }
        let commit = ime_replace(&mut buffer, &update, None, "!", None, false);
        assert_eq!(buffer.text(), "!234!a!ef");
        assert_eq!(
            commit.cursor,
            Cursor {
                anchor: 5,
                offset: 5
            }
        );
        assert_eq!(
            commit.extra_cursors,
            vec![
                Cursor {
                    anchor: 1,
                    offset: 1
                },
                Cursor {
                    anchor: 7,
                    offset: 7
                }
            ]
        );
        assert!(commit.marked_range.is_none());
        assert!(commit.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_utf16_selection_mapping_is_relative_to_the_merged_replacement() {
        let text = "漢🙂e\u{0301}";
        for (selection, expected) in [
            (
                1..3,
                Cursor {
                    anchor: 4,
                    offset: 8,
                },
            ),
            (
                2..2,
                Cursor {
                    anchor: 8,
                    offset: 8,
                },
            ),
            (
                std::ops::Range { start: 5, end: 1 },
                Cursor {
                    anchor: 11,
                    offset: 4,
                },
            ),
            (
                99..99,
                Cursor {
                    anchor: 11,
                    offset: 11,
                },
            ),
        ] {
            let mut buffer = Buffer::from_text("a🙂bc文de");
            let initial = ime_state(5..10, &[1..7]);
            let preedit = ime_replace(&mut buffer, &initial, None, text, Some(&selection), true);
            assert_eq!(buffer.text(), format!("a{text}de"));
            assert_eq!(preedit.cursor, expected, "{selection:?}");
            assert_eq!(preedit.marked_range, Some(1..11));
            assert!(preedit.extra_cursors.is_empty());
            assert!(buffer.text().is_char_boundary(preedit.cursor.anchor));
            assert!(buffer.text().is_char_boundary(preedit.cursor.offset));
        }
    }

    #[test]
    fn source_ime_resolves_primary_override_and_each_mark_before_normalizing() {
        for override_range in [1..5, std::ops::Range { start: 5, end: 1 }] {
            let mut buffer = Buffer::from_text("abcdefgh");
            let mut initial = ime_state(0..0, &[7..7]);
            initial.marked_range = Some(2..3);
            initial.extra_marked_ranges = vec![3..6];
            let preedit = ime_replace(&mut buffer, &initial, Some(override_range), "X", None, true);
            assert_eq!(buffer.text(), "aXgh");
            assert_eq!(preedit.marked_range, Some(1..2));
            assert_eq!(
                preedit.cursor,
                Cursor {
                    anchor: 2,
                    offset: 2
                }
            );
            assert!(preedit.extra_cursors.is_empty());
            assert!(preedit.extra_marked_ranges.is_empty());
        }
        let mut buffer = Buffer::from_text("a🙂bc文de");
        let mut initial = ime_state(0..0, &[0..1]);
        initial.marked_range = Some(10..11);
        initial.extra_marked_ranges = vec![5..10];
        let native_utf16 = 1..5;
        let override_range =
            super::EditorView::utf8_offset_in_text_for_utf16(buffer.text(), native_utf16.start)
                ..super::EditorView::utf8_offset_in_text_for_utf16(buffer.text(), native_utf16.end);
        assert_eq!(override_range, 1..7);
        let preedit = ime_replace(&mut buffer, &initial, Some(override_range), "X", None, true);
        assert_eq!(buffer.text(), "aXde");
        assert_eq!(preedit.marked_range, Some(1..2));
        assert!(preedit.extra_cursors.is_empty());
    }

    #[test]
    fn source_ime_marks_take_precedence_with_unmarked_extra_selection_fallback() {
        let mut buffer = Buffer::from_text("abcdefgh");
        let mut initial = ime_state(0..0, &[0..0, 7..8]);
        initial.marked_range = Some(1..5);
        initial.extra_marked_ranges = vec![3..6];
        let preedit = ime_replace(&mut buffer, &initial, None, "X", None, true);
        assert_eq!(buffer.text(), "aXgX");
        assert_eq!(preedit.marked_range, Some(1..2));
        assert_eq!(
            preedit.extra_cursors,
            vec![Cursor {
                anchor: 4,
                offset: 4
            }]
        );
        assert_eq!(preedit.extra_marked_ranges, vec![3..4]);
        let update = ime_replace(&mut buffer, &preedit, None, "YZ", None, true);
        assert_eq!(buffer.text(), "aYZgYZ");
        assert_eq!(update.marked_range, Some(1..3));
        assert_eq!(
            update.extra_cursors,
            vec![Cursor {
                anchor: 6,
                offset: 6
            }]
        );
        assert_eq!(update.extra_marked_ranges, vec![4..6]);
    }

    #[test]
    fn source_ime_independent_targets_stay_literal_through_preedit_and_commit() {
        for text in ["(", "[", "*", "$", "`", "<u", "---", "| a | b |"] {
            let mut buffer = Buffer::from_text("ab");
            let initial = ime_state(0..0, &[2..2]);
            let preedit = ime_replace(&mut buffer, &initial, None, text, None, true);
            assert_eq!(buffer.text(), format!("{text}ab{text}"), "{text:?}");
            assert_eq!(preedit.marked_range, Some(0..text.len()));
            assert_eq!(
                preedit.extra_marked_ranges,
                vec![text.len() + 2..text.len() * 2 + 2]
            );
            let commit = ime_replace(&mut buffer, &preedit, None, "[", None, false);
            assert_eq!(buffer.text(), "[ab[");
            assert_eq!(
                commit.cursor,
                Cursor {
                    anchor: 1,
                    offset: 1
                }
            );
            assert_eq!(
                commit.extra_cursors,
                vec![Cursor {
                    anchor: 4,
                    offset: 4
                }]
            );
            assert!(commit.marked_range.is_none());
            assert!(commit.extra_marked_ranges.is_empty());
        }
        let mut buffer = Buffer::from_text("ab");
        let preedit = ime_replace(
            &mut buffer,
            &ime_state(0..0, &[2..2]),
            None,
            "(",
            None,
            true,
        );
        let empty = ime_replace(&mut buffer, &preedit, None, "", None, true);
        assert_eq!(buffer.text(), "ab");
        assert_eq!(
            empty.cursor,
            Cursor {
                anchor: 0,
                offset: 0
            }
        );
        assert_eq!(
            empty.extra_cursors,
            vec![Cursor {
                anchor: 2,
                offset: 2
            }]
        );
        assert!(empty.marked_range.is_none());
        assert!(empty.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_duplicate_and_boundary_carets_preserve_primary_identity() {
        let mut buffer = Buffer::from_text("abcdef");
        let initial = ime_state(
            std::ops::Range { start: 4, end: 1 },
            &[4..4, 1..1, 5..5, 5..5],
        );
        let preedit = ime_replace(&mut buffer, &initial, None, "X", None, true);
        assert_eq!(buffer.text(), "aXeXf");
        assert_eq!(
            preedit.cursor,
            Cursor {
                anchor: 2,
                offset: 2
            }
        );
        assert_eq!(preedit.marked_range, Some(1..2));
        assert_eq!(
            preedit.extra_cursors,
            vec![Cursor {
                anchor: 4,
                offset: 4
            }]
        );
        assert_eq!(preedit.extra_marked_ranges, vec![3..4]);
    }

    #[test]
    fn source_ime_native_override_deletes_only_the_requested_character_inside_a_grapheme() {
        for (text, utf16_range, expected) in [
            ("a\u{0301}bc", 1..2, "abc"),
            ("✌\u{fe0f}bc", 1..2, "✌bc"),
            ("👩\u{200d}💻bc", 2..3, "👩💻bc"),
        ] {
            let mut buffer = Buffer::from_text(text);
            let initial = ime_state(0..0, &[buffer.len()..buffer.len()]);
            let native_range =
                super::EditorView::utf8_offset_in_text_for_utf16(text, utf16_range.start)
                    ..super::EditorView::utf8_offset_in_text_for_utf16(text, utf16_range.end);
            let targets = super::multi_cursor_ime_targets_desc(
                &buffer,
                initial.cursor,
                &initial.extra_cursors,
                None,
                &[],
                Some(native_range.clone()),
                true,
            );
            assert_eq!(
                targets,
                vec![(text.len()..text.len(), false), (native_range, true)],
                "{text:?}"
            );
            let commit = ime_replace(
                &mut buffer,
                &initial,
                Some(targets[1].0.clone()),
                "",
                None,
                false,
            );
            assert_eq!(buffer.text(), expected, "{text:?}");
            assert_eq!(
                commit.extra_cursors,
                vec![Cursor {
                    anchor: expected.len(),
                    offset: expected.len()
                }]
            );
            assert!(commit.marked_range.is_none());
            assert!(commit.extra_marked_ranges.is_empty());
        }
    }

    #[test]
    fn source_ime_accent_only_override_preedit_update_and_commit_preserve_base_characters() {
        for commit_text in ["", "X"] {
            let mut buffer = Buffer::from_text("a\u{0301}bc");
            let initial = ime_state(0..0, &[5..5]);
            let native_range = super::EditorView::utf8_offset_in_text_for_utf16(buffer.text(), 1)
                ..super::EditorView::utf8_offset_in_text_for_utf16(buffer.text(), 2);
            assert_eq!(native_range, 1..3);
            let preedit = ime_replace(
                &mut buffer,
                &initial,
                Some(native_range),
                "\u{0300}",
                Some(&(0..0)),
                true,
            );
            assert_eq!(buffer.text(), "a\u{0300}bc\u{0300}");
            assert_eq!(preedit.marked_range, Some(1..3));
            assert_eq!(preedit.extra_marked_ranges, vec![5..7]);
            // Visible selection can snap to the base; composition ownership cannot.
            assert_eq!(
                preedit.cursor,
                Cursor {
                    anchor: 0,
                    offset: 0
                }
            );
            let update = ime_replace(
                &mut buffer,
                &preedit,
                None,
                "\u{0308}\u{0301}",
                Some(&(0..1)),
                true,
            );
            assert_eq!(buffer.text(), "a\u{0308}\u{0301}bc\u{0308}\u{0301}");
            assert_eq!(update.marked_range, Some(1..5));
            assert_eq!(update.extra_marked_ranges, vec![7..11]);
            assert_eq!(
                update.cursor,
                Cursor {
                    anchor: 0,
                    offset: 0
                }
            );
            assert_eq!(
                &buffer.text()[update.marked_range.clone().unwrap()],
                "\u{0308}\u{0301}"
            );
            assert_eq!(
                &buffer.text()[update.extra_marked_ranges[0].clone()],
                "\u{0308}\u{0301}"
            );
            let commit = ime_replace(&mut buffer, &update, None, commit_text, None, false);
            assert_eq!(buffer.text(), format!("a{commit_text}bc{commit_text}"));
            assert_eq!(
                commit.extra_cursors,
                vec![Cursor {
                    anchor: buffer.len(),
                    offset: buffer.len()
                }]
            );
            assert!(commit.marked_range.is_none());
            assert!(commit.extra_marked_ranges.is_empty());
        }
    }

    #[test]
    fn source_ime_new_combining_marks_do_not_claim_the_preceding_base_character() {
        let mut buffer = Buffer::from_text("ab");
        let initial = ime_state(1..1, &[2..2]);
        let preedit = ime_replace(&mut buffer, &initial, None, "\u{0301}", None, true);
        assert_eq!(buffer.text(), "a\u{0301}b\u{0301}");
        assert_eq!(preedit.marked_range, Some(1..3));
        assert_eq!(preedit.extra_marked_ranges, vec![4..6]);
        let update = ime_replace(&mut buffer, &preedit, None, "\u{0300}", None, true);
        assert_eq!(buffer.text(), "a\u{0300}b\u{0300}");
        assert_eq!(update.marked_range, Some(1..3));
        assert_eq!(update.extra_marked_ranges, vec![4..6]);
        let commit = ime_replace(&mut buffer, &update, None, "", None, false);
        assert_eq!(buffer.text(), "ab");
        assert_eq!(
            commit.cursor,
            Cursor {
                anchor: 1,
                offset: 1
            }
        );
        assert_eq!(
            commit.extra_cursors,
            vec![Cursor {
                anchor: 2,
                offset: 2
            }]
        );
        assert!(commit.marked_range.is_none());
        assert!(commit.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_mark_end_does_not_snap_back_before_an_existing_combining_character() {
        let mut buffer = Buffer::from_text("a\u{0301}bc");
        let initial = ime_state(0..1, &[5..5]);
        let preedit = ime_replace(&mut buffer, &initial, None, "X", None, true);
        assert_eq!(buffer.text(), "X\u{0301}bcX");
        assert_eq!(preedit.marked_range, Some(0..1));
        assert_eq!(preedit.extra_marked_ranges, vec![5..6]);
        assert_eq!(
            preedit.cursor,
            Cursor {
                anchor: 0,
                offset: 0
            }
        );
        let update = ime_replace(&mut buffer, &preedit, None, "Y", None, true);
        assert_eq!(buffer.text(), "Y\u{0301}bcY");
        assert_eq!(update.marked_range, Some(0..1));
        let commit = ime_replace(&mut buffer, &update, None, "Z", None, false);
        assert_eq!(buffer.text(), "Z\u{0301}bcZ");
        assert!(commit.marked_range.is_none());
        assert!(commit.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_adjacent_existing_marks_within_one_grapheme_remain_independent() {
        let mut buffer = Buffer::from_text("a\u{0301}bc");
        let mut initial = ime_state(0..0, &[5..5]);
        initial.marked_range = Some(1..3);
        initial.extra_marked_ranges = vec![0..1];
        let targets = super::multi_cursor_ime_targets_desc(
            &buffer,
            initial.cursor,
            &initial.extra_cursors,
            initial.marked_range.clone(),
            &initial.extra_marked_ranges,
            None,
            true,
        );
        assert_eq!(targets, vec![(1..3, true), (0..1, false)]);
        let preedit = ime_replace(&mut buffer, &initial, None, "\u{0300}", None, true);
        assert_eq!(buffer.text(), "\u{0300}\u{0300}bc");
        assert_eq!(preedit.marked_range, Some(2..4));
        assert_eq!(preedit.extra_marked_ranges, vec![0..2]);
        let update = ime_replace(&mut buffer, &preedit, None, "X", None, true);
        assert_eq!(buffer.text(), "XXbc");
        assert_eq!(update.marked_range, Some(1..2));
        assert_eq!(update.extra_marked_ranges, vec![0..1]);
        let commit = ime_replace(&mut buffer, &update, None, "!", None, false);
        assert_eq!(buffer.text(), "!!bc");
        assert_eq!(
            commit.cursor,
            Cursor {
                anchor: 2,
                offset: 2
            }
        );
        assert_eq!(
            commit.extra_cursors,
            vec![Cursor {
                anchor: 1,
                offset: 1
            }]
        );
        assert!(commit.marked_range.is_none());
        assert!(commit.extra_marked_ranges.is_empty());
    }

    #[test]
    fn source_ime_exact_marks_do_not_change_selection_snapping_or_other_mode_marks() {
        let mut source_buffer = Buffer::from_text("ab");
        let mut other_buffer = Buffer::from_text("ab");
        let targets = vec![(2..2, false), (1..1, true)];
        let source = super::replace_multi_cursor_ime_targets(
            &mut source_buffer,
            targets.clone(),
            "\u{0301}",
            Some(&(0..0)),
            true,
            true,
        );
        let other = super::replace_multi_cursor_ime_targets(
            &mut other_buffer,
            targets,
            "\u{0301}",
            Some(&(0..0)),
            true,
            false,
        );
        assert_eq!(source_buffer.text(), other_buffer.text());
        assert_eq!(source.cursor, other.cursor);
        assert_eq!(source.extra_cursors, other.extra_cursors);
        assert_eq!(source.marked_range, Some(1..3));
        assert_eq!(source.extra_marked_ranges, vec![4..6]);
        assert_eq!(other.marked_range, Some(0..3));
        assert_eq!(other.extra_marked_ranges, vec![3..6]);
    }

    #[test]
    fn source_ime_multiline_union_keeps_scroll_invalidation_and_other_modes_unchanged() {
        let mut buffer = Buffer::from_text("ab\ncd\nef");
        let initial = ime_state(1..4, &[3..6]);
        let targets = super::multi_cursor_ime_targets_desc(
            &buffer,
            initial.cursor,
            &initial.extra_cursors,
            None,
            &[],
            None,
            false,
        );
        assert_eq!(targets, vec![(3..6, false), (1..4, true)]);
        assert_eq!(buffer.text(), "ab\ncd\nef");
        let preedit = ime_replace(&mut buffer, &initial, None, "X", None, true);
        assert_eq!(buffer.text(), "aXef");
        assert!(preedit.range_spans_multiple_lines);
        assert_eq!(preedit.marked_range, Some(1..2));
        assert!(preedit.extra_marked_ranges.is_empty());
    }

    fn source_cursor(marked: &str) -> (Buffer, Cursor) {
        let offset = marked.find('¦').expect("caret marker");
        let buffer = Buffer::from_text(&marked.replacen('¦', "", 1));
        let mut cursor = Cursor::new();
        cursor.move_to(offset, &buffer);
        (buffer, cursor)
    }

    fn source_result(marked: &str, enter: bool) -> String {
        let (mut buffer, mut cursor) = source_cursor(marked);
        let mut context_cache = super::SourceContextCache::default();
        let plan = if enter {
            Some(super::source_enter_plan(
                &buffer,
                cursor,
                &mut context_cache,
            ))
        } else {
            super::source_backspace_plan(&buffer, cursor, &mut context_cache).or_else(|| {
                super::auto_paired_backspace_range(buffer.text(), cursor)
                    .map(|range| super::SourceEditPlan::replace(range, String::new()))
            })
        };
        if let Some(plan) = plan {
            assert!(buffer.text().is_char_boundary(plan.range.start));
            assert!(buffer.text().is_char_boundary(plan.range.end));
            buffer.replace(plan.range, &plan.text);
            assert!(buffer.text().is_char_boundary(plan.cursor_offset));
            cursor.move_to(plan.cursor_offset, &buffer);
        } else {
            cursor.backspace(&mut buffer);
        }
        let mut result = buffer.text().to_string();
        result.insert(cursor.offset, '¦');
        result
    }

    #[test]
    fn source_math_blocks_keep_enter_and_backspace_literal_without_parsed_metadata() {
        for (open, close) in [("$$", "$$"), ("\\[", "\\]")] {
            for body in [
                "- x",
                "- [x] 文🙂",
                "9. x",
                "> x",
                "- ",
                "- [ ] ",
                "> ",
                "```rust",
                "~~~",
            ] {
                let input = format!("{open}\n{body}¦\n{close}");
                assert_eq!(
                    source_result(&input, true),
                    input.replace('¦', "\n¦"),
                    "{input:?}"
                );
            }
            for body in ["- ¦x", "- [x] ¦文🙂", "9. ¦x", "> ¦x", "### ¦x"] {
                let input = format!("{open}\n{body}\n{close}");
                let (buffer, cursor) = source_cursor(&input);
                for lazy_unparsed in [false, true] {
                    let mut cache = super::SourceContextCache::default();
                    if lazy_unparsed {
                        cache.markdown_decorations = Some(vec![
                                crate::markdown::LineDecoration::default();
                                buffer.line_count()
                            ]);
                    }
                    assert!(super::source_offset_in_code_context(
                        &buffer,
                        cursor.offset,
                        &mut cache
                    ));
                    assert_eq!(
                        super::source_backspace_plan(&buffer, cursor, &mut cache),
                        None,
                        "{input:?}"
                    );
                }
                assert_eq!(source_result(&input, false), input.replace(" ¦", "¦"));
            }
            let after = format!("{open}\n- x\n{close}\n- after¦");
            assert_eq!(source_result(&after, true), after.replace('¦', "\n- ¦"));
            // Markdown-looking content in the math body must not leave behind
            // list containers or an auto-closing code-fence state.
            let after = format!("{open}\n- x\n```rust\n{close}\n- after¦");
            assert_eq!(source_result(&after, true), after.replace('¦', "\n- ¦"));
        }
    }

    #[test]
    fn source_math_scanner_respects_delimiters_code_and_containers() {
        for (input, prefix) in [
            ("$$\n- x¦", ""), // In-progress math remains literal before its closer.
            ("\\[\n- x¦", ""),
            ("$$x +\n- x¦\n$$", ""),
            ("$$\n\\]\n- x¦\n$$", ""),
            ("\\[\n$$\n- x¦\n\\]", ""),
            ("$$\n\\$$\n- x¦\n$$", ""), // An escaped closer cannot end math.
            ("\\[\n\\\\]\n- x¦\n\\]", ""),
            ("> $$\n> - x¦\n> $$", "> "),
            ("- $$\n  - x¦\n  $$", "  "),
            ("- \\[\n  - x¦\n  \\]", "  "),
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', &format!("\n{prefix}¦")),
                "{input:?}"
            );
        }
        for input in [
            "```\n$$\n```\n- x¦",
            "~~~\n\\[\n~~~\n- x¦",
            "    $$\n- x¦",
            "`$$`\n- x¦",
            "\\$$\n- x¦",
            "\\\\[\n- x¦",
            "$$x^2$$\n- x¦",
            "\\[x^2\\]\n- x¦",
            "- \\[\n  - body\n  \\]\n- x¦",
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', "\n- ¦"),
                "{input:?}"
            );
        }
    }

    #[test]
    fn source_math_context_invalidation_ignores_stale_metadata_and_reuses_checkpoints() {
        for (open, close) in [("$$", "$$"), ("\\[", "\\]")] {
            let prefix = "paragraph\n".repeat(128);
            let text = format!(
                "{prefix}{open}\n{}- x\n{close}\n- after",
                "literal\n".repeat(128)
            );
            let mut buffer = Buffer::from_text(&text);
            let mut cache = super::SourceContextCache::default();
            cache.markdown_decorations = Some(crate::markdown::parse_decorations(&text));
            let body_line = 257;
            let query = |buffer: &Buffer, cache: &mut super::SourceContextCache, line: usize| {
                let offset = buffer.line_end(line);
                super::source_enter_plan(
                    buffer,
                    Cursor {
                        offset,
                        anchor: offset,
                    },
                    cache,
                )
                .text
            };
            assert_eq!(query(&buffer, &mut cache, body_line), "\n");
            let scanned = cache.scanned_lines;
            assert_eq!(query(&buffer, &mut cache, body_line), "\n");
            assert_eq!(cache.scanned_lines, scanned);
            // Invalidate before a same-length edit: old canonical Math previews
            // are deliberately retained, but cannot override the live scanner.
            let start = buffer.line_start(128);
            cache.invalidate_from(128);
            buffer.replace(start..start + open.len(), "xx");
            assert_eq!(query(&buffer, &mut cache, body_line), "\n- ");
            let scanned = cache.scanned_lines;
            cache.invalidate_from(128);
            buffer.replace(start..start + 2, open);
            assert_eq!(query(&buffer, &mut cache, body_line), "\n");
            assert_eq!(cache.scanned_lines, scanned + 130);
            // Local edits use the retained boundary before the math-body row.
            let scanned = cache.scanned_lines;
            cache.invalidate_from(body_line);
            buffer.insert(buffer.line_end(body_line), "文");
            assert_eq!(query(&buffer, &mut cache, body_line), "\n");
            assert_eq!(cache.scanned_lines, scanned + 1);
            let scanned = cache.scanned_lines;
            cache.invalidate_from(128);
            buffer.insert(start, "\n");
            assert_eq!(query(&buffer, &mut cache, body_line + 1), "\n");
            assert_eq!(cache.scanned_lines, scanned + 131);
            // Removing/restoring a closer updates subsequent list assistance,
            // even though that line lies beyond the edited delimiter.
            let close_line = body_line + 2;
            let after_line = body_line + 3;
            assert_eq!(query(&buffer, &mut cache, after_line), "\n- ");
            let end = buffer.line_start(close_line);
            cache.invalidate_from(close_line);
            buffer.replace(end..end + close.len(), "xx");
            assert_eq!(query(&buffer, &mut cache, after_line), "\n");
            cache.invalidate_from(close_line);
            buffer.replace(end..end + 2, close);
            assert_eq!(query(&buffer, &mut cache, after_line), "\n- ");
        }
    }

    #[test]
    fn source_list_contained_fences_keep_their_contents_literal() {
        for (input, prefix) in [
            ("- ~~~\n  - value¦\n  ~~~", "  "),
            ("- ~~~\n  - [ ] value¦\n  ~~~", "  "),
            ("1. ```md\n   2. value¦\n   ```", "   "),
            ("> - ~~~\n>   - value¦\n>   ~~~", ">   "),
            ("- > ~~~\n  > - value¦\n  > ~~~", "  > "),
            ("- parent\n    - ~~~~\n      - value¦\n      ~~~~", "      "),
            ("- ~~~\n\n  - value¦\n  ~~~", "  "),
            ("- ~~~~\n  ~~~\n  - value¦\n  ~~~~", "  "),
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', &format!("\n{prefix}¦")),
                "{input:?}"
            );
            let at_prefix = input.replace("value¦", "¦value");
            let (buffer, cursor) = source_cursor(&at_prefix);
            let mut cache = super::SourceContextCache::default();
            assert!(super::source_offset_in_code_context(
                &buffer,
                cursor.offset,
                &mut cache
            ));
            assert_eq!(
                super::source_backspace_plan(&buffer, cursor, &mut cache),
                None,
                "{at_prefix:?}"
            );
            assert_eq!(
                source_result(&at_prefix, false),
                at_prefix.replace(" ¦value", "¦value")
            );
        }
    }

    #[test]
    fn source_deep_lists_are_not_indented_code() {
        for (input, expected) in [
            ("- one\n    - two¦", "- one\n    - two\n    - ¦"),
            (
                "- one\n    - two\n        - three¦",
                "- one\n    - two\n        - three\n        - ¦",
            ),
            (
                "- one\n    - two\n        - three\n            - four¦",
                "- one\n    - two\n        - three\n            - four\n            - ¦",
            ),
            (
                "> - one\n>     - [x] two¦",
                "> - one\n>     - [x] two\n>     - [ ] ¦",
            ),
            ("1. one\n    9) two¦", "1. one\n    9) two\n    10) ¦"),
            ("- one\n\t- two¦", "- one\n\t- two\n\t- ¦"),
            (
                "- ~~~\n  raw\n  ~~~\n    - two¦",
                "- ~~~\n  raw\n  ~~~\n    - two\n    - ¦",
            ),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
        for (input, expected) in [
            ("- one\n    - ¦two", "- one\n    ¦two"),
            (
                "- one\n    - two\n        - [ ] ¦three",
                "- one\n    - two\n        ¦three",
            ),
            ("> - one\n>     - ¦two", "> - one\n>     ¦two"),
        ] {
            assert_eq!(source_result(input, false), expected, "{input:?}");
        }
        for (input, prefix) in [
            ("        - literal¦", "        "),
            ("- one\n\n      - literal¦", "      "),
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', &format!("\n{prefix}¦"))
            );
        }
    }

    #[test]
    fn source_fences_in_containers_close_without_duplicate_closers() {
        for (input, expected) in [
            ("- ~~~¦", "- ~~~\n  ¦\n  ~~~"),
            ("> - ~~~¦", "> - ~~~\n>   ¦\n>   ~~~"),
            ("- > ```rust¦", "- > ```rust\n  > ¦\n  > ```"),
            ("- ~~~¦\n  code\n  ~~~", "- ~~~\n  ¦\n  code\n  ~~~"),
            ("- ~~~¦\n- ~~~", "- ~~~\n  ¦\n- ~~~"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_plain_enter_and_selections_do_not_scan_the_prefix() {
        let text = format!(
            "~~~\n{}ordinary text\n| a | b |\na<br>b\n",
            "literal\n".repeat(4096)
        );
        let buffer = Buffer::from_text(&text);
        let mut cache = super::SourceContextCache::default();
        for line in 4097..buffer.line_count() {
            let cursor = Cursor {
                offset: buffer.line_end(line),
                anchor: buffer.line_end(line),
            };
            assert_eq!(
                super::source_enter_plan(&buffer, cursor, &mut cache).text,
                "\n"
            );
            assert_eq!(
                super::source_backspace_plan(&buffer, cursor, &mut cache),
                None
            );
        }
        let cursor = Cursor {
            offset: buffer.len(),
            anchor: 0,
        };
        assert_eq!(
            super::source_enter_plan(&buffer, cursor, &mut cache).text,
            "\n"
        );
        assert_eq!(cache.scanned_lines, 0);
        assert!(cache.checkpoints.is_empty());
        assert!(cache.before.is_none());
    }

    #[test]
    fn source_context_cache_reuses_the_prefix_for_nearby_edits_and_pair_queries() {
        let mut buffer = Buffer::from_text(&format!(
            "{}- root\n    - value",
            "paragraph\n".repeat(1024)
        ));
        let line = 1025;
        let mut cache = super::SourceContextCache::default();
        let offset = buffer.line_end(line);
        let cursor = Cursor {
            offset,
            anchor: offset,
        };
        assert_eq!(
            super::source_enter_plan(&buffer, cursor, &mut cache).text,
            "\n    - "
        );
        assert_eq!(cache.scanned_lines, line + 1);
        let scanned = cache.scanned_lines;
        for _ in 0..16 {
            assert!(!super::source_offset_in_code_context(
                &buffer, offset, &mut cache
            ));
            assert_eq!(
                paired_delimiter_at(buffer.text(), offset, "("),
                Some(("(", ")"))
            );
            assert_eq!(
                super::source_enter_plan(&buffer, cursor, &mut cache).text,
                "\n    - "
            );
            let start = buffer.line_start(line) + 6;
            assert!(
                super::source_backspace_plan(
                    &buffer,
                    Cursor {
                        offset: start,
                        anchor: start
                    },
                    &mut cache
                )
                .is_some()
            );
        }
        assert_eq!(cache.scanned_lines, scanned);
        assert!(cache.checkpoints.len() <= line / super::SOURCE_CONTEXT_CHECKPOINT_LINES + 1);
        for _ in 0..8 {
            let offset = buffer.line_end(line);
            cache.invalidate_from(line);
            buffer.insert(offset, "()");
            assert!(!super::source_offset_in_code_context(
                &buffer,
                offset + 1,
                &mut cache
            ));
        }
        assert_eq!(cache.scanned_lines, scanned + 8);
        // Appending a structural newline retains the exact boundary before the
        // edited line, not just the preceding sparse checkpoint.
        let offset = buffer.line_end(line);
        cache.invalidate_from(line);
        buffer.insert(offset, "\n    - next");
        assert!(!super::source_offset_in_code_context(
            &buffer,
            buffer.len(),
            &mut cache
        ));
        assert_eq!(cache.scanned_lines, scanned + 10);
    }

    #[test]
    fn source_context_invalidation_handles_equal_length_fence_edits_and_line_shifts() {
        let prefix = "paragraph\n".repeat(128);
        let text = format!("{prefix}- ~~~\n  - value\n  ~~~\n    - nested");
        let mut buffer = Buffer::from_text(&text);
        let mut cache = super::SourceContextCache::default();
        assert!(cache.line_context(&buffer, 129).code);
        let scanned = cache.scanned_lines;
        let start = buffer.line_start(128);
        cache.invalidate_from(128);
        buffer.replace(start..start + 5, "- txt");
        assert!(!cache.line_context(&buffer, 129).code);
        assert_eq!(cache.scanned_lines, scanned + 2);
        cache.invalidate_from(128);
        buffer.replace(start..start + 5, "- ~~~");
        assert!(cache.line_context(&buffer, 129).code);
        assert_eq!(cache.scanned_lines, scanned + 4);
        assert!(!cache.line_context(&buffer, 131).code);
        let scanned = cache.scanned_lines;
        cache.invalidate_from(128);
        buffer.insert(start, "\n");
        assert!(cache.line_context(&buffer, 130).code);
        assert_eq!(cache.scanned_lines, scanned + 3);
        cache.invalidate_from(128);
        buffer.delete(start..start + 1);
        assert!(cache.line_context(&buffer, 129).code);
        assert_eq!(cache.scanned_lines, scanned + 5);
        // Tab switches/undo may replace the buffer without changing its size.
        cache.clear();
        let other = Buffer::from_text(&text.replacen("- ~~~", "- txt", 1));
        assert!(!cache.line_context(&other, 129).code);
    }

    #[test]
    fn source_code_context_includes_inline_code_without_losing_the_cached_prefix() {
        let buffer = Buffer::from_text("- item\n    - `文字` tail");
        let mut cache = super::SourceContextCache::default();
        let offset = buffer.text().find('字').unwrap();
        assert!(super::source_offset_in_code_context(
            &buffer, offset, &mut cache
        ));
        let scanned = cache.scanned_lines;
        assert!(!super::source_offset_in_code_context(
            &buffer,
            buffer.len(),
            &mut cache
        ));
        assert_eq!(cache.scanned_lines, scanned);
    }

    #[test]
    fn source_enter_continues_only_the_current_list_task_or_quote() {
        for (input, expected) in [
            ("- hello¦", "- hello\n- ¦"),
            ("* hello¦", "* hello\n* ¦"),
            ("+ [x] 完成¦", "+ [x] 完成\n+ [ ] ¦"),
            ("* [X] done¦", "* [X] done\n* [ ] ¦"),
            ("- [ ] todo¦", "- [ ] todo\n- [ ] ¦"),
            ("8) 文¦", "8) 文\n9) ¦"),
            ("09.\titem¦", "09.\titem\n10.\t¦"),
            ("2. text¦\n99. untouched", "2. text\n3. ¦\n99. untouched"),
            ("> > 引用¦", "> > 引用\n> > ¦"),
            ("> - [x] 文¦", "> - [x] 文\n> - [ ] ¦"),
            ("  - nested¦", "  - nested\n  - ¦"),
            ("- あ¦いう", "- あ\n- ¦いう"),
            ("- a\u{0301}¦b", "- a\u{0301}\n- ¦b"),
            ("-¦ item", "-\n¦ item"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_thematic_breaks_do_not_trigger_list_assistance() {
        for marker in ["- - -", "* * *", "_ _ _", "-\t-\t-", "***"] {
            let end = format!("{marker}¦");
            assert_eq!(source_result(&end, true), format!("{marker}\n¦"));
            let quoted = format!("> {marker}¦");
            assert_eq!(source_result(&quoted, true), format!("> {marker}\n> ¦"));
            if let Some((first, rest)) = marker.split_once([' ', '\t']) {
                let at_prefix = format!("{first} ¦{rest}");
                let (buffer, cursor) = source_cursor(&at_prefix);
                let mut cache = super::SourceContextCache::default();
                assert_eq!(
                    super::source_backspace_plan(&buffer, cursor, &mut cache),
                    None,
                    "{at_prefix:?}"
                );
                assert_eq!(cache.scanned_lines, 0);
            }
        }
        assert_eq!(source_result("- - text¦", true), "- - text\n- ¦");
    }

    #[test]
    fn source_enter_exits_empty_prefixes_without_renumbering_neighbors() {
        for (input, expected) in [
            ("- ¦", "\n¦"),
            ("+ [ ] ¦", "\n¦"),
            ("3. ¦\n42. keep", "\n¦\n42. keep"),
            ("  - ¦", "- ¦"),
            ("   3. ¦", "3. ¦"),
            ("> - ¦", "> \n¦"),
            (">   - [ ] ¦", "> - [ ] ¦"),
            ("> ¦", "\n¦"),
            ("> > ¦", "\n¦"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_enter_closes_only_an_unclosed_opening_fence() {
        for (input, expected) in [
            ("```rust¦", "```rust\n¦\n```"),
            ("  ````言語¦", "  ````言語\n  ¦\n  ````"),
            ("~~~¦", "~~~\n¦\n~~~"),
            ("前\n```¦\ntail", "前\n```\n¦\n```\ntail"),
            ("```rust¦\ncode\n```", "```rust\n¦\ncode\n```"),
            ("```rust¦\ncode\n````", "```rust\n¦\ncode\n````"),
            ("```\ncode\n```¦", "```\ncode\n```\n¦"),
            ("``¦`", "``\n¦`"),
            ("    ```¦", "    ```\n    ¦"),
            ("```bad`info¦", "```bad`info\n¦"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_markdown_prefixes_are_literal_inside_code() {
        for (input, prefix) in [
            ("```md\n- 文¦\n```", ""),
            ("~~~\n- 文¦", ""),
            ("````\n```\n- 文¦\n````", ""),
            ("> ```\n> - 文¦\n> ```", "> "),
            ("```\n> ```\n- 文¦", ""),
            ("> ```\n> > ```\n> - 文¦", "> "),
            ("    - 文¦", "    "),
            ("\t- 文¦", "\t"),
            (" \t- 文¦", " \t"),
            ("- `文¦字`", ""),
            ("> ``文`¦字``", ""),
            (">     - 文¦", ">     "),
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', &format!("\n{prefix}¦")),
                "{input:?}"
            );
        }
        for input in [
            "```md\n- ¦文\n```",
            "~~~\n- [ ] ¦文",
            "```\n# ¦文",
            "> ```\n> - ¦文\n> ```",
            "```\n> ```\n- ¦文",
            "    - ¦文",
            "\t- ¦文",
            " \t- ¦文",
        ] {
            let (buffer, cursor) = source_cursor(input);
            assert_eq!(
                super::source_backspace_plan(
                    &buffer,
                    cursor,
                    &mut super::SourceContextCache::default()
                ),
                None,
                "{input:?}"
            );
        }
        assert_eq!(source_result("```\n```\n- x¦", true), "```\n```\n- x\n- ¦");
        assert_eq!(source_result("> ```\n- x¦", true), "> ```\n- x\n- ¦");
    }

    #[test]
    fn source_backspace_removes_only_the_visible_prefix_and_retains_content() {
        for (input, expected) in [
            ("- ¦内容", "¦内容"),
            ("* [x] ¦内容", "¦内容"),
            ("+ [X] ¦", "¦"),
            ("8) ¦内容\n99) keep", "¦内容\n99) keep"),
            ("  - ¦a\u{0301}", "  ¦a\u{0301}"),
            ("> - [ ] ¦文", "> ¦文"),
            ("> ¦引用", "¦引用"),
            ("  > ¦引用", "  ¦引用"),
            ("### ¦見出し", "¦見出し"),
        ] {
            assert_eq!(source_result(input, false), expected, "{input:?}");
        }
        assert_eq!(source_result("- a¦b", false), "- ¦b");
        assert_eq!(source_result("¦- text", false), "¦- text");
    }

    #[test]
    fn source_tables_and_html_breaks_are_ordinary_text() {
        for (input, enter, expected) in [
            ("| a¦ | b |\n|---|---|", true, "| a\n¦ | b |\n|---|---|"),
            ("a<br>¦b", true, "a<br>\n¦b"),
            ("a<br>¦b", false, "a<br¦b"),
            ("| a |¦ b |", false, "| a ¦ b |"),
            ("文🙂¦", false, "文¦"),
            ("a\u{0301}¦b", false, "¦b"),
        ] {
            assert_eq!(source_result(input, enter), expected, "{input:?}");
        }
    }

    #[test]
    fn source_selections_replace_exactly_the_selected_utf8_text() {
        for (text, range, expected) in [
            ("- 文🙂 tail", 2..9, "- \n tail"),
            ("- [x] 文", 0..6, "\n文"),
            ("```rust", 0..7, "\n"),
            ("2. 文\n99. untouched", 3..7, "2. \n99. untouched"),
        ] {
            for reversed in [false, true] {
                let mut buffer = Buffer::from_text(text);
                let cursor = Cursor {
                    offset: if reversed { range.start } else { range.end },
                    anchor: if reversed { range.end } else { range.start },
                };
                let mut context_cache = super::SourceContextCache::default();
                assert_eq!(
                    super::source_backspace_plan(&buffer, cursor, &mut context_cache),
                    None
                );
                let mut deleted = Buffer::from_text(buffer.text());
                let mut deletion_cursor = cursor;
                deletion_cursor.backspace(&mut deleted);
                assert_eq!(
                    deleted.text(),
                    format!("{}{}", &text[..range.start], &text[range.end..])
                );
                assert_eq!(deletion_cursor.offset, range.start);
                let plan = super::source_enter_plan(&buffer, cursor, &mut context_cache);
                assert_eq!(plan.range, range);
                assert_eq!(plan.cursor_offset, range.start + 1);
                assert_eq!(plan.text, "\n");
                buffer.replace(plan.range, &plan.text);
                assert_eq!(buffer.text(), expected);
            }
        }
    }

    #[test]
    fn source_input_context_distinguishes_block_and_inline_literals() {
        use super::SourceInputContext as C;
        for (input, expected) in [
            ("前¦🙂", C::Markdown),
            ("- `文¦字` tail", C::Code),
            ("``文`¦字``", C::Code),
            ("`$文¦字$`", C::Code),
            ("a $文¦字$ tail", C::Math),
            ("a $`文¦字`$ tail", C::Math),
            ("a \\(文¦字\\) tail", C::Math),
            ("a \\$文¦字$ tail", C::Markdown),
            ("`text`¦", C::Markdown),
            ("$text$¦", C::Markdown),
            ("a <b>¦text", C::Markdown),
            ("a <span title=\"文¦字>\">", C::Html),
            ("a <https://例.测试/文¦字>", C::Html),
            ("a <name@例.测试¦>", C::Html),
            ("[文](url(a¦b) \"title\")", C::Html),
            ("![文](<文¦字> \"title\")", C::Html),
            ("[id]: https://例/文¦字", C::Html),
            ("a <code>文¦字</code>", C::Html),
            ("a <span title=\"文¦字", C::Html),
            ("---\ntitle: 文¦字\n---", C::FrontMatter),
            ("\u{feff}---\n- 文¦字\n...", C::FrontMatter),
            ("---\nx: y\n---\n- 文¦字", C::Markdown),
            ("paragraph\n---\n- 文¦字", C::Markdown),
            ("<!--\n- 文¦字\n-->", C::Html),
            ("<?instruction\n- 文¦字\n?>", C::Html),
            ("<![CDATA[\n- 文¦字\n]]>", C::Html),
            ("<!DOCTYPE\n- 文¦字\n>", C::Html),
            ("<PrE>\n- 文¦字\n</pRE>", C::Html),
            ("<pre title=\"</pre>\">\n- 文¦字\n</pre>", C::Html),
            ("<pre title=\"first\n</pre>\">\n- 文¦字\n</pre>", C::Html),
            ("<div\n title=\"</div>\">\n- 文¦字\n</div>", C::Html),
            ("<div title=\"first\n</div>\">\n- 文¦字\n</div>", C::Html),
            ("<div\n title=\"x\">\n</div>\n- 文¦字", C::Markdown),
            ("<script>\n</scripture>\n- 文¦字\n</script>", C::Html),
            ("<div>\n<div>\n</div>\n\n- 文¦字\n</div>", C::Html),
            ("<div>\n- raw\n</div>\n- 文¦字", C::Markdown),
            ("<hr>\n- 文¦字\n\nnormal", C::Html),
            ("<hr>\n\n- 文¦字", C::Markdown),
            ("> - <div>\n>   - 文¦字\n>   </div>", C::Html),
            ("- ~~~\n  <div>文¦字\n  ~~~", C::Code),
            ("$$\n<div>文¦字\n$$", C::Math),
            ("---\n<div>文¦字\n---", C::FrontMatter),
        ] {
            let (buffer, cursor) = source_cursor(input);
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_input_context(&buffer, cursor.offset, &mut cache),
                expected,
                "{input:?}"
            );
            assert_eq!(
                super::source_offset_in_code_context(&buffer, cursor.offset, &mut cache),
                expected != C::Markdown,
                "{input:?}"
            );
        }
        // A partially typed inline opener is not itself a literal region.
        for input in [
            "`¦", "``¦", "$¦", "a \\(¦", "<¦", "a <di¦", "[x](¦", "\\`x¦`",
        ] {
            let (buffer, cursor) = source_cursor(input);
            assert_eq!(
                super::source_input_context(
                    &buffer,
                    cursor.offset,
                    &mut super::SourceContextCache::default()
                ),
                C::Markdown,
                "{input:?}"
            );
        }
    }

    #[test]
    fn source_html_tag_assistance_distinguishes_tags_from_literal_markup() {
        for (input, allowed) in [
            ("<u¦", true),
            ("<u¦></u>", true),
            ("文🙂 <u¦</u>", true),
            ("<div>\n<u¦", true),
            ("<div><u¦</u></div>", true),
            ("text <span><u¦</u></span>", true),
            ("<div>\n<span><u¦</u></span>\n</div>", true),
            ("> - <div>\n>   <u¦\n>   </div>", true),
            ("- parent\n    - <u¦", true),
            ("<!-- <u¦</u> -->", false),
            ("<!--\n<u¦</u>\n-->", false),
            ("text <!--\n<u¦</u>\n-->", false),
            ("<!DOCTYPE html [ '<u¦</u>' ]>", false),
            ("<!DOCTYPE html [\n<!ENTITY x 'value'>\n<u¦</u>\n]>", false),
            ("<![CDATA[ <u¦</u> ]]>", false),
            ("<?data <u¦</u> ?>", false),
            ("<script>const s = '<u¦</u>';</script>", false),
            ("<script>\nconst s = '<u¦</u>';\n</script>", false),
            ("<SCRIPT>\nconst s = '<u¦</u>';\n</SCRIPT>", false),
            (
                "<script>\n</scripture>\nconst s = '<u¦</u>';\n</script>",
                false,
            ),
            (
                "<style>\n.x::after { content: '<u¦</u>'; }\n</style>",
                false,
            ),
            ("<textarea>\n<u¦</u>\n</textarea>", false),
            ("<pre>\n<u¦</u>\n</pre>", false),
            ("<code><u¦</u></code>", false),
            ("text <code>\n<u¦</u>\n</code>", false),
            ("<div>\n<!--\n<u¦</u>\n-->\n</div>", false),
            (
                "<div>\n<script>\nconst s = '<u¦</u>';\n</script>\n</div>",
                false,
            ),
            ("<div>\n<pre>\n<u¦</u>\n</pre>\n</div>", false),
            ("<div>\n<code>\n<u¦</u>\n</code>\n</div>", false),
            ("<div title=\"<u¦</u>\">", false),
            ("<div\n title=\"<u¦</u>\">", false),
            ("<div title=\"文🙂\n<u¦</u>\">", false),
            ("text <span title=\"<u¦</u>\">", false),
            ("text <span title=\"first\n<u¦</u>\">", false),
            ("<div>\n<span title=\"first\n<u¦</u>\">\n</div>", false),
            ("> <div\n> title=\"<u¦</u>\">", false),
            ("> <div title=\"first\n> <u¦</u>\">", false),
            ("> <div>\n> <span\n> title=\"<u¦</u>\">\n> </div>", false),
            ("~~~\n<u¦</u>\n~~~", false),
            ("$$\n<u¦</u>\n$$", false),
            ("---\ntext: '<u¦</u>'\n---", false),
            ("    <u¦</u>", false),
            ("text `<u¦</u>`", false),
            ("text $<u¦</u>$", false),
            ("text \\(<u¦</u>\\)", false),
            ("[label](path/<u¦</u>)", false),
            ("[label](\n<u¦</u>)", false),
            ("[id]: https://example/<u¦</u>", false),
            ("<https://example/<u¦</u>>", false),
            ("<user@example/<u¦</u>>", false),
            ("https://example/<u¦</u>", false),
            ("text \\<u¦</u>", false),
            ("<!-- literal --> <u¦", true),
            ("<div><!-- literal --> <u¦</div>", true),
            ("<div>\n<!-- literal -->\n<u¦\n</div>", true),
            ("<script>\nx\n</script>\n<u¦", true),
            ("<div>\n<script>\nx\n</script>\n<u¦\n</div>", true),
            ("text <code>\nx\n</code>\n<u¦", true),
            ("text <span title=\"first\nlast\"> <u¦", true),
            ("text `<script>`\n<u¦", true),
            ("text $<script>$\n<u¦", true),
            ("~~~\n<script>\n~~~\n<u¦", true),
        ] {
            let (buffer, cursor) = source_cursor(input);
            let tag_start = buffer.text()[..cursor.offset].rfind('<').unwrap();
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_html_tag_assistance_allowed(&buffer, tag_start, &mut cache),
                allowed,
                "{input:?}"
            );
            let scanned = cache.scanned_lines;
            assert_eq!(
                super::source_html_tag_assistance_allowed(&buffer, tag_start, &mut cache),
                allowed,
                "hot {input:?}"
            );
            assert_eq!(cache.scanned_lines, scanned);
        }
    }

    #[test]
    fn source_html_tag_assistance_reuses_and_invalidates_literal_boundaries() {
        let prefix = "paragraph\n".repeat(4096);
        let (mut buffer, cursor) = source_cursor(&format!(
            "{prefix}<div>\n<script>\n{}const s = '<u¦</u>';\n</script>\n</div>",
            "literal\n".repeat(128)
        ));
        let tag_start = buffer.text()[..cursor.offset].rfind('<').unwrap();
        let line = buffer.offset_to_line_col(tag_start).0;
        let mut cache = super::SourceContextCache::default();
        assert!(!super::source_html_tag_assistance_allowed(
            &buffer, tag_start, &mut cache
        ));
        let scanned = cache.scanned_lines;
        assert_eq!(scanned, line);
        for _ in 0..32 {
            cache.invalidate_from(line);
            buffer.insert(buffer.line_end(line), "文🙂");
            assert!(!super::source_html_tag_assistance_allowed(
                &buffer, tag_start, &mut cache
            ));
        }
        assert_eq!(cache.scanned_lines, scanned);
        // Same byte length, different lexical state inside an ordinary div.
        let opener = buffer.line_start(4097);
        cache.invalidate_from(4097);
        buffer.replace(opener..opener + 8, "<span>  ");
        assert!(super::source_html_tag_assistance_allowed(
            &buffer, tag_start, &mut cache
        ));
        cache.invalidate_from(4097);
        buffer.replace(opener..opener + 8, "<script>");
        assert!(!super::source_html_tag_assistance_allowed(
            &buffer, tag_start, &mut cache
        ));
        assert_eq!(cache.lookahead_scanned_lines.get(), 0);
    }

    #[test]
    fn source_context_boundaries_separate_adjacent_literal_blocks() {
        for (text, expected) in [
            (
                "~~~\n(\n~~~\n~~~\n)\n~~~",
                vec![true, false, true, true, false, true],
            ),
            (
                "$$\n(\n$$\n$$\n)\n$$",
                vec![true, false, true, true, false, true],
            ),
            (
                "\\[\n(\n\\]\n\\[\n)\n\\]",
                vec![true, false, true, true, false, true],
            ),
            (
                "<pre>\n(\n</pre>\n<pre>\n)\n</pre>",
                vec![true, false, true, true, false, true],
            ),
            (
                "<!--\n(\n-->\n<!--\n)\n-->",
                vec![true, false, true, true, false, true],
            ),
            (
                "> - ~~~\n>   (\n>   ~~~\n> - ~~~\n>   )\n>   ~~~",
                vec![true, false, true, true, false, true],
            ),
            (
                "~~~\n~~~shorter-is-content\nbody\n~~~",
                vec![true, false, false, true],
            ),
            ("````\n```\nbody\n````", vec![true, false, false, true]),
            ("$$x$$\n\\[x\\]\ntext", vec![true, true, false]),
            ("---\nx: y\n---\ntext", vec![true, false, true, false]),
            ("text `<pre>`\nordinary", vec![false, false]),
            ("text $<pre>$\nordinary", vec![false, false]),
            (
                "<div>\n<script>\n(\n</script>\n<script>\n)\n</script>\n</div>",
                vec![true, true, false, true, true, false, true, true],
            ),
        ] {
            let buffer = Buffer::from_text(text);
            let mut cache = super::SourceContextCache::default();
            for (line, expected) in expected.into_iter().enumerate() {
                assert_eq!(
                    super::source_context_boundary_before(&buffer, line, &mut cache),
                    expected,
                    "line {line}: {text:?}"
                );
                let scanned = cache.scanned_lines;
                assert_eq!(
                    super::source_context_boundary_before(&buffer, line, &mut cache),
                    expected
                );
                assert_eq!(cache.scanned_lines, scanned);
            }
            assert!(super::source_context_boundary_before(
                &buffer,
                buffer.line_count(),
                &mut cache
            ));
        }
    }

    #[test]
    fn source_context_boundary_probe_reuses_deep_state_and_equal_length_edits() {
        let mut buffer = Buffer::from_text(&format!(
            "{}~~~\n(\n~~~\n~~~\n)\n~~~",
            "paragraph\n".repeat(4096)
        ));
        let mut cache = super::SourceContextCache::default();
        let line = 4099;
        assert!(super::source_context_boundary_before(
            &buffer, line, &mut cache
        ));
        let scanned = cache.scanned_lines;
        assert_eq!(scanned, line);
        for _ in 0..32 {
            assert!(super::source_context_boundary_before(
                &buffer, line, &mut cache
            ));
        }
        assert_eq!(cache.scanned_lines, scanned);
        cache.invalidate_from(line);
        let start = buffer.line_start(line);
        buffer.replace(start..start + 3, "xxx");
        assert!(!super::source_context_boundary_before(
            &buffer, line, &mut cache
        ));
        assert_eq!(cache.scanned_lines, scanned);
        cache.invalidate_from(line);
        buffer.replace(start..start + 3, "~~~");
        assert!(super::source_context_boundary_before(
            &buffer, line, &mut cache
        ));
        assert_eq!(cache.scanned_lines, scanned);
        assert_eq!(cache.lookahead_scanned_lines.get(), 0);
    }

    #[test]
    fn source_safety_probes_preserve_the_real_hot_context_and_closer_bound() {
        use super::SourceInputContext as C;
        let (buffer, cursor) = source_cursor("<div>\n<u¦\n</div>");
        let tag_start = cursor.offset - 2;
        let mut cache = super::SourceContextCache::default();
        assert_eq!(
            super::source_input_context(&buffer, cursor.offset, &mut cache),
            C::Html
        );
        let scanned = cache.scanned_lines;
        let before = cache.before.as_ref().unwrap().state.html.clone();
        let after = cache.after.as_ref().unwrap().state.html.clone();
        for _ in 0..32 {
            assert!(super::source_html_tag_assistance_allowed(
                &buffer, tag_start, &mut cache
            ));
            assert!(super::source_context_boundary_before(
                &buffer, 1, &mut cache
            ));
            assert_eq!(
                super::source_input_context(&buffer, cursor.offset, &mut cache),
                C::Html
            );
        }
        assert_eq!(cache.scanned_lines, scanned);
        assert!(cache.before.as_ref().unwrap().state.html == before);
        assert!(cache.after.as_ref().unwrap().state.html == after);
        assert_eq!(cache.lookahead_scanned_lines.get(), 0);
        assert!(!super::source_html_tag_assistance_allowed(
            &buffer,
            buffer.len(),
            &mut cache
        ));
    }

    #[test]
    fn source_context_before_excludes_openers_but_keeps_existing_literals() {
        use super::SourceInputContext as C;
        for (input, expected) in [
            ("¦```rust", C::Markdown),
            ("¦$$", C::Markdown),
            ("¦\\[", C::Markdown),
            ("¦---", C::Markdown),
            ("\u{feff}¦---", C::Markdown),
            ("¦<div>", C::Markdown),
            ("> - ¦~~~", C::Markdown),
            ("- > ¦$$", C::Markdown),
            ("前\n> ¦\\[", C::Markdown),
            ("- parent\n    - ¦```", C::Markdown),
            ("前🙂 ¦```", C::Markdown),
            ("    ¦$$", C::Code),
            ("~~~\n¦~~~", C::Code),
            ("~~~\n\t¦$$", C::Code),
            ("$$\n¦$$", C::Math),
            ("\\[\n¦\\]", C::Math),
            ("---\n¦---", C::FrontMatter),
            ("---\ntext: 文🙂¦$$\n---", C::FrontMatter),
            ("<pre>\n¦</pre>", C::Html),
            ("<!--\n¦-->", C::Html),
            ("<div>\n¦</div>", C::Html),
            ("> - ~~~\n>   ¦$$", C::Code),
            ("> - $$\n>   ¦~~~", C::Math),
            ("- > \\[\n  > ¦```", C::Math),
            ("- <div>\n  ¦```", C::Html),
            ("> <pre>\n> ¦$$", C::Html),
            ("~~~\n~~~\n¦$$", C::Markdown),
            ("---\nx: true\n---\n¦```", C::Markdown),
            ("<div>\n</div>\n¦$$", C::Markdown),
            ("> ~~~\n¦$$", C::Markdown),
            ("```rust¦suffix", C::Code),
        ] {
            let (buffer, cursor) = source_cursor(input);
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                expected,
                "{input:?}"
            );
            // Only lines strictly before the insertion point are cached/scanned.
            assert_eq!(
                cache.scanned_lines,
                buffer.offset_to_line_col(cursor.offset).0,
                "{input:?}"
            );
            assert_eq!(cache.lookahead_scanned_lines.get(), 0);
        }
    }

    #[test]
    fn source_context_before_uses_only_the_current_inline_prefix() {
        use super::SourceInputContext as C;
        for (input, expected) in [
            ("前 `文`¦$$", C::Markdown),
            ("前 $文$¦```", C::Markdown),
            ("前 \\(文\\)¦$$", C::Markdown),
            ("前 ¦`文`", C::Markdown),
            ("前 ¦$文$", C::Markdown),
            ("前 `¦", C::Markdown),
            ("前 $¦", C::Markdown),
            ("[文](url(文🙂¦$$))", C::Html),
            ("前 <span title=\"文🙂¦$$\">", C::Html),
        ] {
            let (buffer, cursor) = source_cursor(input);
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                expected,
                "{input:?}"
            );
            assert_eq!(cache.scanned_lines, 0);
        }
    }

    #[test]
    fn source_context_before_reuses_deep_checkpoints_and_preserves_real_line_state() {
        use super::SourceInputContext as C;
        let prefix = "paragraph\n".repeat(4096);
        let (mut buffer, cursor) =
            source_cursor(&format!("{prefix}> - ¦```rust\n>   body\n>   ```"));
        let mut cache = super::SourceContextCache::default();
        assert_eq!(
            super::source_input_context_before(&buffer, cursor.offset, &mut cache),
            C::Markdown
        );
        let scanned = cache.scanned_lines;
        assert_eq!(scanned, 4096);
        for _ in 0..64 {
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                C::Markdown
            );
        }
        assert_eq!(cache.scanned_lines, scanned);
        assert_eq!(
            super::source_input_context(&buffer, cursor.offset, &mut cache),
            C::Code
        );
        assert_eq!(cache.scanned_lines, scanned + 1);
        let opener_cursor = Cursor {
            offset: buffer.line_end(4096),
            anchor: buffer.line_end(4096),
        };
        for _ in 0..32 {
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                C::Markdown
            );
            assert_eq!(
                super::source_input_context(&buffer, cursor.offset, &mut cache),
                C::Code
            );
        }
        assert_eq!(cache.scanned_lines, scanned + 1);
        assert_eq!(
            super::source_enter_plan(&buffer, opener_cursor, &mut cache).text,
            "\n>   "
        );
        assert_eq!(cache.scanned_lines, scanned + 1);
        // Equal-length edits preserve the exact boundary before the edited row.
        cache.invalidate_from(4096);
        buffer.replace(cursor.offset..cursor.offset + 3, "$$ ");
        assert_eq!(
            super::source_input_context_before(&buffer, cursor.offset, &mut cache),
            C::Markdown
        );
        assert_eq!(cache.scanned_lines, scanned + 1);
        assert_eq!(
            super::source_input_context(&buffer, cursor.offset, &mut cache),
            C::Math
        );
        assert_eq!(cache.scanned_lines, scanned + 2);
        assert!(
            cache.checkpoints.len()
                <= buffer.line_count() / super::SOURCE_CONTEXT_CHECKPOINT_LINES + 1
        );
    }

    #[test]
    fn source_context_before_keeps_deep_literal_boundaries_hot_across_local_edits() {
        use super::SourceInputContext as C;
        for (open, kind) in [
            ("~~~", C::Code),
            ("$$", C::Math),
            ("---", C::FrontMatter),
            ("<pre>", C::Html),
        ] {
            let (mut buffer, cursor) =
                source_cursor(&format!("{open}\n{}¦$$", "literal\n".repeat(4096)));
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                kind,
                "{open}"
            );
            let scanned = cache.scanned_lines;
            assert_eq!(scanned, 4097);
            for _ in 0..32 {
                cache.invalidate_from(4097);
                buffer.insert(buffer.len(), "文🙂");
                assert_eq!(
                    super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                    kind,
                    "{open}"
                );
            }
            assert_eq!(cache.scanned_lines, scanned);
            assert_eq!(cache.lookahead_scanned_lines.get(), 0);
            // Changing an earlier opener invalidates the boundary, even if its
            // byte length and the insertion point are unchanged.
            cache.invalidate_from(0);
            buffer.replace(0..open.len(), &"x".repeat(open.len()));
            assert_eq!(
                super::source_input_context_before(&buffer, cursor.offset, &mut cache),
                C::Markdown,
                "{open}"
            );
            assert_eq!(cache.scanned_lines, scanned * 2);
        }
    }

    #[test]
    fn source_tasks_accept_ordered_markers_tabs_and_parser_spacing() {
        for (input, expected) in [
            ("2. [x] 文¦\n99. keep", "2. [x] 文\n3. [ ] ¦\n99. keep"),
            ("09)   [X]\t文¦", "09)   [X]\t文\n10)   [ ]\t¦"),
            ("-\t[x]\t文¦", "-\t[x]\t文\n-\t[ ]\t¦"),
            ("+   [x]  文¦", "+   [x]  文\n+   [ ]  ¦"),
            ("> 8.\t[ ]  文¦", "> 8.\t[ ]  文\n> 9.\t[ ]  ¦"),
            ("12. [x] ¦", "\n¦"),
            ("- [x]¦", "\n¦"),
            ("- [not] 文¦", "- [not] 文\n- ¦"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
        for (input, expected) in [
            ("2. [x] ¦文", "¦文"),
            ("09)   [X]\t¦文", "¦文"),
            ("> -\t[ ]  ¦文", "> ¦文"),
            ("-   [x] ¦文", "¦文"),
        ] {
            assert_eq!(source_result(input, false), expected, "{input:?}");
        }
    }

    #[test]
    fn source_task_variants_agree_with_the_markdown_parser() {
        for text in [
            "2. [x] 文",
            "09)   [X]\t文",
            "-\t[x]\t文",
            "+   [x]  文",
            "> 8.\t[ ]  文",
        ] {
            assert!(
                pulldown_cmark::Parser::new_ext(text, pulldown_cmark::Options::ENABLE_TASKLISTS)
                    .any(|event| matches!(event, pulldown_cmark::Event::TaskListMarker(_))),
                "{text:?}"
            );
            let prefix = super::source_list_prefix(text).expect("parser-recognized task prefix");
            assert!(prefix.continuation.contains("[ ]"), "{text:?}");
            assert_eq!(&text[prefix.end..], "文");
        }
    }

    #[test]
    fn source_backspace_rolls_back_headings_inside_quotes_and_lists_only() {
        for (input, expected) in [
            ("> ### ¦文", "> ¦文"),
            ("> > ##\t¦文", "> > ¦文"),
            ("- ## ¦文", "- ¦文"),
            ("> 1. ###  ¦文", "> 1. ¦文"),
            ("- > # ¦文", "- > ¦文"),
            ("- parent\n    - [x] ### ¦文", "- parent\n    - [x] ¦文"),
        ] {
            assert_eq!(source_result(input, false), expected, "{input:?}");
        }
        for input in [
            "---\n### ¦文\n---",
            "<div>\n- ### ¦文\n</div>",
            "> ~~~\n> ### ¦文\n> ~~~",
            "$$\n### ¦文\n$$",
        ] {
            let (buffer, cursor) = source_cursor(input);
            assert!(
                super::source_backspace_plan(
                    &buffer,
                    cursor,
                    &mut super::SourceContextCache::default()
                )
                .is_none(),
                "{input:?}"
            );
        }
    }

    #[test]
    fn source_math_enter_closes_only_unclosed_openers_and_keeps_containers() {
        for (input, expected) in [
            ("$$¦", "$$\n¦\n$$"),
            ("$$x +¦", "$$x +\n¦\n$$"),
            ("\\[¦", "\\[\n¦\n\\]"),
            ("> $$¦", "> $$\n> ¦\n> $$"),
            ("- \\[¦", "- \\[\n  ¦\n  \\]"),
            ("> 1. $$¦", "> 1. $$\n>    ¦\n>    $$"),
            ("$$¦\nx\n$$", "$$\n¦\nx\n$$"),
            ("\\[¦\nx\n\\]", "\\[\n¦\nx\n\\]"),
            ("$$x$$¦", "$$x$$\n¦"),
            ("\\[x\\]¦", "\\[x\\]\n¦"),
            ("$$\nx\n$$¦", "$$\nx\n$$\n¦"),
            ("$$\n\\[¦\n$$", "$$\n\\[\n¦\n$$"),
            ("~~~\n$$¦\n~~~", "~~~\n$$\n¦\n~~~"),
            ("- $$¦\n- next", "- $$\n  ¦\n- next"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_front_matter_enter_assists_yaml_not_markdown() {
        for (input, expected) in [
            ("---¦", "---\n¦\n---"),
            ("\u{feff}---¦", "\u{feff}---\n¦\n---"),
            ("---¦\ntitle: x\n---", "---\n¦\ntitle: x\n---"),
            ("---¦\nx: y\n...", "---\n¦\nx: y\n..."),
            ("---\nchild:¦\n---", "---\nchild:\n  ¦\n---"),
            (
                "---\n  child: # comment¦\n---",
                "---\n  child: # comment\n    ¦\n---",
            ),
            (
                "---\nitems:\n  - 文¦\n---",
                "---\nitems:\n  - 文\n  - ¦\n---",
            ),
            (
                "---\nitems:\n  - key:¦\n---",
                "---\nitems:\n  - key:\n      ¦\n---",
            ),
            ("---\ntext: |-¦\n---", "---\ntext: |-\n  ¦\n---"),
            ("---\ntext: >2-¦\n---", "---\ntext: >2-\n  ¦\n---"),
            ("---\ntext: |4¦\n---", "---\ntext: |4\n    ¦\n---"),
            ("---\n- key: |4¦\n---", "---\n- key: |4\n      ¦\n---"),
            ("---\n- |-¦\n---", "---\n- |-\n  ¦\n---"),
            ("---\n1. plain¦\n---", "---\n1. plain\n¦\n---"),
            (
                "---\ntext: |\n  - [x] 文¦\n---",
                "---\ntext: |\n  - [x] 文\n  ¦\n---",
            ),
            (
                "---\ntext: |\n  key:¦\n---",
                "---\ntext: |\n  key:\n  ¦\n---",
            ),
            (
                "---\ntext: plain\n  - 文¦\n---",
                "---\ntext: plain\n  - 文\n  ¦\n---",
            ),
            (
                "---\ntext: \"first\n  - 文¦\n  last\"\n---",
                "---\ntext: \"first\n  - 文\n  ¦\n  last\"\n---",
            ),
            (
                "---\ntext: 'first\n  - 文¦\n  last'\n---",
                "---\ntext: 'first\n  - 文\n  ¦\n  last'\n---",
            ),
            (
                "---\ntext: \"key: >\"¦\n---",
                "---\ntext: \"key: >\"\n¦\n---",
            ),
            (
                "---\nurl: https://例.test/a:¦\n---",
                "---\nurl: https://例.test/a:\n¦\n---",
            ),
            (
                "---\nflow: [\n  - text¦\n]\n---",
                "---\nflow: [\n  - text\n  ¦\n]\n---",
            ),
            ("---\n- [x] 文¦\n---", "---\n- [x] 文\n- ¦\n---"),
            ("---\n> quote¦\n---", "---\n> quote\n¦\n---"),
            ("---\n# heading¦\n---", "---\n# heading\n¦\n---"),
            ("---\n~~~¦\n---", "---\n~~~\n¦\n---"),
            ("---\n$$¦\n---", "---\n$$\n¦\n---"),
            ("---\n---¦", "---\n---\n¦"),
            ("text\n---¦", "text\n---\n¦"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_html_enter_never_continues_markdown_inside_literal_blocks() {
        for (input, prefix) in [
            ("<div>\n- [x] 文¦\n</div>", ""),
            ("<div>\n\n- 文¦\n</div>", ""),
            ("<pre>\n  - 文¦\n</pre>", "  "),
            ("<!--\n- 文¦\n-->", ""),
            ("<script>\n  {¦}\n</script>", "  "),
            ("> <div>\n> - 文¦\n> </div>", "> "),
            ("- <div>\n  - 文¦\n  </div>", "  "),
            ("<div>\n~~~¦\n</div>", ""),
            ("<div\n title=\"</div>\">\n- 文¦\n</div>", ""),
            ("<pre title=\"</pre>\">\n- 文¦\n</pre>", ""),
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace('¦', &format!("\n{prefix}¦")),
                "{input:?}"
            );
        }
        assert_eq!(
            source_result("<div>\n~~~\n</div>\n- 文¦", true),
            "<div>\n~~~\n</div>\n- 文\n- ¦"
        );
    }

    #[test]
    fn source_code_enter_preserves_indentation_and_expands_paired_braces() {
        for (input, expected) in [
            ("~~~rs\n    call();¦\n~~~", "~~~rs\n    call();\n    ¦\n~~~"),
            ("~~~rs\n\tcall();¦\n~~~", "~~~rs\n\tcall();\n\t¦\n~~~"),
            ("~~~rs\n  {¦}\n~~~", "~~~rs\n  {\n      ¦\n  }\n~~~"),
            ("~~~rs\n\t{¦}\n~~~", "~~~rs\n\t{\n\t\t¦\n\t}\n~~~"),
            ("~~~rs\n  [¦  ]\n~~~", "~~~rs\n  [\n      ¦\n  ]\n~~~"),
            (
                "> - ~~~rs\n>   {¦}\n>   ~~~",
                "> - ~~~rs\n>   {\n>       ¦\n>   }\n>   ~~~",
            ),
            ("~~~rs\nif ready {¦\n~~~", "~~~rs\nif ready {\n    ¦\n~~~"),
            ("    {¦}", "    {\n        ¦\n    }"),
            ("- `x{¦}`", "- `x{\n¦}`"),
        ] {
            assert_eq!(source_result(input, true), expected, "{input:?}");
        }
    }

    #[test]
    fn source_literal_cache_invalidates_equal_length_edits_and_keeps_hot_boundaries() {
        use super::SourceInputContext as C;
        for (open, replacement, close, kind) in [
            ("---", "xxx", "---", C::FrontMatter),
            ("<pre>", "xxxxx", "</pre>", C::Html),
            ("<div>", "xxxxx", "</div>", C::Html),
            ("<!--", "xxxx", "-->", C::Html),
            ("$$", "xx", "$$", C::Math),
            ("~~~", "xxx", "~~~", C::Code),
        ] {
            let mut buffer = Buffer::from_text(&format!(
                "{open}\n{}- 文🙂\n{close}",
                "literal\n".repeat(512)
            ));
            let mut cache = super::SourceContextCache::default();
            cache.markdown_decorations = Some(vec![
                crate::markdown::LineDecoration::default();
                buffer.line_count()
            ]);
            let line = 513;
            let query = |buffer: &Buffer, cache: &mut super::SourceContextCache| {
                super::source_input_context(buffer, buffer.line_end(line), cache)
            };
            assert_eq!(query(&buffer, &mut cache), kind, "{open}");
            let scanned = cache.scanned_lines;
            for _ in 0..32 {
                assert_eq!(query(&buffer, &mut cache), kind);
            }
            assert_eq!(cache.scanned_lines, scanned);
            for _ in 0..16 {
                cache.invalidate_from(line);
                buffer.insert(buffer.line_end(line), "文字");
                assert_eq!(query(&buffer, &mut cache), kind);
            }
            assert_eq!(cache.scanned_lines, scanned + 16);
            cache.invalidate_from(0);
            buffer.replace(0..open.len(), replacement);
            assert_eq!(query(&buffer, &mut cache), C::Markdown, "{open}");
            cache.invalidate_from(0);
            buffer.replace(0..open.len(), open);
            assert_eq!(query(&buffer, &mut cache), kind, "{open}");
            cache.invalidate_from(line);
            buffer.insert(buffer.line_start(line), "\n");
            assert_eq!(
                super::source_input_context(&buffer, buffer.line_end(line + 1), &mut cache),
                kind
            );
            assert!(
                cache.checkpoints.len()
                    <= buffer.line_count() / super::SOURCE_CONTEXT_CHECKPOINT_LINES + 1
            );
        }
    }

    #[test]
    fn source_literal_closer_edits_invalidate_later_markdown_context() {
        use super::SourceInputContext as C;
        for (open, close, replacement, kind) in [
            ("---", "---", "xxx", C::FrontMatter),
            ("<pre>", "</pre>", "xxxxxx", C::Html),
            ("<div>", "</div>", "xxxxxx", C::Html),
            ("<!--", "-->", "xxx", C::Html),
        ] {
            let mut buffer = Buffer::from_text(&format!("{open}\n文🙂\n{close}\n- after"));
            let mut cache = super::SourceContextCache::default();
            assert_eq!(
                super::source_input_context(&buffer, buffer.len(), &mut cache),
                C::Markdown
            );
            let start = buffer.line_start(2);
            cache.invalidate_from(2);
            buffer.replace(start..start + close.len(), replacement);
            assert_eq!(
                super::source_input_context(&buffer, buffer.len(), &mut cache),
                kind,
                "{open}"
            );
            cache.invalidate_from(2);
            buffer.replace(start..start + close.len(), close);
            assert_eq!(
                super::source_input_context(&buffer, buffer.len(), &mut cache),
                C::Markdown,
                "{open}"
            );
        }
    }

    #[test]
    fn source_inline_cache_invalidates_same_length_delimiters_and_handles_unicode_boundaries() {
        use super::SourceInputContext as C;
        for (open, close, replacement, kind) in [
            ("`", "`", "x", C::Code),
            ("$", "$", "x", C::Math),
            ("<b>", "</b>", "xxx", C::Html),
        ] {
            let prefix = "paragraph\n".repeat(128);
            let mut buffer = Buffer::from_text(&format!("{prefix}前 {open}文🙂{close} tail"));
            let mut cache = super::SourceContextCache::default();
            let offset = buffer.text().find('🙂').unwrap();
            assert_eq!(
                super::source_input_context(&buffer, offset, &mut cache),
                if kind == C::Html { C::Markdown } else { kind }
            );
            let marker = buffer.text().find(open).unwrap();
            let query_offset = if kind == C::Html { marker + 2 } else { offset };
            assert_eq!(
                super::source_input_context(&buffer, query_offset, &mut cache),
                kind
            );
            let scanned = cache.scanned_lines;
            cache.invalidate_from(128);
            buffer.replace(marker..marker + open.len(), replacement);
            assert_eq!(
                super::source_input_context(&buffer, query_offset, &mut cache),
                C::Markdown
            );
            assert_eq!(cache.scanned_lines, scanned + 1);
            for (offset, _) in buffer.text().char_indices().skip(prefix.chars().count()) {
                super::source_input_context(&buffer, offset, &mut cache);
            }
            assert_eq!(cache.scanned_lines, scanned + 1);
        }
    }

    #[test]
    fn source_opening_enter_bounds_lookahead_without_cooling_the_cache() {
        use super::SourceInputContext as C;
        for (open, prefix, kind) in [
            ("~~~", "", C::Code),
            ("- > ~~~", "  > ", C::Code),
            ("$$", "", C::Math),
            ("---", "", C::FrontMatter),
        ] {
            let buffer = Buffer::from_text(&format!(
                "{open}\n{}",
                format!("{prefix}literal\n").repeat(2048)
            ));
            let mut cache = super::SourceContextCache::default();
            let cursor = Cursor {
                offset: open.len(),
                anchor: open.len(),
            };
            assert_eq!(
                super::source_enter_plan(&buffer, cursor, &mut cache).text,
                format!("\n{prefix}")
            );
            assert_eq!(cache.scanned_lines, 1);
            assert_eq!(
                cache.lookahead_scanned_lines.get(),
                super::SOURCE_CLOSER_LOOKAHEAD_LINES
            );
            assert_eq!(
                super::source_input_context(&buffer, buffer.line_end(1), &mut cache),
                kind
            );
            assert_eq!(cache.scanned_lines, 2);
        }
    }

    #[test]
    fn source_tables_links_and_literal_content_are_never_reformatted() {
        for input in [
            "| a¦ | b |\n| --- | :---: |\n| 文 | 🙂 |",
            "- [label](https://例/文¦字)",
            "> `literal¦`",
            "---\ntext: |\n  | a¦ | b |\n---",
            "<div>\n| a¦ | b |\n</div>",
        ] {
            assert_eq!(
                source_result(input, true),
                input.replace(
                    '¦',
                    if input.contains("text: |") {
                        "\n  ¦"
                    } else {
                        "\n¦"
                    }
                ),
                "{input:?}"
            );
        }
        for input in ["(¦)", "[¦]", "{¦}", "**¦**", "[文](url¦)"] {
            let (buffer, cursor) = source_cursor(input);
            assert!(
                super::source_backspace_plan(
                    &buffer,
                    cursor,
                    &mut super::SourceContextCache::default()
                )
                .is_none()
            );
        }
    }

    #[test]
    fn source_keeps_generic_paired_delimiter_deletion_even_in_code() {
        for (input, expected) in [
            ("(¦)", "¦"),
            ("[[¦]]", "¦"),
            ("文「¦」字", "文¦字"),
            ("```\n{¦}\n```", "```\n¦\n```"),
        ] {
            assert_eq!(source_result(input, false), expected);
        }
        let cursor = Cursor {
            offset: 1,
            anchor: 0,
        };
        assert_eq!(super::auto_paired_backspace_range("()", cursor), None);
        assert_eq!(paired_delimiter_at("文", 3, "（"), Some(("（", "）")));
    }

    #[test]
    fn bare_fences_autocomplete_on_enter_without_duplicating_a_closer() {
        for (text, closer) in [
            ("```", "```"),
            ("  ```  ", "```"),
            ("````", "````"),
            ("~~~", "~~~"),
        ] {
            assert_eq!(
                super::code_fence_enter_closer(text, 0, false).as_deref(),
                Some(closer)
            );
        }
        assert_eq!(
            super::code_fence_enter_closer("```rust", 0, false),
            Some("```".into())
        );
        assert_eq!(
            super::code_fence_enter_closer("```rust\ncode\n```", 0, false),
            None
        );
        assert_eq!(
            super::code_fence_enter_closer("```\ncode\n```", 2, false),
            None
        );
        assert_eq!(super::code_fence_enter_closer("```\nbody", 1, false), None);
    }

    #[test]
    fn pending_fence_gets_its_own_closer_before_existing_blocks() {
        let text = "before\n\n```\n\n```rust\nlet value = 1;\n```\n";
        let closer = super::code_fence_enter_closer(text, 2, true).unwrap();
        let mut buffer = Buffer::from_text(text);
        let mut cursor = crate::cursor::Cursor::new();
        cursor.move_to(buffer.line_end(2), &buffer);
        let body_offset = cursor.offset + 1;
        cursor.insert(&mut buffer, &format!("\n\n{closer}"));
        cursor.move_to(body_offset, &buffer);
        assert_eq!(buffer.line_content(3), "");
        assert_eq!(buffer.offset_to_line_col(cursor.offset), (3, 0));
        let decorations = crate::markdown::parse_decorations(buffer.text());
        assert_eq!(
            decorations[4].block_type,
            crate::markdown::BlockType::CodeBlockFence
        );
        assert_eq!(decorations[6].code_language.as_deref(), Some("rust"));
    }

    #[test]
    fn slash_in_code_is_literal_text() {
        for content in ["/", "    /", "\t/"] {
            assert!(!super::slash_menu_trigger(content, content.len(), true));
        }
        assert!(super::slash_menu_trigger("/", 1, false));
        assert!(super::slash_menu_trigger("  /", 3, false));
        assert!(!super::slash_menu_trigger("text/", 5, false));
        assert!(!super::slash_menu_trigger("/ text", 1, false));
        assert!(!super::slash_menu_trigger(" / ", 2, false));
    }

    #[test]
    fn slash_query_only_tracks_a_blank_markdown_line() {
        let query = super::slash_menu_query;
        assert_eq!(
            query("previous\n  /todo", 11, 16, true, false),
            Some("todo")
        );
        assert_eq!(query("\t/不存在", 0, 11, true, false), None); // not at the slash
        assert_eq!(query("text/todo", 4, 9, true, false), None);
        assert_eq!(query("/todo", 0, 5, false, false), None);
        assert_eq!(query("/todo", 0, 5, true, true), None);
        assert_eq!(query("/todo\nnext", 0, 10, true, false), None);
        assert_eq!(query("/todo", 0, 0, true, false), None);
        assert_eq!(query("/文", 0, 2, true, false), None); // partial UTF-8 character
        assert_eq!(query(" /xyz", 1, 5, true, false), Some("xyz"));
        assert_eq!(query("\t/文", 1, 5, true, false), Some("文"));
    }
    use crate::buffer::Buffer;

    use super::{clamp_ime_offset, missing_wiki_link_closer, paired_delimiter_at};

    #[test]
    fn wiki_link_closer_only_fills_missing_brackets() {
        assert_eq!(missing_wiki_link_closer("[[", 2), "]]");
        assert_eq!(missing_wiki_link_closer("[[]", 2), "]");
        assert_eq!(missing_wiki_link_closer("[[]]", 2), "");
    }

    #[test]
    fn paired_delimiter_at_does_not_pair_markdown_syntax_delimiters() {
        assert_eq!(paired_delimiter_at("", 0, "`"), None);
        assert_eq!(paired_delimiter_at("foo", 3, "_"), None);
        assert_eq!(paired_delimiter_at("foo ", 4, "_"), None);
        assert_eq!(paired_delimiter_at("*", 1, "*"), None);
        assert_eq!(paired_delimiter_at("", 0, "~"), None);
        assert_eq!(paired_delimiter_at("", 0, "+"), None);
        assert_eq!(paired_delimiter_at("", 0, "="), None);
    }

    #[test]
    fn paired_delimiter_at_avoids_commonmark_autolink_and_html_conflicts() {
        assert_eq!(paired_delimiter_at("", 0, "<"), None);
        assert_eq!(paired_delimiter_at("see ", 4, "<"), Some(("<", ">")));
        assert_eq!(paired_delimiter_at("see ", 4, "'"), Some(("'", "'")));
        assert_eq!(paired_delimiter_at("word", 4, "'"), None);
    }

    #[test]
    fn paired_delimiter_at_covers_markdown_extension_delimiters() {
        assert_eq!(paired_delimiter_at("", 0, "("), Some(("(", ")")));
        assert_eq!(paired_delimiter_at("", 0, "{"), Some(("{", "}")));
        assert_eq!(paired_delimiter_at("", 0, "［"), Some(("［", "］")));
        assert_eq!(paired_delimiter_at("", 0, "【"), Some(("【", "】")));
        assert_eq!(paired_delimiter_at("", 0, "＂"), Some(("＂", "＂")));
        assert_eq!(paired_delimiter_at("", 0, "＇"), Some(("＇", "＇")));
    }

    #[test]
    fn clamp_ime_offset_snaps_into_grapheme_boundary() {
        let buffer = Buffer::from_text("a\u{0301}b");
        let combining_boundary = buffer
            .text()
            .char_indices()
            .nth(1)
            .map(|(idx, _)| idx)
            .expect("combining mark boundary");

        assert_eq!(clamp_ime_offset(&buffer, combining_boundary, 0), 0);
    }

    #[test]
    fn clamp_ime_offset_saturates_negative_delta() {
        let buffer = Buffer::from_text("abc");

        assert_eq!(clamp_ime_offset(&buffer, 1, -10), 0);
    }
}
