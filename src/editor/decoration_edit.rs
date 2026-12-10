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

pub(super) fn table_separator_skip_offset(
    buffer: &Buffer,
    decorations: &[LineDecoration],
    offset: usize,
    downward: bool,
) -> Option<usize> {
    let (line, col) = buffer.offset_to_line_col(offset);
    let table = decorations.get(line)?.table_info.as_ref()?;
    if !table.is_separator || table.is_front_matter {
        return None;
    }
    let target = if downward {
        (line + 1 < buffer.line_count()).then_some(line + 1)?
    } else {
        line.checked_sub(1)?
    };
    Some(buffer.line_start(target) + col.min(buffer.line_content(target).len()))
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

pub(super) fn shift_line_after_transfer(
    old_line: usize,
    start_line: usize,
    old_end_line_exclusive: usize,
    new_end_line_exclusive: usize,
) -> usize {
    if old_line <= start_line {
        old_line
    } else if old_line <= old_end_line_exclusive {
        new_end_line_exclusive
    } else {
        let old_suffix_distance = old_line - old_end_line_exclusive;
        new_end_line_exclusive + old_suffix_distance
    }
}

/// Shifts the absolute line- and byte-offset fields stored in a
/// `LineDecoration` by the given deltas. Every other range a decoration carries
/// (inline spans, syntax ranges, display replacements, table cell ranges, …) is
/// stored relative to its own line, so only `table_info` (absolute line
/// numbers) needs adjusting when decorations are spliced incrementally.
pub(super) fn offset_decoration_positions(
    decoration: &mut LineDecoration,
    line_delta: isize,
    _byte_delta: isize,
) {
    let shift_usize = |value: &mut usize, delta: isize| {
        if delta != 0 {
            *value = (*value as isize + delta).max(0) as usize;
        }
    };
    let Some(payload) = decoration.payload_mut() else {
        return;
    };
    if let Some(table_info) = payload.table_info.as_mut() {
        shift_usize(&mut table_info.table_start_line, line_delta);
        shift_usize(&mut table_info.table_end_line, line_delta);
    }
}

/// Pure core of incremental markdown decoration parsing. Given the pre-edit
/// decorations, the already-edited buffer, and the line/byte deltas of the edit,
/// returns a full set of decorations equivalent to a full `parse_decorations` of
/// the edited buffer — but built by re-parsing only the affected block window
/// and splicing it into the moved (not cloned) prefix/suffix. Returns `None`
/// when incremental parsing is unsafe and the caller must fall back to a full
/// parse. See `Editor::try_incremental_markdown_decorations` for the rationale
/// behind each guard.
pub(super) fn compute_incremental_markdown_decorations(
    old_decorations: Vec<LineDecoration>,
    buffer: &Buffer,
    new_end_line_exclusive: usize,
    old_end_line_exclusive: usize,
    dirty_start_line: usize,
    dirty_end_line_exclusive: usize,
    byte_delta: isize,
) -> Result<(Vec<LineDecoration>, Range<usize>), &'static str> {
    let new_line_count = buffer.line_count();
    if new_line_count == 0 {
        return Err("empty_buffer");
    }

    let line_delta = new_end_line_exclusive as isize - old_end_line_exclusive as isize;
    let old_line_count = new_line_count as isize - line_delta;
    if old_line_count < 0 || old_decorations.len() != old_line_count as usize {
        return Err("decoration_len_mismatch");
    }

    let mut win_start = dirty_start_line.min(new_line_count);
    let mut win_end = dirty_end_line_exclusive.min(new_line_count);
    if win_start >= win_end {
        return Err("empty_window");
    }

    // Grow the window up/down to blank-line boundaries so a multi-line paragraph
    // (and any inline span that spans a soft newline) is parsed whole.
    let max_window_growth = MAX_INCREMENTAL_WINDOW_LINES;
    while win_start > 0
        && win_end - win_start < max_window_growth
        && !buffer.line_content(win_start - 1).trim().is_empty()
    {
        win_start -= 1;
    }
    while win_end < new_line_count
        && win_end - win_start < max_window_growth
        && !buffer.line_content(win_end).trim().is_empty()
    {
        win_end += 1;
    }
    // If the surrounding block has no blank-line boundary within the growth
    // budget, we cannot safely parse it in isolation.
    if win_end - win_start >= max_window_growth {
        return Err("no_block_boundary");
    }

    // Not worth incremental work (and front-matter/global concerns apply) if the
    // window now spans essentially the whole document.
    if win_start == 0 && win_end == new_line_count {
        return Err("window_spans_document");
    }

    if old_decorations
        .first()
        .and_then(|decoration| decoration.table_info.as_ref())
        .is_some_and(|table| table.is_front_matter && win_start < table.table_end_line)
        || leading_front_matter_line_range(buffer).is_some_and(|span| win_start < span.end)
        || (win_start == 0
            && matches!(
                buffer.line_content(0).trim_start_matches('\u{feff}').trim(),
                "---" | "-"
            ))
    {
        return Err("window_touches_front_matter");
    }

    let window_len = win_end - win_start;

    // The line just above the window must be a true block boundary. A blank line
    // can still live *inside* a fenced code block, so consult the old decoration
    // (identity-mapped because `win_start <= start_line`) and bail if we'd cut a
    // code block.
    if win_start > 0 {
        if let Some(above) = old_decorations.get(win_start - 1) {
            if matches!(
                above.block_type,
                BlockType::CodeBlock | BlockType::CodeBlockFence
            ) {
                return Err("window_starts_in_code_block");
            }
        }
    }

    // Map the new-coords window end back to old-coords to know which slice of the
    // existing decorations is replaced.
    let old_win_end = win_end as isize - line_delta;
    if old_win_end < win_start as isize || old_win_end > old_decorations.len() as isize {
        return Err("old_window_out_of_range");
    }
    let old_win_end = old_win_end as usize;

    // Byte range of the window in the already-edited buffer.
    let byte_start = buffer.line_start(win_start);
    let byte_end = if win_end < new_line_count {
        buffer.line_start(win_end)
    } else {
        buffer.len()
    };
    let buffer_text = buffer.text();
    if byte_start > byte_end || byte_end > buffer_text.len() {
        return Err("byte_range_invalid");
    }
    let window_text = &buffer_text[byte_start..byte_end];

    // Multi-line block math (`$$ … $$`) can straddle the window edge and its
    // delimiters pair across arbitrary distance, so re-parsing a window that
    // contains one in isolation is unsafe. A bare `$` (inline math or currency)
    // is *not* a hazard: inline math produces no decoration. Reference links and
    // footnotes are handled below by prepending their definitions, so they no
    // longer force a full parse.
    if window_text.contains("$$") {
        return Err("window_has_block_math");
    }
    // A non-leading window must not begin with a front-matter delimiter, or the
    // sub-parse would misread it as front matter.
    if win_start > 0 {
        let first_line = buffer.line_content(win_start);
        let first_trimmed = first_line.trim();
        if first_trimmed == "---" || first_trimmed == "+++" {
            return Err("window_starts_front_matter");
        }
    }

    // Reference-style link/image definitions (`[label]: …`) and footnote
    // definitions (`[^label]: …`) may live anywhere in the document, yet a
    // *usage* inside the window needs its definition present for pulldown to
    // resolve it as a link/footnote rather than literal text. Collect every
    // definition outside the window and prepend it to the window text so the
    // isolated parse resolves identically to a full-document parse. A definition
    // merely *present* in the window is harmless (it renders as block metadata),
    // and the edit itself never touches reference syntax here — the dirty-range
    // pre-guard returns no transfer for edits containing `]:`, `[^`, or `][` —
    // so no out-of-window usage's rendering can change.
    //
    // A reference *usage* always contains `[`, so when the window has none we
    // can skip the whole-document definition scan and the combined re-parse.
    // This is the dominant cost on large files (every Enter/delete in plain
    // prose would otherwise rebuild and re-parse a prefix of all definitions),
    // so the `[`-free fast path keeps ordinary editing cheap.
    let definition_prefix = if window_text.contains('[') {
        collect_reference_definition_prefix(buffer, win_start, win_end, window_text)
    } else {
        String::new()
    };
    let prefix_byte_len = definition_prefix.len();
    let prefix_line_count = definition_prefix
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count();

    let mut window_decorations = if definition_prefix.is_empty() {
        markdown::parse_decorations(window_text)
    } else {
        let combined = format!("{definition_prefix}{window_text}");
        let mut combined_decorations = markdown::parse_decorations(&combined);
        // Drop the prepended definition lines; the remainder lines up with the
        // real window content.
        if combined_decorations.len() < prefix_line_count {
            return Err("prefix_parse_short");
        }
        combined_decorations.drain(0..prefix_line_count);
        combined_decorations
    };

    // `parse_decorations` can emit a trailing phantom line when the slice ends in
    // a newline; normalize to exactly `window_len` entries.
    if window_decorations.len() > window_len {
        window_decorations.truncate(window_len);
    } else {
        while window_decorations.len() < window_len {
            window_decorations.push(LineDecoration::default());
        }
    }
    // Make the (combined-relative) absolute fields global. Combined line
    // `prefix_line_count + i` and combined byte `prefix_byte_len + b` map to the
    // real window line `win_start + i` / byte `byte_start + b`, so the deltas
    // subtract the prepended prefix.
    let line_offset = win_start as isize - prefix_line_count as isize;
    let byte_offset = byte_start as isize - prefix_byte_len as isize;
    for decoration in &mut window_decorations {
        offset_decoration_positions(decoration, line_offset, byte_offset);
    }

    // Splice in place; `Vec::splice` moves the unchanged prefix/suffix, never
    // cloning the ~100k lines a full parse would rebuild.
    let mut result = old_decorations;
    result.splice(win_start..old_win_end, window_decorations);

    // Shift absolute positions in the untouched suffix by the edit deltas.
    if line_delta != 0 || byte_delta != 0 {
        for decoration in result.iter_mut().skip(win_start + window_len) {
            offset_decoration_positions(decoration, line_delta, byte_delta);
        }
    }

    if result.len() != new_line_count {
        return Err("result_len_mismatch");
    }
    Ok((result, win_start..win_end))
}

