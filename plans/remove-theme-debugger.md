# Plan: remove the theme debugger

- Status: in progress (working tree; not committed)
- Scope: full removal of the in-app theme debugger panel, its colour-picker
  editors and its `ExportTheme` action on every platform. Theme switching and
  the theme system itself stay.
- Compatibility: no persisted-state format changes (the panel is not stored).
  User keybindings naming the removed commands stay harmless: unknown command
  names resolve to `None`.

## Delete outright

- `src/editor/theme_debugger.rs`
- `ToggleThemeDebugger` action, the `ThemeDebugger` / `ExportTheme` extra
  commands, and the `secondary-alt-y` keybinding.
- `ThemeDebuggerStyles`, `InputRole::ThemeDebugger` and
  `CompactActionRole::DebuggerSection` / `DebuggerText`.

## Simplify

- `src/editor/mod.rs`: `mod theme_debugger;`, the 17 debugger state fields and
  their initializers, the width-animation helpers
  (`theme_debugger_target_width`, `theme_debugger_width`,
  `theme_debugger_layout_width`, `should_render_theme_debugger_panel`,
  `sync_theme_debugger_width_animation`), the toggle/export methods and the
  layout-width sync. Shared style helpers that lived in `theme_debugger.rs`
  (`resolve_theme_styles`, `set_ui_style_spec`, `set_ui_appearance`,
  `refresh_theme_styles`, `right_panel_width`) move to `mod.rs` instead of
  being deleted; `right_panel_width` keeps only the utility-panel width.
- `src/editor/render.rs`: the right-hand debugger panel child and
  `on_toggle_theme_debugger` action handler.
- `src/editor/handlers.rs`: `on_toggle_theme_debugger` and the debugger's
  mouse/editor handlers.
- `src/editor/commands.rs`: extra-command mapping, command keys/labels,
  checked-state and dispatch; drop the `theme_debugger` command test.
- `src/editor/shortcut.rs`: the Developer menu entries for both commands;
  keep the runtime-profile entries.
- `src/actions.rs`, `src/main.rs`: action registration and keybinding.
- `src/style.rs`, `src/text_input.rs`, `src/text_input/context_menu.rs`:
  debugger-only style roles and input-role branches.
- `src/ui/mod.rs`: style assertions that only covered the debugger.
- `src/i18n.rs`: `ThemeDebugger`, `ThemeDebuggerInterface`,
  `ThemeDebuggerEditor` in every language. Generic labels the debugger reused
  (`Export`, `Reset`, `Picker`, `Hue`, `Opacity`, `Hex`, `AlphaPercent`,
  `AlphaHint`) stay while other features use them.

## Keep

- `ThemeColorField` in `src/theme.rs`: still used by `Theme`, the Mermaid
  worker and UI tests.
- The theme system, theme switching and the settings theme picker.

## Compatibility rules

- No session/settings schema bump: nothing about the debugger is persisted.
- Removed command names in user keybindings are ignored on load.
- Historical release notes keep their mentions.

## Verification

`cargo fmt --all -- --check`, `cargo clippy --release --locked --all-targets`,
`cargo test --release --locked`, `cargo build --release --locked`,
`cargo test --release --locked --features gpui-test-support`,
`cargo check --release --locked --features mas`, `git diff --check`,
`node scripts/check-assets.mjs`, and a final
`rg -i 'theme.?debugger|export_theme'` audit (historical notes and
`ThemeColorField` are unrelated).
