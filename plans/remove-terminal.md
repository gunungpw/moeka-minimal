# Plan: remove the terminal feature (PTY tabs)

- Status: phases 1–6 applied plus pane-restore fix and daily-notes feature (uncommitted); compile, mas check and daily-note tests pass; remaining ui-suite/release verification in progress
- Scope decision: remove **all** PTY-backed tabs — the plain shell terminal and the
  Codex / Claude Code / GitHub Copilot / Gemini CLI tabs. They are one subsystem,
  not separate features.
- Goal: delete the terminal/chat-panel subsystem, its settings, commands, menus,
  keybindings, persistence and dependencies, while keeping SSH workspaces,
  attachments, PDF/image previews and every other editor feature intact.
- Expected diff: roughly 6,000+ deleted lines, centered on
  `src/editor/chat_panel.rs` (5,630 lines), plus ~1,270 matched references across
  ~37 files (counted with `rg -c 'terminal|Terminal' src`).

> Line numbers below are from the current tree and may drift. Function and type
> names are the stable references.

## 1. Why this is one feature

`src/editor/chat_panel.rs` hosts every terminal session through
`ChatTerminalSession` (portable-pty + `alacritty_terminal`). `TabKind::Terminal(ChatAgentCli)`
covers all five variants, and the "chat" affordances (add file/selection to chat,
remote chat snapshots, agent install prompts) are terminal references, not a
separate chat service. There is no non-PTY chat implementation to preserve.

## 2. Keep / remove

Keep:

- SSH workspaces (`moeka-ssh`, remote file editing, remote server). "Remote
  terminals, Git and language servers" were never provided separately.
- Attachment storage/paste and the Attachments settings section.
- PDF, image and binary previews; exports; updater; all existing capability gates
  except the terminal UI they used to guard.
- `crate::platform::capabilities::CHILD_PROCESSES` — SSH, updater helpers,
  clipboard/export helpers and process spawning still depend on it.
- `FoldImeCancellation::accepts(..., terminal_callback)` in
  `src/editor/input_entity.rs` — `terminal_callback` means "native IME
  cancellation callback reached its terminal state", not a PTY terminal.
- The `fold.rs` test named "terminal blank line" and the `terminal` keyword in
  `assets/syntaxes/Cisco.sublime-syntax`; both are unrelated.
- `Terminal=false` in `packaging/linux/app.moeka.moeka.desktop` (desktop-entry
  metadata) and the GPL text about "terminal interaction" in `LICENSE`.
- Historical `packaging/release-notes/*.md`.

Remove:

- `src/editor/chat_panel.rs`, `src/platform/terminal.rs`.
- `alacritty_terminal` and `portable-pty` dependencies.
- All terminal/agent tabs, terminal settings, terminal commands, shortcuts,
  context menus, status-bar rendering, search/scrollbar integration, session
  persistence and chat-reference plumbing.
- Terminal/agent menu icons and the "add to chat" icons.

## 3. Blast radius

| Area | Main files | Work |
| --- | --- | --- |
| Terminal runtime | `src/editor/chat_panel.rs`, `src/platform/terminal.rs` | Delete module + helpers; remove PTY deps |
| Tab model / session | `types.rs`, `session_store.rs`, `auto_save.rs`, `temp_store.rs`, `export.rs` | Drop `TabKind::Terminal`, agent CLI, terminal restore |
| Editor core | `mod.rs`, `pane.rs`, `tabs.rs`, `workspace.rs` | Remove terminal state, focus, close confirmation, workspace scoping |
| Render / input | `render.rs`, `render_pane.rs`, `handlers.rs`, `status_bar.rs`, `scrollbar.rs`, `search.rs`, `theme_debugger.rs` | Remove terminal branches and status/scroll/search plumbing |
| Commands / menus | `actions.rs`, `commands.rs`, `shortcut.rs`, `menus.rs`, `main.rs`, `platform/keys.rs` | Remove terminal actions, palette entries, menus, keybindings, window action |
| Settings | `app_settings.rs`, `config_store.rs`, `settings_panel.rs` | Remove 7 terminal settings + Terminal section |
| i18n | `i18n.rs`, `i18n/commands.rs`, `i18n/messages.rs`, `i18n/runtime.rs` | Remove terminal/chat strings and their tests |
| Assets / docs | `assets.rs`, `assets/icons/**`, `README.md`, `AGENTS.md`, `Makefile`, `packaging/windows/README.md` | Remove icons and update docs |
| Internal SSH crate | `crates/moeka-ssh/src/lib.rs` | Remove the now-unused `terminal_command()` helper + tests |
| Lockfile | `Cargo.lock` | Regenerate after dependency removal |

