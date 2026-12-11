// EditorView unit tests, split out of mod.rs (Phase 2 file-size
// reduction; behaviour unchanged).
use crate::markdown;

// Relocated from moeka-line-diff: it needs the app crate's
// helpers::build_display_text, so it cannot live in the diff crate.
#[test]
fn nested_task_preview_preserves_the_collapsed_parent_indent() {
    let saved = "- [ ] parent\n  - [ ] child";
    let mut diff = super::line_diff::TextLineDiff::between(saved, "- [ ] parent\n  - [ ] changed");
    diff.toggle_expanded(0);
    let preview = diff.expanded_saved_preview_lines(saved, 0);
    assert_eq!(preview.len(), 1);
    assert_eq!(
        preview[0].decoration.block_type,
        crate::markdown::BlockType::TaskList(false)
    );

    let (display, _, _, prefix_collapsed) = super::helpers::build_display_text(
        &preview[0].text,
        &preview[0].decoration,
        &[],
        false,
        None,
        0,
        3,
        3,
        2,
        0,
        1.0,
        1.0,
        1.0,
    );

    assert!(prefix_collapsed);
    assert_eq!(display, "      child");
}

#[test]
fn lazy_markdown_repairs_stale_rows_before_parsing_appended_long_document() {
    let mut buffer = crate::buffer::Buffer::from_text(&"paragraph\n\n".repeat(80_342));
    let (mut rows, mut lazy) = super::new_lazy_markdown_decorations(buffer.line_count());
    assert_eq!(rows.len(), 160_685);
    super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 0..128);
    buffer.insert(buffer.len(), &"# Added\n\n".repeat(40_042));
    let parsed = super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 240_762..240_764)
        .expect("new tail must be parsed");
    assert_eq!(rows.len(), buffer.line_count());
    assert!(parsed.contains(&240_762));
    assert_eq!(rows[240_762].block_type, markdown::BlockType::Heading(1));
    assert_eq!(
        lazy.parsed_chunks.len(),
        buffer
            .line_count()
            .div_ceil(super::LARGE_MARKDOWN_CHUNK_LINES)
    );
}

#[test]
fn lazy_markdown_repairs_shrink_even_when_chunk_count_is_unchanged() {
    let mut buffer =
        crate::buffer::Buffer::from_text("# Old\n\n```rust\nlet x = 1;\n```\n\n# Keep\n\n");
    let (mut rows, mut lazy) = super::new_lazy_markdown_decorations(buffer.line_count());
    super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 0..buffer.line_count());
    buffer.replace(0..buffer.line_start(6), "# New\n\n");
    super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 0..buffer.line_count());
    assert_eq!(rows, markdown::parse_decorations(buffer.text()));
    assert_eq!(lazy.fenced_code_spans, Some(Vec::new()));
}

#[test]
fn lazy_markdown_repairs_chunk_identity_after_rows_were_resized_separately() {
    let mut buffer = crate::buffer::Buffer::from_text("# First\n\n");
    let (mut rows, mut lazy) = super::new_lazy_markdown_decorations(buffer.line_count());
    super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 0..buffer.line_count());
    buffer.insert(buffer.len(), "# Added\n\n");
    rows.resize_with(buffer.line_count(), markdown::LineDecoration::default);
    assert!(lazy.is_parsed(0));
    super::parse_lazy_markdown_range(&buffer, &mut rows, &mut lazy, 2..3);
    assert_eq!(lazy.line_count, buffer.line_count());
    assert_eq!(rows[2].block_type, markdown::BlockType::Heading(1));
}

#[test]
fn lazy_markdown_deleting_a_fence_rebuilds_the_cached_structure() {
    let mut lazy = super::LazyMarkdownDecorations::new(512);
    lazy.fenced_code_spans = Some(vec![10..40, 80..90]);
    lazy.resize_after_structural_edit(480, 10, 43, 11);
    assert_eq!(lazy.line_count, 480);
    assert!(lazy.fenced_code_spans.is_none());
    assert!(lazy.parsed_chunks.iter().all(|parsed| !parsed));
}

pub(super) fn test_line_display_info(
    row_heights: &[f32],
    extra_height: f32,
) -> super::LineDisplayInfo {
    let mut wrapped_line = crate::wrapped_line::WrappedLine::default();
    wrapped_line.layout = std::sync::Arc::new(gpui::WrappedLineLayout {
        wrap_boundaries: (1..row_heights.len())
            .map(|glyph_ix| gpui::WrapBoundary {
                run_ix: 0,
                glyph_ix,
            })
            .collect(),
        ..Default::default()
    });
    wrapped_line.set_row_heights(row_heights.iter().copied().map(gpui::px).collect());
    super::LineDisplayInfo {
        display_text: String::new(),
        display_to_buffer: Vec::new(),
        buffer_to_display: Vec::new(),
        base_runs: Vec::new(),
        font_size: 16.0,
        line_height: 24.0,
        visual_line_count: row_heights.len(),
        wrapped_line,
        wrap_width_px: None,
        unwrapped_width_px: 0.0,
        wrap_boundary_upstream_xs: Default::default(),
        extra_height,
        indent_px: 0.0,
        content_x: 0.0,
        horizontal_clip_right_x: None,
        selection_padding_left_px: 0.0,
    }
}

#[test]
fn line_display_info_totals_measured_row_heights_and_extra_height() {
    let mut info = test_line_display_info(&[24.0, 60.0, 24.0], 12.0);
    assert_eq!(info.text_height(), 108.0);
    assert_eq!(info.total_height(), 120.0);
    // The row count and base height stay unchanged, but the measured total changes.
    info.wrapped_line
        .set_row_heights(vec![gpui::px(60.0), gpui::px(40.0), gpui::px(24.0)]);
    assert_eq!(info.text_height(), 124.0);
    assert_eq!(info.total_height(), 136.0);
}

#[test]
fn line_display_info_redistributed_row_heights_keep_totals_but_change_row_tops() {
    let mut info = test_line_display_info(&[60.0, 24.0, 24.0], 12.0);
    assert_eq!(info.text_height(), 108.0);
    assert_eq!(info.total_height(), 120.0);
    assert_eq!(info.wrapped_line.row_top(1, gpui::px(24.0)), gpui::px(60.0));
    assert_eq!(info.wrapped_line.row_top(2, gpui::px(24.0)), gpui::px(84.0));

    info.wrapped_line
        .set_row_heights(vec![gpui::px(24.0), gpui::px(60.0), gpui::px(24.0)]);
    assert_eq!(info.text_height(), 108.0);
    assert_eq!(info.total_height(), 120.0);
    assert_eq!(info.wrapped_line.row_top(1, gpui::px(24.0)), gpui::px(24.0));
    assert_eq!(info.wrapped_line.row_top(2, gpui::px(24.0)), gpui::px(84.0));
}

#[test]
fn line_display_info_uses_uniform_fallback_without_row_metadata() {
    let mut info = test_line_display_info(&[24.0, 60.0, 24.0], 12.0);
    info.wrapped_line.set_row_heights(Vec::new());
    assert_eq!(info.text_height(), 72.0);
    assert_eq!(info.total_height(), 84.0);
}

#[test]
fn line_display_info_hidden_text_does_not_contribute_height() {
    let mut info = test_line_display_info(&[60.0], 12.0);
    info.visual_line_count = 0;
    assert_eq!(info.text_height(), 0.0);
    assert_eq!(info.total_height(), 12.0);
}

#[test]
fn syntax_reparse_keeps_unchanged_wrapped_paragraph_context() {
    let before = "a long paragraph that wraps over multiple visual rows\n\nsecond paragraph\n\n``\n\nafter\n";
    let previous = markdown::parse_decorations(before);
    let after = before.replacen("``", "```", 1);
    let current = markdown::parse_decorations_with_pending_fence(&after, 4);
    for line in [0, 1, 2, 6] {
        let old = super::stable_markdown_layout_context(&previous, line);
        assert!(old.is_some());
        assert_eq!(old, super::stable_markdown_layout_context(&current, line));
    }
}

