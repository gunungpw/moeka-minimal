//! On-disk app data for Moeka: config/cache paths, settings and
//! session YAML formats with IO, and the undo-history journal.
//! Extracted from the binary crate; behaviour unchanged.

pub mod app_settings;
pub mod atomic_write;
pub mod config_paths;
pub mod config_store;
pub mod history_store;
