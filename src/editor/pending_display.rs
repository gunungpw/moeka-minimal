// Pending edit/scroll state, line-display transfer, and sparse line
// geometry, split out of mod.rs (Phase 2 file-size reduction; behaviour
// unchanged).
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingPreviewReveal {
    pub(crate) scroll_offset: f32,
}

pub(crate) struct PendingHistoryTransaction {
    pub(super) before_view: history_store::SnapshotViewState,
    pub(super) merge_with_previous: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingTypingScrollGuard {
    pub(crate) line: usize,
    pub(crate) cursor_offset: usize,
    pub(crate) viewport_height: f32,
    pub(crate) scroll_offset: f32,
}

/// Anchors a clicked line to its current on-screen position so that a focus
/// change which re-folds/expands content above it does not make the view jump.
/// Captured at click time (old layout) and reconciled after the next layout.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClickScrollAnchor {
    pub(crate) line: usize,
    pub(crate) rel_y_before: f32,
    pub(crate) scroll_before: f32,
}

pub(crate) struct PendingLineDisplayTransfer {
    pub(super) cached_lines: LineDisplayCache,
    pub(super) folded_anchor_offsets: Vec<(usize, usize)>,
    pub(super) folded_image_anchor_offsets: Vec<(usize, usize)>,
    pub(super) fit_width_image_anchor_offsets: Vec<(usize, usize)>,
    pub(super) start_line: usize,
    pub(super) replaced_start_line: bool,
    pub(super) fold_line_swap: Option<usize>,
    pub(super) replaced_start_offset: usize,
    pub(super) replaced_end_offset: usize,
    pub(super) inserted_len: usize,
    pub(super) old_end_line_exclusive: usize,
    pub(super) new_end_line_exclusive: usize,
    pub(super) dirty_start_line: usize,
    pub(super) dirty_end_line_exclusive: usize,
    pub(super) markdown_plain_decoration_transfer: bool,
    pub(super) force_full_markdown_reparse: bool,
    /// Net change in buffer byte length caused by the edit
    /// (`inserted_text.len() - replaced_range.len()`). Used to shift the
    /// absolute offsets stored in suffix decorations when splicing
    /// incrementally.
    pub(super) byte_delta: isize,
}

pub(super) fn stable_markdown_layout_context(
    decorations: &[LineDecoration],
    line: usize,
) -> Option<[Option<LineDecoration>; 3]> {
    let decoration = decorations.get(line)?;
    if decoration.block_type != BlockType::Normal
        || !decoration.block_contexts.is_empty()
        || decoration.table_info.is_some()
    {
        return None;
    }
    Some([
        line.checked_sub(1)
            .and_then(|previous| decorations.get(previous))
            .cloned(),
        Some(decoration.clone()),
        decorations.get(line + 1).cloned(),
    ])
}

impl PendingLineDisplayTransfer {
    pub(super) fn apply(mut self, new_line_count: usize) -> LineDisplayCache {
        let replace_start = self.start_line.min(self.cached_lines.len());
        let replace_end = self
            .old_end_line_exclusive
            .min(self.cached_lines.len())
            .max(replace_start);
        let inserted_line_count = self.new_end_line_exclusive.saturating_sub(self.start_line);
        if replace_end - replace_start == inserted_line_count {
            for line in &mut self.cached_lines[replace_start..replace_end] {
                *line = None;
            }
        } else {
            self.cached_lines.splice(
                replace_start..replace_end,
                std::iter::repeat_with(|| None).take(inserted_line_count),
            );
        }

        if self.cached_lines.len() > new_line_count {
            self.cached_lines.truncate(new_line_count);
        } else if self.cached_lines.len() < new_line_count {
            self.cached_lines.resize_with(new_line_count, || None);
        }

        let dirty_start = self.dirty_start_line.min(new_line_count);
        let dirty_end = self.dirty_end_line_exclusive.min(new_line_count);
        for line_idx in dirty_start..dirty_end {
            self.cached_lines[line_idx] = None;
        }

        self.cached_lines
    }

