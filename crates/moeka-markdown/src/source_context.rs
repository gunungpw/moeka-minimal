//! Source-input context analysis: classifies lines (markdown,
//! code, math, front matter, HTML) with checkpointed caching,
//! and plans Enter/Backspace edits. Extracted from the editor's
//! IME module; behaviour unchanged.

use std::borrow::Cow;
use std::ops::Range;

use moeka_text::buffer::Buffer;
use moeka_text::cursor::Cursor;

use crate::markdown;
#[derive(Debug, PartialEq, Eq)]
pub struct SourceEditPlan {
    pub range: Range<usize>,
    pub text: String,
    pub cursor_offset: usize,
}

impl SourceEditPlan {
    pub fn replace(range: Range<usize>, text: String) -> Self {
        let cursor_offset = range.start + text.len();
        Self {
            range,
            text,
            cursor_offset,
        }
    }
}

pub const SOURCE_CONTEXT_CHECKPOINT_LINES: usize = 64;
pub const SOURCE_CLOSER_LOOKAHEAD_LINES: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceInputContext {
    #[default]
    Markdown,
    Code,
    Math,
    FrontMatter,
    Html,
}

#[derive(Clone, PartialEq, Eq)]
pub enum SourceHtmlBlock {
    Until {
        closer: String,
        insensitive: bool,
        opening: bool,
        quote: Option<u8>,
    },
    Tag {
        name: String,
        depth: usize,
        opening: bool,
        quote: Option<u8>,
    },
    Blank,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct SourceHtmlAssistanceState {
    region: Option<SourceHtmlAssistanceRegion>,
}

#[derive(Clone, PartialEq, Eq)]
enum SourceHtmlAssistanceRegion {
    Until(&'static str),
    Declaration {
        quote: Option<u8>,
        brackets: usize,
    },
    Tag {
        name: String,
        closing: bool,
        quote: Option<u8>,
        last: u8,
    },
    Raw(String),
    Link {
        depth: usize,
        quote: Option<u8>,
    },
}

#[derive(Clone, Default)]
struct SourceYamlState {
    quote: Option<u8>,
    scalar_indent: Option<usize>,
    flow_depth: usize,
}

#[derive(Clone)]
enum SourceContainer {
    Quote { indent: usize },
    List { width: usize },
}

#[derive(Clone, Default)]
pub struct SourceScanState {
    containers: Vec<SourceContainer>,
    fence: Option<String>,
    math_closer: Option<&'static str>,
    paragraph: bool,
    seen_line: bool,
    front_matter: bool,
    yaml: SourceYamlState,
    pub html: Option<SourceHtmlBlock>,
    html_assistance: SourceHtmlAssistanceState,
}

#[derive(Clone, Default)]
pub struct SourceLineContext {
    kind: SourceInputContext,
    // Kept as the internal shorthand for any block literal, not just code.
    pub code: bool,
    literal_prefix: String,
    yaml_literal: bool,
    front_matter_opener: bool,
    math_opener: Option<&'static str>,
    inline_regions: Vec<(Range<usize>, SourceInputContext)>,
    html_boundary: bool,
    ended_fence: bool,
    fence_opener: Option<String>,
    fence_prefix: String,
}

#[derive(Clone)]
pub struct SourceContextCheckpoint {
    // State immediately BEFORE this line; offsets never survive an edit.
    pub line: usize,
    pub state: SourceScanState,
}

/// Sparse checkpoints plus the last queried line's two boundaries. Callers must
/// invalidate BEFORE mutation, even for equal-length replacements, or clear on
/// buffer replacement. Neither buffer length nor line count identifies an edit.
#[derive(Default)]
pub struct SourceContextCache {
    /// Canonical parser state while `EditorView::decorations` holds Source's
    /// presentation projection. Kept with the existing per-pane Source cache.
    pub markdown_decorations: Option<Vec<crate::markdown::LineDecoration>>,
    pub checkpoints: Vec<SourceContextCheckpoint>,
    pub before: Option<SourceContextCheckpoint>,
    pub after: Option<SourceContextCheckpoint>,
    current: Option<(usize, SourceLineContext)>,
    pub scanned_lines: usize,
    pub lookahead_scanned_lines: std::cell::Cell<usize>,
}

impl SourceContextCache {
    pub fn invalidate_from(&mut self, line: usize) {
        let keep = self
            .checkpoints
            .partition_point(|checkpoint| checkpoint.line <= line);
        self.checkpoints.truncate(keep);
        if self
            .before
            .as_ref()
            .is_some_and(|checkpoint| checkpoint.line > line)
        {
            self.before = None;
        }
        if self
            .after
            .as_ref()
            .is_some_and(|checkpoint| checkpoint.line > line)
        {
            self.after = None;
        }
        if self
            .current
            .as_ref()
            .is_some_and(|(current, _)| *current >= line)
        {
            self.current = None;
        }
    }

    pub fn clear(&mut self) {
        self.markdown_decorations = None;
        self.checkpoints.clear();
        self.before = None;
        self.after = None;
        self.current = None;
    }

    pub fn line_context(&mut self, buffer: &Buffer, line: usize) -> SourceLineContext {
        if let Some((current, context)) = &self.current
            && *current == line
        {
            return context.clone();
        }
        let count = self
            .checkpoints
            .partition_point(|checkpoint| checkpoint.line <= line);
        let checkpoint = self.checkpoints[..count]
            .last()
            .into_iter()
            .chain(self.before.iter())
            .chain(self.after.iter())
            .filter(|checkpoint| checkpoint.line <= line)
            .max_by_key(|checkpoint| checkpoint.line);
        let (start, mut state) = checkpoint.map_or_else(
            || (0, SourceScanState::default()),
            |checkpoint| (checkpoint.line, checkpoint.state.clone()),
        );
        for index in start..=line {
            if index % SOURCE_CONTEXT_CHECKPOINT_LINES == 0
                && self
                    .checkpoints
                    .last()
                    .is_none_or(|checkpoint| checkpoint.line < index)
            {
                self.checkpoints.push(SourceContextCheckpoint {
                    line: index,
                    state: state.clone(),
                });
            }
            if index == line {
                self.before = Some(SourceContextCheckpoint {
                    line,
                    state: state.clone(),
                });
            }
            let content = buffer.line_content(index);
            let mut context = state.scan_line(content);
            if index == line {
                if context.kind == SourceInputContext::Markdown {
                    context.inline_regions = source_inline_regions(content);
                } else {
                    let expanded = source_expanded_tabs(content);
                    if expanded.starts_with(&context.literal_prefix) {
                        let target = context.literal_prefix.len();
                        let mut expanded_offset = 0;
                        let mut column = 0;
                        for (offset, ch) in content.char_indices() {
                            if expanded_offset == target {
                                context.literal_prefix = content[..offset].into();
                                break;
                            }
                            let width = if ch == '\t' {
                                4 - column % 4
                            } else {
                                ch.len_utf8()
                            };
                            expanded_offset += width;
                            column += if ch == '\t' { width } else { 1 };
                        }
                        if expanded_offset == target && content.trim().is_empty() {
                            context.literal_prefix = content.into();
                        }
                        if context.fence_opener.is_some() || context.math_opener.is_some() {
                            context.fence_prefix = context.literal_prefix.clone();
                        }
                    }
                }
            }
            self.scanned_lines += 1;
            if index == line {
                self.after = Some(SourceContextCheckpoint {
                    line: line + 1,
                    state,
                });
                self.current = Some((line, context.clone()));
                return context;
            }
        }
        unreachable!("the requested line is scanned inclusively")
    }

