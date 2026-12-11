//! Linux Trash backend: `statfs` filesystem magic numbers decide the
//! volume policy.

use std::path::Path;

use moeka_fs::local::native as fs;
use moeka_platform::fs_task::check_deadline;
use moeka_platform::trash::{TrashBackend, volume_probe_path};

pub struct LinuxTrash;

impl TrashBackend for LinuxTrash {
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
    Ok(linux_fs_is_network(status.f_type as u32 as u64))
}

fn linux_fs_is_network(fs_type: u64) -> bool {
    // Linux uapi/linux/magic.h: SMB, CIFS, SMB2, NFS, AFS, Coda, Ceph, 9P.
    // FUSE alone cannot distinguish a local filesystem from sshfs: fail closed.
    matches!(
        fs_type,
        0x517b
            | 0xff53_4d42
            | 0xfe53_4d42
            | 0x6969
            | 0x5346_414f
            | 0x7375_7245
            | 0x00c3_6400
            | 0x0102_1997
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filesystem_types_are_not_error_message_dependent() {
        for fs_type in [
            0x517b,
            0xff53_4d42,
            0xfe53_4d42,
            0x6969,
            0x5346_414f,
            0x7375_7245,
            0x00c3_6400,
            0x0102_1997,
        ] {
            assert!(linux_fs_is_network(fs_type));
        }
        for fs_type in [0xef53, 0x9123_683e, 0x6573_5546] {
            assert!(!linux_fs_is_network(fs_type));
        }
    }

    #[test]
    fn native_volume_probe_accepts_a_temp_fixture() {
        let temp = tempfile::tempdir().unwrap();
        let path = moeka_fs::trash::deletion_path(temp.path()).unwrap();
        is_network_volume(&path, &fs::symlink_metadata(&path).unwrap()).unwrap();
    }
}
