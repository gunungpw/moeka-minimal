# Plan: align resvg/usvg with the vendored GPUI stack (0.49)

- Status: in progress (working tree; not committed)
- Scope: bump direct resvg/usvg 0.45 -> 0.49 so they dedupe with the
  resvg/usvg 0.49 already pulled in by vendored GPUI, and bump
  moeka-platform-macos base64 0.22 -> 0.23 to match usvg 0.49's pin.
  This removes the duplicate base64/png/fontdb/bitflags subtrees.
  The 0.50 bump stays deferred until GPUI itself moves (vendored GPUI
  cannot be Dependabot-bumped).

## Changes

- Cargo.toml: resvg/usvg version pins 0.49 (features unchanged).
- crates/moeka-platform-macos/Cargo.toml: base64 0.23.
- src/editor/helpers.rs: fix any usvg/resvg API drift (the only direct
  caller: load_render_image_from_svg_with_limits + svg_fontdb).
- Add a focused SVG rasterization test (rect fill -> pixels) covering
  load_render_image_from_bytes' svg branch, which had no direct test.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo nextest run --release --locked --workspace
    cargo nextest run --release --locked --workspace --features gpui-test-support
    cargo tree --duplicates   # resvg/usvg/base64/png single versions
    cargo build --release --locked