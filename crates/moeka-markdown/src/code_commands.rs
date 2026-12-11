//! Line-level code editing plans: indentation edits, comment
//! toggling calculations, and join-lines planning over plain
//! buffers. Extracted from the editor; interaction glue stays
//! there.

use std::ops::Range;

use moeka_text::buffer::Buffer;
use moeka_text::cursor::Cursor;

use crate::edit_plans;
pub fn code_unindent_width(content: &str, max_spaces: usize) -> usize {
    if content.starts_with('\t') {
        1
    } else {
        content
            .bytes()
            .take(max_spaces)
            .take_while(|byte| *byte == b' ')
            .count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentStyle {
    prefix: &'static str,
    suffix: Option<&'static str>,
}

impl CommentStyle {
    pub const fn line(prefix: &'static str) -> Self {
        Self {
            prefix,
            suffix: None,
        }
    }

    pub const fn block(prefix: &'static str, suffix: &'static str) -> Self {
        Self {
            prefix,
            suffix: Some(suffix),
        }
    }
}

fn normalize_language(language: &str) -> String {
    language
        .trim()
        .trim_matches('`')
        .split(|ch: char| {
            ch.is_whitespace() || matches!(ch, ',' | '{' | '}' | '[' | ']' | '(' | ')')
        })
        .next()
        .unwrap_or_default()
        .trim_start_matches('.')
        .to_ascii_lowercase()
}

pub fn comment_style_for_language(language: &str) -> Option<CommentStyle> {
    match normalize_language(language).as_str() {
        "javascript" | "js" | "typescript" | "ts" | "tsx" | "jsx" | "rust" | "rs" | "go"
        | "swift" | "kotlin" | "kt" | "java" | "c" | "cpp" | "c++" | "cxx" | "cc" | "c#" | "cs"
        | "csharp" | "dart" | "scala" | "php" | "objective-c" | "objc" => {
            Some(CommentStyle::line("//"))
        }
        "python" | "py" | "ruby" | "rb" | "bash" | "sh" | "shell" | "zsh" | "fish" | "yaml"
        | "yml" | "toml" | "dockerfile" | "makefile" | "make" | "perl" | "r" | "julia"
        | "elixir" | "nim" => Some(CommentStyle::line("#")),
        "sql" | "lua" | "haskell" | "hs" | "ada" => Some(CommentStyle::line("--")),
        "clojure" | "lisp" | "scheme" | "racket" | "ini" | "conf" | "cfg" => {
            Some(CommentStyle::line(";"))
        }
        "erlang" | "erl" | "prolog" => Some(CommentStyle::line("%")),
        "html" | "xml" | "vue" | "svelte" | "markdown" | "md" => {
            Some(CommentStyle::block("<!--", "-->"))
        }
        "css" | "scss" | "sass" | "less" => Some(CommentStyle::block("/*", "*/")),
        _ => None,
    }
}

pub fn line_is_commented(line: &str, style: CommentStyle) -> bool {
    let body = line.trim_start_matches([' ', '\t']);
    if let Some(suffix) = style.suffix {
        body.starts_with(style.prefix) && body.trim_end().ends_with(suffix)
    } else {
        body.starts_with(style.prefix)
    }
}

pub fn line_comment_edits(
    line: &str,
    style: CommentStyle,
    uncomment: bool,
) -> Vec<edit_plans::Edit> {
    use edit_plans::Edit;

    let leading_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let end = line.len() - usize::from(line.ends_with('\r'));
    if !uncomment {
        let mut edits = vec![Edit::new(
            leading_len..leading_len,
            format!("{} ", style.prefix),
        )];
        if let Some(suffix) = style.suffix {
            edits.push(Edit::new(end..end, format!(" {suffix}")));
        }
        return edits;
    }
    let body = &line[leading_len..end];
    let Some(rest) = body.strip_prefix(style.prefix) else {
        return Vec::new();
    };
    let prefix_end = leading_len + style.prefix.len() + usize::from(rest.starts_with(' '));
    let mut edits = vec![Edit::new(leading_len..prefix_end, String::new())];
    if let Some(suffix) = style.suffix {
        let trimmed = line[..end].trim_end();
        if let Some(before_suffix) = trimmed.strip_suffix(suffix) {
            let suffix_start = before_suffix.len() - usize::from(before_suffix.ends_with(' '));
            edits.push(Edit::new(
                suffix_start.max(prefix_end)..trimmed.len(),
                String::new(),
            ));
        }
    }
    edits
}

pub fn apply_line_comment_edits(
    buffer: &mut Buffer,
    cursors: &mut [(Cursor, bool)],
    edits: Vec<edit_plans::Edit>,
) {
    let suffix_len = |offset| {
        edits
            .iter()
            .find_map(|edit| {
                (edit.range.is_empty() && edit.range.start == offset && edit.text.starts_with(' '))
                    .then_some(edit.text.len())
            })
            .unwrap_or(0)
    };
    let biases: Vec<_> = cursors
        .iter()
        .map(|(cursor, _)| (suffix_len(cursor.offset), suffix_len(cursor.anchor)))
        .collect();
    edit_plans::apply_prefix_edits(buffer, cursors, edits);
    for ((cursor, _), (offset_bias, anchor_bias)) in cursors.iter_mut().zip(biases) {
        cursor.offset -= offset_bias;
        cursor.anchor -= anchor_bias;
    }
}

pub fn join_separator(left: &str, right: &str) -> &'static str {
    if left.is_empty()
        || right.is_empty()
        || left.ends_with(char::is_whitespace)
        || right.starts_with(char::is_whitespace)
    {
        ""
    } else {
        " "
    }
}

pub struct JoinedLinesEdit {
    pub range: Range<usize>,
    pub text: String,
    pub boundaries: Vec<(Range<usize>, usize)>,
}

impl JoinedLinesEdit {
    pub fn remap_cursor(&self, cursor: &mut Cursor) {
        for (range, inserted_len) in self.boundaries.iter().rev() {
            cursor.offset = offset_after_source_replacement(cursor.offset, range, *inserted_len);
            cursor.anchor = offset_after_source_replacement(cursor.anchor, range, *inserted_len);
        }
    }
}

pub fn joined_lines_edit(buffer: &Buffer, start: usize, end: usize) -> JoinedLinesEdit {
    let range = buffer.line_start(start)..buffer.line_end(end);
    let mut text = String::with_capacity(range.len());
    let mut boundaries = Vec::with_capacity(end.saturating_sub(start));
    for line in start..=end {
        let raw = buffer.line_content(line);
        let content = if line < end {
            raw.strip_suffix('\r').unwrap_or(raw)
        } else {
            raw
        };
        if line == start {
            text.push_str(content);
        } else {
            let trimmed = content.trim_start_matches([' ', '\t']);
            let separator = join_separator(&text, trimmed);
            let previous_end = buffer.line_end(line - 1)
                - usize::from(buffer.line_content(line - 1).ends_with('\r'));
            boundaries.push((
                previous_end..buffer.line_start(line) + content.len() - trimmed.len(),
                separator.len(),
            ));
            text.push_str(separator);
            text.push_str(trimmed);
        }
    }
    JoinedLinesEdit {
        range,
        text,
        boundaries,
    }
}

pub fn selected_line_spans(buffer: &Buffer, cursors: &[Cursor], join: bool) -> Vec<(usize, usize)> {
    let mut spans: Vec<_> = cursors
        .iter()
        .filter_map(|cursor| {
            let range = cursor.selection_range();
            let start = buffer.offset_to_line_col(range.start).0;
            let last = range
                .end
                .saturating_sub(usize::from(range.end > range.start));
            let mut end = buffer.offset_to_line_col(last).0;
            if join && start == end {
                if end + 1 >= buffer.line_count() {
                    return None;
                }
                end += 1;
            }
            Some((start, end))
        })
        .collect();
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        if let Some(previous) = merged.last_mut()
            && start <= previous.1
        {
            previous.1 = previous.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    merged
}

pub fn code_indentation_edits(
    buffer: &Buffer,
    cursors: &[Cursor],
    indent: Option<&str>,
    unindent_width: usize,
) -> Vec<edit_plans::Edit> {
    selected_line_spans(buffer, cursors, false)
        .into_iter()
        .flat_map(|(start, end)| start..=end)
        .filter_map(|line| {
            let start = buffer.line_start(line);
            if let Some(text) = indent {
                (!text.is_empty()).then(|| edit_plans::Edit::new(start..start, text.to_string()))
            } else {
                let width = code_unindent_width(buffer.line_content(line), unindent_width);
                (width > 0).then(|| edit_plans::Edit::new(start..start + width, String::new()))
            }
        })
        .collect()
}

pub fn offset_after_source_replacement(
    offset: usize,
    replaced: &Range<usize>,
    inserted_len: usize,
) -> usize {
    if offset <= replaced.start {
        offset
    } else if offset >= replaced.end {
        offset - (replaced.end - replaced.start) + inserted_len
    } else {
        replaced.start + (offset - replaced.start).min(inserted_len)
    }
}
