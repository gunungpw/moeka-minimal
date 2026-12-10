// Menu, clipboard, drag-preview, and dialog types shared across the
// editor, split out of mod.rs (Phase 2 file-size reduction; behaviour
// unchanged).
use super::*;

pub(crate) struct ContextMenu {
    pub position: Point<Pixels>,
    pub kind: ContextMenuKind,
}

#[derive(Clone, Copy)]
pub(crate) struct SlashMenuAnchor {
    pub position: Point<Pixels>,
    pub row_height: f32,
    pub scroll_offset: f32,
}

impl SlashMenuAnchor {
    pub(super) fn at_scroll_offset(self, scroll_offset: f32) -> Point<Pixels> {
        Point::new(
            self.position.x,
            gpui::px(f32::from(self.position.y) + self.scroll_offset - scroll_offset),
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ContextSubmenuAim {
    pub origin: Point<Pixels>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ExportMenuSource {
    Resource(moeka_fs::path::ResourcePath),
    Tab(String),
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ContextMenuKind {
    SidebarSettings,
    AddWorkspace,
    FileTreeResource {
        resource: moeka_fs::path::ResourcePath,
        is_dir: bool,
        is_root: bool,
    },
    SidebarStarred {
        path: PathBuf,
    },
    SidebarSort {
        file_list: bool,
    },
    SidebarCreate,
    Format,
    FormatHeading,
    FormatMore,
    Export {
        source: ExportMenuSource,
    },
    WikiLink,
    Tab {
        tab_id: String,
    },
    Image,
}

#[derive(Clone, Copy)]
pub(crate) struct EditorScrollbarDragState {
    pub start_position_y: f32,
    pub start_thumb_top: f32,
    pub position_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CodeBlockHorizontalScrollbarGeometry {
    pub start_line: usize,
    pub track_bounds: Bounds<Pixels>,
    pub thumb_bounds: Bounds<Pixels>,
    pub track_travel: f32,
    pub max_scroll: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct CodeBlockHorizontalScrollbarOverlayGeometry {
    pub track_left: f32,
    pub track_top: f32,
    pub track_width: f32,
    pub track_height: f32,
    pub thumb_left: f32,
    pub thumb_width: f32,
    pub thumb_height: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct CodeBlockHorizontalScrollbarDragState {
    pub start_line: usize,
    pub start_position_x: f32,
    pub start_thumb_left: f32,
    pub track_travel: f32,
    pub max_scroll: f32,
}

pub(super) fn code_block_horizontal_scrollbar_target_opacity(
    active_line: Option<usize>,
    hovered_line: Option<usize>,
    dragging: bool,
    normal_opacity: f32,
    hover_opacity: f32,
) -> f32 {
    let Some(active_line) = active_line else {
        return 0.0;
    };
    if hovered_line == Some(active_line) || dragging {
        hover_opacity
    } else {
        normal_opacity
    }
}

#[cfg(test)]
#[test]
fn code_block_horizontal_scrollbar_follows_editor_hover_targets() {
    assert_eq!(
        code_block_horizontal_scrollbar_target_opacity(None, None, false, 0.2, 0.3),
        0.0
    );
    assert_eq!(
        code_block_horizontal_scrollbar_target_opacity(Some(4), None, false, 0.2, 0.3),
        0.2
    );
    assert_eq!(
        code_block_horizontal_scrollbar_target_opacity(Some(4), Some(4), false, 0.2, 0.3),
        0.3
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarSortMode {
    CreatedDesc,
    CreatedAsc,
    NameAsc,
    NameDesc,
    Type,
}

impl SidebarSortMode {
    pub(crate) fn label_key(self) -> crate::i18n::TextKey {
        match self {
            Self::CreatedDesc => crate::i18n::TextKey::SortCreatedDesc,
            Self::CreatedAsc => crate::i18n::TextKey::SortCreatedAsc,
            Self::NameAsc => crate::i18n::TextKey::SortNameAsc,
            Self::NameDesc => crate::i18n::TextKey::SortNameDesc,
            Self::Type => crate::i18n::TextKey::SortType,
        }
    }
}

/// Whether FileList items show the extracted document title or the file name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileListDisplayMode {
    Title,
    FileName,
}

impl FileListDisplayMode {
    pub(crate) fn label_key(self) -> crate::i18n::TextKey {
        match self {
            Self::Title => crate::i18n::TextKey::FileListShowTitle,
            Self::FileName => crate::i18n::TextKey::FileListShowFileName,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FormatMenuAction {
    Cut,
    Copy,
    Paste,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    Paragraph,
    EditImageDescription,
    EditImageUrl,
    DeleteImage,
    SelectImageFile,
    Bold,
    Italic,
    Strikethrough,
    Underline,
    InlineCode,
    Highlight,
    CodeBlock,
    HorizontalRule,
    Quote,
    UnorderedList,
    OrderedList,
    Todo,
    Link,
    WikiLink,
    Image,
    Table,
    DateTime,
    Superscript,
    Subscript,
    Footnote,
    CalloutTip,
}

#[derive(Clone)]
pub(crate) enum SidebarEditMode {
    Rename {
        path: PathBuf,
        editor: gpui::Entity<crate::text_input::TextInput>,
    },
    RenameStarred {
        path: PathBuf,
        editor: gpui::Entity<crate::text_input::TextInput>,
    },
    CreateFile {
        parent: PathBuf,
        editor: gpui::Entity<crate::text_input::TextInput>,
    },
    CreateDir {
        parent: PathBuf,
        editor: gpui::Entity<crate::text_input::TextInput>,
    },
}

impl SidebarEditMode {
    pub fn editor(&self) -> &gpui::Entity<crate::text_input::TextInput> {
        match self {
            Self::Rename { editor, .. }
            | Self::RenameStarred { editor, .. }
            | Self::CreateFile { editor, .. }
            | Self::CreateDir { editor, .. } => editor,
        }
    }

    pub fn text(&self, cx: &gpui::App) -> String {
        self.editor().read(cx).text().to_string()
    }
}

#[derive(Clone)]
pub(crate) struct FileClipboard {
    pub paths: Vec<PathBuf>,
    pub is_cut: bool,
}

#[derive(Clone)]
pub(crate) struct ResourceClipboard {
    pub resources: Vec<moeka_fs::path::ResourcePath>,
    pub is_cut: bool,
}

#[derive(Clone)]
pub(crate) struct MultiCursorClipboard {
    pub serialized_text: String,
    pub segments: Vec<String>,
}

// ── Sidebar drag-and-drop types ─────────────────────────────────────

#[derive(Clone)]
pub(crate) struct DraggedSidebarItems {
    pub paths: Vec<PathBuf>,
}

pub(crate) struct DraggedSidebarItemsView {
    pub label: String,
    pub count: usize,
    pub style: crate::style::DragPreviewStyle,
    pub cursor_offset: gpui::Point<gpui::Pixels>,
}

impl Render for DraggedSidebarItemsView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let text = if self.count > 1 {
            format!("{} (+{})", self.label, self.count - 1)
        } else {
            self.label.clone()
        };
        crate::ui::surface::drag_preview(&self.style, self.cursor_offset, text)
    }
}

// ── Tab drag-and-drop types ─────────────────────────────────────────

#[derive(Clone)]
pub(crate) struct WorkspaceSearchMatch {
    pub line_number: usize,
    pub line_text: String,
    pub match_start: usize,
    pub match_end: usize,
    pub byte_offset: usize,
    pub byte_end: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct WorkspaceSearchResume {
    pub next_line: usize,
    pub next_byte_offset: usize,
}

#[derive(Clone)]
pub(crate) struct WorkspaceSearchResult {
    pub path: PathBuf,
    pub matches: Vec<WorkspaceSearchMatch>,
    /// Set when the file was longer than the per-file scan budget.
    pub resume: Option<WorkspaceSearchResume>,
}

#[derive(Clone)]
pub(crate) struct QuickOpenResult {
    pub path: PathBuf,
    pub score: i64,
    pub file_name_match_indices: Vec<usize>,
    pub path_match_indices: Vec<usize>,
}

#[derive(Clone)]
pub(crate) struct WorkspaceFileCandidate {
    pub path: PathBuf,
    pub relative_path: String,
    pub file_name: String,
}

#[derive(Clone)]
pub(crate) struct DraggedTab {
    pub tab_id: String,
    pub title: String,
    pub source_index: usize,
    pub source_pane_id: PaneId,
}

pub(crate) struct DraggedTabView {
    pub title: String,
    pub style: crate::style::DragPreviewStyle,
    pub cursor_offset: gpui::Point<gpui::Pixels>,
}

impl Render for DraggedTabView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        crate::ui::surface::drag_preview(&self.style, self.cursor_offset, self.title.clone())
    }
}

#[derive(Clone)]
#[allow(dead_code)]
pub(crate) enum DialogAction {
    CloseTabUnsaved { tab_id: String },
    SaveAndCloseTab { tab_id: String },
    DeletePath { path: PathBuf },
    DeletePaths { paths: Vec<PathBuf> },
    FormatWholeDocument,
    DismissOnly,
}

#[derive(Clone)]
pub(crate) struct Dialog {
    pub title: String,
    pub message: String,
    pub save_label: Option<String>,
    pub confirm_label: String,
    pub cancel_label: String,
    #[allow(dead_code)]
    pub is_danger: bool,
    pub action: DialogAction,
}

pub(super) enum ClipboardPasteOutcome {
    NotHandled,
    Consumed,
}