#[test]
fn syntax_reparse_invalidates_changed_references_and_neighbor_geometry() {
    let before = "[reference][target]\n\nplain text\n\n[target]: first.png\n";
    let after = before.replace("first.png", "second.png");
    let previous = markdown::parse_decorations(before);
    let current = markdown::parse_decorations(&after);
    assert_ne!(
        super::stable_markdown_layout_context(&previous, 0),
        super::stable_markdown_layout_context(&current, 0)
    );
    let previous = markdown::parse_decorations("plain\nneighbor\n");
    let current = markdown::parse_decorations("# heading\nneighbor\n");
    assert_ne!(
        super::stable_markdown_layout_context(&previous, 1),
        super::stable_markdown_layout_context(&current, 1)
    );
    let table = markdown::parse_decorations("| A | B |\n| --- | --- |\n| C | D |\n");
    assert!(super::stable_markdown_layout_context(&table, 0).is_none());
    let code = markdown::parse_decorations("```\ncode\n```\n");
    assert!(super::stable_markdown_layout_context(&code, 1).is_none());
}

#[test]
fn syntax_reparse_reuses_context_after_line_insertion_without_reusing_edited_text() {
    let before = markdown::parse_decorations("start\n\nparagraph\n\nend\n");
    let after = markdown::parse_decorations("new\nstart\n\nparagraph\n\nend\n");
    let new_line = super::shift_line_after_transfer(2, 0, 1, 2);
    assert_eq!(new_line, 3);
    assert_eq!(
        super::stable_markdown_layout_context(&before, 2),
        super::stable_markdown_layout_context(&after, new_line)
    );
}

#[test]
fn stable_layout_restore_ignores_candidate_at_new_line_count() {
    let mut layout = vec![None, None];
    super::restore_stable_layout_lines(&mut layout, [(1, "kept"), (2, "stale")]);
    assert_eq!(layout, vec![None, Some("kept")]);
}

#[test]
fn undo_group_breaks_at_space_or_punctuation_not_each_letter() {
    assert!(!super::typing_starts_undo_group("a"));
    assert!(!super::typing_starts_undo_group("中"));
    assert!(super::typing_starts_undo_group(" "));
    assert!(super::typing_starts_undo_group("."));
}

use std::path::{Path, PathBuf};

use super::{
    EditorView, LazyMarkdownDecorations, SparseLineGeometry, classify_file_kind_for_bytes,
    compute_incremental_markdown_decorations, edit_may_change_leading_indent,
    editor_can_start_content_edit, editor_is_read_only, heading_matches_anchor,
    line_display_transfer_line_bounds, markdown_plain_structural_edit_is_safe,
    markdown_syntax_expansion_allowed, markdown_table_cell_from_paste, markdown_table_from_tsv,
    new_lazy_markdown_decorations, normalize_ordered_list_numbers_in_buffer,
    normalize_pasted_newlines, ordered_list_near_line, parse_lazy_markdown_range,
    resolve_markdown_target_path, should_use_lazy_markdown_reparse, split_external_paths,
    split_markdown_target, text_tab_is_dirty, unique_import_path,
};
use crate::buffer::Buffer;
use crate::markdown::{BlockType, parse_decorations};

