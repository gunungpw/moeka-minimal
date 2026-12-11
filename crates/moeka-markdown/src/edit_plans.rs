//! Pure source edit plans. Cell callers supply only renderer-accepted fragments;
//! no plan can consume a pipe or mistake an opaque/escaped `<br>` for a line.
use std::ops::Range;

use moeka_text::{buffer::Buffer, cursor::Cursor};

use crate::markdown::{self, BlockType};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    /// Byte offset relative to the replacement start, after this edit.
    pub caret: usize,
    /// Preserve the current number, and bytes to look back from the caret.
    /// Empty-item exit normalizes the cleared fragment, not the new blank one.
    pub normalize: Option<(bool, usize)>,
}

impl Edit {
    pub fn new(range: Range<usize>, text: String) -> Self {
        let caret = text.len();
        Self {
            range,
            text,
            caret,
            normalize: None,
        }
    }

    pub fn translated(mut self, start: usize) -> Self {
        self.range = self.range.start + start..self.range.end + start;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteAction {
    Backward,
    Forward,
    Word { backwards: bool },
    LineBoundary { to_start: bool, kill: bool },
    Line,
}

pub fn deletion_ranges(plans: &[(Cursor, bool, Edit)]) -> Vec<Range<usize>> {
    let mut ranges: Vec<_> = plans
        .iter()
        .map(|(_, _, e)| e.range.clone())
        .filter(|r| !r.is_empty())
        .collect();
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut().filter(|last| range.start <= last.end) {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

#[cfg(test)]
pub fn apply_deletions(
    buffer: &mut Buffer,
    plans: &[(Cursor, bool, Edit)],
) -> Vec<(Cursor, bool, Option<(bool, usize)>)> {
    let ranges = deletion_ranges(plans);
    let replacements: Vec<_> = ranges
        .into_iter()
        .map(|range| (range, String::new()))
        .collect();
    apply_deletions_with_replacements(buffer, plans, &replacements)
}

pub fn apply_deletions_with_replacements(
    buffer: &mut Buffer,
    plans: &[(Cursor, bool, Edit)],
    replacements: &[(Range<usize>, String)],
) -> Vec<(Cursor, bool, Option<(bool, usize)>)> {
    for (range, text) in replacements.iter().rev() {
        buffer.replace(range.clone(), text);
    }
    let remap = |offset: usize| {
        let mut delta = 0isize;
        for (range, text) in replacements {
            if offset >= range.end {
                delta += text.len() as isize - range.len() as isize;
            } else if offset >= range.start {
                return buffer.clamp_offset(
                    (range.start as isize + delta).max(0) as usize
                        + (offset - range.start).min(text.len()),
                );
            } else {
                break;
            }
        }
        buffer.clamp_offset(offset.saturating_add_signed(delta))
    };
    plans
        .iter()
        .map(|(cursor, primary, edit)| {
            let cursor = if edit.range.is_empty() {
                Cursor {
                    offset: remap(cursor.offset),
                    anchor: remap(cursor.anchor),
                }
            } else {
                let offset = remap(edit.range.start);
                Cursor {
                    offset,
                    anchor: offset,
                }
            };
            (cursor, *primary, edit.normalize)
        })
        .collect()
}

/// Use ordinary pairing policy, but with no preceding pipe, previous fragment,
/// or following cell leaking into the line-start/adjacent-character context.
fn list_prefix(source: &str, kind: &BlockType) -> usize {
    match kind {
        BlockType::TaskList(_) => task_prefix_len(source),
        BlockType::UnorderedList if ["- ", "* ", "+ "].iter().any(|p| source.starts_with(p)) => 2,
        BlockType::OrderedList => markdown::ordered_list_prefix_len(source),
        _ => 0,
    }
}

fn indent_step(kind: &BlockType, source: &str) -> Option<usize> {
    match kind {
        BlockType::OrderedList => Some(3),
        BlockType::TaskList(_) => {
            let (_, body) = markdown::split_continuation_prefix(source);
            Some(if markdown::ordered_list_prefix_len(body) > 0 {
                3
            } else {
                2
            })
        }
        BlockType::UnorderedList => Some(2),
        _ => None,
    }
}

/// The same marker/outdent policy as ordinary Enter. `range` and `selection`
/// are in one coordinate space; the caller chooses a physical or semantic line.
pub fn enter(
    source: &str,
    range: Range<usize>,
    kind: &BlockType,
    selection: Range<usize>,
    caret: usize,
    newline: &str,
) -> Edit {
    let line = &source[range.clone()];
    let quote = markdown::blockquote_prefix_len(line);
    let (whitespace, trimmed) = markdown::split_continuation_prefix(line);
    let indent = whitespace.len();
    let prefix = list_prefix(trimmed, kind);
    if prefix > 0 && caret >= range.start + indent + prefix {
        if line[indent + prefix..].trim().is_empty() {
            let mut edit = if indent > quote {
                let step = indent_step(kind, line).unwrap().min(indent - quote);
                Edit::new(
                    range,
                    format!(
                        "{}{}{}",
                        &line[..quote],
                        " ".repeat(indent - quote - step),
                        &line[indent..]
                    ),
                )
            } else {
                Edit::new(range, format!("{}{newline}", &line[..quote]))
            };
            edit.normalize = (matches!(kind, BlockType::OrderedList)
                || (matches!(kind, BlockType::TaskList(_))
                    && markdown::ordered_list_prefix_len(trimmed) > 0))
                .then_some((false, if indent > quote { 0 } else { newline.len() }));
            return edit;
        }
        let marker = match kind {
            BlockType::TaskList(_) => {
                task_list_continuation(trimmed)
                    .expect("task fragment has a valid prefix")
                    .0
            }
            BlockType::OrderedList => {
                // Read digits, not `prefix - 2`: accepted prefixes can use `)`
                // or multiple spaces/tabs. Continuations use the ordinary `. `.
                let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
                let number = trimmed[..digits].parse::<u32>().unwrap_or(1);
                format!("{}. ", number.saturating_add(1))
            }
            _ => trimmed[..prefix].to_string(),
        };
        let mut edit = Edit::new(selection, format!("{newline}{whitespace}{marker}"));
        if matches!(kind, BlockType::OrderedList)
            || (matches!(kind, BlockType::TaskList(_))
                && markdown::ordered_list_prefix_len(trimmed) > 0)
        {
            edit.normalize = Some((true, 0));
        }
        return edit;
    }
    if matches!(kind, BlockType::Blockquote) && quote > 0 && caret >= range.start + quote {
        return if line[quote..].trim().is_empty() {
            Edit::new(range, newline.to_string())
        } else {
            Edit::new(selection, format!("{newline}{}", &line[..quote]))
        };
    }
    Edit::new(selection, newline.to_string())
}

pub fn apply_prefix_edits(
    buffer: &mut Buffer,
    cursors: &mut [(Cursor, bool)],
    mut edits: Vec<Edit>,
) {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.text == b.text);
    for edit in edits.into_iter().rev() {
        buffer.replace(edit.range.clone(), &edit.text);
        for (cursor, _) in cursors.iter_mut() {
            let adjust = |offset: usize| {
                if offset < edit.range.start {
                    offset
                } else if offset >= edit.range.end {
                    offset - edit.range.len() + edit.text.len()
                } else {
                    edit.range.start + (offset - edit.range.start).min(edit.text.len())
                }
            };
            cursor.offset = adjust(cursor.offset);
            cursor.anchor = adjust(cursor.anchor);
        }
    }
}

/// Resolve all source plans before mutation. Identical empty-item edits from
/// several carets coalesce; incompatible overlapping selections are a safe no-op.
pub fn apply(
    buffer: &mut Buffer,
    plans: &[(Edit, bool)],
) -> Option<Vec<(Cursor, bool, Option<(bool, usize)>)>> {
    let mut unique: Vec<&Edit> = plans.iter().map(|(edit, _)| edit).collect();
    unique.sort_by_key(|e| (e.range.start, e.range.end));
    unique.dedup_by(|a, b| a.range == b.range && a.text == b.text);
    if unique.windows(2).any(|pair| {
        pair[0].range.end > pair[1].range.start
            || (pair[0].range.start == pair[1].range.start && pair[0].text != pair[1].text)
    }) {
        return None;
    }
    for edit in unique.iter().rev() {
        buffer.replace(edit.range.clone(), &edit.text);
    }
    Some(
        plans
            .iter()
            .map(|(plan, primary)| {
                let delta: isize = unique
                    .iter()
                    .filter(|edit| edit.range.start < plan.range.start)
                    .map(|edit| edit.text.len() as isize - edit.range.len() as isize)
                    .sum();
                let offset =
                    buffer.clamp_offset(plan.range.start.saturating_add_signed(delta) + plan.caret);
                (
                    Cursor {
                        offset,
                        anchor: offset,
                    },
                    *primary,
                    plan.normalize,
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_deletions_merge_and_noop_targets_retain_reversed_selections() {
        let mut buffer = Buffer::from_text("0123456789");
        let plans = vec![
            (
                Cursor {
                    offset: 3,
                    anchor: 3,
                },
                true,
                Edit::new(2..6, String::new()),
            ),
            (
                Cursor {
                    offset: 5,
                    anchor: 5,
                },
                false,
                Edit::new(4..8, String::new()),
            ),
            (
                Cursor {
                    offset: 9,
                    anchor: 1,
                },
                false,
                Edit::new(9..9, String::new()),
            ),
        ];
        assert_eq!(deletion_ranges(&plans), [2..8]);
        let resolved = apply_deletions(&mut buffer, &plans);
        assert_eq!(buffer.text(), "0189");
        assert_eq!(resolved[0].0.offset, 2);
        assert_eq!(resolved[1].0.offset, 2);
        assert_eq!(
            resolved[2].0,
            Cursor {
                offset: 3,
                anchor: 1
            }
        );
    }

    #[test]
    fn cutting_an_extra_selection_preserves_the_unselected_primary_caret() {
        let mut buffer = Buffer::from_text("alpha beta gamma");
        let plans = vec![
            (
                Cursor {
                    offset: 2,
                    anchor: 2,
                },
                true,
                Edit::new(2..2, String::new()),
            ),
            (
                Cursor {
                    offset: 10,
                    anchor: 6,
                },
                false,
                Edit::new(6..10, String::new()),
            ),
        ];
        let resolved = apply_deletions(&mut buffer, &plans);
        assert_eq!(buffer.text(), "alpha  gamma");
        assert_eq!(
            resolved[0].0,
            Cursor {
                offset: 2,
                anchor: 2
            }
        );
        assert!(resolved[0].1);
        assert_eq!(
            resolved[1].0,
            Cursor {
                offset: 6,
                anchor: 6
            }
        );
    }

    #[test]
    fn cutting_disjoint_lines_keeps_each_primary_and_secondary_caret() {
        let mut buffer = Buffer::from_text("one\ntwo\nthree\nfour");
        let plans = vec![
            (
                Cursor {
                    offset: 1,
                    anchor: 1,
                },
                true,
                Edit::new(0..4, String::new()),
            ),
            (
                Cursor {
                    offset: 9,
                    anchor: 9,
                },
                false,
                Edit::new(8..14, String::new()),
            ),
        ];
        let resolved = apply_deletions(&mut buffer, &plans);
        assert_eq!(buffer.text(), "two\nfour");
        assert_eq!(
            resolved[0].0,
            Cursor {
                offset: 0,
                anchor: 0
            }
        );
        assert!(resolved[0].1);
        assert_eq!(
            resolved[1].0,
            Cursor {
                offset: 4,
                anchor: 4
            }
        );
    }

    #[test]
    fn overlapping_action_plans_leave_source_and_carets_untouched() {
        let mut buffer = Buffer::from_text("先🙂abcdef");
        let before = buffer.text().to_string();
        let start = "先🙂".len();
        assert!(
            apply(
                &mut buffer,
                &[
                    (Edit::new(start..start + 4, String::new()), true),
                    (Edit::new(start + 2..start + 5, "<br>".to_string()), false)
                ]
            )
            .is_none()
        );
        assert_eq!(buffer.text(), before);
    }
}

pub fn task_prefix_len(trimmed: &str) -> usize {
    let core_len = task_core_syntax_len(trimmed);
    if core_len > 0
        && trimmed
            .as_bytes()
            .get(core_len)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        core_len + 1
    } else {
        0
    }
}

pub fn task_core_syntax_len(trimmed: &str) -> usize {
    let marker_len = markdown::unordered_list_prefix_len(trimmed)
        .max(markdown::ordered_list_prefix_len(trimmed));
    if marker_len == 0
        || !trimmed
            .as_bytes()
            .get(marker_len - 1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        return 0;
    }
    let checkbox = trimmed.as_bytes().get(marker_len..marker_len + 3);
    match checkbox {
        Some([b'[', b' ' | b'x' | b'X', b']']) => marker_len + 3,
        _ => 0,
    }
}

pub fn task_list_continuation(trimmed: &str) -> Option<(String, Option<u32>)> {
    if task_prefix_len(trimmed) == 0 {
        return None;
    }
    let ordered_len = markdown::ordered_list_prefix_len(trimmed);
    if ordered_len > 0 {
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let number = trimmed[..digits].parse::<u32>().ok()?;
        let next = number.saturating_add(1).min(999_999_999);
        Some((
            format!("{next}{}[ ] ", &trimmed[digits..ordered_len]),
            Some(number),
        ))
    } else {
        let marker_len = markdown::unordered_list_prefix_len(trimmed);
        Some((format!("{}[ ] ", &trimmed[..marker_len]), None))
    }
}
