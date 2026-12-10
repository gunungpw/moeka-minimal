# Plan: remove code-file editing and syntax highlighting

- Status: in progress (working tree; not committed)
- Scope: full removal of code-file editing, language detection, the language
  picker and syntect-based syntax highlighting. Non-Markdown text files open
  as plain text tabs; Markdown fenced code blocks render unhighlighted.
  Generic text editing (fold, join lines, indent/unindent, Markdown comment
  toggling) stays.
- Compatibility: no session/settings schema bump. Legacy session records that
  store a code file kind (`code:<language>`) restore as plain text tabs.

## Delete outright

- `src/syntax.rs` (syntax set, 101 bundled grammars)
- `src/bin/language-support-report.rs`
- `assets/syntaxes/` (101 `.sublime-syntax` files)
- `src/editor/language_detection.rs`
- The language mode of `src/editor/language_picker.rs`; the file is replaced
  by `src/editor/indentation_picker.rs`, which keeps the status-bar
  indentation picker (`EditorIndentation` command, `IndentSettings`).
- `syntect` and `two-face` dependencies in `Cargo.toml`

## Simplify

- `FileKind` (`src/editor/types.rs`): drop `Code { language }`; code files
  classify as `Text` when their bytes are text.
- `classify_file_kind_for_bytes` (`src/editor/mod.rs`): no syntax lookup;
  moeka-fs content classification (Markdown/Image/Binary/PDF-external) only.
- `src/editor/helpers.rs`: drop `syntax_set`, `find_syntax_for_language`,
  `find_syntax_for_path`, the syntect theme builder and code-highlight cache;
  `apply_code_block_highlighting` keeps Mermaid dispatch and otherwise leaves
  code text in the default code colour.
- `src/editor/code_commands.rs`: keep the shared editing operations
  (indent/unindent, join lines, folds, comment toggling for Markdown); drop the
  code-file branch and language comment-style registry. Rename only if cheap.
- `src/editor/session_store.rs`: `file_kind_to_session_value` writes no code
  language; `file_kind_from_session_value` maps `code:<language>` to `Text`.
- `src/editor/status_bar.rs`: no language label for plain text tabs.
- `src/editor/commands.rs`, `shortcut.rs`, `actions.rs`, `main.rs`:
  drop the `Language` command/action and `secondary-k`/`secondary-alt-k`
  style bindings that only opened the language picker.
- `src/editor/settings_panel.rs`: drop the language-picker-backed option row.
- `src/i18n.rs`: drop language-picker-only strings in every language.
- `src/editor/mod.rs`: picker state fields, pasted-text language detection
  (`classify_pasted_text_kind`), syntax cache warmup and decorations branch.
- `src/editor/element.rs`, `input.rs`, `tabs.rs`, `mod.rs` tests: replace
  `FileKind::Code` fixtures with `FileKind::Text`.

## Keep

- `CodeSyntaxPalette`/`code_palette` only where Markdown code-block surfaces
  still need base colours; otherwise trim to the fields still read.
- `decoration.code_language`: Markdown fence info used for Mermaid detection
  and comment toggling, not for highlighting.
- The indentation picker if it is cheap to keep as an editor setting.
- PDF reading, image viewing, Markdown rendering, IME and the text core.

## Compatibility rules

- No session/settings schema bump.
- `code:<language>` session values restore as `Text`; unparsable values are
  skipped instead of failing the whole session.
- User keybindings naming removed commands resolve to `None`.
- User files are untouched; a `.rs` file still opens and edits as text.
- Historical release notes keep their mentions.

## Verification

`cargo fmt --all -- --check`, `cargo clippy --release --locked --all-targets`,
`cargo test --release --locked`, `cargo build --release --locked`,
`cargo test --release --locked --features gpui-test-support`,
`cargo check --release --locked --features mas`, `git diff --check`,
`node scripts/check-assets.mjs`, `cargo tree -i syntect` (must report not
found) and a final `rg -i 'syntect|two-face|FileKind::Code|language_picker'`
audit (historical notes and Markdown fence language names are unrelated).
