# Plan: sever source_edit (+ source context) into moeka-markdown

- Status: in progress (working tree; not committed)
- Scope: move the contiguous source-context subsystem of
  editor/input_ime.rs (SourceEditPlan, SourceInputContext,
  SourceContextCache + scan state, context queries,
  source_enter/backspace plans, is_auto_closing_delimiter)
  into crates/moeka-markdown/src/source_context.rs, and
  editor/source_edit.rs whole into
  crates/moeka-markdown/src/source_edit.rs. The IME glue
  (impl EditorView in input_ime.rs) stays in the editor.
- cfg(test) scan counters (scanned_lines,
  lookahead_scanned_lines) become unconditional pub fields:
  editor IME tests that stay behind read them, and cfg(test)
  items are invisible downstream.
- Editor keeps working paths: input_ime.rs re-exports the
  context items; mod.rs replaces `mod source_edit;` with
  `pub(crate) use moeka_markdown::source_edit;`. Deadline-free
  pure code; moeka-markdown already depends on moeka-text.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
