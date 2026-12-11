# Plan: extract profiler into moeka-profiler

- Status: done @ `924e15d` (Extract seven subsystems into workspace crates); archived 2026-12-11
- Scope: move src/editor/profiler.rs (761 lines) into a new
  crates/moeka-profiler crate (lib.rs). Deps: anyhow, chrono, serde,
  sysinfo, moeka-fs, moeka-i18n, plus target-gated optional pprof
  behind the crate's own profiling feature. Root profiling feature
  forwards to moeka-profiler/profiling; the root pprof dependency
  and [profile.profiling] cargo profile are unaffected/removed
  respectively (profile stays, dependency moves).
- Seams: config_paths::cache_dir() default output dir is injected
  by the two editor call sites (start_from_env / start_manual take
  the default output dir); the binary-only log_error! macro becomes
  eprintln!. crate::i18n paths become moeka_i18n paths. All
  pub(crate) items become pub.
- Editor side: editor/mod.rs replaces `mod profiler;` with
  `pub(crate) use moeka_profiler as profiler;`, so existing
  profiler:: / super::profiler:: paths are unchanged.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --workspace --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    cargo check --release --locked --features profiling
    git diff --check
