//! Markdown parsing, decoration, formatting operations, and front-matter
//! handling extracted from the Moeka binary crate. No GPUI or platform I/O;
//! the only workspace dependency is `moeka-fs` (for the shared
//! image-extension list).

pub mod code_commands;
pub mod edit_plans;
pub mod front_matter;
pub mod incremental;
pub mod markdown;
pub mod markdown_format;
pub mod source_context;
pub mod source_edit;
pub mod table_ops;
