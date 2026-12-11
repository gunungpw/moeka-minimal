mod app_settings;
mod assets;
mod attachments;
mod auto_save;
mod caret;
mod clipboard_methods;
mod code_commands;
mod command_palette;
mod commands;
pub(crate) mod config_paths;
mod config_store;
mod daily_notes;
mod decoration_edit;
mod display_cache_methods;
mod display_types;
mod edit_plans;
mod element;
pub(crate) mod export;
mod file_list;
pub(crate) mod file_ops;
mod file_tree;
mod file_watch;
mod fold;
mod handlers;
mod helpers;
mod history_methods;
mod history_store;
mod image_view;
mod indentation_picker;
mod info_panel;
mod input;
mod input_entity;
mod input_ime;
mod input_wrap;
pub(crate) use moeka_line_diff as line_diff;
mod line_drag;
mod list_viewport;
mod menus;
mod motion;
mod navigation_io;
mod notifications;
mod outline;
mod panel_width_methods;
mod pending_display;
mod preview_overlay;
mod profiler;
mod quick_open;
mod render;
mod render_pane;
mod scaling;
mod scrollbar;
mod scrollbar_methods;
mod search;
mod search_menu;
mod selection_toolbar;
mod session_store;
pub(crate) mod settings_panel;
mod shortcut;
mod sidebar_files;
mod sidebar_filter;
mod sidebar_motion;
mod sidebar_nav;
mod sidebar_ops;
mod sidebar_render;
mod sidebar_state;
mod sidebar_tree;
mod sidebar_ui;
mod source_edit;
mod source_input;
mod status_bar;
mod table_cell_render;
mod table_column_widths;
mod table_source;
mod tabs;
mod temp_store;
mod text_layout;
mod tooltip;
mod types;
mod view_helpers;
mod view_types;
mod whitespace;
mod workspace;
mod workspace_search;
mod workspace_tree;

pub(crate) use app_settings::{AppSettings, theme_kind_to_string};
pub(crate) use assets::*;
pub(crate) use attachments::AttachmentPolicy;
use decoration_edit::*;
use display_types::*;
pub(crate) use display_types::{
    LARGE_DOCUMENT_FRAME_BENCH_EDIT_FRAMES, LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES,
    LARGE_DOCUMENT_FRAME_BENCH_WARMUP, LargeDocumentFrameBench, LazyMarkdownDecorations,
    LineDisplayCache, LineDisplayInfo, leading_front_matter_line_range,
    new_lazy_markdown_decorations, parse_lazy_markdown_range,
};
pub(crate) use file_list::FileListItem;
pub(crate) use outline::MarkdownOutlineIndex;

use pending_display::*;
pub(crate) use pending_display::{
    ClickScrollAnchor, CodeBlockDisplayAction, CodeBlockDisplayOverride,
    EditorHorizontalScrollState, LineGeometryCacheState, NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET,
    PendingHistoryTransaction, PendingLineDisplayTransfer, PendingPreviewReveal,
    PendingTypingScrollGuard,
};
pub(crate) use scaling::{DocumentMode, DocumentModeScrollAnchor};
pub(crate) use scrollbar::{PanelScrollbarKind, PanelScrollbarState};
pub(crate) use search_menu::{SearchMenuConfig, SearchMenuRow};
pub(crate) use shortcut::{register_keybinding_overrides, set_application_menus};
pub(crate) use status_bar::IndentSettings;
pub(crate) use types::*;
use view_helpers::*;
pub(crate) use view_helpers::{
    classify_file_kind_for_bytes, default_document_text, file_kind_badge_text,
    file_kind_badge_text_for_name, file_kind_has_indicator, file_kind_has_indicator_for_name,
    is_markdown_file, parse_decorations_for_file_kind, split_file_name_for_display,
    task_core_syntax_len, task_list_continuation, task_prefix_len,
};
pub(crate) use view_types::*;

/// Version shown in the settings header.
pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor as IoCursor;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Local;
use gpui::{
    Bounds, ClipboardEntry, ClipboardItem, Context, FocusHandle, Focusable, Pixels, Point, Render,
    RenderImage, ScrollHandle, SharedString, Task,
};

use crate::wrapped_line::{ShapeWrappedExt, WrappedLine};

use crate::actions::*;
use crate::buffer::Buffer;
use crate::cursor::Cursor;
use crate::i18n::{TextKey, UiLanguage};
use crate::markdown::{self, BlockType, LineDecoration};
use crate::theme::{EditorThemeMode, Theme, ThemeKind};

// ── Layout constants ────────────────────────────────────────────────
// NOTE: Numeric layout/style constants are now in style.rs (Styles struct).
// Only non-style constants remain here.

// ── Cursor blink constants ──────────────────────────────────────────
// NOTE: Cursor timing is now in style.rs (CursorStyles).

// ── Editor element constants ────────────────────────────────────────
// NOTE: Element layout constants are now in style.rs.

// ── UI constants ────────────────────────────────────────────────────
// NOTE: UI dimension constants are now in style.rs.

pub struct EditorView {
    pub buffer: Buffer,
    pub cursor: Cursor,
    pub(crate) extra_cursors: Vec<Cursor>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) embedded_editor: bool,
    /// Layout-accurate content height recorded during element prepaint, used
    /// by embedded containers so their measured height never
    /// oscillates between estimated and shaped layouts while typing.
    pub(crate) embedded_content_height: Cell<f32>,
    /// Read-only embedded editors follow the newest content
    /// while the view rests at the bottom; scrolling up detaches, scrolling
    /// back to the bottom re-attaches.
    pub(crate) embedded_stick_to_bottom: bool,
    pub(crate) embedded_read_only: bool,
    pub(crate) theme_kind: ThemeKind,
    pub(crate) editor_theme_mode: EditorThemeMode,
    pub(crate) theme: Theme,
    pub(crate) styles: crate::style::Styles,
    pub(crate) decorations: Vec<LineDecoration>,
    pub(crate) lazy_markdown_decorations: Option<LazyMarkdownDecorations>,
    pub(crate) source_syntax_context: RefCell<input_ime::SourceContextCache>,
    pub(crate) markdown_outline_index: RefCell<Option<MarkdownOutlineIndex>>,
    pub(crate) markdown_outline_build_task: Option<(usize, Task<()>)>,
    pub(crate) markdown_outline_epoch: usize,
    pub(crate) large_document_frame_bench: Option<LargeDocumentFrameBench>,
    pub(crate) scroll_offset: f32,
    pub(crate) is_selecting: bool,
    pub(crate) vertical_move_goal_x: Option<f32>,
    pub(crate) last_scroll_cursor_visual_x: Option<f32>,
    pub(crate) wrap_boundary_affinity: Option<WrapBoundaryAffinity>,
    pub(crate) line_display_info: LineDisplayCache,
    pub(crate) visible_line_geometry: Vec<(usize, f32, f32)>,
    pub(crate) visible_geometry_viewport: Option<(Point<Pixels>, f32)>,
    pub(crate) painted_ime_caret: Option<input_entity::PaintedImeCaret>,
    pub(crate) occurrence_reveal: Option<search::OccurrenceReveal>,
    pending_line_display_transfer: Option<PendingLineDisplayTransfer>,
    pub(crate) pending_code_fence: Option<(usize, String)>,
    line_display_trim_update_counter: Cell<usize>,
    line_geometry_cache_dirty: Cell<bool>,
    line_geometry_cache: RefCell<LineGeometryCacheState>,
    indent_guide_step_cache_dirty: Cell<bool>,
    indent_guide_step_cache: Cell<usize>,
    pub(crate) layout_dirty: bool,
    pub(crate) pending_scroll_to_cursor: bool,
    pub(crate) pending_center_cursor_in_view: bool,
    pub(crate) pending_center_cursor_in_view_immediately: bool,
    /// Frames left to re-affirm a centered cursor while geometry settles.
    pub(crate) center_cursor_confirm_frames: u8,
    /// Last text removed by KillToLineEnd (ctrl-k); pasted back by Yank.
    pub(crate) kill_ring: Option<String>,
    pub(crate) pending_preview_reveal: Option<PendingPreviewReveal>,
    pub(crate) fold_scroll_guard: Option<f32>,
    pub(crate) pending_typing_scroll_guard: Option<PendingTypingScrollGuard>,
    pub(crate) pending_click_anchor: Option<ClickScrollAnchor>,
    pub(crate) document_mode_scroll_anchor: Option<DocumentModeScrollAnchor>,
    pub(crate) pending_history_transaction: Option<PendingHistoryTransaction>,
    pub(crate) last_viewport_height: f32,
    pub(crate) last_viewport_width: f32,
    // Cursor blink state
    pub(crate) blink_epoch: usize,
    // IME preedit state
    pub(crate) marked_range: Option<Range<usize>>,
    pub(crate) extra_marked_ranges: Vec<Range<usize>>,
    pub(crate) ime_composition_snapshot: Option<EditorSnapshot>,
    pub(crate) fold_ime_cancellation: input_entity::FoldImeCancellation,
    pub(crate) checkbox_areas: Vec<(gpui::Bounds<Pixels>, usize)>,

    pub(crate) hovering_checkbox: bool,
    pub(crate) hovering_checkbox_line: Option<usize>,
    pub(crate) hovering_checkbox_bounds: Option<Bounds<Pixels>>,
    pub(crate) image_click_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) active_image_bounds: Option<gpui::Bounds<Pixels>>,
    pub(crate) image_preview_zoom_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) image_preview_fit_width_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) preview_overlay_action_areas: Vec<(gpui::Bounds<Pixels>, PreviewAction)>,
    pub(crate) hovering_image_preview_line: Option<usize>,
    pub(crate) hovering_preview_overlay_action: Option<PreviewAction>,
    pub(crate) code_block_hover_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) code_block_copy_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) code_block_display_action_areas:
        Vec<(gpui::Bounds<Pixels>, usize, CodeBlockDisplayAction)>,
    pub(crate) hovering_code_block_start: Option<usize>,
    pub(crate) hovering_code_block_copy_start: Option<usize>,
    pub(crate) hovering_code_block_display_action: Option<(usize, CodeBlockDisplayAction)>,
    pub(crate) code_block_horizontal_scrollbars: Vec<CodeBlockHorizontalScrollbarGeometry>,
    pub(crate) code_block_horizontal_scrollbar_hovered: Option<usize>,
    pub(crate) code_block_horizontal_scrollbar_visible_line: Option<usize>,
    pub(crate) code_block_horizontal_scrollbar_opacity: f32,
    pub(crate) code_block_horizontal_scrollbar_opacity_target: f32,
    pub(crate) code_block_horizontal_scrollbar_opacity_epoch: usize,
    pub(crate) code_block_horizontal_scrollbar_opacity_task: Option<Task<()>>,
    pub(crate) code_block_horizontal_scrollbar_thickness: f32,
    pub(crate) code_block_horizontal_scrollbar_thickness_target: f32,
    pub(crate) code_block_horizontal_scrollbar_thickness_epoch: usize,
    pub(crate) code_block_horizontal_scrollbar_thickness_task: Option<Task<()>>,
    pub(crate) code_block_horizontal_scrollbar_drag: Option<CodeBlockHorizontalScrollbarDragState>,
    pub(crate) pending_code_block_horizontal_scrollbar_drag_position: Option<Point<Pixels>>,
    pub(crate) code_block_horizontal_scrollbar_drag_task: Option<Task<()>>,
    pub(crate) copied_code_block_start: Option<usize>,
    pub(crate) code_block_copy_feedback_epoch: usize,
    pub(super) copied_export: Option<export::CopiedExport>,
    export_copy_feedback_epoch: usize,
    /// Painted table cell areas: (bounds, table_start_line). Clicking one
    /// activates the table's source overlay for editing.
    pub(crate) table_click_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) table_source: Option<table_source::TableSource>,
    pub(crate) image_cache: HashMap<String, Option<Arc<RenderImage>>>,
    pub(crate) retired_images: Vec<Arc<RenderImage>>,
    pub(crate) sidebar_root: PathBuf,
    pub(crate) expanded_dirs: HashSet<PathBuf>,
    /// All selected sidebar paths.
    pub(crate) selected_sidebar_paths: HashSet<PathBuf>,
    pub(crate) current_file_path: Option<PathBuf>,
    pub(crate) sidebar_error: Option<sidebar_tree::SidebarFsError>,
    pub(crate) tabs: Vec<OpenTab>,
    pub(crate) tab_layout_cache: HashMap<String, (LineDisplayCache, f32)>,
    pub(crate) active_tab_id: Option<String>,
    pub(crate) active_tab_index_cache: Cell<Option<usize>>,
    pub(crate) active_file_kind_cache: Option<FileKind>,
    pub(crate) next_tab_id: usize,
    pub(crate) preview_open_epoch: usize,
    // ── Single pane ─────────────────────────────────────────────────
    // Split panes were removed: one pane owns the root document fields.
    // `focused_pane_id` is retained (always the sole pane) because async
    // identity checks key on it across the editor.
    pub(crate) focused_pane_id: PaneId,
    /// Screen bounds of the pane's editor content area from the last paint.
    pub(crate) pane_bounds: HashMap<PaneId, Bounds<Pixels>>,
    pub(crate) pane_editor_content_views: HashMap<PaneId, gpui::Entity<caret::EditorContentView>>,
    pub(crate) pane_caret_overlay_views: HashMap<PaneId, gpui::Entity<caret::CaretOverlayView>>,
    pub(crate) last_editor_left: f32,
    pub(crate) last_editor_width: f32,
    pub(crate) last_content_left: f32,
    pub(crate) last_text_width: f32,
    pub(crate) last_window_scale_factor: f32,
    pub(crate) content_origin: Point<Pixels>,
    pub(crate) last_stable_input_bounds: Option<Bounds<Pixels>>,
    pub(crate) pending_input_bounds: Option<Bounds<Pixels>>,
    pub(crate) preview_overlay: Option<PreviewOverlayState>,
    pub(crate) preview_overlay_press: Option<preview_overlay::PreviewOverlayPress>,
    pub(crate) preview_overlay_bounds: Option<Bounds<Pixels>>,
    pub(crate) preview_overlay_image_bounds: Option<Bounds<Pixels>>,
    pub(crate) last_mouse_down_target: Option<(Point<Pixels>, usize)>,
    pub(crate) selection_drag_has_moved: bool,
    pub(crate) context_menu: Option<ContextMenu>,
    pub(crate) suppress_next_editor_mouse_up: bool,
    pub(crate) context_submenu: Option<ContextMenuKind>,
    pub(crate) context_submenu_aim: Option<ContextSubmenuAim>,
    pub(crate) context_submenu_hovered: bool,
    pub(crate) format_context_menu_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) format_heading_trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) format_more_trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) selection_toolbar_menu_hover: menus::SelectionToolbarMenuHover,
    pub(crate) line_format_toolbar_geometries: Vec<selection_toolbar::LineFormatToolbarGeometry>,
    pub(crate) line_drag: Option<line_drag::LineDrag>,
    pub(crate) line_drag_scroll_task: Option<Task<()>>,
    pub(crate) line_drop_flash: Option<line_drag::LineDropFlash>,
    pub(crate) line_drop_flash_task: Option<Task<()>>,
    pub(crate) format_line_areas: Vec<(Bounds<Pixels>, usize)>,
    pub(crate) format_trigger_areas: Vec<(Bounds<Pixels>, usize)>,
    pub(crate) hovering_format_line: Option<usize>,
    pub(crate) hovering_format_trigger_line: Option<usize>,
    pub(crate) format_trigger_line: Option<usize>,
    pub(crate) line_format_toolbar_line: Option<usize>,
    pub(crate) line_format_toolbar_bounds: Option<Bounds<Pixels>>,
    pub(crate) line_format_toolbar_hovered: bool,
    pub(crate) line_format_toolbar_opacity: f32,
    pub(crate) line_format_toolbar_opacity_target: f32,
    pub(crate) line_format_toolbar_animation_epoch: usize,
    pub(crate) line_format_toolbar_animation_task: Option<Task<()>>,
    pub(crate) format_trigger_opacity: f32,
    pub(crate) format_trigger_opacity_target: f32,
    pub(crate) format_trigger_animation_epoch: usize,
    pub(crate) format_trigger_animation_task: Option<Task<()>>,
    pub(crate) export_trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) context_menu_opacity: f32,
    pub(crate) context_menu_opacity_target: f32,
    pub(crate) context_menu_opacity_epoch: usize,
    pub(crate) context_menu_opacity_task: Option<Task<()>>,
    pub(crate) sidebar_edit: Option<SidebarEditMode>,
    pub(crate) sidebar_edit_blur_sub: Option<gpui::Subscription>,
    pub(crate) file_clipboard: Option<FileClipboard>,
    pub(crate) resource_clipboard: Option<ResourceClipboard>,
    pub(crate) multi_cursor_clipboard: Option<MultiCursorClipboard>,
    pub(crate) ui_scale: f32,
    #[cfg(target_os = "macos")]
    pub(crate) traffic_light_ui_scale: Option<f32>,
    #[cfg(not(target_os = "macos"))]
    pub(crate) window_is_maximized: bool,
    #[cfg(target_os = "linux")]
    pub(crate) client_side_window_decorations: bool,
    pub(crate) folded_sections: HashSet<usize>,
    pub(crate) folded_section_ends: HashMap<usize, usize>,
    pub(crate) folded_image_previews: HashSet<usize>,
    pub(crate) fit_width_image_previews: HashSet<usize>,
    pub(crate) gutter_fold_areas: Vec<(gpui::Bounds<Pixels>, usize, bool)>,
    pub(crate) code_block_fold_hover_areas: Vec<gpui::Bounds<Pixels>>,
    pub(crate) line_diff: line_diff::TextLineDiff,
    pub(crate) line_diff_comparison: Option<line_diff::LineDiffComparison>,
    pub(crate) line_diff_selection: Option<line_diff::LineDiffSelection>,
    pub(crate) line_diff_reveal_started: Option<std::time::Instant>,
    pub(crate) line_diff_reveal_progress: f32,
    pub(crate) line_diff_reveal_from: f32,
    pub(crate) line_diff_reveal_target: f32,
    pub(crate) line_diff_selection_dragging: bool,
    pub(crate) line_diff_selection_layouts: Vec<element::LineDiffSelectionLayout>,
    pub(crate) line_diff_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) line_diff_restore_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) line_diff_hovered_hunk: Option<usize>,
    pub(crate) line_diff_preview_visual_rows: std::cell::RefCell<HashMap<usize, usize>>,
    pub(crate) line_diff_preview_data:
        std::cell::RefCell<HashMap<usize, Vec<line_diff::LineDiffPreviewLine>>>,
    pub(crate) line_diff_tab_id: Option<String>,
    pub(crate) line_diff_dirty: bool,
    pub(crate) image_edit_areas: Vec<(gpui::Bounds<Pixels>, usize)>,
    pub(crate) hovering_image_edit_line: Option<usize>,
    pub(crate) hovering_fold_line: Option<usize>,
    pub(crate) hovering_gutter_fold_area: bool,
    pub(crate) gutter_fold_reveal: f32,
    pub(crate) gutter_fold_reveal_target: f32,
    pub(crate) gutter_fold_reveal_epoch: usize,
    pub(crate) gutter_fold_reveal_task: Option<Task<()>>,
    pub(crate) image_drag_state: Option<ImageDragState>,
    pub(crate) command_held: bool,
    pub(crate) hovered_editor_position: Option<Point<Pixels>>,
    pub(crate) editor_scrollbar_hovered: bool,
    pub(crate) editor_scrollbar_revealed: bool,
    pub(crate) editor_scrollbar_opacity: f32,
    pub(crate) editor_scrollbar_opacity_target: f32,
    pub(crate) editor_scrollbar_opacity_epoch: usize,
    pub(crate) editor_scrollbar_opacity_task: Option<Task<()>>,
    pub(crate) editor_scrollbar_width: f32,
    pub(crate) editor_scrollbar_width_target: f32,
    pub(crate) editor_scrollbar_width_epoch: usize,
    pub(crate) editor_scrollbar_width_task: Option<Task<()>>,
    pub(crate) editor_scrollbar_idle_epoch: usize,
    pub(crate) editor_scrollbar_idle_task: Option<Task<()>>,
    pub(crate) editor_scrollbar_drag: Option<EditorScrollbarDragState>,
    pub(crate) pending_editor_scrollbar_drag_position: Option<Point<Pixels>>,
    pub(crate) editor_scrollbar_drag_task: Option<Task<()>>,
    pub(crate) panel_scrollbars: HashMap<PanelScrollbarKind, PanelScrollbarState>,
    pub(crate) sidebar_custom_width: Option<f32>,
    /// Time of the last grouped typing checkpoint, used to coalesce rapid
    /// single-character edits into a single undo step (time-interval grouping).
    pub(crate) last_typing_checkpoint_time: Option<Instant>,
    /// Predicted cursor offset after the last grouped typing checkpoint. A new
    /// edit is only coalesced if it continues contiguously from this offset.
    pub(crate) last_typing_checkpoint_offset: Option<usize>,
    pub(crate) sidebar_resizing: bool,
    pub(crate) sidebar_display_width: f32,
    pub(crate) sidebar_layout_width: f32,
    pub(crate) sidebar_width_target: f32,
    pub(crate) sidebar_width_epoch: usize,
    pub(crate) sidebar_width_task: Option<Task<()>>,
    pub(crate) heading_submenu_open: bool,
    pub(crate) slash_menu_start: Option<usize>,
    pub(crate) slash_menu_anchor: Option<SlashMenuAnchor>,
    pub(crate) slash_filter: String,
    pub(crate) wiki_link_start: Option<usize>,
    pub(crate) wiki_link_query: String,
    pub(crate) wiki_link_recent_results: Vec<WorkspaceFileCandidate>,
    pub(crate) wiki_link_search_results: Vec<QuickOpenResult>,
    pub(crate) wiki_link_recent_task: Option<Task<()>>,
    pub(crate) wiki_link_search_task: Option<Task<()>>,
    pub(crate) menu_selected_index: usize,
    pub(crate) sidebar_visible: bool,
    pub(crate) editor_left_aligned: bool,
    pub(crate) reading_mode: bool,
    pub(crate) source_mode: bool,
    pub(crate) source_word_wrap: bool,
    pub(crate) indent_settings: IndentSettings,
    pub(crate) tab_drag_candidate_id: Option<String>,
    pub(crate) tab_drag_press_position: Option<gpui::Point<gpui::Pixels>>,
    pub(crate) tab_dragging_id: Option<String>,
    pub(crate) recently_closed_tabs: Vec<OpenTab>,
    pub(crate) tab_navigation_history: Vec<TabNavigationTarget>,
    pub(crate) tab_navigation_index: usize,
    pub(crate) tab_navigation_suspended: bool,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) notifications: Vec<notifications::Notification>,
    pub(crate) next_notification_id: usize,
    pub(crate) session_restore: session_store::SessionRestoreState,
    pub(crate) pending_close_tab_ids: Vec<String>,
    pub(crate) close_tab_return_to: Option<String>,
    /// Last selected sidebar path, which owns focus.
    pub(crate) focused_sidebar_path: Option<PathBuf>,
    pub(crate) suppress_next_sidebar_sync_path: Option<PathBuf>,
    /// Anchor for a contiguous Shift selection.
    pub(crate) sidebar_selection_anchor: Option<PathBuf>,
    pub(crate) sidebar_sort_mode: SidebarSortMode,
    pub(crate) file_list_display_mode: FileListDisplayMode,
    pub(crate) sidebar_starred_collapsed: bool,
    pub(crate) sidebar_starred_scroll_handle: ScrollHandle,
    pub(crate) focused_starred_path: Option<PathBuf>,
    /// Keyboard focus on the notes-folder header row (the one folder root).
    pub(crate) focused_workspace_root: Option<PathBuf>,
    /// Drag-hover target directory, used only for highlighting.
    pub(crate) sidebar_drag_hover_target: Option<PathBuf>,
    /// Drag-hover directory awaiting delayed expansion.
    pub(crate) sidebar_drag_expand_hover_dir: Option<PathBuf>,
    /// Child hit position for the current drag move; prevents the tree from clearing hover in the same frame.
    pub(crate) sidebar_drag_child_hover_position: Option<(f32, f32)>,
    /// Autoscroll task for dragging near the visible sidebar edge.
    pub(crate) sidebar_drag_scroll_task: Option<Task<()>>,
    pub(crate) selection_drag_scroll_task: Option<Task<()>>,
    pub(crate) selection_drag_position: Option<Point<Pixels>>,
    pub(crate) suppress_fold_for_empty_selection_drag: bool,
    /// Delayed drag-hover expansion task.
    pub(crate) sidebar_drag_expand_task: Option<Task<()>>,
    /// Directories automatically expanded on drag hover and eligible to collapse afterward.
    pub(crate) sidebar_drag_auto_expanded_dirs: HashSet<PathBuf>,
    /// Shared so the render path can take a handle per frame instead of deep
    /// copying every entry (and its `PathBuf`) on each repaint.
    pub(crate) sidebar_items_cache: Rc<Vec<SidebarItem>>,
    sidebar_filter: sidebar_filter::SidebarFilter,
    sidebar_motion_view: Option<gpui::Entity<sidebar_motion::SidebarMotionView>>,
    sidebar_tree_motion: Option<sidebar_motion::TreeMotion>,
    sidebar_starred_motion: Option<sidebar_motion::StarredMotion>,
    sidebar_guide_cache: Option<(Rc<Vec<SidebarItem>>, Rc<Vec<HashSet<usize>>>)>,
    pub(crate) sidebar_items_dirty: bool,
    pub(crate) sidebar_directory_children:
        HashMap<PathBuf, Vec<sidebar_tree::SidebarDirectoryChild>>,
    pub(crate) sidebar_directory_loading: HashSet<PathBuf>,
    pub(crate) sidebar_directory_epoch: usize,
    pub(crate) sidebar_directory_refresh_pending: bool,
    /// Markdown file count directly inside each directory, shown as a badge
    /// next to FileTree directory rows while the FileList pane is open.
    pub(crate) sidebar_dir_file_counts: HashMap<PathBuf, usize>,
    pub(crate) sidebar_dir_file_counts_loading: HashSet<PathBuf>,
    pub(crate) sidebar_dir_file_counts_dirty: HashSet<PathBuf>,
    pub(crate) sidebar_scroll_handle: ScrollHandle,
    pub(crate) pending_sidebar_scroll_top: Rc<Cell<Option<f32>>>,
    pub(crate) pending_sidebar_scroll_anchor: Option<PendingSidebarScrollAnchor>,
    pub(crate) pending_sidebar_reveal_path: Option<PathBuf>,
    pub(crate) tab_bar_scroll_handle: ScrollHandle,
    /// FileList pane (right of the file tree): current directory and cached items.
    pub(crate) file_list_dir: PathBuf,
    pub(crate) file_list_items: Vec<FileListItem>,
    pub(crate) file_list_dirty: bool,
    pub(crate) file_list_loaded_dir: Option<PathBuf>,
    pub(crate) file_list_epoch: usize,
    pub(crate) file_list_task: Option<Task<()>>,
    pub(crate) file_list_detail_task: Option<Task<()>>,
    pub(crate) file_list_images: HashMap<file_list::FileListImageKey, Option<Arc<RenderImage>>>,
    pub(crate) file_list_link_index: Arc<std::sync::Mutex<Option<attachments::WorkspaceLinkIndex>>>,
    pub(crate) file_list_scroll_handle: ScrollHandle,
    pub(crate) pending_file_list_scroll_top: Rc<Cell<Option<f32>>>,
    pub(crate) file_list_custom_width: Option<f32>,
    pub(crate) file_list_visible: bool,
    pub(crate) file_list_display_width: f32,
    pub(crate) file_list_layout_width: f32,
    pub(crate) file_list_width_target: f32,
    pub(crate) file_list_width_epoch: usize,
    pub(crate) file_list_width_task: Option<Task<()>>,
    pub(crate) file_list_resizing: bool,
    pub(crate) file_list_resize_grab_offset_x: f32,
    /// A markdown file whose FileList item should be scrolled into view once
    /// the current directory's items finish loading (tab/FileTree linkage).
    pub(crate) file_list_pending_reveal_path: Option<PathBuf>,
    /// When set, the pending FileList reveal centers the row instead of only
    /// bringing it minimally into view ("reveal in tree" navigation).
    pub(crate) file_list_pending_reveal_centered: bool,
    /// True while the active `sidebar_edit` (create/rename input) should render
    /// inside the FileList pane instead of the file tree.
    pub(crate) sidebar_edit_in_file_list: bool,
    /// True when the currently open sidebar context menu was opened from a
    /// FileList item (used to route the follow-up rename/create input row).
    pub(crate) file_list_menu_origin: bool,
    pub(crate) _watcher_task: Option<Task<()>>,
    pub(crate) temp_save_tasks: HashMap<String, Task<()>>,
    pub(crate) temp_save_epochs: HashMap<String, usize>,
    pub(crate) auto_save_tasks: HashMap<String, Task<()>>,
    pub(crate) auto_save_epochs: HashMap<String, usize>,
    pub(crate) outline_rail_visible: bool,
    pub(crate) outline_rail_hovered: bool,
    pub(crate) outline_rail_clicked_active_line: Option<usize>,
    pub(crate) outline_rail_collapsed_heading_lines: HashSet<usize>,
    outline_tab_states: HashMap<String, outline::OutlineTabState>,
    pub(crate) outline_headings_cache: RefCell<Vec<outline::OutlineHeading>>,
    pub(crate) outline_headings_cache_dirty: Cell<bool>,
    pub(crate) outline_panel_layout_epoch: usize,
    pub(crate) outline_panel_layout_cache: RefCell<outline::OutlinePanelLayoutCache>,
    outline_fold_motion: RefCell<Option<outline::OutlineFoldMotion>>,
    pub(crate) outline_rail_previous_active_line: Cell<Option<usize>>,
    pub(crate) outline_rail_last_active_line: Cell<Option<usize>>,
    pub(crate) outline_rail_active_since: Cell<Option<Instant>>,
    pub(crate) outline_rail_hover_from: Cell<f32>,
    pub(crate) outline_rail_hover_target: Cell<f32>,
    pub(crate) outline_rail_hover_since: Cell<Option<Instant>>,
    /// Width (px, from the right viewport edge) occupied by the outline rail's
    /// interactive zone this frame, so toolbar-hover logic can treat hovering it
    /// as keep-visible. 0 when the rail is not shown.
    pub(crate) outline_rail_zone_from_right: Cell<f32>,
    pub(crate) info_panel_scroll_handle: ScrollHandle,
    pub(crate) info_panel_export_height: Rc<Cell<Option<f32>>>,
    pub(crate) outline_panel_scroll_handle: ScrollHandle,
    pub(crate) info_panel_cache_tab_id: Option<String>,
    pub(crate) info_panel_cache_result: Option<Option<Arc<info_panel::InfoPanelData>>>,
    pub(crate) info_panel_refresh_epoch: usize,
    pub(crate) info_panel_refresh_task: Option<Task<()>>,
    pub(crate) utility_panel: Option<RightUtilityPanel>,
    pub(crate) displayed_utility_panel: Option<RightUtilityPanel>,
    pub(crate) info_panel_custom_width: Option<f32>,
    pub(crate) outline_panel_custom_width: Option<f32>,
    pub(crate) utility_panel_resizing: bool,
    pub(crate) utility_panel_display_width: f32,
    pub(crate) utility_panel_layout_width: f32,
    pub(crate) utility_panel_width_target: f32,
    pub(crate) utility_panel_width_epoch: usize,
    pub(crate) utility_panel_width_task: Option<Task<()>>,
    pub(crate) scroll_anim_epoch: usize,
    pub(crate) outline_navigation_epoch: Option<usize>,
    pub(crate) toolbar_hidden_by_scroll: bool,
    pub(crate) toolbar_corner_hovered: bool,
    pub(crate) toolbar_opacity: f32,
    pub(crate) toolbar_opacity_target: f32,
    pub(crate) toolbar_opacity_epoch: usize,
    pub(crate) toolbar_opacity_task: Option<Task<()>>,
    pub(crate) toolbar_hide_task: Option<Task<()>>,
    pub(crate) toolbar_corner_hide_task: Option<Task<()>>,
    pub(crate) last_window_width: f32,
    pub(crate) last_window_height: f32,

    // ── Buffer search state ─────────────────────────────────────────
    pub(crate) search_visible: bool,
    pub(crate) search_query: String,
    pub(crate) search_replace: String,
    pub(crate) search_replace_visible: bool,
    pub(crate) search_case_sensitive: bool,
    pub(crate) search_whole_word: bool,
    pub(crate) search_use_regex: bool,
    pub(crate) search_matches: Vec<std::ops::Range<usize>>,
    pub(crate) search_current_index: Option<usize>,
    /// False while a large buffer is still being scanned in slices, which is
    /// what makes the match counter climb instead of blocking on the full scan.
    pub(crate) search_scan_complete: bool,
    pub(crate) search_scan_epoch: u64,
    pub(crate) search_scan_buffer_len: usize,
    pub(crate) search_scan_task: Option<Task<()>>,
    pub(crate) search_query_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) search_replace_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) pending_editor_focus: bool,

    // ── Global workspace search state ───────────────────────────────
    pub(crate) workspace_search_visible: bool,
    workspace_search_disclosure: RefCell<Option<workspace_search::SearchDisclosure>>,
    workspace_search_display_width: f32,
    workspace_search_layout_width: f32,
    workspace_search_width_target: f32,
    workspace_search_width_epoch: usize,
    workspace_search_width_task: Option<Task<()>>,
    pub(crate) workspace_search_query: String,
    pub(crate) workspace_search_case_sensitive: bool,
    pub(crate) workspace_search_whole_word: bool,
    pub(crate) workspace_search_use_regex: bool,
    /// Path regexes narrowing which files the content search visits.
    pub(crate) workspace_search_filters_visible: bool,
    pub(crate) workspace_search_include: String,
    pub(crate) workspace_search_exclude: String,
    pub(crate) workspace_search_include_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) workspace_search_exclude_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) workspace_search_filter_error: bool,
    /// Result files fold their match rows when `collapse_all` differs from
    /// their membership in `collapse_toggled`.
    pub(crate) workspace_search_collapse_all: bool,
    pub(crate) workspace_search_collapse_toggled: HashSet<PathBuf>,
    pub(crate) workspace_search_results: Vec<WorkspaceSearchResult>,
    pub(crate) workspace_search_staging_results: Vec<WorkspaceSearchResult>,
    pub(crate) workspace_search_selected_match: Option<usize>,
    pub(crate) workspace_search_pending_navigation: Option<(usize, PathBuf, WorkspaceSearchMatch)>,
    pub(crate) workspace_search_highlight_path: Option<PathBuf>,
    pub(crate) workspace_search_highlight_ranges: Vec<std::ops::Range<usize>>,
    pub(crate) workspace_search_highlight_current_index: Option<usize>,
    pub(crate) outline_flash_highlight_path: Option<PathBuf>,
    pub(crate) outline_flash_highlight_ranges: Vec<std::ops::Range<usize>>,
    pub(crate) outline_flash_highlight_current_index: Option<usize>,
    pub(crate) outline_flash_epoch: usize,
    pub(crate) workspace_search_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) workspace_search_focus_sub: Option<gpui::Subscription>,
    pub(crate) workspace_search_blur_sub: Option<gpui::Subscription>,
    pub(crate) workspace_search_input_focused: bool,
    pub(crate) workspace_search_task: Option<Task<()>>,
    pub(crate) workspace_search_epoch: usize,
    pub(crate) workspace_search_pending_paths: Vec<PathBuf>,
    pub(crate) workspace_search_has_more: bool,
    pub(crate) workspace_search_scroll_handle: ScrollHandle,
    pub(crate) workspace_search_render_limit: usize,
    pub(crate) workspace_search_resizing: bool,
    // ── Quick open state ───────────────────────────────────────────
    pub(crate) quick_open_visible: bool,
    pub(crate) quick_open_query: String,
    pub(crate) quick_open_results: Vec<QuickOpenResult>,
    pub(crate) quick_open_selected_index: usize,
    pub(crate) quick_open_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) quick_open_task: Option<Task<()>>,
    pub(crate) quick_open_epoch: usize,
    pub(crate) quick_open_index_root: Option<PathBuf>,
    pub(crate) quick_open_file_index: Vec<PathBuf>,
    pub(crate) quick_open_scroll_handle: ScrollHandle,
    pub(crate) quick_open_render_limit: usize,
    pub(crate) command_palette_visible: bool,
    pub(crate) command_palette_query: String,
    pub(crate) command_palette_selected_index: usize,
    pub(crate) command_palette_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) command_palette_scroll_handle: ScrollHandle,
    pub(crate) command_palette_pending: Option<shortcut::CommandId>,
    command_origin: Option<commands::CommandOrigin>,
    command_focus_is_text_input: bool,
    #[cfg(target_os = "linux")]
    application_menu: Option<gpui::Entity<crate::ui::app_menu::AppMenu>>,
    #[cfg(target_os = "linux")]
    application_menu_alt_pending: bool,
    #[cfg(target_os = "linux")]
    application_menu_alt_down: bool,
    #[cfg(target_os = "linux")]
    clear_menu_origin_after_dispatch: bool,
    pending_command_focus_restore: bool,

    pub(crate) indentation_picker_visible: bool,
    pub(crate) indentation_picker_anchor: Option<Bounds<Pixels>>,
    pub(crate) status_bar_indent_button_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) indentation_picker_query: String,
    pub(crate) indentation_picker_items: Vec<indentation_picker::IndentationPickerItem>,
    pub(crate) indentation_picker_selected_index: usize,
    pub(crate) indentation_picker_scroll_handle: ScrollHandle,
    pub(crate) indentation_picker_editor: Option<gpui::Entity<crate::text_input::TextInput>>,

    pub(crate) code_block_display_overrides:
        HashMap<String, HashMap<usize, CodeBlockDisplayOverride>>,
    pub(crate) non_markdown_horizontal_scroll_states: HashMap<String, EditorHorizontalScrollState>,

    // Settings panel state
    pub(crate) settings_scroll_handle: ScrollHandle,
    pending_settings_section: Rc<Cell<Option<settings_panel::SettingsSection>>>,
    pub(crate) settings_theme_dark_mode: bool,
    pub(crate) settings_font_picker: Option<settings_panel::FontPickerState>,
    pub(crate) settings_font_picker_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_font_size_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_ui_font_size_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_line_height_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_letter_spacing_editor: Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_editor_content_width_editor:
        Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_stepper_blur_subscriptions: Vec<gpui::Subscription>,
    pub(crate) settings_attachment_folder_editor:
        Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_daily_notes_folder_editor:
        Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_daily_notes_template_editor:
        Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) settings_daily_notes_date_format_editor:
        Option<gpui::Entity<crate::text_input::TextInput>>,
    pub(crate) font_picker_trigger_position: Option<gpui::Point<gpui::Pixels>>,
    pub(crate) font_picker_button_bounds: std::collections::HashMap<
        (crate::editor::settings_panel::FontRole, usize),
        std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    >,
    pub(crate) cached_font_names: Option<Vec<String>>,
    /// Last observed OS appearance, used to drive `ThemeMode::Auto`.
    pub(crate) system_appearance: Option<gpui::WindowAppearance>,
    pub(crate) window_is_fullscreen: bool,
    #[cfg(any(windows, test))]
    pub(super) last_native_window_title: Option<String>,
    pub(crate) ui_language: UiLanguage,
    pub(crate) app_settings: AppSettings,
    motion_overlays: motion::OverlayViews,
    panel_views: motion::PanelViews,
    presentation_window: Option<gpui::AnyWindowHandle>,
    theme_color_transition_pending: bool,
    system_reduced_motion: Option<bool>,
    motion_window_active: bool,
    system_motion_task: Option<Task<()>>,
    pub(crate) runtime_profiler: Option<profiler::RuntimeProfiler>,
    pub(crate) runtime_profile_mouse_move_events: u64,
    pub(crate) runtime_profile_render_frames: u64,
}

