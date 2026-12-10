// Line-display cache invalidation, lazy Markdown decorations, large-
// document frame benchmarking, line-display transfers, incremental
// decoration updates, and Markdown navigation targets, split out of
// mod.rs (Phase 2 file-size reduction; behaviour unchanged).
use super::*;

impl EditorView {
    pub(super) fn invalidate_line_geometry_cache(&self) {
        self.line_geometry_cache_dirty.set(true);
    }

    pub(crate) fn reset_sparse_line_geometry(&self) {
        let mut cache = self.line_geometry_cache.borrow_mut();
        cache.sparse = SparseLineGeometry::default();
        if self.uses_sparse_line_geometry()
            && let Some(range) = self.collapsed_front_matter_range()
        {
            cache.sparse.ensure_dimensions(
                self.buffer.line_count(),
                self.line_height_for_block(&BlockType::Normal) as f64,
            );
            for line in fold::front_matter_fold_hidden_rows(&range) {
                cache.sparse.set_measured_height(line, 0.0);
            }
        }
    }

    pub(super) fn clear_sparse_line_geometry_range(&self, range: Range<usize>) {
        let hidden = self
            .collapsed_front_matter_range()
            .map(|folded| fold::front_matter_fold_hidden_rows(&folded));
        self.line_geometry_cache
            .borrow_mut()
            .sparse
            .clear_range_preserving_fold(range, hidden);
    }

    pub(super) fn invalidate_indent_guide_step_cache(&self) {
        self.indent_guide_step_cache_dirty.set(true);
    }

    pub(super) fn cached_non_markdown_indent_guide_step(&self) -> usize {
        if !self.indent_guide_step_cache_dirty.get() {
            return self.indent_guide_step_cache.get();
        }

        let step = element::detect_indent_guide_step(&self.buffer, self.buffer.line_count());
        self.indent_guide_step_cache.set(step);
        self.indent_guide_step_cache_dirty.set(false);
        step
    }

    pub(super) fn clear_line_display_info(&mut self) {
        self.invalidate_front_matter_control_geometry();
        self.line_display_info = LineDisplayCache::new();
        self.reset_sparse_line_geometry();
        self.invalidate_line_geometry_cache();
    }

    pub(super) fn invalidate_front_matter_control_geometry(&mut self) {
        if fold::front_matter_fold_range(&self.decorations, 0).is_some() {
            self.reconcile_folded_cursors();
        }
    }

    /// Drop every per-document structure the view still owns once its last
    /// text tab closes. Reassignment matters here: `clear()` keeps the backing
    /// allocation, which is what leaves a multi-hundred-megabyte document
    /// resident even though nothing is open.
    pub(crate) fn release_document_state(&mut self) {
        self.document_mode_scroll_anchor = None;
        self.fold_scroll_guard = None;
        self.table_source = None;
        self.buffer = Buffer::from_text("");
        self.source_syntax_context.get_mut().clear();
        self.cursor.offset = 0;
        self.cursor.anchor = 0;
        self.extra_cursors = Vec::new();
        self.marked_range = None;
        self.set_decorations(vec![LineDecoration::default()]);
        self.line_display_info = LineDisplayCache::new();
        self.visible_line_geometry = Vec::new();
        *self.line_geometry_cache.borrow_mut() = LineGeometryCacheState::default();
        self.invalidate_line_geometry_cache();
        self.invalidate_indent_guide_step_cache();
        self.search_scan_task = None;
        self.search_matches = Vec::new();
        self.search_current_index = None;
        self.search_scan_complete = true;
        self.search_scan_buffer_len = 0;
        self.kill_ring = None;
        self.layout_dirty = true;
    }

    pub(super) fn invalidate_line_display_info_for_line(&mut self, line: usize) {
        if let Some(info) = self.line_display_info.get_mut(line) {
            *info = None;
        }
        self.clear_sparse_line_geometry_range(line..line.saturating_add(1));
        self.layout_dirty = true;
        self.invalidate_line_geometry_cache();
    }

    pub(super) fn invalidate_line_display_info_for_lines(&mut self, lines: &[usize]) {
        if lines.is_empty() {
            return;
        }
        invalidate_cached_line_entries(&mut self.line_display_info, lines);
        for &line in lines {
            self.clear_sparse_line_geometry_range(line..line.saturating_add(1));
        }
        self.invalidate_indent_guide_step_cache();
        self.layout_dirty = true;
        self.invalidate_line_geometry_cache();
    }

    /// Invalidate per-line layout in every pane and inactive tab when a global
    /// rendering parameter (UI scale, fonts, theme, line height, letter spacing)
    /// changes. Layout is rebuilt lazily when each document is rendered.
    pub(crate) fn clear_all_tab_layout_caches(&mut self) {
        self.clear_line_display_info();
        self.tab_layout_cache.clear();
        self.layout_dirty = true;
        // During a pane swap a slot can hold the focused pane's live state.
        // Invalidate every slot, including the detached placeholder, without
        // nesting with_pane or assuming that a slot's id identifies its state.
        for pane in &mut self.panes {
            pane.state.invalidate_layout_cache();
        }
    }

    pub(crate) fn clear_active_tab_layout_cache(&mut self) {
        self.clear_line_display_info();
        if let Some(tab_id) = self.active_tab_id.as_ref() {
            self.tab_layout_cache.remove(tab_id);
        }
        self.invalidate_indent_guide_step_cache();
        self.layout_dirty = true;
    }

