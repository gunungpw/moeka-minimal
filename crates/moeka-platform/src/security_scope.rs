//! Non-macOS stub for security-scoped bookmarks.
//!
//! Bookmarks are a macOS sandbox concept; elsewhere plain paths keep working.

use std::path::{Path, PathBuf};

pub fn start_access(_bookmark: &str) -> Option<PathBuf> {
    None
}

pub fn stop_access(_path: &Path) {}