/// The sole pane's identity. Split panes were removed; the id is kept as
/// the async-identity token threaded through document/image requests.
pub(crate) type PaneId = usize;

impl EditorView {
    pub(crate) fn pane_ids(&self) -> Vec<PaneId> {
        vec![self.focused_pane_id]
    }

    pub(crate) fn current_pane_id(&self) -> PaneId {
        self.focused_pane_id
    }

    /// Runs `f` against the root fields. Single-pane: no state swapping.
    pub(crate) fn with_pane<R>(&mut self, _pane_id: PaneId, f: impl FnOnce(&mut Self) -> R) -> R {
        f(self)
    }

    pub(crate) fn begin_pane_swap(&mut self, _pane_id: PaneId) -> bool {
        false
    }

    pub(crate) fn end_pane_swap(&mut self, _pane_id: PaneId) {}

    /// Runs `f` only when `pane_id` is still the (sole) pane.
    pub(crate) fn with_pane_if_alive<R>(
        &mut self,
        pane_id: PaneId,
        f: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        (pane_id == self.focused_pane_id).then(|| f(self))
    }

    pub(crate) fn top_left_pane_id(&self) -> PaneId {
        self.focused_pane_id
    }

    pub(crate) fn top_right_pane_id(&self) -> PaneId {
        self.focused_pane_id
    }

    pub(crate) fn all_tabs(&self) -> impl Iterator<Item = &OpenTab> {
        self.tabs.iter()
    }

    pub(crate) fn all_tabs_mut(&mut self) -> impl Iterator<Item = &mut OpenTab> {
        self.tabs.iter_mut()
    }

    pub(crate) fn pane_id_for_tab(&self, tab_id: &str) -> Option<PaneId> {
        self.tabs
            .iter()
            .any(|tab| tab.id == tab_id)
            .then_some(self.focused_pane_id)
    }
}

impl Drop for EditorView {
    fn drop(&mut self) {
        if !self.embedded_editor {
            self.flush_recovery_files();
            session_store::flush_session_writes();
        }
        let diagnostics = self.runtime_profile_diagnostics();
        if let Some(profiler) = self.runtime_profiler.take()
            && let Err(error) = profiler.stop_with_diagnostics("drop", Some(diagnostics))
        {
            log_error!("Failed to write runtime profile on shutdown: {error:#}");
        }
    }
}