    /// Splice default (plain) decorations over the edited line range. Shared
    /// by text tabs and by markdown edits that provably stay plain text.
    pub(super) fn apply_plain_decoration_transfer(&self, decorations: &mut Vec<LineDecoration>) {
        let replace_start = self.start_line.min(decorations.len());
        let replace_end = self.old_end_line_exclusive.min(decorations.len());
        let inserted_line_count = self.new_end_line_exclusive.saturating_sub(self.start_line);
        let default_decoration = LineDecoration::default();

        if replace_end - replace_start == inserted_line_count {
            for decoration in &mut decorations[replace_start..replace_end] {
                *decoration = default_decoration.clone();
            }
        } else {
            decorations.splice(
                replace_start..replace_end,
                (0..inserted_line_count).map(|_| default_decoration.clone()),
            );
        }
        let line_delta =
            self.new_end_line_exclusive as isize - self.old_end_line_exclusive as isize;
        if line_delta != 0 || self.byte_delta != 0 {
            for decoration in decorations
                .iter_mut()
                .skip(replace_start + inserted_line_count)
            {
                offset_decoration_positions(decoration, line_delta, self.byte_delta);
            }
        }
        if decorations.is_empty() {
            decorations.push(LineDecoration::default());
        }
    }
}

pub(super) fn restore_stable_layout_lines<T>(
    layout: &mut [Option<T>],
    retained: impl IntoIterator<Item = (usize, T)>,
) {
    for (line, info) in retained {
        if let Some(slot) = layout.get_mut(line) {
            *slot = Some(info);
        }
    }
}

pub(super) fn invalidate_cached_line_entries<T>(cache: &mut [Option<T>], lines: &[usize]) {
    for &line in lines {
        if let Some(entry) = cache.get_mut(line) {
            *entry = None;
        }
    }
}

pub(super) fn line_display_transfer_line_bounds(
    buffer: &Buffer,
    replaced_range: &Range<usize>,
    inserted_text: &str,
) -> (usize, usize, usize) {
    let start = replaced_range.start.min(buffer.len());
    let end = replaced_range.end.min(buffer.len());
    let start_line = buffer.offset_to_line_col(start).0;
    let end_probe = end
        .saturating_sub(usize::from(end > start))
        .min(buffer.len());
    let old_end_line = buffer.offset_to_line_col(end_probe).0;
    let mut old_end_line_exclusive = old_end_line + 1;

    if end > start && end < buffer.len() {
        let end_line = buffer.offset_to_line_col(end).0;
        if end_line > old_end_line && end == buffer.line_start(end_line) {
            old_end_line_exclusive = (end_line + 1).min(buffer.line_count());
        }
    }

    let new_line_count = inserted_text.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let new_end_line_exclusive = start_line + new_line_count;

    (start_line, old_end_line_exclusive, new_end_line_exclusive)
}

pub(super) fn list_indent_width_for_source(
    decoration: &LineDecoration,
    source: &str,
) -> Option<usize> {
    match decoration.block_type {
        BlockType::OrderedList => Some(3),
        BlockType::TaskList(_) => {
            let quote = markdown::blockquote_prefix_len(source);
            let body = source[quote..].trim_start_matches([' ', '\t']);
            Some(if markdown::ordered_list_prefix_len(body) > 0 {
                3
            } else {
                2
            })
        }
        BlockType::UnorderedList => Some(2),
        BlockType::Normal | BlockType::Blockquote if decoration.table_info.is_none() => {
            let quote = markdown::blockquote_prefix_len(source);
            let content = source[quote..].trim_start_matches([' ', '\t']);
            let column = source.len() - content.len();
            if decoration
                .protected_ranges
                .iter()
                .any(|range| range.contains(&column))
            {
                return None;
            }
            (markdown::ordered_list_prefix_len(content) > 0).then_some(3)
        }
        _ => None,
    }
}

pub(super) fn ordered_list_near_line(decorations: &[LineDecoration], line: usize) -> bool {
    (line.saturating_sub(1)
        ..=line
            .saturating_add(1)
            .min(decorations.len().saturating_sub(1)))
        .any(|line| {
            decorations.get(line).is_some_and(|decoration| {
                decoration.block_type == BlockType::OrderedList
                    || (matches!(decoration.block_type, BlockType::TaskList(_))
                        && decoration
                            .block_contexts
                            .contains(&markdown::BlockContext::OrderedList))
            })
        })
}

