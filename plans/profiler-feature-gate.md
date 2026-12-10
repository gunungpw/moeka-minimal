# Plan: feature-gate the runtime CPU profiler (pprof)

- Status: in progress (working tree; not committed)
- Scope: pprof becomes an opt-in Cargo feature (`profiling`, off by
  default). Release binaries no longer link pprof or its subtree.
  The profiler module, actions, keybindings, and diagnostics stay; with
  the feature off, CPU sampling reports Unavailable ("requires the
  profiling feature") exactly like the existing non-Linux/macOS stub,
  while the sysinfo-based resource sampler keeps working.
- sysinfo stays a mandatory dependency: large_document_bench uses it
  independently of the profiler. Only pprof is gated.

## Changes

- Cargo.toml: `profiling = ["dep:pprof"]` feature; pprof optional=true
  (keeping its linux/macos target gate).
- profiler.rs: real cpu-guard paths (field, init, write_cpu_folded_stacks,
  serialize_folded_stacks, start_cpu_profiler, folded tests) move behind
  cfg(all(feature = "profiling", any(linux, macos))); the existing stub
  becomes the not(feature) fallback.
- No behaviour change when the feature is enabled; verification runs
  both configurations.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo clippy --release --locked --all-targets --features profiling
    cargo test --release --locked
    cargo test --release --locked --features profiling
    cargo build --release --locked
    cargo tree -i pprof   # not found by default; found with profiling