## 4. Phases

### Phase 0 — process and decision

1. Open an issue with the product decision (terminal + agent collaboration is
   removed; SSH stays). AGENTS.md asks for discussion before substantial changes.
2. Confirm no hidden consumer: `rg -n 'terminal|Terminal|chat|Chat' src crates`
   should only match the items listed in this plan.
3. Decide the release-note wording for the removal (add it when the next release
   is prepared, not as part of this change).

### Phase 1 — delete the subsystem and its dependencies

1. Delete `src/editor/chat_panel.rs` (5,630 lines) and remove `mod chat_panel;`
   from `src/editor/mod.rs`.
2. Delete `src/platform/terminal.rs` and `pub(crate) mod terminal;` from
   `src/platform/mod.rs`.
3. Remove from `Cargo.toml`:
   - `alacritty_terminal = { git = ..., rev = "9d9640d" }` (line ~36)
   - `portable-pty = "0.9.0"` (line ~69)

   Regenerate `Cargo.lock` (e.g. `cargo check --release`), then verify with
   `cargo check --release --locked` and `cargo tree -i alacritty_terminal` /
   `cargo tree -i portable-pty` (both should report "package not found").
   `vte` and other transitive crates disappear unless another dependency needs
   them; let cargo decide.
4. `crates/moeka-ssh/src/lib.rs`: remove `SshOptions::terminal_command()` and its
   three tests (only `chat_panel.rs` called it). Keep all other SSH behavior.
5. `src/editor/assets.rs`: remove `MENU_TERMINAL_SVG_PATH`,
   `MENU_COPILOT_SVG_PATH`, `MENU_CODEX_SVG_PATH`, `MENU_CLAUDE_SVG_PATH`,
   `MENU_GEMINI_SVG_PATH`, `CHAT_SVG_PATH`, `MENU_AT_SVG_PATH`.
   Delete `assets/icons/menu/{terminal,claude,codex,copilot,gemini,at}.svg` and
   `assets/icons/workspace/chat.svg`. Run `node scripts/check-assets.mjs`.

Note: this phase cannot compile until phases 2–5 remove all call sites. Treat the
branch as one reviewable PR rather than a sequence of individually building
commits.

### Phase 2 — tab model, editor state, persistence

1. `src/editor/types.rs`
   - Remove `TabKind::Terminal` and `TabKind::is_terminal` / `terminal_agent`.
   - Remove `TerminalCursorShape` (and `ALL`, `as_str`, `from_str`).
   - Remove `ChatAgentCli` and `ChatAgentCli::all` / label / command / settings /
     icon helpers.
2. `src/editor/mod.rs`
   - Remove terminal fields: `terminal_tab_states`, `terminal_focus_history`,
     `pending_terminal_focus`, `pending_terminal_inputs`,
     `chat_terminal_cell_width_px`, `chat_terminal_cell_height_px`,
     `chat_resource_snapshots`, `settings_terminal_command_args_editor`,
     `settings_terminal_font_size_editor`; remove their initializers.
   - Remove `chat_panel::prefetch_login_shell_path(cx)` from startup.
   - Remove the `Drop` call `self.stop_all_terminal_sessions()`.
   - Remove `DialogAction::CloseRunningTerminal` (variant, dispatch arm and the
     exhaustive "ignored" arm).
   - Simplify `toolbar_base_visible`, `editor_scrollbar_can_show` and
     `should_render_theme_debugger_panel` by dropping
     `active_tab_is_terminal()` / `focused_pane_active_tab_is_terminal()`.
   - Remove `ContextMenuKind::Terminal` and `ContextMenuKind::TerminalTabCreate`.
3. `src/editor/pane.rs`
   - Remove `focused_pane_active_tab_is_terminal`.
   - In `focus_pane`, delete the terminal branch (hide panels, pending focus);
     always call `request_editor_focus`.
4. `src/editor/tabs.rs`
   - Remove terminal activation state (hide panels / pending focus).
   - On close, remove the `stop_terminal_tab` call.
   - Remove the "command still running" confirmation for terminal tabs; keep the
     generic dirty-document path.
   - Remove agent icon rendering and the `REMOTE` badge for terminal tabs.
   - Remove the tab-bar terminal toggle and the tab-create terminal context menu.
   - Update/remove tests: `remote_terminal_tabs_show_badge_before_title` and the
     terminal tab-title test.
