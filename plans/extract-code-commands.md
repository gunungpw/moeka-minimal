# Plan: extract code_commands core into moeka-markdown

- Status: in progress (working tree; not committed)
- Scope: move the pure free-function core of
  editor/code_commands.rs (unindent width, comment-style
  detection, line comment edits, join-lines planning, selected
  line spans, indentation edits) into
  crates/moeka-markdown/src/code_commands.rs. The
  impl EditorView interaction methods stay in the editor.
  Destination is moeka-markdown (not moeka-text) because the
  core returns edit_plans::Edit values.
- Editor keeps working paths: code_commands.rs remainder
  glob re-exports moeka_markdown::code_commands::*, so
  code_commands::code_unindent_width and unqualified impl
  calls are unchanged.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