    pub(super) fn set_line_display_info(&mut self, line_display_info: LineDisplayCache) {
        self.line_display_info = line_display_info;
        self.invalidate_line_geometry_cache();
        self.maybe_trim_line_display_info_cache_after_update();
    }

    pub(super) fn apply_line_display_info_updates(
        &mut self,
        line_count: usize,
        updates: Vec<(usize, Option<LineDisplayInfo>)>,
    ) {
        if self.line_display_info.len() > line_count {
            self.line_display_info.truncate(line_count);
        } else if self.line_display_info.len() < line_count {
            self.line_display_info.resize(line_count, None);
        }

        // Only invalidate the cumulative line-geometry cache when an update
        // actually changes a line's visual height. During steady scrolling the
        // window keeps re-emitting identical cached heights, and a blind
        // invalidation would force an O(n) prefix-sum rebuild every frame.
        let info_height = |info: Option<&LineDisplayInfo>| info.map(LineDisplayInfo::total_height);
        let mut geometry_changed = false;
        let sparse_geometry = self.uses_sparse_line_geometry();
        if sparse_geometry {
            self.line_geometry_cache
                .borrow_mut()
                .sparse
                .ensure_dimensions(
                    line_count,
                    self.line_height_for_block(&BlockType::Normal) as f64,
                );
        }
        for (line_idx, info) in updates {
            if line_idx < line_count {
                if !geometry_changed {
                    let old_height = info_height(self.line_display_info[line_idx].as_deref());
                    let new_height = info_height(info.as_ref());
                    geometry_changed = match (old_height, new_height) {
                        (Some(a), Some(b)) => (a - b).abs() > 0.01,
                        (None, None) => false,
                        _ => true,
                    };
                }
                if sparse_geometry && let Some(height) = info_height(info.as_ref()) {
                    self.line_geometry_cache
                        .borrow_mut()
                        .sparse
                        .set_measured_height(line_idx, height as f64);
                }
                self.line_display_info[line_idx] = info.map(Box::new);
            }
        }

        if geometry_changed {
            self.invalidate_line_geometry_cache();
        }
        self.maybe_trim_line_display_info_cache_after_update();
    }

    pub(super) fn take_line_display_info(&mut self) -> LineDisplayCache {
        self.invalidate_line_geometry_cache();
        std::mem::take(&mut self.line_display_info)
    }

    pub(super) fn set_decorations(&mut self, mut decorations: Vec<LineDecoration>) {
        if self.active_tab_uses_markdown_editor() {
            fold::decorate_empty_front_matter(&self.buffer, &mut decorations);
        }
        self.decorations = decorations;
        self.lazy_markdown_decorations = None;
        self.markdown_outline_index.borrow_mut().take();
        self.markdown_outline_build_task = None;
        self.markdown_outline_epoch = self.markdown_outline_epoch.wrapping_add(1);
        self.outline_headings_cache_dirty.set(true);
        self.invalidate_outline_layout_cache();
        self.reset_sparse_line_geometry();
        self.invalidate_line_geometry_cache();
    }

    pub(crate) fn uses_lazy_markdown_decorations(&self) -> bool {
        self.lazy_markdown_decorations.is_some()
    }

    pub(crate) fn uses_sparse_line_geometry(&self) -> bool {
        self.buffer.line_count() >= LARGE_MARKDOWN_MIN_LINES
            && self
                .active_file_kind()
                .is_some_and(FileKind::supports_text_buffer)
    }

    pub(super) fn reset_lazy_markdown_decorations(&mut self) {
        let line_count = self.buffer.line_count().max(1);
        let (decorations, lazy) = new_lazy_markdown_decorations(line_count);
        self.decorations = decorations;
        self.lazy_markdown_decorations = Some(lazy);
        self.markdown_outline_index.borrow_mut().take();
        self.markdown_outline_build_task = None;
        self.markdown_outline_epoch = self.markdown_outline_epoch.wrapping_add(1);
        self.invalidate_outline_layout_cache();
        self.reset_sparse_line_geometry();
        self.invalidate_line_geometry_cache();
    }

    pub(crate) fn ensure_lazy_markdown_decorations(
        &mut self,
        range: Range<usize>,
    ) -> Option<Range<usize>> {
        self.lazy_markdown_decorations.as_ref()?;
        let canonical = self
            .source_syntax_context
            .get_mut()
            .markdown_decorations
            .take();
        let presentation =
            canonical.map(|canonical| std::mem::replace(&mut self.decorations, canonical));
        let parsed_range = parse_lazy_markdown_range(
            &self.buffer,
            &mut self.decorations,
            self.lazy_markdown_decorations.as_mut().unwrap(),
            range,
        );
        if let Some(previous) = presentation {
            let projected = source_markdown_presentation(
                previous,
                &self.decorations,
                None,
                parsed_range.clone().unwrap_or(0..0),
            );
            self.source_syntax_context.get_mut().markdown_decorations =
                Some(std::mem::replace(&mut self.decorations, projected));
        }
        let parsed_range = parsed_range?;
        for line in parsed_range.clone() {
            if line < self.line_display_info.len() {
                self.line_display_info[line] = None;
            }
        }
        self.clear_sparse_line_geometry_range(parsed_range.clone());
        self.invalidate_line_geometry_cache();
        Some(parsed_range)
    }

