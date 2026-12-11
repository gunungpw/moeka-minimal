# Plan: extract config_store + history_store (+ prerequisites) into moeka-session

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: new crates/moeka-session owning the on-disk app-data
  formats and stores: config_paths (moved whole), app_settings,
  config_store (settings/sessions YAML formats + IO + revision
  tracker), history_store (undo journal + EditorSnapshot), plus
  the atomic_write cluster sliced out of editor/file_ops.rs
  (file_ops re-exports it; deadline checks use
  moeka_platform::fs_task::check_deadline).
- SidebarSortMode/FileListDisplayMode move with app_settings
  (view_types re-exports them). AttachmentPolicy types and impl
  stay in editor attachments.rs (impl is tied to navigation
  helpers); AppSettings::attachment_policy/workspace_link_policy
  become free functions attachments::attachment_policy_for /
  workspace_link_policy_for, call sites updated, and the two
  policy tests move to attachments.rs tests.
- Editor keeps working paths: editor/mod.rs replaces the four
  `mod` declarations with `pub(crate) use moeka_session::<mod>`
  aliases (app_settings existence also keeps the existing
  `use app_settings::{AppSettings, theme_kind_to_string}` line
  working); types.rs re-exports EditorSnapshot from history_store.
- session_store.rs (restore-apply, bookmark scheduling) stays in
  the editor unchanged; it reaches the moved types through the
  config_store/history_store aliases.
- Deps: directories, moeka-fs, moeka-i18n, moeka-platform,
  moeka-text, moeka-theme, moeka-ui, serde, serde_json,
  serde_yaml_ng, tempfile. No cycles (moeka-ui/text/theme/i18n
  are all below moeka-session).

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
