//! Image loading and native file-dialog helpers, split out of `helpers.rs`.
use super::*;
use std::path::Component;

/// Image source for an asset shipped with the app.
///
/// Goes through `AssetSource` rather than a resolved path so it still works
/// where the assets only exist inside the binary, which is every Windows and
/// Linux build: those ship a lone executable with no `assets/` beside it.
pub(crate) fn asset_image_source(path: &'static str) -> gpui::ImageSource {
    gpui::ImageSource::Resource(gpui::Resource::Embedded(SharedString::new_static(path)))
}

pub(crate) fn is_remote_image_url(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://")
}

/// Resolve an image path to an absolute filesystem path.
/// Tries in order:
/// 1. Remote URLs (http:// https://) — not resolved to a local path
/// 2. file:// scheme — strip the scheme
/// 3. Home-relative paths (~/...)
/// 4. Relative paths resolved against the current file's parent directory
/// 5. Relative paths resolved against each workspace root
pub(crate) fn resolve_image_to_path(
    raw: &str,
    file_dir: Option<&PathBuf>,
    workspace_roots: &[PathBuf],
) -> Option<PathBuf> {
    if crate::platform::paths::is_file_url(raw) {
        let path = crate::platform::paths::path_from_file_url(raw)?;
        let path = normalize_image_path(&path);
        return moeka_fs::local::native::metadata(&path)
            .is_ok()
            .then_some(path);
    }

    let path_str = percent_decode_path(raw);

    let path_str = path_str.as_str();

    // Expand ~/
    let expanded = crate::platform::paths::expand_tilde(path_str)?;

    // If the path happens to be absolute (e.g. from file:// or ~/ expansion),
    // just check existence.
    if expanded.is_absolute() {
        let expanded = normalize_image_path(&expanded);
        return moeka_fs::local::native::metadata(&expanded)
            .is_ok()
            .then_some(expanded);
    }

    // Relative to current file's directory
    if let Some(dir) = file_dir {
        let candidate = normalize_image_path(&dir.join(&expanded));
        if moeka_fs::local::native::metadata(&candidate).is_ok() {
            return Some(candidate);
        }
    }

    // Relative to workspace roots
    for root in workspace_roots {
        let candidate = normalize_image_path(&root.join(&expanded));
        if moeka_fs::local::native::metadata(&candidate).is_ok() {
            return Some(candidate);
        }
    }

    None
}

fn normalize_image_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

fn percent_decode_path(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

#[cfg(test)]
mod image_path_tests {
    use super::resolve_image_to_path;

    #[test]
    fn resolves_percent_encoded_markdown_image_path() {
        let workspace = tempfile::tempdir().expect("workspace");
        let notes = workspace.path().join("notes");
        let images = workspace.path().join("images");
        moeka_fs::local::native::create_dir_all(&notes).expect("notes");
        moeka_fs::local::native::create_dir_all(&images).expect("images");
        let image = images.join("示例 image.png");
        moeka_fs::local::native::write(&image, b"image").expect("image");

        assert_eq!(
            resolve_image_to_path(
                "../images/%E7%A4%BA%E4%BE%8B%20image.png",
                Some(&notes),
                &[workspace.path().to_path_buf()],
            ),
            Some(image),
        );
    }
}

/// Load an image from a supported local path format.
/// Supports: file://, ~/paths, relative paths (to file dir or workspace roots).
/// Remote http(s) images are never fetched; callers render a placeholder.
pub(crate) fn load_image(
    raw_path: &str,
    file_dir: Option<&PathBuf>,
    workspace_roots: &[PathBuf],
) -> anyhow::Result<RenderImage> {
    if is_remote_image_url(raw_path) {
        return Err(anyhow::anyhow!(
            crate::i18n::runtime::RuntimeText::RemoteImageNotDownloaded.to_string()
        ));
    }

    let resolved = resolve_image_to_path(raw_path, file_dir, workspace_roots)
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::runtime::rt!(FileMissing, raw_path)))?;
    load_render_image_from_path(&resolved)
}

pub(crate) fn load_render_image_from_bytes(
    bytes: &[u8],
    extension: Option<&str>,
) -> anyhow::Result<RenderImage> {
    let mut buffer = decode_image_rgba(bytes, extension)?;
    for pixel in buffer.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok(RenderImage::new([Frame::new(buffer)]))
}

