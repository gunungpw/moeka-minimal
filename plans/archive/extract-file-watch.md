# Plan: extract file_watch into moeka-watch

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: move src/editor/file_watch.rs whole into a new
  crates/moeka-watch (lib.rs). It is already a pure service:
  WatchService/WatchRequest/FileObservation/WatchBatch,
  bounded per-window watcher registry with retirement, notify
  watching with polling fallback, snapshot refresh helper.
  No impl EditorView exists in the file; the editor keeps the
  spawn/apply loop (mod.rs poll call sites).
- Seams: platform fs_task via moeka-platform; should_skip_path
  and is_markdown_path via moeka-fs; atomic-write temp check
  via moeka-session; EditorSnapshot via moeka-session;
  i18n runtime texts via moeka-i18n; gpui only for
  BackgroundExecutor in retire_abandoned. Tests move with the
  file (tempfile as dev-dependency).
- Editor keeps working paths: mod.rs replaces `mod file_watch;`
  with `pub(crate) use moeka_watch as file_watch;`.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
