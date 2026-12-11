# Plan: extract search cores into moeka-search

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: new crates/moeka-search owning:
  - search module: OccurrenceReveal, sliced-scan helpers
    (search_slice_matches, next_search_slice_boundary, scan
    step enum/limits), reveal-range helpers, and
    search_replacements (regex capture expansion). The matcher
    itself already lives in moeka-fs::search; icon path consts
    and the impl EditorView panel stay in the editor.
  - workspace_search module: WorkspaceSearchResult/Match/Resume
    types (moved from view_types.rs, which re-exports them),
    SearchPathFilter, sort_search_results + date cache,
    take_pending_workspace_search_navigation, and the scan
    engine (search_file_window, search_directory_batch,
    WorkspaceSearchBatch, char-boundary helpers). Panel UI,
    disclosure/viewport state, status/staging stay in editor.
- Seam: classify_file_kind_for_bytes stays in the editor; the
  scan engine calls moeka_fs::content::classify_content inline
  with the same Markdown|Text predicate as
  FileKind::supports_text_search.
- Editor keeps working paths: search.rs and
  workspace_search.rs remainders glob re-export the crate
  modules; view_types re-exports the three result types.
  Deadline checks use moeka_platform::fs_task::check_deadline.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
