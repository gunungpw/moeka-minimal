//! Local paths go to Trash; confirmed network volumes are deleted permanently.
//!
//! Orchestration lives in `moeka_platform::trash`; the per-OS volume probes
//! and Trash calls live in `moeka-platform-{macos,win,linux}`.

use std::path::Path;

#[cfg(windows)]
type Backend = moeka_platform_win::trash::WindowsTrash;
#[cfg(target_os = "macos")]
type Backend = moeka_platform_macos::trash::MacosTrash;
#[cfg(target_os = "linux")]
type Backend = moeka_platform_linux::trash::LinuxTrash;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
type Backend = moeka_platform::trash::UnsupportedTrash;

pub(crate) fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    moeka_platform::trash::move_to_trash::<Backend>(path)
}

pub(crate) use moeka_platform::trash::remove_permanently;