5. `src/editor/workspace.rs`
   - Remove `pending_terminal_focus = self.active_terminal_tab_id()` assignments.
   - Remove the terminal "has running command" clause when switching workspaces.
   - Delete `terminal_toggle_and_tab_titles_are_scoped_to_the_visible_workspace`
     (or rewrite it as a generic per-workspace tab-scope test).
6. `src/editor/session_store.rs`
   - Remove `agent_cli` from `TabSessionRecord` / `tab_to_record`.
   - Remove `serialize_agent_cli`, `deserialize_agent_cli`, `terminal_tab` and
     the `record.kind == "terminal"` restore branch. Terminal records then fall
     through to `deserialize_tab_kind` → `None` and are skipped (existing legacy
     behavior for unknown kinds).
   - Remove the `TabKind::Terminal(_)` arm from `serialize_tab_kind`.
   - Remove terminal record tests/fixtures (around lines 1685, 2554) and add a
     regression test: a saved terminal record does not restore, does not error,
     and does not disturb sibling editor tabs.
7. Verify `auto_save.rs`, `temp_store.rs`, `export.rs`: they only compare
   `TabKind::Editor`; no logic change expected.

### Phase 3 — rendering, focus, input, search, scrollbars, status bar

1. `src/editor/render.rs`
   - Remove `refresh_chat_terminal_metrics`, pending terminal focus handling,
     focus-history recording and terminal-caret blink coupling; keep the generic
     caret blink.
   - Remove the `on_toggle_terminal_panel` listener.
   - Drop `!active_tab_is_terminal()` from render visibility checks.
2. `src/editor/render_pane.rs`
   - Remove `active_tab_is_terminal()` from `renders_document`, cursor style,
     context-menu routing and scroll gating.
   - Remove the `render_terminal_tab_content` branch; keep PDF/image/binary.
3. `src/editor/handlers.rs`: delete `on_toggle_terminal_panel`.
4. `src/editor/status_bar.rs`: remove the `TerminalStatusSummary` import,
   `render_terminal_status_bar` and its call site; keep document status.
5. `src/editor/scrollbar.rs`: remove `PanelScrollbarKind::ChatTerminal`, all its
   match arms, `active_chat_terminal_scrollbar_metrics`,
   `chat_terminal_scrollbar_track_height` and
   `set_active_chat_terminal_scrollbar_top`.
6. `src/editor/search.rs`: remove terminal search branches — selection copy,
   focus, clear, run, navigate, match count and the terminal arm in availability.
   Editor/PDF search stays unchanged.
7. `src/editor/theme_debugger.rs`: remove `hide_right_panels_for_terminal` and
   the terminal check in `right_panel_width`.
8. `src/style.rs`: remove `utility_panel_terminal_padding_px` and
   `utility_panel_terminal_inactive_opacity` (only the terminal used them).
9. `src/theme.rs`: remove `TerminalPalette` and `terminal_palette` (only the
   terminal used them).
10. Leave these false positives alone: `input_entity.rs` `terminal_callback`,
    `fold.rs` "terminal blank line" test, `mermaid_worker.rs` comments,
    `search_menu.rs` comment.

### Phase 4 — commands, menus, shortcuts, windows

1. `src/actions.rs`: remove `ToggleTerminalPanel`, `NewChatTab`,
   `CloseActiveChatTab`, `ClearTerminal`, `OpenTerminalWindow`.
2. `src/editor/commands.rs`
   - Remove `ExtraCommand` variants: `Terminal`, `Copilot`, `Codex`, `Claude`,
     `Gemini`, `CloseTerminal`, `ClearTerminal`, `AttachFile`,
     `AttachSelection`, `TerminalSettings`.
   - Remove `ExtraCommand::agent()`, availability arms, titles, dispatch arms and
     command-state validation that references terminals.
   - Remove terminal/attach tests and update action-name allowlists.
3. `src/editor/shortcut.rs`
   - Remove `CommandId::ToggleTerminal` and `CommandId::OpenTerminalWindow`
     (label, category, availability, action, description, config key) and their
     `COMMAND_SPECS`.
   - Remove the Settings-menu `E::TerminalSettings` item and the native
     Terminal menu section (new terminal/agents/clear/close).
   - Remove the non-macOS "Open Terminal" menu item.
   - Update the help-key list and native-menu tests; keep the format-shortcut
     help docs test (it does not cover terminal shortcuts).