    pub(crate) fn begin_large_document_frame_bench_prepaint(&mut self) {
        let Some(bench) = self.large_document_frame_bench.as_mut() else {
            return;
        };
        let now = Instant::now();
        if bench.frame >= LARGE_DOCUMENT_FRAME_BENCH_WARMUP
            && let Some(last_frame) = bench.last_frame
        {
            let interval = now - last_frame;
            if bench.frame
                < LARGE_DOCUMENT_FRAME_BENCH_WARMUP + LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES
            {
                bench.scroll_frame_intervals.push(interval);
            } else {
                bench.edit_frame_intervals.push(interval);
            }
        }
        bench.last_frame = Some(now);
    }

    pub(crate) fn begin_large_document_frame_work(&mut self) {
        if let Some(bench) = self.large_document_frame_bench.as_mut() {
            bench.frame_work_started = Some(Instant::now());
        }
    }

    pub(crate) fn record_large_document_syntax_viewport(&mut self, range: Range<usize>) {
        if !self.uses_lazy_markdown_decorations() {
            return;
        }
        let Some(bench) = self.large_document_frame_bench.as_mut() else {
            return;
        };
        let start = range.start.min(self.decorations.len());
        let end = range.end.min(self.decorations.len()).max(start);
        if start < 100_000 || start == end {
            return;
        }
        bench.syntax_view_samples += 1;
        let has_syntax = self.decorations[start..end].iter().any(|decoration| {
            decoration.block_type != BlockType::Normal
                || !decoration.inline_spans.is_empty()
                || !decoration.syntax_ranges.is_empty()
        });
        if !has_syntax {
            bench.syntax_view_misses += 1;
        }
    }

    pub(crate) fn end_large_document_frame_work(&mut self) {
        let Some(bench) = self.large_document_frame_bench.as_mut() else {
            return;
        };
        if bench.frame >= LARGE_DOCUMENT_FRAME_BENCH_WARMUP
            && let Some(started) = bench.frame_work_started.take()
        {
            bench.frame_work_times.push(started.elapsed());
        }
    }

    pub(crate) fn initialize_large_document_frame_bench_if_needed(&mut self) {
        if self.large_document_frame_bench.is_none()
            && self.buffer.line_count() >= LINE_DISPLAY_CACHE_TRIM_MIN_LINES
        {
            self.large_document_frame_bench = LargeDocumentFrameBench::from_env();
        }
    }

