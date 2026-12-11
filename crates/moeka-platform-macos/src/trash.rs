//! macOS Trash backend: `statfs` mount flags decide the volume policy.

use std::path::Path;

use moeka_fs::local::native as fs;
use moeka_platform::fs_task::check_deadline;
use moeka_platform::trash::{TrashBackend, volume_probe_path};

pub struct MacosTrash;

impl TrashBackend for MacosTrash {
    fn is_network_volume(path: &Path, metadata: &fs::Metadata) -> anyhow::Result<bool> {
        is_network_volume(path, metadata)
    }

    fn trash_local(path: &Path) -> anyhow::Result<()> {
        check_deadline()?;
        moeka_fs::trash::move_to_trash(path, &check_deadline).map_err(anyhow::Error::from)
    }
}

fn is_network_volume(path: &Path, metadata: &fs::Metadata) -> anyhow::Result<bool> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let probe = volume_probe_path(path, metadata);
    let probe = CString::new(probe.as_os_str().as_bytes())?;
    let mut status = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // statfs uses caller-owned storage, unlike getmntinfo's shared mount table.
    if unsafe { libc::statfs(probe.as_ptr(), status.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let status = unsafe { status.assume_init() };
    Ok(macos_mount_is_network(status.f_flags))
}

fn macos_mount_is_network(flags: u32) -> bool {
    // MNT_LOCAL (Darwin sys/mount.h); SMB/NFS mounts do not set this flag.
    flags & 0x0000_1000 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_flags_are_not_error_message_dependent() {
        assert!(!macos_mount_is_network(0x1000));
        assert!(!macos_mount_is_network(0x1001));
        assert!(macos_mount_is_network(0));
        assert!(macos_mount_is_network(1));
    }

    #[test]
    fn native_volume_probe_accepts_a_temp_fixture() {
        let temp = tempfile::tempdir().unwrap();
        let path = moeka_fs::trash::deletion_path(temp.path()).unwrap();
        is_network_volume(&path, &fs::symlink_metadata(&path).unwrap()).unwrap();
    }
}
