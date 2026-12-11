// Edit planning and incremental Markdown decoration computation, split
// out of mod.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

#[derive(Clone, Copy)]
pub(super) struct MultiCursorResolvedEdit {
    pub(super) start: usize,
    pub(super) cursor_after: usize,
    pub(super) delta: isize,
    pub(super) is_primary: bool,
    pub(super) ordered_list_update: Option<bool>,
}

pub(super) fn apply_offset_delta(offset: usize, delta: isize) -> usize {
    if delta >= 0 {
        offset.saturating_add(delta as usize)
    } else {
        offset.saturating_sub((-delta) as usize)
    }
}

pub(super) fn open_line_plan(buffer: &Buffer, cursor: Cursor) -> Option<edit_plans::Edit> {
    let selection = cursor.selection_range();
    buffer.text().get(selection.clone())?;
    let mut edit = edit_plans::Edit::new(selection, "\n".to_string());
    edit.caret = 0;
    Some(edit)
}

pub(super) fn ordinary_delete_plan(
    buffer: &Buffer,
    cursor: Cursor,
    action: edit_plans::DeleteAction,
) -> edit_plans::Edit {
    use edit_plans::DeleteAction;
    let range = if cursor.has_selection() && action != DeleteAction::Line {
        cursor.selection_range()
    } else {
        let offset = cursor.offset;
        let line = buffer.offset_to_line_col(offset).0;
        match action {
            DeleteAction::Backward => buffer.prev_grapheme_boundary(offset)..offset,
            DeleteAction::Forward => offset..buffer.next_grapheme_boundary(offset),
            DeleteAction::Word { backwards } => {
                let mut probe = Cursor {
                    offset,
                    anchor: offset,
                };
                if backwards {
                    probe.move_word_left(buffer);
                } else {
                    probe.move_word_right(buffer);
                }
                offset.min(probe.offset)..offset.max(probe.offset)
            }
            DeleteAction::LineBoundary { to_start: true, .. } => buffer.line_start(line)..offset,
            DeleteAction::LineBoundary {
                to_start: false,
                kill,
            } => {
                let end = buffer.line_end(line);
                offset..if kill && offset == end && end < buffer.len() {
                    end + 1
                } else {
                    end
                }
            }
            DeleteAction::Line => {
                let start = buffer.line_start(line);
                let end = buffer.line_end(line);
                let end = end + usize::from(end < buffer.len());
                start.saturating_sub(usize::from(start == end && start > 0))..end
            }
        }
    };
    edit_plans::Edit::new(range, String::new())
}

pub(super) fn offset_after_source_replacement(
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

pub(super) fn remap_source_edit_positions(
    cursor: &mut Cursor,
    extra_cursors: &mut [Cursor],
    marked_range: &mut Option<Range<usize>>,
    extra_marked_ranges: &mut [Range<usize>],
    affinity: &mut Option<WrapBoundaryAffinity>,
    replaced: &Range<usize>,
    inserted_len: usize,
) {
    let adjust = |offset| offset_after_source_replacement(offset, replaced, inserted_len);
    for cursor in std::iter::once(cursor).chain(extra_cursors.iter_mut()) {
        cursor.offset = adjust(cursor.offset);
        cursor.anchor = adjust(cursor.anchor);
    }
    for range in marked_range
        .iter_mut()
        .chain(extra_marked_ranges.iter_mut())
    {
        *range = adjust(range.start)..adjust(range.end);
    }
    if let Some(affinity) = affinity.as_mut() {
        affinity.offset = adjust(affinity.offset);
    }
}

pub(super) fn finalize_multi_cursor_edits(
    mut edits: Vec<MultiCursorResolvedEdit>,
) -> (Vec<(usize, bool)>, Vec<(usize, bool)>) {
    edits.sort_by(|a, b| a.start.cmp(&b.start));

    let mut cumulative_delta = 0isize;
    let mut cursor_positions = Vec::with_capacity(edits.len());
    let mut ordered_list_updates = Vec::new();

    for edit in edits {
        let final_pos = apply_offset_delta(edit.cursor_after, cumulative_delta);
        cursor_positions.push((final_pos, edit.is_primary));
        if let Some(preserve_current_number) = edit.ordered_list_update {
            ordered_list_updates.push((final_pos, preserve_current_number));
        }
        cumulative_delta += edit.delta;
    }

    (cursor_positions, ordered_list_updates)
}
