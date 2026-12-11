# Plan: extract attachments into moeka-attachments

- Status: done in working tree on top of `924e15d` (commit pending at archive time); archived 2026-12-11
- Scope: move src/editor/attachments.rs whole into a new
  crates/moeka-attachments (lib.rs): AttachmentPolicy cluster
  (+ from_settings free-function constructors), policy
  directory/rewrite planning, WorkspaceLinkIndex build/rewrite,
  folder-template expansion, markdown path encoding. No
  EditorView/gpui coupling in the file.
- Seams: AppSettings + atomic_write via moeka-session;
  should_skip_path via moeka-fs; link parsing via
  moeka-markdown; fs_task deadline via moeka-platform;
  file:// URL helpers via moeka-platform::file_url;
  security-scope start/stop via moeka-platform core stub
  (non-macOS) / moeka-platform-macos (macOS), mirroring the
  binary platform facade; i18n runtime texts via moeka-i18n.
  Tests move with the file (tempfile dev-dependency).
- Editor keeps working paths: mod.rs replaces
  `mod attachments;` with
  `pub(crate) use moeka_attachments as attachments;`.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