    pub(crate) fn advance_large_document_frame_bench(&mut self) -> Option<bool> {
        let Some(mut bench) = self.large_document_frame_bench.take() else {
            return None;
        };
        if let Some((scroll, height)) = bench.pending_visible_edit_scroll.take()
            && self
                .cursor_vertical_bounds()
                .is_some_and(|(top, bottom)| top >= scroll && bottom <= scroll + height)
        {
            bench.visible_edit_samples += 1;
            bench.visible_edit_max_scroll_delta = bench
                .visible_edit_max_scroll_delta
                .max((self.scroll_offset - scroll).abs());
        }
        if bench.frame
            < LARGE_DOCUMENT_FRAME_BENCH_WARMUP + LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES
        {
            self.scroll_offset += self.line_height_for_block(&BlockType::Normal) * 3.0;
            self.clamp_scroll();
        } else {
            let started = Instant::now();
            let operation = (bench.frame
                - LARGE_DOCUMENT_FRAME_BENCH_WARMUP
                - LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES)
                % 12;
            if (1..=5).contains(&operation) {
                self.capture_bench_edit_scroll(&mut bench);
            }
            match operation {
                0 => {
                    let edit_line = self
                        .line_at_y(self.scroll_offset + self.last_viewport_height * 0.5)
                        .min(self.buffer.line_count().saturating_sub(1));
                    let offset = self.buffer.line_start(edit_line);
                    self.cursor.move_to(offset, &self.buffer);
                    self.capture_bench_edit_scroll(&mut bench);
                    self.checkpoint();
                    self.queue_non_markdown_line_display_transfer(&(offset..offset), "x");
                    self.buffer.insert(offset, "x");
                    self.cursor.move_to(offset + 1, &self.buffer);
                    self.reparse();
                    self.commit_history_transaction();
                    bench.pending_edit_offset = Some(offset);
                    bench.character_edit_times.push(started.elapsed());
                }
                1 => {
                    let offset = bench
                        .pending_edit_offset
                        .take()
                        .unwrap_or(self.cursor.offset);
                    self.checkpoint();
                    self.queue_non_markdown_line_display_transfer(&(offset..offset + 1), "");
                    self.buffer.delete(offset..offset + 1);
                    self.cursor.move_to(offset, &self.buffer);
                    self.reparse();
                    self.commit_history_transaction();
                    bench.character_edit_times.push(started.elapsed());
                }
                2 => {
                    let offset = self.cursor.offset;
                    self.checkpoint();
                    self.queue_non_markdown_line_display_transfer(&(offset..offset), "\n");
                    let buffer_started = Instant::now();
                    self.buffer.insert(offset, "\n");
                    bench.newline_buffer_times.push(buffer_started.elapsed());
                    self.cursor.move_to(offset + 1, &self.buffer);
                    let reparse_started = Instant::now();
                    self.reparse();
                    bench.newline_reparse_times.push(reparse_started.elapsed());
                    let history_started = Instant::now();
                    self.commit_history_transaction();
                    bench.newline_history_times.push(history_started.elapsed());
                    bench.pending_newline_offset = Some(offset);
                    bench.newline_edit_times.push(started.elapsed());
                }
                3 => {
                    let offset = bench
                        .pending_newline_offset
                        .take()
                        .unwrap_or(self.cursor.offset);
                    self.checkpoint();
                    self.queue_non_markdown_line_display_transfer(&(offset..offset + 1), "");
                    let buffer_started = Instant::now();
                    self.buffer.delete(offset..offset + 1);
                    bench.newline_buffer_times.push(buffer_started.elapsed());
                    self.cursor.move_to(offset, &self.buffer);
                    let reparse_started = Instant::now();
                    self.reparse();
                    bench.newline_reparse_times.push(reparse_started.elapsed());
                    let history_started = Instant::now();
                    self.commit_history_transaction();
                    bench.newline_history_times.push(history_started.elapsed());
                    bench.newline_edit_times.push(started.elapsed());
                }
                4 => {
                    let line = self
                        .cursor_line()
                        .min(self.buffer.line_count().saturating_sub(1));
                    let start = self.buffer.line_start(line);
                    let end = self.buffer.line_end(line);
                    let delete_end = if end < self.buffer.len() {
                        end + 1
                    } else {
                        end
                    };
                    let delete_start = if start == delete_end && start > 0 {
                        start - 1
                    } else {
                        start
                    };
                    let deleted_text = self.buffer.text()[delete_start..delete_end].to_string();
                    let should_normalize_ordered_lists =
                        ordered_list_near_line(&self.decorations, line);
                    self.checkpoint();
                    self.queue_non_markdown_line_display_transfer(&(delete_start..delete_end), "");
                    let buffer_started = Instant::now();
                    self.buffer.delete(delete_start..delete_end);
                    bench
                        .delete_line_buffer_times
                        .push(buffer_started.elapsed());
                    self.cursor
                        .move_to(delete_start.min(self.buffer.len()), &self.buffer);
                    let reparse_started = Instant::now();
                    self.reparse();
                    if should_normalize_ordered_lists
                        && self.normalize_ordered_list_near_line(self.cursor_line(), false)
                    {
                        self.reparse();
                    }
                    bench
                        .delete_line_reparse_times
                        .push(reparse_started.elapsed());
                    self.commit_history_transaction();
                    bench.pending_deleted_line = Some((delete_start, deleted_text));
                    bench.delete_line_times.push(started.elapsed());
                }
                5 => {
                    if let Some((offset, deleted_text)) = bench.pending_deleted_line.take() {
                        self.checkpoint();
                        self.queue_non_markdown_line_display_transfer(
                            &(offset..offset),
                            &deleted_text,
                        );
                        self.buffer.insert(offset, &deleted_text);
                        self.cursor.move_to(
                            (offset + deleted_text.len()).min(self.buffer.len()),
                            &self.buffer,
                        );
                        self.reparse();
                        self.commit_history_transaction();
                    }
                }
                6 => {
                    self.cursor.anchor = 0;
                    self.cursor.offset = self.buffer.len();
                    bench.selection_times.push(started.elapsed());
                }
                7 => {
                    self.cursor.anchor = self.cursor.offset;
                    bench.selection_times.push(started.elapsed());
                }
                8 => {
                    self.commit_history_transaction();
                    if let Some(index) = self.active_tab_index()
                        && let Some((edits, view)) =
                            self.tabs[index].history.take_undo_transaction()
                    {
                        self.buffer.apply_edits_inverse(&edits);
                        self.cursor.offset = view.cursor_offset.min(self.buffer.len());
                        self.cursor.anchor = view.cursor_anchor.min(self.buffer.len());
                        self.reparse();
                    }
                    bench.history_times.push(started.elapsed());
                }
                9 => {
                    if let Some(index) = self.active_tab_index()
                        && let Some((edits, view)) =
                            self.tabs[index].history.take_redo_transaction()
                    {
                        self.buffer.apply_edits_forward(&edits);
                        self.cursor.offset = view.cursor_offset.min(self.buffer.len());
                        self.cursor.anchor = view.cursor_anchor.min(self.buffer.len());
                        self.reparse();
                    }
                    bench.history_times.push(started.elapsed());
                }
                10 => {
                    self.scroll_offset = self.max_scroll_offset() * 0.85;
                    bench.scrollbar_jump_times.push(started.elapsed());
                }
                _ => {
                    self.scroll_offset = self.max_scroll_offset() * 0.15;
                    bench.scrollbar_jump_times.push(started.elapsed());
                }
            }
            bench.edit_times.push(started.elapsed());
        }

        bench.frame += 1;
        let total_frames = LARGE_DOCUMENT_FRAME_BENCH_WARMUP
            + LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES
            + LARGE_DOCUMENT_FRAME_BENCH_EDIT_FRAMES;
        if bench.frame < total_frames {
            self.large_document_frame_bench = Some(bench);
            return Some(true);
        }

        let percentile = |samples: &[Duration], percentile: usize| {
            let mut sorted = samples.to_vec();
            sorted.sort_unstable();
            sorted
                .get(sorted.len().saturating_sub(1) * percentile / 100)
                .copied()
                .unwrap_or_default()
                .as_secs_f64()
                * 1_000.0
        };
        let mut output = serde_json::json!({
            "scroll_frames": bench.scroll_frame_intervals.len(),
            "edit_frames": bench.edit_frame_intervals.len(),
            "buffer_lines": self.buffer.line_count(),
            "decorations": self.decorations.len(),
            "lazy_markdown": self.uses_lazy_markdown_decorations(),
            "line_display_slots": self.line_display_info.len(),
            "line_display_cached": self.line_display_info.iter().filter(|line| line.is_some()).count(),
            "scroll_frame_p50_ms": percentile(&bench.scroll_frame_intervals, 50),
            "scroll_frame_p95_ms": percentile(&bench.scroll_frame_intervals, 95),
            "scroll_frame_p99_ms": percentile(&bench.scroll_frame_intervals, 99),
            "edit_frame_p50_ms": percentile(&bench.edit_frame_intervals, 50),
            "edit_frame_p95_ms": percentile(&bench.edit_frame_intervals, 95),
            "edit_frame_p99_ms": percentile(&bench.edit_frame_intervals, 99),
            "frame_work_p50_ms": percentile(&bench.frame_work_times, 50),
            "frame_work_p95_ms": percentile(&bench.frame_work_times, 95),
            "frame_work_p99_ms": percentile(&bench.frame_work_times, 99),
            "edit_operation_p50_ms": percentile(&bench.edit_times, 50),
            "edit_operation_p95_ms": percentile(&bench.edit_times, 95),
            "edit_operation_p99_ms": percentile(&bench.edit_times, 99),
            "character_edit_p95_ms": percentile(&bench.character_edit_times, 95),
            "newline_edit_p95_ms": percentile(&bench.newline_edit_times, 95),
            "newline_buffer_p95_ms": percentile(&bench.newline_buffer_times, 95),
            "newline_reparse_p95_ms": percentile(&bench.newline_reparse_times, 95),
            "newline_history_p95_ms": percentile(&bench.newline_history_times, 95),
            "delete_line_p95_ms": percentile(&bench.delete_line_times, 95),
            "delete_line_buffer_p95_ms": percentile(&bench.delete_line_buffer_times, 95),
            "delete_line_reparse_p95_ms": percentile(&bench.delete_line_reparse_times, 95),
            "reparse_prepare_p95_ms": percentile(&bench.reparse_prepare_times, 95),
            "reparse_decorations_p95_ms": percentile(&bench.reparse_decorations_times, 95),
            "reparse_outline_p95_ms": percentile(&bench.reparse_outline_times, 95),
            "reparse_line_display_p95_ms": percentile(&bench.reparse_line_display_times, 95),
            "reparse_finalize_p95_ms": percentile(&bench.reparse_finalize_times, 95),
            "selection_update_p95_ms": percentile(&bench.selection_times, 95),
            "scrollbar_jump_p95_ms": percentile(&bench.scrollbar_jump_times, 95),
            "history_operation_p95_ms": percentile(&bench.history_times, 95),
            "syntax_view_samples": bench.syntax_view_samples,
            "syntax_view_misses": bench.syntax_view_misses,
        });
        output["visible_edit_samples"] = serde_json::json!(bench.visible_edit_samples);
        output["visible_edit_max_scroll_delta_px"] =
            serde_json::json!(bench.visible_edit_max_scroll_delta);
        if let Some(parent) = bench.output_path.parent() {
            moeka_fs::local::native::create_dir_all(parent).ok();
        }
        if let Ok(file) = moeka_fs::local::native::File::create(&bench.output_path) {
            serde_json::to_writer_pretty(file, &output).ok();
        }
        Some(false)
    }

