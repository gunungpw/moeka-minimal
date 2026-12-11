//! macOS clipboard backend (NSPasteboard file references).

use std::path::{Path, PathBuf};

use objc::{class, msg_send, sel, sel_impl};

use crate::macos::nsstring;

pub fn write_file(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::ffi::OsStrExt;

    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    unsafe {
        let url: *mut objc::runtime::Object = msg_send![
            class!(NSURL),
            fileURLWithFileSystemRepresentation: path.as_ptr()
            isDirectory: false
            relativeToURL: std::ptr::null_mut::<objc::runtime::Object>()
        ];
        anyhow::ensure!(
            !url.is_null(),
            moeka_i18n::runtime::RuntimeText::InvalidPath.to_string()
        );
        let pasteboard: *mut objc::runtime::Object =
            msg_send![class!(NSPasteboard), generalPasteboard];
        anyhow::ensure!(
            !pasteboard.is_null(),
            moeka_i18n::runtime::RuntimeText::ClipboardFailed.to_string()
        );
        let objects: *mut objc::runtime::Object = msg_send![class!(NSArray), arrayWithObject: url];
        let _: isize = msg_send![pasteboard, clearContents];
        let success: bool = msg_send![pasteboard, writeObjects: objects];
        anyhow::ensure!(
            success,
            moeka_i18n::runtime::RuntimeText::ClipboardFailed.to_string()
        );
    }
    Ok(())
}

/// Paths of files copied to the system clipboard, newest selection first.
pub fn file_paths() -> Vec<PathBuf> {
    unsafe {
        let pasteboard: *mut objc::runtime::Object =
            msg_send![class!(NSPasteboard), generalPasteboard];
        if pasteboard.is_null() {
            return Vec::new();
        }

        let items: *mut objc::runtime::Object = msg_send![pasteboard, pasteboardItems];
        if items.is_null() {
            return Vec::new();
        }

        let count: usize = msg_send![items, count];
        let file_url_type = nsstring("public.file-url");
        let mut paths = Vec::new();

        for index in 0..count {
            let item: *mut objc::runtime::Object = msg_send![items, objectAtIndex: index];
            if item.is_null() {
                continue;
            }

            let url_string: *mut objc::runtime::Object =
                msg_send![item, stringForType: file_url_type];
            if url_string.is_null() {
                continue;
            }

            let url: *mut objc::runtime::Object =
                msg_send![class!(NSURL), URLWithString: url_string];
            if url.is_null() {
                continue;
            }

            let path_string: *mut objc::runtime::Object = msg_send![url, path];
            if let Some(path) = path_from_nsstring(path_string) {
                paths.push(path);
            }
        }

        paths
    }
}

fn path_from_nsstring(value: *mut objc::runtime::Object) -> Option<PathBuf> {
    use objc::{msg_send, sel, sel_impl};

    if value.is_null() {
        return None;
    }

    unsafe {
        let utf8: *const std::os::raw::c_char = msg_send![value, UTF8String];
        if utf8.is_null() {
            return None;
        }
        Some(PathBuf::from(
            std::ffi::CStr::from_ptr(utf8)
                .to_string_lossy()
                .into_owned(),
        ))
    }
}