    fn state_before_line(&mut self, buffer: &Buffer, line: usize) -> SourceScanState {
        let index = self
            .checkpoints
            .partition_point(|checkpoint| checkpoint.line < line);
        if let Some(checkpoint) = self
            .before
            .iter()
            .chain(self.after.iter())
            .chain(self.checkpoints.get(index))
            .find(|checkpoint| checkpoint.line == line)
        {
            return checkpoint.state.clone();
        }
        if line == 0 {
            return SourceScanState::default();
        }
        // Warm only the preceding lines. Scanning the target line here would
        // let the marker being tested influence its own eligibility.
        self.line_context(buffer, line - 1);
        self.after
            .as_ref()
            .expect("preceding line leaves its end boundary")
            .state
            .clone()
    }

    fn block_needs_closer(&self, buffer: &Buffer, line: usize, kind: SourceInputContext) -> bool {
        let Some(after) = self
            .after
            .as_ref()
            .filter(|checkpoint| checkpoint.line == line + 1)
        else {
            return false;
        };
        let mut state = after.state.clone();
        // A distant/unknown closer is not evidence of an unclosed block. Bound
        // lookahead and leave the hot query boundary intact, even on huge files.
        let end = buffer
            .line_count()
            .min(line + 1 + SOURCE_CLOSER_LOOKAHEAD_LINES);
        for index in line + 1..end {
            self.lookahead_scanned_lines
                .set(self.lookahead_scanned_lines.get() + 1);
            let context = state.scan_line(buffer.line_content(index));
            let open = match kind {
                SourceInputContext::Code => !context.ended_fence && state.fence.is_some(),
                SourceInputContext::Math => state.math_closer.is_some(),
                SourceInputContext::FrontMatter => state.front_matter,
                _ => false,
            };
            if !open {
                return false;
            }
        }
        end == buffer.line_count()
    }
}

fn source_expanded_tabs(content: &str) -> Cow<'_, str> {
    if !content.contains('\t') {
        return Cow::Borrowed(content);
    }
    let mut expanded = String::with_capacity(content.len());
    let mut column = 0usize;
    for ch in content.chars() {
        if ch == '\t' {
            let spaces = 4 - column % 4;
            expanded.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            expanded.push(ch);
            column += 1;
        }
    }
    Cow::Owned(expanded)
}

fn source_quote_width(content: &str) -> Option<usize> {
    let indent = content.len() - content.trim_start_matches(' ').len();
    if indent > 3 || content.as_bytes().get(indent) != Some(&b'>') {
        return None;
    }
    Some(indent + 1 + usize::from(content.as_bytes().get(indent + 1) == Some(&b' ')))
}

fn source_is_thematic_break(content: &str) -> bool {
    let mut markers = content.bytes().filter(|byte| !matches!(byte, b' ' | b'\t'));
    let Some(first @ (b'-' | b'*' | b'_')) = markers.next() else {
        return false;
    };
    let mut count = 1;
    for marker in markers {
        if marker != first {
            return false;
        }
        count += 1;
    }
    count >= 3
}

fn source_list_container_width(content: &str) -> Option<usize> {
    let indent = content.len() - content.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let body = &content[indent..];
    let first = *body.as_bytes().first()?;
    // A thematic break is not a stack of empty list containers.
    if source_is_thematic_break(body) {
        return None;
    }
    let marker = if matches!(first, b'-' | b'*' | b'+')
        && body.as_bytes().get(1).is_none_or(|byte| *byte == b' ')
    {
        1
    } else if markdown::ordered_list_prefix_len(body) > 0 {
        body.bytes().take_while(u8::is_ascii_digit).count() + 1
    } else {
        return None;
    };
    let padding = body[marker..].len() - body[marker..].trim_start_matches(' ').len();
    Some(
        indent
            + marker
            + if (1..=4).contains(&padding) {
                padding
            } else {
                1
            },
    )
}

fn source_math_opener(content: &str) -> Option<(&'static str, bool)> {
    let trimmed = content.trim_start_matches(' ');
    if content.len() - trimmed.len() > 3 {
        return None;
    }
    let trimmed = trimmed.trim_end();
    if let Some(body) = trimmed.strip_prefix("$$") {
        Some(("$$", source_has_math_closer(body, "$$")))
    } else if trimmed == "\\[" {
        Some(("\\]", false))
    } else if let Some(body) = trimmed.strip_prefix("\\[")
        && trimmed.ends_with("\\]")
    {
        Some(("\\]", source_has_math_closer(body, "\\]")))
    } else {
        None
    }
}

fn source_has_math_closer(content: &str, closer: &str) -> bool {
    content.match_indices(closer).any(|(offset, _)| {
        content.as_bytes()[..offset]
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\')
            .count()
            % 2
            == 0
    })
}

fn source_yaml_syntax(content: &str, mut quote: Option<u8>) -> (String, Option<u8>) {
    let bytes = content.as_bytes();
    let mut syntax = bytes.to_vec();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(delimiter) = quote {
            syntax[index] = b' ';
            if delimiter == b'"' && byte == b'\\' {
                index += 1;
                if index < bytes.len() {
                    syntax[index] = b' ';
                }
            } else if byte == delimiter {
                if delimiter == b'\'' && bytes.get(index + 1) == Some(&delimiter) {
                    index += 1;
                    syntax[index] = b' ';
                } else {
                    quote = None;
                }
            }
        } else if matches!(byte, b'\'' | b'"')
            && (index == 0
                || matches!(
                    bytes[index - 1],
                    b' ' | b'\t' | b':' | b'-' | b'[' | b',' | b'{'
                ))
        {
            quote = Some(byte);
            // Keep a value token so `key: "text"` is not mistaken for `key:`.
            syntax[index] = b'v';
        } else if byte == b'#' && (index == 0 || bytes[index - 1].is_ascii_whitespace()) {
            syntax[index..].fill(b' ');
            break;
        }
        index += 1;
    }
    (
        String::from_utf8(syntax).expect("masking complete YAML strings preserves UTF-8"),
        quote,
    )
}

fn source_yaml_value(syntax: &str) -> &str {
    syntax
        .match_indices(':')
        .filter(|(index, _)| {
            syntax
                .as_bytes()
                .get(index + 1)
                .is_none_or(u8::is_ascii_whitespace)
        })
        .next()
        .map_or_else(
            || syntax.trim_start().strip_prefix("- ").unwrap_or(syntax),
            |(index, _)| &syntax[index + 1..],
        )
        .trim()
}

fn source_yaml_block_indent(value: &str) -> Option<usize> {
    if !value.starts_with(['|', '>']) {
        return None;
    }
    let mut indent = None;
    let mut chomping = false;
    for byte in value[1..].bytes() {
        match byte {
            b'1'..=b'9' if indent.is_none() => indent = Some(usize::from(byte - b'0')),
            b'+' | b'-' if !chomping => chomping = true,
            _ => return None,
        }
    }
    Some(indent.unwrap_or(2))
}

