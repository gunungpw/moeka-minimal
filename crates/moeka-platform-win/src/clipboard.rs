//! Windows clipboard backend (`CF_HDROP` file lists).

use std::path::{Path, PathBuf};

pub fn write_file(path: &Path) -> anyhow::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_HDROP,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow},
    };

    let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
    name.extend([0, 0]);
    // DROPFILES: pFiles, POINT, fNC, fWide, followed by a double-NUL path list.
    let mut bytes = Vec::with_capacity(20 + name.len() * 2);
    for field in [20u32, 0, 0, 0, 1] {
        bytes.extend(field.to_le_bytes());
    }
    for unit in name {
        bytes.extend(unit.to_le_bytes());
    }
    unsafe {
        let owner = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            windows_sys::w!("Moeka Clipboard"),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        anyhow::ensure!(
            !owner.is_null(),
            moeka_i18n::runtime::rt!(ClipboardFailed, std::io::Error::last_os_error())
        );
        let result = (|| {
            anyhow::ensure!(
                OpenClipboard(owner) != 0,
                moeka_i18n::runtime::rt!(ClipboardFailed, std::io::Error::last_os_error())
            );
            let result = (|| {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
                anyhow::ensure!(
                    !memory.is_null(),
                    moeka_i18n::runtime::RuntimeText::ClipboardFailed.to_string()
                );
                let pointer = GlobalLock(memory);
                if pointer.is_null() {
                    GlobalFree(memory);
                    anyhow::bail!(moeka_i18n::runtime::RuntimeText::ClipboardFailed.to_string());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast(), bytes.len());
                GlobalUnlock(memory);
                if EmptyClipboard() == 0 || SetClipboardData(CF_HDROP as u32, memory).is_null() {
                    let error = std::io::Error::last_os_error();
                    GlobalFree(memory);
                    anyhow::bail!(moeka_i18n::runtime::rt!(ClipboardFailed, error));
                }
                Ok(())
            })();
            CloseClipboard();
            result
        })();
        DestroyWindow(owner);
        result
    }
}

/// Paths of files copied to the system clipboard, newest selection first.
pub fn file_paths() -> Vec<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Ole::CF_HDROP;
    use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Vec::new();
        }

        let handle = GetClipboardData(CF_HDROP as u32);
        if handle.is_null() {
            CloseClipboard();
            return Vec::new();
        }

        let files = handle as HDROP;
        // `u32::MAX` asks for the entry count instead of a path.
        let count = DragQueryFileW(files, u32::MAX, std::ptr::null_mut(), 0);
        let mut paths = Vec::with_capacity(count as usize);

        for index in 0..count {
            // The reported length excludes the terminating NUL.
            let length = DragQueryFileW(files, index, std::ptr::null_mut(), 0);
            if length == 0 {
                continue;
            }

            let mut buffer = vec![0u16; length as usize + 1];
            let written = DragQueryFileW(files, index, buffer.as_mut_ptr(), buffer.len() as u32);
            if written == 0 {
                continue;
            }

            buffer.truncate(written as usize);
            paths.push(PathBuf::from(OsString::from_wide(&buffer)));
        }

        CloseClipboard();
        paths
    }
}
