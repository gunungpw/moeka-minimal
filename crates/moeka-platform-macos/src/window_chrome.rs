//! macOS title-bar drag, operating on the raw `NSView` pointer the app
//! crate extracts from its gpui window.

use std::ffi::c_void;

use objc::runtime::Object;
use objc::{class, msg_send, sel, sel_impl};

pub fn start_drag(ns_view: *mut c_void) {
    unsafe {
        let ns_view = ns_view as *mut Object;
        let ns_window: *mut Object = msg_send![ns_view, window];
        let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
        let event: *mut Object = msg_send![app, currentEvent];
        if !ns_window.is_null() && !event.is_null() {
            let () = msg_send![ns_window, performWindowDragWithEvent: event];
        }
    }
}