impl SourceYamlState {
    fn scan_line(&mut self, content: &str) -> bool {
        let indent = content.len() - content.trim_start_matches([' ', '\t']).len();
        if let Some(base) = self.scalar_indent {
            if content.trim().is_empty() || indent > base {
                return true;
            }
            self.scalar_indent = None;
        }
        let was_quoted = self.quote.is_some();
        let (syntax, quote) = source_yaml_syntax(content, self.quote);
        self.quote = quote;
        let was_flow = self.flow_depth > 0;
        for byte in syntax.bytes() {
            match byte {
                b'[' | b'{' => self.flow_depth += 1,
                b']' | b'}' => self.flow_depth = self.flow_depth.saturating_sub(1),
                _ => {}
            }
        }
        let value = source_yaml_value(&syntax);
        let block_scalar = source_yaml_block_indent(value).is_some();
        let raw_value = source_yaml_value(content);
        let plain_scalar = !value.is_empty()
            && !raw_value.starts_with(['\'', '"', '[', '{', '&', '*', '!'])
            && (syntax.contains(':') || syntax.trim_start().starts_with("- "));
        if !was_quoted && !was_flow && self.flow_depth == 0 && (block_scalar || plain_scalar) {
            let sequence_mapping = syntax.trim_start().starts_with("- ") && syntax.contains(':');
            self.scalar_indent = Some(indent + if sequence_mapping { 2 } else { 0 });
        }
        was_quoted || quote.is_some() || was_flow || self.flow_depth > 0
    }
}
// This is a lexical tag reader, not an HTML/Markdown document parser. Attribute
// quotes matter: a `>` or apparent closing tag inside one must remain literal.
fn source_html_tag(content: &str) -> Option<(String, bool, bool, usize)> {
    let bytes = content.as_bytes();
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let closing = bytes.get(1) == Some(&b'/');
    let start = 1 + usize::from(closing);
    if !bytes.get(start)?.is_ascii_alphabetic() {
        return None;
    }
    let mut index = start;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':'))
    {
        index += 1;
    }
    if !bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
    {
        return None;
    }
    let name = content[start..index].to_ascii_lowercase();
    let mut quote = None;
    while let Some(&byte) = bytes.get(index) {
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        } else if byte == b'>' {
            let void = matches!(
                name.as_str(),
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "param"
                    | "source"
                    | "track"
                    | "wbr"
            );
            return Some((
                name,
                closing,
                void || bytes.get(index.wrapping_sub(1)) == Some(&b'/'),
                index + 1,
            ));
        }
        index += 1;
    }
    None
}

fn source_html_opening_end(
    content: &str,
    opening: &mut bool,
    quote: &mut Option<u8>,
) -> Option<usize> {
    if !*opening {
        return Some(0);
    }
    for (index, byte) in content.bytes().enumerate() {
        if let Some(delimiter) = *quote {
            if byte == delimiter {
                *quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            *quote = Some(byte);
        } else if byte == b'>' {
            *opening = false;
            return Some(index + 1);
        }
    }
    None
}

impl SourceHtmlBlock {
    fn advance(&mut self, content: &str) -> bool {
        match self {
            Self::Until {
                closer,
                insensitive,
                opening,
                quote,
            } => {
                let Some(start) = source_html_opening_end(content, opening, quote) else {
                    return false;
                };
                let content = &content[start..];
                if *insensitive {
                    // Raw text elements terminate only on their own closing tag.
                    let lower = content.to_ascii_lowercase();
                    lower.match_indices(closer.as_str()).any(|(index, _)| {
                        source_html_tag(&content[index..])
                            .is_some_and(|(tag, closing, _, _)| closing && tag == closer[2..])
                    })
                } else {
                    content.contains(closer.as_str())
                }
            }
            Self::Blank => content.trim().is_empty(),
            Self::Tag {
                name,
                depth,
                opening,
                quote,
            } => {
                let Some(start) = source_html_opening_end(content, opening, quote) else {
                    return false;
                };
                let mut rest = &content[start..];
                while let Some(index) = rest.find('<') {
                    rest = &rest[index..];
                    if rest.starts_with("<!--") {
                        let Some(end) = rest.find("-->") else { break };
                        rest = &rest[end + 3..];
                    } else if let Some((tag, closing, void, end)) = source_html_tag(rest) {
                        if tag == *name {
                            if closing {
                                *depth = depth.saturating_sub(1);
                                if *depth == 0 {
                                    return true;
                                }
                            } else if !void {
                                *depth += 1;
                            }
                        }
                        rest = &rest[end..];
                    } else {
                        rest = &rest[1..];
                    }
                }
                false
            }
        }
    }
}

fn source_html_block(content: &str, paragraph: bool) -> Option<SourceHtmlBlock> {
    let body = content.trim_start_matches(' ');
    if content.len() - body.len() > 3 || !body.starts_with('<') {
        return None;
    }
    let until = if body.starts_with("<!--") {
        Some("-->")
    } else if body.starts_with("<![CDATA[") {
        Some("]]>")
    } else if body.starts_with("<?") {
        Some("?>")
    } else if body.starts_with("<!") && body.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic)
    {
        Some(">")
    } else {
        None
    };
    if let Some(closer) = until {
        return Some(SourceHtmlBlock::Until {
            closer: closer.into(),
            insensitive: false,
            opening: false,
            quote: None,
        });
    }
    // Raw-text openers may be unfinished while attributes are being entered.
    let lower = body.to_ascii_lowercase();
    for name in ["script", "style", "pre", "textarea"] {
        if lower
            .strip_prefix(&format!("<{name}"))
            .is_some_and(|rest| rest.starts_with([' ', '\t', '>']) || rest.is_empty())
        {
            return Some(SourceHtmlBlock::Until {
                closer: format!("</{name}"),
                insensitive: true,
                opening: true,
                quote: None,
            });
        }
    }
    let complete = source_html_tag(body);
    let incomplete = complete.is_none();
    let (name, closing, void, end) = complete.or_else(|| {
        let closing = body.as_bytes().get(1) == Some(&b'/');
        let start = 1 + usize::from(closing);
        let tail = body.get(start..)?;
        if !tail.as_bytes().first()?.is_ascii_alphabetic() {
            return None;
        }
        let len = tail
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':'))
            .count();
        if !tail.as_bytes().get(len).is_none_or(u8::is_ascii_whitespace) {
            return None;
        }
        Some((tail[..len].to_ascii_lowercase(), closing, false, body.len()))
    })?;
    let block = matches!(
        name.as_str(),
        "address"
            | "article"
            | "aside"
            | "base"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "iframe"
            | "legend"
            | "li"
            | "link"
            | "main"
            | "menu"
            | "menuitem"
            | "nav"
            | "noframes"
            | "ol"
            | "optgroup"
            | "option"
            | "p"
            | "param"
            | "search"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
    );
    if !block && (incomplete || paragraph || !body[end..].trim().is_empty()) {
        return None;
    }
    Some(if closing || void {
        SourceHtmlBlock::Blank
    } else {
        SourceHtmlBlock::Tag {
            name,
            depth: 1,
            opening: true,
            quote: None,
        }
    })
}

