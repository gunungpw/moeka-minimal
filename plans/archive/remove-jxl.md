# Plan: remove JPEG XL (JXL) image decoding

- Status: in progress (working tree; not committed)
- Scope: drop in-app JPEG XL decoding. .jxl files leave IMAGE_EXTENSIONS,
  so they classify as generic binary files (open externally) instead of
  inline images; JXL byte streams fed to decode() fall through to the
  image crate, which errors as unsupported (same placeholder path as any
  corrupt image). All other formats (png/jpg/webp/gif/svg/heic/...) are
  untouched.

## Delete outright

- jxl-oxide dependency (Cargo.toml) and its moxcms subtree in Cargo.lock.
- zune-jpegxl / zune-core dev-dependencies (only used to encode the JXL
  test fixture).
- The JXL branch in platform/image_decode.rs decode() (container magic
  and raw codestream sniffing) and its jpeg_xl_decodes_real_pixels test.
- "jxl" from moeka-fs IMAGE_EXTENSIONS and from the decoder-coverage
  test allowlist in image_decode.rs.

## Compatibility rules

- No persisted state. Notes containing ![x](file.jxl) keep their text;
  the image simply renders as unsupported/external from now on.

## Verification

    cargo fmt --all -- --check
    cargo clippy --release --locked --all-targets
    cargo test --release --locked
    cargo build --release --locked
    cargo test --release --locked --features gpui-test-support
    cargo check --release --locked --features mas
    git diff --check
    cargo tree -i jxl-oxide   # must report not found
    rg -i 'jxl|jpegxl|zune' src crates Cargo.toml