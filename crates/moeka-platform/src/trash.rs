//! Local paths go to Trash; confirmed network volumes are deleted permanently.
//!
//! The orchestration (deadline checks, the "never bypass Trash on an
//! unconfirmed volume" policy) lives here; each OS crate supplies the
//! volume probe and the local Trash call via [`TrashBackend`].

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use moeka_fs::local::native as fs;

use crate::fs_task::check_deadline;

/// Per-OS volume detection and local Trash execution.
pub trait TrashBackend {
    fn is_network_volume(path: &Path, metadata: &fs::Metadata) -> anyhow::Result<bool>;
    fn trash_local(path: &Path) -> anyhow::Result<()>;
}

/// Fallback for operating systems without a backend.
pub struct UnsupportedTrash;

impl TrashBackend for UnsupportedTrash {
    fn is_network_volume(_path: &Path, _metadata: &fs::Metadata) -> anyhow::Result<bool> {
        Ok(false)
    }

    fn trash_local(path: &Path) -> anyhow::Result<()> {
        check_deadline()?;
        moeka_fs::trash::move_to_trash(path, &check_deadline).map_err(anyhow::Error::from)
    }
}

pub fn move_to_trash<B: TrashBackend>(path: &Path) -> anyhow::Result<()> {
    delete_with(path, B::is_network_volume, B::trash_local)
}

fn delete_with(
    path: &Path,
    network_volume: impl FnOnce(&Path, &fs::Metadata) -> anyhow::Result<bool>,
    trash_local: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    // Resolve ancestors, not the final component: deleting a symlink must not
    // delete (or select a volume policy based on) its target.
    check_deadline()?;
    let path = deletion_path(path)?;
    check_deadline()?;
    let metadata = fs::symlink_metadata(&path)?;
    check_deadline()?;
    let is_network = network_volume(&path, &metadata)
        .with_context(|| moeka_i18n::runtime::rt!(VolumeProbe, path.display()))?;
    // A probe can return after the caller has already observed a timeout.
    // Never let that late result start a destructive phase.
    check_deadline()?;
    if is_network {
        remove_permanently(&path)
            .with_context(|| moeka_i18n::runtime::rt!(NetworkDeleteFailed, path.display()))
    } else {
        // Permission, sharing violations, aborted operations and unknown errors
        // are not evidence that a local file can safely bypass Trash.
        trash_local(&path).with_context(|| moeka_i18n::runtime::rt!(TrashFailed, path.display()))
    }
}

fn deletion_path(path: &Path) -> anyhow::Result<PathBuf> {
    moeka_fs::trash::deletion_path(path).map_err(|error| {
        if moeka_fs::trash::is_unsafe_target(&error) {
            anyhow::anyhow!(moeka_i18n::runtime::RuntimeText::UnsafeDelete.to_string())
        } else {
            error.into()
        }
    })
}

