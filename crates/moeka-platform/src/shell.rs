//! Opening files, folders and links through the host desktop environment.
//!
//! Scheme blocking, path preparation and the bounded async dispatch live
//! here; each OS crate supplies a [`ShellBackend`] (NSWorkspace on macOS,
//! `opener` elsewhere) and the app crate selects it with `cfg`.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fs_task;

/// Schemes whose handler would execute document-controlled code.
const BLOCKED_SCHEMES: [&str; 2] = ["javascript", "data"];

#[derive(Debug)]
pub enum ShellError {
    BlockedScheme(String),
    Open(String),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlockedScheme(scheme) => {
                write!(f, "{}", moeka_i18n::runtime::rt!(UnsafeLink, scheme))
            }
            Self::Open(message) => write!(f, "{message}"),
        }
    }
}

impl Error for ShellError {}

#[derive(Clone, Copy)]
pub enum FileAction {
    Open,
    Reveal,
}

/// Per-OS shell execution. `prepare_request` builds the token handed to
/// [`ShellBackend::run_file_action`] on the filesystem worker; macOS uses it
/// to cancel a launch whose future was dropped, other platforms ignore it.
pub trait ShellBackend: Send {
    type Request: Send + 'static;

    fn prepare_request(lifetime: &Arc<()>) -> Self::Request;

    fn run_file_action(
        action: FileAction,
        path: PathBuf,
        is_directory: bool,
        request: &Self::Request,
    ) -> io::Result<()>;

    fn open_url(url: &str) -> Result<(), ShellError>;
    fn open_path(path: &Path) -> Result<(), ShellError>;
    fn reveal(path: &Path) -> Result<(), ShellError>;
}

/// Fallback for operating systems without a backend.
pub struct UnsupportedShell;

impl ShellBackend for UnsupportedShell {
    type Request = ();

    fn prepare_request(_lifetime: &Arc<()>) {}

    fn run_file_action(
        _action: FileAction,
        _path: PathBuf,
        _is_directory: bool,
        _request: &(),
    ) -> io::Result<()> {
        Err(io::Error::other(
            moeka_i18n::runtime::RuntimeText::SystemOpenFailed.to_string(),
        ))
    }

    fn open_url(_url: &str) -> Result<(), ShellError> {
        Err(unsupported())
    }

    fn open_path(_path: &Path) -> Result<(), ShellError> {
        Err(unsupported())
    }

    fn reveal(_path: &Path) -> Result<(), ShellError> {
        Err(unsupported())
    }
}

fn unsupported() -> ShellError {
    ShellError::Open(
        moeka_i18n::runtime::RuntimeText::SystemOpenFailed
            .to_string()
            .to_owned(),
    )
}

/// Returns the URL scheme with whitespace and control characters stripped, so
/// that obfuscations like `java\tscript:` cannot slip past the block list.
fn normalized_scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    // A real scheme never contains these; anything else is a relative path.
    if scheme.contains(['/', '?', '#']) {
        return None;
    }

    let normalized: String = scheme
        .chars()
        .filter(|character| !character.is_whitespace() && !character.is_control())
        .collect();
    (!normalized.is_empty()).then_some(normalized)
}

/// Returns the scheme when it is one we refuse to hand to the system.
fn blocked_scheme(url: &str) -> Option<String> {
    normalized_scheme(url).filter(|scheme| {
        BLOCKED_SCHEMES
            .iter()
            .any(|blocked| scheme.eq_ignore_ascii_case(blocked))
    })
}

pub fn is_web_url(url: &str) -> bool {
    normalized_scheme(url).is_some_and(|scheme| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

/// Opens a link with the system handler for its scheme.
pub fn open_url<B: ShellBackend>(url: &str) -> Result<(), ShellError> {
    if let Some(scheme) = blocked_scheme(url) {
        return Err(ShellError::BlockedScheme(scheme));
    }

    B::open_url(url)
}

/// Legacy synchronous open; UI callers should use `open_path_async`.
/// macOS requires an absolute path to avoid Foundation resolving the CWD.
pub fn open_path<B: ShellBackend>(path: &Path) -> Result<(), ShellError> {
    B::open_path(path)
}

/// Legacy reveal; UI callers should use `reveal_async` for validation/errors.
/// macOS requires an absolute path to avoid Foundation resolving the CWD.
pub fn reveal<B: ShellBackend>(path: &Path) -> Result<(), ShellError> {
    B::reveal(path)
}

/// Opens a local path without waiting for the filesystem on the calling thread.
pub async fn open_path_async<B: ShellBackend>(path: PathBuf) -> io::Result<()> {
    run_file_action::<B>(FileAction::Open, path).await
}

/// Validates and reveals a path without blocking the UI. Finder's reveal API
/// acknowledges dispatch, not eventual selection; it has no completion/error API.
pub async fn reveal_async<B: ShellBackend>(path: PathBuf) -> io::Result<()> {
    run_file_action::<B>(FileAction::Reveal, path).await
}

pub fn prepare_file_action(path: &Path) -> io::Result<(PathBuf, bool)> {
    if path.as_os_str().is_empty() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            moeka_i18n::runtime::RuntimeText::InvalidPath.to_string(),
        ));
    }
    let path = std::path::absolute(path)?;
    let metadata = moeka_fs::local::native::metadata(&path)?;
    fs_task::check_deadline()?;
    Ok((path, metadata.is_dir()))
}

