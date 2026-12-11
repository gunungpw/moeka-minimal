# Plan: remove embedded_editor

- Status: in progress (working tree; not committed)
- Scope: delete the `embedded_editor` / `embedded_read_only` runtime
  flags. No production code constructs embedded editors any more (the
  only main editor is `EditorView::new`, embedded=false); every
  embedded=true construction is test code using it to get a
  side-effect-free editor. The construction-time side-effect skips
  (session restore, watcher, profiler, font editors, dock icon,
  keybinding warnings) move onto the existing `restore_session`
  constructor parameter's sibling: a constructor-only `detached`
  bool that is not stored on the struct. Runtime branches that only
  served hosted instances (global mouse listeners gate, sidebar-button
  layer gate, stick-to-bottom follow behaviour, embedded content-height
  recording) are deleted; detached test editors then render and behave
  like main editors, as the tests that flip the flag already expect.

## Changes

- mod.rs: new_with_mode(cx, detached, initial_text, restore_session);
  new() -> (false, None, true), new_without_session -> (false, None, false)
  with behaviour preserved (detached=false keeps every current
  main-editor init step, including session-runtime init without
  restore). Delete fields embedded_editor, embedded_read_only,
  embedded_stick_to_bottom, embedded_content_height and their inits.
  Drop always flushes recovery/session writes (test envs are isolated).
  Compact detached styles kept (composer padding unconditional).
- view_helpers.rs: editor_is_read_only inlines to reading_mode (helper
  deleted, callers updated); editor_can_start_content_edit drops the
  embedded_read_only param; markdown_syntax_expansion_allowed drops it.
- render.rs: global mouse listeners unconditional; sidebar-button
  layer unconditional.
- element.rs: delete embedded stick-to-bottom prepaint block and
  embedded content-height recording block; empty-document placeholder
  guard drops the embedded conjunct.
- input.rs / scaling.rs: delete wheel stick-detach block and the three
  center-cursor stick resets; scaling max-scroll embedded branch goes.
- scrollbar_methods.rs: scrollbar total height no longer maxes with
  embedded_content_height.
- Tests: new_with_mode(cx, true, false, X, false) -> (cx, true, X, false)
  everywhere; `editor.embedded_editor = false;` lines deleted;
  `editor.embedded_read_only = true` becomes `editor.reading_mode = true`;
  view-helper signature test updated.

## Compatibility rules

- No persisted state: embedded flags were never serialized (session
  snapshot stores cursor/tabs/text only).
- Main-editor behaviour is unchanged (detached=false path is the
  current embedded=false path, byte-for-byte gates).

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
    rg -n 'embedded_editor|embedded_read_only|embedded_stick|embedded_content' src