/// Upper bound on how far the incremental window may grow when searching for a
/// blank-line block boundary. Edits inside a contiguous non-blank block larger
/// than this fall back to a full parse rather than re-parsing an unbounded
/// window (which would defeat the point of going incremental).
pub(super) const MAX_INCREMENTAL_WINDOW_LINES: usize = 512;

/// Returns `true` if `trimmed` (a leading-whitespace-trimmed line) is a
/// reference-style link/image definition (`[label]: …`) or a footnote
/// definition (`[^label]: …`). Such lines must be visible to pulldown for any
/// usage referencing the same label to resolve, even when the usage is in a
/// re-parsed window and the definition is not.
fn is_reference_definition_line(trimmed: &str) -> bool {
    if !trimmed.starts_with('[') {
        return false;
    }
    match trimmed.find(']') {
        // Need a non-empty label and a `:` immediately after the closing `]`.
        Some(close) => close > 1 && trimmed[close + 1..].starts_with(':'),
        None => false,
    }
}

/// Collects every reference/footnote definition line that lies *outside* the
/// `[win_start, win_end)` line range **and whose label is actually referenced
/// inside the window**, each terminated with a newline and the whole block
/// followed by a blank line so it parses as standalone block metadata when
/// prepended to the window text. Definitions inside the window are skipped
/// because they are already part of `window_text`.
///
/// Filtering by referenced label is essential on large documents: a file with
/// thousands of definitions would otherwise prepend and re-parse all of them on
/// every keystroke (a full-document-sized parse), even though the window
/// usually references at most a handful. Over-inclusion would only be a minor
/// slowdown (extra definitions render as harmless metadata that is dropped),
/// and every reference syntax (`[label]`, `[text][label]`, `[label][]`,
/// `[^label]`) embeds the label literally in the usage, so a substring match
/// against the window never misses a needed definition.
pub(super) fn collect_reference_definition_prefix(
    buffer: &Buffer,
    win_start: usize,
    win_end: usize,
    window_text: &str,
) -> String {
    let window_lower = window_text.to_lowercase();
    let mut prefix = String::new();
    let line_count = buffer.line_count();
    for line in 0..line_count {
        if line >= win_start && line < win_end {
            continue;
        }
        let content = buffer.line_content(line);
        let trimmed = content.trim_start();
        if !is_reference_definition_line(trimmed) {
            continue;
        }
        let Some(label) = reference_definition_label(trimmed) else {
            continue;
        };
        // Match the label only when it appears as an actual bracketed usage in
        // the window (`[label]`, `[text][label]`, `[label][]`, or `[^label]`),
        // not as a bare substring. A bare-substring test over-includes on
        // footnote-heavy documents — a window containing the digit "1" would
        // pull in `[^1]`, `[^10]`, … turning the prepend+re-parse into a
        // full-document-sized parse (the source of the multi-hundred-ms spikes).
        // Over-inclusion is otherwise harmless, so a conservative empty-label
        // definition is always kept.
        let referenced = label.is_empty() || {
            let bracketed = format!("[{}]", label.to_lowercase());
            let footnote = format!("[^{}]", label.to_lowercase());
            window_lower.contains(&bracketed) || window_lower.contains(&footnote)
        };
        if referenced {
            prefix.push_str(content);
            prefix.push('\n');
        }
    }
    if !prefix.is_empty() {
        // Trailing blank line separates the definition block from the window so
        // pulldown does not fold the first window line into the last definition.
        prefix.push('\n');
    }
    prefix
}