async fn run_file_action<B: ShellBackend>(action: FileAction, path: PathBuf) -> io::Result<()> {
    // Only this future owns the strong token. A cancelled/timed-out future must
    // not leave a native launch queued for much later on the main thread.
    let lifetime = Arc::new(());
    let request = B::prepare_request(&lifetime);
    let operation = match action {
        FileAction::Open => "open file with system application",
        FileAction::Reveal => "reveal in file manager",
    };
    let result = fs_task::run(operation, path.clone(), move || {
        let (path, is_directory) = prepare_file_action(&path)?;
        B::run_file_action(action, path, is_directory, &request)
    })
    .await;
    drop(lifetime);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::Duration;

    struct StubBackend;

    impl ShellBackend for StubBackend {
        type Request = ();

        fn prepare_request(_lifetime: &Arc<()>) {}

        fn run_file_action(
            _action: FileAction,
            _path: PathBuf,
            _is_directory: bool,
            _request: &(),
        ) -> io::Result<()> {
            Ok(())
        }

        fn open_url(_url: &str) -> Result<(), ShellError> {
            Ok(())
        }

        fn open_path(_path: &Path) -> Result<(), ShellError> {
            Ok(())
        }

        fn reveal(_path: &Path) -> Result<(), ShellError> {
            Ok(())
        }
    }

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
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
                return result;
            }
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }

    #[test]
    fn async_file_actions_preserve_missing_path_errors_without_launching() {
        let dir = tempfile::tempdir().unwrap();
        fs_task::register_workspace_root(dir.path());
        let path = dir.path().join("missing-attachment.bin");
        for result in [
            block_on(open_path_async::<StubBackend>(path.clone())),
            block_on(reveal_async::<StubBackend>(path.clone())),
        ] {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
            assert!(error.to_string().contains("missing-attachment.bin"));
        }
    }

    #[test]
    fn file_action_preparation_uses_worker_metadata_and_rejects_invalid_paths() {
        assert_eq!(
            prepare_file_action(Path::new("")).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            prepare_file_action(Path::new("invalid\0path"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        let dir = tempfile::tempdir().unwrap();
        assert!(prepare_file_action(dir.path()).unwrap().1);
        let file = dir.path().join("binary.dat");
        moeka_fs::local::native::write(&file, b"binary").unwrap();
        assert_eq!(prepare_file_action(&file).unwrap(), (file, false));
    }

    fn is_blocked_url(url: &str) -> bool {
        blocked_scheme(url).is_some()
    }

    #[test]
    fn blocks_code_executing_schemes_regardless_of_obfuscation() {
        assert!(is_blocked_url("javascript:alert(1)"));
        assert!(is_blocked_url("JavaScript:alert(1)"));
        assert!(is_blocked_url("  javascript:alert(1)"));
        assert!(is_blocked_url("java\tscript:alert(1)"));
        assert!(is_blocked_url("java\nscript:alert(1)"));
        assert!(is_blocked_url("data:text/html,<script>"));
        assert!(is_blocked_url("DATA:text/html,<script>"));
    }

    #[test]
    fn allows_web_and_custom_application_schemes() {
        assert!(!is_blocked_url("https://moeka.app/"));
        assert!(!is_blocked_url("http://example.com"));
        assert!(!is_blocked_url("mailto:hi@example.com"));
        assert!(!is_blocked_url("obsidian://open?vault=notes"));
        assert!(!is_blocked_url("file:///Users/me/note.md"));
    }

    #[test]
    fn relative_references_are_not_treated_as_schemes() {
        assert!(!is_blocked_url("./notes/javascript:file.md"));
        assert!(!is_blocked_url("notes/a?javascript:b"));
        assert!(!is_blocked_url("#javascript:anchor"));
        assert!(!is_blocked_url("plain-text-without-colon"));
    }

    #[test]
    fn only_http_and_https_honor_the_browser_override() {
        assert!(is_web_url("https://moeka.app/"));
        assert!(is_web_url("HTTP://example.com"));
        assert!(!is_web_url("mailto:hi@example.com"));
        assert!(!is_web_url("obsidian://open"));
    }
}
