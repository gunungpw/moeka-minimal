//! Atomic file writes shared by the settings/session/history
//! stores. The editor's file_ops module re-exports these so
//! existing call sites are unchanged.

use std::io::{self, Write};
use std::path::Path;

use moeka_fs::local::native::{self as fs, OpenOptions};
use moeka_platform::fs_task::check_deadline;
pub fn is_atomic_write_temp_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    name.starts_with(".moeka-save-") && name.ends_with(".tmp")
}

pub fn atomic_write(path: &Path, content: &[u8]) -> io::Result<()> {
    check_deadline()?;
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return atomic_write(&fs::canonicalize(path)?, content);
    }
    check_deadline()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    atomic_write_with_tempfile(path, content)
}

fn atomic_write_with_tempfile(path: &Path, content: &[u8]) -> io::Result<()> {
    check_deadline()?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::Builder::new()
        .prefix(".moeka-save-")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    check_deadline()?;
    if let Ok(metadata) = fs::metadata(path) {
        check_deadline()?;
        let _ = file.as_file().set_permissions(metadata.permissions());
    }
    check_deadline()?;
    file.write_all(content)?;
    sync_file_if_supported(file.as_file())?;
    check_deadline()?;
    match file.persist(path) {
        Ok(_) => Ok(()),
        Err(atomic_error) => {
            check_deadline()?;
            if matches!(
                atomic_error.error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) {
                return Err(atomic_error.error);
            }
            write_without_atomic_replace(path, content).map_err(|fallback_error| {
                io::Error::new(
                    fallback_error.kind(),
                    moeka_i18n::runtime::rt!(
                        WriteFallbackFailed,
                        atomic_error.error,
                        fallback_error
                    ),
                )
            })
        }
    }
}

fn write_existing_file_in_place(path: &Path, content: &[u8]) -> io::Result<()> {
    check_deadline()?;
    let mut file = OpenOptions::new().write(true).open(path)?;
    check_deadline()?;
    file.write_all(content)?;
    check_deadline()?;
    file.set_len(content.len() as u64)?;
    sync_file_if_supported(&file)
}

pub fn write_without_atomic_replace(path: &Path, content: &[u8]) -> io::Result<()> {
    check_deadline()?;
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            check_deadline()?;
            let result = file
                .write_all(content)
                .and_then(|()| sync_file_if_supported(&file));
            drop(file);
            if result.as_ref().is_err_and(|error| {
                !matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                )
            }) && check_deadline().is_ok()
            {
                let _ = fs::remove_file(path);
            }
            result
        }
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                && fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) =>
        {
            write_existing_file_in_place(path, content)
        }
        Err(error) => Err(error),
    }
}

fn sync_file_if_supported(file: &fs::File) -> io::Result<()> {
    check_deadline()?;
    accept_unsupported_sync(file.sync_all())
}

pub fn accept_unsupported_sync(result: io::Result<()>) -> io::Result<()> {
    match result {
        Ok(()) => Ok(()),
        Err(error)
            if error.kind() == io::ErrorKind::Unsupported || error.raw_os_error() == Some(45) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}
