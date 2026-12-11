use std::cell::Cell;
use std::collections::HashMap;

use gpui::{Pixels, Point, ScrollHandle};

use super::*;

/// Tab strip state, split out of `EditorView` (Phase 2 domain split;
/// behaviour unchanged). Accessed as `self.tab_state.<field>`.
pub(crate) struct TabsState {
    pub(crate) tabs: Vec<OpenTab>,
    pub(crate) tab_layout_cache: HashMap<String, (LineDisplayCache, f32)>,
    pub(crate) active_tab_id: Option<String>,
    pub(crate) active_tab_index_cache: Cell<Option<usize>>,
    pub(crate) active_file_kind_cache: Option<FileKind>,
    pub(crate) next_tab_id: usize,
    pub(crate) preview_open_epoch: usize,
    pub(crate) tab_drag_candidate_id: Option<String>,
    pub(crate) tab_drag_press_position: Option<Point<Pixels>>,
    pub(crate) tab_dragging_id: Option<String>,
    pub(crate) recently_closed_tabs: Vec<OpenTab>,
    pub(crate) tab_navigation_history: Vec<TabNavigationTarget>,
    pub(crate) tab_navigation_index: usize,
    pub(crate) tab_navigation_suspended: bool,
    pub(crate) pending_close_tab_ids: Vec<String>,
    pub(crate) close_tab_return_to: Option<String>,
    pub(crate) tab_bar_scroll_handle: ScrollHandle,
}