    pub(super) fn capture_bench_edit_scroll(&mut self, bench: &mut LargeDocumentFrameBench) {
        let height = self.editor_visible_height();
        if self.cursor_vertical_bounds().is_some_and(|(top, bottom)| {
            top >= self.scroll_offset && bottom <= self.scroll_offset + height
        }) {
            bench.pending_visible_edit_scroll = Some((self.scroll_offset, height));
        }
        self.capture_typing_scroll_guard();
    }

    pub(super) fn trim_line_display_info_cache_for_large_document(&mut self) {
        let line_count = self.line_display_info.len();
        if line_count < LINE_DISPLAY_CACHE_TRIM_MIN_LINES {
            return;
        }

        let cached_count = self
            .line_display_info
            .iter()
            .filter(|info| info.is_some())
            .count();
        if cached_count <= LINE_DISPLAY_CACHE_MAX_CACHED_LINES {
            return;
        }

        let viewport_start = self
            .line_at_y((self.scroll_offset - self.padding_top()).max(0.0))
            .min(line_count.saturating_sub(1));
        let viewport_end = self
            .line_at_y(self.scroll_offset + self.editor_visible_height() + self.padding_bottom())
            .min(line_count.saturating_sub(1));
        let visible_start = viewport_start.saturating_sub(LINE_DISPLAY_CACHE_VISIBLE_MARGIN_LINES);
        let visible_end = viewport_end
            .saturating_add(LINE_DISPLAY_CACHE_VISIBLE_MARGIN_LINES)
            .min(line_count.saturating_sub(1));
        let cursor_line = self.cursor_line().min(line_count.saturating_sub(1));
        let cursor_start = cursor_line.saturating_sub(LINE_DISPLAY_CACHE_CURSOR_MARGIN_LINES);
        let cursor_end = cursor_line
            .saturating_add(LINE_DISPLAY_CACHE_CURSOR_MARGIN_LINES)
            .min(line_count.saturating_sub(1));

        let mut pruned = false;
        for (line_idx, info) in self.line_display_info.iter_mut().enumerate() {
            let keep_visible = visible_start <= line_idx && line_idx <= visible_end;
            let keep_cursor = cursor_start <= line_idx && line_idx <= cursor_end;
            if !keep_visible && !keep_cursor && info.take().is_some() {
                pruned = true;
            }
        }

        if pruned {
            self.invalidate_line_geometry_cache();
        }
    }

