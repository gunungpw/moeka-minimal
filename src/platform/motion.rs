//! OS reduced-motion preference; the per-OS implementations live in
//! `moeka-platform-{macos,win,linux}`.

use std::io;

pub(crate) async fn reduced_motion() -> io::Result<bool> {
    #[cfg(target_os = "macos")]
    {
        moeka_platform_macos::motion::reduced_motion()
    }
    #[cfg(windows)]
    {
        moeka_platform_win::motion::reduced_motion()
    }
    #[cfg(target_os = "linux")]
    {
        moeka_platform_linux::motion::reduced_motion().await
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Ok(false)
    }
}