#[test]
fn pasted_text_normalizes_all_newline_conventions() {
    assert_eq!(normalize_pasted_newlines("1\r2"), "1\n2");
    assert_eq!(normalize_pasted_newlines("1\r\n2"), "1\n2");
    assert_eq!(normalize_pasted_newlines("1\r2\n3\r\n4"), "1\n2\n3\n4");
    assert!(matches!(
        normalize_pasted_newlines("1\n2"),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn ordered_list_normalization_is_limited_to_the_deleted_line_neighborhood() {
    let decorations = parse_decorations("plain\nplain\nplain\n1. first\n3. second");

    assert!(!ordered_list_near_line(&decorations, 1));
    assert!(ordered_list_near_line(&decorations, 2));
    assert!(ordered_list_near_line(&decorations, 3));
}

#[test]
fn rectangular_tsv_becomes_a_markdown_table() {
    assert_eq!(
        markdown_table_from_tsv("Name\tValue\nAlpha\t1\nBeta\t2\n").as_deref(),
        Some("| Name | Value |\n| --- | --- |\n| Alpha | 1 |\n| Beta | 2 |")
    );
    assert_eq!(
        markdown_table_from_tsv("A|B\tC\\D\n1\t2").as_deref(),
        Some("| A\\|B | C\\D |\n| --- | --- |\n| 1 | 2 |")
    );
}

#[test]
fn ambiguous_tabbed_text_stays_plain() {
    assert_eq!(markdown_table_from_tsv("label\tvalue"), None);
    assert_eq!(markdown_table_from_tsv("A\tB\n1"), None);
    assert_eq!(markdown_table_from_tsv("one column\nsecond row"), None);
}

#[test]
fn table_cell_paste_preserves_the_cell_boundary() {
    assert_eq!(
        markdown_table_cell_from_paste("first\nsecond|third\\four"),
        "first<br>second\\|third\\four"
    );
    assert_eq!(
        markdown_table_cell_from_paste(r"already\|escaped"),
        r"already\|escaped"
    );
    assert_eq!(markdown_table_cell_from_paste("A\tB\n1\t2"), "A\tB<br>1\t2");
}

#[test]
fn source_mode_preserves_every_markdown_source_byte_and_uses_identity_maps() {
    use super::FileKind;

    let source = "---\ntitle: 文🙂\ntags:\n  - one\n---\n# Heading **bold**\n> quote\n- [x] task\n| a | b |\n| --- | --- |\n| $x+y$ | first<br>second |\n![image](image.png) [link](note.md)\n```mermaid\ngraph TD\n  A --> B\n```\n$$\nx+y\n$$\n~~strike~~ ==mark== `code` <u>text</u>\ninline $x+y$ first<br>second &amp; :rocket: ^super^ ~sub~ [^note]\n[^note]: Footnote\n";
    let rendered = super::parse_decorations_for_file_kind(source, &FileKind::Markdown);
    let decorations =
        super::source_markdown_presentation(Vec::new(), &rendered, None, 0..rendered.len());
    let buffer = crate::buffer::Buffer::from_text(source);
    assert_eq!(decorations.len(), buffer.line_count());
    for (line, decoration) in decorations.iter().enumerate() {
        if matches!(
            rendered[line].block_type,
            BlockType::Heading(_)
                | BlockType::UnorderedList
                | BlockType::OrderedList
                | BlockType::TaskList(_)
        ) {
            assert_eq!(decoration.block_type, rendered[line].block_type);
            assert_eq!(decoration.inline_spans, rendered[line].inline_spans);
            assert_eq!(decoration.syntax_ranges, rendered[line].syntax_ranges);
        }
        if matches!(
            rendered[line].block_type,
            BlockType::CodeBlock | BlockType::CodeBlockFence | BlockType::Table
        ) {
            assert_eq!(decoration.block_type, BlockType::Normal);
        }
        assert!(decoration.table_info.is_none());
        assert!(decoration.front_matter.is_none());
        assert!(decoration.image_path.is_none());
        let text = buffer.line_content(line);
        let mut active_ranges = vec![1..1];
        super::helpers::expand_source_syntax(true, text.len(), &mut active_ranges);
        let (display, d2b, b2d, collapsed) = super::helpers::build_display_text(
            text,
            decoration,
            &active_ranges,
            false,
            None,
            0,
            0,
            0,
            0,
            0,
            1.0,
            1.0,
            1.0,
        );
        assert_eq!(display, text, "line {line}");
        assert_eq!(d2b, (0..text.len()).collect::<Vec<_>>());
        assert_eq!(b2d, (0..=text.len()).collect::<Vec<_>>());
        assert!(!collapsed);
        for offset in (0..=text.len()).filter(|offset| text.is_char_boundary(*offset)) {
            assert_eq!(
                super::helpers::buffer_to_display_offset(&b2d, offset),
                offset
            );
            if offset < text.len() {
                assert_eq!(d2b[offset], offset);
            }
        }
    }

    assert!(
        rendered
            .iter()
            .any(|decoration| decoration.table_info.is_some())
    );
    assert_eq!(buffer.text(), source);
    assert!(
        decorations
            .iter()
            .any(|row| row.block_type == BlockType::Heading(1))
    );
    assert!(decorations.iter().any(|row| !row.inline_spans.is_empty()));
}

#[test]
fn source_markdown_incremental_projection_keeps_unaffected_styles_and_parser_context() {
    let before =
        "# Heading **bold**\n\ntext here\n\n```rust\n\n# not a heading\n\n```\n\n- [x] task\n";
    let after = before.replacen("text here", "text *here*\nnext", 1);
    let old = parse_decorations(before);
    let previous = super::source_markdown_presentation(Vec::new(), &old, None, 0..old.len());
    let heading_spans = previous[0].inline_spans.as_ptr();
    let old_buffer = Buffer::from_text(before);
    let start = before.find("text here").unwrap();
    let range = start..start + "text here".len();
    let inserted = "text *here*\nnext";
    let (start_line, old_end_line_exclusive, new_end_line_exclusive) =
        line_display_transfer_line_bounds(&old_buffer, &range, inserted);
    let buffer = Buffer::from_text(&after);
    let (canonical, parsed) = compute_incremental_markdown_decorations(
        old,
        &buffer,
        new_end_line_exclusive,
        old_end_line_exclusive,
        start_line,
        new_end_line_exclusive,
        after.len() as isize - before.len() as isize,
    )
    .expect("local edit uses incremental Markdown parsing");
    let transfer = super::PendingLineDisplayTransfer {
        cached_lines: Vec::new(),
        folded_anchor_offsets: Vec::new(),
        folded_image_anchor_offsets: Vec::new(),
        fit_width_image_anchor_offsets: Vec::new(),
        start_line,
        replaced_start_line: !range.is_empty()
            && range.start <= old_buffer.line_start(start_line)
            && range.end >= old_buffer.line_end(start_line),
        replaced_start_offset: range.start,
        replaced_end_offset: range.end,
        inserted_len: inserted.len(),
        fold_line_swap: None,
        old_end_line_exclusive,
        new_end_line_exclusive,
        dirty_start_line: parsed.start,
        dirty_end_line_exclusive: parsed.end,
        markdown_plain_decoration_transfer: false,
        force_full_markdown_reparse: false,
        byte_delta: after.len() as isize - before.len() as isize,
    };
    let presentation =
        super::source_markdown_presentation(previous, &canonical, Some(&transfer), parsed);
    let full = parse_decorations(&after);
    assert_eq!(canonical, full);
    assert_eq!(
        presentation,
        super::source_markdown_presentation(Vec::new(), &full, None, 0..full.len())
    );
    assert_eq!(presentation[0].inline_spans.as_ptr(), heading_spans);
    let code_line = (0..buffer.line_count())
        .find(|&line| buffer.line_content(line) == "# not a heading")
        .unwrap();
    assert_eq!(canonical[code_line].block_type, BlockType::CodeBlock);
    assert_eq!(presentation[code_line].block_type, BlockType::Normal);
    // The canonical cache must still reject a partial parse inside a fence,
    // even though the presentation rows have no code-block role.
    assert!(
        compute_incremental_markdown_decorations(
            canonical,
            &buffer,
            code_line + 1,
            code_line + 1,
            code_line,
            code_line + 1,
            0,
        )
        .is_err()
    );
}

#[test]
fn source_markdown_lazy_projection_updates_only_parsed_rows() {
    let source = format!(
        "# Leading **heading**\n\n{}\n```mermaid\n{}\n```\n\n# Trailing *heading*\n",
        "plain\n\n".repeat(400),
        "# raw code\n\n".repeat(200)
    );
    let buffer = Buffer::from_text(&source);
    let (mut canonical, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());
    let initial = parse_lazy_markdown_range(&buffer, &mut canonical, &mut lazy, 0..1).unwrap();
    let previous = super::source_markdown_presentation(Vec::new(), &canonical, None, initial);
    let spans = previous[0].inline_spans.as_ptr();
    let code_line = (0..buffer.line_count())
        .find(|&line| buffer.line_content(line) == "# raw code")
        .unwrap()
        + 150;
    let parsed =
        parse_lazy_markdown_range(&buffer, &mut canonical, &mut lazy, code_line..code_line + 1)
            .unwrap();
    assert!(parsed.start > 0);
    let presentation = super::source_markdown_presentation(previous, &canonical, None, parsed);
    assert_eq!(presentation[0].inline_spans.as_ptr(), spans);
    assert_eq!(canonical[code_line].block_type, BlockType::CodeBlock);
    assert_eq!(presentation[code_line].block_type, BlockType::Normal);
    assert!(
        parse_lazy_markdown_range(&buffer, &mut canonical, &mut lazy, code_line..code_line + 1)
            .is_none()
    );
    assert_eq!(
        presentation,
        super::source_markdown_presentation(Vec::new(), &canonical, None, 0..canonical.len())
    );
}

#[test]
fn reading_mode_is_read_only_and_keeps_markdown_syntax_folded() {
    assert!(editor_is_read_only(false, true));
    assert!(!markdown_syntax_expansion_allowed(false, true));

    assert!(editor_is_read_only(true, false));
    assert!(!markdown_syntax_expansion_allowed(true, false));

    assert!(!editor_is_read_only(false, false));
    assert!(markdown_syntax_expansion_allowed(false, false));

    assert!(editor_can_start_content_edit(false, true));
    assert!(!editor_can_start_content_edit(true, true));
    assert!(!editor_can_start_content_edit(false, false));
}

#[test]
fn fs_rename_events_preserve_old_and_new_paths() {
    use notify::EventKind;
    use notify::event::{ModifyKind, RenameMode};

    let both = notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path("/workspace/old.md".into())
        .add_path("/workspace/new.md".into());
    assert_eq!(
        EditorView::fs_rename_mappings(&[both]),
        vec![("/workspace/old.md".into(), "/workspace/new.md".into())]
    );

    let from = notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::From)))
        .add_path("/workspace/old-dir".into())
        .set_tracker(7);
    let to = notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To)))
        .add_path("/workspace/new-dir".into())
        .set_tracker(7);
    assert_eq!(
        EditorView::fs_rename_mappings(&[from, to]),
        vec![("/workspace/old-dir".into(), "/workspace/new-dir".into())]
    );
}

#[test]
fn file_structure_events_force_sidebar_refresh() {
    use notify::EventKind;
    use notify::event::{CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode};

    for event in [
        notify::Event::new(EventKind::Create(CreateKind::File)),
        notify::Event::new(EventKind::Remove(RemoveKind::File)),
        notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both))),
        notify::Event::new(EventKind::Any),
    ] {
        assert!(EditorView::fs_events_require_structure_refresh(&[event]));
    }

    let content_write =
        notify::Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Content)));
    assert!(!EditorView::fs_events_require_structure_refresh(&[
        content_write,
    ]));
}

#[test]
fn binary_detection_wins_over_code_like_extensions() {
    assert_eq!(
        classify_file_kind_for_bytes(Path::new("module.wasm"), b"\0asm\x01\0\0\0"),
        super::FileKind::Binary
    );
    assert_eq!(
        classify_file_kind_for_bytes(Path::new("module.wat"), b"(module)"),
        super::FileKind::Text
    );
    assert_eq!(
        classify_file_kind_for_bytes(Path::new("schema.fbs"), b"table User {}"),
        super::FileKind::Text
    );
}

#[test]
fn markdown_extensions_include_mdx() {
    for path in ["note.md", "note.markdown", "note.mdx", "NOTE.MDX"] {
        assert_eq!(
            classify_file_kind_for_bytes(Path::new(path), b"# document"),
            super::FileKind::Markdown,
            "{path}",
        );
    }
}

