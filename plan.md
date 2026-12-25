# Moeka plan

## 2026-12-16 — Codebase improvement plan (landed; historical)

**Status:** Superseded by landed work: the P0/P1 items landed across `5fa12b0`, `fa1732a`, and `87ffd1d`. Keep as historical context; remaining follow-ups are tracked in `plans/repository-improvement-plan.md` (notably the `prepaint_document` split). `src/` is now ~101 files / 106k lines after later extractions.

# Moeka codebase plan — plan-first proposal (no code changes made)

**Scope/assumptions:** app + 17 workspace crates in this repo; vendored upstream code in scope only for its *patch surface*; no behavior/feature changes; legacy settings/session compatibility preserved. Effort is rough dev-time.

**Baseline evidence:** `src/` is 101 files / 112k lines; complexity concentrates in a few modules (`element.rs` 8,132 lines, `helpers.rs` 7,645, `mod.rs` 6,781, `menus.rs` 5,645; `crates/moeka-markdown` 6,727, `moeka-ui/style.rs` 6,014). Positives worth protecting: **zero** TODO/FIXME/HACK markers, no commented-out code, catalog-first i18n (163 `TextKey`s × 12 languages, 2,077 `rt!` uses) with an audit test, spec-driven palette/app-menus, and ~1,444 tests. The debt is structural and procedural, not marker-rot.

## Findings, prioritized

### P0 — Quick wins (low effort/risk, closes demonstrated failure modes)

**1. Single-source shortcut specs ↔ keybinding registrations**
- *Location:* `src/editor/shortcut.rs:973` (`BASE_COMMAND_SPECS`, 55 entries, only 33 carry shortcut strings; `alternate_shortcuts` always `&[]` at :964–1329) vs `src/main.rs` (~155 registrations in 5 `bind_keys` blocks; `binding()` helper ends in `.expect("valid built-in keybinding")`, :530–543).
- *Problem:* two hand-kept tables. Drift already visible: keybound commands with no hint shown (JoinLines `main.rs:737`, ToggleWordWrap, DuplicateLine, AddCursorAbove/Below…), ZoomIn bound twice but specified once. No test cross-checks the tables — this class already shipped a startup panic (fixed in `5fa12b0`).
- *Proposal:* (a) sync-guard test asserting every spec shortcut is registered and every registration is spec'd or allowlisted; fix current drift (populate hints / explicit allowlist; populate or delete `alternate_shortcuts`). (b) Later: generate registrations from specs.
- *Benefit:* eliminates a proven crash class. *Effort:* guard+drift fixes S (1–2d); generation M (3–5d). *Risk:* low (guard is test-only; generation must preserve user-override loader at `shortcut.rs:466–488`). *Deps:* none for (a).

**2. Provenance/doc drift after feature removals**
- *Location:* `THIRD_PARTY_NOTICES.md:12` still describes vendored `boa_engine`/`boa_parser` (removed with LaTeX/MathJax; `vendor/` now holds only GPUI crates); L11 links `src\wrapped_line.rs`/`src\ui\motion.rs`, which now live in `crates/moeka-ui/`. Also root `rust-version="1.100"` (`Cargo.toml:27`, toolchain 1.100.0) vs all 17 crates declaring `1.97` (e.g. `crates/moeka-fs/Cargo.toml:5`).
- *Proposal:* fix notices; align crate `rust-version` to 1.100 (effective MSRV is already 1.100 via GPUI 0.3.0).
- *Benefit:* trustworthy attribution/MSRV. *Effort:* XS (<½d). *Risk:* none.

**3. Collapse the duplicated real-time test-drain ritual**
- *Location:* identical 6-line drain block copy-pasted in 5 files (`editor/commands.rs:1468`, `editor/input.rs:2903`, `editor/render.rs:130`, `editor/workspace_tree.rs:404`, `text_input_context_menu_tests.rs:110`), built on `wait_for_idle` 1ms-poll/10s deadline (`crates/moeka-platform/src/fs_task.rs:101–112`) and required by the vendored scheduler patch (`vendor/gpui_scheduler/src/test_scheduler.rs:567–597`).
- *Proposal:* one shared test helper (e.g. `drain_fs_and_park(cx)`) in platform test support; migrate 5 sites. Keep the vendor patch (see non-changes), but stop paying its tax five times by hand.
- *Benefit:* fewer flake-prone wall-clock sleeps, single place to tune. *Effort:* S (1–2d). *Risk:* low (test-only).

### P1 — Robustness (1–2 weeks, low–medium risk)

**4. Silent failure sinks in paint/error paths**
- *Location:* `element.rs` discards paint results via `.ok()` (22 sites, e.g. `:7793–7821`); five overlapping reporting channels (`log_error!` ×20, `notify_diagnostic` ×19, `notify_error` ×48, `notify_fs_error` ×9, anyhow ×77) plus 89 `let _ =` discards (`main.rs` 16).
- *Proposal:* written policy per channel (user-facing diagnostic vs log vs propagate); paint failures become a rate-limited diagnostic counter instead of vanishing. No API consolidation yet.
- *Benefit:* render failures become observable. *Effort:* M (3–4d). *Risk:* low–medium (only visibility changes).

