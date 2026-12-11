# Plan: extract fold + outline computation into moeka-fold

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: new crates/moeka-fold (gpui dep only for
  OutlineHeading.text SharedString; plus moeka-markdown,
  moeka-text, serde_yaml_ng) owning:
  - fold.rs core: front-matter fold geometry/navigation, heading
    and code fold ranges, search-unfold anchors, fold-anchor
    remapping (FoldEditMap), edit-planning glue for folded
    deletes. The impl EditorView blocks stay in the editor.
  - outline.rs core: OutlineHeading, SourceOutline +
    checkpoints, MarkdownOutlineIndex (lazy/eager rebuild and
    incremental updates), heading extraction. Panel layout
    cache/motion types and rail rendering stay in the editor.
- Transfer seam: PendingLineDisplayTransfer stays in the editor
  (it embeds the display cache). remapped_fold_anchor_offset and
  remap_outline_line instead take the new scalar
  fold::FoldAnchorTransfer in moeka-fold; editor call sites
  construct it from the pending transfer fields.
- cfg(test)-only core items used by staying editor tests
  (source_outline_headings, reconcile_front_matter_caret,
  SourceOutline.updated_lines) become unconditional pub items.
- Editor keeps working paths: editor fold.rs and outline.rs
  remainders add `pub(crate) use moeka_fold::fold::*` /
  `::outline::*` glob re-exports, so fold::/outline:: paths and
  every test are unchanged except the two transfer-literal tests.
- session_store-style restore logic is unaffected; large
  document bench keeps reaching MarkdownOutlineIndex through
  editor::MarkdownOutlineIndex.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    git diff --check