impl SourceHtmlAssistanceState {
    // A separate lexical state is needed inside ordinary HTML containers: their
    // block state alone cannot distinguish child tags from JS, comments or an
    // attribute continued onto the next line. It also covers inline HTML.
    fn scan_line(&mut self, content: &str, markdown: bool) -> bool {
        use SourceHtmlAssistanceRegion as R;
        let bytes = content.as_bytes();
        if self.region.is_none() && !content.contains('<') && !content.contains("](") {
            return false;
        }
        let protected = if markdown {
            source_inline_regions(content)
        } else {
            Vec::new()
        };
        let mut boundary = false;
        let mut index = 0;
        while index < bytes.len() {
            match self.region.take() {
                Some(R::Until(closer)) => {
                    if let Some(end) = content[index..].find(closer) {
                        index += end + closer.len();
                        boundary = true;
                    } else {
                        self.region = Some(R::Until(closer));
                        break;
                    }
                }
                Some(R::Declaration {
                    mut quote,
                    mut brackets,
                }) => {
                    let mut ended = false;
                    while let Some(&byte) = bytes.get(index) {
                        index += 1;
                        if let Some(delimiter) = quote {
                            if byte == delimiter {
                                quote = None;
                            }
                        } else {
                            match byte {
                                b'\'' | b'"' => quote = Some(byte),
                                b'[' => brackets += 1,
                                b']' => brackets = brackets.saturating_sub(1),
                                b'>' if brackets == 0 => {
                                    ended = true;
                                    break;
                                }
                                _ => {}
                            }
                        }
                    }
                    if ended {
                        boundary = true;
                    } else {
                        self.region = Some(R::Declaration { quote, brackets });
                    }
                }
                Some(R::Tag {
                    name,
                    closing,
                    mut quote,
                    mut last,
                }) => {
                    let mut ended = false;
                    while let Some(&byte) = bytes.get(index) {
                        index += 1;
                        if let Some(delimiter) = quote {
                            if byte == delimiter {
                                quote = None;
                            }
                        } else if matches!(byte, b'\'' | b'"') {
                            quote = Some(byte);
                        } else if byte == b'>' {
                            ended = true;
                            break;
                        }
                        if !byte.is_ascii_whitespace() {
                            last = byte;
                        }
                    }
                    if ended {
                        boundary = true;
                        if !closing
                            && last != b'/'
                            && matches!(
                                name.as_str(),
                                "pre" | "code" | "script" | "style" | "textarea"
                            )
                        {
                            self.region = Some(R::Raw(name));
                        }
                    } else {
                        self.region = Some(R::Tag {
                            name,
                            closing,
                            quote,
                            last,
                        });
                    }
                }
                Some(R::Raw(name)) => {
                    let Some(start) = content[index..].find("</") else {
                        self.region = Some(R::Raw(name));
                        break;
                    };
                    index += start + 2;
                    let rest = &content[index..];
                    if rest
                        .get(..name.len())
                        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(&name))
                        && rest
                            .as_bytes()
                            .get(name.len())
                            .is_none_or(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                    {
                        index += name.len();
                        self.region = Some(R::Tag {
                            name,
                            closing: true,
                            quote: None,
                            last: 0,
                        });
                    } else {
                        self.region = Some(R::Raw(name));
                    }
                }
                Some(R::Link {
                    mut depth,
                    mut quote,
                }) => {
                    while let Some(&byte) = bytes.get(index) {
                        index += 1;
                        if byte == b'\\' {
                            index = (index + 1).min(bytes.len());
                            continue;
                        }
                        if let Some(delimiter) = quote {
                            if byte == delimiter {
                                quote = None;
                            }
                        } else {
                            match byte {
                                b'\'' | b'"' => quote = Some(byte),
                                b'(' => depth += 1,
                                b')' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    if depth > 0 {
                        self.region = Some(R::Link { depth, quote });
                    }
                }
                None => {
                    if let Some((range, _)) = protected.iter().find(|(range, kind)| {
                        matches!(kind, SourceInputContext::Code | SourceInputContext::Math)
                            && range.contains(&index)
                    }) {
                        index = range.end.min(bytes.len());
                        continue;
                    }
                    if bytes[index] == b'\\' {
                        index += 1;
                        if let Some(ch) = content[index..].chars().next() {
                            index += ch.len_utf8();
                        }
                        continue;
                    }
                    let rest = &content[index..];
                    if rest.starts_with("](") {
                        self.region = Some(R::Link {
                            depth: 1,
                            quote: None,
                        });
                        index += 2;
                        continue;
                    }
                    if bytes[index] == b'<' {
                        let special = if rest.starts_with("<!--") {
                            Some(("-->", 4))
                        } else if rest.starts_with("<![CDATA[") {
                            Some(("]]>", 9))
                        } else if rest.starts_with("<?") {
                            Some(("?>", 2))
                        } else {
                            None
                        };
                        if let Some((closer, width)) = special {
                            self.region = Some(R::Until(closer));
                            index += width;
                            boundary = true;
                            continue;
                        }
                        if rest.starts_with("<!") {
                            self.region = Some(R::Declaration {
                                quote: None,
                                brackets: 0,
                            });
                            index += 2;
                            boundary = true;
                            continue;
                        }
                        let closing = rest.as_bytes().get(1) == Some(&b'/');
                        let start = 1 + usize::from(closing);
                        let tail = rest.get(start..).unwrap_or("");
                        if tail.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
                            let len = tail
                                .bytes()
                                .take_while(|byte| {
                                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':')
                                })
                                .count();
                            if tail.as_bytes().get(len).is_none_or(|byte| {
                                byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>')
                            }) {
                                self.region = Some(R::Tag {
                                    name: tail[..len].to_ascii_lowercase(),
                                    closing,
                                    quote: None,
                                    last: 0,
                                });
                                index += start + len;
                                boundary = true;
                                continue;
                            }
                            if tail[..tail.find(char::is_whitespace).unwrap_or(tail.len())]
                                .contains('@')
                            {
                                self.region = Some(R::Until(">"));
                                index += 1;
                                continue;
                            }
                        }
                    }
                    index += content[index..].chars().next().unwrap().len_utf8();
                }
            }
        }
        boundary
    }
}

impl SourceScanState {
    fn container_prefix(&self) -> String {
        let mut prefix = String::new();
        for container in &self.containers {
            match container {
                SourceContainer::Quote { indent } => {
                    prefix.extend(std::iter::repeat_n(' ', *indent));
                    prefix.push_str("> ");
                }
                SourceContainer::List { width } => prefix.extend(std::iter::repeat_n(' ', *width)),
            }
        }
        prefix
    }

    fn literal_context(&self, kind: SourceInputContext, body: &str) -> SourceLineContext {
        let mut prefix = self.container_prefix();
        prefix.push_str(&body[..body.len() - body.trim_start_matches([' ', '\t']).len()]);
        SourceLineContext {
            kind,
            code: true,
            literal_prefix: prefix,
            ..Default::default()
        }
    }