#[test]
fn external_drop_splits_markdown_files_from_attachments() {
    let paths = [
        "note.md",
        "guide.MARKDOWN",
        "page.mdx",
        "image.png",
        "data.pdf",
    ]
    .map(PathBuf::from);
    let (markdown, attachments) = split_external_paths(&paths);
    assert_eq!(
        markdown,
        ["note.md", "guide.MARKDOWN", "page.mdx"].map(PathBuf::from)
    );
    assert_eq!(attachments, ["image.png", "data.pdf"].map(PathBuf::from));
}

#[test]
fn indent_guide_step_cache_only_invalidates_for_leading_whitespace_edits() {
    let buffer = Buffer::from_text("fn main() {\n    println!(\"ok\");\n}\n");
    let body_offset = buffer.line_start(1) + 8;
    assert!(!edit_may_change_leading_indent(
        &buffer,
        &(body_offset..body_offset + 1),
        "x",
    ));

    let indent_end = buffer.line_start(1) + 4;
    assert!(edit_may_change_leading_indent(
        &buffer,
        &(buffer.line_start(1)..indent_end),
        "  ",
    ));
    assert!(edit_may_change_leading_indent(
        &buffer,
        &(indent_end..indent_end),
        "\t",
    ));
    assert!(edit_may_change_leading_indent(
        &buffer,
        &(body_offset..body_offset),
        "\n",
    ));
    assert!(edit_may_change_leading_indent(
        &buffer,
        &(buffer.line_end(0)..buffer.line_start(2)),
        "",
    ));
}

#[test]
fn local_history_transaction_records_multiple_buffer_edits() {
    let mut buffer = Buffer::from_text("alpha\nbeta\n");
    buffer.begin_edit_recording();
    buffer.insert(0, "X");
    buffer.replace(7..11, "B");
    let edits = buffer.finish_edit_recording();

    let before = super::EditorSnapshot {
        text: "alpha\nbeta\n".to_string(),
        cursor_offset: 0,
        cursor_anchor: 0,
        scroll_offset: 0.0,
        extra_cursors: Vec::new(),
    };
    let after = super::EditorSnapshot {
        text: buffer.text().to_string(),
        cursor_offset: buffer.len(),
        cursor_anchor: buffer.len(),
        scroll_offset: 10.0,
        extra_cursors: Vec::new(),
    };
    let mut history = super::history_store::TabHistory::default();
    history.push_undo_transaction(
        edits,
        super::history_store::SnapshotViewState::from(&before),
        super::history_store::SnapshotViewState::from(&after),
        false,
    );
    assert_eq!(history.take_undo(&after), Some(before.clone()));
    assert_eq!(history.take_redo(&before), Some(after));
}

#[test]
fn vertical_navigation_keeps_front_matter_delimiters_but_skips_table_separators() {
    for source in [
        "---\nenabled: true\n---\nBody",
        "---\nenabled: true\n...\nBody",
        "-\nenabled: true\n-\nBody",
        "| Key | Value |\n| --- | --- |\n| flag | true |",
    ] {
        let buffer = Buffer::from_text(source);
        let decorations = parse_decorations(source);
        let table = decorations[0].table_info.as_ref().unwrap();
        let separator_line = if table.is_front_matter { 2 } else { 1 };
        for downward in [true, false] {
            let start_line = if downward {
                separator_line - 1
            } else {
                separator_line + 1
            };
            let mut cursor = crate::cursor::Cursor::new();
            cursor.move_to(buffer.line_start(start_line) + 1, &buffer);
            if downward {
                cursor.move_down(&buffer);
            } else {
                cursor.move_up(&buffer);
            }
            assert_eq!(buffer.offset_to_line_col(cursor.offset).0, separator_line);
            let landed = cursor;
            if let Some(offset) =
                super::table_separator_skip_offset(&buffer, &decorations, cursor.offset, downward)
            {
                cursor.move_to(offset, &buffer);
            }
            if table.is_front_matter {
                assert_eq!(cursor, landed, "delimiter stays focusable: {source}");
            } else {
                let expected_line = if downward { 2 } else { 0 };
                assert_eq!(buffer.offset_to_line_col(cursor.offset), (expected_line, 1));
            }
        }
    }
}

#[test]
fn front_matter_sparse_fold_geometry_skips_entire_block_before_hidden_rows_are_shaped() {
    let source = format!(
        "---\nbody: |-\n{}---\nBody\n{}",
        "  scalar row\n".repeat(1200),
        "paragraph\n".repeat(3000)
    );
    let buffer = Buffer::from_text(&source);
    let decorations = parse_decorations(&source);
    let range = super::fold::front_matter_fold_range(&decorations, 0).unwrap();
    let mut geometry = SparseLineGeometry::default();
    geometry.reset(buffer.line_count(), 20.0);
    // Opener, summary row, and closer keep measured height; interior YAML collapses.
    let hidden = super::fold::front_matter_fold_hidden_rows(&range);
    for line in hidden.clone() {
        geometry.set_measured_height(line, 0.0);
    }
    assert_eq!(geometry.y_offset(range.end, 8.0), 68.0);
    assert_eq!(geometry.line_at_y(27.9, 8.0), 0);
    assert_eq!(geometry.line_at_y(28.0, 8.0), 1);
    assert_eq!(geometry.line_at_y(48.0, 8.0), range.end - 1);
    geometry.clear_range_preserving_fold(0..range.end, Some(hidden));
    assert_eq!(geometry.y_offset(range.end, 8.0), 68.0);
    assert_eq!(geometry.line_at_y(48.0, 8.0), range.end - 1);
    geometry.clear_range_preserving_fold(range.clone(), None);
    assert_eq!(
        geometry.y_offset(range.end, 8.0),
        8.0 + range.end as f64 * 20.0
    );
    assert_eq!(buffer.text(), source);
}

#[test]
fn sparse_line_geometry_roundtrips_measured_heights_across_blocks() {
    let mut geometry = SparseLineGeometry::default();
    geometry.reset(2_000_001, 20.0);
    geometry.set_measured_height(10, 40.0);
    geometry.set_measured_height(300, 10.0);
    geometry.set_measured_height(1_999_999, 60.0);

    assert_eq!(geometry.y_offset(10, 8.0), 208.0);
    assert_eq!(geometry.y_offset(11, 8.0), 248.0);
    assert_eq!(geometry.y_offset(301, 8.0), 6_038.0);
    assert_eq!(geometry.line_at_y(6_037.9, 8.0), 300);
    assert_eq!(geometry.line_at_y(6_038.0, 8.0), 301);

    let last_line_y = geometry.y_offset(1_999_999, 8.0);
    assert_eq!(geometry.line_at_y(last_line_y, 8.0), 1_999_999);
    assert_eq!(geometry.line_at_y(last_line_y + 59.9, 8.0), 1_999_999);

    geometry.clear_range(300..301);
    assert_eq!(geometry.y_offset(301, 8.0), 6_048.0);
}

#[test]
fn sparse_line_geometry_splices_measured_heights_around_structural_edits() {
    let mut geometry = SparseLineGeometry::default();
    geometry.reset(8, 20.0);
    geometry.set_measured_height(1, 30.0);
    geometry.set_measured_height(3, 40.0);
    geometry.set_measured_height(6, 50.0);

    geometry.splice_lines(3, 4, 5, 9, 20.0);

    assert_eq!(geometry.measured_deltas.get(&1), Some(&10.0));
    assert!(!geometry.measured_deltas.contains_key(&3));
    assert_eq!(geometry.measured_deltas.get(&7), Some(&30.0));
    assert_eq!(geometry.y_offset(8, 0.0), 200.0);

    geometry.splice_lines(3, 5, 4, 8, 20.0);
    assert_eq!(geometry.measured_deltas.get(&1), Some(&10.0));
    assert_eq!(geometry.measured_deltas.get(&6), Some(&30.0));
    assert_eq!(geometry.y_offset(7, 0.0), 180.0);

    let mut uninitialized = SparseLineGeometry::default();
    uninitialized.splice_lines(0, 1, 2, 9, 20.0);
    assert_eq!(uninitialized.line_count, 9);
    assert_eq!(uninitialized.default_height, 20.0);
    assert!(uninitialized.measured_deltas.is_empty());
}

