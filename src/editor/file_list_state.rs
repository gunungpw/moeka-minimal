use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{RenderImage, ScrollHandle, Task};

use super::*;

/// FileList pane state, split out of `EditorView` (Phase 2 domain split;
/// behaviour unchanged). Accessed as `self.file_list.<field>`.
pub(crate) struct FileListState {
    pub(crate) display_mode: FileListDisplayMode,
    pub(crate) dir: PathBuf,
    pub(crate) items: Vec<FileListItem>,
    pub(crate) dirty: bool,
    pub(crate) loaded_dir: Option<PathBuf>,
    pub(crate) epoch: usize,
    pub(crate) task: Option<Task<()>>,
    pub(crate) detail_task: Option<Task<()>>,
    pub(crate) images: HashMap<file_list::FileListImageKey, Option<Arc<RenderImage>>>,
    pub(crate) link_index: Arc<std::sync::Mutex<Option<attachments::WorkspaceLinkIndex>>>,
    pub(crate) scroll_handle: ScrollHandle,
    pub(crate) pending_scroll_top: Rc<Cell<Option<f32>>>,
    pub(crate) custom_width: Option<f32>,
    pub(crate) visible: bool,
    pub(crate) display_width: f32,
    pub(crate) layout_width: f32,
    pub(crate) width_target: f32,
    pub(crate) width_epoch: usize,
    pub(crate) width_task: Option<Task<()>>,
    pub(crate) resizing: bool,
    pub(crate) resize_grab_offset_x: f32,
    /// A markdown file whose FileList item should be scrolled into view once
    /// the current directory's items finish loading (tab/FileTree linkage).
    pub(crate) pending_reveal_path: Option<PathBuf>,
    /// When set, the pending FileList reveal centers the row instead of only
    /// bringing it minimally into view ("reveal in tree" navigation).
    pub(crate) pending_reveal_centered: bool,
    /// True when the currently open sidebar context menu was opened from a
    /// FileList item (used to route the follow-up rename/create input row).
    pub(crate) menu_origin: bool,
}
