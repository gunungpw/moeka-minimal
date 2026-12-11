// Clipboard copy/cut/paste, selection formatting and line-prefix
// toggles, split out of mod.rs (Phase 2 file-size reduction;
// behaviour unchanged).
use super::*;

impl EditorView {
    pub(crate) fn copy_selection_to_clipboard(&mut self, cx: &mut Context<Self>) {
        if self
            .cursor_states_with_primary_flag()
            .iter()
            .all(|(cursor, _)| !cursor.has_selection())
        {
            let text = self.cursor_lines_clipboard_text();
            if !text.is_empty() {
                self.multi_cursor_clipboard = None;
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            return;
        }

        let texts = self.multi_cursor_selected_texts();
        if texts.is_empty() {
            return;
        }

        if texts.len() > 1 {
            let serialized_text = texts.join("\n");
            self.multi_cursor_clipboard = Some(MultiCursorClipboard {
                serialized_text: serialized_text.clone(),
                segments: texts,
            });
            cx.write_to_clipboard(ClipboardItem::new_string(serialized_text));
            return;
        }

        self.multi_cursor_clipboard = None;
        cx.write_to_clipboard(ClipboardItem::new_string(texts[0].clone()));
    }

    /// Copy the document text with markdown syntax markers stripped out. When a
    /// selection is present only that range is copied (still excluding any
    /// syntax characters that fall inside it); otherwise the whole document is
    /// copied as plain text.
    /// Formats the selection, or asks before rewriting the whole document.
    pub(crate) fn format_markdown_selection_or_prompt(&mut self, cx: &mut Context<Self>) {
        if !self.begin_content_edit(cx) {
            return;
        }
        let selection = self.cursor.selection_range();
        if selection.start != selection.end {
            self.format_markdown_range(selection, cx);
            return;
        }
        self.show_dialog(
            Dialog {
                title: crate::i18n::format_markdown_label(self.ui_language).to_string(),
                message: crate::i18n::format_whole_document_prompt(self.ui_language).to_string(),
                save_label: None,
                confirm_label: self.t(TextKey::Acknowledge).to_string(),
                cancel_label: self.t(TextKey::Cancel).to_string(),
                is_danger: false,
                action: DialogAction::FormatWholeDocument,
            },
            cx,
        );
    }

    pub(crate) fn format_whole_markdown_document(&mut self, cx: &mut Context<Self>) {
        self.format_markdown_range(0..self.buffer.len(), cx);
    }

    fn format_markdown_range(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let Some(source) = self.buffer.text().get(range.clone()) else {
            return;
        };
        let Some(formatted) = crate::markdown_format::format_markdown(source) else {
            return;
        };
        self.checkpoint();
        self.clear_extra_cursors();
        self.queue_non_markdown_line_display_transfer(&range, &formatted);
        self.buffer.replace(range.clone(), &formatted);
        let caret = range.start + formatted.len();
        self.cursor
            .move_to(caret.min(self.buffer.len()), &self.buffer);
        self.reparse();
        self.scroll_to_cursor();
        cx.notify();
    }

    pub(crate) fn copy_plain_text_to_clipboard(&mut self, cx: &mut Context<Self>) {
        let selection = self.cursor.selection_range();
        let (start, end) = if selection.start != selection.end {
            (selection.start, selection.end)
        } else {
            (0, self.buffer.len())
        };
        let plain = self.plain_text_in_buffer_range(start, end);
        self.context_menu = None;
        self.multi_cursor_clipboard = None;
        cx.write_to_clipboard(ClipboardItem::new_string(plain));
        cx.notify();
    }

    /// Build the plain text for the buffer byte range `[start, end)`, dropping
    /// every per-line syntax marker span (e.g. `#`, `**`, `` ` ``, `~~`, `==`,
    /// list markers) so only the rendered content remains.
    fn plain_text_in_buffer_range(&self, start: usize, end: usize) -> String {
        let mut out = String::new();
        let mut first_line = true;
        for line_idx in 0..self.buffer.line_count() {
            let line_start = self.buffer.line_start(line_idx);
            let line_content = self.buffer.line_content(line_idx);
            let line_end = line_start + line_content.len();
            if line_end < start || line_start > end {
                continue;
            }
            if !first_line {
                out.push('\n');
            }
            first_line = false;
            let syntax_spans: Vec<std::ops::Range<usize>> = self
                .decorations
                .get(line_idx)
                .map(|decoration| {
                    decoration
                        .syntax_ranges
                        .iter()
                        .map(|sr| sr.range.clone())
                        .collect()
                })
                .unwrap_or_default();
            for (offset, ch) in line_content.char_indices() {
                let abs = line_start + offset;
                if abs < start || abs >= end {
                    continue;
                }
                let in_syntax = syntax_spans
                    .iter()
                    .any(|span| offset >= span.start && offset < span.end);
                if !in_syntax {
                    out.push(ch);
                }
            }
        }
        out
    }

    fn next_code_block_copy_feedback_epoch(&mut self) -> usize {
        self.code_block_copy_feedback_epoch += 1;
        self.code_block_copy_feedback_epoch
    }

    pub(super) fn code_block_group_end(&self, start_line: usize) -> Option<usize> {
        if !matches!(
            self.decorations
                .get(start_line)
                .map(|decoration| &decoration.block_type),
            Some(BlockType::CodeBlock | BlockType::CodeBlockFence)
        ) {
            return None;
        }

        let mut end_line = start_line;
        while end_line + 1 < self.decorations.len()
            && matches!(
                self.decorations[end_line + 1].block_type,
                BlockType::CodeBlock | BlockType::CodeBlockFence
            )
        {
            end_line += 1;
        }

        Some(end_line)
    }

    fn code_block_text_for_group(&self, start_line: usize) -> Option<String> {
        let end_line = self.code_block_group_end(start_line)?;
        let mut lines = Vec::new();
        for line_idx in start_line..=end_line {
            if matches!(
                self.decorations
                    .get(line_idx)
                    .map(|decoration| &decoration.block_type),
                Some(BlockType::CodeBlock)
            ) {
                lines.push(self.buffer.line_content(line_idx).to_string());
            }
        }

        Some(lines.join("\n"))
    }

    pub(crate) fn copy_code_block_group_to_clipboard(
        &mut self,
        start_line: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.code_block_text_for_group(start_line) else {
            return;
        };

        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied_code_block_start = Some(start_line);
        let epoch = self.next_code_block_copy_feedback_epoch();
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(CODE_BLOCK_COPY_FEEDBACK_MS))
                .await;
            this.update(cx, |this, cx| {
                if this.code_block_copy_feedback_epoch == epoch
                    && this.copied_code_block_start == Some(start_line)
                {
                    this.copied_code_block_start = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cut_selection_to_clipboard(&mut self, cx: &mut Context<Self>) {
        if !self.begin_content_edit(cx) {
            return;
        }
        if self
            .cursor_states_with_primary_flag()
            .iter()
            .all(|(cursor, _)| !cursor.has_selection())
        {
            let text = self.cursor_lines_clipboard_text();
            let ranges = self.cursor_line_delete_ranges();
            if text.is_empty() || ranges.is_empty() {
                return;
            }
            self.checkpoint();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            let plans = self
                .cursor_states_with_primary_flag()
                .into_iter()
                .map(|(cursor, primary)| {
                    let range = ranges
                        .iter()
                        .find(|range| range.start <= cursor.offset && cursor.offset <= range.end)
                        .expect("each caret belongs to a cut line range")
                        .clone();
                    (cursor, primary, edit_plans::Edit::new(range, String::new()))
                })
                .collect::<Vec<_>>();
            let replacements = ranges
                .iter()
                .cloned()
                .map(|range| (range, String::new()))
                .collect::<Vec<_>>();
            let folded_anchors = self.snapshot_folded_anchor_offsets();
            let fold_edits = ranges
                .into_iter()
                .map(|range| (range, 0))
                .collect::<Vec<_>>();
            self.pending_line_display_transfer = None;
            let resolved = edit_plans::apply_deletions_with_replacements(
                &mut self.buffer,
                &plans,
                &replacements,
            );
            self.restore_cursor_states(
                resolved
                    .into_iter()
                    .map(|(cursor, primary, _)| (cursor, primary))
                    .collect(),
            );
            self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
            self.multi_cursor_clipboard = None;
            self.reparse();
            self.scroll_to_cursor();
            self.pause_blinking(cx);
            return;
        }
        let texts = self.multi_cursor_selected_texts();
        if texts.is_empty() {
            return;
        }

        self.checkpoint();
        if texts.len() > 1 {
            let serialized_text = texts.join("\n");
            self.multi_cursor_clipboard = Some(MultiCursorClipboard {
                serialized_text: serialized_text.clone(),
                segments: texts,
            });
            cx.write_to_clipboard(ClipboardItem::new_string(serialized_text));
        } else {
            self.multi_cursor_clipboard = None;
            cx.write_to_clipboard(ClipboardItem::new_string(texts[0].clone()));
        }

        let plans = self
            .cursor_states_with_primary_flag()
            .into_iter()
            .map(|(cursor, primary)| {
                let edit = edit_plans::Edit::new(cursor.selection_range(), String::new());
                (cursor, primary, edit)
            })
            .collect::<Vec<_>>();
        let replacements = edit_plans::deletion_ranges(&plans)
            .into_iter()
            .map(|range| (range, String::new()))
            .collect::<Vec<_>>();
        let folded_anchors = self.snapshot_folded_anchor_offsets();
        let fold_edits = replacements
            .iter()
            .map(|(range, text)| (range.clone(), text.len()))
            .collect::<Vec<_>>();
        self.pending_line_display_transfer = None;
        let resolved =
            edit_plans::apply_deletions_with_replacements(&mut self.buffer, &plans, &replacements);
        self.restore_cursor_states(
            resolved
                .into_iter()
                .map(|(cursor, primary, _)| (cursor, primary))
                .collect(),
        );
        self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
        self.reparse();
        self.pause_blinking(cx);
    }

    fn cursor_line_indices(&self) -> Vec<usize> {
        let mut lines = self
            .cursor_states_with_primary_flag()
            .into_iter()
            .map(|(cursor, _)| self.buffer.offset_to_line_col(cursor.offset).0)
            .collect::<Vec<_>>();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    fn cursor_lines_clipboard_text(&self) -> String {
        let mut text = String::new();
        for line in self.cursor_line_indices() {
            text.push_str(self.buffer.line_content(line));
            text.push('\n');
        }
        text
    }

    fn cursor_line_delete_ranges(&self) -> Vec<std::ops::Range<usize>> {
        let lines = self.cursor_line_indices();
        let mut ranges = Vec::new();
        let mut index = 0;
        while index < lines.len() {
            let first_line = lines[index];
            let mut last_line = first_line;
            while index + 1 < lines.len() && lines[index + 1] == last_line + 1 {
                index += 1;
                last_line = lines[index];
            }

            let mut start = self.buffer.line_start(first_line);
            let end = self.buffer.line_end(last_line);
            let end = if end < self.buffer.len() {
                end + 1
            } else {
                end
            };
            if end == self.buffer.len() && start == end && start > 0 {
                start -= 1;
            } else if end == self.buffer.len() && start > 0 {
                start -= 1;
            }
            ranges.push(start..end);
            index += 1;
        }
        ranges
    }

    pub(crate) fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if !self.begin_content_edit(cx) {
            return;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        match self.import_clipboard_resources(&item, cx) {
            Ok(ClipboardPasteOutcome::Consumed) => {
                return;
            }
            Ok(ClipboardPasteOutcome::NotHandled) => {}
            Err(error) => {
                let message = format!("{}: {error}", self.t(TextKey::OperationFailed));
                self.notify_error(message, cx);
                return;
            }
        }

        if let Some(text) = item.text() {
            if let Some(multi_cursor_clipboard) = self.multi_cursor_clipboard.as_ref()
                && multi_cursor_clipboard.serialized_text == text
                && multi_cursor_clipboard.segments.len() == 1 + self.extra_cursors.len()
            {
                let segments = multi_cursor_clipboard.segments.clone();
                self.checkpoint();
                self.apply_multi_cursor_paste_segments(&segments);
                self.reparse();
                self.scroll_to_cursor();
                self.pause_blinking(cx);
                return;
            }
            self.insert_pasted_text(&text, cx);
        }
    }

    fn adjust_offset_for_replaced_line(
        offset: usize,
        line_start: usize,
        line_end: usize,
        leading_ws: usize,
        old_prefix_len: usize,
        new_prefix_len: usize,
        new_line_len: usize,
    ) -> usize {
        if offset <= line_start {
            return offset;
        }

        let old_line_len = line_end.saturating_sub(line_start);
        let diff = new_line_len as isize - old_line_len as isize;
        if offset >= line_end {
            return if diff >= 0 {
                offset + diff as usize
            } else {
                offset.saturating_sub((-diff) as usize)
            };
        }

        let col = offset.saturating_sub(line_start);
        let old_prefix_end = leading_ws + old_prefix_len;
        let new_prefix_end = leading_ws + new_prefix_len;
        if col <= leading_ws {
            line_start + col.min(new_line_len)
        } else if col <= old_prefix_end {
            line_start + new_prefix_end.min(new_line_len)
        } else {
            line_start + (new_prefix_end + (col - old_prefix_end)).min(new_line_len)
        }
    }

    pub(crate) fn toggle_current_line_prefix(&mut self, prefix: &str) {
        if self.extra_cursors.is_empty() {
            self.toggle_current_line_prefix_single(prefix);
            return;
        }
        let mut lines = std::collections::BTreeSet::new();
        for cursor in self.all_cursors_snapshot() {
            let (start, end) = self.line_span_for_range(cursor.selection_range());
            lines.extend(start..=end);
        }
        let edits = lines
            .into_iter()
            .map(|line| {
                let content = self.buffer.line_content(line);
                let quote = markdown::blockquote_prefix_len(content);
                let body = &content[quote..];
                let trimmed = body.trim_start();
                let leading = quote + body.len() - trimmed.len();
                let old_len = Self::detect_block_prefix_len(trimmed);
                let new_prefix = if &trimmed[..old_len] == prefix {
                    ""
                } else {
                    prefix
                };
                let start = self.buffer.line_start(line) + leading;
                edit_plans::Edit::new(start..start + old_len, new_prefix.to_string())
            })
            .collect();
        let mut cursors = self.cursor_states_with_primary_flag();
        edit_plans::apply_prefix_edits(&mut self.buffer, &mut cursors, edits);
        self.restore_cursor_states(cursors);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn toggle_current_line_prefix_single(&mut self, prefix: &str) {
        let selection = self.cursor.selection_range();
        let selection_start = selection.start.min(selection.end);
        let selection_end = selection.start.max(selection.end);
        let (start_line, _) = self.buffer.offset_to_line_col(selection_start);
        let (mut end_line, _) = self.buffer.offset_to_line_col(selection_end);
        if selection_end > selection_start && end_line > start_line {
            let end_line_start = self.buffer.line_start(end_line);
            if selection_end == end_line_start {
                end_line = end_line.saturating_sub(1);
            }
        }

        let original_cursor_offset = self.cursor.offset;
        let original_anchor_offset = self.cursor.anchor;
        let should_snap_single_cursor_to_line_end = selection.is_empty() && start_line == end_line;
        let mut cursor_offset = self.cursor.offset;
        let mut anchor_offset = self.cursor.anchor;
        let mut forced_cursor_line_end = None;
        for line in (start_line..=end_line).rev() {
            let line_start = self.buffer.line_start(line);
            let line_end = self.buffer.line_end(line);
            let line_text = self.buffer.line_content(line).to_string();
            let quote_prefix_len = markdown::blockquote_prefix_len(&line_text);
            let body = &line_text[quote_prefix_len..];
            let trimmed = body.trim_start();
            let leading_ws = quote_prefix_len + body.len() - trimmed.len();
            let existing_prefix_len = Self::detect_block_prefix_len(trimmed);
            let existing_prefix = &trimmed[..existing_prefix_len];
            let old_content_start = line_start + leading_ws + existing_prefix_len;
            let is_adding_prefix = existing_prefix != prefix;

            let new_line = if existing_prefix == prefix {
                let body = &trimmed[existing_prefix_len..];
                let mut new_line = String::with_capacity(leading_ws + body.len());
                new_line.push_str(&line_text[..leading_ws]);
                new_line.push_str(body);
                new_line
            } else {
                let body = &trimmed[existing_prefix_len..];
                let mut new_line = String::with_capacity(leading_ws + prefix.len() + body.len());
                new_line.push_str(&line_text[..leading_ws]);
                new_line.push_str(prefix);
                new_line.push_str(body);
                new_line
            };

            cursor_offset = Self::adjust_offset_for_replaced_line(
                cursor_offset,
                line_start,
                line_end,
                leading_ws,
                existing_prefix_len,
                if existing_prefix == prefix {
                    0
                } else {
                    prefix.len()
                },
                new_line.len(),
            );
            anchor_offset = Self::adjust_offset_for_replaced_line(
                anchor_offset,
                line_start,
                line_end,
                leading_ws,
                existing_prefix_len,
                if existing_prefix == prefix {
                    0
                } else {
                    prefix.len()
                },
                new_line.len(),
            );

            if should_snap_single_cursor_to_line_end
                && line == start_line
                && is_adding_prefix
                && original_cursor_offset <= old_content_start
                && original_anchor_offset <= old_content_start
            {
                forced_cursor_line_end = Some(line_start + new_line.len());
            }

            self.buffer.replace(line_start..line_end, &new_line);
        }

        if let Some(line_end) = forced_cursor_line_end {
            cursor_offset = line_end;
            anchor_offset = line_end;
        }

        self.cursor.offset = cursor_offset.min(self.buffer.len());
        self.cursor.anchor = anchor_offset.min(self.buffer.len());
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(super) fn detect_block_prefix_len(trimmed: &str) -> usize {
        let task_len = task_prefix_len(trimmed);
        if task_len > 0 {
            return task_len;
        }
        // Unordered list
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
            return 2;
        }
        // Blockquote
        if trimmed.starts_with("> ") {
            return 2;
        }
        // Heading (# ... ###### )
        let hash_count = trimmed.bytes().take_while(|&b| b == b'#').count();
        if hash_count > 0 && hash_count <= 6 && trimmed.as_bytes().get(hash_count) == Some(&b' ') {
            return hash_count + 1;
        }
        // Ordered list: digits followed by ". "
        let digit_count = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digit_count > 0 && trimmed[digit_count..].starts_with(". ") {
            return digit_count + 2;
        }
        0
    }

    pub(crate) fn toggle_horizontal_rule_at_cursor(&mut self) {
        let plans: Vec<_> =
            source_input::normalize_targets(self.cursor_states_with_primary_flag(), &self.buffer)
                .into_iter()
                .map(|(cursor, primary)| (self.horizontal_rule_plan(cursor), primary))
                .collect();
        if !source_edit::validate(&self.buffer, &plans) {
            log_error!("Cannot apply conflicting Markdown rule ranges");
            return;
        }
        self.apply_source_plans(plans);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn horizontal_rule_plan(&self, cursor: Cursor) -> source_edit::SourceCursorEdit {
        let line = self.buffer.offset_to_line_col(cursor.offset).0;
        let line_start = self.buffer.line_start(line);
        let line_end = self.buffer.line_end(line);
        let line_text = self.buffer.line_content(line).to_string();
        let trimmed = line_text.trim();
        let replacement = if matches!(trimmed, "---" | "***" | "___") {
            String::new()
        } else {
            "---".to_string()
        };
        let target = line_start + replacement.len();
        source_edit::SourceCursorEdit {
            range: line_start..line_end,
            text: replacement,
            cursor: Cursor {
                offset: target,
                anchor: target,
            },
        }
    }
}
