//! Host desktop integration.
//!
//! Every capability lives in its own module with one `cfg` branch per
//! platform, so adding a target means filling in one arm per file rather than
//! hunting for platform assumptions across the codebase.

pub(crate) mod capabilities;
pub(crate) mod clipboard;
pub(crate) mod dialog;
pub(crate) use moeka_ui::fonts;
pub(crate) mod fs_task;
pub(crate) mod image_decode;
pub(crate) mod keys;
#[cfg(target_os = "macos")]
pub(crate) use moeka_platform_macos::macos;
pub(crate) mod motion;
pub(crate) mod paths;
pub(crate) mod security_scope;
pub(crate) mod shell;
pub(crate) mod trash;
pub(crate) mod window_chrome;
pub(crate) mod window_state;
#[cfg(any(windows, test))]
pub(crate) use moeka_platform_win::windows_single_instance;
