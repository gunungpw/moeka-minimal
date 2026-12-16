//! Outline indexing for source documents: heading extraction
//! over decorations or lazily-parsed source, with incremental
//! updates after edits. Rendering stays in the editor.

use gpui::SharedString;
use moeka_markdown::incremental::leading_front_matter_line_range;
use moeka_markdown::markdown::{BlockType, LineDecoration};
use moeka_text::buffer::Buffer;
#[derive(Clone)]
pub struct OutlineHeading {
    pub line: usize,
    pub level: u8,
    pub text: SharedString,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceLineKind {
    Text,
    Heading(u8),
    Blank,
    Structural,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SourceLineCheckpoint {
    fingerprint: u64,
    prefix: u64,
    kind: SourceLineKind,
    fence_candidate: bool,
    math_candidate: bool,
}

impl SourceLineCheckpoint {
    fn new(source: &str) -> Self {
        use std::hash::{Hash, Hasher};
        let fingerprint = |text: &str| {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut hash);
            hash.finish()
        };
        let mut content = source.trim_start_matches([' ', '\t']);
        while let Some(rest) = content.strip_prefix('>') {
            content = rest.trim_start_matches([' ', '\t']);
        }
        let prefix_len = source.len() - content.len();
        let fence_content = content.trim_start_matches(['-', '+', '*', ' ', '\t']);
        let fence_candidate = fence_content.starts_with(['`', '~'])
            || content[moeka_markdown::markdown::ordered_list_prefix_len(content)..]
                .starts_with(['`', '~']);
        let math_candidate =
            source.contains("$$") || source.contains("\\[") || source.contains("\\]");
        let kind = if content.trim().is_empty() {
            SourceLineKind::Blank
        } else if !math_candidate && let Some((level, _)) = atx_outline_heading(source) {
            SourceLineKind::Heading(level)
        } else if content.chars().next().is_some_and(|ch| {
            ch.is_alphanumeric() || matches!(ch, '\'' | '"' | '(' | ')' | '{' | '}')
        }) && moeka_markdown::markdown::ordered_list_prefix_len(content) == 0
            && !content.contains(['$', '\\', '`', '~', '<', '>', '[', ']', '|'])
        {
            SourceLineKind::Text
        } else {
            SourceLineKind::Structural
        };
        Self {
            fingerprint: fingerprint(source),
            prefix: fingerprint(&source[..prefix_len]),
            kind,
            fence_candidate,
            math_candidate,
        }
    }
}

pub static EMPTY_SOURCE_HEADINGS: Vec<OutlineHeading> = Vec::new();

#[derive(Clone, Default)]
pub struct SourceOutline {
    pub headings: Vec<OutlineHeading>,
    pub math_ranges: Vec<std::ops::Range<usize>>,
    pub code_ranges: Vec<std::ops::Range<usize>>,
    pub line_checkpoints: Vec<SourceLineCheckpoint>,
    front_matter_end: usize,
    pub updated_lines: usize,
}

impl SourceOutline {
    /// Reuse source ownership when changed rows cannot change Markdown block
    /// structure. Checkpoints let a widened parser dirty range skip unchanged
    /// fences without rereading the rest of the document or its canonical roles.
    fn update_after_edit(
        &mut self,
        buffer: &Buffer,
        start: usize,
        old_end: usize,
        new_end: usize,
    ) -> bool {
        if start > old_end
            || start > new_end
            || old_end > self.line_checkpoints.len()
            || new_end > buffer.line_count()
            || self.line_checkpoints.len() - old_end + new_end != buffer.line_count()
        {
            return false;
        }
        let replacements: Vec<_> = (start..new_end)
            .map(|line| SourceLineCheckpoint::new(buffer.line_content(line)))
            .collect();
        self.updated_lines = replacements.len();
        let old = &self.line_checkpoints[start..old_end];
        let prefix = old
            .iter()
            .zip(&replacements)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(replacements[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let start = start + prefix;
        let old_end = old_end - suffix;
        let new_end = new_end - suffix;
        let replacements = &replacements[prefix..replacements.len() - suffix];
        if start == old_end && replacements.is_empty() {
            return true;
        }
        if start < self.front_matter_end {
            return false;
        }
        let removed = &self.line_checkpoints[start..old_end];
        let reference = removed
            .first()
            .or_else(|| replacements.first())
            .expect("invariant: both-removed-empty case returned above");
        let same_prefix = removed
            .iter()
            .chain(replacements)
            .all(|line| line.prefix == reference.prefix);
        let within_body = |ranges: &[std::ops::Range<usize>]| {
            let index = ranges.partition_point(|range| range.start < start);
            index.checked_sub(1).is_some_and(|index| {
                let range = &ranges[index];
                start < range.end.saturating_sub(1) && old_end <= range.end.saturating_sub(1)
            })
        };
        let in_math = within_body(&self.math_ranges);
        let in_code = within_body(&self.code_ranges);
        let literal_safe = (in_math || in_code)
            && same_prefix
            && removed
                .iter()
                .chain(replacements)
                .all(|line| !line.fence_candidate && (!in_math || !line.math_candidate));
        let ordinary_safe = same_prefix
            && matches!(
                reference.kind,
                SourceLineKind::Text | SourceLineKind::Heading(_)
            )
            && removed
                .iter()
                .chain(replacements)
                .all(|line| line.kind == reference.kind);
        if !literal_safe && !ordinary_safe {
            return false;
        }
        let delta = new_end as isize - old_end as isize;
        if delta != 0 && !literal_safe {
            if reference.kind != SourceLineKind::Text {
                return false;
            }
            // Inserting paragraph rows beside a setext heading can make new
            // rows part of that heading. Leave that structural change to rebuild.
            let first = self
                .headings
                .partition_point(|heading| heading.line < start.saturating_sub(1));
            if self.headings[first..]
                .iter()
                .take_while(|heading| heading.line <= old_end)
                .any(|heading| {
                    !matches!(
                        self.line_checkpoints[heading.line].kind,
                        SourceLineKind::Heading(_)
                    )
                })
            {
                return false;
            }
        }
        let first = self
            .headings
            .partition_point(|heading| heading.line < start);
        for heading in self.headings[first..]
            .iter_mut()
            .take_while(|heading| heading.line < old_end)
        {
            *heading = source_outline_heading(buffer, heading.line, heading.level);
        }
        if delta != 0 {
            let first = self
                .headings
                .partition_point(|heading| heading.line < old_end);
            for heading in &mut self.headings[first..] {
                heading.line = heading.line.saturating_add_signed(delta);
            }
            for ranges in [&mut self.math_ranges, &mut self.code_ranges] {
                let first = ranges.partition_point(|range| range.end <= start);
                for range in &mut ranges[first..] {
                    if range.start >= old_end {
                        range.start = range.start.saturating_add_signed(delta);
                    }
                    range.end = range.end.saturating_add_signed(delta);
                }
            }
        }
        self.line_checkpoints
            .splice(start..old_end, replacements.iter().copied());
        true
    }
}

const MAX_INLINE_OUTLINE_EDIT_LINES: usize = 64;

pub fn remap_outline_line(
    line: usize,
    transfer: &crate::fold::FoldAnchorTransfer,
    buffer: &Buffer,
) -> Option<usize> {
    if transfer.fold_line_swap.is_some() || line == transfer.start_line {
        return crate::fold::remapped_fold_anchor_offset(
            line,
            buffer.line_start(line),
            transfer,
            buffer,
        );
    }
    if line < transfer.start_line {
        Some(line)
    } else if line >= transfer.old_end_line_exclusive {
        Some(line.saturating_add_signed(
            transfer.new_end_line_exclusive as isize - transfer.old_end_line_exclusive as isize,
        ))
    } else {
        None
    }
}

#[derive(Clone, Default)]
pub struct MarkdownOutlineIndex {
    pub headings: Vec<OutlineHeading>,
    fence_before_line: Vec<u16>,
    pub source: Option<SourceOutline>,
    pending_source_headings: Option<Vec<OutlineHeading>>,
    pub needs_rebuild: bool,
}

fn remap_heading_snapshot(
    headings: &mut Vec<OutlineHeading>,
    buffer: &Buffer,
    start: usize,
    old_end: usize,
    new_end: usize,
) {
    let delta = new_end as isize - old_end as isize;
    let replacements = (start
        ..new_end
            .min(start.saturating_add(MAX_INLINE_OUTLINE_EDIT_LINES))
            .min(buffer.line_count()))
        .filter_map(|line| outline_heading(buffer, line, 0))
        .collect::<Vec<_>>();
    headings.retain_mut(|heading| {
        if heading.line >= old_end {
            heading.line = heading.line.saturating_add_signed(delta);
        } else if heading.line >= start {
            let replacement = replacements.iter().find(|candidate| {
                candidate.level == heading.level && candidate.text == heading.text
            });
            let Some(replacement) = replacement else {
                return false;
            };
            *heading = replacement.clone();
        }
        heading.line < buffer.line_count()
    });
    headings.sort_by_key(|heading| heading.line);
    headings.dedup_by_key(|heading| heading.line);
}

impl MarkdownOutlineIndex {
    pub fn display_headings(&self, source_mode: bool) -> &Vec<OutlineHeading> {
        if source_mode {
            self.source
                .as_ref()
                .map(|source| &source.headings)
                .or(self.pending_source_headings.as_ref())
                .unwrap_or(&EMPTY_SOURCE_HEADINGS)
        } else {
            &self.headings
        }
    }

    pub fn rebuild(buffer: &Buffer) -> Self {
        let mut index = Self {
            headings: Vec::new(),
            fence_before_line: vec![0; buffer.line_count() + 1],
            source: None,
            pending_source_headings: None,
            needs_rebuild: false,
        };
        let mut state = 0;
        for line in 0..buffer.line_count() {
            index.fence_before_line[line] = state;
            state = next_fence_state(buffer.line_content(line), state);
            if let Some(heading) = outline_heading(buffer, line, state) {
                index.headings.push(heading);
            }
        }
        index.fence_before_line[buffer.line_count()] = state;
        index
    }

    /// `start_line` is the actual edit start, not a parser-expanded dirty start.
    pub fn update_after_edit(
        &mut self,
        buffer: &Buffer,
        start_line: usize,
        old_end_line_exclusive: usize,
        new_end_line_exclusive: usize,
    ) {
        let old_line_count = self.fence_before_line.len().saturating_sub(1);
        if self.needs_rebuild
            || old_end_line_exclusive
                .max(new_end_line_exclusive)
                .saturating_sub(start_line)
                > MAX_INLINE_OUTLINE_EDIT_LINES
            || start_line > old_end_line_exclusive
            || start_line > new_end_line_exclusive
            || old_end_line_exclusive > old_line_count
            || new_end_line_exclusive > buffer.line_count()
            || old_line_count - old_end_line_exclusive + new_end_line_exclusive
                != buffer.line_count()
        {
            if let Some(source) = self.source.take() {
                self.pending_source_headings = Some(source.headings);
            }
            if let Some(headings) = self.pending_source_headings.as_mut() {
                remap_heading_snapshot(
                    headings,
                    buffer,
                    start_line,
                    old_end_line_exclusive,
                    new_end_line_exclusive,
                );
            }
            remap_heading_snapshot(
                &mut self.headings,
                buffer,
                start_line,
                old_end_line_exclusive,
                new_end_line_exclusive,
            );
            self.needs_rebuild = true;
            return;
        }
        if self.source.as_mut().is_some_and(|source| {
            !source.update_after_edit(
                buffer,
                start_line,
                old_end_line_exclusive,
                new_end_line_exclusive,
            )
        }) {
            self.pending_source_headings = self.source.take().map(|source| source.headings);
        }
        if self.source.is_none() {
            if let Some(headings) = self.pending_source_headings.as_mut() {
                remap_heading_snapshot(
                    headings,
                    buffer,
                    start_line,
                    old_end_line_exclusive,
                    new_end_line_exclusive,
                );
            }
        } else {
            self.pending_source_headings = None;
        }
        let line_delta = new_end_line_exclusive as isize - old_end_line_exclusive as isize;
        let start = start_line.min(buffer.line_count());
        let old_end = old_end_line_exclusive.min(old_line_count).max(start);
        let new_end = new_end_line_exclusive.min(buffer.line_count()).max(start);

        let old_inner_start = (start + 1).min(self.fence_before_line.len());
        let old_inner_end = old_end.min(self.fence_before_line.len());
        let new_inner_count = new_end.saturating_sub(start + 1);
        self.fence_before_line.splice(
            old_inner_start..old_inner_end,
            std::iter::repeat_n(0, new_inner_count),
        );
        self.fence_before_line.resize(buffer.line_count() + 1, 0);

        // Remove old-coordinate headings before shifting the suffix into new coordinates.
        self.headings
            .retain(|heading| heading.line < start || heading.line >= old_end);
        if line_delta != 0 {
            let first = self
                .headings
                .partition_point(|heading| heading.line < old_end);
            for heading in &mut self.headings[first..] {
                heading.line = heading.line.saturating_add_signed(line_delta);
            }
        }

        let scan_start = start.saturating_sub(1);
        let mut scan_end = new_end.max(scan_start + 1).min(buffer.line_count());
        let mut state = self.fence_before_line[scan_start];
        let mut line = scan_start;
        while line < buffer.line_count() {
            self.fence_before_line[line] = state;
            let next = next_fence_state(buffer.line_content(line), state);
            let previous_next = self.fence_before_line[line + 1];
            self.fence_before_line[line + 1] = next;
            line += 1;
            state = next;
            scan_end = line;
            if line >= new_end && next == previous_next {
                break;
            }
            if line - scan_start >= MAX_INLINE_OUTLINE_EDIT_LINES {
                if let Some(source) = self.source.take() {
                    self.pending_source_headings = Some(source.headings);
                }
                self.needs_rebuild = true;
                return;
            }
        }

        let replace_start = self
            .headings
            .partition_point(|heading| heading.line < scan_start);
        let replace_end = self
            .headings
            .partition_point(|heading| heading.line < scan_end);
        let replacement = (scan_start..scan_end)
            .filter_map(|line| outline_heading(buffer, line, self.fence_before_line[line + 1]))
            .collect::<Vec<_>>();
        self.headings
            .splice(replace_start..replace_end, replacement);
    }
}

fn structural_line_content(content: &str) -> Option<&str> {
    let leading = content.bytes().take_while(|byte| *byte == b' ').count();
    if leading > 3 {
        return None;
    }
    let mut content = &content[leading..];
    while let Some(rest) = content.strip_prefix('>') {
        content = rest.strip_prefix([' ', '\t']).unwrap_or(rest);
    }
    Some(content)
}

fn atx_outline_heading(content: &str) -> Option<(u8, &str)> {
    let content = structural_line_content(content)?;
    let marker_len = content.bytes().take_while(|byte| *byte == b'#').count();
    if !(1..=6).contains(&marker_len)
        || !content
            .as_bytes()
            .get(marker_len)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        return None;
    }
    let text = content[marker_len..]
        .trim()
        .trim_end_matches('#')
        .trim_end();
    Some((marker_len as u8, text))
}

fn next_fence_state(content: &str, state: u16) -> u16 {
    let Some(content) = structural_line_content(content) else {
        return state;
    };
    let marker = content.as_bytes().first().copied().unwrap_or_default();
    if !matches!(marker, b'`' | b'~') {
        return state;
    }
    let marker_len = content.bytes().take_while(|byte| *byte == marker).count();
    if marker_len < 3 {
        return state;
    }
    let encoded = u16::from(marker == b'~') << 8 | marker_len.min(255) as u16;
    if state == 0 {
        encoded
    } else {
        let state_marker = if state >> 8 == 0 { b'`' } else { b'~' };
        let state_len = usize::from(state & 0xff);
        if marker == state_marker
            && marker_len >= state_len
            && content[marker_len..].trim().is_empty()
        {
            0
        } else {
            state
        }
    }
}

fn outline_heading(buffer: &Buffer, line: usize, state_after_line: u16) -> Option<OutlineHeading> {
    if state_after_line != 0 {
        return None;
    }
    let content = buffer.line_content(line);
    if let Some((level, text)) = atx_outline_heading(content) {
        return Some(OutlineHeading {
            line,
            level,
            text: SharedString::from(text.to_string()),
        });
    }

    let trimmed = structural_line_content(content)?.trim();
    let setext_level = if trimmed.len() >= 3 && trimmed.bytes().all(|byte| byte == b'=') {
        Some(1)
    } else if trimmed.len() >= 3 && trimmed.bytes().all(|byte| byte == b'-') {
        Some(2)
    } else {
        None
    };
    let level = setext_level?;
    let text_line = line.checked_sub(1)?;
    let text = structural_line_content(buffer.line_content(text_line))?.trim();
    let previous_is_list_item = text
        .as_bytes()
        .first()
        .is_some_and(|marker| matches!(marker, b'-' | b'*' | b'+'))
        && text
            .as_bytes()
            .get(1)
            .is_some_and(|separator| matches!(separator, b' ' | b'\t'))
        || moeka_markdown::markdown::ordered_list_prefix_len(text) > 0;
    if previous_is_list_item {
        return None;
    }
    (!text.is_empty()).then(|| OutlineHeading {
        line: text_line,
        level,
        text: SharedString::from(text.to_string()),
    })
}

/// Use canonical parser roles for eager Source documents and a cached lexical
/// pass for lazy ones, whose offscreen rows intentionally remain undecorated.
/// In particular, a literal `# heading` inside code must never enter the outline.
pub fn source_outline_data(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    lazy: bool,
) -> SourceOutline {
    let (boundaries, math_ranges, code_ranges) = if lazy {
        crate::fold::source_fold_structure(buffer, decorations)
    } else {
        let boundaries = decorations
            .iter()
            .enumerate()
            .filter_map(|(line, decoration)| match decoration.block_type {
                BlockType::Heading(level) => Some((line, level)),
                _ => None,
            })
            .collect();
        let structure = crate::fold::source_fold_structure(buffer, decorations);
        (boundaries, structure.1, structure.2)
    };
    let headings = boundaries
        .into_iter()
        .map(|(line, level)| source_outline_heading(buffer, line, level))
        .collect();
    SourceOutline {
        headings,
        math_ranges,
        code_ranges,
        line_checkpoints: (0..buffer.line_count())
            .map(|line| SourceLineCheckpoint::new(buffer.line_content(line)))
            .collect(),
        front_matter_end: leading_front_matter_line_range(buffer).map_or(0, |range| range.end),
        updated_lines: 0,
    }
}

pub fn source_outline_heading(buffer: &Buffer, line: usize, level: u8) -> OutlineHeading {
    let raw = buffer.line_content(line);
    let text = atx_outline_heading(raw)
        .map(|(_, text)| text)
        .unwrap_or_else(|| structural_line_content(raw).unwrap_or(raw).trim());
    OutlineHeading {
        line,
        level,
        text: SharedString::from(text.to_string()),
    }
}

pub fn source_outline_headings(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    lazy: bool,
) -> Vec<OutlineHeading> {
    source_outline_data(buffer, decorations, lazy).headings
}

#[cfg(test)]
mod tests {
    use super::*;
    use moeka_markdown::markdown::parse_decorations;