pub fn remove_permanently(path: &Path) -> std::io::Result<()> {
    check_deadline()?;
    let metadata = fs::symlink_metadata(path)?;
    let file_type = metadata.file_type();
    check_deadline()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        // Directory symlinks (including dangling ones) require RemoveDirectoryW.
        if file_type.is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    if file_type.is_dir() && !file_type.is_symlink() {
        // std's implementation does not follow symlinks within the tree either.
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// The path whose volume decides the deletion policy: a symlink's parent,
/// because the link itself may point onto another volume.
pub fn volume_probe_path<'a>(path: &'a Path, metadata: &fs::Metadata) -> &'a Path {
    if metadata.file_type().is_symlink() {
        path.parent().expect("deletion_path validated the parent")
    } else {
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        sync::Arc,
        task::{Poll, Wake, Waker},
        time::Duration,
    };

    struct TestWaker(std::thread::Thread);

    impl Wake for TestWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on<T>(future: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(TestWaker(std::thread::current())));
        let mut cx = std::task::Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
                return result;
            }
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }

    #[test]
    fn late_volume_probe_cannot_start_trash_or_permanent_deletion() {
        let temp = tempfile::tempdir().unwrap();
        crate::fs_task::register_workspace_root(temp.path());
        for is_network in [true, false] {
            let file = temp.path().join(format!("note-{is_network}.md"));
            fs::write(&file, "keep").unwrap();
            let worker_file = file.clone();
            let (release, wait) = std::sync::mpsc::channel();
            let (finished, done) = std::sync::mpsc::channel();
            let result = block_on(crate::fs_task::run_with_timeout(
                "test late volume probe",
                file.clone(),
                Duration::from_millis(100),
                move || {
                    let result = delete_with(
                        &worker_file,
                        |_, _| {
                            wait.recv_timeout(Duration::from_secs(2))?;
                            Ok(is_network)
                        },
                        |_| panic!("late volume probe must not invoke Trash"),
                    );
                    finished
                        .send(result.as_ref().is_err_and(|error| {
                            error
                                .downcast_ref::<std::io::Error>()
                                .is_some_and(|error| error.kind() == std::io::ErrorKind::TimedOut)
                        }))
                        .unwrap();
                    Ok(result)
                },
            ));
            assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
            release.send(()).unwrap();
            assert!(done.recv_timeout(Duration::from_secs(2)).unwrap());
            assert_eq!(fs::read_to_string(file).unwrap(), "keep");
        }
    }

    #[test]
    fn expired_permanent_deletion_keeps_the_source() {
        let temp = tempfile::tempdir().unwrap();
        crate::fs_task::register_workspace_root(temp.path());
        let file = temp.path().join("note.md");
        fs::write(&file, "keep").unwrap();
        let worker_file = file.clone();
        let (release, wait) = std::sync::mpsc::channel();
        let (finished, done) = std::sync::mpsc::channel();
        let result = block_on(crate::fs_task::run_with_timeout(
            "test expired permanent deletion",
            file.clone(),
            Duration::from_millis(100),
            move || {
                wait.recv_timeout(Duration::from_secs(2)).unwrap();
                let result = remove_permanently(&worker_file);
                finished
                    .send(result.as_ref().err().map(std::io::Error::kind))
                    .unwrap();
                result
            },
        ));
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        release.send(()).unwrap();
        assert_eq!(
            done.recv_timeout(Duration::from_secs(2)).unwrap(),
            Some(std::io::ErrorKind::TimedOut)
        );
        assert_eq!(fs::read_to_string(file).unwrap(), "keep");
    }

    #[test]
    fn network_files_and_directories_are_removed_without_calling_trash() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("note.md");
        let directory = temp.path().join("notes");
        fs::write(&file, "note").unwrap();
        fs::create_dir_all(directory.join("nested")).unwrap();
        fs::write(directory.join("nested/child.md"), "child").unwrap();
        for path in [&file, &directory] {
            delete_with(
                path,
                |_, _| Ok(true),
                |_| panic!("network paths bypass Trash"),
            )
            .unwrap();
            assert!(fs::symlink_metadata(path).is_err());
        }
    }

    #[test]
    fn local_files_use_trash_without_direct_deletion() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("note.md");
        fs::write(&file, "keep").unwrap();
        let mut called = false;
        delete_with(
            &file,
            |_, _| Ok(false),
            |_| {
                called = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(called);
        assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    }

    #[test]
    fn local_trash_errors_never_allow_permanent_deletion() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("note.md");
        fs::write(&file, "keep").unwrap();
        let errors = [
            anyhow::Error::from(std::io::Error::from_raw_os_error(18)),
            anyhow::Error::from(std::io::Error::from_raw_os_error(45)),
            anyhow::Error::from(std::io::Error::from_raw_os_error(95)),
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "no trash").into(),
            std::io::Error::new(std::io::ErrorKind::Unsupported, "unsupported").into(),
            trash::Error::Os {
                code: 32,
                description: "file locked".into(),
            }
            .into(),
            trash::Error::Os {
                code: -2147024891,
                description: "access denied".into(),
            }
            .into(),
            trash::Error::Unknown {
                description: "Some operations were aborted".into(),
            }
            .into(),
            anyhow::anyhow!("trashItemAtURL: volume doesn't have one"),
            anyhow::anyhow!("废纸篓不可用 / recycle bin unavailable / .Trash: No such file"),
        ];
        for error in errors {
            assert!(delete_with(&file, |_, _| Ok(false), |_| Err(error)).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
        }
    }

    #[test]
    fn failed_volume_detection_does_not_delete_or_call_trash() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("note.md");
        fs::write(&file, "keep").unwrap();
        assert!(
            delete_with(
                &file,
                |_, _| Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "probe failed"
                )
                .into()),
                |_| panic!("failed probe must stop deletion"),
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(file).unwrap(), "keep");
    }

    #[test]
    fn invalid_and_missing_paths_do_not_reach_deletion() {
        let temp = tempfile::tempdir().unwrap();
        for path in [
            Path::new(""),
            Path::new("."),
            Path::new(".."),
            &temp.path().join(".."),
            temp.path().parent().unwrap().ancestors().last().unwrap(),
            &temp.path().join("missing"),
        ] {
            assert!(
                delete_with(
                    path,
                    |_, _| panic!("invalid target"),
                    |_| panic!("invalid target")
                )
                .is_err()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_symlinks_keep_their_identity_through_ancestor_resolution() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("entries");
        let alias = temp.path().join("alias");
        let target = temp.path().join("target.md");
        fs::create_dir(&parent).unwrap();
        symlink(&parent, &alias).unwrap();
        fs::write(&target, "keep").unwrap();
        for destination in [&target, &temp.path().join("missing")] {
            let link = parent.join("link");
            symlink(destination, &link).unwrap();
            let expected = parent.canonicalize().unwrap().join("link");
            assert!(
                delete_with(
                    &alias.join("link"),
                    |path, metadata| {
                        assert_eq!(path, expected);
                        assert!(metadata.file_type().is_symlink());
                        assert_eq!(
                            volume_probe_path(path, metadata),
                            expected.parent().unwrap()
                        );
                        Ok(false)
                    },
                    |path| {
                        assert_eq!(path, expected);
                        Err(anyhow::anyhow!("unknown local Trash failure"))
                    },
                )
                .is_err()
            );
            assert_eq!(fs::read_link(&link).unwrap(), *destination);
            assert_eq!(fs::read_to_string(&target).unwrap(), "keep");
            fs::remove_file(link).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn permanent_deletion_unlinks_symlinks_not_their_targets() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep.md"), "keep").unwrap();
        for (name, destination) in [
            ("dir-link", target.clone()),
            ("file-link", target.join("keep.md")),
            ("dangling", temp.path().join("missing")),
        ] {
            let link = temp.path().join(name);
            symlink(destination, &link).unwrap();
            delete_with(
                &link,
                |path, metadata| {
                    assert!(metadata.file_type().is_symlink());
                    assert_eq!(volume_probe_path(path, metadata), path.parent().unwrap());
                    Ok(true)
                },
                |_| panic!("network link should be unlinked"),
            )
            .unwrap();
            assert!(fs::symlink_metadata(link).is_err());
            assert_eq!(fs::read_to_string(target.join("keep.md")).unwrap(), "keep");
        }
        let tree = temp.path().join("tree");
        fs::create_dir(&tree).unwrap();
        symlink(&target, tree.join("external")).unwrap();
        remove_permanently(&tree).unwrap();
        assert_eq!(fs::read_to_string(target.join("keep.md")).unwrap(), "keep");
    }

    #[cfg(windows)]
    #[test]
    fn windows_permanent_deletion_unlinks_directory_file_and_dangling_symlinks() {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep.md"), "keep").unwrap();
        let dir_link = temp.path().join("dir-link");
        if let Err(error) = symlink_dir(&target, &dir_link) {
            if error.raw_os_error() == Some(1314) {
                eprintln!(
                    "symlink fixture needs Windows Developer Mode or SeCreateSymbolicLinkPrivilege"
                );
                return;
            }
            panic!("could not create symlink fixture: {error}");
        }
        let file_link = temp.path().join("file-link");
        let dangling_dir = temp.path().join("dangling-dir");
        let dangling_file = temp.path().join("dangling-file");
        symlink_file(target.join("keep.md"), &file_link).unwrap();
        symlink_dir(temp.path().join("missing-dir"), &dangling_dir).unwrap();
        symlink_file(temp.path().join("missing-file"), &dangling_file).unwrap();
        for link in [dir_link, file_link, dangling_dir, dangling_file] {
            delete_with(
                &link,
                |path, metadata| {
                    assert!(metadata.file_type().is_symlink());
                    assert_eq!(volume_probe_path(path, metadata), path.parent().unwrap());
                    Ok(true)
                },
                |_| panic!("network symlink bypasses Trash"),
            )
            .unwrap();
            assert!(fs::symlink_metadata(&link).is_err());
            assert_eq!(fs::read_to_string(target.join("keep.md")).unwrap(), "keep");
        }
        let tree = temp.path().join("tree");
        fs::create_dir(&tree).unwrap();
        symlink_dir(&target, tree.join("external")).unwrap();
        remove_permanently(&tree).unwrap();
        assert_eq!(fs::read_to_string(target.join("keep.md")).unwrap(), "keep");
    }
}