#[test]
fn long_document_splices_keep_measured_context_and_fold_heights_stable() {
    let mut geometry = SparseLineGeometry::default();
    geometry.reset(2_000_000, 24.0);
    geometry.set_measured_height(999_995, 144.0);
    geometry.set_measured_height(999_996, 0.0);
    geometry.set_measured_height(1_000_004, 72.0);
    let cursor_top = geometry.y_offset(1_000_000, 8.0);
    let suffix_top = geometry.y_offset(1_000_005, 8.0);
    geometry.splice_lines(1_000_000, 1_000_001, 1_000_002, 2_000_001, 24.0);
    assert_eq!(geometry.y_offset(1_000_000, 8.0), cursor_top);
    assert_eq!(geometry.y_offset(1_000_006, 8.0), suffix_top + 24.0);
    assert_eq!(geometry.measured_deltas[&999_996], -24.0);
    geometry.splice_lines(1_000_000, 1_000_002, 1_000_001, 2_000_000, 24.0);
    assert_eq!(geometry.y_offset(1_000_000, 8.0), cursor_top);
    assert_eq!(geometry.y_offset(1_000_005, 8.0), suffix_top);
}

/// Drives `compute_incremental_markdown_decorations` for an `old -> new`
/// edit derived from the byte-level diff of the two texts, then asserts the
/// incremental result is byte-for-byte identical (via `Debug`) to a full
/// `parse_decorations` of the new text. Returns `true` when the incremental
/// path was taken (it may legitimately bail, in which case the test only
/// checks that the caller would fall back to a full parse).
fn assert_incremental_matches_full(old_text: &str, new_text: &str) -> bool {
    let prefix = old_text
        .bytes()
        .zip(new_text.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let max_suffix = old_text.len().min(new_text.len()) - prefix;
    let suffix = old_text
        .bytes()
        .rev()
        .zip(new_text.bytes().rev())
        .take_while(|(a, b)| a == b)
        .take(max_suffix)
        .count();

    let replaced_range = prefix..(old_text.len() - suffix);
    let inserted_text = &new_text[prefix..(new_text.len() - suffix)];

    let old_buffer = Buffer::from_text(old_text);
    let (start_line, old_end_line_exclusive, new_end_line_exclusive) =
        line_display_transfer_line_bounds(&old_buffer, &replaced_range, inserted_text);

    let new_buffer = Buffer::from_text(new_text);
    let old_decorations = parse_decorations(old_text);
    let byte_delta = new_text.len() as isize - old_text.len() as isize;

    let incremental = compute_incremental_markdown_decorations(
        old_decorations,
        &new_buffer,
        new_end_line_exclusive,
        old_end_line_exclusive,
        start_line,
        new_end_line_exclusive,
        byte_delta,
    );

    match incremental {
        Ok((result, _)) => {
            let full = parse_decorations(new_text);
            assert_eq!(
                format!("{result:#?}"),
                format!("{full:#?}"),
                "incremental decorations diverged from full parse for edit\nOLD:\n{old_text}\nNEW:\n{new_text}"
            );
            true
        }
        Err(_) => false,
    }
}

#[test]
fn incremental_markdown_matches_full_for_inline_edit() {
    assert!(assert_incremental_matches_full(
        "# Title\n\npara one\npara two\n\nmore\n",
        "# Title\n\npara **one**\npara two\n\nmore\n",
    ));
}

#[test]
fn incremental_list_recovery_matches_full_parse_when_typing_or_removing_empty_items() {
    for (old, new) in [
        (
            "intro\n\n- abc\n- [x] abc\n-\n\noutro\n",
            "intro\n\n- abc\n- [x] abc\n- \n\noutro\n",
        ),
        (
            "intro\n\n1. [ ] abc\n2.\n\noutro\n",
            "intro\n\n1. [ ] abc\n2. \n\noutro\n",
        ),
        (
            "intro\n\n> - [X] abc\n> - \n\noutro\n",
            "intro\n\n> - [X] abc\n> -\n\noutro\n",
        ),
    ] {
        assert!(
            assert_incremental_matches_full(old, new),
            "{old:?} -> {new:?}"
        );
        assert!(
            assert_incremental_matches_full(new, old),
            "{new:?} -> {old:?}"
        );
    }
}

#[test]
fn lazy_list_recovery_matches_full_parse_across_chunk_boundaries() {
    let padding = "paragraph\n\n".repeat(super::LARGE_MARKDOWN_CHUNK_LINES / 2 - 1);
    let source = format!("{padding}- abc\n- [x] **done**\n- \n\n1. [ ] task\n2. \n\noutro\n");
    let buffer = Buffer::from_text(&source);
    let full = parse_decorations(&source);
    let (mut lazy_rows, mut lazy) = super::new_lazy_markdown_decorations(buffer.line_count());
    for line in (0..buffer.line_count()).rev() {
        if matches!(buffer.line_content(line), "- [x] **done**" | "1. [ ] task") {
            super::parse_lazy_markdown_range(&buffer, &mut lazy_rows, &mut lazy, line..line + 1);
            assert_eq!(lazy_rows[line], full[line], "line {line}");
            assert_eq!(lazy_rows[line + 1], full[line + 1], "line {}", line + 1);
            assert!(matches!(lazy_rows[line].block_type, BlockType::TaskList(_)));
        }
    }
}

#[test]
fn task_checkbox_edits_target_the_marker_not_checkbox_text_in_content() {
    for (source, expected) in [
        ("- [x] item [ ]", "- [ ] item [ ]"),
        ("- [X] item", "- [ ] item"),
        ("  * [ ] item [x]", "  * [x] item [x]"),
        ("1. [x] item", "1. [ ] item"),
        ("> 12) [ ] 项目", "> 12) [x] 项目"),
        ("-\t[X]\titem", "-\t[ ]\titem"),
    ] {
        let (range, replacement) = super::task_checkbox_edit(source).unwrap();
        let mut result = source.to_string();
        result.replace_range(range, replacement);
        assert_eq!(result, expected, "{source:?}");
    }
    for source in ["text [ ]", "1.[x] text", "- [x]not a task"] {
        assert!(super::task_checkbox_edit(source).is_none());
    }
    assert_eq!(super::EditorView::detect_block_prefix_len("1. [x] done"), 7);
    assert_eq!(super::EditorView::detect_block_prefix_len("* [X] done"), 6);
    for (source, expected) in [
        ("- [x] item", "- [ ] "),
        ("*\t[X]\titem", "*\t[ ] "),
        ("9. [ ] item", "10. [ ] "),
        ("9)\t[x] item", "10)\t[ ] "),
    ] {
        assert_eq!(super::task_list_continuation(source).unwrap().0, expected);
    }
}

#[test]
fn incremental_markdown_refreshes_strikethrough_when_delimiter_closes() {
    assert!(assert_incremental_matches_full(
        "before\n\n~~1~\n\nafter\n",
        "before\n\n~~1~~\n\nafter\n",
    ));
}

#[test]
fn incremental_markdown_keeps_adjacent_invalid_strikethrough_lines_isolated() {
    assert!(assert_incremental_matches_full(
        "before\n\n~~1 ~~\n~~ 1~\n\nafter\n",
        "before\n\n~~1 ~~\n~~ 1~~\n\nafter\n",
    ));
}

#[test]
fn markdown_plain_transfer_rejects_edits_on_lines_with_inline_delimiters() {
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking(" ", "**生态改进：**"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking("内容", "~~~~"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking("text", "**"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking(" ", "*重点：*"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking(" ", "~~删除：~~"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking(" ", "#title"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking("x", ">quote"));
    assert!(super::markdown_plain_edit_can_change_inline_delimiter_flanking("x", "a|b"));
    assert!(
        super::markdown_plain_edit_can_change_inline_delimiter_flanking("高", "**生态改进：** ")
    );
    assert!(!super::markdown_plain_edit_can_change_inline_delimiter_flanking(" ", "普通文本"));
}

#[test]
fn incremental_markdown_matches_full_for_heading_edit() {
    assert!(assert_incremental_matches_full(
        "intro\n\n## Section\n\nbody text here\n\noutro\n",
        "intro\n\n### Section\n\nbody text here\n\noutro\n",
    ));
}

#[test]
fn discontinuous_ordered_markers_remain_indentable_without_reclassifying_code() {
    let source = "intro\n3. three\n9. nine";
    let rows = parse_decorations(source);
    for line in 1..3 {
        assert_eq!(
            super::list_indent_width_for_source(&rows[line], source.lines().nth(line).unwrap()),
            Some(3)
        );
    }
    let source = "```text\n3. literal\n```";
    let rows = parse_decorations(source);
    assert_eq!(
        super::list_indent_width_for_source(&rows[1], "3. literal"),
        None
    );
}

#[test]
fn incremental_markdown_tracks_neighboring_block_changes() {
    let mut incremental_cases = 0;
    for newline in ["\n", "\r\n"] {
        for (before, after) in [
            (
                "> | A | B |\n> | --- | --- |\n> | one | two |",
                "> | A | B |\n> | --- | --- |\n| one | two |",
            ),
            (
                "| A | B |\n| --- | --- |\n| one | two |",
                "| A | B |\n| --- | --- |\n> | one | two |",
            ),
            (
                "```text\nplain\n```\n\n~~~~\ncode\n~~~~",
                "```text\n~~~~\n```\n\n~~~~\ncode\n~~~~",
            ),
            ("cate\n---", "cate\n\n---"),
            ("cate\n---", "---\ncate\n---"),
            ("---\ncate\n---", "---\n\ncate\n---"),
            ("#plain\nsecond\n--", "#plain\nsecond\n---"),
            ("- first\n  second\n  ==", "- first\n  second\n  ==="),
            ("> [!NOTE]\n> body", "> [!NOTE] title\n> body"),
            (
                "<div>\n| A | B |\n| -- | -- |\n</div>",
                "<div>\n| A | B |\n| --- | --- |\n</div>",
            ),
            ("> first\n> second\n> ==", "> first\n> second\n> ==="),
            (
                "```text\n- literal\n  x\n```",
                "```text\n- literal\n  - \n```",
            ),
            (
                "<pre>\n- literal\n  x\n</pre>",
                "<pre>\n- literal\n  - \n</pre>",
            ),
        ] {
            let before = format!("intro\n\n{before}\n\noutro\n").replace('\n', newline);
            let after = format!("intro\n\n{after}\n\noutro\n").replace('\n', newline);
            incremental_cases += usize::from(assert_incremental_matches_full(&before, &after));
            incremental_cases += usize::from(assert_incremental_matches_full(&after, &before));
        }
    }
    assert!(incremental_cases > 0);
}

#[test]
fn incremental_markdown_matches_full_for_newline_insertion() {
    assert!(assert_incremental_matches_full(
        "alpha\n\nfirst line\n\nbeta\n\ngamma\n",
        "alpha\n\nfirst\nline\n\nbeta\n\ngamma\n",
    ));
}

#[test]
fn incremental_markdown_matches_full_for_line_deletion() {
    assert!(assert_incremental_matches_full(
        "alpha\n\none\ntwo\nthree\n\nbeta\n",
        "alpha\n\none\nthree\n\nbeta\n",
    ));
}

#[test]
fn incremental_markdown_matches_full_for_list_edit() {
    assert!(assert_incremental_matches_full(
        "intro\n\n- one\n- two\n- three\n\nend\n",
        "intro\n\n- one\n- two two\n- three\n\nend\n",
    ));
}

#[test]
fn incremental_markdown_matches_full_when_third_level_list_space_is_typed() {
    assert!(assert_incremental_matches_full(
        "- A\n  - B\n    -\n",
        "- A\n  - B\n    - \n",
    ));
}

#[test]
fn global_markdown_edits_bypass_lazy_chunk_parsing() {
    assert!(should_use_lazy_markdown_reparse(
        super::LARGE_MARKDOWN_MIN_LINES,
        false,
    ));
    assert!(!should_use_lazy_markdown_reparse(
        super::LARGE_MARKDOWN_MIN_LINES,
        true,
    ));
}

#[test]
fn lazy_markdown_keeps_context_for_long_fenced_code_blocks() {
    let mut lines = vec!["```markdown".to_string()];
    for line in 1..2_301 {
        lines.push(match line {
            767 => String::new(),
            800 => "# not a heading".to_string(),
            _ => "plain code".to_string(),
        });
    }
    lines.push("```".to_string());
    let buffer = Buffer::from_text(&lines.join("\n"));
    let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());

    let parsed_range = parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 800..801)
        .expect("lazy range parsed");
    assert!(parsed_range.contains(&800));
    assert_eq!(decorations[800].block_type, BlockType::CodeBlock);
}

#[test]
fn lazy_markdown_keeps_rule_delimited_text_plain_across_chunks() {
    for newline in ["\n", "\r\n"] {
        for start in [
            super::LARGE_MARKDOWN_CHUNK_LINES - 1,
            super::LARGE_MARKDOWN_CHUNK_LINES,
        ] {
            let mut lines = vec![""; start];
            lines.extend(["---", "cate", "---", "", "after"]);
            let source = lines.join(newline);
            let buffer = Buffer::from_text(&source);
            let full = parse_decorations(&source);
            let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());
            parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, start + 1..start + 2)
                .expect("rule-delimited paragraph parsed");
            assert_eq!(decorations[start + 1].block_type, BlockType::Normal);
            for line in start..start + 3 {
                assert_eq!(decorations[line], full[line], "line {line}");
            }
        }
    }
}

#[test]
fn lazy_markdown_keeps_context_for_long_multiline_emphasis() {
    let mut lines = vec!["*opening".to_string()];
    lines.extend((0..700).map(|line| format!("middle {line}")));
    lines.extend(["closing*".to_string(), String::new(), "after".to_string()]);
    let source = lines.join("\n");
    let buffer = Buffer::from_text(&source);
    let full = parse_decorations(&source);
    let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());

    let parsed = parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 600..601)
        .expect("long paragraph parsed");
    assert_eq!(parsed.start, 0);
    assert!(parsed.end > 600);
    for line in parsed {
        assert_eq!(decorations[line], full[line], "line {line}");
    }
}