impl EditorView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::new_with_mode(cx, false, false, None, true)
    }

    pub(crate) fn new_without_session(cx: &mut Context<Self>) -> Self {
        Self::new_with_mode(cx, false, false, None, false)
    }

    fn new_with_mode(
        cx: &mut Context<Self>,
        embedded_editor: bool,
        embedded_read_only: bool,
        initial_text: Option<&str>,
        restore_session: bool,
    ) -> Self {
        let sidebar_root = PathBuf::new();
        let expanded_dirs = HashSet::new();
        let sidebar_error = None;
        let app_settings = AppSettings::load();
        let runtime_profiler = if embedded_editor {
            None
        } else {
            match profiler::RuntimeProfiler::start_from_env() {
                Ok(profiler) => profiler,
                Err(error) => {
                    log_error!("Failed to start runtime profiler from environment: {error:#}");
                    None
                }
            }
        };
        if !embedded_editor {
            settings_panel::apply_app_icon_to_dock();
        }
        let ui_language = app_settings.ui_language();
        let mut welcome_tab = builtin_welcome_tab(ui_language);
        welcome_tab.editor_left_aligned = app_settings.default_left_align;
        if let Some(text) = initial_text {
            welcome_tab.set_snapshot_text(text.to_string());
            welcome_tab.snapshot.cursor_offset = text.len();
            welcome_tab.snapshot.cursor_anchor = text.len();
        }
        let welcome_file_kind = welcome_tab.file_kind.clone();
        let buffer = Buffer::from_text(&welcome_tab.snapshot.text);
        // A non-embedded editor immediately restores its session (or opens the
        // launch file) and reparses, so parsing the placeholder document here
        // would be thrown away before the first frame.
        let mut decorations = if embedded_editor {
            markdown::parse_decorations(buffer.text())
        } else {
            Vec::new()
        };
        if embedded_editor {
            fold::decorate_empty_front_matter(&buffer, &mut decorations);
        }
        let theme_kind = app_settings.theme_kind();
        let editor_theme_mode = app_settings.editor_theme_mode_for_appearance(theme_kind.is_dark());
        let theme = crate::theme::apply_editor_theme_mode(
            &theme_kind.build(),
            editor_theme_mode,
            theme_kind.is_dark(),
        );
        let ui_theme = app_settings.ui_theme_for(theme_kind);
        let mut ui_spec = app_settings.ui_style_spec();
        ui_spec.animations_enabled = false;
        let dark_sidebar_theme = app_settings.dark_theme_kind().build();
        let mut styles = crate::style::Styles::from_theme_with_spec_and_sidebar_theme(
            &theme,
            &ui_theme,
            app_settings.sidebar_always_dark,
            &dark_sidebar_theme,
            ui_spec,
        );
        // Keep Markdown headings at their original sizes while rendering body
        // text one point smaller than the configured legacy size.
        styles.editor.editor_font_size_px = app_settings.effective_editor_font_size();
        styles.editor.editor_paragraph_line_height_factor = app_settings.line_height;
        styles.editor.editor_heading_line_height_factor = app_settings.line_height;
        styles.editor.editor_letter_spacing_px = app_settings.letter_spacing;
        styles.editor.editor_max_width_px = app_settings.effective_editor_content_width();
        styles.ui_font_family = crate::platform::fonts::intern_family(&app_settings.ui_font);
        styles.editor.editor_body_latin_font_family =
            crate::platform::fonts::intern_family(&app_settings.body_latin_font);
        styles.editor.editor_body_cjk_font_family =
            crate::platform::fonts::intern_family(&app_settings.body_cjk_font);
        styles.editor.editor_heading_latin_font_family =
            styles.editor.editor_body_latin_font_family;
        styles.editor.editor_heading_cjk_font_family = styles.editor.editor_body_cjk_font_family;
        styles.editor.editor_monospace_font_family =
            crate::platform::fonts::intern_family(&app_settings.code_font);
        if embedded_editor {
            // Panel-embedded editors (agent transcript/composer) use compact
            // chrome: tight padding, full-width wrapping, and a smaller body
            // font tuned for the utility panel.
            styles.editor.editor_font_size_px = 12.0;
            styles.editor.editor_h1_font_size_px = 15.0;
            styles.editor.editor_h2_font_size_px = 14.0;
            styles.editor.editor_h3_font_size_px = 13.0;
            styles.editor.editor_h4_font_size_px = 12.0;
            styles.editor.editor_h5_font_size_px = 12.0;
            styles.editor.editor_h6_font_size_px = 12.0;
            if embedded_read_only {
                styles.editor.editor_padding_left_px = 12.0;
                styles.editor.editor_padding_right_px = 12.0;
                styles.editor.editor_padding_top_px = 10.0;
                styles.editor.editor_padding_bottom_px = 12.0;
            } else {
                // Composer: compact, equal padding on all four sides.
                styles.editor.editor_padding_left_px = 8.0;
                styles.editor.editor_padding_right_px = 8.0;
                styles.editor.editor_padding_top_px = 8.0;
                styles.editor.editor_padding_bottom_px = 8.0;
            }
            styles.editor.editor_max_width_px = 4096.0;
            styles.editor.editor_paragraph_line_height_factor = 1.5;
            styles.editor.editor_heading_line_height_factor = 1.4;
        }
        let init_max_width = styles.editor.editor_max_width_px;
        let init_padding_left = styles.editor.editor_padding_left_px;
        let init_padding_right = styles.editor.editor_padding_right_px;
        let init_scrollbar_opacity = styles.self_drawn.scrollbar.idle_opacity;
        let init_scrollbar_width = styles.self_drawn.scrollbar.width_px;
        let mut this = Self {
            buffer,
            cursor: Cursor::new(),
            extra_cursors: Vec::new(),
            focus_handle: cx.focus_handle(),
            embedded_editor,
            embedded_content_height: Cell::new(0.0),
            embedded_stick_to_bottom: true,
            embedded_read_only,
            theme_kind,
            editor_theme_mode,
            theme,
            styles,
            decorations,
            lazy_markdown_decorations: None,
            source_syntax_context: RefCell::new(input_ime::SourceContextCache::default()),
            markdown_outline_index: RefCell::new(None),
            markdown_outline_build_task: None,
            markdown_outline_epoch: 0,
            large_document_frame_bench: None,
            scroll_offset: 0.0,
            is_selecting: false,
            vertical_move_goal_x: None,
            last_scroll_cursor_visual_x: None,
            wrap_boundary_affinity: None,
            line_display_info: Vec::new(),
            visible_line_geometry: Vec::new(),
            visible_geometry_viewport: None,
            painted_ime_caret: None,
            occurrence_reveal: None,
            pending_line_display_transfer: None,
            pending_code_fence: None,
            line_display_trim_update_counter: Cell::new(0),
            line_geometry_cache_dirty: Cell::new(true),
            line_geometry_cache: RefCell::new(LineGeometryCacheState::default()),
            indent_guide_step_cache_dirty: Cell::new(true),
            indent_guide_step_cache: Cell::new(4),
            layout_dirty: false,
            pending_scroll_to_cursor: false,
            pending_center_cursor_in_view: false,
            pending_center_cursor_in_view_immediately: false,
            center_cursor_confirm_frames: 0,
            kill_ring: None,
            pending_preview_reveal: None,
            fold_scroll_guard: None,
            pending_typing_scroll_guard: None,
            pending_click_anchor: None,
            document_mode_scroll_anchor: None,
            pending_history_transaction: None,
            last_viewport_height: 0.0,
            last_viewport_width: init_max_width,
            blink_epoch: 0,
            marked_range: None,
            extra_marked_ranges: Vec::new(),
            ime_composition_snapshot: None,
            fold_ime_cancellation: input_entity::FoldImeCancellation::default(),
            checkbox_areas: Vec::new(),

            hovering_checkbox: false,
            hovering_checkbox_line: None,
            hovering_checkbox_bounds: None,
            image_click_areas: Vec::new(),
            active_image_bounds: None,
            image_preview_zoom_areas: Vec::new(),
            image_preview_fit_width_areas: Vec::new(),
            preview_overlay_action_areas: Vec::new(),
            hovering_image_preview_line: None,
            hovering_preview_overlay_action: None,
            code_block_hover_areas: Vec::new(),
            code_block_copy_areas: Vec::new(),
            code_block_display_action_areas: Vec::new(),
            hovering_code_block_start: None,
            hovering_code_block_copy_start: None,
            hovering_code_block_display_action: None,
            code_block_horizontal_scrollbars: Vec::new(),
            code_block_horizontal_scrollbar_hovered: None,
            code_block_horizontal_scrollbar_visible_line: None,
            code_block_horizontal_scrollbar_opacity: 0.0,
            code_block_horizontal_scrollbar_opacity_target: 0.0,
            code_block_horizontal_scrollbar_opacity_epoch: 0,
            code_block_horizontal_scrollbar_opacity_task: None,
            code_block_horizontal_scrollbar_thickness: init_scrollbar_width,
            code_block_horizontal_scrollbar_thickness_target: init_scrollbar_width,
            code_block_horizontal_scrollbar_thickness_epoch: 0,
            code_block_horizontal_scrollbar_thickness_task: None,
            code_block_horizontal_scrollbar_drag: None,
            pending_code_block_horizontal_scrollbar_drag_position: None,
            code_block_horizontal_scrollbar_drag_task: None,
            copied_code_block_start: None,
            copied_export: None,
            export_copy_feedback_epoch: 0,
            code_block_copy_feedback_epoch: 0,
            table_click_areas: Vec::new(),
            table_source: None,
            image_cache: HashMap::new(),
            retired_images: Vec::new(),
            sidebar_root: sidebar_root.clone(),
            expanded_dirs,
            selected_sidebar_paths: HashSet::new(),
            current_file_path: None,
            sidebar_error,
            tabs: vec![welcome_tab],
            tab_layout_cache: HashMap::new(),
            active_tab_id: Some(WELCOME_TAB_ID.to_string()),
            active_tab_index_cache: Cell::new(Some(0)),
            active_file_kind_cache: welcome_file_kind,
            next_tab_id: 1,
            preview_open_epoch: 0,
            focused_pane_id: 0,
            pane_bounds: HashMap::new(),
            pane_editor_content_views: HashMap::new(),
            pane_caret_overlay_views: HashMap::new(),
            selection_toolbar_menu_hover: menus::SelectionToolbarMenuHover::default(),
            line_format_toolbar_geometries: Vec::new(),
            line_drag: None,
            line_drag_scroll_task: None,
            line_drop_flash: None,
            line_drop_flash_task: None,
            format_line_areas: Vec::new(),
            format_trigger_areas: Vec::new(),
            hovering_format_line: None,
            hovering_format_trigger_line: None,
            format_trigger_line: None,
            line_format_toolbar_line: None,
            line_format_toolbar_bounds: None,
            line_format_toolbar_hovered: false,
            line_format_toolbar_opacity: 0.0,
            line_format_toolbar_opacity_target: 0.0,
            line_format_toolbar_animation_epoch: 0,
            line_format_toolbar_animation_task: None,
            format_trigger_opacity: 0.0,
            format_trigger_opacity_target: 0.0,
            format_trigger_animation_epoch: 0,
            format_trigger_animation_task: None,

            last_editor_left: 0.0,
            last_editor_width: init_max_width,
            last_content_left: init_padding_left,
            last_text_width: init_max_width - init_padding_left - init_padding_right,
            last_window_scale_factor: 1.0,
            content_origin: Point::default(),
            last_stable_input_bounds: None,
            pending_input_bounds: None,
            preview_overlay: None,
            preview_overlay_press: None,
            preview_overlay_bounds: None,
            preview_overlay_image_bounds: None,
            last_mouse_down_target: None,
            selection_drag_has_moved: false,
            context_menu: None,
            suppress_next_editor_mouse_up: false,
            context_submenu: None,
            context_submenu_aim: None,
            context_submenu_hovered: false,
            format_context_menu_bounds: Rc::new(Cell::new(None)),
            format_heading_trigger_bounds: Rc::new(Cell::new(None)),
            format_more_trigger_bounds: Rc::new(Cell::new(None)),
            export_trigger_bounds: Rc::new(Cell::new(None)),
            context_menu_opacity: 0.0,
            context_menu_opacity_target: 0.0,
            context_menu_opacity_epoch: 0,
            context_menu_opacity_task: None,
            sidebar_edit: None,
            sidebar_edit_blur_sub: None,
            file_clipboard: None,
            resource_clipboard: None,
            multi_cursor_clipboard: None,
            ui_scale: app_settings.ui_scale,
            #[cfg(target_os = "macos")]
            traffic_light_ui_scale: None,
            #[cfg(not(target_os = "macos"))]
            window_is_maximized: false,
            #[cfg(target_os = "linux")]
            client_side_window_decorations: false,
            folded_sections: HashSet::new(),
            folded_section_ends: HashMap::new(),
            folded_image_previews: HashSet::new(),
            fit_width_image_previews: HashSet::new(),
            gutter_fold_areas: Vec::new(),
            code_block_fold_hover_areas: Vec::new(),
            line_diff: line_diff::TextLineDiff::default(),
            line_diff_comparison: None,
            line_diff_selection: None,
            line_diff_reveal_started: None,
            line_diff_reveal_progress: 1.0,
            line_diff_reveal_from: 0.0,
            line_diff_reveal_target: 1.0,
            line_diff_selection_dragging: false,
            line_diff_selection_layouts: Vec::new(),
            line_diff_areas: Vec::new(),
            line_diff_restore_areas: Vec::new(),
            line_diff_hovered_hunk: None,
            line_diff_preview_visual_rows: std::cell::RefCell::new(HashMap::new()),
            line_diff_preview_data: std::cell::RefCell::new(HashMap::new()),
            line_diff_tab_id: None,
            line_diff_dirty: true,
            image_edit_areas: Vec::new(),
            hovering_image_edit_line: None,
            hovering_fold_line: None,
            hovering_gutter_fold_area: false,
            gutter_fold_reveal: 0.0,
            gutter_fold_reveal_target: 0.0,
            gutter_fold_reveal_epoch: 0,
            gutter_fold_reveal_task: None,
            image_drag_state: None,
            command_held: false,
            hovered_editor_position: None,
            editor_scrollbar_hovered: false,
            editor_scrollbar_revealed: false,
            editor_scrollbar_opacity: init_scrollbar_opacity,
            editor_scrollbar_opacity_target: init_scrollbar_opacity,
            editor_scrollbar_opacity_epoch: 0,
            editor_scrollbar_opacity_task: None,
            editor_scrollbar_width: init_scrollbar_width,
            editor_scrollbar_width_target: init_scrollbar_width,
            editor_scrollbar_width_epoch: 0,
            editor_scrollbar_width_task: None,
            editor_scrollbar_idle_epoch: 0,
            editor_scrollbar_idle_task: None,
            editor_scrollbar_drag: None,
            pending_editor_scrollbar_drag_position: None,
            editor_scrollbar_drag_task: None,
            panel_scrollbars: PanelScrollbarKind::ALL
                .into_iter()
                .map(|kind| {
                    (
                        kind,
                        PanelScrollbarState::new(init_scrollbar_opacity, init_scrollbar_width),
                    )
                })
                .collect(),
            sidebar_custom_width: None,
            last_typing_checkpoint_time: None,
            last_typing_checkpoint_offset: None,
            sidebar_resizing: false,
            sidebar_display_width: 0.0,
            sidebar_layout_width: 0.0,
            sidebar_width_target: 0.0,
            sidebar_width_epoch: 0,
            sidebar_width_task: None,
            heading_submenu_open: false,
            menu_selected_index: 0,
            slash_menu_start: None,
            slash_menu_anchor: None,
            slash_filter: String::new(),
            wiki_link_start: None,
            wiki_link_query: String::new(),
            wiki_link_recent_results: Vec::new(),
            wiki_link_search_results: Vec::new(),
            wiki_link_recent_task: None,
            wiki_link_search_task: None,
            sidebar_visible: false,
            editor_left_aligned: app_settings.default_left_align,
            reading_mode: false,
            source_mode: false,
            source_word_wrap: true,
            indent_settings: IndentSettings::default(),
            tab_drag_candidate_id: None,
            tab_drag_press_position: None,
            tab_dragging_id: None,
            recently_closed_tabs: Vec::new(),
            tab_navigation_history: vec![TabNavigationTarget::LiveTab(WELCOME_TAB_ID.to_string())],
            tab_navigation_index: 0,
            tab_navigation_suspended: false,
            dialog: None,
            notifications: Vec::new(),
            next_notification_id: 0,
            session_restore: Default::default(),
            pending_close_tab_ids: Vec::new(),
            close_tab_return_to: None,
            focused_sidebar_path: None,
            suppress_next_sidebar_sync_path: None,
            sidebar_selection_anchor: None,
            sidebar_sort_mode: app_settings.sidebar_sort_mode(),
            file_list_display_mode: app_settings.file_list_display_mode(),
            sidebar_starred_collapsed: false,
            sidebar_starred_scroll_handle: ScrollHandle::new(),
            focused_starred_path: None,
            focused_workspace_root: None,
            sidebar_drag_hover_target: None,
            sidebar_drag_expand_hover_dir: None,
            sidebar_drag_child_hover_position: None,
            sidebar_drag_scroll_task: None,
            selection_drag_scroll_task: None,
            selection_drag_position: None,
            suppress_fold_for_empty_selection_drag: false,
            sidebar_drag_expand_task: None,
            sidebar_drag_auto_expanded_dirs: HashSet::new(),
            sidebar_items_cache: Rc::new(Vec::new()),
            sidebar_filter: sidebar_filter::SidebarFilter::default(),
            sidebar_motion_view: None,
            sidebar_tree_motion: None,
            sidebar_starred_motion: None,
            sidebar_guide_cache: None,
            sidebar_items_dirty: true,
            sidebar_directory_children: HashMap::new(),
            sidebar_directory_loading: HashSet::new(),
            sidebar_dir_file_counts: HashMap::new(),
            sidebar_dir_file_counts_loading: HashSet::new(),
            sidebar_dir_file_counts_dirty: HashSet::new(),
            sidebar_directory_epoch: 0,
            sidebar_directory_refresh_pending: false,
            sidebar_scroll_handle: ScrollHandle::new(),
            pending_sidebar_scroll_top: Rc::new(Cell::new(None)),
            pending_sidebar_scroll_anchor: None,
            pending_sidebar_reveal_path: None,
            tab_bar_scroll_handle: ScrollHandle::new(),
            file_list_dir: PathBuf::new(),
            file_list_items: Vec::new(),
            file_list_dirty: true,
            file_list_loaded_dir: None,
            file_list_epoch: 0,
            file_list_task: None,
            file_list_detail_task: None,
            file_list_images: HashMap::new(),
            file_list_link_index: Arc::default(),
            file_list_scroll_handle: ScrollHandle::new(),
            pending_file_list_scroll_top: Rc::new(Cell::new(None)),
            file_list_custom_width: app_settings.file_list_width,
            file_list_visible: app_settings.file_list_visible,
            file_list_display_width: 0.0,
            file_list_layout_width: 0.0,
            file_list_width_target: 0.0,
            file_list_width_epoch: 0,
            file_list_width_task: None,
            file_list_resizing: false,
            file_list_resize_grab_offset_x: 0.0,
            file_list_pending_reveal_path: None,
            file_list_pending_reveal_centered: false,
            sidebar_edit_in_file_list: false,
            file_list_menu_origin: false,
            _watcher_task: None,
            temp_save_tasks: HashMap::new(),
            temp_save_epochs: HashMap::new(),
            auto_save_tasks: HashMap::new(),
            auto_save_epochs: HashMap::new(),
            outline_rail_visible: app_settings.outline_rail_visible,
            outline_rail_hovered: false,
            outline_rail_clicked_active_line: None,
            outline_rail_collapsed_heading_lines: HashSet::new(),
            outline_tab_states: HashMap::new(),
            outline_headings_cache: RefCell::new(Vec::new()),
            outline_headings_cache_dirty: Cell::new(true),
            outline_panel_layout_epoch: 0,
            outline_panel_layout_cache: RefCell::new(outline::OutlinePanelLayoutCache::default()),
            outline_fold_motion: RefCell::new(None),
            outline_rail_previous_active_line: Cell::new(None),
            outline_rail_last_active_line: Cell::new(None),
            outline_rail_active_since: Cell::new(None),
            outline_rail_hover_from: Cell::new(0.0),
            outline_rail_hover_target: Cell::new(0.0),
            outline_rail_hover_since: Cell::new(None),
            outline_rail_zone_from_right: Cell::new(0.0),
            info_panel_scroll_handle: ScrollHandle::new(),
            info_panel_export_height: Rc::new(Cell::new(None)),
            outline_panel_scroll_handle: ScrollHandle::new(),
            info_panel_cache_tab_id: None,
            info_panel_cache_result: None,
            info_panel_refresh_epoch: 0,
            info_panel_refresh_task: None,
            utility_panel: None,
            displayed_utility_panel: None,
            info_panel_custom_width: None,
            outline_panel_custom_width: None,
            utility_panel_resizing: false,
            utility_panel_display_width: 0.0,
            utility_panel_layout_width: 0.0,
            utility_panel_width_target: 0.0,
            utility_panel_width_epoch: 0,
            utility_panel_width_task: None,
            scroll_anim_epoch: 0,
            outline_navigation_epoch: None,
            toolbar_hidden_by_scroll: false,
            toolbar_corner_hovered: false,
            toolbar_opacity: 1.0,
            toolbar_opacity_target: 1.0,
            toolbar_opacity_epoch: 0,
            toolbar_opacity_task: None,
            toolbar_hide_task: None,
            toolbar_corner_hide_task: None,
            last_window_width: 1360.0,
            last_window_height: 820.0,

            search_visible: false,
            search_query: String::new(),
            search_replace: String::new(),
            search_replace_visible: false,
            search_case_sensitive: false,
            search_whole_word: false,
            search_use_regex: false,
            search_matches: Vec::new(),
            search_current_index: None,
            search_scan_complete: true,
            search_scan_epoch: 0,
            search_scan_buffer_len: 0,
            search_scan_task: None,
            search_query_editor: None,
            search_replace_editor: None,
            pending_editor_focus: false,

            workspace_search_visible: false,
            workspace_search_disclosure: RefCell::new(None),
            workspace_search_display_width: 0.0,
            workspace_search_layout_width: 0.0,
            workspace_search_width_target: 0.0,
            workspace_search_width_epoch: 0,
            workspace_search_width_task: None,
            workspace_search_query: String::new(),
            workspace_search_case_sensitive: false,
            workspace_search_whole_word: false,
            workspace_search_use_regex: false,
            workspace_search_filters_visible: false,
            workspace_search_include: String::new(),
            workspace_search_exclude: String::new(),
            workspace_search_include_editor: None,
            workspace_search_exclude_editor: None,
            workspace_search_filter_error: false,
            workspace_search_collapse_all: false,
            workspace_search_collapse_toggled: HashSet::new(),
            workspace_search_results: Vec::new(),
            workspace_search_staging_results: Vec::new(),
            workspace_search_selected_match: None,
            workspace_search_pending_navigation: None,
            workspace_search_highlight_path: None,
            workspace_search_highlight_ranges: Vec::new(),
            workspace_search_highlight_current_index: None,
            outline_flash_highlight_path: None,
            outline_flash_highlight_ranges: Vec::new(),
            outline_flash_highlight_current_index: None,
            outline_flash_epoch: 0,
            workspace_search_editor: None,
            workspace_search_focus_sub: None,
            workspace_search_blur_sub: None,
            workspace_search_input_focused: false,
            workspace_search_task: None,
            workspace_search_epoch: 0,
            workspace_search_pending_paths: Vec::new(),
            workspace_search_has_more: false,
            workspace_search_scroll_handle: ScrollHandle::new(),
            workspace_search_render_limit: list_viewport::SEARCH_LIST_POLICY.initial_count,
            workspace_search_resizing: false,

            quick_open_visible: false,
            quick_open_query: String::new(),
            quick_open_results: Vec::new(),
            quick_open_selected_index: 0,
            quick_open_editor: None,
            quick_open_task: None,
            quick_open_epoch: 0,
            quick_open_index_root: None,
            quick_open_file_index: Vec::new(),
            quick_open_scroll_handle: ScrollHandle::new(),
            quick_open_render_limit: list_viewport::SEARCH_LIST_POLICY.initial_count,
            command_palette_visible: false,
            command_palette_query: String::new(),
            command_palette_selected_index: 0,
            command_palette_editor: None,
            command_palette_scroll_handle: ScrollHandle::new(),
            command_palette_pending: None,
            command_origin: None,
            command_focus_is_text_input: false,
            #[cfg(target_os = "linux")]
            application_menu: None,
            #[cfg(target_os = "linux")]
            application_menu_alt_pending: false,
            #[cfg(target_os = "linux")]
            application_menu_alt_down: false,
            #[cfg(target_os = "linux")]
            clear_menu_origin_after_dispatch: false,
            pending_command_focus_restore: false,

            indentation_picker_visible: false,
            indentation_picker_anchor: None,
            status_bar_indent_button_bounds: Rc::new(Cell::new(None)),
            indentation_picker_query: String::new(),
            indentation_picker_items: Vec::new(),
            indentation_picker_selected_index: 0,
            indentation_picker_scroll_handle: ScrollHandle::new(),
            indentation_picker_editor: None,
            code_block_display_overrides: HashMap::new(),
            non_markdown_horizontal_scroll_states: HashMap::new(),

            // Settings panel state
            settings_scroll_handle: ScrollHandle::new(),
            pending_settings_section: Rc::new(Cell::new(None)),
            settings_theme_dark_mode: theme_kind.is_dark(),
            settings_font_picker: None,
            settings_font_picker_editor: None,
            settings_font_size_editor: None,
            settings_ui_font_size_editor: None,
            settings_line_height_editor: None,
            settings_letter_spacing_editor: None,
            settings_editor_content_width_editor: None,
            settings_stepper_blur_subscriptions: Vec::new(),
            settings_attachment_folder_editor: None,
            settings_daily_notes_folder_editor: None,
            settings_daily_notes_template_editor: None,
            settings_daily_notes_date_format_editor: None,
            font_picker_trigger_position: None,
            font_picker_button_bounds: std::collections::HashMap::new(),
            cached_font_names: None,
            system_appearance: None,
            window_is_fullscreen: false,
            #[cfg(any(windows, test))]
            last_native_window_title: None,
            ui_language,
            app_settings,
            motion_overlays: Default::default(),
            panel_views: Default::default(),
            presentation_window: None,
            theme_color_transition_pending: false,
            system_reduced_motion: None,
            motion_window_active: false,
            system_motion_task: None,
            runtime_profiler,
            runtime_profile_mouse_move_events: 0,
            runtime_profile_render_frames: 0,
        };
        this.last_content_left = this.padding_left();
        this.last_text_width =
            (init_max_width - this.padding_left() - this.padding_right()).max(this.scaled(120.0));
        if !embedded_editor {
            session_store::initialize_session_runtime(cx);
            if restore_session {
                session_store::restore_session(&mut this, cx);
            }
            this.sidebar_starred_collapsed = this.app_settings.starred_collapsed;
            if this.decorations.is_empty() {
                this.reparse();
            }
            this.refresh_builtin_tab_titles();
            this.sync_panel_display_state();
        } else {
            this.editor_left_aligned = true;
            this.cursor.offset = this.buffer.len();
            this.cursor.anchor = this.buffer.len();
        }
        if !embedded_editor {
            this.start_watching(cx);
        }
        if !embedded_editor {
            this.ensure_font_size_editor(cx);
            this.ensure_ui_font_size_editor(cx);
        }
        this.toolbar_opacity = this.desired_toolbar_opacity();
        this.toolbar_opacity_target = this.toolbar_opacity;
        if !embedded_editor {
            let (_, keybinding_warnings) =
                shortcut::keybinding_overrides(&this.app_settings.keybindings);
            for warning in keybinding_warnings {
                let message = format!("{}: {warning}", this.t(TextKey::OperationFailed));
                this.notify_error(message, cx);
            }
        }

        this
    }

    pub(crate) fn t(&self, key: TextKey) -> &'static str {
        crate::i18n::translate(self.ui_language, key)
    }

    pub(crate) fn message(&self, key: crate::i18n::MessageKey) -> &'static str {
        key.text(self.ui_language)
    }

    /// Global icon tooltips are hidden while any menu-like overlay is open.
    pub(crate) fn global_tooltips_suppressed(&self) -> bool {
        self.context_menu.is_some() || self.line_drag.is_some()
    }

    pub(crate) fn refresh_builtin_tab_titles(&mut self) {
        let welcome_title = self.t(TextKey::WelcomeTitle).to_string();
        let settings_title = self.t(TextKey::SettingsTitle).to_string();
        for tab in self.all_tabs_mut() {
            if tab.kind == TabKind::Settings {
                tab.title = settings_title.clone();
            } else if tab.id == WELCOME_TAB_ID && tab.path.is_none() {
                tab.title = welcome_title.clone();
            }
        }
    }

    pub(crate) fn refresh_welcome_tab_content(&mut self, cx: &mut Context<Self>) {
        let text = default_document_text(self.ui_language);
        let first_line_end = text.find('\n').unwrap_or(text.len());
        let active_welcome = self
            .active_tab_index()
            .and_then(|index| self.tabs.get(index))
            .is_some_and(|tab| tab.id == WELCOME_TAB_ID && tab.path.is_none());

        for tab in self.all_tabs_mut() {
            if tab.id == WELCOME_TAB_ID && tab.path.is_none() {
                tab.set_snapshot_text(text.clone());
                tab.snapshot.cursor_offset = first_line_end;
                tab.snapshot.cursor_anchor = first_line_end;
                tab.snapshot.scroll_offset = 0.0;
                tab.snapshot.extra_cursors.clear();
                tab.is_dirty = false;
            }
        }

        if active_welcome {
            self.buffer = Buffer::from_text(&text);
            self.cursor.move_to(first_line_end, &self.buffer);
            self.extra_cursors.clear();
            self.scroll_offset = 0.0;
            self.reparse();
        }
        session_store::persist_session(self);
        cx.notify();
    }

    fn refresh_localized_inputs(&self, cx: &mut Context<Self>) {
        for (input, placeholder) in [
            (
                &self.search_query_editor,
                self.t(TextKey::SearchPlaceholder),
            ),
            (
                &self.search_replace_editor,
                self.t(TextKey::ReplacePlaceholder),
            ),
            (
                &self.workspace_search_editor,
                self.t(TextKey::WorkspaceSearchPlaceholder),
            ),
            (
                &self.quick_open_editor,
                self.t(TextKey::QuickOpenPlaceholder),
            ),
            (
                &self.command_palette_editor,
                self.t(TextKey::CommandPalettePlaceholder),
            ),
            (
                &self.workspace_search_include_editor,
                crate::i18n::search_option_label(self.ui_language, "include_placeholder"),
            ),
            (
                &self.workspace_search_exclude_editor,
                crate::i18n::search_option_label(self.ui_language, "exclude_placeholder"),
            ),
        ] {
            if let Some(input) = input {
                input.update(cx, |input, cx| {
                    if input.placeholder.as_ref() != placeholder {
                        input.placeholder = placeholder.into();
                        cx.notify();
                    }
                });
            }
        }
        self.sync_sidebar_filter_input(cx);
    }

    pub(crate) fn apply_ui_language(&mut self, language: UiLanguage, cx: &mut Context<Self>) {
        if self.ui_language == language {
            self.close_font_picker(cx);
            return;
        }
        self.ui_language = language;
        self.refresh_localized_inputs(cx);
        self.app_settings.language = language.code().to_string();
        self.refresh_builtin_tab_titles();
        self.refresh_welcome_tab_content(cx);
        shortcut::apply_application_menus(cx, shortcut::app_menus(language), language);
        self.finalize_settings_change(cx);
    }

    pub(crate) fn should_show_editor_toolbar(&self, base_visible: bool) -> bool {
        base_visible
            && (self.scroll_offset <= 0.5
                || !self.toolbar_hidden_by_scroll
                || self.toolbar_corner_hovered
                || self.outline_rail_hovered)
    }

    fn toolbar_base_visible(&self) -> bool {
        !self.app_settings.simple_mode
            && !self.tabs.is_empty()
            && !self.active_tab_is_settings()
            && !self.active_tab_is_binary()
    }

    pub(crate) fn sync_utility_panel_width_animation(&mut self, cx: &mut Context<Self>) {
        if !self.animations_enabled() {
            self.utility_panel_width_epoch = self.utility_panel_width_epoch.wrapping_add(1);
            self.displayed_utility_panel = self.utility_panel;
            self.set_utility_panel_width_immediately(if self.utility_panel.is_some() {
                self.utility_panel_target_width()
            } else {
                0.0
            });
            return;
        }
        if self.utility_panel.is_some() {
            self.displayed_utility_panel = self.utility_panel;
        }

        let target = if self.utility_panel.is_some() {
            self.utility_panel_target_width()
        } else {
            0.0
        };

        if (self.utility_panel_display_width - target).abs() <= 0.01
            && (self.utility_panel_width_target - target).abs() <= 0.01
        {
            self.utility_panel_display_width = target;
            self.utility_panel_width_target = target;
            if target <= 0.01 {
                self.displayed_utility_panel = None;
            } else {
                self.displayed_utility_panel = self.utility_panel;
            }
            return;
        }

        let start = self.utility_panel_display_width;
        self.utility_panel_width_target = target;
        self.utility_panel_layout_width = if target > start { target } else { start };
        self.utility_panel_width_epoch += 1;
        let epoch = self.utility_panel_width_epoch;
        let duration_ms = self
            .styles
            .utility_panel
            .utility_panel_visibility_animation_ms
            .max(1);
        self.utility_panel_width_task = Some(cx.spawn(async move |this, cx| {
            let started_at = Instant::now();
            loop {
                let t = (started_at.elapsed().as_secs_f32() * 1000.0 / duration_ms as f32)
                    .clamp(0.0, 1.0);
                let ease = ease_in_out_cubic(t);
                let done = this
                    .update(cx, |this, cx| {
                        if this.utility_panel_width_epoch != epoch {
                            return true;
                        }

                        this.utility_panel_display_width = start + (target - start) * ease;
                        if t >= 1.0 {
                            this.utility_panel_display_width = target;
                            this.utility_panel_width_task = None;
                            if target <= 0.01 {
                                this.displayed_utility_panel = None;
                            } else {
                                this.displayed_utility_panel = this.utility_panel;
                            }
                            this.notify_panel_presentation(cx);
                            return true;
                        }

                        this.notify_panel_presentation(cx);
                        false
                    })
                    .unwrap_or(true);
                if done {
                    return;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(PANEL_ANIMATION_FRAME_MS))
                    .await;
            }
        }));
    }

    pub(crate) fn update_toolbar_corner_hover(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let left = f32::from(self.content_origin.x);
        let top = f32::from(self.content_origin.y);
        let right = (left + self.last_viewport_width.max(1.0)).max(left + 1.0);
        let bottom = (top + self.last_viewport_height.max(1.0)).max(top + 1.0);
        let content_left = self.last_content_left.max(left);
        let content_right = (self.last_content_left + self.last_text_width)
            .clamp(content_left, right.max(content_left));
        let x = f32::from(position.x);
        let y = f32::from(position.y);
        let toolbar_left = left + self.scaled(self.styles.toolbar.toolbar_offset_left_px);
        let toolbar_gap = self.scaled(self.styles.toolbar.toolbar_gap_px);
        let primary_btn_size = self.scaled(self.styles.toolbar.toolbar_primary_btn_size_px);
        let secondary_btn_size = self.scaled(self.styles.toolbar.toolbar_secondary_btn_size_px);
        let left_toolbar_right = toolbar_left + primary_btn_size + toolbar_gap + secondary_btn_size;
        let right_toolbar_left = right
            - self.scaled(self.styles.toolbar.toolbar_offset_left_px)
            - secondary_btn_size * 2.0
            - toolbar_gap;
        let toolbar_overlaps_content =
            left_toolbar_right > content_left || right_toolbar_left < content_right;
        let hovering_side_gutters =
            y >= top && y <= bottom && (x < content_left || x > content_right);
        let hovering_top_reveal = toolbar_overlaps_content
            && y >= top
            && y <= (top + self.scaled(self.styles.toolbar.toolbar_reveal_hover_height_px))
                .min(bottom)
            && x >= left
            && x <= right;
        // The outline rail and the editor scrollbar live in a strip at the right
        // edge. Hovering anywhere in that strip must keep the toolbar visible
        // (even when the document is full-width and the rail overlays content, so
        // a plain content-bounds test would otherwise treat it as "inside"). The
        // rail records its exact interactive width each frame.
        let right_edge_zone = self.outline_rail_zone_from_right.get().max(self.scaled(
            self.styles.self_drawn.scrollbar.right_margin_px
                + self.styles.self_drawn.scrollbar.hover_width_px,
        ));
        let hovering_right_edge = y >= top && y <= bottom && x >= right - right_edge_zone;
        let hovering = hovering_side_gutters
            || hovering_top_reveal
            || hovering_right_edge
            || self.outline_rail_hovered;
        if hovering {
            // Entering the reveal zone: show immediately and cancel any pending
            // delayed hide.
            self.toolbar_corner_hide_task = None;
            if self.toolbar_corner_hovered {
                return false;
            }
            self.toolbar_corner_hovered = true;
            self.sync_toolbar_opacity(cx);
            return true;
        }
        // Left the reveal zone (e.g. moved into the content): keep the revealed
        // toolbar for 2s instead of hiding immediately. Throttled so an already
        // pending hide is not restarted.
        if self.toolbar_corner_hovered && self.toolbar_corner_hide_task.is_none() {
            self.toolbar_corner_hide_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(2000))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.toolbar_corner_hide_task = None;
                    this.toolbar_corner_hovered = false;
                    this.sync_toolbar_opacity(cx);
                    cx.notify();
                });
            }));
        }
        false
    }

    pub(crate) fn queue_image_load(&mut self, path: String, cx: &mut Context<Self>) {
        if self.image_cache.contains_key(&path) {
            return;
        }

        self.image_cache.insert(path.clone(), None);
        let source = navigation_io::DocumentContext::capture(self);
        let current_file = self.current_file_path.clone();
        let workspace_root = self.sidebar_root.clone();
        let workspaces = if workspace_root.as_os_str().is_empty() {
            Vec::new()
        } else {
            vec![workspace_root.clone()]
        };
        let entity_id = cx.entity_id();
        let request = navigation_io::begin_image_request(entity_id, source.pane_id(), &path);
        let operation_path =
            navigation_io::image_operation_path(&path, current_file.as_deref(), &workspace_root);
        cx.spawn(async move |this, cx| {
            let image_path = path.clone();
            let result = crate::platform::fs_task::run_background_anyhow(
                "load document image",
                operation_path.clone(),
                move || {
                    navigation_io::load_document_image(
                        &image_path,
                        current_file.as_deref(),
                        &workspace_root,
                        &workspaces,
                    )
                },
            )
            .await;
            this.update(cx, |editor, cx| {
                if !navigation_io::image_request_is_current(
                    entity_id,
                    source.pane_id(),
                    &path,
                    &request,
                ) {
                    return;
                }
                editor.with_pane_if_alive(source.pane_id(), |editor| {
                    if !source.is_current(editor) {
                        if editor.image_cache.get(&path).is_some_and(Option::is_none) {
                            editor.image_cache.remove(&path);
                        }
                        return;
                    }
                    match result {
                        Ok(image) => {
                            editor.image_cache.insert(path, Some(image));
                        }
                        Err(error) => {
                            if file_watch::error_notification_due(
                                "load document image",
                                &operation_path,
                            ) {
                                eprintln!(
                                    "{}",
                                    crate::platform::fs_task::format_error(
                                        "load document image",
                                        &operation_path,
                                        format!("{error:#}")
                                    )
                                );
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
    }

    // ── Theme toggle ─────────────────────────────────────────────

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = if self.theme_kind.is_dark() {
            self.app_settings.light_theme_kind()
        } else {
            self.app_settings.dark_theme_kind()
        };
        self.set_theme(next, cx);
    }

    fn resolve_theme_styles(&mut self) {
        self.styles.ui.base_spec.animations_enabled =
            crate::ui::motion::enabled(self.system_reduced_motion);
        let ui_theme = self.app_settings.ui_theme_for(self.theme_kind);
        let dark_sidebar_theme = self.app_settings.dark_theme_kind().build();
        self.styles = self.styles.retheme_with_sidebar_theme(
            &self.theme,
            &ui_theme,
            self.app_settings.sidebar_always_dark,
            &dark_sidebar_theme,
        );
        self.styles.editor.editor_font_size_px = self.app_settings.effective_editor_font_size();
        self.styles.editor.editor_paragraph_line_height_factor = self.app_settings.line_height;
        self.styles.editor.editor_heading_line_height_factor = self.app_settings.line_height;
        self.styles.editor.editor_letter_spacing_px = self.app_settings.letter_spacing;
        self.styles.editor.editor_max_width_px = self.app_settings.effective_editor_content_width();
        self.styles.ui_font_family =
            crate::platform::fonts::intern_family(&self.app_settings.ui_font);
        self.styles.editor.editor_body_latin_font_family =
            crate::platform::fonts::intern_family(&self.app_settings.body_latin_font);
        self.styles.editor.editor_body_cjk_font_family =
            crate::platform::fonts::intern_family(&self.app_settings.body_cjk_font);
        self.styles.editor.editor_heading_latin_font_family =
            self.styles.editor.editor_body_latin_font_family;
        self.styles.editor.editor_heading_cjk_font_family =
            self.styles.editor.editor_body_cjk_font_family;
        self.styles.editor.editor_monospace_font_family =
            crate::platform::fonts::intern_family(&self.app_settings.code_font);
    }

    pub(crate) fn set_ui_style_spec(
        &mut self,
        spec: crate::style::UiStyleSpec,
        cx: &mut Context<Self>,
    ) {
        self.styles.ui.base_spec = spec;
        self.resolve_theme_styles();
        self.sync_overlay_text_input_styles(cx);
        self.sync_panel_display_state();
        self.sync_control_style_metrics(cx);
        self.settle_disabled_motion(cx);
        cx.notify();
    }

    pub(crate) fn set_ui_appearance(
        &mut self,
        corners: crate::style::UiCorners,
        cx: &mut Context<Self>,
    ) {
        if self.app_settings.ui_corners == corners {
            return;
        }

        self.app_settings.ui_corners = corners;
        self.set_ui_style_spec(self.app_settings.ui_style_spec(), cx);
        self.app_settings.save();
    }

    pub(crate) fn refresh_theme_styles(
        &mut self,
        recreate_settings_editors: bool,
        cx: &mut Context<Self>,
    ) {
        self.resolve_theme_styles();
        self.clear_all_tab_layout_caches();
        self.sync_overlay_text_input_styles(cx);
        self.sync_control_style_metrics(cx);
        self.settle_disabled_motion(cx);

        if recreate_settings_editors {
            self.settings_font_size_editor = None;
            self.settings_ui_font_size_editor = None;
            self.settings_line_height_editor = None;
            self.settings_letter_spacing_editor = None;
            self.settings_editor_content_width_editor = None;
            self.settings_stepper_blur_subscriptions.clear();
            self.ensure_font_size_editor(cx);
            self.ensure_ui_font_size_editor(cx);
        }
    }

    pub(crate) fn right_panel_width(&self) -> f32 {
        if self.tabs.is_empty() {
            return 0.0;
        }

        if self.should_render_utility_panel() {
            self.utility_panel_width()
        } else {
            0.0
        }
    }

    pub(crate) fn sync_overlay_text_input_styles(&mut self, cx: &mut Context<Self>) {
        self.refresh_localized_inputs(cx);
        use crate::style::InputRole;

        let mut updated = std::collections::HashSet::new();
        for (query, replace) in
            std::iter::once((&self.search_query_editor, &self.search_replace_editor))
        {
            for (editor, role) in [(query, InputRole::Search), (replace, InputRole::Replace)] {
                if let Some(editor) = editor
                    && updated.insert(editor.entity_id())
                {
                    let styles = self.styles.input_styles(role, self.ui_scale);
                    editor.update(cx, |input, cx| input.set_styles(styles, cx));
                }
            }
        }
        if let Some(editor) = &self.workspace_search_editor {
            let styles = self.workspace_search_text_input_styles();
            editor.update(cx, |input, cx| input.set_styles(styles, cx));
        }
        self.sync_sidebar_filter_input(cx);
        for editor in [
            &self.workspace_search_include_editor,
            &self.workspace_search_exclude_editor,
        ]
        .into_iter()
        .flatten()
        {
            let styles = self.workspace_search_filter_text_input_styles();
            editor.update(cx, |input, cx| input.set_styles(styles, cx));
        }
        if let Some(editor) = &self.quick_open_editor {
            let styles = self.quick_open_text_input_styles();
            editor.update(cx, |input, cx| input.set_styles(styles, cx));
        }
        if let Some(editor) = &self.command_palette_editor {
            let styles = self.quick_open_text_input_styles();
            editor.update(cx, |input, cx| input.set_styles(styles, cx));
        }
        if let Some(editor) = &self.indentation_picker_editor {
            let styles = self.search_menu_text_input_styles();
            editor.update(cx, |input, cx| input.set_styles(styles, cx));
        }
        if let Some(sidebar_edit) = &self.sidebar_edit {
            let styles = self.sidebar_edit_text_input_styles();
            sidebar_edit
                .editor()
                .update(cx, |input, cx| input.set_styles(styles, cx));
        }
        self.sync_settings_text_input_styles(cx);
    }

    pub(crate) fn set_theme(&mut self, kind: ThemeKind, cx: &mut Context<Self>) {
        let target_editor_theme_mode = if kind.is_dark() == self.theme_kind.is_dark() {
            self.editor_theme_mode
        } else {
            self.app_settings
                .editor_theme_mode_for_appearance(kind.is_dark())
        };
        self.theme_color_transition_pending |= self.theme_kind != kind;
        self.theme_kind = kind;
        self.editor_theme_mode = target_editor_theme_mode;
        self.settings_theme_dark_mode = kind.is_dark();
        self.theme = crate::theme::apply_editor_theme_mode(
            &self.theme_kind.build(),
            self.editor_theme_mode,
            self.theme_kind.is_dark(),
        );
        // Persist the selection into settings BEFORE rebuilding styles:
        // refresh_theme_styles derives chrome (sidebar / utility panel /
        // settings) styles from app_settings.dark_theme_kind(), so a stale
        // value would leave those components rendered with the previous
        // theme until the next refresh.
        self.app_settings.theme = theme_kind_to_string(kind);
        if kind.is_dark() {
            self.app_settings.dark_theme = theme_kind_to_string(kind);
        } else {
            self.app_settings.light_theme = theme_kind_to_string(kind);
        }
        self.app_settings
            .set_editor_theme_mode_for_appearance(kind.is_dark(), self.editor_theme_mode);
        self.refresh_theme_styles(true, cx);
        self.app_settings.save();
        cx.notify();
    }

    pub(crate) fn theme_kind_for_appearance(&self, dark: bool) -> ThemeKind {
        if dark {
            self.app_settings.dark_theme_kind()
        } else {
            self.app_settings.light_theme_kind()
        }
    }

    pub(crate) fn set_theme_mode(
        &mut self,
        mode: app_settings::ThemeMode,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.app_settings.theme_mode = mode.as_str().to_string();
        self.app_settings.save();
        if mode == app_settings::ThemeMode::Auto {
            self.system_appearance = Some(window.appearance());
            self.apply_system_appearance_theme(cx);
        }
        cx.notify();
    }

    /// Called every frame; only reacts when the OS appearance actually flips.
    pub(crate) fn sync_system_appearance(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        let appearance = window.appearance();
        if self.system_appearance == Some(appearance) {
            return;
        }
        self.system_appearance = Some(appearance);
        if self.app_settings.theme_mode() == app_settings::ThemeMode::Auto {
            self.apply_system_appearance_theme(cx);
        }
    }

    fn apply_system_appearance_theme(&mut self, cx: &mut Context<Self>) {
        let dark = matches!(
            self.system_appearance,
            Some(gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
        );
        if dark == self.theme_kind.is_dark() {
            return;
        }
        let kind = self.theme_kind_for_appearance(dark);
        self.set_theme(kind, cx);
    }

    pub(crate) fn set_editor_theme_mode(&mut self, mode: EditorThemeMode, cx: &mut Context<Self>) {
        if self.editor_theme_mode == mode {
            return;
        }
        self.editor_theme_mode = mode;
        self.theme = crate::theme::apply_editor_theme_mode(
            &self.theme_kind.build(),
            self.editor_theme_mode,
            self.theme_kind.is_dark(),
        );
        self.refresh_theme_styles(true, cx);
        self.app_settings
            .set_editor_theme_mode_for_appearance(self.theme_kind.is_dark(), mode);
        self.finalize_settings_change(cx);
    }

    // ── File system watcher ─────────────────────────────────────

    pub(crate) fn notify_fs_error(
        &mut self,
        operation: &'static str,
        path: &Path,
        error: impl std::fmt::Display,
        cx: &mut Context<Self>,
    ) {
        if file_watch::error_notification_due(operation, path) {
            self.notify_diagnostic(
                crate::platform::fs_task::format_error(operation, path, error),
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(crate) fn start_watching(&mut self, cx: &mut Context<Self>) {
        if self.embedded_editor {
            return;
        }
        // Workspace switch/close also enters here when the service is running.
        // Abandon only the async waiter/lifetime token, never native state. A
        // local root must not reuse a service still blocked on the old mount.
        self._watcher_task = None;
        self._watcher_task = Some(cx.spawn(async move |this, cx| {
            let watcher = file_watch::WatchService::default();
            let mut last_error = None;
            loop {
                let Ok(request) = this.update(cx, |editor, _| {
                    let mut directories = HashSet::new();
                    if !editor.sidebar_root.as_os_str().is_empty() {
                        directories.insert(editor.sidebar_root.clone());
                        for dir in &editor.expanded_dirs {
                            if dir.starts_with(&editor.sidebar_root) && directories.len() < 64 {
                                directories.insert(dir.clone());
                            }
                        }
                        for item in editor.sidebar_items_cache.iter() {
                            if item.is_dir && directories.len() < 64 {
                                directories.insert(item.path.clone());
                            }
                        }
                    }
                    let file_list_dir = editor
                        .file_list_visible
                        .then(|| {
                            let dir = editor.file_list_effective_dir();
                            (!dir.as_os_str().is_empty()).then_some(dir)
                        })
                        .flatten();
                    file_watch::WatchRequest {
                        root: editor.sidebar_root.clone(),
                        directories,
                        file_list_dir,
                        documents: editor
                            .all_tabs()
                            .filter_map(|tab| tab.path.clone())
                            .collect(),
                    }
                }) else {
                    break;
                };
                file_watch::retire_abandoned(cx.background_executor());
                let root = request.root.clone();
                let outcome = watcher.poll(request).await;
                let is_would_block = outcome
                    .as_ref()
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::WouldBlock);
                let failed = !is_would_block
                    && outcome.as_ref().map_or(true, |batch| {
                        batch.contents.values().any(|observation| {
                            matches!(observation, file_watch::FileObservation::Unavailable(_))
                        })
                    });
                if this
                    .update(cx, |editor, cx| {
                        if editor.sidebar_root != root {
                            watcher.request_rescan();
                            return;
                        }
                        match outcome {
                            Ok(batch) => {
                                if !failed {
                                    last_error = None;
                                }
                                if let Some((
                                    path,
                                    file_watch::FileObservation::Unavailable(error),
                                )) = batch.contents.iter().find(|(_, observation)| {
                                    matches!(
                                        observation,
                                        file_watch::FileObservation::Unavailable(_)
                                    )
                                }) {
                                    let message = format!("Check {}: {error}", path.display());
                                    if last_error.as_ref() != Some(&message) {
                                        editor.notify_fs_error("Check file", path, error, cx);
                                        last_error = Some(message);
                                    }
                                }
                                if !batch.events.is_empty() {
                                    editor.handle_fs_notify_events(
                                        &batch.events,
                                        &batch.contents,
                                        cx,
                                    );
                                }
                                if !batch.documents_to_check.is_empty() {
                                    editor.handle_fs_events_with_structure_hint(
                                        &batch.documents_to_check,
                                        false,
                                        &batch.contents,
                                        cx,
                                    );
                                }
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(error) => {
                                let message = format!(
                                    "Watch files in {}: {error}. Background checks are paused.",
                                    root.display()
                                );
                                if last_error.as_ref() != Some(&message) {
                                    editor.notify_fs_error("Watch files", &root, &error, cx);
                                    last_error = Some(message);
                                }
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if failed {
                        30_000
                    } else {
                        500
                    }))
                    .await;
            }
        }));
    }

    fn is_internal_temp_change_path(&self, path: &Path) -> bool {
        file_ops::is_atomic_write_temp_path(path)
    }

    fn path_contains_ignored_workspace_component(&self, path: &Path) -> bool {
        let Ok(relative_path) = path.strip_prefix(&self.sidebar_root) else {
            return false;
        };

        relative_path.components().any(|component| {
            let Some(name) = component.as_os_str().to_str() else {
                return false;
            };
            !name.is_empty()
                && name != "."
                && (name.starts_with('.')
                    || matches!(
                        name,
                        "node_modules" | "target" | "dist" | "build" | "coverage"
                    ))
        })
    }

    fn fs_rename_mappings(events: &[notify::Event]) -> Vec<(PathBuf, PathBuf)> {
        use notify::EventKind;
        use notify::event::{ModifyKind, RenameMode};

        let mut mappings = Vec::new();
        let mut pending_from = std::collections::HashMap::<usize, PathBuf>::new();
        for event in events {
            match &event.kind {
                EventKind::Modify(ModifyKind::Name(RenameMode::Both | RenameMode::Any))
                    if event.paths.len() >= 2 =>
                {
                    mappings.push((event.paths[0].clone(), event.paths[1].clone()));
                }
                EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                    if let (Some(tracker), Some(path)) =
                        (event.attrs.tracker(), event.paths.first())
                    {
                        pending_from.insert(tracker, path.clone());
                    }
                }
                EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
                    if let (Some(tracker), Some(path)) =
                        (event.attrs.tracker(), event.paths.first())
                        && let Some(from) = pending_from.remove(&tracker)
                    {
                        mappings.push((from, path.clone()));
                    }
                }
                _ => {}
            }
        }
        mappings
    }

    fn handle_fs_notify_events(
        &mut self,
        events: &[notify::Event],
        contents: &HashMap<PathBuf, file_watch::FileObservation>,
        cx: &mut Context<Self>,
    ) {
        let mut renamed_any = false;
        for (from, to) in Self::fs_rename_mappings(events) {
            if from.starts_with(&self.sidebar_root) {
                self.rewrite_open_tab_paths_after_move(&from, &to);
                renamed_any = true;
            }
        }
        if renamed_any {
            session_store::persist_session(self);
        }
        let structure_changed = Self::fs_events_require_structure_refresh(events);
        let changed_paths = events
            .iter()
            .flat_map(|event| event.paths.iter().cloned())
            .collect::<Vec<_>>();
        self.handle_fs_events_with_structure_hint(&changed_paths, structure_changed, contents, cx);
    }

    fn fs_events_require_structure_refresh(events: &[notify::Event]) -> bool {
        events.iter().any(|event| {
            matches!(
                event.kind,
                notify::EventKind::Any
                    | notify::EventKind::Create(_)
                    | notify::EventKind::Remove(_)
                    | notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
            )
        })
    }

    /// A rename outside the app arrives as "old path gone, new path appeared".
    /// Re-point saved tabs at the new path (matching by content) so the tab
    /// keeps tracking the same document instead of showing up as deleted.
    /// Returns the changed paths with the followed old paths dropped.
    fn follow_external_tab_renames(
        &mut self,
        changed_paths: Vec<PathBuf>,
        contents: &HashMap<PathBuf, file_watch::FileObservation>,
    ) -> Vec<PathBuf> {
        let vanished = changed_paths
            .iter()
            .filter(|path| {
                matches!(
                    contents.get(*path),
                    Some(file_watch::FileObservation::Missing)
                )
            })
            .cloned()
            .collect::<Vec<_>>();
        if vanished.is_empty() {
            return changed_paths;
        }
        let appeared = changed_paths
            .iter()
            .filter(|path| {
                contents
                    .get(*path)
                    .and_then(file_watch::FileObservation::bytes)
                    .is_some()
                    && !self
                        .all_tabs()
                        .any(|tab| tab.path.as_deref() == Some(path.as_path()))
            })
            .cloned()
            .collect::<Vec<_>>();
        if appeared.is_empty() {
            return changed_paths;
        }

        let mut followed = Vec::new();
        for old_path in vanished {
            // A dirty buffer has unsaved work whose content no longer matches
            // anything on disk; leave it flagged as deleted.
            let Some(expected) = self
                .all_tabs()
                .find(|tab| tab.path.as_deref() == Some(old_path.as_path()) && !tab.is_dirty)
                .map(|tab| tab.snapshot.text.clone())
            else {
                continue;
            };
            let Some(new_path) = appeared.iter().find(|candidate| {
                !followed.iter().any(|(_, taken)| taken == *candidate)
                    && contents
                        .get(*candidate)
                        .and_then(file_watch::FileObservation::bytes)
                        .is_some_and(|bytes| String::from_utf8_lossy(bytes) == expected)
            }) else {
                continue;
            };
            followed.push((old_path, new_path.clone()));
        }

        if followed.is_empty() {
            return changed_paths;
        }
        for (old_path, new_path) in &followed {
            self.rewrite_open_tab_paths_after_move(old_path, new_path);
        }
        session_store::persist_session(self);
        changed_paths
            .into_iter()
            .filter(|path| !followed.iter().any(|(old_path, _)| old_path == path))
            .collect()
    }

    pub(crate) fn handle_fs_events(&mut self, changed_paths: &[PathBuf], cx: &mut Context<Self>) {
        let changed_paths = changed_paths.to_vec();
        let root = self.sidebar_root.clone();
        if changed_paths.is_empty()
            || file_watch::operation_suppressed("Refresh changed files", &root)
        {
            return;
        }
        let mut paths = changed_paths.iter().cloned().collect::<HashSet<_>>();
        paths.extend(
            self.all_tabs()
                .filter_map(|tab| tab.path.as_ref())
                .filter(|tab_path| changed_paths.iter().any(|path| tab_path.starts_with(path)))
                .cloned(),
        );
        cx.spawn(async move |this, cx| {
            let observed =
                crate::platform::fs_task::run("Refresh changed files", root.clone(), move || {
                    file_watch::observe_paths(paths)
                })
                .await;
            this.update(cx, |editor, cx| {
                if editor.sidebar_root != root {
                    return;
                }
                match observed {
                    Ok(contents) => {
                        if let Some((path, file_watch::FileObservation::Unavailable(error))) =
                            contents.iter().find(|(_, observation)| {
                                matches!(observation, file_watch::FileObservation::Unavailable(_))
                            })
                        {
                            editor.notify_fs_error(
                                "Refresh changed files",
                                &root,
                                format!("{}: {error}", path.display()),
                                cx,
                            );
                        }
                        editor.handle_fs_events_with_structure_hint(
                            &changed_paths,
                            false,
                            &contents,
                            cx,
                        );
                    }
                    Err(error) => editor.notify_fs_error("Refresh changed files", &root, error, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn handle_fs_events_with_structure_hint(
        &mut self,
        changed_paths: &[PathBuf],
        structure_changed: bool,
        contents: &HashMap<PathBuf, file_watch::FileObservation>,
        cx: &mut Context<Self>,
    ) {
        let mut changed_paths_in_workspace = Vec::new();
        let mut seen_paths_in_workspace = HashSet::new();
        for path in changed_paths.iter().map(PathBuf::as_path) {
            if self.sidebar_root.as_os_str().is_empty() || !path.starts_with(&self.sidebar_root) {
                continue;
            }
            if self.is_internal_temp_change_path(path) {
                continue;
            }
            if self.path_contains_ignored_workspace_component(path) {
                continue;
            }
            let owned_path = path.to_path_buf();
            if seen_paths_in_workspace.insert(owned_path.clone()) {
                changed_paths_in_workspace.push(owned_path);
            }
        }

        // Explicitly opened documents also include paths outside the workspace
        // and paths excluded from sidebar indexing.
        let mut changed_paths_for_tabs = changed_paths_in_workspace.clone();
        for path in changed_paths.iter().map(PathBuf::as_path) {
            if self.is_internal_temp_change_path(path) {
                continue;
            }
            let is_open = self.all_tabs().any(|tab| {
                tab.path
                    .as_ref()
                    .is_some_and(|tab_path| tab_path.starts_with(path))
            });
            if is_open && seen_paths_in_workspace.insert(path.to_path_buf()) {
                changed_paths_for_tabs.push(path.to_path_buf());
            }
        }

        if changed_paths_for_tabs.is_empty() {
            if structure_changed && !changed_paths_in_workspace.is_empty() {
                self.invalidate_sidebar_filter_index();
                self.ensure_sidebar_filter_current(cx);
            }
            return;
        }

        changed_paths_for_tabs = self.follow_external_tab_renames(changed_paths_for_tabs, contents);

        let current_file_hit = self.current_file_path.as_ref().is_some_and(|current_path| {
            changed_paths_in_workspace
                .iter()
                .any(|path| path == current_path || current_path.starts_with(path))
        });
        let mut needs_notify = false;
        if !changed_paths_in_workspace.is_empty() {
            self.mark_sidebar_dir_file_counts_dirty(
                changed_paths_in_workspace
                    .iter()
                    .flat_map(|path| [Some(path.clone()), path.parent().map(Path::to_path_buf)])
                    .flatten(),
            );
            if structure_changed
                || changed_paths_in_workspace.iter().any(|path| {
                    !matches!(
                        contents.get(path),
                        Some(file_watch::FileObservation::File(_))
                    )
                })
            {
                self.invalidate_sidebar_items_cache();
            } else {
                self.refresh_file_list_content_paths(&changed_paths_in_workspace, cx);
            }
            needs_notify = true;
        }
        if current_file_hit {
            self.invalidate_info_panel_cache();
            needs_notify = true;
        }

        // Apply external file changes to every pane's tabs (marking deleted
        // files and reloading clean buffers).
        for pane_id in self.pane_ids() {
            let pane_notified = self.with_pane(pane_id, |this| {
                let mut needs_notify = false;
                let mut active_tab_needs_reload = false;
                let active_tab_id = this.active_tab_id.clone();

                for tab in &mut this.tabs {
                    if let Some(ref tab_path) = tab.path {
                        let path_changed = changed_paths_for_tabs
                            .iter()
                            .any(|path| path == tab_path || tab_path.starts_with(path));
                        if path_changed {
                            let Some(exists) = contents
                                .get(tab_path)
                                .and_then(file_watch::FileObservation::exists)
                            else {
                                continue;
                            };
                            if !exists {
                                if !tab.is_deleted {
                                    tab.is_deleted = true;
                                    needs_notify = true;
                                    active_tab_needs_reload |=
                                        active_tab_id.as_deref() == Some(tab.id.as_str());
                                }
                            } else {
                                if tab.is_deleted {
                                    tab.is_deleted = false;
                                    needs_notify = true;
                                    active_tab_needs_reload |=
                                        active_tab_id.as_deref() == Some(tab.id.as_str());
                                }
                                if !tab.is_dirty {
                                    if !tab
                                        .file_kind
                                        .as_ref()
                                        .is_some_and(FileKind::supports_text_buffer)
                                    {
                                        continue;
                                    }
                                    if let Some(bytes) = contents
                                        .get(tab_path)
                                        .and_then(file_watch::FileObservation::bytes)
                                    {
                                        let new_text = String::from_utf8_lossy(bytes).into_owned();
                                        if file_watch::refresh_clean_snapshot(
                                            &mut tab.snapshot,
                                            tab.is_dirty,
                                            new_text,
                                        ) {
                                            tab.heading_title_cache.get_mut().take();
                                            tab.history.saved_text =
                                                Some(tab.snapshot.text.clone());
                                            needs_notify = true;
                                            active_tab_needs_reload |=
                                                active_tab_id.as_deref() == Some(tab.id.as_str());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Reload the active tab's buffer if it was externally modified
                if active_tab_needs_reload {
                    if let Some(ref active_id) = this.active_tab_id {
                        if let Some(tab) = this.tabs.iter().find(|t| &t.id == active_id) {
                            if !tab.is_dirty && !tab.is_deleted {
                                let snapshot = tab.snapshot.clone();
                                this.discard_history_transaction();
                                if let Some(index) = this.active_tab_index() {
                                    this.tabs[index].history.clear_entries();
                                }
                                this.buffer = crate::buffer::Buffer::from_text(&snapshot.text);
                                this.cursor.offset = snapshot.cursor_offset.min(this.buffer.len());
                                this.cursor.anchor = snapshot.cursor_anchor.min(this.buffer.len());
                                this.reset_cursor_visual_targeting();
                                this.reparse();
                            }
                        }
                    }
                }

                needs_notify
            });
            needs_notify |= pane_notified;
        }

        if needs_notify {
            cx.notify();
        }
    }

    // ── Dialog ──────────────────────────────────────────────────────

    pub(crate) fn show_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.close_preview_overlay();
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub(crate) fn toggle_line_diff_hunk(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        if self.active_tab_is_read_only() {
            return;
        }
        let Some(hunk) = self.line_diff.hunks.get(hunk_index) else {
            return;
        };
        if hunk.kind == line_diff::LineDiffKind::Added {
            return;
        }
        let saved_lines = hunk.saved_lines.clone();
        let current_start = hunk.current_lines.start;
        if self.line_diff_reveal_started.is_some() {
            self.update_line_diff_reveal(std::time::Instant::now());
        }
        let Some(hunk_index) = self.line_diff.hunks.iter().position(|hunk| {
            hunk.saved_lines == saved_lines && hunk.current_lines.start == current_start
        }) else {
            return;
        };
        let hunk = &self.line_diff.hunks[hunk_index];
        let was_expanded = hunk.expanded;
        let expanded = !was_expanded || self.line_diff_reveal_target == 0.0;
        // Keep closing rows alive until both layout and paint reach zero.
        if !was_expanded {
            self.line_diff.toggle_expanded(hunk_index);
            self.line_diff_reveal_progress = 0.0;
        }
        if expanded {
            self.line_diff_comparison = self
                .active_tab_index()
                .and_then(|index| self.tabs[index].history.saved_text.as_deref())
                .map(|saved| {
                    line_diff::LineDiffComparison::new(
                        saved,
                        self.buffer.text(),
                        self.line_diff.hunks[hunk_index].clone(),
                    )
                });
            let cursor_line = self.cursor_line();
            if let Some(comparison) = &mut self.line_diff_comparison {
                comparison.cursor_entered = comparison.contains_line(cursor_line);
            }
        } else {
            self.line_diff_comparison = None;
        }
        self.line_diff_reveal_from = self.line_diff_reveal_progress;
        self.line_diff_reveal_target = if expanded { 1.0 } else { 0.0 };
        self.line_diff_reveal_started = (self.animations_enabled()
            && !self.styles.line_diff.reveal_duration.is_zero())
        .then(std::time::Instant::now);
        if self.line_diff_reveal_started.is_none() {
            self.update_line_diff_reveal(std::time::Instant::now());
        }
        self.line_diff_selection = None;
        self.line_diff_selection_dragging = false;
        self.preserve_scroll_for_fold_change();
        self.painted_ime_caret = None;
        self.invalidate_line_geometry_cache();
        self.layout_dirty = true;
        cx.notify();
    }

    fn update_line_diff_reveal(&mut self, now: std::time::Instant) -> bool {
        let fraction = line_diff::preview_reveal_progress(
            self.line_diff_reveal_started,
            self.styles
                .ui
                .spec
                .motion_duration(self.styles.line_diff.reveal_duration),
            now,
        );
        let progress = self.line_diff_reveal_from
            + (self.line_diff_reveal_target - self.line_diff_reveal_from) * fraction;
        if self.line_diff_reveal_progress != progress {
            self.line_diff_reveal_progress = progress;
            self.invalidate_line_geometry_cache();
        }
        if fraction < 1.0 {
            return true;
        }
        self.line_diff_reveal_started = None;
        if self.line_diff_reveal_target == 0.0
            && self.line_diff.hunks.iter().any(|hunk| hunk.expanded)
        {
            let saved = self
                .active_tab_index()
                .and_then(|index| self.tabs[index].history.saved_text.as_deref());
            self.line_diff = line_diff::TextLineDiff::from_saved_text(saved, self.buffer.text());
            self.line_diff_preview_visual_rows.get_mut().clear();
            self.line_diff_preview_data.get_mut().clear();
        }
        false
    }

    pub(crate) fn restore_line_diff_hunk(&mut self, hunk_index: usize, cx: &mut Context<Self>) {
        if self.active_tab_is_read_only() {
            return;
        }
        let Some(index) = self.active_tab_index() else {
            return;
        };
        let Some(saved_text) = self.tabs[index].history.saved_text.as_deref() else {
            self.notify_error(self.t(TextKey::RestoreUnavailable).to_string(), cx);
            return;
        };
        let Some(range) = self
            .line_diff
            .current_byte_range(self.buffer.text(), hunk_index)
        else {
            self.notify_error(self.t(TextKey::RestoreUnavailable).to_string(), cx);
            return;
        };
        let Some(replacement) =
            self.line_diff
                .replacement_for_hunk(saved_text, self.buffer.text(), hunk_index)
        else {
            self.notify_error(self.t(TextKey::RestoreUnavailable).to_string(), cx);
            return;
        };
        self.checkpoint();
        self.queue_non_markdown_line_display_transfer(&range, &replacement);
        self.buffer.replace(range.clone(), &replacement);
        let inserted_end = range.start + replacement.len();
        let map_offset = |offset: usize| {
            if offset <= range.start {
                offset
            } else if offset >= range.end {
                offset
                    .saturating_sub(range.end - range.start)
                    .saturating_add(replacement.len())
            } else {
                inserted_end
            }
        };
        self.cursor.offset = self
            .buffer
            .clamp_grapheme_offset(map_offset(self.cursor.offset));
        self.cursor.anchor = self
            .buffer
            .clamp_grapheme_offset(map_offset(self.cursor.anchor));
        for cursor in &mut self.extra_cursors {
            cursor.offset = self.buffer.clamp_grapheme_offset(map_offset(cursor.offset));
            cursor.anchor = self.buffer.clamp_grapheme_offset(map_offset(cursor.anchor));
        }
        self.clear_marked_ranges();
        self.line_diff_comparison = None;
        self.commit_history_transaction();
        self.refresh_line_diff();
        self.reparse();
        session_store::persist_session(self);
        self.schedule_temp_save_for_active_tab(cx);
        self.schedule_auto_save_for_active_tab(cx);
        cx.notify();
    }

    pub(crate) fn line_diff_preview_lines(
        &self,
        line: usize,
        trailing: bool,
    ) -> Vec<line_diff::LineDiffPreviewLine> {
        let Some(hunk_index) = self.line_diff_preview_hunk_index(line, trailing) else {
            return Vec::new();
        };
        if let Some(lines) = self.line_diff_preview_data.borrow().get(&hunk_index) {
            return lines.clone();
        }
        let saved_text = self
            .active_tab_index()
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| tab.history.saved_text.as_deref());
        saved_text.map_or_else(Vec::new, |saved| {
            let mut lines = self
                .line_diff
                .expanded_saved_preview_lines(saved, hunk_index);
            if self.line_diff.hunks[hunk_index].kind == line_diff::LineDiffKind::Modified {
                let current = self
                    .line_diff
                    .current_comparison_text(self.buffer.text(), hunk_index);
                let old = lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let changes = line_diff::inline_text_changes(&old, &current);
                let mut offset = 0;
                for line in &mut lines {
                    let end = offset + line.text.len();
                    line.changes = changes
                        .iter()
                        .filter_map(|change| {
                            let start = change.saved_range.start.max(offset);
                            let stop = change.saved_range.end.min(end);
                            (start <= stop).then(|| line_diff::InlineDiffChange {
                                saved_range: start - offset..stop - offset,
                                current_range: change.current_range.clone(),
                                kind: change.kind,
                            })
                        })
                        .collect();
                    offset = end + 1;
                }
            }
            lines
        })
    }

    pub(crate) fn line_diff_preview_row_count(&self, line: usize, trailing: bool) -> usize {
        self.line_diff_preview_hunk_index(line, trailing)
            .map(|hunk_index| {
                self.line_diff_preview_visual_rows
                    .borrow()
                    .get(&hunk_index)
                    .copied()
                    .unwrap_or(self.line_diff.hunks[hunk_index].saved_lines.len().max(1))
            })
            .unwrap_or_default()
    }

    pub(crate) fn line_diff_preview_hunk_index(
        &self,
        line: usize,
        trailing: bool,
    ) -> Option<usize> {
        self.line_diff.preview_hunk_index(line, trailing)
    }

    pub(crate) fn dismiss_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        self.pending_close_tab_ids.clear();
        self.restore_tab_after_close(cx);
        cx.notify();
    }

    pub(crate) fn confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog.action {
            DialogAction::CloseTabUnsaved { tab_id } => {
                let found = self
                    .all_tabs_mut()
                    .find(|t| t.id == tab_id)
                    .map(|tab| tab.is_dirty = false)
                    .is_some();
                if found {
                    self.close_tab(&tab_id, cx);
                }
            }
            DialogAction::SaveAndCloseTab { .. } => {
                // Save action is handled separately via save_dialog
            }
            DialogAction::DeletePath { path } => {
                self.delete_path(path, cx);
            }
            DialogAction::DeletePaths { paths } => {
                self.delete_paths_to_trash(&paths, cx);
            }
            DialogAction::FormatWholeDocument => {
                self.format_whole_markdown_document(cx);
            }
            DialogAction::DismissOnly => {}
        }
        // A queued close may already be asking about the next tab; returning to
        // the original tab now would hide the tab that dialog refers to.
        if self.dialog.is_none() {
            self.restore_tab_after_close(cx);
        }
        cx.notify();
    }

    pub(crate) fn save_and_close_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog.action {
            DialogAction::CloseTabUnsaved { ref tab_id }
            | DialogAction::SaveAndCloseTab { ref tab_id } => {
                let tab_id = tab_id.clone();
                let Some(owner) = self.pane_id_for_tab(&tab_id) else {
                    self.pending_close_tab_ids.clear();
                    self.restore_tab_after_close(cx);
                    cx.notify();
                    return;
                };
                let payload = self.with_pane(owner, |editor| {
                    editor.commit_history_transaction();
                    let index = editor.tabs.iter().position(|tab| tab.id == tab_id)?;
                    let snapshot = if editor.active_tab_id.as_deref() == Some(&tab_id) {
                        editor.current_snapshot()
                    } else {
                        editor.tabs[index].snapshot.clone()
                    };
                    let tab = &editor.tabs[index];
                    let text = snapshot.text.clone();
                    Some((
                        tab.path.clone(),
                        snapshot,
                        text,
                        format!("{}.md", tab.title),
                    ))
                });
                let Some((original_path, snapshot, text, default_name)) = payload else {
                    self.pending_close_tab_ids.clear();
                    let path = self
                        .all_tabs()
                        .find(|tab| tab.id == tab_id)
                        .and_then(|tab| tab.path.clone())
                        .unwrap_or_else(|| PathBuf::from(&tab_id));
                    self.notify_document_save_failed(
                        &tab_id,
                        &path,
                        &std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            crate::i18n::runtime::RuntimeText::DocumentUnavailable.to_string(),
                        ),
                        cx,
                    );
                    self.restore_tab_after_close(cx);
                    return;
                };
                #[cfg(not(target_os = "macos"))]
                let title = self.t(crate::i18n::TextKey::SaveFileDialog).to_string();
                cx.spawn(async move |this, cx| {
                    let path = if let Some(path) = original_path.clone() {
                        path
                    } else {
                        #[cfg(target_os = "macos")]
                        let maybe_path = match this.update(cx, |_, cx| {
                            cx.prompt_for_new_path(
                                &std::env::home_dir().unwrap_or_default(),
                                Some(&default_name),
                            )
                        }) {
                            Ok(receiver) => receiver.await.ok().and_then(Result::ok).flatten(),
                            Err(_) => None,
                        };
                        #[cfg(not(target_os = "macos"))]
                        let maybe_path = cx
                            .background_executor()
                            .spawn(
                                async move { helpers::save_file_blocking(&default_name, &title) },
                            )
                            .await;
                        let Some(path) = maybe_path else {
                            this.update(cx, |editor, cx| {
                                editor.pending_close_tab_ids.clear();
                                editor.persist_recovery_for_tab(&tab_id);
                                editor.restore_tab_after_close(cx);
                                cx.notify();
                            })
                            .ok();
                            return;
                        };
                        path
                    };
                    let save = this.update(cx, |_, _| file_ops::DocumentSave::new(path.clone()));
                    let Ok(save) = save else { return };
                    let token = save.clone();
                    let saved_text = text.clone();
                    let result = crate::platform::fs_task::run_write(
                        "save and close",
                        path.clone(),
                        move || save.write(text.as_bytes()),
                    )
                    .await;
                    token.observe_result(&result);
                    this.update(cx, |editor, cx| {
                        if !token.is_latest() || matches!(result, Ok(false)) {
                            editor.pending_close_tab_ids.clear();
                            editor.persist_recovery_for_tab(&tab_id);
                            editor.restore_tab_after_close(cx);
                            cx.notify();
                            return;
                        }
                        if let Err(error) = result {
                            editor.pending_close_tab_ids.clear();
                            editor.notify_document_save_failed(&tab_id, &path, &error, cx);
                            editor.restore_tab_after_close(cx);
                            cx.notify();
                            return;
                        }
                        let Some(owner) = editor.pane_id_for_tab(&tab_id) else {
                            editor.pending_close_tab_ids.clear();
                            editor.restore_tab_after_close(cx);
                            cx.notify();
                            return;
                        };
                        let unchanged = editor.with_pane(owner, |editor| {
                            let Some(index) = editor.tabs.iter().position(|tab| tab.id == tab_id)
                            else {
                                return false;
                            };
                            if editor.tabs[index].path != original_path {
                                return false;
                            }
                            let unchanged = if editor.active_tab_id.as_deref() == Some(&tab_id) {
                                editor.buffer.text() == saved_text
                            } else {
                                editor.tabs[index].snapshot.text == saved_text
                            };
                            if original_path.is_none() {
                                editor.tabs[index].path = Some(path.clone());
                                editor.tabs[index].title = Self::title_for_path(&path);
                                if editor.active_tab_id.as_deref() == Some(&tab_id) {
                                    editor.current_file_path = Some(path.clone());
                                }
                            }
                            editor.tabs[index].history.saved_text = Some(saved_text.clone());
                            editor.refresh_line_diff();
                            if !unchanged {
                                editor.tabs[index].is_dirty = true;
                                return false;
                            }
                            editor.tabs[index].is_dirty = false;
                            editor.tabs[index].set_snapshot(snapshot.clone());
                            editor.clear_temp_file_for_tab(&tab_id);
                            editor.persist_saved_tab_history(&tab_id, &path, &snapshot, cx);
                            true
                        });
                        if !unchanged {
                            editor.pending_close_tab_ids.clear();
                            editor.persist_recovery_for_tab(&tab_id);
                            editor.restore_tab_after_close(cx);
                            cx.notify();
                            return;
                        }
                        editor.close_tab(&tab_id, cx);
                    })
                    .ok();
                })
                .detach();
            }
            DialogAction::DeletePath { .. }
            | DialogAction::DeletePaths { .. }
            | DialogAction::FormatWholeDocument => {
                // No save action for delete
            }
            DialogAction::DismissOnly => {
                // Informational dialog; save action is not applicable.
            }
        }
        cx.notify();
    }

    fn show_save_before_import_dialog(&mut self, cx: &mut Context<Self>) {
        self.show_dialog(
            Dialog {
                title: self
                    .t(crate::i18n::TextKey::SaveCurrentFileFirstTitle)
                    .to_string(),
                message: self
                    .t(crate::i18n::TextKey::SaveCurrentFileFirstMessage)
                    .to_string(),
                save_label: None,
                confirm_label: self.t(crate::i18n::TextKey::Acknowledge).to_string(),
                cancel_label: self.t(crate::i18n::TextKey::Cancel).to_string(),
                is_danger: false,
                action: DialogAction::DismissOnly,
            },
            cx,
        );
    }

    fn insert_pasted_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let normalized = normalize_pasted_newlines(text);
        let markdown_table = if self.active_tab_is_markdown() && self.table_source.is_none() {
            markdown_table_from_tsv(&normalized)
        } else {
            None
        };
        let text = markdown_table.as_deref().unwrap_or(&normalized);
        if text.contains('\n') {
            self.skip_folded_anchor_for_line_break();
        }
        let selection = self.cursor.selection_range();
        self.capture_typing_scroll_guard();
        self.checkpoint();
        if self.has_extra_cursors() {
            self.multi_cursor_insert(text);
        } else {
            if self.table_source.is_some() {
                self.queue_non_markdown_line_display_transfer(&selection, text);
            }
            self.cursor.insert(&mut self.buffer, text);
        }
        self.reparse();
        self.scroll_to_cursor();
        self.pause_blinking(cx);
    }

    fn import_clipboard_resources(
        &mut self,
        item: &ClipboardItem,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<ClipboardPasteOutcome> {
        let mut images: Vec<_> = item
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                ClipboardEntry::Image(image) => Some(image.clone()),
                _ => None,
            })
            .collect();

        if images.len() > 1 {
            images.sort_by_key(|image| match image.format {
                gpui::ImageFormat::Png => 0,
                gpui::ImageFormat::Jpeg => 1,
                gpui::ImageFormat::Webp => 2,
                gpui::ImageFormat::Gif => 3,
                gpui::ImageFormat::Bmp => 4,
                gpui::ImageFormat::Tiff => 5,
                gpui::ImageFormat::Svg => 6,
                gpui::ImageFormat::Ico => 7,
                gpui::ImageFormat::Pnm => 8,
            });
            images.truncate(1);
        }

        let mut file_paths = item
            .text()
            .map(|text| parse_file_urls_from_text(&text))
            .unwrap_or_default();
        file_paths.extend(crate::platform::clipboard::file_paths());
        if images.is_empty() && file_paths.is_empty() {
            return Ok(ClipboardPasteOutcome::NotHandled);
        }

        let Some(current_file) = self.current_file_path.clone() else {
            self.show_save_before_import_dialog(cx);
            return Ok(ClipboardPasteOutcome::Consumed);
        };
        let policy = self.app_settings.attachment_policy();
        let bookmark = self
            .app_settings
            .attachment_external_folder_bookmark
            .clone();
        let source_context = navigation_io::DocumentContext::capture(self);
        let fallback_text = item.text();
        let workspace_root = self.sidebar_root.clone();
        let pane_id = self.current_pane_id();
        let tab_id = self.active_tab_id.clone();
        let cursor_offset = self.cursor.offset;

        cx.spawn(async move |this, cx| {
            let result = crate::platform::fs_task::run_anyhow(
                "import clipboard resources",
                current_file.clone(),
                move || {
                    navigation_io::import_resources(
                        policy,
                        &bookmark,
                        &workspace_root,
                        &current_file,
                        images,
                        file_paths,
                    )
                },
            )
            .await;
            this.update(cx, |editor, cx| {
                editor.with_pane_if_alive(pane_id, |editor| match result {
                    Ok(Some(insertion)) if !insertion.is_empty() => {
                        if source_context.is_current(editor)
                            && editor.active_tab_id == tab_id
                            && editor.cursor.offset == cursor_offset
                        {
                            editor.insert_pasted_text(&insertion, cx);
                        }
                    }
                    Ok(None) => {
                        if source_context.is_current(editor)
                            && editor.active_tab_id == tab_id
                            && editor.cursor.offset == cursor_offset
                            && let Some(text) = fallback_text.as_deref()
                        {
                            editor.insert_pasted_text(text, cx);
                        }
                    }
                    Ok(Some(_)) => {}
                    Err(error) => {
                        let message = format!("{}: {error}", editor.t(TextKey::OperationFailed));
                        editor.notify_error(message, cx);
                    }
                });
            })
            .ok();
        })
        .detach();
        Ok(ClipboardPasteOutcome::Consumed)
    }

    pub(crate) fn import_external_paths_as_attachments(
        &mut self,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        if !self.active_tab_is_markdown() {
            self.open_external_paths_in_tabs(paths, cx);
            return;
        }
        let (markdown_paths, attachment_paths) = split_external_paths(paths);
        if attachment_paths.is_empty() {
            self.open_external_paths_in_tabs(&markdown_paths, cx);
            return;
        }
        if !self.begin_content_edit(cx) {
            self.open_external_paths_in_tabs(paths, cx);
            return;
        }
        let Some(current_file) = self.current_file_path.as_deref() else {
            self.show_save_before_import_dialog(cx);
            return;
        };
        let current_file = current_file.to_path_buf();
        let workspace_root = self.sidebar_root.clone();
        let policy = self.app_settings.attachment_policy();
        let bookmark = self
            .app_settings
            .attachment_external_folder_bookmark
            .clone();
        let source_context = navigation_io::DocumentContext::capture(self);
        let tab_id = self.active_tab_id.clone();
        let pane_id = self.current_pane_id();
        let cursor_offset = self.cursor.offset;
        cx.spawn(async move |this, cx| {
            let result = crate::platform::fs_task::run_anyhow(
                "import dropped attachments",
                current_file.clone(),
                move || {
                    navigation_io::import_resources(
                        policy,
                        &bookmark,
                        &workspace_root,
                        &current_file,
                        Vec::new(),
                        attachment_paths,
                    )
                    .map(Option::unwrap_or_default)
                },
            )
            .await;
            this.update(cx, |editor, cx| {
                editor.with_pane_if_alive(pane_id, |editor| match result {
                    Ok(insertion) if !insertion.is_empty() => {
                        if source_context.is_current(editor)
                            && editor.active_tab_id == tab_id
                            && editor.cursor.offset == cursor_offset
                        {
                            editor.insert_pasted_text(&insertion, cx);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let message = format!("{}: {error}", editor.t(TextKey::OperationFailed));
                        editor.notify_error(message, cx);
                    }
                });
                if editor.focused_pane_id == pane_id && source_context.is_current(editor) {
                    editor.open_external_paths_in_tabs(&markdown_paths, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn capture_workspace_rewrite_context(
        &self,
    ) -> Option<attachments::WorkspaceRewriteContext> {
        None
    }

    pub(crate) fn apply_workspace_link_rewrites(
        &mut self,
        context: Option<attachments::WorkspaceRewriteContext>,
        mappings: &[attachments::PathMapping],
        cx: &mut Context<Self>,
    ) {
        let Some(context) = context else {
            return;
        };
        let rewrites = context.plan(mappings, &self.app_settings.attachment_policy());
        let mut active_changed = false;
        let mut changed = false;
        for rewrite in rewrites {
            let open_tab_index = self.tabs.iter().position(|tab| {
                tab.kind == TabKind::Editor
                    && tab.path.as_deref() == Some(rewrite.new_path.as_path())
            });
            let is_dirty = open_tab_index.is_some_and(|index| self.tabs[index].is_dirty);
            if !is_dirty
                && let Err(error) =
                    attachments::write_text_atomically(&rewrite.new_path, &rewrite.text)
            {
                let message = format!("{}: {error}", self.t(TextKey::FileOperationFailed));
                self.notify_error(message, cx);
                continue;
            }

            if let Some(index) = open_tab_index {
                self.tabs[index].set_snapshot_text(rewrite.text.clone());
                self.tabs[index].snapshot.cursor_offset = self.tabs[index]
                    .snapshot
                    .cursor_offset
                    .min(rewrite.text.len());
                self.tabs[index].snapshot.cursor_anchor = self.tabs[index]
                    .snapshot
                    .cursor_anchor
                    .min(rewrite.text.len());
                if self.active_tab_id.as_deref() == Some(self.tabs[index].id.as_str()) {
                    self.commit_history_transaction();
                    self.checkpoint();
                    let old_len = self.buffer.len();
                    self.buffer.replace(0..old_len, &rewrite.text);
                    self.cursor.offset = self.cursor.offset.min(self.buffer.len());
                    self.cursor.anchor = self.cursor.anchor.min(self.buffer.len());
                    for cursor in &mut self.extra_cursors {
                        cursor.offset = cursor.offset.min(self.buffer.len());
                        cursor.anchor = cursor.anchor.min(self.buffer.len());
                    }
                    self.commit_history_transaction();
                    active_changed = true;
                }
            }
            changed = true;
        }

        if active_changed {
            self.reparse();
        }
        if changed {
            self.invalidate_info_panel_cache();
            session_store::persist_session(self);
            cx.notify();
        }
    }

    fn cursor_states_with_primary_flag(&self) -> Vec<(Cursor, bool)> {
        let mut states = Vec::with_capacity(1 + self.extra_cursors.len());
        states.push((self.cursor, true));
        states.extend(
            self.extra_cursors
                .iter()
                .copied()
                .map(|cursor| (cursor, false)),
        );
        states
    }

    fn restore_cursor_states(&mut self, states: Vec<(Cursor, bool)>) {
        self.extra_cursors.clear();
        for (cursor, is_primary) in states {
            if is_primary {
                self.cursor = cursor;
            } else {
                self.extra_cursors.push(cursor);
            }
        }
        self.dedup_cursors();
    }

    fn adjust_offset_for_line_prefix_change(
        offset: usize,
        line_start: usize,
        removed: usize,
        inserted: usize,
    ) -> usize {
        if offset < line_start {
            return offset;
        }

        let removed_end = line_start.saturating_add(removed);
        if offset <= line_start {
            return line_start.saturating_add(inserted);
        }
        if removed > 0 && offset <= removed_end {
            return line_start.saturating_add(inserted);
        }

        if inserted >= removed {
            offset.saturating_add(inserted - removed)
        } else {
            offset.saturating_sub(removed - inserted)
        }
    }

    fn line_span_for_range(&self, range: Range<usize>) -> (usize, usize) {
        let (start_line, _) = self.buffer.offset_to_line_col(range.start);
        let end_anchor = range
            .end
            .saturating_sub(usize::from(range.end > range.start));
        let (end_line, _) = self.buffer.offset_to_line_col(end_anchor);
        (start_line, end_line)
    }

    fn unordered_list_display_marker_for_line(&self, line_content: &str) -> &'static str {
        let leading_ws = line_content.len() - line_content.trim_start_matches([' ', '\t']).len();
        let marker_cycle = &self.styles.editor.editor_unordered_list_marker_cycle;
        let level = leading_ws / 2;
        marker_cycle[level % marker_cycle.len()]
    }

    pub(crate) fn apply_list_display_styles(
        &self,
        _line_content: &str,
        decoration: &LineDecoration,
        _display_text: &mut String,
        prefix_collapsed: bool,
    ) {
        if !prefix_collapsed || decoration.block_type != BlockType::UnorderedList {
            return;
        }
    }

    fn resolved_list_indent_widths(&self, line_indices: &[usize]) -> Vec<(usize, usize)> {
        let mut current_width = 2;
        let mut resolved = Vec::with_capacity(line_indices.len());

        for &line in line_indices {
            if let Some(width) = self.list_indent_width_for_line(line) {
                current_width = width;
            }
            resolved.push((line, current_width));
        }

        resolved
    }

    pub(crate) fn collect_line_indices_for_block_indent(&self) -> (Vec<usize>, bool, bool) {
        let mut lines = Vec::new();
        let mut has_selection = false;
        let mut has_list_line = false;

        for (offset, anchor) in self.all_cursor_ranges() {
            let range = offset.min(anchor)..offset.max(anchor);
            if range.is_empty() {
                let line = self.buffer.offset_to_line_col(offset).0;
                if self.active_tab_is_non_markdown_text() || self.source_mode {
                    lines.push(line);
                    has_list_line |= self.list_indent_width_for_line(line).is_some();
                } else if self.list_indent_width_for_line(line).is_some() {
                    lines.push(line);
                    has_list_line = true;
                }
                continue;
            }

            has_selection = true;
            let (start_line, end_line) = self.line_span_for_range(range);
            for line in start_line..=end_line {
                has_list_line |= self.list_indent_width_for_line(line).is_some();
                lines.push(line);
            }
        }

        lines.sort_unstable();
        lines.dedup();
        (lines, has_selection, has_list_line)
    }

    /// Offset a line's indentation starts at: after any `>` prefix, so indenting
    /// a quoted list moves the list rather than the quote.
    fn line_indent_start(&self, line: usize) -> usize {
        if self.active_tab_is_non_markdown_text() {
            return self.buffer.line_start(line);
        }
        let quote_len = markdown::blockquote_prefix_len(self.buffer.line_content(line));
        self.buffer.line_start(line) + quote_len
    }

    /// Indent spaces available to strip from `line`, capped at `max_spaces`.
    fn leading_indent_spaces(&self, line: usize, max_spaces: usize) -> usize {
        let content = self.buffer.line_content(line);
        content[markdown::blockquote_prefix_len(content)..]
            .bytes()
            .take(max_spaces)
            .take_while(|&byte| byte == b' ')
            .count()
    }

    pub(crate) fn indent_line_indices(&mut self, line_indices: &[usize], spaces: &str) {
        if line_indices.is_empty() || spaces.is_empty() {
            return;
        }

        let folded = self.active_tab_is_non_markdown_text().then(|| {
            let edits = line_indices
                .iter()
                .map(|&line| {
                    let start = self.buffer.line_start(line);
                    (start..start, spaces.len())
                })
                .collect::<Vec<_>>();
            (self.snapshot_folded_anchor_offsets(), edits)
        });
        let inserted = spaces.len();
        let mut cursor_states = self.cursor_states_with_primary_flag();
        for &line in line_indices {
            let indent_start = self.line_indent_start(line);
            self.buffer.insert(indent_start, spaces);
            for (cursor, _) in &mut cursor_states {
                cursor.offset = Self::adjust_offset_for_line_prefix_change(
                    cursor.offset,
                    indent_start,
                    0,
                    inserted,
                )
                .min(self.buffer.len());
                cursor.anchor = Self::adjust_offset_for_line_prefix_change(
                    cursor.anchor,
                    indent_start,
                    0,
                    inserted,
                )
                .min(self.buffer.len());
            }
        }

        self.restore_cursor_states(cursor_states);
        if let Some((anchors, edits)) = folded {
            self.pending_line_display_transfer = None;
            self.remap_folded_anchor_offsets(anchors, &edits);
        }
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(crate) fn indent_line_indices_with_widths(&mut self, line_widths: &[(usize, usize)]) {
        if line_widths.is_empty() {
            return;
        }

        let mut cursor_states = self.cursor_states_with_primary_flag();
        for &(line, width) in line_widths {
            if width == 0 {
                continue;
            }

            let indent_start = self.line_indent_start(line);
            let spaces = " ".repeat(width);
            self.buffer.insert(indent_start, &spaces);
            for (cursor, _) in &mut cursor_states {
                cursor.offset = Self::adjust_offset_for_line_prefix_change(
                    cursor.offset,
                    indent_start,
                    0,
                    width,
                )
                .min(self.buffer.len());
                cursor.anchor = Self::adjust_offset_for_line_prefix_change(
                    cursor.anchor,
                    indent_start,
                    0,
                    width,
                )
                .min(self.buffer.len());
            }
        }

        self.restore_cursor_states(cursor_states);
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(crate) fn unindent_line_indices(&mut self, line_indices: &[usize], max_spaces: usize) {
        if line_indices.is_empty() || max_spaces == 0 {
            return;
        }

        let folded = self.active_tab_is_non_markdown_text().then(|| {
            let edits = line_indices
                .iter()
                .filter_map(|&line| {
                    let start = self.buffer.line_start(line);
                    let strip = code_commands::code_unindent_width(
                        self.buffer.line_content(line),
                        max_spaces,
                    );
                    (strip > 0).then_some((start..start + strip, 0))
                })
                .collect::<Vec<_>>();
            (self.snapshot_folded_anchor_offsets(), edits)
        });
        let mut cursor_states = self.cursor_states_with_primary_flag();
        for &line in line_indices {
            let strip = if self.active_tab_is_non_markdown_text() {
                code_commands::code_unindent_width(self.buffer.line_content(line), max_spaces)
            } else {
                self.leading_indent_spaces(line, max_spaces)
            };
            if strip == 0 {
                continue;
            }

            let indent_start = self.line_indent_start(line);
            self.buffer.replace(indent_start..indent_start + strip, "");
            for (cursor, _) in &mut cursor_states {
                cursor.offset = Self::adjust_offset_for_line_prefix_change(
                    cursor.offset,
                    indent_start,
                    strip,
                    0,
                )
                .min(self.buffer.len());
                cursor.anchor = Self::adjust_offset_for_line_prefix_change(
                    cursor.anchor,
                    indent_start,
                    strip,
                    0,
                )
                .min(self.buffer.len());
            }
        }

        self.restore_cursor_states(cursor_states);
        if let Some((anchors, edits)) = folded {
            self.pending_line_display_transfer = None;
            self.remap_folded_anchor_offsets(anchors, &edits);
        }
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(crate) fn unindent_line_indices_with_widths(&mut self, line_widths: &[(usize, usize)]) {
        if line_widths.is_empty() {
            return;
        }

        let mut cursor_states = self.cursor_states_with_primary_flag();
        for &(line, width) in line_widths {
            if width == 0 {
                continue;
            }

            let strip = self.leading_indent_spaces(line, width);
            if strip == 0 {
                continue;
            }

            let indent_start = self.line_indent_start(line);
            self.buffer.replace(indent_start..indent_start + strip, "");
            for (cursor, _) in &mut cursor_states {
                cursor.offset = Self::adjust_offset_for_line_prefix_change(
                    cursor.offset,
                    indent_start,
                    strip,
                    0,
                )
                .min(self.buffer.len());
                cursor.anchor = Self::adjust_offset_for_line_prefix_change(
                    cursor.anchor,
                    indent_start,
                    strip,
                    0,
                )
                .min(self.buffer.len());
            }
        }

        self.restore_cursor_states(cursor_states);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn multi_cursor_selected_texts(&self) -> Vec<String> {
        self.cursor_states_with_primary_flag()
            .into_iter()
            .filter_map(|(cursor, _)| {
                let range = cursor.selection_range();
                (!range.is_empty()).then(|| self.buffer.text()[range].to_string())
            })
            .collect()
    }

    fn apply_multi_cursor_paste_segments(&mut self, segments: &[String]) {
        if self.source_mode {
            self.apply_source_paste_segments(segments);
            return;
        }
        if self.active_tab_is_non_markdown_text() {
            let plans = source_input::segmented_insert_plans(
                &self.buffer,
                self.cursor_states_with_primary_flag(),
                segments,
            )
            .into_iter()
            .map(|(plan, primary)| (edit_plans::Edit::new(plan.range, plan.text), primary))
            .collect();
            self.pending_line_display_transfer = None;
            self.apply_cursor_plans(plans);
            return;
        }
        let cursor_states = self.cursor_states_with_primary_flag();
        if cursor_states.len() != segments.len() {
            return;
        }

        let mut edits = Vec::with_capacity(cursor_states.len());
        let mut resolved: Vec<_> = cursor_states
            .into_iter()
            .zip(segments.iter().cloned())
            .map(|((cursor, is_primary), text)| (cursor, is_primary, text))
            .collect();
        resolved.sort_by(|left, right| {
            let left_start = left.0.selection_range().start;
            let right_start = right.0.selection_range().start;
            right_start.cmp(&left_start)
        });

        for (cursor, is_primary, text) in resolved {
            let range = cursor.selection_range();
            let start = range.start;
            let replaced_len = range.end.saturating_sub(range.start);
            self.buffer.replace(range, &text);
            edits.push(MultiCursorResolvedEdit {
                start,
                cursor_after: start + text.len(),
                delta: text.len() as isize - replaced_len as isize,
                is_primary,
                ordered_list_update: None,
            });
        }

        self.apply_multi_cursor_resolved_edits(edits);
    }

    /// Any overlay that owns the pointer while it is open, so window-level
    /// capture handlers must not act on what is painted underneath it.

    pub(crate) fn render_dialog(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        use gpui::{CursorStyle, FontWeight, MouseButton, SharedString, div, prelude::*, px};

        let ds = &self.styles.dialog;
        let backdrop_color = ds.dialog_backdrop_color;

        let Some(ref dialog) = self.dialog else {
            return div().into_any_element();
        };

        let confirm_label = SharedString::from(dialog.confirm_label.clone());
        let cancel_label = SharedString::from(dialog.cancel_label.clone());
        let has_cancel = !dialog.cancel_label.is_empty();
        let save_label = dialog
            .save_label
            .as_ref()
            .map(|s| SharedString::from(s.clone()));
        let has_save = save_label.is_some();
        let save_btn_bg = ds.dialog_btn_primary_bg;
        let save_btn_text = ds.dialog_btn_primary_text_color;
        let secondary_bg = ds.dialog_btn_secondary_bg;
        let secondary_text = ds.dialog_btn_secondary_text_color;

        div()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(backdrop_color)
            .cursor(CursorStyle::Arrow)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_move(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .on_scroll(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(
                crate::ui::surface::surface(&self.styles.dialog_surface(), 1.0)
                    .w(px(self.scaled(self.styles.dialog_width())))
                    .px(px(self.scaled(ds.dialog_padding_x_px)))
                    .py(px(self.scaled(ds.dialog_padding_y_px)))
                    .flex()
                    .flex_col()
                    .gap(px(self.scaled(ds.dialog_gap_px)))
                    .child(
                        div()
                            .text_size(px(self.scaled(ds.dialog_title_font_size_px)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ds.dialog_title_text_color)
                            .child(SharedString::from(dialog.title.clone())),
                    )
                    .child(
                        div()
                            .id("dialog-message")
                            .max_h(px(self.scaled(320.0)))
                            .overflow_y_scroll()
                            .text_size(px(self.scaled(ds.dialog_message_font_size_px)))
                            .text_color(ds.dialog_message_text_color)
                            .child(SharedString::from(dialog.message.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(self.scaled(ds.dialog_btn_gap_px)))
                            .when(has_cancel, |this| {
                                this.child(
                                    crate::ui::button::button(
                                        "dialog-cancel",
                                        self.styles.dialog_button(
                                            secondary_bg,
                                            secondary_text,
                                            ds.dialog_btn_secondary_hover_bg,
                                        ),
                                        Default::default(),
                                        self.ui_scale,
                                    )
                                    .child(cancel_label)
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.dismiss_dialog(cx);
                                        },
                                    )),
                                )
                            })
                            .child(
                                crate::ui::button::button(
                                    "dialog-confirm",
                                    self.styles.dialog_button(
                                        secondary_bg,
                                        secondary_text,
                                        ds.dialog_btn_secondary_hover_bg,
                                    ),
                                    Default::default(),
                                    self.ui_scale,
                                )
                                .child(confirm_label)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.confirm_dialog(cx);
                                    },
                                )),
                            )
                            .when(has_save, |this| {
                                this.child(
                                    crate::ui::button::button(
                                        "dialog-save",
                                        self.styles.dialog_button(
                                            save_btn_bg,
                                            save_btn_text,
                                            ds.dialog_btn_primary_hover_bg,
                                        ),
                                        Default::default(),
                                        self.ui_scale,
                                    )
                                    .child(save_label.unwrap_or_default())
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.save_and_close_dialog(cx);
                                        },
                                    )),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    // ── Cursor blink ────────────────────────────────────────────────

    pub(crate) fn next_blink_epoch(&mut self) -> usize {
        self.blink_epoch += 1;
        self.blink_epoch
    }

    pub(crate) fn pause_cursor_blinking(&mut self, cx: &mut Context<Self>) {
        self.sync_line_diff_comparison_cursor(cx);
        self.reconcile_folded_cursors();
        self.schedule_fold_ime_cancellation(cx);
        self.next_blink_epoch();
        cx.notify();
    }

    pub(crate) fn pause_blinking(&mut self, cx: &mut Context<Self>) {
        self.format_table_source_after_edit();
        self.commit_history_transaction();
        self.schedule_temp_save_for_active_tab(cx);
        self.schedule_auto_save_for_active_tab(cx);
        self.pause_cursor_blinking(cx);
    }

    // ── Shared utilities ────────────────────────────────────────────

    pub(crate) fn reparse(&mut self) {
        self.reparse_with_source_context(false);
    }

    pub(crate) fn refresh_line_diff(&mut self) {
        self.line_diff_dirty = true;
        self.refresh_line_diff_if_needed();
    }

    fn sync_line_diff_comparison_cursor(&mut self, cx: &mut Context<Self>) {
        let cursor_line = self.cursor_line();
        let old_selection = self.line_diff_selection.is_some();
        let Some(comparison) = &mut self.line_diff_comparison else {
            return;
        };
        if old_selection || comparison.contains_line(cursor_line) {
            comparison.cursor_entered = true;
        } else if comparison.cursor_entered
            && let Some(index) = self.line_diff.hunks.iter().position(|hunk| hunk.expanded)
        {
            self.toggle_line_diff_hunk(index, cx);
        }
    }

    fn refresh_line_diff_if_needed(&mut self) {
        let active_tab_id = self.active_tab_id.clone();
        if !self.line_diff_dirty && self.line_diff_tab_id == active_tab_id {
            return;
        }
        let mut diff = self
            .active_tab_index()
            .and_then(|index| self.tabs.get(index))
            .filter(|tab| {
                tab.kind == TabKind::Editor
                    && tab
                        .file_kind
                        .as_ref()
                        .is_some_and(FileKind::supports_text_buffer)
            })
            .map(|tab| {
                line_diff::TextLineDiff::from_saved_text(
                    tab.history.saved_text.as_deref(),
                    self.buffer.text(),
                )
            })
            .unwrap_or_default();
        let saved = self
            .active_tab_index()
            .and_then(|index| self.tabs[index].history.saved_text.as_deref());
        if self.line_diff_tab_id != active_tab_id
            || self
                .line_diff_comparison
                .as_ref()
                .is_some_and(|comparison| saved != Some(comparison.saved_text.as_str()))
        {
            self.line_diff_comparison = None;
        }
        let retained_index = self
            .line_diff_comparison
            .as_mut()
            .map(|comparison| comparison.update(self.buffer.text(), &mut diff));
        if let Some(index) = retained_index
            && let Some(selection) = &mut self.line_diff_selection
        {
            selection.hunk_index = index;
        }
        self.line_diff = diff;
        self.line_diff_areas.clear();
        self.line_diff_restore_areas.clear();
        self.line_diff_selection_layouts.clear();
        if retained_index.is_none() {
            self.line_diff_reveal_started = None;
            self.line_diff_reveal_progress = 1.0;
            self.line_diff_reveal_from = 0.0;
            self.line_diff_reveal_target = 1.0;
            self.line_diff_selection = None;
            self.line_diff_selection_dragging = false;
        }
        self.line_diff_hovered_hunk = None;
        self.line_diff_preview_visual_rows.get_mut().clear();
        self.line_diff_preview_data.get_mut().clear();
        self.line_diff_tab_id = active_tab_id;
        self.line_diff_dirty = false;
    }

    /// Only validated Source batches may retain the scanner prefix without a
    /// presentation transfer. Other buffer replacements still clear it safely.
    pub(super) fn reparse_with_source_context(&mut self, preserve_source_context: bool) {
        self.refresh_line_diff_if_needed();
        if let Some(index) = self.active_tab_index() {
            self.tabs[index].heading_title_cache.get_mut().take();
        }
        self.clear_occurrence_reveal();
        self.document_mode_scroll_anchor = None;
        self.fold_scroll_guard = None;
        let search_presentation_was_active =
            self.search_visible && self.search_current_index.is_some();
        self.reconcile_table_source_edits();
        if self
            .table_source
            .as_ref()
            .is_some_and(|source| !source.valid_for(&self.buffer))
        {
            self.table_source = None;
            self.pending_line_display_transfer = None;
            self.clear_active_tab_layout_cache();
        }
        if self
            .pending_code_fence
            .as_ref()
            .is_some_and(|(line, text)| {
                *line >= self.buffer.line_count() || self.buffer.line_content(*line) != text
            })
        {
            self.pending_code_fence = None;
        }
        self.line_drag = None;
        self.line_drag_scroll_task = None;
        self.line_drop_flash = None;
        self.line_drop_flash_task = None;
        let reparse_started = Instant::now();
        let file_kind = self
            .active_file_kind()
            .unwrap_or(&FileKind::Markdown)
            .clone();
        let canonical_source = self
            .source_syntax_context
            .get_mut()
            .markdown_decorations
            .take();
        let source_presentation = if self.source_mode && file_kind.is_markdown() {
            Some(canonical_source.map_or_else(Vec::new, |canonical| {
                std::mem::replace(&mut self.decorations, canonical)
            }))
        } else {
            if let Some(canonical) = canonical_source {
                // Lazy chunks remain parsed when leaving Source. Restore their
                // rich metadata too, not just the newly parsed viewport rows.
                self.decorations = canonical;
            }
            None
        };
        let mut source_parsed_range = 0..self.buffer.line_count();
        let pending_line_display_transfer = self.pending_line_display_transfer.take();
        // A decoration fallback may replace every row without invalidating an indexable local edit.
        let preserve_outline = file_kind.is_markdown()
            && (self.source_mode || self.uses_lazy_markdown_decorations())
            && pending_line_display_transfer.is_some();
        let preserved_outline_index = if preserve_outline {
            self.markdown_outline_index.get_mut().take()
        } else {
            None
        };
        let preserved_outline_task = if preserve_outline {
            self.markdown_outline_build_task.take()
        } else {
            None
        };
        if pending_line_display_transfer.is_none() && !preserve_source_context {
            self.source_syntax_context.get_mut().clear();
        }
        let source_projection_transfer = source_presentation.as_ref().and_then(|_| {
            pending_line_display_transfer
                .as_ref()
                .map(|transfer| PendingLineDisplayTransfer {
                    cached_lines: Vec::new(),
                    folded_anchor_offsets: Vec::new(),
                    folded_image_anchor_offsets: Vec::new(),
                    fit_width_image_anchor_offsets: Vec::new(),
                    ..*transfer
                })
        });
        if let Some(transfer) = pending_line_display_transfer.as_ref() {
            self.remap_folded_lines_after_transfer(transfer);
            self.remap_outline_positions_after_transfer(transfer);
        }
        let stable_layout_candidates = pending_line_display_transfer
            .as_ref()
            .filter(|_| file_kind.is_markdown())
            .map(|transfer| {
                transfer
                    .cached_lines
                    .iter()
                    .enumerate()
                    .filter_map(|(line, info)| {
                        if info.is_none()
                            || (transfer.start_line..transfer.old_end_line_exclusive)
                                .contains(&line)
                        {
                            return None;
                        }
                        let context = stable_markdown_layout_context(&self.decorations, line)?;
                        let new_line = shift_line_after_transfer(
                            line,
                            transfer.start_line,
                            transfer.old_end_line_exclusive,
                            transfer.new_end_line_exclusive,
                        );
                        Some((line, new_line, context))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Some(transfer) = pending_line_display_transfer.as_ref() {
            self.shift_active_code_block_display_overrides(transfer);
        }
        if self.uses_sparse_line_geometry()
            && let Some(transfer) = pending_line_display_transfer.as_ref()
        {
            let old_line_count = transfer
                .old_end_line_exclusive
                .saturating_sub(transfer.start_line);
            let new_line_count = transfer
                .new_end_line_exclusive
                .saturating_sub(transfer.start_line);
            if old_line_count != new_line_count {
                self.line_geometry_cache.borrow_mut().sparse.splice_lines(
                    transfer.start_line,
                    transfer.old_end_line_exclusive,
                    transfer.new_end_line_exclusive,
                    self.buffer.line_count(),
                    self.line_height_for_block(&BlockType::Normal) as f64,
                );
            }
        }
        // A parser fallback can discard syntax caches, not the mapped height estimates.
        let preserved_sparse_geometry = (self.uses_sparse_line_geometry()
            && pending_line_display_transfer.is_some())
        .then(|| std::mem::take(&mut self.line_geometry_cache.borrow_mut().sparse));
        // Take (don't just clear) the current shaping cache. When a transfer is
        // applied below it is restored from the transfer's own snapshot; when no
        // transfer exists we restore this snapshot as-is if the line count is
        // unchanged, so reparses triggered without a queued transfer (e.g. the
        // second reparse after ordered-list renumbering) do not force the next
        // prepaint to re-shape the entire document.
        let preserved_line_display_info = self.take_line_display_info();
        // Equal-length edits invalidate search offsets too. Never let a sliced
        // scan resume at its old suffix after this document has changed.
        self.cancel_search_scan();
        self.search_matches.clear();
        self.search_current_index = None;
        self.workspace_search_highlight_path = None;
        self.workspace_search_highlight_ranges.clear();
        self.workspace_search_highlight_current_index = None;
        let decorations_started = Instant::now();
        if file_kind.is_markdown() && self.table_source.is_some() {
            self.lazy_markdown_decorations = None;
            let decorations = self
                .table_source
                .as_ref()
                .unwrap()
                .decorations(&self.buffer);
            self.set_decorations(decorations);
        } else if file_kind.is_markdown()
            && let Some((line, _)) = &self.pending_code_fence
        {
            self.set_decorations(markdown::parse_decorations_with_pending_fence(
                self.buffer.text(),
                *line,
            ));
        } else {
            // Unified decoration pipeline for markdown / text / code tabs:
            // apply the cheapest sound incremental strategy for the queued
            // edit, falling back to a full parse via
            // `parse_decorations_for_file_kind` (the single full-parse entry
            // point for every file kind).
            let incremental_applied = match (&file_kind, pending_line_display_transfer.as_ref()) {
                (FileKind::Text, Some(transfer)) => {
                    transfer.apply_plain_decoration_transfer(&mut self.decorations);
                    self.invalidate_line_geometry_cache();
                    true
                }
                (FileKind::Markdown, Some(transfer))
                    if transfer.markdown_plain_decoration_transfer =>
                {
                    transfer.apply_plain_decoration_transfer(&mut self.decorations);
                    if let Some(lazy) = self.lazy_markdown_decorations.as_mut() {
                        if lazy.line_count != self.buffer.line_count() {
                            lazy.resize_after_structural_edit(
                                self.buffer.line_count(),
                                transfer.start_line,
                                transfer.old_end_line_exclusive,
                                transfer.new_end_line_exclusive,
                            );
                        }
                        lazy.invalidate_range(
                            transfer.dirty_start_line..transfer.dirty_end_line_exclusive,
                        );
                    }
                    source_parsed_range = transfer.start_line..transfer.new_end_line_exclusive;
                    self.invalidate_line_geometry_cache();
                    true
                }
                (FileKind::Markdown, Some(transfer)) => {
                    if !self.uses_lazy_markdown_decorations()
                        && let Ok(parsed_range) =
                            self.try_incremental_markdown_decorations(transfer)
                    {
                        source_parsed_range = parsed_range;
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if !incremental_applied {
                let force_full_markdown_reparse = pending_line_display_transfer
                    .as_ref()
                    .is_some_and(|transfer| transfer.force_full_markdown_reparse);
                if file_kind.is_markdown()
                    && should_use_lazy_markdown_reparse(
                        self.buffer.line_count(),
                        force_full_markdown_reparse,
                    )
                {
                    let cursor_line = self.cursor_line();
                    let parse_range = pending_line_display_transfer
                        .as_ref()
                        .map(|transfer| {
                            transfer.dirty_start_line
                                ..transfer
                                    .dirty_end_line_exclusive
                                    .max(transfer.dirty_start_line + 1)
                        })
                        .unwrap_or_else(|| {
                            cursor_line.saturating_sub(LARGE_MARKDOWN_CHUNK_LINES)
                                ..cursor_line.saturating_add(LARGE_MARKDOWN_CHUNK_LINES + 1)
                        });
                    if self.lazy_markdown_decorations.is_none()
                        || pending_line_display_transfer.is_none()
                    {
                        // Without an edit mapping, even equal line counts cannot
                        // prove that cached chunks or fence spans still belong here.
                        self.reset_lazy_markdown_decorations();
                    } else if self.decorations.len() != self.buffer.line_count()
                        && let Some(transfer) = pending_line_display_transfer.as_ref()
                    {
                        transfer.apply_plain_decoration_transfer(&mut self.decorations);
                        if let Some(lazy) = self.lazy_markdown_decorations.as_mut() {
                            lazy.resize_after_structural_edit(
                                self.buffer.line_count(),
                                transfer.start_line,
                                transfer.old_end_line_exclusive,
                                transfer.new_end_line_exclusive,
                            );
                        }
                    }
                    if let Some(lazy) = self.lazy_markdown_decorations.as_mut() {
                        lazy.invalidate_range(parse_range.clone());
                    }
                    source_parsed_range = self
                        .ensure_lazy_markdown_decorations(parse_range)
                        .unwrap_or(0..0);
                } else {
                    self.set_decorations(parse_decorations_for_file_kind(
                        self.buffer.text(),
                        &file_kind,
                    ));
                    if file_kind.is_markdown()
                        && self.buffer.line_count() >= LARGE_MARKDOWN_MIN_LINES
                    {
                        self.lazy_markdown_decorations = Some(LazyMarkdownDecorations {
                            line_count: self.buffer.line_count(),
                            parsed_chunks: vec![
                                true;
                                self.buffer
                                    .line_count()
                                    .div_ceil(LARGE_MARKDOWN_CHUNK_LINES)
                            ],
                            fenced_code_spans: None,
                        });
                    }
                }
            }
        }
        if let Some(geometry) = preserved_sparse_geometry {
            self.line_geometry_cache.borrow_mut().sparse = geometry;
            self.invalidate_line_geometry_cache();
        }
        if file_kind.is_markdown() {
            fold::decorate_empty_front_matter(&self.buffer, &mut self.decorations);
        }
        let outline_started = Instant::now();
        if let Some(index) = preserved_outline_index {
            *self.markdown_outline_index.get_mut() = Some(index);
        }
        if let Some(task) = preserved_outline_task {
            self.markdown_outline_build_task = Some(task);
        }
        if file_kind.is_markdown() && (self.source_mode || self.uses_lazy_markdown_decorations()) {
            self.markdown_outline_epoch = self.markdown_outline_epoch.wrapping_add(1);
            self.outline_headings_cache_dirty.set(true);
            if let Some(transfer) = pending_line_display_transfer.as_ref() {
                if let Some(index) = self.markdown_outline_index.borrow_mut().as_mut() {
                    index.update_after_edit(
                        &self.buffer,
                        transfer.start_line,
                        transfer.old_end_line_exclusive,
                        transfer.new_end_line_exclusive,
                    );
                }
            } else {
                self.markdown_outline_index.borrow_mut().take();
                self.markdown_outline_build_task = None;
            }
            self.invalidate_outline_layout_cache();
        }
        let line_display_started = Instant::now();
        // Restore the per-line shaping cache from the queued transfer whenever one
        // exists. For markdown this now also applies on the full-parse path: the
        // decorations are re-parsed for correctness, but unchanged lines outside
        // the computed dirty range keep their cached shaping, so the next prepaint
        // stays windowed instead of re-shaping the entire document on every
        // keystroke. Edits with non-local effects (reference/footnote definitions,
        // fence toggles) do not queue a transfer and still fall back to a full
        // re-layout.
        if let Some(mut transfer) = pending_line_display_transfer {
            let retained = stable_layout_candidates
                .into_iter()
                .filter_map(|(old_line, new_line, context)| {
                    if stable_markdown_layout_context(&self.decorations, new_line).as_ref()
                        != Some(&context)
                    {
                        return None;
                    }
                    transfer
                        .cached_lines
                        .get_mut(old_line)?
                        .take()
                        .map(|info| (new_line, info))
                })
                .collect::<Vec<_>>();
            let mut layout = transfer.apply(self.buffer.line_count());
            restore_stable_layout_lines(&mut layout, retained);
            self.set_line_display_info(layout);
        } else if preserved_line_display_info.len() == self.buffer.line_count()
            && !preserved_line_display_info.is_empty()
        {
            // No transfer was queued, but the edit that triggered this reparse
            // (typically in-place ordered-list renumbering) did not change the
            // line count. Reuse the prior shaping cache so the next prepaint
            // stays windowed; the visible lines are re-shaped each frame anyway,
            // and any offscreen line whose decoration changed converges when it
            // next scrolls into view.
            self.set_line_display_info(preserved_line_display_info);
        }
        if search_presentation_was_active {
            // Search expansion belongs to the old source snapshot. Transferred
            // offscreen layouts must not retain its source maps or row heights.
            self.invalidate_search_presentation();
        }
        if let Some(previous) = source_presentation {
            // All geometry and paint consumers see the same projection; only the
            // parser uses canonical rich-block metadata, never a whole-frame clone.
            let presentation = source_markdown_presentation(
                previous,
                &self.decorations,
                source_projection_transfer.as_ref(),
                source_parsed_range,
            );
            self.source_syntax_context.get_mut().markdown_decorations =
                Some(std::mem::replace(&mut self.decorations, presentation));
            self.invalidate_line_geometry_cache();
        }
        self.prune_invalid_folded_sections();
        if self.collapsed_front_matter_range().is_some() {
            self.invalidate_line_display_info_for_line(0);
        }
        let finalize_started = Instant::now();
        self.retain_valid_active_code_block_display_overrides();
        self.layout_dirty = true;
        self.invalidate_info_panel_cache();
        if let Some(bench) = self.large_document_frame_bench.as_mut() {
            bench
                .reparse_prepare_times
                .push(decorations_started.duration_since(reparse_started));
            bench
                .reparse_decorations_times
                .push(outline_started.duration_since(decorations_started));
            bench
                .reparse_outline_times
                .push(line_display_started.duration_since(outline_started));
            bench
                .reparse_line_display_times
                .push(finalize_started.duration_since(line_display_started));
            bench
                .reparse_finalize_times
                .push(finalize_started.elapsed());
        }
    }

    fn shift_active_code_block_display_overrides(&mut self, transfer: &PendingLineDisplayTransfer) {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return;
        };
        let Some(overrides) = self.code_block_display_overrides.get_mut(&tab_id) else {
            return;
        };
        let mut shifted = HashMap::with_capacity(overrides.len());
        for (line, state) in std::mem::take(overrides) {
            let line = shift_line_after_transfer(
                line,
                transfer.start_line,
                transfer.old_end_line_exclusive,
                transfer.new_end_line_exclusive,
            );
            shifted.insert(line, state);
        }
        *overrides = shifted;
    }

    fn retain_valid_active_code_block_display_overrides(&mut self) {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return;
        };
        let source = self.source_syntax_context.borrow();
        let decorations = source
            .markdown_decorations
            .as_deref()
            .unwrap_or(&self.decorations);
        let is_code = |line: usize| {
            matches!(
                decorations
                    .get(line)
                    .map(|decoration| &decoration.block_type),
                Some(BlockType::CodeBlock | BlockType::CodeBlockFence)
            )
        };
        let table_source_start = self
            .table_source
            .as_ref()
            .map(|source| source.start_line(&self.buffer));
        if let Some(overrides) = self.code_block_display_overrides.get_mut(&tab_id) {
            overrides.retain(|line, _| {
                Some(*line) == table_source_start
                    || (is_code(*line) && (*line == 0 || !is_code(*line - 1)))
            });
        }
    }

    pub(crate) fn code_block_display_override(
        &self,
        start_line: usize,
    ) -> CodeBlockDisplayOverride {
        self.active_tab_id
            .as_ref()
            .and_then(|tab_id| self.code_block_display_overrides.get(tab_id))
            .and_then(|overrides| overrides.get(&start_line))
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn non_markdown_horizontal_scroll_state(&self) -> EditorHorizontalScrollState {
        self.active_tab_id
            .as_ref()
            .and_then(|tab_id| self.non_markdown_horizontal_scroll_states.get(tab_id))
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn horizontal_scroll_offset_for_line(&self, line: usize) -> f32 {
        if self.editor_uses_horizontal_text_scroll() {
            return self.non_markdown_horizontal_scroll_state().offset;
        }
        self.code_block_group_start(line)
            .map(|start_line| {
                self.code_block_display_override(start_line)
                    .horizontal_offset
            })
            .unwrap_or(0.0)
    }

    pub(crate) fn apply_non_markdown_horizontal_extent(&mut self, max_offset: f32) -> bool {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return false;
        };
        let state = self
            .non_markdown_horizontal_scroll_states
            .entry(tab_id)
            .or_default();
        let max_offset = state.max_offset.max(max_offset.max(0.0));
        let offset = state.offset.clamp(0.0, max_offset);
        let changed =
            (state.max_offset - max_offset).abs() > 0.5 || (state.offset - offset).abs() > 0.5;
        state.max_offset = max_offset;
        state.offset = offset;
        changed
    }

    pub(crate) fn code_block_group_start(&self, line: usize) -> Option<usize> {
        let is_code = |line: usize| {
            matches!(
                self.decorations
                    .get(line)
                    .map(|decoration| &decoration.block_type),
                Some(BlockType::CodeBlock | BlockType::CodeBlockFence)
            )
        };
        if !is_code(line) {
            return None;
        }
        let mut start = line;
        while start > 0 && is_code(start - 1) {
            start -= 1;
        }
        Some(start)
    }

    pub(crate) fn code_block_line_numbers_enabled(&self, start_line: usize) -> bool {
        self.code_block_display_override(start_line)
            .line_numbers
            .unwrap_or(true)
    }

    pub(crate) fn code_block_word_wrap_enabled(&self, start_line: usize) -> bool {
        self.code_block_display_override(start_line)
            .word_wrap
            .unwrap_or_else(|| {
                !self
                    .table_source
                    .as_ref()
                    .is_some_and(|source| source.contains_line(&self.buffer, start_line))
            })
    }

    pub(crate) fn apply_code_block_horizontal_extents(
        &mut self,
        extents: &HashMap<usize, f32>,
    ) -> bool {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return false;
        };
        let overrides = self.code_block_display_overrides.entry(tab_id).or_default();
        let mut changed = false;
        for (start_line, max_offset) in extents {
            let state = overrides.entry(*start_line).or_default();
            let max_offset = state.max_horizontal_offset.max(max_offset.max(0.0));
            let horizontal_offset = state.horizontal_offset.clamp(0.0, max_offset);
            changed |= (state.max_horizontal_offset - max_offset).abs() > 0.5
                || (state.horizontal_offset - horizontal_offset).abs() > 0.5;
            state.max_horizontal_offset = max_offset;
            state.horizontal_offset = horizontal_offset;
        }
        changed
    }

    pub(crate) fn scroll_code_block_horizontal(&mut self, start_line: usize, delta: f32) -> bool {
        let current = if start_line == NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET {
            self.non_markdown_horizontal_scroll_state().offset
        } else {
            self.code_block_display_override(start_line)
                .horizontal_offset
        };
        self.set_code_block_horizontal_offset(start_line, current + delta)
    }

    fn set_code_block_horizontal_offset(&mut self, start_line: usize, offset: f32) -> bool {
        let Some(tab_id) = self.active_tab_id.clone() else {
            return false;
        };
        if start_line == NON_MARKDOWN_HORIZONTAL_SCROLL_TARGET {
            let state = self
                .non_markdown_horizontal_scroll_states
                .entry(tab_id)
                .or_default();
            let next = offset.clamp(0.0, state.max_offset);
            if (next - state.offset).abs() <= 0.01 {
                return false;
            }
            state.offset = next;
            return true;
        }
        let state = self
            .code_block_display_overrides
            .entry(tab_id)
            .or_default()
            .entry(start_line)
            .or_default();
        let next = offset.clamp(0.0, state.max_horizontal_offset);
        if (next - state.horizontal_offset).abs() <= 0.01 {
            return false;
        }
        state.horizontal_offset = next;
        true
    }

    pub(crate) fn toggle_code_block_display_action(
        &mut self,
        start_line: usize,
        action: CodeBlockDisplayAction,
        cx: &mut Context<Self>,
    ) {
        let line_numbers = self.code_block_line_numbers_enabled(start_line);
        let word_wrap = self.code_block_word_wrap_enabled(start_line);
        let Some(tab_id) = self.active_tab_id.clone() else {
            return;
        };
        let state = self
            .code_block_display_overrides
            .entry(tab_id)
            .or_default()
            .entry(start_line)
            .or_default();
        match action {
            CodeBlockDisplayAction::LineNumbers => {
                state.line_numbers = Some(!line_numbers);
                state.horizontal_offset = 0.0;
                state.max_horizontal_offset = 0.0;
            }
            CodeBlockDisplayAction::WordWrap => {
                state.word_wrap = Some(!word_wrap);
                state.horizontal_offset = 0.0;
                state.max_horizontal_offset = 0.0;
            }
        }
        self.preserve_scroll_for_fold_change();
        let end_line = self.code_block_group_end(start_line).unwrap_or(start_line);
        let lines = (start_line..=end_line).collect::<Vec<_>>();
        self.invalidate_line_display_info_for_lines(&lines);
        if let Some(tab_id) = self.active_tab_id.as_ref() {
            self.tab_layout_cache.remove(tab_id);
        }
        self.layout_dirty = true;
        self.sync_code_block_horizontal_scrollbar(cx);
        cx.notify();
    }

    pub(crate) fn retire_image_cache_entry(&mut self, cache_key: &str) {
        if let Some(Some(image)) = self.image_cache.remove(cache_key) {
            self.retired_images.push(image);
        }
    }

    pub(crate) fn release_retired_images(&mut self, cx: &mut Context<Self>) {
        for image in std::mem::take(&mut self.retired_images) {
            cx.drop_image(image, None);
        }
    }

    pub(crate) fn active_file_kind(&self) -> Option<&FileKind> {
        self.active_file_kind_cache.as_ref()
    }

    pub(crate) fn active_tab_supports_text_buffer(&self) -> bool {
        self.active_file_kind()
            .is_some_and(FileKind::supports_text_buffer)
    }

    pub(crate) fn active_tab_is_non_markdown_text(&self) -> bool {
        self.active_file_kind()
            .is_some_and(|file_kind| file_kind.supports_text_buffer() && !file_kind.is_markdown())
    }

    pub(crate) fn editor_uses_code_gutter(&self) -> bool {
        self.source_mode || self.active_tab_is_non_markdown_text()
    }

    pub(crate) fn editor_uses_horizontal_text_scroll(&self) -> bool {
        self.editor_uses_code_gutter() && !self.editor_wraps_to_available_width()
    }

    /// Buffer ranges of all occurrences of the currently selected text, excluding
    /// the active selection itself. Returns empty for trivial/whitespace/multi-line
    /// selections to avoid visual noise.
    pub(crate) fn selection_match_ranges(&self) -> Vec<std::ops::Range<usize>> {
        let sel = self.cursor.selection_range();
        if sel.start >= sel.end {
            return Vec::new();
        }
        let text = self.buffer.text();
        if sel.end > text.len() {
            return Vec::new();
        }
        let sel = self.buffer.clamp_offset(sel.start)..self.buffer.clamp_offset(sel.end);
        if sel.start >= sel.end {
            return Vec::new();
        }
        let needle = &text[sel.start..sel.end];
        if needle.is_empty()
            || needle.len() > 200
            || needle.contains('\n')
            || needle.trim().is_empty()
        {
            return Vec::new();
        }

        let mut ranges = Vec::new();
        let selections: Vec<_> = self
            .all_cursors_snapshot()
            .iter()
            .map(Cursor::selection_range)
            .collect();
        let mut search_from = 0usize;
        while let Some(rel) = text[search_from..].find(needle) {
            let start = search_from + rel;
            let end = start + needle.len();
            if !selections
                .iter()
                .any(|selection| selection.start < end && start < selection.end)
            {
                ranges.push(start..end);
                if ranges.len() >= 500 {
                    break;
                }
            }
            search_from = end;
            if search_from >= text.len() {
                break;
            }
            while !text.is_char_boundary(search_from) {
                search_from += 1;
            }
        }
        ranges
    }

    fn bracket_matching_enabled_at(&self, offset: usize) -> bool {
        if self.active_tab_is_non_markdown_text() {
            return true;
        }
        if !self.active_tab_is_markdown() {
            return false;
        }
        let (line, _) = self.buffer.offset_to_line_col(offset);
        self.decorations.get(line).is_some_and(|decoration| {
            matches!(
                decoration.block_type,
                crate::markdown::BlockType::CodeBlock | crate::markdown::BlockType::CodeBlockFence
            )
        })
    }

    /// When the cursor sits next to a bracket (and bracket matching is enabled for
    /// the current context), returns the two single-char buffer ranges of the
    /// bracket and its nesting-aware partner.
    pub(crate) fn bracket_match_ranges(&self) -> Vec<std::ops::Range<usize>> {
        if self.cursor.has_selection() {
            return Vec::new();
        }
        let cursor = self.cursor.offset;
        if !self.bracket_matching_enabled_at(cursor) {
            return Vec::new();
        }
        let text = self.buffer.text();
        let bytes = text.as_bytes();
        let is_bracket = |b: u8| matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}');

        let bracket_pos = if cursor > 0 && cursor <= bytes.len() && is_bracket(bytes[cursor - 1]) {
            Some(cursor - 1)
        } else if cursor < bytes.len() && is_bracket(bytes[cursor]) {
            Some(cursor)
        } else {
            None
        };
        let Some(pos) = bracket_pos else {
            return Vec::new();
        };
        let Some(partner) = matching_bracket_offset(&text, pos) else {
            return Vec::new();
        };
        vec![pos..pos + 1, partner..partner + 1]
    }

    pub(crate) fn active_tab_supports_text_search(&self) -> bool {
        self.active_file_kind()
            .is_some_and(FileKind::supports_text_search)
    }

    pub(crate) fn active_tab_supports_persistent_save(&self) -> bool {
        !self.active_tab_is_read_only()
            && self
                .active_file_kind()
                .is_some_and(FileKind::supports_persistent_save)
    }

    pub(crate) fn sync_active_tab_dirty_state(&mut self) {
        let Some(index) = self.active_tab_index() else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if tab.kind != TabKind::Editor {
            tab.is_dirty = false;
            return;
        }
        if !tab
            .file_kind
            .as_ref()
            .is_some_and(FileKind::supports_text_buffer)
        {
            tab.is_dirty = false;
            return;
        }

        let current_text = self.buffer.text();
        tab.is_dirty = if tab.path.is_none() {
            text_tab_is_dirty(None, current_text)
        } else if let Some(saved) = tab.history.saved_text.as_deref() {
            text_tab_is_dirty(Some(saved), current_text)
        } else if let Some(hash) = tab.recovery.source_content_hash.as_deref() {
            file_ops::content_hash(current_text.as_bytes()) != hash
        } else {
            tab.is_dirty
        };
        self.refresh_line_diff();
    }

    /// Markdown editor identity, including Source (which is never a Code tab).
    pub(crate) fn active_tab_uses_markdown_editor(&self) -> bool {
        self.active_file_kind().is_some_and(FileKind::is_markdown)
    }

    /// Rendered-Markdown input assistance. Keep this distinct from editor
    /// identity so Source cannot trigger rendered-cell operations or list renumbering.
    pub(crate) fn active_tab_is_markdown(&self) -> bool {
        !self.source_mode && self.active_tab_uses_markdown_editor()
    }

    pub(crate) fn active_tab_is_image(&self) -> bool {
        self.active_file_kind().is_some_and(FileKind::is_image)
    }

    pub(crate) fn active_tab_is_binary(&self) -> bool {
        self.active_file_kind().is_some_and(FileKind::is_binary)
    }

    pub(crate) fn active_tab_is_read_only(&self) -> bool {
        editor_is_read_only(self.embedded_read_only, self.reading_mode)
    }

    pub(crate) fn active_tab_can_start_content_edit(&self) -> bool {
        editor_can_start_content_edit(
            self.embedded_read_only,
            self.active_tab_supports_text_buffer(),
        )
    }

    pub(crate) fn begin_content_edit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.line_diff_selection.is_some() {
            return false;
        }
        if !self.active_tab_can_start_content_edit() {
            return false;
        }
        if self.reading_mode {
            self.set_document_mode(DocumentMode::Edit, cx);
        }
        self.reconcile_folded_cursors();
        self.clip_folded_selections_for_edit();
        self.capture_typing_scroll_guard();
        true
    }

    pub(crate) fn markdown_syntax_expansion_allowed(&self) -> bool {
        !self.source_mode
            && markdown_syntax_expansion_allowed(self.embedded_read_only, self.reading_mode)
    }

    pub(crate) fn active_image_view_state(&self) -> Option<ImageViewState> {
        self.active_tab_index()
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| {
                tab.file_kind
                    .as_ref()
                    .filter(|kind| kind.is_image())
                    .map(|_| tab.image_view)
            })
    }

    pub(crate) fn active_image_view_state_mut(&mut self) -> Option<&mut ImageViewState> {
        let index = self.active_tab_index()?;
        let tab = self.tabs.get_mut(index)?;
        tab.file_kind.as_ref().filter(|kind| kind.is_image())?;
        Some(&mut tab.image_view)
    }

    pub(crate) fn reset_active_image_view(&mut self) {
        if let Some(image_view) = self.active_image_view_state_mut() {
            *image_view = ImageViewState::default();
        }
    }

    pub(crate) fn zoom_active_image_view(&mut self, factor: f32, anchor: Option<Point<Pixels>>) {
        let viewport_width = self.last_viewport_width.max(1.0);
        let viewport_height = self.last_viewport_height.max(1.0);
        let origin = self.content_origin;
        if let Some(image_view) = self.active_image_view_state_mut() {
            let old_zoom = image_view.zoom_factor;
            let new_zoom = (old_zoom * factor).clamp(0.2, 8.0);
            if let Some(anchor) = anchor
                && old_zoom > 0.0
            {
                let ratio = new_zoom / old_zoom;
                let center_x = f32::from(origin.x) + viewport_width * 0.5;
                let center_y = f32::from(origin.y) + viewport_height * 0.5;
                let rel_x = f32::from(anchor.x) - center_x;
                let rel_y = f32::from(anchor.y) - center_y;
                image_view.pan_x = rel_x - (rel_x - image_view.pan_x) * ratio;
                image_view.pan_y = rel_y - (rel_y - image_view.pan_y) * ratio;
            }
            image_view.zoom_factor = new_zoom;
        }
        self.clamp_active_image_view();
    }

    pub(crate) fn clamp_active_image_view(&mut self) {
        let image_size = self.active_image_dimensions();
        let viewport_width = self.last_viewport_width.max(1.0);
        let viewport_height = self.last_viewport_height.max(1.0);
        if let Some(image_view) = self.active_image_view_state_mut() {
            image_view.zoom_factor = image_view.zoom_factor.clamp(0.2, 8.0);
            if let Some((image_width, image_height)) = image_size {
                let fit_scale = viewport_width / image_width;
                let display_width = image_width * fit_scale * image_view.zoom_factor;
                let display_height = image_height * fit_scale * image_view.zoom_factor;
                image_view.pan_x =
                    preview_overlay::clamp_pan(image_view.pan_x, display_width, viewport_width);
                image_view.pan_y =
                    preview_overlay::clamp_pan(image_view.pan_y, display_height, viewport_height);
            } else {
                image_view.pan_x = 0.0;
                image_view.pan_y = 0.0;
            }
        }
    }

    pub(crate) fn preview_overlay_state(&self) -> Option<&PreviewOverlayState> {
        self.preview_overlay.as_ref()
    }

    pub(crate) fn preview_overlay_state_mut(&mut self) -> Option<&mut PreviewOverlayState> {
        self.preview_overlay.as_mut()
    }

    pub(crate) fn close_preview_overlay(&mut self) {
        self.preview_overlay = None;
        self.preview_overlay_press = None;
        self.preview_overlay_bounds = None;
        self.preview_overlay_image_bounds = None;
        self.preview_overlay_action_areas.clear();
        self.hovering_preview_overlay_action = None;
        self.image_drag_state = None;
    }

    pub(crate) fn reset_preview_overlay_view(&mut self) {
        if let Some(overlay) = self.preview_overlay_state_mut() {
            overlay.view = ImageViewState::default();
        }
    }

    pub(crate) fn zoom_preview_overlay_view(&mut self, factor: f32) {
        self.zoom_preview_overlay_view_at(factor, None);
    }

    pub(crate) fn zoom_preview_overlay_view_at(
        &mut self,
        factor: f32,
        anchor: Option<Point<Pixels>>,
    ) {
        let bounds = self.preview_overlay_bounds;
        if let Some(overlay) = self.preview_overlay_state_mut() {
            let old_zoom = overlay.view.zoom_factor;
            let new_zoom = (old_zoom * factor).clamp(0.25, 6.0);
            if let (Some(anchor), Some(bounds)) = (anchor, bounds)
                && old_zoom > 0.0
            {
                let ratio = new_zoom / old_zoom;
                let center_x = f32::from(bounds.left()) + f32::from(bounds.size.width) * 0.5;
                let center_y = f32::from(bounds.top()) + f32::from(bounds.size.height) * 0.5;
                let rel_x = f32::from(anchor.x) - center_x;
                let rel_y = f32::from(anchor.y) - center_y;
                overlay.view.pan_x = rel_x - (rel_x - overlay.view.pan_x) * ratio;
                overlay.view.pan_y = rel_y - (rel_y - overlay.view.pan_y) * ratio;
            }
            overlay.view.zoom_factor = new_zoom;
        }
        self.clamp_preview_overlay_view();
    }

    pub(crate) fn preview_overlay_dimensions(&self) -> Option<(f32, f32)> {
        let overlay = self.preview_overlay.as_ref()?;
        let image = self.image_cache.get(&overlay.cache_key)?.as_ref()?;
        let size = image.size(0);
        Some((size.width.0 as f32, size.height.0 as f32))
    }

    pub(crate) fn clamp_preview_overlay_view(&mut self) {
        let Some(bounds) = self.preview_overlay_bounds else {
            return;
        };
        let Some((image_width, image_height)) = self.preview_overlay_dimensions() else {
            return;
        };
        let Some(overlay) = self.preview_overlay.as_mut() else {
            return;
        };

        let view = &mut overlay.view;
        view.zoom_factor = view.zoom_factor.clamp(0.1, 6.0);

        let viewport_width = f32::from(bounds.size.width).max(1.0);
        let viewport_height = f32::from(bounds.size.height).max(1.0);
        let (intrinsic_width, intrinsic_height) = (image_width, image_height);
        let chrome = crate::ui::self_drawn::ImagePreviewChrome::new(&self.styles.self_drawn);
        let fit_scale = chrome.fit_scale(
            intrinsic_width,
            intrinsic_height,
            viewport_width,
            viewport_height,
            false,
        );
        let display_width = intrinsic_width * fit_scale * view.zoom_factor;
        let display_height = intrinsic_height * fit_scale * view.zoom_factor;
        let (pan_width, pan_height) = (viewport_width, viewport_height);
        view.pan_x = preview_overlay::clamp_pan(view.pan_x, display_width, pan_width);
        view.pan_y = preview_overlay::clamp_pan(view.pan_y, display_height, pan_height);
    }

    pub(crate) fn active_image_dimensions(&self) -> Option<(f32, f32)> {
        let tab = self
            .active_tab_index()
            .and_then(|index| self.tabs.get(index))?;
        let path = tab.path.as_ref()?;
        let key = path.to_string_lossy();
        let image = self.image_cache.get(key.as_ref())?.as_ref()?;
        let size = image.size(0);
        Some((size.width.0 as f32, size.height.0 as f32))
    }

    pub(crate) fn cursor_line(&self) -> usize {
        self.buffer.offset_to_line_col(self.cursor.offset).0
    }

    /// Compute the byte column where content starts on a line (after block prefix).
    /// Returns 0 if the line has no block prefix.
    pub(crate) fn line_content_start_col(&self, line: usize) -> usize {
        let block_type = self.decorations.get(line).map(|d| &d.block_type);
        let content = self.buffer.line_content(line);
        let leading_ws = content.len() - content.trim_start_matches([' ', '\t']).len();
        let trimmed = &content[leading_ws..];
        let prefix_len = match block_type {
            Some(BlockType::OrderedList) => markdown::ordered_list_prefix_len(trimmed),
            Some(BlockType::UnorderedList) => {
                if trimmed.starts_with("- ")
                    || trimmed.starts_with("* ")
                    || trimmed.starts_with("+ ")
                {
                    2
                } else {
                    0
                }
            }
            Some(BlockType::TaskList(_)) => task_prefix_len(trimmed),
            Some(BlockType::Blockquote) => {
                if trimmed.starts_with("> ") {
                    2
                } else if trimmed.starts_with(">") {
                    1
                } else {
                    0
                }
            }
            Some(BlockType::Heading(n)) => (*n as usize) + 1, // "# " = level + space
            _ => 0,
        };
        if prefix_len > 0 {
            leading_ws + prefix_len
        } else {
            0
        }
    }

    /// After vertical cursor movement, if cursor lands within the block prefix
    /// of the destination line, snap it to the content start.
    pub(crate) fn snap_cursor_to_content(&mut self) {
        if self.source_mode || self.active_tab_is_non_markdown_text() {
            return;
        }
        let line = self.cursor_line();
        let line_start = self.buffer.line_start(line);
        let previous_offset = self.cursor.offset;
        let cursor_col = self.cursor.offset - line_start;
        if let Some(col) = self.table_cell_col_for_line_col(line, cursor_col) {
            if col != cursor_col {
                self.cursor.move_to(line_start + col, &self.buffer);
                self.clear_wrap_boundary_affinity();
            }
            return;
        }
        let content_start = self.line_content_start_col(line);
        if content_start > 0 && cursor_col < content_start {
            self.cursor
                .move_to(line_start + content_start, &self.buffer);
            if self.cursor.offset != previous_offset {
                self.clear_wrap_boundary_affinity();
            }
        }
    }

    /// Skip unpainted Markdown table separators, but retain front-matter
    /// delimiter rows so keyboard focus can reveal their transparent source.
    pub(crate) fn skip_table_separator_line(&mut self, downward: bool) {
        if let Some(offset) = table_separator_skip_offset(
            &self.buffer,
            &self.decorations,
            self.cursor.offset,
            downward,
        ) {
            self.cursor.move_to(offset, &self.buffer);
            self.snap_cursor_to_content();
        }
    }

    /// Table rows only paint a caret inside a cell's own range; a column that
    /// falls on a `|` (or the separator row) would leave the caret invisible.
    /// Returns the nearest column inside a cell, or `None` for non-table lines.
    fn table_cell_col_for_line_col(&self, line: usize, col: usize) -> Option<usize> {
        let table_info = self.decorations.get(line)?.table_info.as_ref()?;
        if table_info.is_separator || table_info.cell_ranges.is_empty() {
            return None;
        }
        let ranges: Vec<_> = (0..table_info.cell_ranges.len())
            .map(|col| {
                table_cell_render::content_with_range(
                    table_info,
                    self.buffer.line_content(line),
                    col,
                )
                .1
            })
            .collect();
        if ranges
            .iter()
            .any(|range| (range.start..=range.end).contains(&col))
        {
            return Some(col);
        }
        ranges
            .iter()
            .map(|range| {
                let clamped = col.clamp(range.start, range.end);
                (clamped.abs_diff(col), clamped)
            })
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, clamped)| clamped)
    }

    pub(crate) fn has_extra_cursors(&self) -> bool {
        !self.extra_cursors.is_empty()
    }

    pub(crate) fn marked_ranges(&self) -> impl Iterator<Item = &Range<usize>> {
        self.marked_range
            .iter()
            .chain(self.extra_marked_ranges.iter())
    }

    pub(crate) fn clear_marked_ranges(&mut self) {
        self.marked_range = None;
        self.extra_marked_ranges.clear();
    }

    pub(crate) fn clear_vertical_move_goal_x(&mut self) {
        self.vertical_move_goal_x = None;
        self.last_scroll_cursor_visual_x = None;
    }

    pub(crate) fn set_wrap_boundary_affinity(
        &mut self,
        offset: usize,
        kind: WrapBoundaryAffinityKind,
    ) {
        self.wrap_boundary_affinity = Some(WrapBoundaryAffinity { offset, kind });
    }

    pub(crate) fn clear_wrap_boundary_affinity(&mut self) {
        self.wrap_boundary_affinity = None;
    }

    pub(crate) fn reset_cursor_visual_targeting(&mut self) {
        self.clear_occurrence_reveal();
        self.clear_vertical_move_goal_x();
        self.clear_wrap_boundary_affinity();
    }

    pub(crate) fn clear_extra_cursors(&mut self) {
        self.clear_occurrence_reveal();
        self.extra_cursors.clear();
        self.extra_marked_ranges.clear();
    }

    fn collect_multi_cursor_targets_desc(&self) -> Vec<(usize, usize, bool)> {
        source_input::normalize_targets(self.cursor_states_with_primary_flag(), &self.buffer)
            .into_iter()
            .rev()
            .map(|(cursor, primary)| (cursor.offset, cursor.anchor, primary))
            .collect()
    }

    fn apply_multi_cursor_resolved_edits(
        &mut self,
        edits: Vec<MultiCursorResolvedEdit>,
    ) -> Vec<(usize, bool)> {
        let (cursor_positions, ordered_list_updates) = finalize_multi_cursor_edits(edits);

        self.extra_cursors.clear();
        for (pos, is_primary) in cursor_positions {
            let clamped = pos.min(self.buffer.len());
            if is_primary {
                self.cursor.offset = clamped;
                self.cursor.anchor = clamped;
            } else {
                self.extra_cursors.push(Cursor {
                    offset: clamped,
                    anchor: clamped,
                });
            }
        }

        if !self.extra_cursors.is_empty() {
            self.dedup_cursors();
        }

        ordered_list_updates
    }

    /// Collect all cursor offsets+anchors sorted by offset (ascending).
    pub(crate) fn all_cursor_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(1 + self.extra_cursors.len());
        ranges.push((self.cursor.offset, self.cursor.anchor));
        for c in &self.extra_cursors {
            ranges.push((c.offset, c.anchor));
        }
        ranges.sort_by_key(|&(offset, _)| offset);
        ranges
    }

    pub(crate) fn all_cursors_snapshot(&self) -> Vec<Cursor> {
        let mut cursors = Vec::with_capacity(1 + self.extra_cursors.len());
        cursors.push(self.cursor);
        cursors.extend(self.extra_cursors.iter().copied());
        cursors
    }

    /// Add a new cursor at the given offset, deduplicating if one already exists there.
    /// The new cursor becomes the primary (for IME positioning); the old primary
    /// is moved to extra_cursors.
    pub(crate) fn add_cursor_at(&mut self, offset: usize, anchor: usize) {
        let offset = offset.min(self.buffer.len());
        let anchor = anchor.min(self.buffer.len());
        // Check no existing cursor is at this exact location
        if self.cursor.offset == offset && self.cursor.anchor == anchor {
            return;
        }
        for c in &self.extra_cursors {
            if c.offset == offset && c.anchor == anchor {
                return;
            }
        }
        // Move current primary to extra, make new one primary
        let old_primary = Cursor {
            offset: self.cursor.offset,
            anchor: self.cursor.anchor,
        };
        self.extra_cursors.push(old_primary);
        self.cursor.offset = offset;
        self.cursor.anchor = anchor;
    }

    /// Apply a text insertion across all cursors. Cursors are processed from end
    /// to start so that earlier offsets remain valid.
    pub(crate) fn multi_cursor_insert(&mut self, text: &str) {
        if text.contains('\n') {
            self.skip_folded_anchor_for_line_break();
        }
        if self.source_mode {
            self.apply_source_literal_insert(text);
            return;
        }
        if self.extra_cursors.is_empty() {
            let range = self.cursor.selection_range();
            if self.pending_line_display_transfer.is_none() {
                self.queue_non_markdown_line_display_transfer(&range, text);
            }
            self.cursor.insert(&mut self.buffer, text);
            return;
        }
        let all = self.collect_multi_cursor_targets_desc();

        let replacements: Vec<_> = all.iter().map(|(_, _, _)| text.to_string()).collect();
        let folded_anchors = self.snapshot_folded_anchor_offsets();
        let mut edits = Vec::with_capacity(all.len());
        let mut fold_edits = Vec::with_capacity(all.len());

        for ((offset, anchor, is_primary), text) in all.iter().zip(&replacements) {
            let range_start = (*offset).min(*anchor);
            let range_end = (*offset).max(*anchor);
            let text_len = text.len();
            fold_edits.push((range_start..range_end, text_len));
            self.buffer.replace(range_start..range_end, text);
            edits.push(MultiCursorResolvedEdit {
                start: range_start,
                cursor_after: range_start + text_len,
                delta: text_len as isize - (range_end - range_start) as isize,
                is_primary: *is_primary,
                ordered_list_update: None,
            });
        }

        self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
        self.apply_multi_cursor_resolved_edits(edits);
    }

    /// Apply backspace across all cursors.
    pub(crate) fn multi_cursor_backspace(&mut self) {
        self.apply_semantic_delete(edit_plans::DeleteAction::Backward);
    }

    /// Apply delete (forward) across all cursors.
    pub(crate) fn multi_cursor_delete(&mut self) {
        self.apply_semantic_delete(edit_plans::DeleteAction::Forward);
    }

    /// Move all cursors left.
    pub(crate) fn multi_cursor_move_left(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_left(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_left(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    /// Move all cursors right.
    pub(crate) fn multi_cursor_move_right(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_right(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_right(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    /// Move all cursors up.
    pub(crate) fn multi_cursor_move_up(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_up(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_up(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    /// Move all cursors down.
    pub(crate) fn multi_cursor_move_down(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_down(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_down(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    /// Select left for all cursors.
    pub(crate) fn multi_cursor_select_left(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.select_left(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_left(&self.buffer);
        }
        self.skip_folded_selection_navigation(&previous);
        self.dedup_cursors();
    }

    /// Select right for all cursors.
    pub(crate) fn multi_cursor_select_right(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.select_right(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_right(&self.buffer);
        }
        self.skip_folded_selection_navigation(&previous);
        self.dedup_cursors();
    }

    /// Select up for all cursors.
    pub(crate) fn multi_cursor_select_up(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.select_up(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_up(&self.buffer);
        }
        self.skip_folded_selection_navigation(&previous);
        self.dedup_cursors();
    }

    /// Select down for all cursors.
    pub(crate) fn multi_cursor_select_down(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.select_down(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_down(&self.buffer);
        }
        self.skip_folded_selection_navigation(&previous);
        self.dedup_cursors();
    }

    /// Move all cursors to line start.
    pub(crate) fn multi_cursor_move_to_line_start(&mut self) {
        self.cursor.move_to_line_start(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_to_line_start(&self.buffer);
        }
        self.dedup_cursors();
    }

    /// Move all cursors to line end.
    pub(crate) fn multi_cursor_move_to_line_end(&mut self) {
        self.cursor.move_to_line_end(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_to_line_end(&self.buffer);
        }
        self.dedup_cursors();
    }

    pub(crate) fn multi_cursor_move_word_left(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_word_left(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_word_left(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    pub(crate) fn multi_cursor_move_word_right(&mut self) {
        let previous = self.all_cursors_snapshot();
        self.cursor.move_word_right(&self.buffer);
        for c in &mut self.extra_cursors {
            c.move_word_right(&self.buffer);
        }
        self.skip_folded_caret_navigation(&previous);
        self.dedup_cursors();
    }

    pub(crate) fn multi_cursor_delete_word_left(&mut self) {
        self.apply_semantic_delete(edit_plans::DeleteAction::Word { backwards: true });
    }

    pub(crate) fn multi_cursor_delete_word_right(&mut self) {
        self.apply_semantic_delete(edit_plans::DeleteAction::Word { backwards: false });
    }

    pub(crate) fn multi_cursor_enter(&mut self) {
        let plans = self
            .collect_multi_cursor_targets_desc()
            .into_iter()
            .map(|(offset, anchor, primary)| {
                let cursor = Cursor { offset, anchor };
                let line = self.buffer.offset_to_line_col(offset).0;
                let kind = self
                    .decorations
                    .get(line)
                    .map(|d| &d.block_type)
                    .unwrap_or(&BlockType::Normal);
                let plan = edit_plans::enter(
                    self.buffer.text(),
                    self.buffer.line_start(line)..self.buffer.line_end(line),
                    kind,
                    cursor.selection_range(),
                    offset,
                    "\n",
                );
                (plan, primary)
            })
            .collect();
        self.apply_cursor_plans(plans);
    }

    /// Select to line start for all cursors.
    pub(crate) fn multi_cursor_select_to_line_start(&mut self) {
        self.cursor.select_to_line_start(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_to_line_start(&self.buffer);
        }
        self.dedup_cursors();
    }

    /// Select to line end for all cursors.
    pub(crate) fn multi_cursor_select_to_line_end(&mut self) {
        self.cursor.select_to_line_end(&self.buffer);
        for c in &mut self.extra_cursors {
            c.select_to_line_end(&self.buffer);
        }
        self.dedup_cursors();
    }

    /// Remove duplicate extra cursors (same offset+anchor as primary or each other).
    pub(crate) fn dedup_cursors(&mut self) {
        self.extra_cursors
            .retain(|c| c.offset != self.cursor.offset || c.anchor != self.cursor.anchor);
        let mut seen = vec![(self.cursor.offset, self.cursor.anchor)];
        self.extra_cursors.retain(|c| {
            let key = (c.offset, c.anchor);
            if seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        });
    }

    fn desired_gutter_fold_reveal(&self) -> f32 {
        if self.hovering_gutter_fold_area || self.hovering_fold_line.is_some() {
            1.0
        } else {
            0.0
        }
    }

    pub(crate) fn sync_gutter_fold_reveal(&mut self, cx: &mut Context<Self>) {
        let target = self.desired_gutter_fold_reveal();
        if !self.animations_enabled() {
            if self.gutter_fold_reveal != target {
                cx.notify();
            }
            self.gutter_fold_reveal_epoch = self.gutter_fold_reveal_epoch.wrapping_add(1);
            self.gutter_fold_reveal_task = None;
            self.gutter_fold_reveal = target;
            self.gutter_fold_reveal_target = target;
            return;
        }
        if (self.gutter_fold_reveal_target - target).abs() <= 0.001 {
            return;
        }

        self.gutter_fold_reveal_target = target;
        self.gutter_fold_reveal_epoch += 1;
        let epoch = self.gutter_fold_reveal_epoch;
        let duration_ms = self.styles.self_drawn.gutter_fold_animation_ms.max(1);
        let step = (16.0 / duration_ms as f32).clamp(0.08, 1.0);

        let pane_id = self.current_pane_id();
        self.gutter_fold_reveal_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let done = this
                    .update(cx, |this, cx| {
                        this.with_pane_if_alive(pane_id, |this| {
                            if this.gutter_fold_reveal_epoch != epoch {
                                return true;
                            }

                            let diff = this.gutter_fold_reveal_target - this.gutter_fold_reveal;
                            if diff.abs() <= 0.01 {
                                this.gutter_fold_reveal = this.gutter_fold_reveal_target;
                                this.gutter_fold_reveal_task = None;
                                cx.notify();
                                return true;
                            }

                            this.gutter_fold_reveal += diff * step;
                            cx.notify();
                            false
                        })
                        .unwrap_or(true)
                    })
                    .unwrap_or(true);

                if done {
                    break;
                }

                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        }));
    }

    pub(crate) fn clear_gutter_fold_hover(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.hovering_fold_line.take().is_some() {
            changed = true;
        }
        if self.hovering_gutter_fold_area {
            self.hovering_gutter_fold_area = false;
            changed = true;
        }
        if changed {
            self.sync_gutter_fold_reveal(cx);
            cx.notify();
        }
    }

    pub(crate) fn current_snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            text: self.buffer.text().to_string(),
            cursor_offset: self.cursor.offset,
            cursor_anchor: self.cursor.anchor,
            scroll_offset: self.scroll_offset,
            extra_cursors: self
                .extra_cursors
                .iter()
                .map(|cursor| (cursor.offset, cursor.anchor))
                .collect(),
        }
    }

    pub(crate) fn restore_snapshot(&mut self, snapshot: EditorSnapshot) {
        if !self.restore_table_source_snapshot(&snapshot.text) {
            self.buffer = Buffer::from_text(&snapshot.text);
        }
        self.cursor.offset = self.buffer.clamp_grapheme_offset(snapshot.cursor_offset);
        self.cursor.anchor = self.buffer.clamp_grapheme_offset(snapshot.cursor_anchor);
        self.extra_cursors = snapshot
            .extra_cursors
            .into_iter()
            .map(|(offset, anchor)| Cursor {
                offset: self.buffer.clamp_grapheme_offset(offset),
                anchor: self.buffer.clamp_grapheme_offset(anchor),
            })
            .collect();
        self.scroll_offset = self
            .pending_typing_scroll_guard
            .map_or(snapshot.scroll_offset, |guard| guard.scroll_offset);
        self.clear_marked_ranges();
        self.reset_cursor_visual_targeting();
        self.ime_composition_snapshot = None;
        self.dedup_cursors();
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(crate) fn restore_tab_snapshot_state(&mut self, snapshot: &EditorSnapshot) {
        self.table_source = None;
        self.buffer = Buffer::from_text(&snapshot.text);
        self.cursor.offset = self.buffer.clamp_grapheme_offset(snapshot.cursor_offset);
        self.cursor.anchor = self.buffer.clamp_grapheme_offset(snapshot.cursor_anchor);
        self.extra_cursors = snapshot
            .extra_cursors
            .iter()
            .map(|(offset, anchor)| Cursor {
                offset: self.buffer.clamp_grapheme_offset(*offset),
                anchor: self.buffer.clamp_grapheme_offset(*anchor),
            })
            .collect();
        self.scroll_offset = snapshot.scroll_offset;
        self.clear_marked_ranges();
        self.reset_cursor_visual_targeting();
        self.ime_composition_snapshot = None;
        self.dedup_cursors();
        self.reparse();
    }

    pub(crate) fn set_ui_scale(&mut self, new_scale: f32, cx: &mut Context<Self>) {
        let clamped = new_scale.clamp(
            self.styles.editor.editor_scale_min,
            self.styles.editor.editor_scale_max,
        );
        if (clamped - self.ui_scale).abs() < f32::EPSILON {
            return;
        }
        if let Some(ref mut w) = self.sidebar_custom_width {
            *w = *w * (clamped / self.ui_scale);
        }
        if let Some(ref mut w) = self.file_list_custom_width {
            *w = *w * (clamped / self.ui_scale);
        }
        self.ui_scale = clamped;
        self.app_settings.ui_scale = clamped;
        self.sync_panel_display_state();
        self.sync_overlay_text_input_styles(cx);
        self.sync_control_style_metrics(cx);
        // Zooming changes the scaled font sizes, so the cached per-line layout
        // (heights, wrapping, geometry) must be rebuilt to avoid geometry drift.
        // This affects every tab, so invalidate the inactive tab caches too;
        // otherwise switching back to an editor restores a stale pre-zoom layout
        // until a line is touched.
        self.clear_all_tab_layout_caches();
        self.clamp_scroll();
        self.scroll_to_cursor();
        self.pause_blinking(cx);
        // Sync the scale editor display
        if let Some(editor) = &self.settings_ui_font_size_editor {
            let current = self.ui_scale;
            editor.update(cx, |ti, cx| {
                let display = format!("{:.1}", current);
                if ti.text() != display {
                    ti.set_text(&display, cx);
                }
            });
        }
        cx.notify();
    }

    pub(crate) fn selected_line_span(&self) -> (usize, usize) {
        self.line_span_for_range(self.cursor.selection_range())
    }

    pub(crate) fn list_indent_width_for_line(&self, line: usize) -> Option<usize> {
        list_indent_width_for_source(
            &self.markdown_edit_decoration(line)?,
            self.buffer.line_content(line),
        )
    }

    pub(super) fn markdown_edit_decoration(&self, line: usize) -> Option<LineDecoration> {
        self.with_canonical_markdown_decorations(|decorations| decorations.get(line).cloned())
    }

    pub(super) fn prepare_markdown_format_context(&mut self) {
        if !self.uses_lazy_markdown_decorations() {
            return;
        }
        for cursor in self.all_cursors_snapshot() {
            let (start, end) = self.line_span_for_range(cursor.selection_range());
            self.ensure_lazy_markdown_decorations(start..end + 1);
        }
    }

    pub(crate) fn normalize_ordered_lists_in_line_span(
        &mut self,
        start_line: usize,
        end_line: usize,
    ) {
        if self.buffer.line_count() == 0 {
            return;
        }

        let first_line = start_line.saturating_sub(1);
        let last_line = (end_line + 1).min(self.buffer.line_count().saturating_sub(1));
        for line in first_line..=last_line {
            self.normalize_ordered_list_near_line(line, false);
        }
    }

    pub(crate) fn normalize_ordered_lists_near_all_cursors(
        &mut self,
        preserve_current_number: bool,
    ) {
        let mut lines: Vec<usize> = self
            .all_cursors_snapshot()
            .into_iter()
            .map(|cursor| {
                self.buffer
                    .offset_to_line_col(cursor.offset.min(cursor.anchor))
                    .0
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();

        for line in lines {
            self.normalize_ordered_list_near_line(line, preserve_current_number);
        }
    }

    pub(crate) fn indent_selected_list_lines(&mut self) {
        let (lines, _, has_list_line) = self.collect_line_indices_for_block_indent();
        if !has_list_line {
            return;
        }
        let line_widths = self.resolved_list_indent_widths(&lines);
        self.indent_line_indices_with_widths(&line_widths);
        if let (Some(first_line), Some(last_line)) = (lines.first().copied(), lines.last().copied())
        {
            self.normalize_ordered_lists_in_line_span(first_line, last_line);
            self.reparse();
        }
    }

    pub(crate) fn unindent_selected_list_lines(&mut self) {
        let (lines, _, has_list_line) = self.collect_line_indices_for_block_indent();
        if !has_list_line {
            return;
        }
        let line_widths = self.resolved_list_indent_widths(&lines);
        self.unindent_line_indices_with_widths(&line_widths);
        if let (Some(first_line), Some(last_line)) = (lines.first().copied(), lines.last().copied())
        {
            self.normalize_ordered_lists_in_line_span(first_line, last_line);
            self.reparse();
        }
    }

    pub(super) fn semantic_open_line_plan(&self) -> Option<edit_plans::Edit> {
        self.semantic_open_line_plan_for_cursor(self.cursor)
    }

    pub(super) fn semantic_open_line_plan_for_cursor(
        &self,
        cursor: Cursor,
    ) -> Option<edit_plans::Edit> {
        open_line_plan(&self.buffer, cursor)
    }

    /// Generic semantic deletion (word/line/boundary) without table-cell
    /// ownership: plans use ordinary source ranges for every cursor.
    pub(super) fn apply_semantic_delete(&mut self, action: edit_plans::DeleteAction) -> bool {
        let plans: Vec<(Cursor, bool, edit_plans::Edit)> = self
            .cursor_states_with_primary_flag()
            .into_iter()
            .map(|(cursor, primary)| {
                (
                    cursor,
                    primary,
                    ordinary_delete_plan(&self.buffer, cursor, action),
                )
            })
            .collect();
        let ranges = edit_plans::deletion_ranges(&plans);
        if ranges.is_empty() {
            return false;
        }
        if matches!(
            action,
            edit_plans::DeleteAction::LineBoundary { kill: true, .. }
        ) {
            self.kill_ring = Some(
                ranges
                    .iter()
                    .map(|r| self.buffer.text_for_range(r.clone()))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        let replacements: Vec<_> = ranges
            .iter()
            .map(|range| (range.clone(), String::new()))
            .collect();
        if let [(range, text)] = replacements.as_slice() {
            self.queue_non_markdown_line_display_transfer(range, text);
        } else {
            self.pending_line_display_transfer = None;
        }
        let folded_anchors = (ranges.len() > 1).then(|| self.snapshot_folded_anchor_offsets());
        let fold_edits: Vec<_> = replacements
            .iter()
            .map(|(range, text)| (range.clone(), text.len()))
            .collect();
        let resolved =
            edit_plans::apply_deletions_with_replacements(&mut self.buffer, &plans, &replacements);
        if let Some(folded_anchors) = folded_anchors {
            self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
        }
        self.extra_cursors.clear();
        for (cursor, primary, _) in resolved {
            if primary {
                self.cursor = cursor;
            } else {
                self.extra_cursors.push(cursor);
            }
        }
        self.clear_marked_ranges();
        self.reset_cursor_visual_targeting();
        self.reparse();
        self.dedup_cursors();
        true
    }

    pub(super) fn semantic_delete_plans(
        &self,
        action: edit_plans::DeleteAction,
    ) -> Vec<(Cursor, bool, edit_plans::Edit)> {
        self.cursor_states_with_primary_flag()
            .into_iter()
            .map(|(cursor, primary)| {
                (
                    cursor,
                    primary,
                    ordinary_delete_plan(&self.buffer, cursor, action),
                )
            })
            .collect()
    }

    pub(super) fn apply_semantic_delete_plans(
        &mut self,
        plans: Vec<(Cursor, bool, edit_plans::Edit)>,
        action: edit_plans::DeleteAction,
        caret_targets: &[Option<usize>],
    ) -> bool {
        let ranges = edit_plans::deletion_ranges(&plans);
        let replacements: Vec<_> = ranges
            .iter()
            .map(|range| (range.clone(), String::new()))
            .collect();
        let folded_anchors = (ranges.len() > 1).then(|| self.snapshot_folded_anchor_offsets());
        let fold_edits: Vec<_> = replacements
            .iter()
            .map(|(range, text)| (range.clone(), text.len()))
            .collect();
        if matches!(
            action,
            edit_plans::DeleteAction::LineBoundary { kill: true, .. }
        ) && !ranges.is_empty()
        {
            self.kill_ring = Some(
                ranges
                    .iter()
                    .map(|r| self.buffer.text_for_range(r.clone()))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        if let [(range, text)] = replacements.as_slice() {
            self.queue_non_markdown_line_display_transfer(range, text);
        } else if !ranges.is_empty() {
            self.pending_line_display_transfer = None;
        }
        let mut resolved =
            edit_plans::apply_deletions_with_replacements(&mut self.buffer, &plans, &replacements);
        for ((cursor, primary, _), target) in resolved.iter_mut().zip(caret_targets) {
            if let Some(target) = target {
                if let Some((next, _)) = fold::folded_delete_cursor_targets(
                    &self.buffer,
                    &[(*target, *primary)],
                    &fold_edits,
                )
                .into_iter()
                .next()
                {
                    *cursor = next;
                }
            }
        }
        if let Some(folded_anchors) = folded_anchors {
            self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
        }
        self.extra_cursors.clear();
        for (cursor, primary, _) in resolved {
            if primary {
                self.cursor = cursor;
            } else {
                self.extra_cursors.push(cursor);
            }
        }
        self.clear_marked_ranges();
        self.reset_cursor_visual_targeting();
        self.reparse();
        self.dedup_cursors();
        !ranges.is_empty()
    }

    /// Apply already-resolved cursor edit plans against the same source.
    pub(super) fn apply_cursor_plans(&mut self, plans: Vec<(edit_plans::Edit, bool)>) -> bool {
        let folded_anchors = self
            .pending_line_display_transfer
            .is_none()
            .then(|| self.snapshot_folded_anchor_offsets());
        let mut fold_edits = plans
            .iter()
            .map(|(edit, _)| (edit.range.clone(), edit.text.len()))
            .collect::<Vec<_>>();
        fold_edits.sort_unstable_by_key(|(range, len)| (range.start, range.end, *len));
        fold_edits.dedup();
        let Some(resolved) = edit_plans::apply(&mut self.buffer, &plans) else {
            return false;
        };
        if let Some(folded_anchors) = folded_anchors {
            self.remap_folded_anchor_offsets(folded_anchors, &fold_edits);
        }
        self.extra_cursors.clear();
        for (cursor, primary, _) in resolved {
            if primary {
                self.cursor = cursor;
            } else {
                self.extra_cursors.push(cursor);
            }
        }
        self.clear_marked_ranges();
        self.reset_cursor_visual_targeting();
        self.reparse();
        self.dedup_cursors();
        true
    }

    pub(crate) fn toggle_checkbox(&mut self, line: usize) {
        if self.active_tab_is_read_only() {
            return;
        }
        let line_content = self.buffer.line_content(line).to_string();
        let line_start = self.buffer.line_start(line);
        if let Some((range, replacement)) = task_checkbox_edit(&line_content) {
            self.buffer.replace(
                line_start + range.start..line_start + range.end,
                replacement,
            );
        }
    }

    /// Enter inside front matter is a plain source newline: it must never
    /// fall through to Markdown/table-cell Enter transforms (which would
    /// rewrite the block as HTML or cells).
    pub(super) fn insert_front_matter_plain_break(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.active_tab_is_markdown() {
            return false;
        }
        let Some(range) = leading_front_matter_line_range(&self.buffer) else {
            return false;
        };
        let touches = self.all_cursors_snapshot().iter().any(|cursor| {
            range.contains(&self.buffer.offset_to_line_col(cursor.offset).0)
                || range.contains(&self.buffer.offset_to_line_col(cursor.anchor).0)
        });
        if !touches {
            return false;
        }
        self.pending_code_fence = None;
        self.checkpoint();
        self.apply_source_literal_insert("\n");
        self.reparse();
        self.scroll_to_cursor();
        self.pause_blinking(cx);
        cx.notify();
        true
    }

    pub(crate) fn toggle_code_block_format(&mut self) {
        let plans: Vec<_> =
            source_input::normalize_targets(self.cursor_states_with_primary_flag(), &self.buffer)
                .into_iter()
                .map(|(cursor, primary)| {
                    let edit = self
                        .code_block_unwrap_plan(cursor)
                        .unwrap_or_else(|| self.code_block_wrap_plan(cursor));
                    (edit, primary)
                })
                .collect();
        if !source_edit::validate(&self.buffer, &plans) {
            log_error!("Cannot apply conflicting Markdown code block ranges");
            return;
        }
        self.apply_source_plans(plans);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn code_block_wrap_plan(&self, cursor: Cursor) -> source_edit::SourceCursorEdit {
        let selection = cursor.selection_range();
        let (start_line, end_line) = self.line_span_for_range(selection.clone());
        let block_start = self.buffer.line_start(start_line);
        let block_end = if end_line + 1 < self.buffer.line_count() {
            self.buffer.line_start(end_line + 1)
        } else {
            self.buffer.len()
        };
        let block_text = self.buffer.text()[block_start..block_end].to_string();
        let has_blank_line_before = start_line == 0
            || self
                .buffer
                .line_content(start_line.saturating_sub(1))
                .trim()
                .is_empty();
        let has_blank_line_after = end_line + 1 < self.buffer.line_count()
            && self.buffer.line_content(end_line + 1).trim().is_empty();
        let leading_gap = if has_blank_line_before { "" } else { "\n" };
        let trailing_gap = if has_blank_line_after { "" } else { "\n\n" };
        let replacement = if block_text.ends_with('\n') {
            format!("{leading_gap}```bash\n{block_text}```{trailing_gap}")
        } else {
            format!("{leading_gap}```bash\n{block_text}\n```{trailing_gap}")
        };
        let prefix_len = "```bash\n".len();
        let body_start = block_start + leading_gap.len() + prefix_len;
        let replaced_len = block_end.saturating_sub(block_start);
        let replacement_len = replacement.len();
        let adjust_offset = |offset: usize| {
            if offset < block_start {
                offset
            } else if offset <= block_end {
                body_start + (offset - block_start).min(block_text.len())
            } else if replacement_len >= replaced_len {
                offset + (replacement_len - replaced_len)
            } else {
                offset.saturating_sub(replaced_len - replacement_len)
            }
        };

        let cursor = if selection.is_empty() {
            let target = adjust_offset(cursor.offset).max(body_start);
            Cursor {
                offset: target,
                anchor: target,
            }
        } else {
            Cursor {
                anchor: adjust_offset(cursor.anchor),
                offset: adjust_offset(cursor.offset),
            }
        };
        source_edit::SourceCursorEdit {
            range: block_start..block_end,
            text: replacement,
            cursor,
        }
    }

    fn code_block_unwrap_plan(&self, cursor: Cursor) -> Option<source_edit::SourceCursorEdit> {
        let line = self.buffer.offset_to_line_col(cursor.offset).0;
        let (fence_start, fence_end) = self.code_fence_group_range(line)?;
        if fence_end <= fence_start {
            return None;
        }
        let body_start = self.buffer.line_start(fence_start + 1);
        let body_end = self.buffer.line_start(fence_end).min(self.buffer.len());
        if body_start > body_end {
            return None;
        }
        let body = self.buffer.text()[body_start..body_end].to_string();
        let block_start = self.buffer.line_start(fence_start);
        let block_end = if fence_end + 1 < self.buffer.line_count() {
            self.buffer.line_start(fence_end + 1)
        } else {
            self.buffer.len()
        };
        let cursor = Cursor {
            anchor: block_start,
            offset: block_start + body.trim_end_matches('\n').len(),
        };
        Some(source_edit::SourceCursorEdit {
            range: block_start..block_end,
            text: body,
            cursor,
        })
    }

    /// First and last physical line of the fenced code block containing `line`.
    fn code_fence_group_range(&self, line: usize) -> Option<(usize, usize)> {
        let is_fence = |index: usize| {
            self.markdown_edit_decoration(index)
                .is_some_and(|decoration| decoration.block_type == BlockType::CodeBlockFence)
        };
        let in_block = |index: usize| {
            self.markdown_edit_decoration(index)
                .is_some_and(|decoration| {
                    matches!(
                        decoration.block_type,
                        BlockType::CodeBlock | BlockType::CodeBlockFence
                    )
                })
        };
        if !in_block(line) {
            return None;
        }
        let mut start = line;
        while start > 0 && in_block(start - 1) {
            start -= 1;
        }
        let mut end = line;
        while end + 1 < self.buffer.line_count() && in_block(end + 1) {
            end += 1;
        }
        (is_fence(start) && is_fence(end) && end > start).then_some((start, end))
    }

    pub(crate) fn apply_wrap(&mut self, prefix: &str, suffix: &str) {
        let plans: Vec<_> =
            source_input::normalize_targets(self.cursor_states_with_primary_flag(), &self.buffer)
                .into_iter()
                .map(|(cursor, primary)| (self.markdown_wrap_plan(cursor, prefix, suffix), primary))
                .collect();
        if !source_edit::validate(&self.buffer, &plans) {
            log_error!("Cannot apply conflicting Markdown format ranges");
            return;
        }
        self.apply_source_plans(plans);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn markdown_wrap_plan(
        &self,
        cursor: Cursor,
        prefix: &str,
        suffix: &str,
    ) -> source_edit::SourceCursorEdit {
        let reversed = cursor.offset < cursor.anchor;
        let offset = cursor.offset;
        let (line, col) = self.buffer.offset_to_line_col(offset);
        let line_content = self.buffer.line_content(line).to_string();

        // Try to find an enclosing inline span the cursor/selection is in
        if let Some(dec) = self.markdown_edit_decoration(line) {
            let spans = match prefix {
                "==" => Some(&dec.highlight_spans),
                "^" => Some(&dec.superscript_spans),
                "~" => Some(&dec.subscript_spans),
                _ => None,
            };
            if let Some(span) = spans.and_then(|spans| {
                spans
                    .iter()
                    .filter(|span| {
                        let start =
                            self.buffer.line_start(line) + span.start.saturating_sub(prefix.len());
                        let end = self.buffer.line_start(line) + span.end + suffix.len();
                        let selection = cursor.selection_range();
                        selection.start >= start && selection.end <= end
                    })
                    .min_by_key(|span| span.end - span.start)
            }) {
                let start = self.buffer.line_start(line) + span.start.saturating_sub(prefix.len());
                let end = self.buffer.line_start(line) + span.end + suffix.len();
                if self.buffer.text().get(start..start + prefix.len()) == Some(prefix)
                    && self.buffer.text().get(end - suffix.len()..end) == Some(suffix)
                {
                    let text = self
                        .buffer
                        .text_for_range(start + prefix.len()..end - suffix.len())
                        .to_string();
                    let inner_end = start + text.len();
                    return source_edit::SourceCursorEdit {
                        range: start..end,
                        text,
                        cursor: Cursor {
                            anchor: if reversed { inner_end } else { start },
                            offset: if reversed { start } else { inner_end },
                        },
                    };
                }
            }
            let enclosing = dec
                .inline_spans
                .iter()
                .filter_map(|span| {
                    let kind_prefix_len = match span.kind {
                        crate::markdown::InlineKind::Bold => 2,
                        crate::markdown::InlineKind::Italic => 1,
                        crate::markdown::InlineKind::Strikethrough => 2,
                        crate::markdown::InlineKind::Underline => 2,
                        crate::markdown::InlineKind::InlineCode => 1,
                        _ => return None,
                    };
                    let marker_start = span.range.start.saturating_sub(kind_prefix_len);
                    let marker_end = (span.range.end + kind_prefix_len).min(line_content.len());
                    let contains_cursor = if cursor.has_selection() {
                        let sel = cursor.selection_range();
                        let line_start = self.buffer.line_start(line);
                        let sel_start_col = sel.start.saturating_sub(line_start);
                        let sel_end_col = sel.end.saturating_sub(line_start);
                        sel_start_col >= marker_start && sel_end_col <= marker_end
                    } else {
                        col >= marker_start && col <= marker_end
                    };

                    contains_cursor.then_some((marker_end - marker_start, span))
                })
                .min_by_key(|(span_len, _)| *span_len)
                .map(|(_, span)| span);

            if let Some(span) = enclosing.cloned() {
                let (existing_prefix, existing_suffix) = match span.kind {
                    crate::markdown::InlineKind::Bold => ("**", "**"),
                    crate::markdown::InlineKind::Italic => ("*", "*"),
                    crate::markdown::InlineKind::Strikethrough => ("~~", "~~"),
                    crate::markdown::InlineKind::Underline => ("++", "++"),
                    crate::markdown::InlineKind::InlineCode => ("`", "`"),
                    _ => unreachable!(),
                };
                let marker_start = span.range.start.saturating_sub(existing_prefix.len());
                let marker_end = (span.range.end + existing_suffix.len()).min(line_content.len());
                if marker_start + existing_prefix.len() <= line_content.len()
                    && line_content[marker_start..].starts_with(existing_prefix)
                    && marker_end >= existing_suffix.len()
                    && line_content[marker_end - existing_suffix.len()..marker_end]
                        .ends_with(existing_suffix)
                {
                    let line_start = self.buffer.line_start(line);
                    let sel_start = line_start + marker_start;
                    let sel_end = line_start + marker_end;
                    let inner_start = sel_start + existing_prefix.len();
                    let inner_end = sel_end - existing_suffix.len();
                    let inner = self
                        .buffer
                        .text_for_range(inner_start..inner_end)
                        .to_string();
                    let new_start = sel_start;
                    let new_end = sel_start + inner.len();
                    if existing_prefix == prefix && existing_suffix == suffix {
                        return source_edit::SourceCursorEdit {
                            range: sel_start..sel_end,
                            text: inner,
                            cursor: Cursor {
                                anchor: if reversed { new_end } else { new_start },
                                offset: if reversed { new_start } else { new_end },
                            },
                        };
                    } else {
                        let replacement = format!("{prefix}{inner}{suffix}");
                        let new_start2 = new_start + prefix.len();
                        let new_end2 = new_start2 + inner.len();
                        return source_edit::SourceCursorEdit {
                            range: sel_start..sel_end,
                            text: replacement,
                            cursor: Cursor {
                                anchor: if reversed { new_end2 } else { new_start2 },
                                offset: if reversed { new_start2 } else { new_end2 },
                            },
                        };
                    }
                }
            }
        }

        let range = cursor.selection_range();
        let selected = self.buffer.text_for_range(range.clone()).to_string();
        let (replacement, new_start, new_end) = if range.is_empty() {
            (
                format!("{prefix}{suffix}"),
                range.start + prefix.len(),
                range.start + prefix.len(),
            )
        } else if selected.starts_with(prefix)
            && selected.ends_with(suffix)
            && selected.len() >= prefix.len() + suffix.len()
        {
            let inner = selected[prefix.len()..selected.len() - suffix.len()].to_string();
            let end = range.start + inner.len();
            (inner, range.start, end)
        } else {
            (
                format!("{prefix}{selected}{suffix}"),
                range.start + prefix.len(),
                range.end + prefix.len(),
            )
        };
        source_edit::SourceCursorEdit {
            range,
            text: replacement,
            cursor: Cursor {
                anchor: if reversed { new_end } else { new_start },
                offset: if reversed { new_start } else { new_end },
            },
        }
    }

    pub(crate) fn apply_heading(&mut self, level: u8) {
        if level != 0
            && self.extra_cursors.is_empty()
            && self.selected_line_span().0 == self.selected_line_span().1
        {
            self.apply_heading_single(level);
            return;
        }
        let mut lines = std::collections::BTreeSet::new();
        for cursor in self.all_cursors_snapshot() {
            let (start, end) = self.line_span_for_range(cursor.selection_range());
            lines.extend(start..=end);
        }
        let edits = lines
            .into_iter()
            .filter_map(|line| {
                let content = self.buffer.line_content(line);
                let quote = markdown::blockquote_prefix_len(content);
                let body = &content[quote..];
                let indent = body.len() - body.trim_start_matches([' ', '\t']).len();
                let body = &body[indent..];
                let hashes = body.bytes().take_while(|byte| *byte == b'#').count();
                let old_len =
                    if (1..=6).contains(&hashes) && body.as_bytes().get(hashes) == Some(&b' ') {
                        hashes + 1
                    } else {
                        0
                    };
                let prefix = if level == 0 || hashes == level as usize && old_len > 0 {
                    String::new()
                } else {
                    format!("{} ", "#".repeat(level as usize))
                };
                let start = self.buffer.line_start(line) + quote + indent;
                (old_len > 0 || !prefix.is_empty())
                    .then(|| edit_plans::Edit::new(start..start + old_len, prefix))
            })
            .collect();
        let mut cursors = self.cursor_states_with_primary_flag();
        edit_plans::apply_prefix_edits(&mut self.buffer, &mut cursors, edits);
        self.restore_cursor_states(cursors);
        self.reparse();
        self.scroll_to_cursor();
    }

    fn apply_heading_single(&mut self, level: u8) {
        let (line, _) = self.buffer.offset_to_line_col(self.cursor.offset);
        let line_start = self.buffer.line_start(line);
        let line_end = self.buffer.line_end(line);
        let line_text = self.buffer.line_content(line).to_string();
        let quote_prefix_len = markdown::blockquote_prefix_len(&line_text);
        let body = &line_text[quote_prefix_len..];
        let body_indent = body.len() - body.trim_start_matches([' ', '\t']).len();
        let prefix_len = quote_prefix_len + body_indent;
        let preserved_prefix = &line_text[..prefix_len];
        let body = &line_text[prefix_len..];
        let target_prefix = format!("{} ", "#".repeat(level as usize));
        let (replacement, new_cursor) = if body.starts_with(&target_prefix) {
            (
                format!("{preserved_prefix}{}", &body[target_prefix.len()..]),
                line_start + prefix_len,
            )
        } else {
            let stripped = body.trim_start_matches('#');
            let existing_hashes = body.len() - stripped.len();
            let content = if existing_hashes > 0 {
                stripped.strip_prefix(' ').unwrap_or(stripped)
            } else {
                body
            };
            (
                format!("{preserved_prefix}{target_prefix}{content}"),
                line_start + prefix_len + target_prefix.len(),
            )
        };
        self.buffer.replace(line_start..line_end, &replacement);
        self.cursor.move_to(new_cursor, &self.buffer);
        self.reparse();
        self.scroll_to_cursor();
    }

    pub(crate) fn move_cursor_to_first_line_end(&mut self) {
        let mut target_line = 0;
        while target_line + 1 < self.buffer.line_count()
            && self
                .decorations
                .get(target_line)
                .and_then(|decoration| decoration.table_info.as_ref())
                .is_some_and(|table_info| table_info.is_front_matter)
        {
            target_line += 1;
        }
        let target = self.buffer.line_end(target_line).min(self.buffer.len());
        self.cursor.move_to(target, &self.buffer);
        self.scroll_to_cursor();
    }

    pub(crate) fn insert_sidebar_items_as_wiki_links(
        &mut self,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        if !self.active_tab_is_markdown() || paths.is_empty() || !self.begin_content_edit(cx) {
            return;
        }

        let range = self.cursor.selection_range();
        let selected_text = self.buffer.text_for_range(range.clone()).to_string();
        let pane_id = self.current_pane_id();
        let tab_id = self.active_tab_id.clone();
        let root = self.sidebar_root.clone();
        let source = self
            .current_file_path
            .clone()
            .unwrap_or_else(|| root.join(".untitled.md"));
        let policy = self.app_settings.workspace_link_policy();
        let paths = paths.to_vec();
        cx.spawn(async move |this, cx| {
            let links = crate::platform::fs_task::run_anyhow(
                "Create workspace links",
                root.clone(),
                move || {
                    let index = attachments::WorkspaceLinkIndex::build(&root);
                    crate::platform::fs_task::check_deadline()?;
                    paths
                        .iter()
                        .map(|path| {
                            crate::platform::fs_task::check_deadline()?;
                            policy.reference_for(
                                &root,
                                &source,
                                path,
                                is_image_path(path),
                                Some(&index),
                            )
                        })
                        .collect::<anyhow::Result<Vec<_>>>()
                },
            )
            .await;
            let links = match links {
                Ok(links) => links,
                Err(error) => {
                    this.update(cx, |editor, cx| {
                        editor.notify_diagnostic(format!("{error:#}"), cx)
                    })
                    .ok();
                    return;
                }
            };
            if links.is_empty() {
                return;
            }
            let insertion = links.join("\n");
            this.update(cx, |editor, cx| {
                editor.with_pane_if_alive(pane_id, |editor| {
                    if editor.active_tab_id != tab_id
                        || editor.cursor.selection_range() != range
                        || range.end > editor.buffer.len()
                        || editor.buffer.text_for_range(range.clone()) != selected_text
                    {
                        return;
                    }
                    editor.checkpoint();
                    let new_offset = range.start + insertion.len();
                    editor.buffer.replace(range, &insertion);
                    editor.cursor.move_to(new_offset, &editor.buffer);
                    editor.reparse();
                    editor.scroll_to_cursor();
                    editor.pause_blinking(cx);
                    editor.mark_active_tab_dirty();
                    if editor.focused_pane_id == pane_id {
                        editor.request_editor_focus(cx);
                    }
                });
            })
            .ok();
        })
        .detach();
    }

    // ── Table context menu operations ──────────────────────────────

    fn table_lines_for_block(
        &self,
        table_start_line: usize,
    ) -> Option<(usize, usize, Vec<String>)> {
        let dec = self.decorations.get(table_start_line)?;
        let ti = dec.table_info.as_ref()?;
        let start = ti.table_start_line;
        let end = ti.table_end_line;
        let lines: Vec<String> = (start..end)
            .map(|l| self.buffer.line_content(l).to_string())
            .collect();
        Some((start, end, lines))
    }

    pub(crate) fn block_is_front_matter(&self, table_start_line: usize) -> bool {
        self.decorations
            .get(table_start_line)
            .and_then(|dec| dec.table_info.as_ref())
            .is_some_and(|ti| ti.is_front_matter)
    }

    fn replace_table_block(
        &mut self,
        table_start: usize,
        table_end: usize,
        new_lines: &[String],
        cx: &mut Context<Self>,
    ) {
        let text_start = self.buffer.line_start(table_start);
        let text_end = self.buffer.line_end(table_end.saturating_sub(1));
        let new_text = new_lines.join("\n");
        self.ime_composition_snapshot = None;
        self.checkpoint();
        let replaced_range = text_start..text_end;
        self.queue_non_markdown_line_display_transfer(&replaced_range, &new_text);
        remap_source_edit_positions(
            &mut self.cursor,
            &mut self.extra_cursors,
            &mut self.marked_range,
            &mut self.extra_marked_ranges,
            &mut self.wrap_boundary_affinity,
            &replaced_range,
            new_text.len(),
        );
        self.buffer.replace(replaced_range, &new_text);
        for cursor in std::iter::once(&mut self.cursor).chain(self.extra_cursors.iter_mut()) {
            cursor.offset = self.buffer.clamp_grapheme_offset(cursor.offset);
            cursor.anchor = self.buffer.clamp_grapheme_offset(cursor.anchor);
        }
        self.invalidate_indent_guide_step_cache();
        self.reparse();
        self.commit_history_transaction();
        self.schedule_auto_save_for_active_tab(cx);
    }

    pub(crate) fn renumber_ordered_list_after(
        &mut self,
        start_line: usize,
        next_number: u32,
        indent: usize,
    ) -> bool {
        let mut items: Vec<(usize, usize, usize, u32)> = Vec::new();
        let mut number = next_number;
        for line in start_line.. {
            if line >= self.buffer.line_count() {
                break;
            }
            let lc = self.buffer.line_content(line).to_string();
            let lws = lc.len() - lc.trim_start_matches([' ', '\t']).len();
            if lws < indent {
                break;
            }
            if lws > indent {
                continue;
            }
            if self.ordered_list_prefix_info(line).is_none() {
                break;
            }
            let trimmed = &lc[lws..];
            let plen = markdown::ordered_list_prefix_len(trimmed);
            if plen < 2 {
                break;
            }
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            let current_str = &trimmed[..digits];
            let Ok(current_number) = current_str.parse::<u32>() else {
                break;
            };
            if current_number != number {
                let num_start = self.buffer.line_start(line) + lws;
                let num_end = num_start + current_str.len();
                items.push((line, num_start, num_end, number));
            }
            number += 1;
        }
        let changed = !items.is_empty();
        for (line, num_start, num_end, new_num) in items.into_iter().rev() {
            self.buffer
                .replace(num_start..num_end, &new_num.to_string());
            if line < self.line_display_info.len() {
                self.line_display_info[line] = None;
            }
        }
        if changed {
            self.invalidate_line_geometry_cache();
        }
        changed
    }

    pub(crate) fn ordered_list_prefix_info(
        &self,
        line: usize,
    ) -> Option<(Range<usize>, usize, u32)> {
        if line >= self.buffer.line_count() {
            return None;
        }
        if !self.decorations.get(line).is_some_and(|decoration| {
            matches!(
                decoration.block_type,
                BlockType::OrderedList | BlockType::TaskList(_)
            )
        }) {
            return None;
        }

        let line_content = self.buffer.line_content(line).to_string();
        let leading_ws = line_content.len() - line_content.trim_start_matches([' ', '\t']).len();
        let trimmed = &line_content[leading_ws..];
        let prefix_len = markdown::ordered_list_prefix_len(trimmed);
        if prefix_len < 2 {
            return None;
        }

        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let number_text = &trimmed[..digits];
        let number = number_text.parse::<u32>().ok()?;
        let line_start = self.buffer.line_start(line);
        Some((
            line_start + leading_ws..line_start + leading_ws + prefix_len,
            leading_ws,
            number,
        ))
    }

    pub(crate) fn ordered_list_prefix_touched_by_range(
        &self,
        range: &Range<usize>,
    ) -> Option<usize> {
        let (start_line, _) = self
            .buffer
            .offset_to_line_col(range.start.min(self.buffer.len()));
        let end_probe = range
            .end
            .saturating_sub(usize::from(range.end > range.start));
        let (end_line, _) = self
            .buffer
            .offset_to_line_col(end_probe.min(self.buffer.len()));

        for line in start_line..=end_line {
            let Some((prefix_range, _, _)) = self.ordered_list_prefix_info(line) else {
                continue;
            };
            let touches = if range.is_empty() {
                range.start >= prefix_range.start && range.start <= prefix_range.end
            } else {
                range.start < prefix_range.end && range.end > prefix_range.start
            };
            if touches {
                return Some(line);
            }
        }

        None
    }

    pub(crate) fn normalize_all_ordered_lists(&mut self) -> bool {
        match normalize_ordered_list_numbers_in_buffer(&mut self.buffer) {
            Some((first_line, last_line)) => {
                // Renumbering rewrites the digits on these lines in place. Drop
                // their shaping cache entries so the next reparse (which reuses
                // the rest of the cache to stay windowed) re-shapes them with
                // the corrected numbers instead of showing stale glyphs.
                for line in first_line..=last_line {
                    if line < self.line_display_info.len() {
                        self.line_display_info[line] = None;
                    }
                }
                self.invalidate_line_geometry_cache();
                true
            }
            None => false,
        }
    }

    pub(crate) fn renumber_ordered_list_block_from(
        &mut self,
        start_line: usize,
        starting_number: u32,
        indent: usize,
    ) -> bool {
        let mut items: Vec<(usize, usize, usize, u32)> = Vec::new();
        let mut number = starting_number;
        for line in start_line.. {
            if line >= self.buffer.line_count() {
                break;
            }
            let lc = self.buffer.line_content(line).to_string();
            let lws = lc.len() - lc.trim_start_matches([' ', '\t']).len();
            if lws < indent {
                break;
            }
            if lws > indent {
                continue;
            }
            if self.ordered_list_prefix_info(line).is_none() {
                break;
            }
            let trimmed = &lc[lws..];
            let plen = markdown::ordered_list_prefix_len(trimmed);
            if plen < 2 {
                break;
            }
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            let current_str = &trimmed[..digits];
            let Ok(current_number) = current_str.parse::<u32>() else {
                break;
            };
            if current_number != number {
                let num_start = self.buffer.line_start(line) + lws;
                let num_end = num_start + current_str.len();
                items.push((line, num_start, num_end, number));
            }
            number += 1;
        }

        let changed = !items.is_empty();
        for (line, num_start, num_end, new_num) in items.into_iter().rev() {
            self.buffer
                .replace(num_start..num_end, &new_num.to_string());
            if line < self.line_display_info.len() {
                self.line_display_info[line] = None;
            }
        }
        if changed {
            self.invalidate_line_geometry_cache();
        }
        changed
    }

    fn previous_ordered_list_number_before(&self, line: usize, indent: usize) -> Option<u32> {
        if line == 0 {
            return None;
        }

        for prev_line in (0..line).rev() {
            let line_content = self.buffer.line_content(prev_line).to_string();
            let trimmed = line_content.trim();
            if trimmed.is_empty() {
                break;
            }

            let leading_ws =
                line_content.len() - line_content.trim_start_matches([' ', '\t']).len();
            if leading_ws > indent {
                continue;
            }
            if leading_ws < indent {
                break;
            }

            let Some((_, prev_indent, prev_number)) = self.ordered_list_prefix_info(prev_line)
            else {
                break;
            };
            if prev_indent == indent {
                return Some(prev_number);
            }
        }

        None
    }

    pub(crate) fn normalize_ordered_list_near_line(
        &mut self,
        line: usize,
        preserve_current_number: bool,
    ) -> bool {
        let candidate_line = if self.ordered_list_prefix_info(line).is_some() {
            Some(line)
        } else if line + 1 < self.buffer.line_count()
            && self.ordered_list_prefix_info(line + 1).is_some()
        {
            Some(line + 1)
        } else {
            None
        };

        let Some(target_line) = candidate_line else {
            return false;
        };
        let Some((_, indent, current_number)) = self.ordered_list_prefix_info(target_line) else {
            return false;
        };

        if preserve_current_number {
            return self.renumber_ordered_list_after(target_line + 1, current_number + 1, indent);
        }

        let starting_number = self
            .previous_ordered_list_number_before(target_line, indent)
            .map(|prev_number| prev_number + 1)
            .unwrap_or(1);

        self.renumber_ordered_list_block_from(target_line, starting_number, indent)
    }
}

pub(crate) use moeka_fs::search::should_skip_path;

#[cfg(test)]
mod tests;
