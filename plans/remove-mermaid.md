# Plan: remove Mermaid rendering

- Status: in progress (working tree; not committed)
- Scope: full removal of in-app Mermaid diagram rendering and Mermaid
  source-mode highlighting. Mermaid fenced blocks stay in notes untouched
  and render as ordinary fenced code blocks (visible source text, generic
  fold/search behaviour). LaTeX/Math previews are NOT touched:
  BlockPreviewKind::Math, MathJax, and the generated-preview cache/overlay
  system stay; only the Mermaid variant and its async worker go.
- Compatibility: no session/settings schema bump. The mermaid_style /
  mermaid_theme settings were already dropped in an earlier change;
  existing tests (removed_mermaid_settings_are_ignored_and_not_saved in
  config_store.rs / app_settings.rs) keep proving legacy keys are
  ignored on load and not re-saved. Cached preview keys are content-derived
  (__generated_preview__:mermaid:...); with no producer left they are
  simply never looked up again.

## Delete outright

- ondine dependency (Cargo.toml, git-pinned compiler crate) and its
  Cargo.lock subtree.
- src/editor/mermaid_worker.rs (1,194 lines: MermaidPreviewWorker,
  scheduling/preview-cache submodules, EditorView queue/start/invalidate
  methods, PaneState layout invalidation, and their tests).
- src/editor/helpers.rs rendering section: render_mermaid_block_preview_svg,
  mermaid_accent_color, mermaid_fill_palette,
  color_mermaid_existing_fills, plus helpers left with no caller
  (append_svg_style_element, resolve_svg_css_variables,
  materialize_svg_color_mixes, parse_srgb_color_mix - confirm by
  dead-code warnings before deleting each).
- Mermaid source highlighting in helpers.rs:
  apply_mermaid_block_highlighting, is_mermaid_language,
  mermaid_link_len, mermaid_quoted_end, is_mermaid_word_char, and
  apply_language_highlighting (its only dispatch was Mermaid; the other
  language highlighting was already removed).
- tests/fixtures/mermaid-gallery.md (only consumed by the deleted
  gallery test).

## Simplify (shared code other features still use)

- src/markdown.rs: drop BlockPreviewKind::Mermaid, OpenMermaidBlock
  tracking in the pulldown-cmark event loop, the mermaid cache-key arm.
  A mermaid fence keeps code_language = Some("mermaid") and
  CodeBlockFence treatment like any other fence.
- src/editor/helpers.rs: generated_preview_raster_scale,
  build_generated_block_preview_svg, error-svg title, and
  source_markdown_decoration become Math-only. Editor/overlay raster
  limits existed only for Mermaid-class charts
  (GENERATED_PREVIEW_EDITOR_*_MAX_*, GENERATED_PREVIEW_OVERLAY_*_MAX_*,
  GENERATED_PREVIEW_RASTER_SCALE): delete those branches/constants;
  Math keeps its existing unlimited-scale path.
- src/editor/mod.rs: remove mod mermaid_worker, the
  mermaid_preview_worker field/init, invalidate_mermaid_preview_jobs()
  and start_mermaid_preview_worker() calls, the Mermaid branch in
  refresh_generated_block_previews_with_mode, and
  mermaid_preview_needs_refresh / mermaid_preview_is_pending checks in
  visible_generated_previews_need_rendering (they only ever matched
  Mermaid keys). Preview overlay is_chart becomes always-false paths in
  mod.rs / preview_overlay.rs (Math behaviour unchanged).
- src/editor/scaling.rs: drop mermaid_previews_in_flight() and
  mermaid_preview_needs_refresh() disjuncts.
- Tests that used a Mermaid block merely as the generic generated-preview /
  fenced-block example switch to a $$ math block (element, input
  overlay-zoom) or keep the fence as plain code (fold/search/outline/
  whitespace/markdown_format fixtures - verified by running them).
  Preview-system tests unique to Mermaid (ondine colours, gallery, mindmap,
  raster budgets, intrinsic height, source highlighting) are deleted;
  source_table_and_mermaid_*_projection_* tests are renamed to
  code-block wording and keep their lazy/incremental equivalence intent.
- src/theme.rs: code_palette comment no longer mentions Mermaid.
- README.md: drop Mermaid from the feature list. docs/help-*.md still
  shows a Mermaid example; per AGENTS.md help docs change only on explicit
  request - flagged as follow-up, not edited here.

## Compatibility rules

- No schema bump; legacy mermaid_* settings keys ignored as today.
- Note content is never rewritten: mermaid blocks round-trip verbatim
  (existing markdown_format verbatim-copy test covers this).
- Math preview behaviour (render, zoom overlay, code-mode freeze, caches)
  must be byte-for-byte the previous Math paths.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo test --release --locked
    cargo build --release --locked
    cargo test --release --locked --features gpui-test-support
    cargo check --release --locked --features mas
    git diff --check
    cargo tree -i compiler   # must report not found
    rg -i mermaid src crates Cargo.toml README.md

Remaining rg hits must be classifiable: legacy-settings tests, generic
fence fixtures in tests, and this plan. scripts/check-assets.mjs needs
Node (unavailable in this environment); verify the deleted fixture is
unreferenced with rg instead. Native UI smoke test (open a note with a
mermaid block: shows source, folds/search work, math preview still
renders) is required before release.