fn assert_lazy_front_matter_matches_full(source: &str, requested: std::ops::Range<usize>) {
    let buffer = Buffer::from_text(source);
    let full = parse_decorations(source);
    let span = super::leading_front_matter_line_range(&buffer).unwrap();
    let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());
    let parsed = parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, requested)
        .expect("frontmatter parsed");
    assert_eq!(parsed.start, 0);
    assert!(parsed.end >= span.end);
    for line in span.clone() {
        assert_eq!(
            format!("{:?}", decorations[line]),
            format!("{:?}", full[line]),
            "line {line}"
        );
    }
    assert!(parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 0..1).is_none());
    parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 0..buffer.line_count());
    assert_eq!(format!("{decorations:#?}"), format!("{full:#?}"));
    assert!(
        parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 0..buffer.line_count())
            .is_none()
    );
}

#[test]
fn lazy_front_matter_does_not_leak_code_or_reference_context_into_body() {
    for newline in ["\n", "\r\n"] {
        let source = "---\ndescription: |\n  ```\n\n  [hidden]: https://hidden.example\n\n---\n\n# Body\n\n[label][hidden]".replace('\n', newline);
        assert_lazy_front_matter_matches_full(&source, 8..9);
        let buffer = Buffer::from_text(&source);
        let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());
        parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 8..buffer.line_count());
        assert_eq!(decorations[8].block_type, BlockType::Heading(1));
        assert!(
            decorations[10]
                .inline_spans
                .iter()
                .all(|span| span.kind != crate::markdown::InlineKind::Link)
        );
    }
}