pub(crate) fn decode_image_rgba(
    bytes: &[u8],
    extension: Option<&str>,
) -> anyhow::Result<image::RgbaImage> {
    if extension.is_some_and(|extension| extension.eq_ignore_ascii_case("svg")) {
        let rendered = load_render_image_from_svg_with_scale(std::str::from_utf8(bytes)?, 1.0)?;
        let size = rendered.size(0);
        let mut pixels = rendered
            .as_bytes(0)
            .ok_or_else(|| {
                anyhow::anyhow!(crate::i18n::runtime::RuntimeText::InvalidOutput.to_string())
            })?
            .to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        return image::RgbaImage::from_raw(
            size.width.0.try_into()?,
            size.height.0.try_into()?,
            pixels,
        )
        .ok_or_else(|| {
            anyhow::anyhow!(crate::i18n::runtime::RuntimeText::InvalidDimensions.to_string())
        });
    }
    Ok(crate::platform::image_decode::decode(bytes, extension)?.to_rgba8())
}

pub(crate) fn load_render_image_from_svg_with_scale(
    svg: &str,
    raster_scale: f32,
) -> anyhow::Result<RenderImage> {
    load_render_image_from_svg_with_limits(svg, raster_scale, None, None)
}

fn load_render_image_from_svg_with_limits(
    svg: &str,
    raster_scale: f32,
    max_edge: Option<f32>,
    max_pixels: Option<f32>,
) -> anyhow::Result<RenderImage> {
    let mut options = usvg::Options::default();
    options.fontdb = svg_fontdb().clone();
    let tree = usvg::Tree::from_str(svg, &options)?;
    let size = tree.size().to_int_size();
    let mut raster_scale = raster_scale.max(0.1);
    if let Some(max_edge) = max_edge {
        raster_scale = raster_scale
            .min(max_edge / size.width().max(1) as f32)
            .min(max_edge / size.height().max(1) as f32);
    }
    if let Some(max_pixels) = max_pixels {
        let source_pixels = size.width().max(1) as f32 * size.height().max(1) as f32;
        raster_scale = raster_scale.min((max_pixels / source_pixels).sqrt());
    }
    let raster_scale = raster_scale.max(f32::MIN_POSITIVE);
    let raster_width = ((size.width() as f32) * raster_scale).round().max(1.0) as u32;
    let raster_height = ((size.height() as f32) * raster_scale).round().max(1.0) as u32;
    let mut pixmap = Pixmap::new(raster_width, raster_height)
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::runtime::rt!(ImageDecode, "SVG.pixmap")))?;
    let mut pixmap_mut = pixmap.as_mut();
    resvg::render(
        &tree,
        Transform::from_scale(raster_scale, raster_scale),
        &mut pixmap_mut,
    );

    let mut buffer = RgbaImage::from_raw(raster_width, raster_height, pixmap.take())
        .ok_or_else(|| anyhow::anyhow!(crate::i18n::runtime::rt!(ImageDecode, "SVG.pixmap")))?;
    for pixel in buffer.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }

    Ok(RenderImage::new([Frame::new(buffer)]))
}

fn svg_fontdb() -> &'static Arc<usvg::fontdb::Database> {
    static FONT_DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();

    FONT_DB.get_or_init(|| {
        let mut fontdb = usvg::fontdb::Database::new();
        fontdb.load_system_fonts();
        Arc::new(fontdb)
    })
}

pub(crate) fn load_render_image_from_path(path: &PathBuf) -> anyhow::Result<RenderImage> {
    let bytes = moeka_fs::local::native::read(path)?;
    load_render_image_from_bytes(
        &bytes,
        path.extension().and_then(|extension| extension.to_str()),
    )
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pick_image_file_blocking(language: crate::i18n::UiLanguage) -> Option<PathBuf> {
    crate::platform::dialog::run(move || {
        rfd::FileDialog::new()
            .set_title(crate::i18n::MessageKey::ChooseImage.text(language))
            .add_filter(
                crate::i18n::translate(language, crate::i18n::TextKey::Images),
                crate::platform::image_decode::IMAGE_EXTENSIONS,
            )
            .pick_file()
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pick_markdown_file_blocking(title: &str) -> Option<PathBuf> {
    let title = title.to_string();
    crate::platform::dialog::run(move || {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("Markdown", &["md", "markdown"])
            .pick_file()
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pick_folder_blocking(title: &str) -> Option<PathBuf> {
    let title = title.to_string();
    crate::platform::dialog::run(move || rfd::FileDialog::new().set_title(title).pick_folder())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn save_file_blocking(default_name: &str, title: &str) -> Option<PathBuf> {
    let default_name = default_name.to_string();
    let title = title.to_string();
    crate::platform::dialog::run(move || {
        rfd::FileDialog::new()
            .set_title(title)
            .set_file_name(default_name)
            .add_filter("Markdown", &["md", "markdown"])
            .save_file()
    })
}
