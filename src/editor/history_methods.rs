// Undo snapshotting and history transactions, split out of mod.rs
// (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

impl EditorView {
    pub(crate) fn push_undo_snapshot(&mut self, snapshot: EditorSnapshot) {
        self.commit_history_transaction();
        if let Some(index) = self.active_tab_index() {
            self.tab_state.tabs[index]
                .history
                .push_undo_snapshot(snapshot);
        }
        self.mark_active_tab_dirty();
    }

    pub(crate) fn checkpoint(&mut self) {
        self.ime_composition_snapshot = None;
        self.reset_typing_checkpoint_grouping();
        self.begin_history_transaction(false);
    }

    /// Records an undo checkpoint for ordinary typing, coalescing consecutive
    /// single-character insertions that happen within `UNDO_GROUP_INTERVAL` and
    /// continue contiguously from the previous edit into a single undo step.
    /// This mirrors editors like Zed, so undo reverts a "word"/burst of typing
    /// at once instead of one Latin character at a time.
    pub(crate) fn checkpoint_for_typing(&mut self, new_text: &str) {
        self.ime_composition_snapshot = None;

        let now = Instant::now();
        let start = self.cursor.offset;
        // Only plain single-character insertions (no newline, no selection or
        // multi-cursor/marked state) are eligible for grouping. Everything else
        // forces a fresh undo boundary.
        let is_groupable = new_text.chars().count() == 1
            && new_text != "\n"
            && !self.cursor.has_selection()
            && !self.has_extra_cursors()
            && self.marked_range.is_none();

        let within_interval = self
            .last_typing_checkpoint_time
            .is_some_and(|previous| now.duration_since(previous) < UNDO_GROUP_INTERVAL);
        let contiguous = self.last_typing_checkpoint_offset == Some(start);
        let word_boundary = typing_starts_undo_group(new_text);
        let coalesce = is_groupable && within_interval && contiguous && !word_boundary;

        self.begin_history_transaction(coalesce);

        if is_groupable && !word_boundary {
            self.last_typing_checkpoint_time = Some(now);
            self.last_typing_checkpoint_offset = Some(start + new_text.len());
        } else {
            self.reset_typing_checkpoint_grouping();
        }
    }

    /// Forces the next typing checkpoint to start a new undo group (e.g. after
    /// undo/redo, cursor movement, or any non-typing edit).
    pub(crate) fn reset_typing_checkpoint_grouping(&mut self) {
        self.last_typing_checkpoint_time = None;
        self.last_typing_checkpoint_offset = None;
    }

    fn current_history_view(&self) -> history_store::SnapshotViewState {
        history_store::SnapshotViewState::new(
            self.cursor.offset,
            self.cursor.anchor,
            self.scroll_offset,
            self.extra_cursors
                .iter()
                .map(|cursor| (cursor.offset, cursor.anchor))
                .collect(),
        )
    }

    fn begin_history_transaction(&mut self, merge_with_previous: bool) {
        self.commit_history_transaction();
        self.capture_typing_scroll_guard();
        self.buffer.begin_edit_recording();
        self.pending_history_transaction = Some(PendingHistoryTransaction {
            before_view: self.current_history_view(),
            merge_with_previous,
        });
    }

    pub(crate) fn commit_history_transaction(&mut self) {
        let Some(transaction) = self.pending_history_transaction.take() else {
            return;
        };
        let edits = self.buffer.finish_edit_recording();
        if edits.is_empty() {
            return;
        }
        if let Some(comparison) = &mut self.line_diff_comparison {
            comparison.apply_recorded_edits(&edits, false, self.buffer.text());
        }
        let after_view = self.current_history_view();
        if let Some(index) = self.active_tab_index() {
            self.tab_state.tabs[index].history.push_undo_transaction(
                edits,
                transaction.before_view,
                after_view,
                transaction.merge_with_previous,
            );
        }
        self.mark_active_tab_dirty();
    }

    pub(crate) fn discard_history_transaction(&mut self) {
        self.pending_history_transaction = None;
        self.buffer.finish_edit_recording();
    }
}