#[test]
fn lazy_markdown_front_matter_keeps_blanks_inside_scalar_and_list() {
    let mut lines = vec!["---".to_string(), "description: |".to_string()];
    for line in 0..145 {
        lines.push(if matches!(line, 30 | 70 | 130) {
            String::new()
        } else {
            format!("  scalar {line}")
        });
    }
    lines.extend(
        [
            "  ---",
            "items:",
            "  - first",
            "",
            "  - true",
            "enabled: TRUE",
            "---",
            "",
            "# Body",
            "",
            "text",
        ]
        .map(str::to_string),
    );
    assert_lazy_front_matter_matches_full(&lines.join("\n"), 140..141);
}

#[test]
fn lazy_markdown_front_matter_keeps_long_blocks_across_chunks() {
    for (opening, closing) in [("---", "---"), ("\u{feff}---", "..."), ("-", "-")] {
        let mut lines = vec![opening.to_string(), "description: |".to_string()];
        for line in 0..1_300 {
            lines.push(if matches!(line, 180 | 600 | 900) {
                String::new()
            } else {
                format!("  literal {line}")
            });
        }
        lines.extend(
            [
                "  ---",
                "items:",
                "  - first",
                "",
                "  - false",
                "enabled: true",
                closing,
                "",
                "# Body",
                "",
            ]
            .map(str::to_string),
        );
        for line in 0..300 {
            lines.push(if line % 2 == 0 {
                format!("paragraph {line}")
            } else {
                String::new()
            });
        }
        assert_lazy_front_matter_matches_full(&lines.join("\n"), 800..801);
    }
}

#[test]
fn lazy_markdown_front_matter_delimiter_edits_clear_old_metadata() {
    let mut lines = vec!["---".to_string(), "description: |".to_string()];
    for line in 0..1_300 {
        lines.push(if line == 600 {
            String::new()
        } else {
            format!("  literal {line}")
        });
    }
    lines.extend(["---", "", "# Body", "", "text"].map(str::to_string));
    let source = lines.join("\n");
    for (line, replacement) in [(0, "--"), (702, "---"), (1_302, "--")] {
        let mut buffer = Buffer::from_text(&source);
        let (mut decorations, mut lazy) = new_lazy_markdown_decorations(buffer.line_count());
        parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 0..buffer.line_count());
        assert!(decorations[800].front_matter.is_some());
        buffer.replace(buffer.line_start(line)..buffer.line_end(line), replacement);
        lazy.invalidate_range(line..line + 1);
        parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, line..line + 1);
        parse_lazy_markdown_range(&buffer, &mut decorations, &mut lazy, 0..buffer.line_count());
        let full = parse_decorations(buffer.text());
        assert_eq!(
            format!("{decorations:#?}"),
            format!("{full:#?}"),
            "edited delimiter on line {line}"
        );
    }
}

#[test]
fn incremental_markdown_front_matter_edits_fall_back_to_full_parse() {
    let source = "---\ndescription: |\n  first\n\n  second\nitems:\n  - true\n\n  - false\nenabled: TRUE\n---\n\n# Body\n\ntext\n";
    for edited in [
        source.replacen("second", "changed", 1),
        source.replacen("- true", "- false", 1),
        source.replacen("TRUE", "FALSE", 1),
        source.replacen("description: |", "description: >", 1),
        source.replacen("---", "--", 1),
        source.replace("TRUE\n---", "TRUE\n..."),
        source.replace("TRUE\n---", "TRUE\n--"),
    ] {
        assert!(!assert_incremental_matches_full(source, &edited));
        let buffer = Buffer::from_text(&edited);
        let full = parse_decorations(&edited);
        let result = compute_incremental_markdown_decorations(
            parse_decorations(source),
            &buffer,
            buffer.line_count(),
            Buffer::from_text(source).line_count(),
            0,
            buffer.line_count(),
            edited.len() as isize - source.len() as isize,
        )
        .map(|(decorations, _)| decorations)
        .unwrap_or_else(|_| parse_decorations(buffer.text()));
        assert_eq!(format!("{result:#?}"), format!("{full:#?}"));
    }
    assert!(assert_incremental_matches_full(
        source,
        &source.replace("text", "body text")
    ));
    let compact = source.replace("---", "-");
    assert!(!assert_incremental_matches_full(
        &compact,
        &compact.replacen("TRUE", "FALSE", 1)
    ));
}

#[test]
fn lazy_markdown_local_edits_preserve_cached_fence_ranges() {
    let mut lazy = LazyMarkdownDecorations::new(512);
    lazy.fenced_code_spans = Some(vec![10..40]);
    lazy.invalidate_range(20..21);

    assert_eq!(lazy.fenced_code_spans, Some(vec![10..40]));
}

#[test]
fn lazy_markdown_structural_edits_shift_cached_fence_ranges() {
    let mut lazy = LazyMarkdownDecorations::new(512);
    lazy.fenced_code_spans = Some(vec![10..40, 80..90]);

    lazy.resize_after_structural_edit(513, 20, 21, 22);

    assert_eq!(lazy.fenced_code_spans, Some(vec![10..41, 81..91]));
}

#[test]
fn lazy_markdown_structural_edits_before_fences_shift_whole_ranges() {
    let mut lazy = LazyMarkdownDecorations::new(512);
    lazy.fenced_code_spans = Some(vec![10..40, 80..90]);

    lazy.resize_after_structural_edit(511, 4, 6, 5);

    assert_eq!(lazy.fenced_code_spans, Some(vec![9..39, 79..89]));
}

#[test]
fn incremental_markdown_matches_full_for_reference_link_with_external_def() {
    // A reference-style link usage in the edited window whose definition
    // lives far above (outside the window) must still resolve to a link.
    // The prepend-definitions logic makes the isolated window parse match
    // the full-document parse.
    assert!(assert_incremental_matches_full(
        "[site]: https://example.com\n\nintro\n\nsee [the site][site] now\n\nmore text\n\nend\n",
        "[site]: https://example.com\n\nintro\n\nsee [the site][site] today\n\nmore text\n\nend\n",
    ));
}

#[test]
fn incremental_markdown_matches_full_for_footnote_with_external_def() {
    // A footnote reference in the edited window whose definition lives
    // elsewhere must still resolve as a footnote.
    assert!(assert_incremental_matches_full(
        "intro[^a]\n\npara one\n\npara two\n\n[^a]: the footnote text\n",
        "intro[^a]\n\npara ONE\n\npara two\n\n[^a]: the footnote text\n",
    ));
}

#[test]
fn incremental_markdown_matches_full_for_code_block_edit() {
    // Editing a line inside a fence whose blank-line block boundary lies
    // outside the fence: the window grows to include the whole fence, so
    // incremental parsing is valid and must match the full parse.
    assert!(assert_incremental_matches_full(
        "intro\n\n```rust\nlet a = 1;\nlet b = 2;\n```\n\nend\n",
        "intro\n\n```rust\nlet a = 1;\nlet b = 22;\n```\n\nend\n",
    ));
}

#[test]
fn incremental_markdown_falls_back_inside_code_block_with_inner_blank() {
    // A fenced code block that contains a blank line: editing a line below
    // that inner blank means the blank-line block-boundary walk would stop
    // *inside* the fence. The function must bail (return None) so the caller
    // performs a full parse.
    let old_text = "intro\n\n```text\nline a\n\nline b\nline c\n```\n\nend\n";
    let new_text = "intro\n\n```text\nline a\n\nline b\nline cc\n```\n\nend\n";
    let new_buffer = Buffer::from_text(new_text);
    let old_decorations = parse_decorations(old_text);
    // Edited line index 6 ("line c"), single-line replacement, +1 byte.
    let result =
        compute_incremental_markdown_decorations(old_decorations, &new_buffer, 7, 7, 6, 7, 1);
    assert!(
        result.is_err(),
        "expected fall back to full parse for edit below an inner-blank code-block line"
    );
}

