# Plan: extract quick-open scoring into moeka-search

- Status: in progress (working tree; not committed)
- Scope: move the free core of editor/quick_open.rs (file
  collection walk, recent-files ranking, wiki-link collectors,
  fuzzy + pinyin scoring) into crates/moeka-search/src/
  quick_open.rs, plus QuickOpenResult/WorkspaceFileCandidate
  from view_types.rs (view_types re-exports them). The
  impl EditorView panel and render_highlighted_text stay in
  the editor; filesystem tests move with the core (tempfile
  dev-dependency).
- Seams: pinyin dep moves to moeka-search; deadline via
  moeka-platform fs_task; should_skip_path and
  is_markdown_path via moeka-fs; i18n runtime texts via
  moeka-i18n.
- Editor keeps working paths: quick_open.rs remainder glob
  re-exports moeka_search::quick_open::*; menus/mod.rs paths
  unchanged.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
