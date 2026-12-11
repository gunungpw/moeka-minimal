//! Reduced-motion preference (macOS NSWorkspace).

use std::io;

pub fn reduced_motion() -> io::Result<bool> {
    use objc::{class, msg_send, sel, sel_impl};
    let reduced: objc::runtime::BOOL = unsafe {
        let workspace: *mut objc::runtime::Object = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    };
    Ok(reduced != objc::runtime::NO)
}