    fn summary(headings: &[OutlineHeading]) -> Vec<(usize, u8, String)> {
        headings
            .iter()
            .map(|heading| (heading.line, heading.level, heading.text.to_string()))
            .collect()
    }

    #[test]
    fn source_outline_heading_strips_atx_markers() {
        let buffer = Buffer::from_text("# Title ##\n##Sub\nplain\n");
        let heading = source_outline_heading(&buffer, 0, 1);
        assert_eq!((heading.line, heading.level), (0, 1));
        assert_eq!(heading.text.as_ref(), "Title");
        // No space after the markers: not an ATX heading, raw text kept.
        let not_atx = source_outline_heading(&buffer, 1, 2);
        assert_eq!((not_atx.line, not_atx.level), (1, 2));
        assert_eq!(not_atx.text.as_ref(), "##Sub");
    }

    #[test]
    fn source_outline_headings_eager_ignores_fenced_code() {
        let text = "# A\ntext\n```\n# code\n```\n## B\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        assert_eq!(
            summary(&source_outline_headings(&buffer, &decorations, false)),
            vec![(0, 1, "A".to_string()), (5, 2, "B".to_string())]
        );
    }

    #[test]
    fn source_outline_headings_lazy_matches_eager_on_fences() {
        let text = "# A\ntext\n```\n# code\n```\n## B\n";
        let buffer = Buffer::from_text(text);
        assert_eq!(
            summary(&source_outline_headings(&buffer, &[], true)),
            vec![(0, 1, "A".to_string()), (5, 2, "B".to_string())]
        );
    }

