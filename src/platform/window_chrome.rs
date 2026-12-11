//! Title bar gestures for the parts of the chrome the app draws itself.
//!
//! gpui leaves both of these to the embedder on most targets: `start_window_move`
//! and `titlebar_double_click` are empty defaults outside Linux, and `zoom` only
//! ever maximizes on Windows, so it can never restore. The OS calls live in
//! `moeka-platform-{macos,win}` operating on raw window pointers; this facade
//! only extracts the handle from the gpui window.

use gpui::Window;

#[cfg(target_os = "macos")]
pub(crate) fn start_drag(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    moeka_platform_macos::window_chrome::start_drag(appkit.ns_view.as_ptr());
}

#[cfg(target_os = "macos")]
pub(crate) fn toggle_maximize(window: &Window) {
    window.titlebar_double_click();
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

#[cfg(windows)]
pub(crate) fn start_drag(window: &Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    // gpui captures the mouse on button down; the move loop needs it back.
    // (ReleaseCapture happens inside the backend, before the message.)
    moeka_platform_win::window_chrome::start_drag(hwnd);
}

#[cfg(windows)]
pub(crate) fn toggle_maximize(window: &Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    moeka_platform_win::window_chrome::toggle_maximize(hwnd);
}

/// Points the taskbar and Alt+Tab at an icon rendered for their real size.
///
/// gpui loads a single `LR_DEFAULTSIZE` icon into the window class, which is
/// 32px at the system DPI; everything larger is upscaled from that one bitmap.
#[cfg(windows)]
pub(crate) fn apply_icon(window: &Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    moeka_platform_win::window_chrome::apply_icon(hwnd);
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn apply_icon(_window: &Window) {}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn start_drag(window: &Window) {
    window.start_window_move();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn toggle_maximize(window: &Window) {
    window.zoom_window();
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use std::{ptr, slice, str};
    use windows_sys::Win32::System::LibraryLoader::{
        FindResourceW, GetModuleHandleW, LoadResource, LockResource, SizeofResource,
    };

    #[test]
    fn application_manifest_preserves_dpi_utf8_and_common_controls() {
        unsafe {
            let module = GetModuleHandleW(ptr::null());
            assert!(!module.is_null());
            let resource = FindResourceW(module, 1 as *const u16, 24 as *const u16);
            assert!(!resource.is_null(), "missing application manifest");
            let length = SizeofResource(module, resource) as usize;
            assert!(length > 0);
            let loaded = LoadResource(module, resource);
            assert!(!loaded.is_null());
            let data = LockResource(loaded);
            assert!(!data.is_null());
            let manifest = str::from_utf8(slice::from_raw_parts(data.cast::<u8>(), length))
                .expect("manifest must be UTF-8");
            assert!(manifest.contains("PerMonitorV2"));
            assert!(manifest.contains(">UTF-8</activeCodePage>"));
            assert!(manifest.contains("Microsoft.Windows.Common-Controls"));
            assert!(manifest.contains("version=\"6.0.0.0\""));
        }
    }
}
