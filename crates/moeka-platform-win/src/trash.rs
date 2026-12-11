//! Windows Trash backend: drive type decides the volume policy; the Trash
//! call itself runs on a fresh thread that owns its COM apartment.

use std::path::Path;

use anyhow::Context as _;
use moeka_fs::local::native as fs;
use moeka_platform::fs_task::check_deadline;
use moeka_platform::trash::{TrashBackend, volume_probe_path};

pub struct WindowsTrash;

impl TrashBackend for WindowsTrash {
    fn is_network_volume(path: &Path, metadata: &fs::Metadata) -> anyhow::Result<bool> {
        windows_network_volume(volume_probe_path(path, metadata), |probe| {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};

            let probe: Vec<u16> = probe.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut root = vec![0u16; 32768];
            if unsafe { GetVolumePathNameW(probe.as_ptr(), root.as_mut_ptr(), root.len() as u32) }
                == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(unsafe { GetDriveTypeW(root.as_ptr()) })
        })
    }

    fn trash_local(path: &Path) -> anyhow::Result<()> {
        check_deadline()?;
        let path = path.to_owned();
        run_trash_on_thread(move || trash::delete(path).map_err(anyhow::Error::from))
    }
}

fn windows_network_volume(
    path: &Path,
    drive_type: impl FnOnce(&Path) -> std::io::Result<u32>,
) -> anyhow::Result<bool> {
    use std::path::{Component, Prefix};

    if matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    ) {
        return Ok(true);
    }
    match drive_type(path)? {
        4 => Ok(true),              // DRIVE_REMOTE: includes mapped SMB drives.
        2 | 3 | 5 | 6 => Ok(false), // Removable, fixed, CD-ROM and RAM disk.
        _ => anyhow::bail!(moeka_i18n::runtime::rt!(VolumeProbe, path.display())),
    }
}

fn run_trash_on_thread(
    operation: impl FnOnce() -> anyhow::Result<()> + Send + 'static,
) -> anyhow::Result<()> {
    // trash 5 initializes STA COM and can panic on CoInitializeEx/CoCreateInstance.
    // GPUI's WinRT pool may already be MTA; its FFI callback must not unwind.
    // A fresh Rust thread owns the COM apartment and join contains Rust panics.
    std::thread::Builder::new()
        .name("moeka-trash".into())
        .spawn(operation)
        .context(moeka_i18n::runtime::RuntimeText::TrashFailed.to_string())?
        .join()
        .map_err(|panic| {
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("non-string panic");
            anyhow::anyhow!(moeka_i18n::runtime::rt!(WorkerFailed, "Trash", message))
        })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trash_worker_has_its_own_thread_and_returns_errors() {
        let caller = std::thread::current().id();
        run_trash_on_thread(move || {
            assert_ne!(std::thread::current().id(), caller);
            Ok(())
        })
        .unwrap();
        let error = run_trash_on_thread(|| Err(anyhow::anyhow!("COM failure"))).unwrap_err();
        assert_eq!(error.to_string(), "COM failure");
    }

    #[test]
    fn trash_worker_contains_dependency_panics() {
        for operation in ["CoInitializeEx", "CoCreateInstance"] {
            let result = run_trash_on_thread(move || panic!("Call to {operation} failed"));
            assert!(format!("{:#}", result.unwrap_err()).contains(operation));
        }
        let error = run_trash_on_thread(|| std::panic::panic_any(())).unwrap_err();
        assert!(error.to_string().contains("non-string panic"));
        run_trash_on_thread(|| Ok(())).unwrap();
    }

    #[test]
    fn trash_worker_can_initialize_sta_from_an_mta_caller() {
        use windows_sys::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
        };

        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() };
            }
        }

        // Use a fresh caller too, so another test's apartment cannot interfere.
        std::thread::spawn(|| {
            assert!(unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) } >= 0);
            let _caller_apartment = Apartment;
            run_trash_on_thread(|| {
                assert!(
                    unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) }
                        >= 0
                );
                let _worker_apartment = Apartment;
                Ok(())
            })
            .unwrap();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn native_volume_probe_accepts_a_temp_fixture() {
        let temp = tempfile::tempdir().unwrap();
        let path = moeka_fs::trash::deletion_path(temp.path()).unwrap();
        WindowsTrash::is_network_volume(&path, &fs::symlink_metadata(&path).unwrap()).unwrap();
    }

    #[test]
    fn unc_and_mapped_drives_are_network_but_local_and_unknown_drives_are_not() {
        for path in [r"\\server\share\note.md", r"\\?\UNC\server\share\note.md"] {
            assert!(
                windows_network_volume(Path::new(path), |_| panic!("UNC needs no drive probe"))
                    .unwrap()
            );
        }
        assert!(windows_network_volume(Path::new(r"Z:\note.md"), |_| Ok(4)).unwrap());
        for drive in [2, 3, 5, 6] {
            assert!(!windows_network_volume(Path::new(r"C:\note.md"), |_| Ok(drive)).unwrap());
        }
        assert!(!windows_network_volume(Path::new(r"\\?\C:\note.md"), |_| Ok(3)).unwrap());
        for drive in [0, 1, 7, u32::MAX] {
            assert!(windows_network_volume(Path::new(r"Z:\note.md"), |_| Ok(drive)).is_err());
        }
        assert!(
            windows_network_volume(Path::new(r"Z:\note.md"), |_| Err(
                std::io::Error::from_raw_os_error(5)
            ))
            .is_err()
        );
    }
}
