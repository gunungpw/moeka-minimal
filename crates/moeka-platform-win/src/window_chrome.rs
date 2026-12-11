//! Windows title-bar gestures and taskbar icon, operating on the raw
//! `HWND` the app crate extracts from its gpui window.

use std::ffi::c_void;

type Hwnd = *mut c_void;

/// Hands the press to the system move loop, which is what brings Aero Snap
/// along. The caller must release gpui's mouse capture first.
pub fn start_drag(hwnd: Hwnd) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_SYSCOMMAND};

    // SC_MOVE | HTCAPTION
    const SC_MOVE_BY_MOUSE: usize = 0xF012;

    unsafe {
        ReleaseCapture();
        PostMessageW(hwnd as _, WM_SYSCOMMAND, SC_MOVE_BY_MOUSE, 0);
    }
}

pub fn toggle_maximize(hwnd: Hwnd) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, SW_MAXIMIZE, SW_RESTORE, ShowWindowAsync,
    };

    unsafe {
        let command = if IsZoomed(hwnd as _) != 0 {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        ShowWindowAsync(hwnd as _, command);
    }
}

/// Points the taskbar and Alt+Tab at an icon rendered for their real size.
///
/// gpui loads a single `LR_DEFAULTSIZE` icon into the window class, which is
/// 32px at the system DPI; everything larger is upscaled from that one bitmap.
pub fn apply_icon(hwnd: Hwnd) {
    use std::ptr;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, SM_CXICON, SM_CXSMICON, SM_CYICON,
        SM_CYSMICON, SendMessageW, WM_SETICON,
    };

    unsafe {
        let module = GetModuleHandleW(ptr::null());
        let dpi = GetDpiForWindow(hwnd as _);
        for (which, cx_metric, cy_metric) in [
            (ICON_BIG, SM_CXICON, SM_CYICON),
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
        ] {
            // The id `build.rs` gives the `RT_GROUP_ICON` resource.
            let icon = LoadImageW(
                module as _,
                std::ptr::without_provenance::<u16>(1),
                IMAGE_ICON,
                GetSystemMetricsForDpi(cx_metric, dpi),
                GetSystemMetricsForDpi(cy_metric, dpi),
                0,
            );
            if !icon.is_null() {
                SendMessageW(hwnd as _, WM_SETICON, which as usize, icon as isize);
            }
        }
    }
}
