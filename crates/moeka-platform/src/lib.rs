//! Shared platform helpers and the native image-decoder trait.
//!
//! Per-OS implementations live in `moeka-platform-win`,
//! `moeka-platform-macos`, and `moeka-platform-linux`; the app crate
//! selects one with `cfg(target_os)` and calls through this trait.

pub mod capabilities;
pub mod file_url;
pub mod fs_task;
pub mod keys;
pub mod security_scope;
pub mod shell;
pub mod trash;

use anyhow::Context as _;
use image::DynamicImage;

/// Native (OS-provided) HEIF/AVIF decoding used when the pure-Rust
/// `image` crate cannot handle a format.
pub trait NativeImageDecoder {
    fn decode(bytes: &[u8]) -> anyhow::Result<DynamicImage>;
}

/// Validates a decoded pixel-buffer length (width × height × 4 bytes,
/// capped at 512 MiB) before allocation.
pub fn rgba_len(width: u32, height: u32) -> anyhow::Result<usize> {
    let length = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .context(moeka_i18n::runtime::RuntimeText::InvalidDimensions.to_string())?;
    anyhow::ensure!(
        width > 0 && height > 0 && length <= 512 * 1024 * 1024,
        moeka_i18n::runtime::rt!(ImageTooLarge, "512 MiB", format!("{width}x{height}"))
    );
    Ok(usize::try_from(length)?)
}
