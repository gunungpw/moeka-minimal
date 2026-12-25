//! Host desktop integration.
//!
//! Every capability lives in its own module with one `cfg` branch per
//! platform, so adding a target means filling in one arm per file rather than
//! hunting for platform assumptions across the codebase.

pub(crate) mod clipboard;
pub(crate) mod dialog;
pub(crate) use moeka_platform::fs_task;
pub(crate) use moeka_ui::fonts;
pub(crate) mod image_decode;
pub(crate) use moeka_platform::keys;
#[cfg(target_os = "macos")]
pub(crate) use moeka_platform_macos::macos;
pub(crate) mod motion;
pub(crate) mod paths;
pub(crate) mod security_scope;
pub(crate) mod shell;
pub(crate) mod trash;
pub(crate) mod window_chrome;
pub(crate) mod window_state;
#[cfg(any(windows, test))]
pub(crate) use moeka_platform_win::windows_single_instance;

// Real fs threads wake the GPUI test scheduler off-thread, and upstream treats
// finished-scheduler wakes as non-determinism. Poll the test executor so
// spawned tasks can claim fs results and release their permits, rather than
// blocking on a global idle check before the task awaiting that result runs.
#[cfg(all(test, feature = "gpui-test-support"))]
pub(crate) fn drain_background_fs_work(cx: &mut gpui::TestAppContext) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut idle_checks = 0;
    loop {
        cx.run_until_parked();
        if fs_task::is_idle_on_current_thread() {
            idle_checks += 1;
            if idle_checks >= 2 {
                break;
            }
        } else {
            idle_checks = 0;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    /// The app crate must reach the filesystem through the `moeka-fs`
    /// backends, never the standard filesystem module directly (the core
    /// crate carries the same guard for its own sources).
    #[test]
    fn application_filesystem_access_uses_explicit_backends() {
        use std::path::PathBuf;

        let direct = ["std", "fs"].join("::");
        let grouped = regex::Regex::new(r"use\s+std::\{[^;]*\bfs\b").unwrap();
        let mut directories = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(directory) = directories.pop() {
            for entry in moeka_fs::local::native::read_dir(directory).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    directories.push(entry.path());
                } else if entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "rs")
                {
                    let source = moeka_fs::local::native::read_to_string(entry.path()).unwrap();
                    assert!(
                        !source.contains(&direct) && !grouped.is_match(&source),
                        "{} bypasses the common filesystem boundary",
                        entry.path().display()
                    );
                }
            }
        }
    }
}
