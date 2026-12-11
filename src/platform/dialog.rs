//! Native file dialogs.
//!
//! On macOS callers invoke `rfd` directly; elsewhere the dialog runs on a
//! dedicated thread via the per-OS platform crates (see their `dialog`
//! modules for why).

#[cfg(target_os = "linux")]
pub(crate) use moeka_platform_linux::dialog::run;
#[cfg(windows)]
pub(crate) use moeka_platform_win::dialog::run;