    pub(super) fn maybe_trim_line_display_info_cache_after_update(&mut self) {
        if self.line_display_info.len() < LINE_DISPLAY_CACHE_TRIM_MIN_LINES {
            return;
        }

        let next = self.line_display_trim_update_counter.get().wrapping_add(1);
        self.line_display_trim_update_counter.set(next);
        if next % LINE_DISPLAY_CACHE_TRIM_UPDATE_INTERVAL == 0 {
            self.trim_line_display_info_cache_for_large_document();
        }
    }

    pub(super) fn queue_non_markdown_line_display_transfer(
        &mut self,
        replaced_range: &Range<usize>,
        inserted_text: &str,
    ) {
        let canonical = self
            .source_syntax_context
            .get_mut()
            .markdown_decorations
            .take();
        let presentation =
            canonical.map(|canonical| std::mem::replace(&mut self.decorations, canonical));
        self.queue_line_display_transfer(replaced_range, inserted_text);
        if let Some(presentation) = presentation {
            self.source_syntax_context.get_mut().markdown_decorations =
                Some(std::mem::replace(&mut self.decorations, presentation));
        }
    }

    pub(super) fn queue_line_display_transfer(
        &mut self,
        replaced_range: &Range<usize>,
        inserted_text: &str,
    ) {
        self.source_syntax_context
            .get_mut()
            .invalidate_from(self.buffer.offset_to_line_col(replaced_range.start).0);
        self.pending_line_display_transfer = None;
        let Some(file_kind) = self.active_file_kind().cloned() else {
            return;
        };
        if !file_kind.supports_text_buffer() {
            return;
        }

        if !file_kind.is_markdown()
            && edit_may_change_leading_indent(&self.buffer, replaced_range, inserted_text)
        {
            self.invalidate_indent_guide_step_cache();
        }

        let (start_line, old_end_line_exclusive, new_end_line_exclusive) =
            line_display_transfer_line_bounds(&self.buffer, replaced_range, inserted_text);
        let replaced_start_line = !replaced_range.is_empty()
            && replaced_range.start <= self.buffer.line_start(start_line)
            && replaced_range.end >= self.buffer.line_end(start_line);
        let markdown_plain_decoration_transfer = file_kind.is_markdown()
            && (markdown_plain_structural_edit_is_safe(
                &self.buffer,
                &self.decorations,
                replaced_range,
                inserted_text,
                start_line,
                old_end_line_exclusive,
            ) || self.can_transfer_markdown_plain_decorations(
                inserted_text,
                start_line,
                old_end_line_exclusive,
            ));
        let (dirty_range, force_full_markdown_reparse) = if file_kind.is_markdown() {
            match self.markdown_line_display_transfer_dirty_range(
                replaced_range,
                inserted_text,
                start_line,
                old_end_line_exclusive,
                new_end_line_exclusive,
            ) {
                Some(dirty_range) => (dirty_range, false),
                None => (
                    0..self.buffer.line_count().max(new_end_line_exclusive),
                    true,
                ),
            }
        } else {
            (start_line..new_end_line_exclusive, false)
        };

        self.pending_line_display_transfer = Some(PendingLineDisplayTransfer {
            cached_lines: self.take_line_display_info(),
            folded_anchor_offsets: self
                .folded_sections
                .iter()
                .map(|&line| (line, self.buffer.line_start(line)))
                .collect(),
            folded_image_anchor_offsets: self
                .folded_image_previews
                .iter()
                .map(|&line| (line, self.buffer.line_start(line)))
                .collect(),
            fit_width_image_anchor_offsets: self
                .fit_width_image_previews
                .iter()
                .map(|&line| (line, self.buffer.line_start(line)))
                .collect(),
            start_line,
            replaced_start_line,
            fold_line_swap: None,
            replaced_start_offset: replaced_range.start.min(self.buffer.len()),
            replaced_end_offset: replaced_range.end.min(self.buffer.len()),
            inserted_len: inserted_text.len(),
            old_end_line_exclusive,
            new_end_line_exclusive,
            dirty_start_line: dirty_range.start,
            dirty_end_line_exclusive: dirty_range.end,
            markdown_plain_decoration_transfer,
            force_full_markdown_reparse,
            byte_delta: inserted_text.len() as isize
                - (replaced_range.end.saturating_sub(replaced_range.start)) as isize,
        });
    }