    #[test]
    fn source_outline_headings_lazy_setext() {
        let buffer = Buffer::from_text("Title\n===\nbody\n");
        assert_eq!(
            summary(&source_outline_headings(&buffer, &[], true)),
            vec![(0, 1, "Title".to_string())]
        );
    }

    #[test]
    fn source_outline_data_collects_ranges_and_checkpoints() {
        let text = "# A\n$$\nx\n$$\n```\ncode\n```\n";
        let buffer = Buffer::from_text(text);
        let decorations = parse_decorations(text);
        let outline = source_outline_data(&buffer, &decorations, false);
        assert_eq!(summary(&outline.headings), vec![(0, 1, "A".to_string())]);
        assert_eq!(outline.math_ranges, vec![1..4]);
        assert_eq!(outline.code_ranges, vec![4..7]);
        assert_eq!(outline.line_checkpoints.len(), buffer.line_count());
        assert_eq!(outline.updated_lines, 0);
    }

    #[test]
    fn rebuild_finds_headings_outside_fences_only() {
        let buffer = Buffer::from_text("# A\n```\n# code\n```\n## B\n");
        let index = MarkdownOutlineIndex::rebuild(&buffer);
        assert_eq!(
            summary(&index.headings),
            vec![(0, 1, "A".to_string()), (4, 2, "B".to_string())]
        );
        assert!(!index.needs_rebuild);
        // Rich mode shows the rebuilt headings; source mode has no source
        // snapshot yet and falls back to the empty static list.
        assert_eq!(
            summary(index.display_headings(false)),
            vec![(0, 1, "A".to_string()), (4, 2, "B".to_string())]
        );
        assert!(index.display_headings(true).is_empty());
    }

