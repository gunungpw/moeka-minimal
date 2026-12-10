# Plan: remove Tantivy indexed search

- Status: in progress (working tree; not committed)
- Scope: delete the Tantivy-backed candidate index for workspace search.
  Search always runs the existing batched full scan
  (`search_directory_batch` via `schedule_workspace_search_batch`), which
  already handles batching, budgets, deadlines, and cancellation. The
  index was a pure superset filter (lowercase 2-gram AND query), so
  removing it changes only performance characteristics, never results:
  substring / case / whole-word / regex semantics come from the exact
  matcher (`find_search_matches`) either way.
- Compatibility: no persisted state. The index is in-memory, built lazily
  per root; deleting it needs no migration. Search results for a given
  query are identical; large workspaces scan more files per query.

## Delete outright

- tantivy dependency (Cargo.toml) and its Cargo.lock subtree.
- src/editor/search_index.rs (WorkspaceSearchIndex build/query + tests).
- EditorView index state in mod.rs: workspace_search_index,
  workspace_search_index_task, workspace_search_index_epoch,
  workspace_search_index_dirty_paths (+ inits, mod declaration).
- workspace_search.rs: ensure_workspace_search_index (background build),
  invalidate_workspace_search_index, mark_workspace_search_index_dirty.
- Call sites: invalidate in start_watching, mark-dirty in the file-watch
  change handler, ensure call in run_workspace_search, the
  "Prepare search" fs_task seed query, and the "Index workspace" /
  "Prepare search" operation-suppression checks that only existed for
  the index build/seed operations (and their i18n operation labels if
  the catalog has no other producer).

## Simplify

- seed_workspace_search_paths: keep the 150ms debounce + epoch/root
  guards, but seed pending_paths with the workspace root directly and
  start the first batch. No background index query remains.

## Compatibility rules

- Identical search results and ordering (candidates were re-sorted and
  fully scanned before; the scan path is unchanged).
- Files changed on disk are picked up by the next search scan exactly as
  before (dirty-path unioning only existed to patch index staleness).

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo test --release --locked
    cargo build --release --locked
    cargo test --release --locked --features gpui-test-support
    cargo check --release --locked --features mas
    git diff --check
    cargo tree -i tantivy   # must report not found
    rg -i 'tantivy|search_index|candidate_paths' src crates Cargo.toml

Remaining rg hits must be classifiable (e.g. unrelated "Index workspace
links" diagnostics in attachments.rs). Native UI smoke test required
before release: find-in-files over a folder with many files, rapid
query edits, and an external file change between searches.