/// Extracts the label of a reference/footnote definition line (the text between
/// the leading `[` and the matching `]`, with any footnote `^` prefix removed).
/// Assumes `trimmed` already satisfies `is_reference_definition_line`.
fn reference_definition_label(trimmed: &str) -> Option<&str> {
    let close = trimmed.find(']')?;
    let inner = &trimmed[1..close];
    Some(inner.strip_prefix('^').unwrap_or(inner))
}

pub(super) fn markdown_decoration_is_plain_text(decoration: &LineDecoration) -> bool {
    matches!(decoration.block_type, BlockType::Normal)
        && decoration.block_contexts.is_empty()
        && decoration.callout_kind.is_none()
        && decoration.inline_spans.is_empty()
        && decoration.syntax_ranges.is_empty()
        && decoration.display_replacements.is_empty()
        && decoration.highlight_spans.is_empty()
        && decoration.superscript_spans.is_empty()
        && decoration.subscript_spans.is_empty()
        && decoration.wiki_links.is_empty()
        && decoration.footnote_references.is_empty()
        && decoration.footnote_definition_label.is_none()
        && decoration.table_info.is_none()
        && decoration.code_language.is_none()
        && decoration.image_path.is_none()
}

pub(super) fn markdown_plain_edit_can_change_inline_delimiter_flanking(
    _inserted_text: &str,
    line_before_edit: &str,
) -> bool {
    line_before_edit.chars().any(|ch| {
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
                | '^'
        )
    })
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