4. `src/main.rs`
   - Remove the `TOGGLE_TERMINAL_PANEL` binding and the whole `ChatTerminal`
     binding block (`ToggleTerminalPanel`, `NewChatTab`, `CloseActiveChatTab`,
     `ClearTerminal`).
   - Remove `open_terminal_window` and its `OpenTerminalWindow` action handler.
   - Remove `"settings_terminal"` from the no-window run-command allowlist.
5. `src/editor/menus.rs`
   - Remove `open_terminal_context_menu`,
     `open_terminal_tab_create_context_menu`, and their renderers.
   - Remove terminal tab-create menu construction with `ChatAgentCli::all()`.
   - Remove `render_chat_attachment_item`, its icon mapping, and the
     "Add to chat" rows from tab/editor/error menus.
   - Remove `Action::Chat` handling and the `add_resources_to_chat` call in the
     resource menu.
   - Update menu-order tests that expect "Add to chat" as the first item.
6. `src/editor/file_tree.rs`
   - Remove `ResourceMenuAction::Chat` and its action-list entries and dispatch.
   - Update resource-menu parity tests.
7. `src/platform/keys.rs`: remove `TOGGLE_TERMINAL_PANEL` and the test that
   references it.
8. Keep `platform::capabilities::CHILD_PROCESSES`; SSH still uses it.

### Phase 5 — settings, i18n, persisted config

1. `src/editor/app_settings.rs`: remove
   `terminal_cursor_shape`, `terminal_copy_on_select`,
   `terminal_launch_command`, `terminal_command_args`, `terminal_font`,
   `terminal_font_size`; remove their defaults and accessors
   (`effective_terminal_font_size`, `terminal_cursor_shape`,
   `terminal_launch_cli`) and their tests.
2. `src/editor/config_store.rs`: remove terminal fields from fixtures and
   assertions.
3. `src/editor/settings_panel.rs`
   - Remove `SettingsSection::Terminal`, `render_terminal_settings_section`,
     command-args editor, font-size row/stepper, cursor-shape picker, font picker
     entry, copy-on-select toggle and all terminal search/palette entries.
   - Renumber `SettingsSection::child_index`: Attachments becomes 4 (drop the
     `CHILD_PROCESSES` offset).
   - Update settings-section tests and command-palette section jumps.
4. `src/i18n.rs` and `src/i18n/*`
   - Remove `terminal_settings_label`, `terminal_label`,
     `open_terminal_window_label`, `terminal_scrollback_label`,
     `add_file_to_chat_label`, `add_selection_to_chat_label`,
     `chat_save_required_label`.
   - Remove `TextKey::ClearTerminal`, the `open_terminal_window` command label,
     `close_terminal` and `requires_terminal` command strings.
   - Remove message keys `ChatSourceChanged`, `ChatSourceClosed`,
     `ChatConflict`, `ChatTargetChanged`, `ChatChangedWhileSaving`,
     `ChatUnavailable`, `ChatCancelled`, `ChatSaveSuperseded`,
     `ChatNoWorkspace`.
   - Remove `RuntimeText::TerminalUnavailable`, `TerminalWriteFailed` and the
     `"validate terminal link"` operation label.
   - Remove/update the terminal-label coverage tests.
5. Persisted-config compatibility (no format version bump):
   - `settings.yaml`: removed fields are unknown keys and should be ignored by
     serde; verify `AppSettings` has no `deny_unknown_fields`, and add a test
     loading a legacy config with all `terminal_*` keys.
   - `session.json`: terminal records are skipped as unknown kinds (Phase 2),
     which is the existing legacy-record path; add the regression test.
   - User keybindings that name removed commands resolve to `None` in
     `CommandId::from_config_key` and produce a warning, not an error. Add or
     extend a test for `new_terminal` / `toggle_terminal` being ignored.

### Phase 6 — docs, packaging, attribution

1. `README.md`: remove "running terminals" from the multiple-workspaces bullet,
   remove "remote terminals" from the SSH bullet, and remove the
   "Agent collaboration" bullet (or replace it with the intended product
   direction).
2. `AGENTS.md`: remove the "Remote chat references use local snapshots..."
   rule; it only describes the removed chat-reference plumbing.
3. `Makefile` line ~74: change "drops the terminal and self-update capabilities"
   to "drops child-process and self-update capabilities" (the `mas` feature still
   gates SSH/process features).
4. `packaging/windows/README.md`: "Settings, help and terminal tabs" →
   "Settings and help tabs".
