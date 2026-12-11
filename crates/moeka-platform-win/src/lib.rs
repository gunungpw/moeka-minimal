//! Windows-specific platform wiring for Moeka.
//!
//! Compiles (mostly empty) on other operating systems so the app crate
//! can depend on it unconditionally and select it by `cfg` at the
//! facade layer.

#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod image_decode;
#[cfg(windows)]
pub mod motion;
#[cfg(windows)]
pub mod shell;
#[cfg(windows)]
pub mod trash;
#[cfg(windows)]
pub mod window_chrome;
pub mod windows_single_instance;

/// Windows Imaging Component HEIF/AVIF decoder.
#[cfg(windows)]
pub struct WindowsDecoder;

#[cfg(windows)]
impl moeka_platform::NativeImageDecoder for WindowsDecoder {
    fn decode(bytes: &[u8]) -> anyhow::Result<image::DynamicImage> {
        image_decode::decode(bytes)
    }
}