    fn scan_line(&mut self, content: &str) -> SourceLineContext {
        let mut context = self.scan_block_line(content);
        if matches!(
            context.kind,
            SourceInputContext::Markdown | SourceInputContext::Html
        ) || self.html_assistance.region.is_some()
        {
            let expanded = source_expanded_tabs(content);
            let mut body = expanded.as_ref();
            for container in &self.containers {
                let width = match container {
                    SourceContainer::Quote { .. } => source_quote_width(body),
                    SourceContainer::List { width } => {
                        let indent = body.len() - body.trim_start_matches(' ').len();
                        if indent >= *width {
                            Some(*width)
                        } else {
                            source_list_container_width(body).filter(|actual| actual == width)
                        }
                    }
                };
                let Some(width) = width else {
                    break;
                };
                body = &body[width.min(body.len())..];
            }
            context.html_boundary = self
                .html_assistance
                .scan_line(body, context.kind == SourceInputContext::Markdown);
        }
        context
    }

    fn scan_block_line(&mut self, content: &str) -> SourceLineContext {
        let first = !self.seen_line;
        self.seen_line = true;
        let front_matter_opener =
            first && content.trim_start_matches('\u{feff}').trim_end() == "---";
        if front_matter_opener || self.front_matter {
            let delimiter = matches!(content.trim_end(), "---" | "...");
            self.front_matter = front_matter_opener || !delimiter;
            let yaml_literal = !delimiter && self.yaml.scan_line(content);
            return SourceLineContext {
                kind: SourceInputContext::FrontMatter,
                code: true,
                literal_prefix: content
                    [..content.len() - content.trim_start_matches([' ', '\t']).len()]
                    .into(),
                front_matter_opener,
                yaml_literal,
                ..Default::default()
            };
        }
        let expanded = source_expanded_tabs(content);
        let mut body = expanded.as_ref();
        let mut matched = 0;
        let mut ended_fence = false;
        for container in &self.containers {
            let width = match container {
                SourceContainer::Quote { .. } => source_quote_width(body),
                SourceContainer::List { width } => {
                    let indent = body.len() - body.trim_start_matches(' ').len();
                    if body.trim().is_empty() {
                        Some(indent)
                    } else {
                        (indent >= *width).then_some(*width)
                    }
                }
            };
            let Some(width) = width else {
                break;
            };
            body = &body[width..];
            matched += 1;
        }
        // Math bodies are literal even when a row looks like a new list,
        // heading or code fence. Keep this state in the invalidated checkpoints,
        // not canonical decorations (which may be stale or lazily unparsed).
        if matched == self.containers.len()
            && let Some(closer) = self.math_closer
        {
            if source_has_math_closer(body, closer) {
                self.math_closer = None;
            }
            self.paragraph = false;
            return self.literal_context(SourceInputContext::Math, body);
        }
        if matched == self.containers.len()
            && let Some(html) = self.html.as_mut()
        {
            let blank_end = matches!(html, SourceHtmlBlock::Blank) && body.trim().is_empty();
            if html.advance(body) {
                self.html = None;
            }
            self.paragraph = false;
            if !blank_end {
                return self.literal_context(SourceInputContext::Html, body);
            }
        }
        if matched < self.containers.len() {
            let plain_paragraph = !body.trim().is_empty()
                && source_quote_width(body).is_none()
                && source_list_container_width(body).is_none()
                && code_fence_enter_closer(body, 0, false).is_none()
                && source_math_opener(body).is_none()
                && !body.trim_start().starts_with('#');
            if self.fence.is_none() && self.html.is_none() && self.paragraph && plain_paragraph {
                return SourceLineContext::default();
            }
            self.containers.truncate(matched);
            self.math_closer = None;
            self.html = None;
            ended_fence = self.fence.take().is_some();
            self.paragraph = false;
        }
        if let Some(marker) = self.fence.as_deref() {
            let trimmed = body.trim_start_matches(' ');
            if body.len() - trimmed.len() <= 3
                && let Some(rest) = trimmed.strip_prefix(marker)
                && rest
                    .trim_start_matches(marker.chars().next().unwrap())
                    .trim()
                    .is_empty()
            {
                self.fence = None;
                ended_fence = true;
            }
            return SourceLineContext {
                ended_fence,
                ..self.literal_context(SourceInputContext::Code, body)
            };
        }
        loop {
            if let Some(width) = source_quote_width(body) {
                let indent = body.len() - body.trim_start_matches(' ').len();
                self.containers.push(SourceContainer::Quote { indent });
                body = &body[width..];
            } else if let Some(width) = source_list_container_width(body) {
                self.containers.push(SourceContainer::List { width });
                body = &body[width.min(body.len())..];
            } else {
                break;
            }
        }
        if let Some(marker) = code_fence_enter_closer(body, 0, false) {
            self.fence = Some(marker.clone());
            self.paragraph = false;
            let context = self.literal_context(SourceInputContext::Code, body);
            return SourceLineContext {
                fence_opener: Some(marker),
                fence_prefix: context.literal_prefix.clone(),
                ended_fence,
                ..context
            };
        }
        if let Some((closer, closed)) = source_math_opener(body) {
            self.math_closer = (!closed).then_some(closer);
            self.paragraph = false;
            let context = self.literal_context(SourceInputContext::Math, body);
            return SourceLineContext {
                math_opener: (!closed).then_some(closer),
                fence_prefix: context.literal_prefix.clone(),
                ended_fence,
                ..context
            };
        }
        if let Some(mut html) = source_html_block(body, self.paragraph) {
            if !html.advance(body) {
                self.html = Some(html);
            }
            self.paragraph = false;
            return self.literal_context(SourceInputContext::Html, body);
        }
        let indent = body.len() - body.trim_start_matches(' ').len();
        let code = indent >= 4;
        self.paragraph = !code && !body.trim().is_empty();
        if code {
            SourceLineContext {
                ended_fence,
                ..self.literal_context(SourceInputContext::Code, body)
            }
        } else {
            SourceLineContext {
                ended_fence,
                ..Default::default()
            }
        }
    }
}

pub struct SourceListPrefix {
    pub start: usize,
    pub end: usize,
    pub continuation: String,
    pub indent_step: usize,
}

pub fn source_list_prefix(content: &str) -> Option<SourceListPrefix> {
    let quote_len = markdown::blockquote_prefix_len(content);
    let body = &content[quote_len..];
    let indent = body.len() - body.trim_start_matches([' ', '\t']).len();
    let start = quote_len + indent;
    let trimmed = &content[start..];
    if source_is_thematic_break(trimmed) {
        return None;
    }
    let (end, continuation, indent_step) = if trimmed.starts_with(['-', '*', '+'])
        && trimmed
            .as_bytes()
            .get(1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        let end = 1 + trimmed[1..].len() - trimmed[1..].trim_start_matches([' ', '\t']).len();
        (end, trimmed[..end].to_string(), 2)
    } else {
        let len = markdown::ordered_list_prefix_len(trimmed);
        if len == 0 {
            return None;
        }
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let number = trimmed[..digits].parse::<u32>().ok()?;
        let suffix = &trimmed[digits..len];
        (
            len,
            format!(
                "{}{}{}",
                (number + 1).min(999_999_999),
                suffix,
                if suffix.len() == 1 { " " } else { "" }
            ),
            digits + 2,
        )
    };
    let rest = &trimmed[end..];
    let task = rest.as_bytes();
    if task.first() == Some(&b'[')
        && task
            .get(1)
            .is_some_and(|byte| matches!(byte, b' ' | b'x' | b'X'))
        && task.get(2) == Some(&b']')
        && task.get(3).is_none_or(|byte| matches!(byte, b' ' | b'\t'))
    {
        let spaces = rest[3..].len() - rest[3..].trim_start_matches([' ', '\t']).len();
        return Some(SourceListPrefix {
            start,
            end: start + end + 3 + spaces,
            continuation: format!(
                "{continuation}[ ]{}",
                if spaces == 0 {
                    " "
                } else {
                    &rest[3..3 + spaces]
                }
            ),
            indent_step,
        });
    }
    Some(SourceListPrefix {
        start,
        end: start + end,
        continuation,
        indent_step,
    })
}

fn source_inline_regions(content: &str) -> Vec<(Range<usize>, SourceInputContext)> {
    use SourceInputContext::{Code, Html, Math};
    let bytes = content.as_bytes();
    let mut regions = Vec::new();
    let mut index = 0;
    // Index equal-length backtick runs once, including escaped runs (escapes do
    // not apply inside a code span). This avoids quadratic unmatched-run scans.
    let mut runs = std::collections::HashMap::<usize, Vec<usize>>::new();
    let mut run_index = 0;
    while run_index < bytes.len() {
        if bytes[run_index] == b'`' {
            let run = bytes[run_index..]
                .iter()
                .take_while(|byte| **byte == b'`')
                .count();
            runs.entry(run).or_default().push(run_index);
            run_index += run;
        } else {
            run_index += 1;
        }
    }
    while index < bytes.len() {
        let rest = &content[index..];
        if rest.starts_with("\\(") {
            if let Some(end) = rest[2..]
                .match_indices("\\)")
                .find(|(offset, _)| !source_escaped(rest, offset + 2))
                .map(|(offset, _)| index + 2 + offset)
            {
                regions.push((index + 2..end + 1, Math));
                index = end + 2;
                continue;
            }
        }
        if bytes[index] == b'\\' {
            index += 1;
            if let Some(ch) = content[index..].chars().next() {
                index += ch.len_utf8();
            }
            continue;
        }
        if bytes[index] == b'`' {
            let run = bytes[index..]
                .iter()
                .take_while(|byte| **byte == b'`')
                .count();
            let candidates = &runs[&run];
            let next = candidates.partition_point(|offset| *offset <= index);
            if let Some(&end) = candidates.get(next) {
                regions.push((index + run..end + 1, Code));
                index = end + run;
                continue;
            }
            index += run;
            continue;
        }
        if bytes[index] == b'$'
            && bytes
                .get(index + 1)
                .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'$')
        {
            if let Some(end) = content[index + 1..]
                .match_indices('$')
                .map(|(offset, _)| index + 1 + offset)
                .find(|end| !source_escaped(content, *end) && !bytes[end - 1].is_ascii_whitespace())
            {
                regions.push((index + 1..end + 1, Math));
                index = end + 1;
                continue;
            }
        }
        if rest.starts_with("](") {
            let start = index + 2;
            let mut end = start;
            let mut depth = 1usize;
            let mut quote = None;
            while end < bytes.len() {
                let byte = bytes[end];
                if byte == b'\\' {
                    end = (end + 2).min(bytes.len());
                    continue;
                }
                if let Some(delimiter) = quote {
                    if byte == delimiter {
                        quote = None;
                    }
                } else if matches!(byte, b'\'' | b'"') {
                    quote = Some(byte);
                } else if byte == b'(' {
                    depth += 1;
                } else if byte == b')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                end += 1;
            }
            if end > start || end < bytes.len() {
                regions.push((start..end + 1, Html));
            }
            index = (end + 1).min(bytes.len());
            continue;
        }
        if bytes[index] == b'<' {
            let special = if rest.starts_with("<!--") {
                Some("-->")
            } else if rest.starts_with("<![CDATA[") {
                Some("]]>")
            } else if rest.starts_with("<?") {
                Some("?>")
            } else {
                None
            };
            if let Some(closer) = special {
                let end = rest
                    .find(closer)
                    .map_or(bytes.len(), |offset| index + offset + closer.len());
                regions.push((index + 1..end, Html));
                index = end;
                continue;
            }
            if let Some((name, closing, _, end)) = source_html_tag(rest) {
                let mut end = index + end;
                if !closing
                    && matches!(
                        name.as_str(),
                        "code" | "pre" | "script" | "style" | "textarea"
                    )
                {
                    if let Some(close) = content[end..]
                        .to_ascii_lowercase()
                        .find(&format!("</{name}>"))
                    {
                        end += close + name.len() + 3;
                    }
                }
                regions.push((index + 1..end, Html));
                index = end;
                continue;
            }
            if let Some(end) = rest.find('>') {
                let inside = &rest[1..end];
                if !inside.chars().any(char::is_whitespace)
                    && (inside.contains(':') || inside.contains('@'))
                {
                    regions.push((index + 1..index + end + 1, Html));
                    index += end + 1;
                    continue;
                }
            } else {
                let name = rest[1..]
                    .bytes()
                    .take_while(u8::is_ascii_alphanumeric)
                    .count();
                if name > 0
                    && rest
                        .as_bytes()
                        .get(name + 1)
                        .is_some_and(u8::is_ascii_whitespace)
                {
                    regions.push((index + name + 1..bytes.len() + 1, Html));
                    break;
                }
            }
        }
        if rest.starts_with("]:")
            && content[..index]
                .trim_start_matches([' ', '\t', '>'])
                .starts_with('[')
        {
            let start = index + 2;
            if !content[start..].trim().is_empty() {
                regions.push((start..bytes.len() + 1, Html));
            }
            break;
        }
        index += content[index..].chars().next().unwrap().len_utf8();
    }
    regions
}