**5. Production `unwrap` invariants**
- *Location:* ~105 prod-site unwraps before first `#[cfg(test)]` (of 887 total, rest test-skewed); samples: five `editor.clone().unwrap()` in `settings_panel.rs:1629–1704`, `heading().unwrap()` `commands.rs:222`, guarded-but-bare `get_mut().unwrap()` `session_store.rs:558`.
- *Proposal:* audit top sites; convert to invariant-`expect` or graceful degradation (preserve-content rule in `AGENTS.md`).
- *Benefit:* panic→recoverable where invariants are actually runtime-dependent. *Effort:* M. *Risk:* low.

**6. Coverage gaps in two crates before touching them**
- *Location:* `crates/moeka-fold` (2,030 lines, **0** in-crate tests), `crates/moeka-search` (1,003 lines, **2** tests).
- *Proposal:* characterization tests locking current behavior first; this is the prerequisite for any fold/search refactor.
- *Benefit:* safe-change precondition. *Effort:* M. *Risk:* low.

**7. `moeka-ui/style.rs` whole-file dead-code blindness**
- *Location:* `#![allow(dead_code)]` at `crates/moeka-ui/src/style.rs:1` (6,014 lines, ~1,317 pub fields); 18 scoped `allow(dead_code)` elsewhere.
- *Proposal:* staged audit — replace file-level allow with per-item allows; delete provably unused style fields only with app-wide usage proof.
- *Benefit:* restores dead-code signal in the theme/style core. *Effort:* M–L. *Risk:* medium (style API is broadly consumed).

**8. Test-gate honesty + help-doc checker**
- *Location:* documented local gate `cargo test --release --locked` (`AGENTS.md:22–28`) silently excludes all 88 `#[gpui::test]`s and cfg-gated plain tests (58 cfg lines/27 files) that CI's `gpui-test-support` run includes (`.github/workflows/ci.yml:215`); `mas` is compile-check-only (`ci.yml:235`, feature = one const). Separately, 12 help files × 68 lines are lock-step translations, but `scripts/check-community.rb` doesn't glob `docs/help-*.md`.
- *Proposal:* add a `test-all` make target mirroring CI and document which suite is authoritative; add a help-structure checker (same headings/demos per language, zh-cn as source per `AGENTS.md:16`). Keep `mas` compile-only deliberately (one-const feature).
- *Effort:* S. *Risk:* none.

### P2 — Larger initiatives (weeks; do incrementally, test-gated)

**9. Decompose god functions, not the god type.** `element.rs` `prepaint_document` spans ~6,800 lines (23 fns in 8,132); `EditorView` impls already spread across 63 blocks/57 files — that's acceptable. *Proposal:* split `prepaint_document` by phase (line layout → decorations → overlays) and `render_context_menu` (~520 lines, `menus.rs:4837`) similarly, each step behind existing tests + Finding 6 coverage. *Effort:* L (2–4 weeks phased). *Risk:* medium–high (rendering regressions; GPUI 0.3.0 pixel-snapping sensitivity). *Prereq:* Findings 6 & 4.

**10. Spec-driven context menus.** Palette/app-menus already derive from `COMMAND_SPECS` (`shortcut.rs:491–530`); in-app context menus (`menus.rs:1594, 2732, 3774, 4837`, slash menu :2644) are hand-built. *Proposal:* migrate item definitions to specs where items map to commands; keep genuinely contextual items hand-built. *Effort:* M–L. *Risk:* medium (menu UX). *Prereq:* Finding 1.

**11. Legacy shim sunset criteria.** Load shims are pinned by tests (`moeka-session/config_store.rs:133–139`, removed-setting tolerance tests, `session_store.rs:352`); duplicated legacy sync `open_path`/`reveal` exist in both `src/platform/shell.rs:27` and `crates/moeka-platform/src/shell.rs:143`. *Proposal:* delete the duplicated sync API if caller-free (verify); keep data shims, but write down a sunset rule (e.g. "drop after two releases post-migration"). *Effort:* S–M. *Risk:* medium for data shims (user files), low for sync-API dedup.

## Deliberately not changing (avoid churn)

- **Vendored GPUI patches** (manifest drop, debug-bounds gate, scheduler tolerance): each fixes a demonstrated crash/link failure. Instead, add an upgrade runbook step: diff vendored trees vs the new upstream tag and enumerate deltas (`vendor/README.md:33–36` already frames this).
- **Pixel-snapping helpers** (`element/fold_paint.rs:375–398`): correct compensation for upstream device-pixel snapping, not debt.
- **Legacy session/settings load compatibility:** costs little, protects user data; sunset by policy (Finding 11), not by removal now.
- **Inline test organization** (865 app tests co-located): works; no `tests/` migration for its own sake.
- **12-language locked help structure** and **macOS-weighted `cfg` surface** (221 `target_os="macos"` vs 9 Windows strings): platform reality + intentional sync model; add checkers, don't restructure.
- **`EditorView` god type / file layout:** incremental function extraction only (Finding 9); no big-bang rewrite.

## Recommended order

1. **Phase 0 (days):** Findings 2 → 1a → 3 → 8. Pure guardrails/docs/test hygiene.
2. **Phase 1 (1–2 weeks):** Findings 4, 5, 6, 7 (audit-first).
3. **Phase 2 (weeks):** Findings 9–11, each slice behind the coverage from Phase 1.
4. **Ongoing:** vendor-upgrade delta review per GPUI bump.

**Single best first next step:** Finding 1a — add the shortcut↔registration sync test and fix the current drift (hints for the labelled-but-keybound commands; resolve `alternate_shortcuts`). It is the smallest change that prevents recurrence of an already-shipped startup panic, is test-only plus hint strings, and unblocks the later single-source generation (Finding 1b/10).