pub(super) fn markdown_plain_structural_edit_is_safe(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    replaced_range: &Range<usize>,
    inserted_text: &str,
    start_line: usize,
    old_end_line_exclusive: usize,
) -> bool {
    if !inserted_text.contains('\n') && old_end_line_exclusive == start_line.saturating_add(1) {
        return false;
    }
    if old_end_line_exclusive > decorations.len()
        || !decorations[start_line..old_end_line_exclusive]
            .iter()
            .all(markdown_decoration_is_plain_text)
    {
        return false;
    }

    let region_start = buffer.line_start(start_line);
    let region_end = if old_end_line_exclusive < buffer.line_count() {
        buffer.line_start(old_end_line_exclusive)
    } else {
        buffer.len()
    };
    if replaced_range.start < region_start || replaced_range.end > region_end {
        return false;
    }

    let mut edited = String::with_capacity(
        region_end - region_start - (replaced_range.end - replaced_range.start)
            + inserted_text.len(),
    );
    edited.push_str(&buffer.text()[region_start..replaced_range.start]);
    edited.push_str(inserted_text);
    edited.push_str(&buffer.text()[replaced_range.end..region_end]);
    edited.split('\n').all(markdown_plain_line_is_safe)
}

pub(super) fn markdown_plain_line_is_safe(line: &str) -> bool {
    if line.starts_with('\t') || line.starts_with("    ") || line.ends_with("  ") {
        return false;
    }
    if line.chars().any(|ch| {
        matches!(
            ch,
            '#' | '*'
                | '_'
                | '`'
                | '~'
                | '['
                | ']'
                | '('
                | ')'
                | '!'
                | '<'
                | '>'
                | '|'
                | ':'
                | '-'
                | '+'
                | '='
                | '\\'
                | '$'
                | '&'
        )
    }) {
        return false;
    }

    let trimmed = line.trim_start_matches([' ', '\t']);
    crate::markdown::ordered_list_prefix_len(trimmed) == 0
}

#[derive(Default)]
pub(super) struct SparseLineGeometry {
    pub(super) line_count: usize,
    pub(super) default_height: f64,
    pub(super) measured_deltas: BTreeMap<usize, f64>,
    pub(super) block_delta_tree: Vec<f64>,
}

impl SparseLineGeometry {
    pub(super) fn reset(&mut self, line_count: usize, default_height: f64) {
        self.line_count = line_count;
        self.default_height = default_height;
        self.measured_deltas.clear();
        let block_count = line_count.div_ceil(SPARSE_LINE_GEOMETRY_BLOCK_LINES);
        self.block_delta_tree.clear();
        self.block_delta_tree.resize(block_count + 1, 0.0);
    }

    pub(super) fn ensure_dimensions(&mut self, line_count: usize, default_height: f64) {
        if self.line_count != line_count || (self.default_height - default_height).abs() > 0.01 {
            self.reset(line_count, default_height);
        }
    }

    fn add_block_delta(&mut self, block: usize, delta: f64) {
        let mut index = block + 1;
        while index < self.block_delta_tree.len() {
            self.block_delta_tree[index] += delta;
            index += index & index.wrapping_neg();
        }
    }

    pub(super) fn set_measured_height(&mut self, line: usize, height: f64) {
        if line >= self.line_count {
            return;
        }
        let next_delta = height - self.default_height;
        let previous_delta = self.measured_deltas.remove(&line).unwrap_or(0.0);
        let stored_delta = if next_delta.abs() > 0.01 {
            self.measured_deltas.insert(line, next_delta);
            next_delta
        } else {
            0.0
        };
        self.add_block_delta(
            line / SPARSE_LINE_GEOMETRY_BLOCK_LINES,
            stored_delta - previous_delta,
        );
    }

