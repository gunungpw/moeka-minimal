//! System file clipboard integration.
//!
//! `ExportFile` (the temp-file staging shared by every target) lives here;
//! the per-OS pasteboard calls live in `moeka-platform-{macos,win,linux}`.

use std::path::{Path, PathBuf};

/// Keep the exported file alive after publication, including after app exit.
/// The OS temporary directory owns its eventual cleanup; dropping it immediately
/// would leave Finder/Explorer with a dangling file reference before paste.
pub(crate) struct ExportFile {
    directory: tempfile::TempDir,
    path: PathBuf,
}

impl ExportFile {
    pub(crate) fn prepare(name: &str, bytes: &[u8]) -> std::io::Result<Self> {
        if Path::new(name).file_name().and_then(|name| name.to_str()) != Some(name) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                crate::i18n::runtime::RuntimeText::InvalidPath.to_string(),
            ));
        }
        let directory = tempfile::Builder::new()
            .prefix("moeka-clipboard-")
            .tempdir()?;
        let path = directory.path().join(name);
        moeka_fs::local::native::write(&path, bytes)?;
        Ok(Self { directory, path })
    }

    pub(crate) fn publish(self) -> anyhow::Result<()> {
        // A native write may have taken effect even if its acknowledgement
        // fails, so never remove a potentially published file on that path.
        let _ = self.directory.keep();
        write_file(&self.path)
    }
}

#[cfg(target_os = "macos")]
fn write_file(path: &Path) -> anyhow::Result<()> {
    moeka_platform_macos::clipboard::write_file(path)
}

#[cfg(windows)]
fn write_file(path: &Path) -> anyhow::Result<()> {
    moeka_platform_win::clipboard::write_file(path)
}

#[cfg(target_os = "linux")]
fn write_file(path: &Path) -> anyhow::Result<()> {
    moeka_platform_linux::clipboard::write_file(path)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn write_file(_path: &Path) -> anyhow::Result<()> {
    Err(anyhow::anyhow!(
        crate::i18n::runtime::RuntimeText::FeatureUnavailable.to_string()
    ))
}

/// Paths of files copied to the system clipboard, newest selection first.
///
/// Returns an empty list when the clipboard holds no file references, which
/// lets callers fall back to interpreting the clipboard text.
#[cfg(target_os = "macos")]
pub(crate) fn file_paths() -> Vec<PathBuf> {
    moeka_platform_macos::clipboard::file_paths()
}

#[cfg(windows)]
pub(crate) fn file_paths() -> Vec<PathBuf> {
    moeka_platform_win::clipboard::file_paths()
}

#[cfg(target_os = "linux")]
pub(crate) fn file_paths() -> Vec<PathBuf> {
    moeka_platform_linux::clipboard::file_paths()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn file_paths() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_exports_preserve_names_bytes_and_clean_unpublished_files() {
        for (name, bytes) in [
            ("note.md", b"# Title\n".as_slice()),
            ("note.html", b"<!DOCTYPE html><html></html>".as_slice()),
            ("note.pdf", b"%PDF-1.7\n\0binary".as_slice()),
            ("note.png", b"\x89PNG\r\n\x1a\n\0binary".as_slice()),
            ("note with spaces \u{4e2d}.md", b"content".as_slice()),
        ] {
            let file = ExportFile::prepare(name, bytes).unwrap();
            let path = file.path.clone();
            assert_eq!(path.file_name().unwrap(), name);
            assert_eq!(moeka_fs::local::native::read(&path).unwrap(), bytes);
            drop(file);
            assert!(!path.exists());
        }
    }

    #[test]
    fn clipboard_exports_reject_paths_and_empty_names() {
        for name in [
            "",
            ".",
            "..",
            "../note.md",
            "/tmp/note.md",
            "folder/note.md",
        ] {
            assert!(ExportFile::prepare(name, b"content").is_err(), "{name}");
        }
    }
}
