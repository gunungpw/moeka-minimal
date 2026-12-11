//! Opening files, folders and links through the host desktop environment.
//!
//! Shared orchestration lives in `moeka_platform::shell`; the per-OS
//! backends live in `moeka-platform-{macos,win,linux}` and are selected
//! here. macOS goes through `NSWorkspace` so the app never forks a helper
//! process; other platforms use `opener`.

use std::io;
use std::path::{Path, PathBuf};

pub(crate) use moeka_platform::shell::ShellError;

#[cfg(windows)]
type Backend = moeka_platform_win::shell::WindowsShell;
#[cfg(target_os = "macos")]
type Backend = moeka_platform_macos::shell::MacosShell;
#[cfg(target_os = "linux")]
type Backend = moeka_platform_linux::shell::LinuxShell;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
type Backend = moeka_platform::shell::UnsupportedShell;

/// Opens a link with the system handler for its scheme.
pub(crate) fn open_url(url: &str) -> Result<(), ShellError> {
    moeka_platform::shell::open_url::<Backend>(url)
}

/// Legacy synchronous open; UI callers should use `open_path_async`.
/// macOS requires an absolute path to avoid Foundation resolving the CWD.
pub(crate) fn open_path(path: &Path) -> Result<(), ShellError> {
    moeka_platform::shell::open_path::<Backend>(path)
}

/// Legacy reveal; UI callers should use `reveal_async` for validation/errors.
/// macOS requires an absolute path to avoid Foundation resolving the CWD.
pub(crate) fn reveal(path: &Path) -> Result<(), ShellError> {
    moeka_platform::shell::reveal::<Backend>(path)
}

/// Opens a local path without waiting for the filesystem on the calling thread.
pub(crate) async fn open_path_async(path: PathBuf) -> io::Result<()> {
    moeka_platform::shell::open_path_async::<Backend>(path).await
}

/// Validates and reveals a path without blocking the UI. Finder's reveal API
/// acknowledges dispatch, not eventual selection; it has no completion/error API.
pub(crate) async fn reveal_async(path: PathBuf) -> io::Result<()> {
    moeka_platform::shell::reveal_async::<Backend>(path).await
}
