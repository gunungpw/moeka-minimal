//! macOS shell backend: goes through `NSWorkspace` so the app never forks a
//! helper process.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak, mpsc};
use std::time::Instant;

use block::ConcreteBlock;
use objc::runtime::Object;
use objc::{class, msg_send, sel, sel_impl};

use moeka_platform::fs_task;
use moeka_platform::shell::{FileAction, ShellBackend, ShellError};

use crate::macos::{file_url, file_url_with_directory, nsstring, nsstring_to_string};

pub struct MacosShell;

pub struct NativeRequest {
    lifetime: Weak<()>,
    deadline: Instant,
}

impl NativeRequest {
    fn new(lifetime: &Arc<()>) -> Self {
        Self {
            lifetime: Arc::downgrade(lifetime),
            deadline: Instant::now() + fs_task::REQUEST_TIMEOUT,
        }
    }

    fn may_launch(&self) -> bool {
        self.lifetime.strong_count() > 0 && Instant::now() < self.deadline
    }
}

impl ShellBackend for MacosShell {
    type Request = NativeRequest;

    fn prepare_request(lifetime: &Arc<()>) -> Self::Request {
        NativeRequest::new(lifetime)
    }

    fn run_file_action(
        action: FileAction,
        path: PathBuf,
        is_directory: bool,
        request: &Self::Request,
    ) -> io::Result<()> {
        run_file_action(action, path, is_directory, request)
    }

    fn open_url(url: &str) -> Result<(), ShellError> {
        open_url(url)
    }

    fn open_path(path: &Path) -> Result<(), ShellError> {
        open_path(path)
    }

    fn reveal(path: &Path) -> Result<(), ShellError> {
        reveal(path)
    }
}

fn run_file_action(
    action: FileAction,
    path: PathBuf,
    is_directory: bool,
    request: &NativeRequest,
) -> io::Result<()> {
    if path.to_str().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            invalid_path(&path),
        ));
    }
    fs_task::check_deadline()?;
    let deadline = request.deadline;
    let (sender, receiver) = mpsc::sync_channel(1);
    objc::rc::autoreleasepool(|| unsafe {
        let launch = ConcreteBlock::new(move || {
            if !request.may_launch() {
                let _ = sender.try_send(Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    moeka_i18n::runtime::RuntimeText::TaskNotStarted.to_string(),
                )));
                return;
            }
            // Passing the cached directory flag avoids NSURL's implicit stat.
            let target = file_url_with_directory(&path, is_directory);
            if target.is_null() {
                let _ = sender.try_send(Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    invalid_path(&path),
                )));
                return;
            }
            match action {
                FileAction::Open => {
                    let sender = sender.clone();
                    let completion =
                        ConcreteBlock::new(move |_: *mut Object, error: *mut Object| {
                            let result = if error.is_null() {
                                Ok(())
                            } else {
                                let description: *mut Object =
                                    msg_send![error, localizedDescription];
                                Err(io::Error::other(
                                    nsstring_to_string(description).unwrap_or_else(|| {
                                        moeka_i18n::runtime::RuntimeText::SystemOpenFailed
                                            .to_string()
                                            .into()
                                    }),
                                ))
                            };
                            let _ = sender.try_send(result);
                        })
                        .copy();
                    let configuration: *mut Object =
                        msg_send![class!(NSWorkspaceOpenConfiguration), configuration];
                    let _: () = msg_send![workspace(),
                        openURL: target
                        configuration: configuration
                        completionHandler: &*completion];
                }
                FileAction::Reveal => {
                    let urls: *mut Object = msg_send![class!(NSArray), arrayWithObject: target];
                    let _: () = msg_send![workspace(), activateFileViewerSelectingURLs: urls];
                    let _ = sender.try_send(Ok(()));
                }
            }
        })
        .copy();
        let queue: *mut Object = msg_send![class!(NSOperationQueue), mainQueue];
        let _: () = msg_send![queue, addOperationWithBlock: &*launch];
    });
    receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => io::Error::new(
                io::ErrorKind::TimedOut,
                moeka_i18n::runtime::RuntimeText::TaskTimedOut.to_string(),
            ),
            mpsc::RecvTimeoutError::Disconnected => {
                io::Error::other(moeka_i18n::runtime::RuntimeText::WorkerFailed.to_string())
            }
        })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_file_requests_do_not_launch_after_cancellation_or_deadline() {
        let lifetime = Arc::new(());
        let mut request = NativeRequest::new(&lifetime);
        assert!(request.may_launch());
        request.deadline = Instant::now();
        assert!(!request.may_launch());
        let request = NativeRequest::new(&lifetime);
        drop(lifetime);
        assert!(!request.may_launch());
    }
}

fn workspace() -> *mut Object {
    unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] }
}

fn invalid_path(path: &Path) -> ShellError {
    ShellError::Open(moeka_i18n::runtime::rt!(InvalidPath, path.display()).to_string())
}

fn open_url(url: &str) -> Result<(), ShellError> {
    unsafe {
        let target: *mut Object = msg_send![class!(NSURL), URLWithString: nsstring(url)];
        if target.is_null() {
            return Err(ShellError::Open(
                moeka_i18n::runtime::rt!(InvalidPath, url).to_string(),
            ));
        }

        let opened: bool = msg_send![workspace(), openURL: target];
        opened.then_some(()).ok_or_else(|| {
            ShellError::Open(moeka_i18n::runtime::rt!(SystemOpenFailed, url).to_string())
        })
    }
}

fn open_path(path: &Path) -> Result<(), ShellError> {
    if !path.is_absolute() || path.to_str().is_none_or(|text| text.contains('\0')) {
        return Err(invalid_path(path));
    }
    // Existing export callers already run on workers; AppKit still needs
    // its launch dispatched onto the main queue.
    let is_main: bool = unsafe { msg_send![class!(NSThread), isMainThread] };
    if !is_main {
        let lifetime = Arc::new(());
        let request = NativeRequest::new(&lifetime);
        return run_file_action(
            FileAction::Open,
            path.to_owned(),
            path.as_os_str().as_encoded_bytes().ends_with(b"/"),
            &request,
        )
        .map_err(|error| ShellError::Open(error.to_string()));
    }
    unsafe {
        let target = file_url(path);
        if target.is_null() {
            return Err(invalid_path(path));
        }

        let opened: bool = msg_send![workspace(), openURL: target];
        opened.then_some(()).ok_or_else(|| {
            ShellError::Open(moeka_i18n::runtime::rt!(SystemOpenFailed, path.display()).to_string())
        })
    }
}

fn reveal(path: &Path) -> Result<(), ShellError> {
    if !path.is_absolute() || path.to_str().is_none_or(|text| text.contains('\0')) {
        return Err(invalid_path(path));
    }
    let path = path.to_owned();
    unsafe {
        let reveal = ConcreteBlock::new(move || {
            let target = file_url(&path);
            if target.is_null() {
                return;
            }
            let urls: *mut Object = msg_send![class!(NSArray), arrayWithObject: target];
            let _: () = msg_send![workspace(), activateFileViewerSelectingURLs: urls];
        })
        .copy();
        let queue: *mut Object = msg_send![class!(NSOperationQueue), mainQueue];
        let _: () = msg_send![queue, addOperationWithBlock: &*reveal];
    }
    Ok(())
}