#[test]
fn text_tab_is_dirty_detects_saved_file_revert() {
    assert!(text_tab_is_dirty(Some("hello"), "hello world"));
    assert!(!text_tab_is_dirty(Some("hello"), "hello"));
}

#[test]
fn text_tab_is_dirty_treats_empty_untitled_buffer_as_clean() {
    assert!(text_tab_is_dirty(None, "draft"));
    assert!(!text_tab_is_dirty(None, ""));
}

#[test]
fn line_display_transfer_includes_merged_line_after_newline_delete() {
    let buffer = Buffer::from_text("alpha\nbeta\ngamma");
    let range = buffer.line_end(0)..buffer.line_start(1);

    assert_eq!(
        line_display_transfer_line_bounds(&buffer, &range, ""),
        (0, 2, 1)
    );
}

#[test]
fn line_display_transfer_refreshes_shifted_neighbor_after_whole_line_delete() {
    let buffer = Buffer::from_text("alpha\nbeta\ngamma");
    let range = buffer.line_start(1)..buffer.line_start(2);

    assert_eq!(
        line_display_transfer_line_bounds(&buffer, &range, ""),
        (1, 3, 2)
    );
}

#[test]
fn line_display_transfer_keeps_inline_edit_bounds_local() {
    let buffer = Buffer::from_text("alpha\nbeta\ngamma");
    let range = 1..3;

    assert_eq!(
        line_display_transfer_line_bounds(&buffer, &range, "LP"),
        (0, 1, 1)
    );
}

#[test]
fn markdown_plain_structural_transfer_accepts_ordinary_newline_edits() {
    let insert_buffer = Buffer::from_text("alpha beta\ngamma");
    let insert_decorations = parse_decorations(insert_buffer.text());
    let insert_at = "alpha".len();
    assert!(markdown_plain_structural_edit_is_safe(
        &insert_buffer,
        &insert_decorations,
        &(insert_at..insert_at),
        "\n",
        0,
        1,
    ));

    let delete_buffer = Buffer::from_text("alpha\nbeta\ngamma");
    let delete_decorations = parse_decorations(delete_buffer.text());
    let delete_range = delete_buffer.line_end(0)..delete_buffer.line_start(1);
    assert!(markdown_plain_structural_edit_is_safe(
        &delete_buffer,
        &delete_decorations,
        &delete_range,
        "",
        0,
        2,
    ));
}

#[test]
fn markdown_plain_structural_transfer_rejects_new_markdown_syntax() {
    let split_buffer = Buffer::from_text("prefix# heading\nend");
    let split_decorations = parse_decorations(split_buffer.text());
    let split_at = "prefix".len();
    assert!(!markdown_plain_structural_edit_is_safe(
        &split_buffer,
        &split_decorations,
        &(split_at..split_at),
        "\n",
        0,
        1,
    ));

    let merge_buffer = Buffer::from_text("#\n heading\nend");
    let merge_decorations = parse_decorations(merge_buffer.text());
    let merge_range = merge_buffer.line_end(0)..merge_buffer.line_start(1);
    assert!(!markdown_plain_structural_edit_is_safe(
        &merge_buffer,
        &merge_decorations,
        &merge_range,
        "",
        0,
        2,
    ));
}

#[test]
fn unique_import_path_appends_incrementing_suffix_on_conflict() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let directory = temp_dir.path();
    moeka_fs::local::native::write(directory.join("20260507153045.png"), b"one")
        .expect("write first");
    moeka_fs::local::native::write(directory.join("20260507153045-1.png"), b"two")
        .expect("write second");

    let next_path = unique_import_path(directory, "20260507153045", Some("png"));

    assert_eq!(
        next_path.file_name().and_then(|name| name.to_str()),
        Some("20260507153045-2.png")
    );
}

#[test]
fn split_markdown_target_extracts_path_and_anchor() {
    assert_eq!(
        split_markdown_target("notes/file.md#intro"),
        ("notes/file.md", Some("intro"))
    );
    assert_eq!(split_markdown_target("#intro"), ("", Some("intro")));
    assert_eq!(
        split_markdown_target("notes/file.md"),
        ("notes/file.md", None)
    );
}

#[test]
fn heading_matches_anchor_supports_slug_and_explicit_id() {
    assert!(heading_matches_anchor("## Hello World", "hello-world"));
    assert!(heading_matches_anchor("## 标题 {#custom-id}", "custom-id"));
}

#[test]
fn resolve_markdown_target_path_strips_fragment_and_prefers_current_file_dir() {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let notes_dir = temp_dir.path().join("notes");
    moeka_fs::local::native::create_dir_all(&notes_dir).expect("mkdir");
    let current_file = notes_dir.join("current.md");
    let linked_file = notes_dir.join("other.md");
    moeka_fs::local::native::write(&current_file, b"# current").expect("write current");
    moeka_fs::local::native::write(&linked_file, b"# other").expect("write other");

    let resolved = resolve_markdown_target_path(
        temp_dir.path(),
        Some(current_file.as_path()),
        "other.md#intro",
    );

    assert_eq!(resolved.as_deref(), Some(linked_file.as_path()));
}

#[test]
fn normalize_ordered_list_numbers_fixes_gap_after_deleted_item() {
    let mut buffer = Buffer::from_text("1. one\n3. three\n4. four\n");

    normalize_ordered_list_numbers_in_buffer(&mut buffer);

    assert_eq!(buffer.text(), "1. one\n2. three\n3. four\n");
}

#[test]
fn normalize_ordered_list_numbers_includes_tasks_and_preserves_markers() {
    let mut buffer = Buffer::from_text("1. [x] first\n4. [ ] second\n7. ordinary\n");
    assert!(super::normalize_ordered_list_numbers_in_buffer(&mut buffer).is_some());
    assert_eq!(buffer.text(), "1. [x] first\n2. [ ] second\n3. ordinary\n");
}

#[test]
fn normalize_ordered_list_numbers_keeps_outer_sequence_across_nested_content() {
    let mut buffer = Buffer::from_text("1. one\n   - child\n4. four\n");

    normalize_ordered_list_numbers_in_buffer(&mut buffer);

    assert_eq!(buffer.text(), "1. one\n   - child\n2. four\n");
}

#[test]
fn normalize_ordered_lists_preserves_start_after_fence() {
    let text = "1. x\n```\n```\n2. x\n3. x\n45";
    let mut buffer = Buffer::from_text(text);
    assert!(normalize_ordered_list_numbers_in_buffer(&mut buffer).is_none());
    assert_eq!(buffer.text(), text);
}

#[test]
fn normalize_ordered_lists_continues_from_explicit_start() {
    let mut buffer = Buffer::from_text("1. x\n```\n```\n2. x\n4. x\n");
    normalize_ordered_list_numbers_in_buffer(&mut buffer);
    assert_eq!(buffer.text(), "1. x\n```\n```\n2. x\n3. x\n");
}

#[test]
fn normalize_ordered_lists_does_not_rewrite_code_contents() {
    let text = "1. x\n```\n7. example\n9. example\n```\n\nparagraph\n\n    7. code\n    9. code\n";
    let mut buffer = Buffer::from_text(text);
    normalize_ordered_list_numbers_in_buffer(&mut buffer);
    assert_eq!(buffer.text(), text);
}

#[test]
fn normalize_ordered_lists_preserves_nested_explicit_start() {
    let mut buffer = Buffer::from_text("3. outer\n\n   5. child\n   9. child\n7. outer\n");
    normalize_ordered_list_numbers_in_buffer(&mut buffer);
    assert_eq!(
        buffer.text(),
        "3. outer\n\n   5. child\n   6. child\n7. outer\n"
    );
}