fn source_escaped(content: &str, offset: usize) -> bool {
    content.as_bytes()[..offset]
        .iter()
        .rev()
        .take_while(|byte| **byte == b'\\')
        .count()
        % 2
        != 0
}

/// Classifies the insertion point, not the marker just typed. Unmatched inline
/// delimiters remain Markdown so typing an opener can still create its pair.
pub fn source_input_context(
    buffer: &Buffer,
    offset: usize,
    cache: &mut SourceContextCache,
) -> SourceInputContext {
    let (line, column) = buffer.offset_to_line_col(offset);
    if cache
        .current
        .as_ref()
        .is_none_or(|(current, _)| *current != line)
    {
        cache.line_context(buffer, line);
    }
    let context = &cache.current.as_ref().expect("queried line is cached").1;
    if context.kind != SourceInputContext::Markdown {
        return context.kind;
    }
    context
        .inline_regions
        .iter()
        .find(|(range, _)| range.contains(&column))
        .map_or(SourceInputContext::Markdown, |(_, kind)| *kind)
}

/// Classifies only the text before `offset`, excluding the marker/suffix at
/// that insertion point. The cached boundary is cloned: a speculative prefix
/// scan must not change the real line's context or its following scan state.
pub fn source_input_context_before(
    buffer: &Buffer,
    offset: usize,
    cache: &mut SourceContextCache,
) -> SourceInputContext {
    let (line, column) = buffer.offset_to_line_col(offset);
    let prefix = &buffer.line_content(line)[..column];
    let mut state = cache.state_before_line(buffer, line);
    let context = state.scan_line(prefix);
    if context.kind != SourceInputContext::Markdown {
        return context.kind;
    }
    source_inline_regions(prefix)
        .iter()
        .find(|(range, _)| range.contains(&column))
        .map_or(SourceInputContext::Markdown, |(_, kind)| *kind)
}

