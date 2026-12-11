//! Linux shell backend: `opener` maps to `xdg-open` / D-Bus `FileManager1`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use opener::OpenError;

use moeka_platform::fs_task;
use moeka_platform::shell::{FileAction, ShellBackend, ShellError, is_web_url};

pub struct LinuxShell;

impl ShellBackend for LinuxShell {
    type Request = ();

    fn prepare_request(_lifetime: &Arc<()>) {}

    fn run_file_action(
        action: FileAction,
        path: PathBuf,
        _is_directory: bool,
        _request: &(),
    ) -> io::Result<()> {
        fs_task::check_deadline()?;
        match action {
            FileAction::Open => opener::open(path).map_err(io::Error::other),
            FileAction::Reveal => opener::reveal(path).map_err(io::Error::other),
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
        let path = path.to_owned();
        away_from_ui(move || opener::reveal(path))
    }
}

/// Runs a blocking shell call on a thread of its own so no UI thread waits
/// on a helper process.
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