    #[test]
    fn rebuild_empty_buffer_has_no_headings() {
        let buffer = Buffer::from_text("");
        let index = MarkdownOutlineIndex::rebuild(&buffer);
        assert!(index.headings.is_empty());
        assert!(index.display_headings(false).is_empty());
        assert!(index.display_headings(true).is_empty());
    }

    #[test]
    fn update_after_edit_shifts_headings_below_an_insertion() {
        let mut index = MarkdownOutlineIndex::rebuild(&Buffer::from_text("# A\nx\n## B\n"));
        let buffer = Buffer::from_text("# A\nx\ny\n## B\n");
        // One line inserted at line 2: old lines 2..3 replaced by 2..4.
        index.update_after_edit(&buffer, 2, 3, 4);
        assert!(!index.needs_rebuild);
        assert_eq!(
            summary(&index.headings),
            vec![(0, 1, "A".to_string()), (3, 2, "B".to_string())]
        );
    }

    #[test]
    fn update_after_edit_out_of_range_marks_needs_rebuild() {
        let mut index = MarkdownOutlineIndex::rebuild(&Buffer::from_text("# A\nx\n"));
        let buffer = Buffer::from_text("# A\nx\ny\n");
        index.update_after_edit(&buffer, 2, 3, 99);
        assert!(index.needs_rebuild);
    }

