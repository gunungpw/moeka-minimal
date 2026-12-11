//! Windows shell backend: `opener` maps to `ShellExecuteW`, and reveal uses
//! `explorer.exe /select,` so the folder opens with the item selected.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use opener::OpenError;

use moeka_platform::fs_task;
use moeka_platform::shell::{FileAction, ShellBackend, ShellError, is_web_url};

pub struct WindowsShell;

impl ShellBackend for WindowsShell {
    type Request = ();

    fn prepare_request(_lifetime: &Arc<()>) {}

    fn run_file_action(
        action: FileAction,
        path: PathBuf,
        _is_directory: bool,
        _request: &(),
    ) -> io::Result<()> {
        // These entry points are only called by the bounded filesystem worker, so
        // ShellExecute cannot re-enter GPUI and no UI thread waits on a thread join.
        fs_task::check_deadline()?;
        match action {
            FileAction::Open => opener::open(path).map_err(io::Error::other),
            FileAction::Reveal => {
                let mut argument = std::ffi::OsString::from("/select,");
                argument.push(path.as_os_str());
                std::process::Command::new("explorer.exe")
                    .arg(argument)
                    .spawn()?;
                Ok(())
            }
        }
    }

    fn open_url(url: &str) -> Result<(), ShellError> {
        open_url(url)
    }

    fn open_path(path: &Path) -> Result<(), ShellError> {
        let path = path.to_owned();
        away_from_ui(move || opener::open(path))
    }

    fn reveal(path: &Path) -> Result<(), ShellError> {
        reveal(path)
    }
}

/// Runs a blocking shell call on a thread of its own.
///
/// `ShellExecuteW` pumps the calling thread's message queue while it works.
/// On the UI thread that re-enters the window procedure in the middle of a
/// gpui update, and `App` is a `RefCell`, so the second borrow aborts the
/// process.
fn away_from_ui(
    call: impl FnOnce() -> Result<(), OpenError> + Send + 'static,
) -> Result<(), ShellError> {
    match std::thread::spawn(call).join() {
        Ok(result) => result.map_err(|error| ShellError::Open(error.to_string())),
        Err(_) => Err(ShellError::Open(
            moeka_i18n::runtime::RuntimeText::SystemOpenFailed
                .to_string()
                .to_owned(),
        )),
    }
}

fn open_url(url: &str) -> Result<(), ShellError> {
    // `$BROWSER` should only override real web links, not custom app schemes.
    let web = is_web_url(url);
    let url = url.to_owned();
    away_from_ui(move || {
        if web {
            opener::open_browser(url)
        } else {
            opener::open(url)
        }
    })
}

fn reveal(path: &Path) -> Result<(), ShellError> {
    use std::ffi::OsString;
    use std::process::Command;

    let mut select_argument = OsString::from("/select,");
    select_argument.push(path.as_os_str());
    match std::thread::spawn(move || Command::new("explorer.exe").arg(select_argument).spawn())
        .join()
    {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => Err(ShellError::Open(error.to_string())),
        Err(_) => Err(ShellError::Open(
            moeka_i18n::runtime::RuntimeText::SystemOpenFailed
                .to_string()
                .to_owned(),
        )),
    }
}