    pub(super) fn clear_range(&mut self, range: Range<usize>) {
        let removed: Vec<(usize, f64)> = self
            .measured_deltas
            .range(range)
            .map(|(&line, &delta)| (line, delta))
            .collect();
        for (line, delta) in removed {
            self.measured_deltas.remove(&line);
            self.add_block_delta(line / SPARSE_LINE_GEOMETRY_BLOCK_LINES, -delta);
        }
    }

    pub(super) fn clear_range_preserving_fold(
        &mut self,
        range: Range<usize>,
        hidden: Option<Range<usize>>,
    ) {
        self.clear_range(range.clone());
        if let Some(hidden) = hidden {
            for line in range.start.max(hidden.start)..range.end.min(hidden.end) {
                self.set_measured_height(line, 0.0);
            }
        }
    }

    pub(super) fn splice_lines(
        &mut self,
        start_line: usize,
        old_end_line_exclusive: usize,
        new_end_line_exclusive: usize,
        new_line_count: usize,
        default_height: f64,
    ) {
        let line_delta = new_end_line_exclusive as isize - old_end_line_exclusive as isize;
        let expected_old_line_count = (new_line_count as isize - line_delta).max(0) as usize;
        if self.line_count != expected_old_line_count
            || (self.default_height - default_height).abs() > 0.01
        {
            self.reset(new_line_count, default_height);
            return;
        }
        let previous = std::mem::take(&mut self.measured_deltas);
        self.line_count = new_line_count;
        self.block_delta_tree.clear();
        self.block_delta_tree.resize(
            new_line_count.div_ceil(SPARSE_LINE_GEOMETRY_BLOCK_LINES) + 1,
            0.0,
        );

        for (line, delta) in previous {
            let mapped = if line < start_line {
                Some(line)
            } else if line >= old_end_line_exclusive {
                Some((line as isize + line_delta).max(0) as usize)
            } else {
                None
            };
            let Some(mapped) = mapped else {
                continue;
            };
            if mapped >= new_line_count {
                continue;
            }
            self.measured_deltas.insert(mapped, delta);
            self.add_block_delta(mapped / SPARSE_LINE_GEOMETRY_BLOCK_LINES, delta);
        }
    }

    fn block_delta_before(&self, block: usize) -> f64 {
        let mut index = block.min(self.block_delta_tree.len().saturating_sub(1));
        let mut total = 0.0;
        while index > 0 {
            total += self.block_delta_tree[index];
            index &= index - 1;
        }
        total
    }

    pub(super) fn delta_before_line(&self, line: usize) -> f64 {
        let line = line.min(self.line_count);
        let block = line / SPARSE_LINE_GEOMETRY_BLOCK_LINES;
        let block_start = block * SPARSE_LINE_GEOMETRY_BLOCK_LINES;
        self.block_delta_before(block)
            + self
                .measured_deltas
                .range(block_start..line)
                .map(|(_, delta)| *delta)
                .sum::<f64>()
    }

    pub(super) fn y_offset(&self, line: usize, padding_top: f64) -> f64 {
        let line = line.min(self.line_count);
        padding_top + line as f64 * self.default_height + self.delta_before_line(line)
    }

    pub(super) fn line_at_y(&self, y: f64, padding_top: f64) -> usize {
        if self.line_count == 0 {
            return 0;
        }
        let mut low = 0usize;
        let mut high = self.line_count;
        while low < high {
            let mid = (low + high) / 2;
            if self.y_offset(mid + 1, padding_top) <= y {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low.min(self.line_count.saturating_sub(1))
    }
}

#[derive(Default)]
pub(crate) struct LineGeometryCacheState {
    pub(super) prefix_y_offsets: Vec<f32>,
    pub(super) sparse: SparseLineGeometry,
}

// ── EditorView ──────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CodeBlockDisplayOverride {
    pub(crate) line_numbers: Option<bool>,
    pub(crate) word_wrap: Option<bool>,
    pub(crate) horizontal_offset: f32,
    pub(crate) max_horizontal_offset: f32,
}

pub(crate) const NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET: usize = usize::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EditorHorizontalScrollState {
    pub(crate) offset: f32,
    pub(crate) max_offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeBlockDisplayAction {
    LineNumbers,
    WordWrap,
}
