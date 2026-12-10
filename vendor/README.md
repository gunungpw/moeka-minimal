# Vendored GPUI

`gpui`, `gpui_platform`, and `gpui_scheduler` are vendored copies of
[zed-industries/gpui](https://github.com/zed-industries/gpui) at tag
**v0.3.0**, wired in via the `[patch."https://github.com/zed-industries/gpui"]`
section of the root `Cargo.toml`. Everything else is pristine v0.3.0 sources
with de-workspaced dependency specs (explicit versions/git tags instead of
workspace inheritance).

## Moeka deltas

1. **`gpui_platform` — no Windows app manifest.**
   Upstream enables `gpui/windows-manifest` for the Windows target (and via
   `gpui_platform_windows` defaults). Moeka embeds its own Windows manifest
   (UTF-8 codepage), so the vendored `gpui_platform/Cargo.toml` keeps
   `default-features = false` on `gpui_platform_windows` and only enables the
   `d3d11` renderer. See the comment there (lines 36–39).

2. **`gpui_scheduler` — tolerate Moeka filesystem-thread wakes.**
   In `src/test_scheduler.rs`, `assert_correct_thread` returns early when
   the scheduler state is `finished`, and when the current thread is named
   `moeka-filesystem` (both marked "Moeka patch"). Moeka's real filesystem
   worker threads can complete writes after a test ends — and legitimately
   during tests (including one-time fontdb initialization) — waking the
   test scheduler from off-thread. Upstream's panic-then-drop sequence
   unwinding through the waking thread trips a checked-future drop assert
   and aborts the whole test process; the during-test tolerance also keeps
   the suite green under per-process test runners (cargo-nextest), where
   no earlier test has warmed the fontdb `OnceLock` on the test thread.

## Updating

Replace the three trees from the new upstream tag, re-apply the two deltas
above (search for "Moeka" comments), keep dependency specs de-workspaced,
then run the full gate from `AGENTS.md` — in particular the native Windows
build, which is what catches manifest drift.
