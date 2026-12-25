# Repository improvement plan (2026-12-10)

- Status: Phases 0–1 done 2026-12-10; Phase 2 structure work landed
  2026-12-11 (domain splits + crate extractions, 17 workspace crates;
  see §5 addendum). Phase 1 error visibility/unwrap hardening/fold-search
  coverage landed 2026-12-16 (`87ffd1d`); trailing extraction plans
  (`source_edit`, `code_commands`, `quick_open`, `embedded_editor`) are
  archived. Remainder: `element.rs` internal paint split,
  `helpers.rs` audit, vendored-GPUI re-audit at the next upstream release.
  2026-12-25 optimization pass (working tree): AVIF/rav1e feature removed
  from `image` (AVIF stays native), `sysinfo` narrowed to `system` and moved
  to dev-dependencies for benchmarks, root `pinyin` and unused `windows`
  deps removed, Windows deps aligned on `windows 0.62`, session/recovery
  document text shared via `Arc<str>`, startup settings loaded once, padded
  Dock icon pre-baked, `dist` profile (thin LTO, 1 CGU) wired into packaging,
  parser post-processing split into focused helpers.
- Baseline: `main` @ `009dc4c`, clean worktree, v0.1.41 (`Cargo.toml`);
  current head `924e15d` plus the attachments extraction (v0.1.42)
- Companion: `plans/simple-markdown-notetaking.md` (the simplification program
  this plan updates — most of its Tier 1/2 is already landed)

## 1. Executive summary

Moeka has already executed the hard part of the simplification program:
terminal, SSH/self-update, PDF viewer + PDF/PNG export, minimap, theme
debugger, code-file editing/syntax highlighting, Mermaid, LaTeX/MathJax,
WYSIWYG table editor, front-matter UI, Tantivy, JXL, multi-workspace, and
`serde_yaml`→`serde_yaml_ng` are all gone (see `git log`). The codebase is
in good health — zero `TODO`/`FIXME` in `src/`, one crate split out cleanly
(`crates/moeka-fs`), a serious CI/release pipeline, and 1,377 inline tests.

What remains is not more feature deletion by default. It is:

1. **Close out the simplification program honestly** — the Tier-3 items
   (split panes, multi-cursor, `embedded_editor`, 32 themes, 12 languages,
   remote-image fetching) are decision-gated, not automatically right to cut.