/// Whether `<` at `tag_start` is an actual tag position, rather than literal
/// markup in an attribute, raw-text element, comment, URL, code, math or YAML.
/// In particular, broad `Html` input context alone does not authorize tag edits.
pub fn source_html_tag_assistance_allowed(
    buffer: &Buffer,
    tag_start: usize,
    cache: &mut SourceContextCache,
) -> bool {
    if !buffer
        .text()
        .get(tag_start..)
        .is_some_and(|text| text.starts_with('<'))
    {
        return false;
    }
    let (line, column) = buffer.offset_to_line_col(tag_start);
    let content = buffer.line_content(line);
    let prefix = &content[..column];
    if source_escaped(content, column) {
        return false;
    }
    let mut state = cache.state_before_line(buffer, line);
    let context = state.scan_line(prefix);
    if matches!(
        context.kind,
        SourceInputContext::Code | SourceInputContext::Math | SourceInputContext::FrontMatter
    ) || state.html_assistance.region.is_some()
    {
        return false;
    }
    // Full current-line spans catch a matching inline closer after the tag,
    // without reading/copying any document prefix or interpreting this tag as
    // its own literal opener. A tag's own span starts AFTER its `<`.
    if source_inline_regions(content)
        .iter()
        .any(|(range, _)| range.contains(&column))
    {
        return false;
    }
    let token = prefix.rsplit(char::is_whitespace).next().unwrap_or("");
    !token.contains("://") && !token.starts_with("mailto:") && !token.starts_with("www.")
}

/// A delimiter search must not borrow an opener across one of these lines,
/// even when adjacent blocks have the same broad input context. This probe
/// leaves the cached real-line boundaries untouched.
pub fn source_context_boundary_before(
    buffer: &Buffer,
    line: usize,
    cache: &mut SourceContextCache,
) -> bool {
    if line >= buffer.line_count() {
        return true;
    }
    let before = cache.state_before_line(buffer, line);
    let mut after = before.clone();
    let context = after.scan_line(buffer.line_content(line));
    context.fence_opener.is_some()
        || context.ended_fence
        || context.html_boundary
        || before.fence != after.fence
        || before.math_closer != after.math_closer
        || (context.kind == SourceInputContext::Math && before.math_closer.is_none())
        || before.front_matter != after.front_matter
        || before.html != after.html
}

/// A single-cursor source edit touches only this line/selection. In particular,
/// continuing an ordered list never renumbers any existing lines.
pub fn source_enter_plan(
    buffer: &Buffer,
    cursor: Cursor,
    context_cache: &mut SourceContextCache,
) -> SourceEditPlan {
    let range = cursor.selection_range();
    let plain = SourceEditPlan::replace(range.clone(), "\n".into());
    if cursor.has_selection() {
        return plain;
    }
    let (line, col) = buffer.offset_to_line_col(cursor.offset);
    let content = buffer.line_content(line);
    let quote_len = markdown::blockquote_prefix_len(content);
    let list_prefix = source_list_prefix(content);
    let trimmed = content.trim_start_matches([' ', '\t']);
    let before = &content[..col];
    let block_candidate = col == content.len()
        && (trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
            || trimmed.starts_with("$$")
            || trimmed == "\\["
            || (line == 0 && trimmed.trim_start_matches('\u{feff}') == "---"));
    let indent_candidate = content.len() != trimmed.len()
        || before.trim_end().ends_with(['{', '[', '(', ':'])
        || before.contains(':');
    if list_prefix.as_ref().is_none_or(|prefix| col < prefix.end)
        && (quote_len == 0 || col < quote_len)
        && !block_candidate
        && !indent_candidate
    {
        return plain;
    }
    let context = context_cache.line_context(buffer, line);
    if col == content.len()
        && let Some(closer) = context.fence_opener.as_deref()
    {
        let prefix = &context.fence_prefix;
        let continuation =
            if context_cache.block_needs_closer(buffer, line, SourceInputContext::Code) {
                format!("\n{prefix}\n{prefix}{closer}")
            } else {
                format!("\n{prefix}")
            };
        return SourceEditPlan {
            range,
            text: continuation,
            cursor_offset: cursor.offset + 1 + prefix.len(),
        };
    }
    if col == content.len()
        && let Some(closer) = context.math_opener
    {
        let prefix = &context.fence_prefix;
        let text = if context_cache.block_needs_closer(buffer, line, SourceInputContext::Math) {
            format!("\n{prefix}\n{prefix}{closer}")
        } else {
            format!("\n{prefix}")
        };
        return SourceEditPlan {
            range,
            text,
            cursor_offset: cursor.offset + 1 + prefix.len(),
        };
    }
    if context.kind == SourceInputContext::FrontMatter {
        if context.front_matter_opener && col == content.len() {
            return SourceEditPlan {
                range,
                text: if context_cache.block_needs_closer(
                    buffer,
                    line,
                    SourceInputContext::FrontMatter,
                ) {
                    "\n\n---".into()
                } else {
                    "\n".into()
                },
                cursor_offset: cursor.offset + 1,
            };
        }
        return source_yaml_enter_plan(buffer, cursor, &context);
    }
    if context.code {
        return source_literal_enter_plan(content, cursor, col, &context);
    }
    if context
        .inline_regions
        .iter()
        .any(|(range, _)| range.contains(&col))
    {
        return plain;
    }
    let start = buffer.line_start(line);
    if let Some(prefix) = list_prefix {
        if col < prefix.end {
            return plain;
        }
        if content[prefix.end..].trim().is_empty() {
            let indent = prefix.start - quote_len;
            let text = if indent > 0 {
                format!(
                    "{}{}",
                    &content[..quote_len],
                    &content[quote_len + prefix.indent_step.min(indent)..]
                )
            } else {
                format!("{}\n", &content[..quote_len])
            };
            return SourceEditPlan::replace(start..buffer.line_end(line), text);
        }
        return SourceEditPlan::replace(
            range,
            format!("\n{}{}", &content[..prefix.start], prefix.continuation),
        );
    }
    if quote_len > 0 && col >= quote_len {
        if content[quote_len..].trim().is_empty() {
            return SourceEditPlan::replace(start..buffer.line_end(line), "\n".into());
        }
        return SourceEditPlan::replace(range, format!("\n{}", &content[..quote_len]));
    }
    plain
}

