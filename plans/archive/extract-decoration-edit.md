# Plan: extract decoration_edit (+ edit_plans) into moeka-markdown

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope (revised after dependency analysis): split
  src/editor/decoration_edit.rs by its two halves.
  - Move to crates/moeka-markdown/src/incremental.rs: the incremental
    decoration core (compute_incremental_markdown_decorations,
    offset_decoration_positions, shift_line_after_transfer,
    table_separator_skip_offset, collect_reference_definition_prefix,
    markdown_decoration_is_plain_text,
    markdown_plain_edit_can_change_inline_delimiter_flanking,
    MAX_INCREMENTAL_WINDOW_LINES) plus
    leading_front_matter_line_range (from editor/display_types.rs).
    Pure over moeka-text Buffer and moeka-markdown decoration types.
  - Stay in editor/decoration_edit.rs: edit-planning glue
    (MultiCursorResolvedEdit, apply_offset_delta, open_line_plan,
    ordinary_delete_plan, offset_after_source_replacement,
    remap_source_edit_positions, finalize_multi_cursor_edits).
    remap_ uses editor's WrapBoundaryAffinity, which blocks a
    whole-file move (moeka-line-diff cycle); it keeps working via
    the editor glob imports.
  - edit_plans.rs moves to crates/moeka-markdown/src/edit_plans.rs
    (prerequisite: decoration_edit's planning half uses its types;
    moeka-text stays below moeka-markdown, no cycle).
    task_prefix_len + task_core_syntax_len + task_list_continuation
    move with it from editor/view_helpers.rs; view_helpers re-exports
    them so existing editor callers are unchanged.
- Editor keeps working paths: editor/mod.rs re-exports
  moeka_markdown::edit_plans in place of `mod edit_plans;` and glob-
  imports moeka_markdown::incremental beside decoration_edit::*.
  display_types.rs imports offset_decoration_positions from the
  crate and re-exports leading_front_matter_line_range from it.
- source_edit.rs is NOT moved here: it depends on input_ime source
  context types and is a separate later extraction.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