2. **Fix verifiable defects** — a real open bug (#92), a vacuously-passing CI
   test filter, stale `plans/` statuses, and README drift.
3. **Attack the two structural risks** — the ~590-line `EditorView` god
   struct in 12–13k-line files, and the 97k-line vendored GPUI tree that
   blocks upstream upgrades and Dependabot.

## 2. Evidence (measured 2026-12-10)

| Metric | `simple-markdown-notetaking.md` baseline | Now | Δ |
|---|---|---|---|
| `src/` `.rs` files | 153 | 133 | −20 |
| `src/` lines | 214,414 | 162,223 | −52,191 (−24%) |
| `#[test]` occurrences | 1,897 | 1,377 | −520 (removed-feature tests) |
| `Cargo.lock` packages | 912 | 756 | −156 |
| `vendor/` GPUI lines | — | 97,115 (3 crates) | patched fork of gpui v0.3.0 |

Largest files (the refactoring surface):

| File | Lines | Note |
|---|---|---|
| `src/editor/mod.rs` | 13,118 | `EditorView` struct alone: lines 2058–2650 (~590 lines) |
| `src/editor/element.rs` | 12,183 | layout/painting |
| `src/editor/helpers.rs` | 7,227 | incl. remote-image fetch (`ureq`, line 6572) |
| `src/markdown.rs` | 6,299 | core — keep |
| `src/style.rs` / `src/theme.rs` | 5,847 / 4,111 | 32 `ThemeKind` variants |
| `src/i18n.rs` | 4,727 | 12 `UiLanguage` variants, 12 `docs/help-*.md` |

Healthy signals: no `TODO`/`FIXME`/`todo!()` in `src/`; `tests/` holds only
fixtures (all tests inline, which suits GPUI event tests); CI
(`.github/workflows/ci.yml`) runs fmt + clippy + full
`gpui-test-support` suite + `mas` gate + secret scan on 3 OSes; release
pipeline (8 artifacts, signed macOS, Homebrew Cask job) is unusually
rigorous for a project this size.

## 3. Findings, prioritized

### P0 — defects and false confidence (fix first, all small)

1. **CI runs a test suite that no longer exists.**
   `.github/workflows/ci.yml:247` runs
   `cargo test … editor::chat_panel::tests`; `chat_panel` was deleted with
   the terminal (`3908f9e`). `rg chat_panel src` → no matches, so the filter
   matches zero tests and passes vacuously. Remove the step (or retarget it
   at a real module) and add a guard: `cargo test … -- --list` sanity or
   fail if a named filter matches 0 tests.
2. **README advertises removed features.** `README.md:15` describes
   "Multiple workspaces… starred-files section… switching preserves…"
   but the app is now a single notes folder (`src/editor/workspace.rs:1-3`:
   "Multi-workspace state parking and switching were removed").
   Reconcile README with the single-folder product; audit the other
   bullets the same way (e.g. anything implying in-app PDF/diagrams).
3. **`plans/*.md` statuses are stale.** 13 of 14 plans say
   "in progress (working tree; not committed)" for work already landed in
   `009dc4c` history. Delete landed plans (keep them in git history) or
   mark them `done @ <sha>`; keep only `simple-markdown-notetaking.md` +
   this plan as living documents. This is the Phase-0 hygiene the original
   plan asked for, still undone.
4. **Empty tracked file `src/editor/hhh.rs`** (0 bytes, unreferenced).
   Delete it.
5. **Open bug #92 — image paste fails in standalone files** (no workspace
   open): pasting `Cmd+V` into a file opened directly from Finder errors
   instead of saving next to the document. Take the attachment-directory
   resolution in `src/editor/attachments.rs` and fall back to the
   document's parent directory when no root is set. Add a regression test
   next to the existing attachment-directory tests
   (`attachments.rs:933,1154,1204`). This is the only concrete,
   reproducible user bug currently open (#89 has an empty body, #87 is a
   screenshot-only macOS top-bar flash on 0.1.37 — retest on current
   `main` before scheduling).

### P1 — finish Tier 1/2 leftovers (already decided in principle)

6. **Remote images still fetch over the network at render/menu time.**
   `ureq` remains in `Cargo.toml:50` with call sites in
   `helpers.rs:6572`, `navigation_io.rs:264`, `menus.rs:1117` — exactly
   the Phase-1 item 5 the simplification plan said to close. Decide:
   (a) placeholder + explicit user-initiated download-on-paste only, then
   delete `ureq`; or (b) keep, but document the privacy/offline behaviour.
   Either way it should be a decision, not an accident. Note issue #92's
   fix must not regress this.
7. **Add `cargo machete` to CI** (Phase-0 item 3, still not done) so
   unused deps fail loudly — cheap insurance after 156 lockfile packages
   were shed.
