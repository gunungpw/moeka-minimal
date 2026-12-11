use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{ScrollHandle, Task};

use super::*;

/// Right utility panel state (outline rail, info panel, and the shared
/// utility-panel chrome), split out of `EditorView` (Phase 2 domain split;
/// behaviour unchanged). Accessed as `self.right_panel.<field>`.
pub(crate) struct RightPanelState {
    pub(crate) rail_visible: bool,
    pub(crate) rail_hovered: bool,
    pub(crate) rail_clicked_active_line: Option<usize>,
    pub(crate) rail_collapsed_heading_lines: HashSet<usize>,
    pub(super) tab_states: HashMap<String, outline::OutlineTabState>,
    pub(crate) headings_cache: RefCell<Vec<outline::OutlineHeading>>,
    pub(crate) headings_cache_dirty: Cell<bool>,
    pub(crate) panel_layout_epoch: usize,
    pub(crate) panel_layout_cache: RefCell<outline::OutlinePanelLayoutCache>,
    pub(super) fold_motion: RefCell<Option<outline::OutlineFoldMotion>>,
    pub(crate) rail_previous_active_line: Cell<Option<usize>>,
    pub(crate) rail_last_active_line: Cell<Option<usize>>,
    pub(crate) rail_active_since: Cell<Option<Instant>>,
    pub(crate) rail_hover_from: Cell<f32>,
    pub(crate) rail_hover_target: Cell<f32>,
    pub(crate) rail_hover_since: Cell<Option<Instant>>,
    /// Width (px, from the right viewport edge) occupied by the outline rail's
    /// interactive zone this frame, so toolbar-hover logic can treat hovering it
    /// as keep-visible. 0 when the rail is not shown.
    pub(crate) rail_zone_from_right: Cell<f32>,
    pub(crate) info_scroll_handle: ScrollHandle,
    pub(crate) info_export_height: Rc<Cell<Option<f32>>>,
    pub(crate) panel_scroll_handle: ScrollHandle,
    pub(crate) info_cache_tab_id: Option<String>,
    pub(crate) info_cache_result: Option<Option<Arc<info_panel::InfoPanelData>>>,
    pub(crate) info_refresh_epoch: usize,
    pub(crate) info_refresh_task: Option<Task<()>>,
    pub(crate) utility_panel: Option<RightUtilityPanel>,
    pub(crate) displayed_utility_panel: Option<RightUtilityPanel>,
    pub(crate) info_custom_width: Option<f32>,
    pub(crate) panel_custom_width: Option<f32>,
    pub(crate) utility_resizing: bool,
    pub(crate) utility_display_width: f32,
    pub(crate) utility_layout_width: f32,
    pub(crate) utility_width_target: f32,
    pub(crate) utility_width_epoch: usize,
    pub(crate) utility_width_task: Option<Task<()>>,
    pub(crate) navigation_epoch: Option<usize>,
}
