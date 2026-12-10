use std::{io::Cursor, path::Path};

use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use moeka_platform::NativeImageDecoder as _;

#[cfg(windows)]
type NativeDecoder = moeka_platform_win::WindowsDecoder;
#[cfg(target_os = "macos")]
type NativeDecoder = moeka_platform_macos::MacosDecoder;
#[cfg(target_os = "linux")]
type NativeDecoder = moeka_platform_linux::LinuxDecoder;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
struct UnsupportedDecoder;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
type NativeDecoder = UnsupportedDecoder;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
impl moeka_platform::NativeImageDecoder for UnsupportedDecoder {
    fn decode(_bytes: &[u8]) -> Result<DynamicImage> {
        Err(anyhow::anyhow!(
            crate::i18n::runtime::RuntimeText::ImageDecode.to_string()
        ))
    }
}

#[cfg(all(test, target_os = "macos"))]
pub(crate) use moeka_platform_macos::encode_test_heic;

pub(crate) const IMAGE_EXTENSIONS: &[&str] = moeka_fs::content::IMAGE_EXTENSIONS;

pub(crate) fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn is_heif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
        && bytes.get(8..12).is_some_and(|brand| {
            matches!(
                brand,
                b"heic"
                    | b"heix"
                    | b"hevc"
                    | b"hevx"
                    | b"heim"
                    | b"heis"
                    | b"mif1"
                    | b"msf1"
                    | b"avif"
                    | b"avis"
            )
        })
}

use moeka_platform::rgba_len;

pub(crate) fn decode(bytes: &[u8], extension: Option<&str>) -> Result<DynamicImage> {
    if is_heif(bytes)
        || extension.is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "heic" | "heif" | "hif" | "avif"
            )
        })
    {
        return NativeDecoder::decode(bytes)
            .context(crate::i18n::runtime::RuntimeText::ImageDecode.to_string());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if reader.format().is_none()
        && let Some(format) =
            extension.and_then(|extension| match extension.to_ascii_lowercase().as_str() {
                "apng" => Some(ImageFormat::Png),
                "jpe" | "jfif" => Some(ImageFormat::Jpeg),
                "targa" => Some(ImageFormat::Tga),
                _ => ImageFormat::from_extension(extension),
            })
    {
        reader.set_format(format);
    }
    decode_pixels(reader.into_decoder()?)
}

fn decode_pixels(mut decoder: impl ImageDecoder) -> Result<DynamicImage> {
    rgba_len(decoder.dimensions().0, decoder.dimensions().1)?;
    decoder.set_limits(image::Limits::default())?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_extensions_cover_decoders_and_heif_consistently() {
        for extension in IMAGE_EXTENSIONS {
            assert!(is_image_path(
                &Path::new("image").with_extension(extension.to_uppercase())
            ));
            assert!(
                matches!(
                    *extension,
                    "svg" | "heic" | "heif" | "hif" | "apng" | "jpe" | "jfif" | "targa"
                ) || ImageFormat::from_extension(extension).is_some(),
                "unmapped image extension: {extension}"
            );
        }
        assert!(!is_image_path(Path::new("file.txt")));
        assert!(rgba_len(u32::MAX, u32::MAX).is_err());
    }

    #[test]
    fn image_decoding_accepts_real_encoded_formats_and_rejects_corruption() {
        let source = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            4,
            3,
            image::Rgba([32, 96, 160, 255]),
        ));
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::WebP,
            ImageFormat::Qoi,
            ImageFormat::Tga,
            ImageFormat::Farbfeld,
            ImageFormat::Ico,
            ImageFormat::Gif,
            ImageFormat::Pnm,
            ImageFormat::Hdr,
            ImageFormat::OpenExr,
        ] {
            let mut encoded = Cursor::new(Vec::new());
            if format == ImageFormat::Farbfeld {
                DynamicImage::ImageRgba16(source.to_rgba16())
                    .write_to(&mut encoded, format)
                    .unwrap();
            } else if format == ImageFormat::Pnm || format == ImageFormat::Jpeg {
                DynamicImage::ImageRgb8(source.to_rgb8())
                    .write_to(&mut encoded, format)
                    .unwrap();
            } else if format == ImageFormat::Hdr || format == ImageFormat::OpenExr {
                DynamicImage::ImageRgb32F(source.to_rgb32f())
                    .write_to(&mut encoded, format)
                    .unwrap();
            } else {
                source.write_to(&mut encoded, format).unwrap();
            }
            let decoded =
                decode(encoded.get_ref(), format.extensions_str().first().copied()).unwrap();
            let decoded = decoded.to_rgba8();
            assert_eq!(decoded.dimensions(), (4, 3));
            for (actual, expected) in decoded.as_raw().iter().zip(source.to_rgba8().as_raw()) {
                assert!(
                    actual.abs_diff(*expected) <= if format == ImageFormat::Jpeg { 3 } else { 1 },
                    "{format:?}: {actual} != {expected}"
                );
            }
        }
        assert!(decode(b"not an image", Some("heic")).is_err());
    }
}