8. **Dependabot backlog.** 7 open PRs, including majors that need human
   review: `resvg 0.45→0.50` (#22, touches SVG rendering in
   `platform/image_decode.rs`), `actions/*` majors (#19–21, #91).
   Batch the Actions bumps (pin-to-SHA policy per `AGENTS.md`); schedule
   resvg as its own tested change. Note vendored GPUI path deps cannot be
   Dependabot-bumped at all (see P2.10).

### P2 — architecture (decision-gated; do after P0/P1)

9. **Split the `EditorView` god struct by domain instead of deleting
   panes/multi-cursor outright.** The struct spans ~590 lines; the three
   biggest files (`mod.rs` 13.1k, `element.rs` 12.2k, `helpers.rs` 7.2k)
   are where every feature removal's blast radius came from. Group fields
   into `DocumentState` / `LayoutState` / `SessionState` / `SearchState`
   / `SidebarState` sub-structs (mechanical, behaviour-preserving), then
   split `element.rs` by domain (render already has `render_pane.rs` as a
   precedent). This pays off regardless of the Tier-3 decisions below —
   it is what makes future removals file deletions instead of archaeology.
10. **Vendored GPUI (97k lines).** `vendor/gpui{,_platform,_scheduler}`
    exist to drop the Windows manifest feature and tolerate late test
    wakes (`Cargo.toml:147-158`). Costs: no Dependabot, manual rebase per
    upstream release, ~97k lines to review around. Plan: (a) upstream the
    scheduler tolerance if still needed, (b) re-evaluate at the next GPUI
    release whether the manifest workaround is still required, (c) until
    then, document the delta in one place (`vendor/README` — check it
    stays accurate) and diff-check on every bump.
11. **Tier-3 product decisions (from `simple-markdown-notetaking.md` §8,
    still open):**
    - Split panes (`actions.rs:125-128`, `pane.rs:894` `split_pane_with_tab`,
      session restore in `session_store.rs`): keep or cut? Cutting is the
      single biggest remaining simplification (~283 pane refs historically)
      but also the riskiest for session-format compatibility.
    - Multi-cursor (`extra_cursors` across `handlers.rs`, `input*.rs`,
      `element.rs`, `fold.rs`, …): a genuine editor feature, deeply wired
      into input/IME. Cutting it saves complexity but removes capability
      users may rely on; `embedded_editor` (10 files) likely goes with it.
    - Themes: 32 variants + 10k lines of `theme.rs`/`style.rs` vs system
      light/dark. Audience decision, not a technical one.
    - Languages: 12 UI languages + 12 help files. Freeze vs keep — audience
      decision; if frozen, `docs/help-zh-cn.md` remains the sync reference
      per `AGENTS.md`.
    Recommendation: decide panes + multi-cursor first (they gate the
    session format), themes/languages second (they gate asset/i18n volume).

### P3 — features from open issues (only after P0–P2 are decided)

Worthwhile, in rough size order: disable-auto-pair setting (#88, small,
pure settings plumbing); read-only mode (#69, medium — well-scoped);
Windows installer + `.md` association (#53, medium, packaging);
custom image-save location (#85, small-medium, builds on #92 fix);
RTL/BiDi (#64, large — GPUI text-layout level, defer unless a maintainer
champions it); S3/sync (#79, #55) and native agent (#77) — explicitly out
of the "simple notes app" scope, park or decline in the issues.

Performance: #89 ("Intel Mac input lags") has no repro details. If it
recurs, profile with the existing off-by-default `profiling` feature
(`MOEKA_PROFILE=1 …`, see `AGENTS.md`) on Intel hardware before touching
`element.rs`/`input_ime.rs` hot paths — do not guess.

## 4. Phased roadmap

| Phase | Scope | Size | Gate |
|---|---|---|---|
| 0 — hygiene (1 PR, days) | Delete `hhh.rs`; fix CI `chat_panel` step + zero-match guard; README reconciliation; archive landed `plans/*.md`; add `cargo machete` to CI | XS–S | Full §7 gate of the simple-markdown plan |
| 1 — bug + leftovers (1–2 PRs) | Fix #92 (standalone-file image paste) + regression test; decide & implement remote-image policy (#P1.6); batch Dependabot Actions bumps; schedule resvg bump separately | S–M | §7 gate + manual paste/recovery pass on macOS |
| 2 — structure (rolling, behaviour-preserving) | Group `EditorView` fields by domain; split `element.rs`; document/reduce `vendor/` delta at next GPUI bump | M (mechanical) | §7 gate per PR; no behaviour change |
| 3 — Tier-3 decisions | Panes, multi-cursor/`embedded_editor`, themes, languages — each its own PR behind an explicit decision record in `plans/` | L each | §7 gate + old-session-fixture load tests (§6 of simple-markdown plan) |
| 4 — distribution (optional) | Only if platform set shrinks: drop MAS/Homebrew/cross-compile targets, possibly un-vendor GPUI | M | `make test-publish-release`, Homebrew check |

Explicitly **not** recommended: continuing Tier-1/2-style deletions beyond
what's listed (the remaining surface is core editor behaviour, not leaf
subsystems); feature-flagging removals (`simple_mode` lesson); a rewrite.

## 5. Acceptance criteria

- [x] CI contains no reference to deleted modules; a zero-test filter fails loudly. (Phase 0, 2026-12-10: `chat_panel` step removed; "Guard against vacuous test filters" lists the suite and checks every `::` filter token in the workflows against it.)
- [x] `README.md` features match shipped behaviour (single notes folder). (Phase 0)
- [x] `plans/` contains only living plans; landed ones archived with commit SHAs. (Phase 0: `plans/archive/` + index README)
- [x] Issue #92 fixed with regression test; `rg ureq src` result matches the recorded remote-image decision. (Phase 1: empty workspace root falls back to the document folder in `attachments.rs`; two regression tests. Remote-image policy decided: never fetch — display/thumbnail/Save-As fail with the localized `RemoteImageNotDownloaded` message, Copy Image copies the URL; `ureq` removed from `Cargo.toml`/`Cargo.lock`.)
- [x] `cargo machete` clean in CI; Dependabot PRs merged or explicitly deferred with a reason. (Machete: Phase 0. Actions bumps applied locally from PRs #91/#21/#20/#19 — setup-node v7.2.0, setup-go v7.1.0, setup-python v7.1.0, download-artifact v8.0.2; the PR branches auto-close once this lands, #19 needs a rebase since its base predates the `remote_servers` removal. #16 anyhow already at 1.0.105 on main — close as superseded. #17 bindgen and #22 resvg deliberately deferred to separate tested changes.)
- Follow-up (docs sync, needs explicit request per `AGENTS.md`): the help
  welcome pages embed a remote image (`docs/help-en.md:12`, all languages)
  which now renders as a placeholder in-app; replace with a local asset
  when docs are next synchronized.
- [x] `EditorView` split into domain sub-structs; no file > ~8k lines outside `markdown.rs`. (Phase 2 progress 2026-12-10, all behaviour-identical moves, tests green: `element.rs` 12,183 → 8,936 via `line_diff_paint.rs`, `fold_paint.rs`, `code_block_paint.rs`, `line_paint.rs`, `table_gutter_paint.rs`, `inline_overlay.rs`; `mod.rs` 13,118 → 10,664 via `view_types.rs`, `display_types.rs`, `decoration_edit.rs`, `pending_display.rs`, `scrollbar_methods.rs`; new crates `moeka-text` and `moeka-markdown` with clean GPUI-free APIs; `vendor/README.md` documents the two GPUI deltas. Done since: `moeka-line-diff` crate (production deps moeka-text + moeka-markdown; `ease_out` inlined with a mirror comment; `WrapBoundaryAffinityKind` moved into it and re-exported from `editor::types`; the one `helpers::build_display_text` integration test relocated to `editor/mod.rs` tests), `moeka-theme` crate (gpui-only; `#[cfg(test)]`-gated helpers `ALL`/`set_color`/`set`/`clear` ungated), `moeka-i18n` crate (`[lib] path = "src/i18n.rs"`, `rt!` macro path fixed to `$crate::runtime::`, audit guard kept in the app crate as `src/i18n_audit.rs` scanning workspace + crates/*/src minus moeka-i18n/moeka-fs), `moeka-ui` crate (style + ui + wrapped_line + actions + platform fonts; `platform::fonts` re-exports `moeka_ui::fonts`), and `mod.rs` impl#2 → `display_cache_methods.rs`. Workspace now has 7 crates. Done since: tabs domain → `tabs_state::TabsState` (17 fields, accesses now `self.tab_state.<field>`) on 2026-12-11. Done since: file-list domain → `file_list_state::FileListState` (24 fields, accesses now `self.file_list.<field>`) and outline/info/utility-panel domain → `right_panel_state::RightPanelState` (35 fields, accesses now `self.right_panel.<field>`; `scroll_anim_epoch` stays at the root) on 2026-12-11. No named domain groups remain; further splits can follow demand. Done 2026-12-11: sidebar domain → `sidebar_state::SidebarState` (44 fields, accesses now `self.sidebar.<field>`; the four `pub(super)`-typed fields kept at `pub(super)`), trailing tests → `editor/tests.rs`, panel widths → `panel_width_methods.rs`, history → `history_methods.rs`, clipboard/format → `clipboard_methods.rs` (`mod.rs` 9,530 → 6,859 lines; two methods narrowed to `pub(super)`). Platform wiring was split into `moeka-platform` (core: `NativeImageDecoder` trait + `rgba_len`) plus `moeka-platform-win` (WIC backend, windows single-instance), `moeka-platform-macos` (ImageIO backend, NSWorkspace module), and `moeka-platform-linux` (libheif backend) on 2026-12-11; each OS crate compiles near-empty off its target OS, and `src/platform/mod.rs` re-exports the selected impls so call sites are unchanged. The remaining mixed-cfg platform files were trait-split the same day: `fs_task`, `keys`, `capabilities` (root `mas` feature now forwards to `moeka-platform/mas`), and the `file://` URL helpers moved into `moeka-platform` core; `shell` became a core orchestration module behind a `ShellBackend` trait (NSWorkspace in moeka-platform-macos, `opener` in -win/-linux); `trash` likewise behind `TrashBackend` (statfs probes in -macos/-linux, drive-type probe + COM-thread Trash in -win); `clipboard`, `dialog`, and `motion` backends moved per-OS; `security_scope` macOS impl moved to moeka-platform-macos with the stub in core; `window_chrome` OS calls moved to -win/-macos operating on raw `HWND`/`NSView` pointers (gpui handle extraction stays in the facade). Retained in the facade by design: `window_state.rs` (gpui display-bounds and editor config coupling; its only OS-specific bit is the macOS no-op) and the non-URL parts of `paths.rs` (`CARGO_MANIFEST_DIR`-based asset search semantics), plus the `ExportFile` staging in `clipboard.rs`. Top scalars and tail free functions were extracted to `editor/view_helpers.rs` on 2026-12-11. Split-pane entry points were removed 2026-12-10 (actions, keybindings, palette commands, tab context-menu items, drag-split targeting, MoveTab command/picker; orphan assets and legacy star/session migrations also removed), and the pane model was then collapsed the same day: `pane.rs` deleted (`Pane`/`PaneState`/`pane_state!`/`PaneLayout`/swap machinery gone), `render.rs` leaf iteration and divider rendering removed (`render_pane_leaf` renders the sole pane directly), `session_store` saves flat tab lists and flattens old split-layout records on restore (focused leaf's active tab wins). Retained deliberately: `PaneId` as a constant async-identity token and the `pane_bounds`/`pane_*_views` maps (single-entry in practice) — simplify those last when touching the async-identity call sites. Full workspace suite is green under cargo-nextest (1,391 passed); the vendored scheduler patch was extended to tolerate `moeka-filesystem` thread wakes during tests (see `vendor/README.md`). Post-refactor addendum (2026-12-11, `924e15d` + attachments working tree): the size half is met (`element.rs` 7,897, `helpers.rs` 7,226, `mod.rs` 6,428 lines; `src/editor` 106k lines vs 50k in crates). Follow-ups not covered by this criterion: `element.rs` internal paint-domain split, `helpers.rs` audit, `pane_*_views` single-entry cleanup, and the deferred `source_edit` extraction (needs the `input_ime` source-context subset severed).
- [x] Tier-3 decisions recorded (keep/cut per item) before any Phase-3 PR opens. Recorded in `plans/tier3-decisions.md` (2026-12-11): multi-cursor KEEP, themes KEEP all 32, languages KEEP all 12; split panes already CUT (`384f933`). Vendored-GPUI re-audit deferred to the next upstream GPUI release (upstream still v0.3.0).
- [x] Crate-extraction programme (2026-12-11, `924e15d`): decoration core → `moeka-markdown`, `text_input` → `moeka-ui`, profiler → `moeka-profiler`, settings/session/history → `moeka-session`, fold+outline → `moeka-fold`, search cores → `moeka-search`, watch service → `moeka-watch`; attachments → `moeka-attachments` in the working tree on top of `924e15d`. Deferred: `source_edit` (see above) and the quick-open scoring core. Per-extraction plans archived under `plans/archive/`.
- [ ] Every phase: `cargo fmt --check`, clippy `--all-targets`, full test
      suite incl. `gpui-test-support`, `git diff --check` — per `AGENTS.md`.

## 6. Risks

- Phase 3 (panes/multi-cursor) touches the session format — old-config load
  compatibility tests are mandatory, per the simple-markdown plan §6.
- Splitting `EditorView` is mechanical but touches everything; land it in
  small, separately-green PRs, never combined with a behaviour change.
- Vendored GPUI divergence grows silently; the next upstream GPUI release
  is the forcing event to re-audit the delta.
- README/plan staleness (#P0.2–3) recurs unless Phase 0 adds the CI guard —
  documents drift when nothing checks them.
