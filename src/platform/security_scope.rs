//! Security-scoped bookmarks: re-acquiring access to user-picked folders.
//!
//! The macOS implementation lives in `moeka-platform-macos`; other targets
//! use the no-op stub in `moeka-platform`.

#[cfg(not(target_os = "macos"))]
pub(crate) use moeka_platform::security_scope::{start_access, stop_access};
#[cfg(target_os = "macos")]
pub(crate) use moeka_platform_macos::security_scope::{bookmark_for, start_access, stop_access};
