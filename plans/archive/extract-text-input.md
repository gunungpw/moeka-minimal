# Plan: extract text_input into moeka-ui

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: move src/text_input.rs (generic text-field widget, 1,802
  lines) and src/text_input/context_menu.rs production code into
  crates/moeka-ui/src/text_input.rs (+ text_input/context_menu.rs).
  moeka-ui gains moeka-text (grapheme boundary helpers) and
  moeka-i18n (context-menu labels) dependencies; neither creates a
  cycle (both are below moeka-ui).
- Visibility: TextInput fields focus_handle/placeholder/styles
  become pub (editor code writes/reads them directly); other fields
  stay pub(crate). dismiss/render_input_context_menu re-exports
  become pub. Add a last_bounds() accessor for the test that stays
  in the binary crate.
- Tests: caret_tests and the two context-menu unit tests move with
  the code (theme path crate::theme -> moeka_theme). The picker
  integration test (needs real EditorView) stays behind as
  src/text_input_context_menu_tests.rs, declared from main.rs under
  cfg(all(test, feature = "gpui-test-support")).
- Editor side keeps working paths: main.rs replaces mod text_input
  with use moeka_ui::text_input (same pattern as style/ui/actions/
  buffer), so crate::text_input paths and keybindings are unchanged.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
