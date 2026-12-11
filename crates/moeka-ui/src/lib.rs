//! Shared UI controls, component styles, actions, font constants, and
//! wrapped-line shaping extracted from the Moeka binary crate. Depends
//! only on GPUI and `moeka-theme` (plus `smallvec` for shaping).

pub mod actions;
pub mod fonts;
pub mod style;
pub mod text_input;
pub mod ui;
pub mod wrapped_line;

/// Re-exported so `crate::hex_hsla!` keeps resolving inside this crate
/// (the macro itself lives in moeka-theme).
pub use moeka_theme::hex_hsla;