    /// Attempts to update `self.decorations` in place for a markdown edit by
    /// re-parsing only the affected block window, instead of re-parsing the
    /// whole document. Returns `true` on success (decorations updated); `false`
    /// means the caller must fall back to a full `parse_decorations`.
    ///
    /// Correctness relies on the spliced window producing decorations identical
    /// to a full parse. To guarantee that we (1) grow the window to blank-line
    /// block boundaries so inline spans can't be cut mid-block, (2) bail when
    /// the window would start inside a multi-line code block, and (3) bail on
    /// constructs whose parse depends on out-of-window content (reference
    /// links/footnotes, block math, front matter). Per-line ranges are stored
    /// line-relative, so only absolute line numbers need shifting (see
    /// `offset_decoration_positions`).
    pub(super) fn try_incremental_markdown_decorations(
        &mut self,
        transfer: &PendingLineDisplayTransfer,
    ) -> Result<Range<usize>, &'static str> {
        if transfer.markdown_plain_decoration_transfer {
            return Err("plain_transfer");
        }
        // Move the old decorations out so the splice reuses their allocation
        // instead of cloning ~100k lines. On failure the old decorations are
        // discarded, but the caller immediately runs a full parse that rebuilds
        // them, so nothing is lost.
        let old_decorations = std::mem::take(&mut self.decorations);
        match compute_incremental_markdown_decorations(
            old_decorations,
            &self.buffer,
            transfer.new_end_line_exclusive,
            transfer.old_end_line_exclusive,
            transfer.dirty_start_line,
            transfer.dirty_end_line_exclusive,
            transfer.byte_delta,
        ) {
            Ok((new_decorations, parsed_range)) => {
                self.decorations = new_decorations;
                if self.decorations.is_empty() {
                    self.decorations.push(LineDecoration::default());
                }
                self.invalidate_line_geometry_cache();
                Ok(parsed_range)
            }
            Err(reason) => Err(reason),
        }
    }

    pub(super) fn can_transfer_markdown_plain_decorations(
        &self,
        inserted_text: &str,
        start_line: usize,
        old_end_line_exclusive: usize,
    ) -> bool {
        if inserted_text.contains('\n') || old_end_line_exclusive != start_line.saturating_add(1) {
            return false;
        }

        if inserted_text.chars().any(|ch| {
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
            )
        }) {
            return false;
        }

        // An ordered-list marker (`N. ` / `N) `) is built only from digits, a
        // `.`/`)` and spaces, none of which appear in the blocklist above (unlike
        // unordered markers, which trip the `-`/`*`/`+` entries). Without this
        // check, typing an ordered marker on a plain line would be treated as a
        // plain-text edit and never re-detected as a list. Transfers are queued
        // before the buffer mutation, and `ordered_list_prefix_len("1.")` is
        // enough to catch the common "type a space after the marker" case.
        let line_before_edit = self.buffer.line_content(start_line);
        let trimmed = line_before_edit.trim_start_matches([' ', '\t']);
        if crate::markdown::ordered_list_prefix_len(trimmed) > 0 {
            return false;
        }

        // A bare `-`/`*`/`+` stays plain text until its separating space arrives,
        // and a space trips none of the blocklist above, so the marker line has to
        // be re-parsed explicitly for the list to appear as soon as it is typed.
        if matches!(trimmed, "-" | "*" | "+") {
            return false;
        }

        if markdown_plain_edit_can_change_inline_delimiter_flanking(inserted_text, line_before_edit)
        {
            return false;
        }

        self.decorations
            .get(start_line)
            .is_some_and(markdown_decoration_is_plain_text)
    }

    pub(super) fn markdown_line_display_transfer_dirty_range(
        &self,
        replaced_range: &Range<usize>,
        inserted_text: &str,
        start_line: usize,
        old_end_line_exclusive: usize,
        new_end_line_exclusive: usize,
    ) -> Option<Range<usize>> {
        const MARKDOWN_DIRTY_CONTEXT_LINES: usize = 8;

        let line_count = self.buffer.line_count();
        let touched_text = self.buffer.text().get(replaced_range.clone()).unwrap_or("");
        let changed_text_can_toggle_fence = inserted_text.contains("```")
            || inserted_text.contains("~~~")
            || touched_text.contains("```")
            || touched_text.contains("~~~")
            || ((inserted_text.contains('`') || touched_text.contains('`'))
                && self.markdown_context_contains(start_line, old_end_line_exclusive, "``"))
            || ((inserted_text.contains('~') || touched_text.contains('~'))
                && self.markdown_context_contains(start_line, old_end_line_exclusive, "~~"))
            || (inserted_text.contains('\n')
                && self
                    .decorations
                    .get(start_line)
                    .is_some_and(|decoration| decoration.block_type == BlockType::CodeBlockFence));
        if changed_text_can_toggle_fence {
            return None;
        }

        // Constructs whose effect can reach lines far outside the edited region
        // (reference-style link/image definitions and footnote definitions) must
        // force a full re-layout, because preserving cached shaping for distant
        // usage lines would leave them stale.
        let has_non_local_effect =
            |text: &str| text.contains("]:") || text.contains("[^") || text.contains("][");
        if has_non_local_effect(inserted_text) || has_non_local_effect(touched_text) {
            return None;
        }

        let mut dirty_start_old = start_line.saturating_sub(MARKDOWN_DIRTY_CONTEXT_LINES);
        let mut dirty_end_old = old_end_line_exclusive
            .saturating_add(MARKDOWN_DIRTY_CONTEXT_LINES)
            .min(line_count);
        let mut expanded = true;
        while expanded {
            expanded = false;
            let scan_start = dirty_start_old.min(line_count);
            let scan_end = dirty_end_old.min(line_count);
            for line_idx in scan_start..scan_end {
                let Some(decoration) = self.decorations.get(line_idx) else {
                    continue;
                };

                if matches!(decoration.block_type, BlockType::CodeBlockFence) {
                    let mut group_start = line_idx;
                    while group_start > 0
                        && matches!(
                            self.decorations
                                .get(group_start - 1)
                                .map(|decoration| &decoration.block_type),
                            Some(BlockType::CodeBlock | BlockType::CodeBlockFence)
                        )
                    {
                        group_start -= 1;
                    }

                    let mut group_end = line_idx.saturating_add(1);
                    while group_end < line_count
                        && matches!(
                            self.decorations
                                .get(group_end)
                                .map(|decoration| &decoration.block_type),
                            Some(BlockType::CodeBlock | BlockType::CodeBlockFence)
                        )
                    {
                        group_end += 1;
                    }

                    if group_start < dirty_start_old {
                        dirty_start_old = group_start;
                        expanded = true;
                    }
                    if group_end > dirty_end_old {
                        dirty_end_old = group_end;
                        expanded = true;
                    }
                }

                if let Some(table_info) = decoration.table_info.as_ref() {
                    if table_info.table_start_line < dirty_start_old {
                        dirty_start_old = table_info.table_start_line;
                        expanded = true;
                    }
                    if table_info.table_end_line > dirty_end_old {
                        dirty_end_old = table_info.table_end_line;
                        expanded = true;
                    }
                }
            }
        }

        let dirty_start = shift_line_after_transfer(
            dirty_start_old,
            start_line,
            old_end_line_exclusive,
            new_end_line_exclusive,
        );
        let dirty_end = shift_line_after_transfer(
            dirty_end_old,
            start_line,
            old_end_line_exclusive,
            new_end_line_exclusive,
        )
        .max(new_end_line_exclusive);

        Some(dirty_start..dirty_end)
    }

    pub(super) fn markdown_context_contains(
        &self,
        start_line: usize,
        old_end_line_exclusive: usize,
        needle: &str,
    ) -> bool {
        let line_count = self.buffer.line_count();
        let scan_start = start_line.saturating_sub(1);
        let scan_end = old_end_line_exclusive.saturating_add(1).min(line_count);
        (scan_start..scan_end).any(|line_idx| self.buffer.line_content(line_idx).contains(needle))
    }

    pub(super) fn find_anchor_line_in_current_buffer(&self, anchor: &str) -> Option<usize> {
        let anchor = anchor.trim();
        if anchor.is_empty() {
            return None;
        }

        self.decorations
            .iter()
            .enumerate()
            .find_map(|(line_idx, decoration)| {
                matches!(decoration.block_type, BlockType::Heading(_))
                    .then(|| self.buffer.line_content(line_idx))
                    .filter(|line| heading_matches_anchor(line, anchor))
                    .map(|_| line_idx)
            })
    }

    pub(crate) fn find_footnote_definition_line(&self, label: &str) -> Option<usize> {
        self.decorations
            .iter()
            .position(|decoration| decoration.footnote_definition_label.as_deref() == Some(label))
    }

    pub(super) fn reveal_line_in_current_buffer(
        &mut self,
        target_line: usize,
        cx: &mut Context<Self>,
    ) {
        self.scroll_to_line(target_line, cx);
        self.flash_outline_heading_line(target_line, cx);
        cx.notify();
    }

    pub(super) fn resolve_markdown_navigation_target(
        &self,
        target: &str,
    ) -> Option<MarkdownNavigationTarget> {
        navigation_io::classify_target(target)
    }

    pub(crate) fn markdown_target_is_navigable(&self, target: &str) -> bool {
        match self.resolve_markdown_navigation_target(target) {
            Some(MarkdownNavigationTarget::ExternalUrl(_)) => true,
            Some(MarkdownNavigationTarget::CurrentAnchor(anchor)) => {
                self.find_anchor_line_in_current_buffer(&anchor).is_some()
            }
            Some(MarkdownNavigationTarget::File { .. }) => true,
            None => false,
        }
    }

    pub(crate) fn navigate_to_footnote_label(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(target_line) = self.find_footnote_definition_line(label) else {
            return false;
        };
        self.reveal_line_in_current_buffer(target_line, cx);
        true
    }

    pub(crate) fn navigate_markdown_target(
        &mut self,
        target: &str,
        focus_editor: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(classified) = self.resolve_markdown_navigation_target(target) else {
            return false;
        };

        match classified {
            MarkdownNavigationTarget::ExternalUrl(url) => {
                if let Err(error) = crate::platform::shell::open_url(&url) {
                    self.notify_error(
                        format!("{}: {url}: {error}", self.t(TextKey::OpenFailed)),
                        cx,
                    );
                    return false;
                }
                true
            }
            MarkdownNavigationTarget::CurrentAnchor(anchor) => {
                let Some(target_line) = self.find_anchor_line_in_current_buffer(&anchor) else {
                    self.notify_error(
                        crate::i18n::MessageKey::AnchorMissing
                            .format(self.ui_language, &[("anchor", &anchor)]),
                        cx,
                    );
                    return false;
                };
                self.reveal_line_in_current_buffer(target_line, cx);
                true
            }
            MarkdownNavigationTarget::File { .. } => {
                self.schedule_markdown_navigation(target.trim().to_string(), focus_editor, cx);
                true
            }
        }
    }
}
