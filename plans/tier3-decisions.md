# Tier-3 decisions (recorded 2026-12-11)

Decisions on the Tier-3 items from `simple-markdown-notetaking.md` §8 and
`repository-improvement-plan.md` §3 P2.11. Recorded before any Phase-3 PR,
per the improvement plan §5 acceptance criteria.

## Multi-cursor — KEEP

`extra_cursors` stays. It is a genuine editor capability wired through
input, IME, and history (`handlers.rs`, `input*.rs`, `history_store.rs`);
cutting it saves complexity at a real capability cost. `embedded_editor`
hosting is separate infrastructure (construction mode for hosted editor
instances) and also stays.

## Themes — KEEP all 32

All 32 `ThemeKind` variants (16 light + 16 dark) stay. Personalization is
a stated product feature; the `moeka-theme` / `moeka-ui` crate split has
already isolated the cost of the palette/style volume.

## Languages — KEEP all 12

All 12 UI languages and 12 help files stay. The freeze options
(en + zh only, en + zh + ja + ko) were considered and declined; help-file
drift is accepted maintenance, with `docs/help-zh-cn.md` remaining the
sync reference per `AGENTS.md`.

## Split panes — CUT (already executed)

Removed in `384f933` (entry points first, then the pane model collapse;
`PaneId` retained as a constant async-identity token). Recorded here for
completeness.

## Deferred trigger — vendored GPUI re-audit

No decision needed now: upstream GPUI is still at v0.3.0 (verified
2026-12-11 via `git ls-remote`), the vendored version. Re-audit the
manifest-feature workaround and scheduler tolerance at the next upstream
GPUI release, per `vendor/README.md` and improvement plan P2.10.
