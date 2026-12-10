//! macOS-specific platform wiring for Moeka.
//!
//! Compiles (mostly empty) on other operating systems so the app crate
//! can depend on it unconditionally and select it by `cfg` at the
//! facade layer.

#[cfg(target_os = "macos")]
pub mod image_decode;
#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub use image_decode::encode_test_heic;

/// ImageIO HEIF/AVIF decoder.
#[cfg(target_os = "macos")]
pub struct MacosDecoder;

#[cfg(target_os = "macos")]
impl moeka_platform::NativeImageDecoder for MacosDecoder {
    fn decode(bytes: &[u8]) -> anyhow::Result<image::DynamicImage> {
        image_decode::decode(bytes)
    }
}