    #[test]
    fn remap_outline_line_cases() {
        let buffer = Buffer::from_text("a\nb\nc\nd\ne\nf\ng\nh");
        let transfer = crate::fold::FoldAnchorTransfer {
            start_line: 2,
            old_end_line_exclusive: 5,
            new_end_line_exclusive: 7,
            ..crate::fold::FoldAnchorTransfer::default()
        };
        // Before the replaced region: unchanged.
        assert_eq!(remap_outline_line(1, &transfer, &buffer), Some(1));
        // Inside the replaced region (other than its start): dropped.
        assert_eq!(remap_outline_line(3, &transfer, &buffer), None);
        assert_eq!(remap_outline_line(4, &transfer, &buffer), None);
        // At/past the old end: shifted by the line delta (+2).
        assert_eq!(remap_outline_line(5, &transfer, &buffer), Some(7));
        assert_eq!(remap_outline_line(7, &transfer, &buffer), Some(9));

        // A fold-line swap takes precedence over the region logic.
        let swap = crate::fold::FoldAnchorTransfer {
            fold_line_swap: Some(1),
            ..transfer
        };
        assert_eq!(remap_outline_line(1, &swap, &buffer), Some(2));
        assert_eq!(remap_outline_line(2, &swap, &buffer), Some(1));
    }
}
