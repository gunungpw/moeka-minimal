//! Linux-specific platform wiring for Moeka.
//!
//! Compiles (mostly empty) on other operating systems so the app crate
//! can depend on it unconditionally and select it by `cfg` at the
//! facade layer.

#[cfg(target_os = "linux")]
pub mod clipboard;
#[cfg(target_os = "linux")]
pub mod dialog;
#[cfg(target_os = "linux")]
pub mod image_decode;
#[cfg(target_os = "linux")]
pub mod motion;
#[cfg(target_os = "linux")]
pub mod shell;
#[cfg(target_os = "linux")]
pub mod trash;

/// libheif HEIF/AVIF decoder (loaded dynamically at runtime).
#[cfg(target_os = "linux")]
pub struct LinuxDecoder;

#[cfg(target_os = "linux")]
impl moeka_platform::NativeImageDecoder for LinuxDecoder {
    fn decode(bytes: &[u8]) -> anyhow::Result<image::DynamicImage> {
        image_decode::decode(bytes)
    }
}
