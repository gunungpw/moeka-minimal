# Plan: remove LaTeX/MathJax rendering

- Status: in progress (working tree; not committed)
- Scope: full removal of LaTeX math rendering (MathJax) and, with it, the
  entire generated-preview system of which Math was the last remaining
  kind (Mermaid was removed first). Display-math blocks ($$...$$, \[...\])
  and inline $...$ math stay in notes as literal source text with the
  existing protection from custom inline syntax; they render as ordinary
  paragraph text. Regular image previews are NOT touched: the preview
  overlay, image zoom/fit actions, and inline image rendering stay.
- Compatibility: no session/settings schema bump. Generated-preview
  caches, tab caches, and preview view state are in-memory only (never
  persisted), so deleting them needs no migration. Note content is never
  rewritten; $$ blocks round-trip verbatim.

## Delete outright

- mathjax-svg-rs dependency and the vendored boa_engine / boa_parser
  patches (Cargo.toml [patch.crates-io] boa entries + vendor/boa_engine/
  (389 files) + vendor/boa_parser/ (119 files)); Boa existed only to run
  MathJax and only needed vendoring for its ICU pin conflict.
- src/markdown.rs: BlockPreviewKind/BlockPreview, assign_block_preview,
  DisplayMath preview assignment and display_math_ranges post-processing.
- src/editor/helpers.rs: MathJax renderer + render_math_* /
  normalize_math_preview_source / scale_math_preview_svg /
  apply_math_preview_theme, build_generated_block_preview_svg and its
  error-svg/font-family helpers, generated-preview raster loaders
  (load_generated_preview_*_from_svg*, load_render_image_from_svg_with_limits,
  generated_preview_fontdb), intrinsic/fit generated-preview sizing,
  inline-math placeholder machinery (inline_math_cache_key,
  add_inline_math_display_replacements, inline_math_display_range,
  keep_inline_math_placeholders_unwrapped, apply_inline_math_row_heights),
  block_preview_is_active, SOURCE_MATH_HIGHLIGHT_LANGUAGE tagging.
  Confirm resvg/usvg direct deps have no remaining callers before
  dropping them (GPUI's own copies are unaffected).
- src/editor/text_layout.rs: inline_math_row_heights + its tests.
- src/editor/mod.rs: GeneratedPreviewTabCache, generated-preview fields
  (svg/overlay caches, views, keys, rerender task/pending, code-mode
  preview key, generated click/image/zoom/action areas, hover/opacity
  state for generated previews), refresh/rerender/invalidate/prune/
  retire/visible/ensure/schedule generated-preview functions, stable
  layout context preview arms, sync_generated_preview_action_opacity.
- src/editor/pane.rs + tabs.rs: tab_generated_preview_cache stash/
  restore/retire plumbing and generated pane_state fields.
- src/editor/element.rs: generated-preview layout/paint/hover-action
  sections, push_inline_math_images, generated_preview_heights_changed
  and its prepaint frame flag, generated_preview_code_mode_active and
  action visibility helpers, generated cursor styles.
- src/editor/input.rs: toggle_generated_preview_overlay,
  generated_preview_cache_key_for_line, generated-preview click/
  double-click/action handling, preview_cache_key_for_offset expansion.
- src/style.rs: code_block generated_preview_* style fields.
- src/editor/profiler.rs + info_panel.rs: generated-preview snapshot
  fields.

## Simplify (shared code other features still use)

- Preview overlay stays for regular images: open_preview_overlay always
  opens at zoom 1.0 (the Math double-zoom special case goes);
  preview_overlay.rs drops generated-kind sizing and the generated
  overlay-cache reload branch. GeneratedPreviewAction loses its
  Code/Copy variants (generated-only) and is renamed PreviewAction;
  Fullscreen/Restore/ZoomIn/ZoomOut overlay actions for images stay,
  with their self_drawn styles (field names kept unless a mechanical
  rename proves safe against persisted theme data - check first).
- inline_math_spans stays as parser metadata: it still protects math
  content from custom inline syntax (existing markdown.rs tests cover
  this). All rendering uses (display replacements, row heights, image
  placeholders in element/table_cell_render) are deleted.
- fold.rs/search.rs/outline.rs/whitespace.rs/scaling.rs: preview
  ownership checks (block_preview.is_some()) are removed; $$ blocks are
  ordinary paragraph lines, code fences keep their existing generic
  fence-group handling. toggle_generated_preview_fold is deleted.
- Tests: Math-preview-specific tests are deleted (helpers render tests,
  inline-math placeholder tests, element code-mode/height tests, input
  math-overlay test, markdown preview-detection tests). Generic tests
  that used $$ as the example block are retargeted to fences/tables/
  images or dropped where the behaviour they named no longer exists;
  lazy/incremental projection tests keep their equivalence intent with
  $$ treated as plain paragraph text.
- README.md: drop LaTeX from the feature list. docs/help-*.md still has
  a LaTeX example; per AGENTS.md help docs change only on explicit
  request - flagged as follow-up, not edited here.

## Compatibility rules

- No schema bump; no persisted preview state exists to migrate.
- Note content never rewritten: $$ / $...$ / \[...\] round-trip verbatim.
- Regular image behaviour (inline images, fit-width, overlay zoom/pan,
  copy/fullscreen actions) must be unchanged.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo test --release --locked
    cargo build --release --locked
    cargo test --release --locked --features gpui-test-support
    cargo check --release --locked --features mas
    git diff --check
    cargo tree -i mathjax-svg-rs   # must report not found
    cargo tree -i boa_engine       # must report not found
    rg -i 'mathjax|latex|generated_preview|block_preview' src crates Cargo.toml README.md

Remaining rg hits must be classifiable: inline_math_spans parser
metadata and its protection tests, generic $$ fixtures in tests, this
plan. scripts/check-assets.mjs needs Node (unavailable here); verify
deleted vendor dirs / assets are unreferenced with rg instead. Native
UI smoke test required before release (note with $$ block shows source
text; images still open overlay at 1x; search/fold across math works).
Note: editor::render::tests::sidebar_renders_with_root and
editor::session_store::legacy_multi_root_session_restores_only_the_notes_folder
were observed flaky in the full gpui-test-support suite during the
Mermaid removal (pass in isolation and in other full runs).