fn source_yaml_enter_plan(
    buffer: &Buffer,
    cursor: Cursor,
    context: &SourceLineContext,
) -> SourceEditPlan {
    let (line, col) = buffer.offset_to_line_col(cursor.offset);
    let content = buffer.line_content(line);
    let before = &content[..col];
    let leading = before.len() - before.trim_start_matches([' ', '\t']).len();
    let indent = &before[..leading];
    let mut prefix = indent.to_string();
    if !context.yaml_literal && !matches!(content.trim_end(), "---" | "...") {
        let (syntax, quote) = source_yaml_syntax(before, None);
        let body = syntax.trim_start();
        let sequence = body
            .strip_prefix('-')
            .is_some_and(|rest| rest.starts_with([' ', '\t']) || rest.is_empty());
        let value = source_yaml_value(&syntax);
        let flow = syntax
            .bytes()
            .any(|byte| matches!(byte, b'[' | b'{' | b']' | b'}'));
        let scalar_indent = source_yaml_block_indent(value);
        let child = !flow
            && quote.is_none()
            && ((syntax.trim_end().ends_with(':') && value.is_empty()) || scalar_indent.is_some());
        if child {
            let mapping_in_sequence = sequence && syntax.contains(':');
            prefix.extend(std::iter::repeat_n(
                ' ',
                scalar_indent.unwrap_or(2) + if mapping_in_sequence { 2 } else { 0 },
            ));
        } else if sequence && quote.is_none() {
            if body.trim() == "-" && col == content.len() {
                return SourceEditPlan::replace(
                    buffer.line_start(line) + leading..cursor.offset,
                    String::new(),
                );
            }
            let padding = body[1..].len() - body[1..].trim_start_matches([' ', '\t']).len();
            prefix.push('-');
            prefix.push_str(if padding == 0 {
                " "
            } else {
                &body[1..1 + padding]
            });
        }
    }
    SourceEditPlan::replace(cursor.selection_range(), format!("\n{prefix}"))
}

fn source_literal_enter_plan(
    content: &str,
    cursor: Cursor,
    col: usize,
    context: &SourceLineContext,
) -> SourceEditPlan {
    let prefix = &context.literal_prefix;
    if col < prefix.len() || (context.ended_fence && context.kind == SourceInputContext::Code) {
        return SourceEditPlan::replace(
            cursor.selection_range(),
            if col < prefix.len() {
                "\n".into()
            } else {
                format!("\n{prefix}")
            },
        );
    }
    let before = content[..col].trim_end();
    let after = &content[col..];
    let closing = match before.chars().next_back() {
        Some('{') => Some('}'),
        Some('[') => Some(']'),
        Some('(') => Some(')'),
        _ => None,
    };
    if context.kind == SourceInputContext::Code
        && let Some(closing) = closing
    {
        let step = if prefix.contains('\t') { "\t" } else { "    " };
        let padding = after.len() - after.trim_start_matches([' ', '\t']).len();
        let paired = after[padding..].starts_with(closing);
        return SourceEditPlan {
            range: cursor.offset..cursor.offset + if paired { padding } else { 0 },
            text: if paired {
                format!("\n{prefix}{step}\n{prefix}")
            } else {
                format!("\n{prefix}{step}")
            },
            cursor_offset: cursor.offset + 1 + prefix.len() + step.len(),
        };
    }
    SourceEditPlan::replace(cursor.selection_range(), format!("\n{prefix}"))
}

/// Remove a visible prefix only at its content boundary. Selections and literal
/// code fall through to ordinary grapheme deletion, never a semantic delete.
pub fn source_backspace_plan(
    buffer: &Buffer,
    cursor: Cursor,
    context_cache: &mut SourceContextCache,
) -> Option<SourceEditPlan> {
    if cursor.has_selection() {
        return None;
    }
    let (line, col) = buffer.offset_to_line_col(cursor.offset);
    let content = buffer.line_content(line);
    let quote_len = markdown::blockquote_prefix_len(content);
    let heading = source_heading_prefix(content).filter(|range| col == range.end);
    let range = if let Some(heading) = heading {
        Some(heading)
    } else if let Some(prefix) = source_list_prefix(content).filter(|prefix| col == prefix.end) {
        Some(prefix.start..prefix.end)
    } else if quote_len > 0 && col == quote_len {
        let leading = content.len() - content.trim_start_matches(' ').len();
        Some(leading..quote_len)
    } else {
        let leading = content.len() - content.trim_start_matches(' ').len();
        let body = &content[leading..];
        let hashes = body.bytes().take_while(|byte| *byte == b'#').count();
        let spaces = body[hashes..].len() - body[hashes..].trim_start_matches([' ', '\t']).len();
        ((1..=6).contains(&hashes) && spaces > 0 && col == leading + hashes + spaces)
            .then_some(leading..leading + hashes + spaces)
    }?;
    if source_input_context(buffer, cursor.offset, context_cache) != SourceInputContext::Markdown {
        return None;
    }
    let start = buffer.line_start(line);
    Some(SourceEditPlan::replace(
        start + range.start..start + range.end,
        String::new(),
    ))
}

fn source_heading_prefix(content: &str) -> Option<Range<usize>> {
    let mut offset = 0;
    while offset < content.len() {
        let rest = &content[offset..];
        offset += rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let body = &content[offset..];
        let hashes = body.bytes().take_while(|byte| *byte == b'#').count();
        let spaces = body[hashes..].len() - body[hashes..].trim_start_matches([' ', '\t']).len();
        if (1..=6).contains(&hashes) && spaces > 0 {
            return Some(offset..offset + hashes + spaces);
        }
        if let Some(width) = source_quote_width(body) {
            offset += width;
        } else if let Some(prefix) = source_list_prefix(body) {
            offset += prefix.end;
        } else {
            break;
        }
    }
    None
}

pub fn slash_menu_trigger(content: &str, column: usize, in_code: bool) -> bool {
    !in_code && content.trim() == "/" && column == content.len()
}

/// Only a slash on an otherwise blank Markdown line owns a live command query.
/// The offsets are UTF-8 byte offsets into the buffer, not character indices.
pub fn slash_menu_query<'a>(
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

pub fn paired_delimiter(input: &str) -> Option<(&'static str, &'static str)> {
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

pub fn paired_delimiter_at(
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

pub fn missing_wiki_link_closer(text: &str, cursor_offset: usize) -> &'static str {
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

pub fn is_auto_closing_delimiter(input: &str) -> bool {
    matches!(
        input,
        "]" | "}"
            | ")"
            | ">"
            | "\""
            | "'"
            | "］"
            | "】"
            | "｝"
            | "）"
            | "＞"
            | "》"
            | "〉"
            | "」"
            | "』"
            | "＂"
            | "＇"
            | "”"
            | "’"
    )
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

fn clamp_ime_offset(buffer: &Buffer, offset: usize, cumulative_delta: isize) -> usize {
    buffer.clamp_grapheme_offset(apply_offset_delta(offset, cumulative_delta))
}

fn source_offset_in_code_context(
    buffer: &Buffer,
    offset: usize,
    context_cache: &mut SourceContextCache,
) -> bool {
    source_input_context(buffer, offset, context_cache) != SourceInputContext::Markdown
}

pub fn code_fence_enter_closer(text: &str, line: usize, pending: bool) -> Option<String> {
    if pending {
        markdown::unclosed_code_fence_marker(text.lines().nth(line)?, 0)
    } else {
        markdown::unclosed_code_fence_marker(text, line)
    }
}

pub fn apply_offset_delta(offset: usize, delta: isize) -> usize {
    if delta >= 0 {
        offset.saturating_add(delta as usize)
    } else {
        offset.saturating_sub((-delta) as usize)
    }
}