5. `docs/help-*.md`: verify none mention the terminal
   (`rg -n 'terminal|Terminal|chat|Chat' docs`); do not edit help otherwise.
6. `THIRD_PARTY_NOTICES.md` / `licenses/`: current tree has no
   alacritty_terminal/portable-pty entries; confirm and update only if the
   dependency audit changes.
7. Leave historical release notes untouched.

### Phase 7 — tests and verification

Automated, from AGENTS.md:

1. `cargo fmt --all -- --check`
2. `cargo clippy --release --locked --all-targets`
3. `cargo test --release --locked`
4. `cargo build --release --locked`
5. `git diff --check`
6. CI-equivalent UI suite: `cargo test --release --locked --features gpui-test-support`
7. Mac App Store gate: `cargo check --release --locked --features mas`
8. `node scripts/check-assets.mjs` after icon removal
9. `rg -i 'terminal|chat' src crates` and confirm only the approved false
   positives remain; `rg -n 'alacritty|portable-pty' Cargo.toml Cargo.lock`
   returns nothing.

Regression tests to add/keep:

- Restoring a session containing terminal tabs skips them, keeps editor tabs,
  and keeps the pane layout.
- Legacy settings with `terminal_*` keys load without error and are dropped on
  the next save.
- Custom keybindings naming removed terminal commands are ignored with warnings.
- Command palette/native menus contain no terminal or chat entries.
- Settings section indices still scroll to the right section (Attachments = 4).
- Editor/PDF search, scrollbars and status bar still behave as before.
- SSH workspace connect/edit/save works and no remote-terminal UI is referenced.

Native smoke test (per AGENTS.md, platform checks are still required):

- Open/switch/close/reopen tabs; split panes; drag tabs between panes.
- Switch workspaces and restart to confirm layout/session restore.
- Open Settings and jump to every section from the command palette.
- Check editor, PDF, image and binary tabs.
- Connect an SSH workspace, edit and save a file.
- Verify the terminal toggle/menu/shortcut/window are gone on macOS, Windows and
  Linux, including the Mac App Store (`mas`) build.

## 5. Risks and gotchas

- **Big-bang compile**: many modules reference `chat_panel` types, so the branch
  only compiles after phases 2–5. Review as one focused PR; do not promise
  bisectable commits.
- **Exhaustive matches**: `TabKind`, `ContextMenuKind`, `PanelScrollbarKind`,
  `ResourceMenuAction`, `ExtraCommand`, `CommandId`, `DialogAction` and
  `MessageKey` all have match arms that the compiler will flag; fix them by
  deletion, never by adding a catch-all that hides a real case.
- **Session compatibility**: do not bump the session format; rely on the existing
  unknown-kind skip and add a regression test. Never delete recovery data for
  editor tabs.
- **Settings compatibility**: old `terminal_*` keys must be tolerated. Do not add
  `deny_unknown_fields`.
- **Keymap compatibility**: removed command names must stay harmless in
  `settings.yaml`; warnings are acceptable, failures are not.
- **`CHILD_PROCESSES` is not terminal-only**: SSH, update helpers and process
  spawning still use it. Do not delete the capability or the `mas` comment.
- **False positives**: `terminal_callback` (IME), "terminal blank line"
  (paragraph terminator), Mermaid comments, Cisco syntax keywords, the Linux
  `.desktop` `Terminal=false` field and the GPL licence text are not this
  feature.
- **Icons**: `scripts/check-assets.mjs` and the SVG constants must agree; remove
  both together.
- **Product surface**: removing agent collaboration is user-visible. Coordinate
  README/release-note wording and support expectations.
- **SSH crate API**: `terminal_command()` is only used by the removed panel; if
  the crate is treated as a stable internal API, leave the method with a
  deprecation note instead of deleting it.

## 6. Definition of done

- [ ] No terminal/chat-panel module, tab kind, action, command, menu, shortcut,
      setting, i18n key, icon, asset or dependency remains.
- [ ] `rg -i 'terminal|chat'` matches only the documented false positives.
- [ ] `cargo tree` has no `alacritty_terminal` or `portable-pty`.
- [ ] Session/settings/keymap compatibility tests pass.
- [ ] `cargo fmt`, `clippy --all-targets`, `test`, `build` (with and without
      `gpui-test-support`) and the `mas` check pass.
- [ ] README, AGENTS.md, Makefile and Windows packaging notes are updated.
- [ ] No user-facing terminal or agent entry remains in menus, palette,
      settings, tab bar or help docs.