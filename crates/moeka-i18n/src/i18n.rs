#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiLanguage {
    English,
    ChineseSimplified,
    ChineseTraditional,
    Japanese,
    Korean,
    Arabic,
}

impl gpui::Global for UiLanguage {}

pub mod runtime;

pub fn interface_language(cx: &gpui::App) -> UiLanguage {
    cx.try_global::<UiLanguage>()
        .copied()
        .unwrap_or_else(detect_system_language)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextKey {
    WelcomeTitle,
    SettingsTitle,
    SettingsPanelTitle,
    ThemeSection,
    FontsSection,
    ThemeLight,
    FormatSection,
    ThemeDark,
    ThemeModeColorful,
    ThemeModeMonochrome,
    UiFont,
    InterfaceLanguage,
    UiScale,
    EditorFont,
    EditorFontCjk,
    CodeFont,
    DateTimeFormat,
    LineHeight,
    EditorFontSize,
    LetterSpacing,
    EditorContentWidth,
    SearchFonts,
    SearchLanguages,
    SearchDateTimeFormats,
    RenameNamePlaceholder,
    FileNamePlaceholder,
    FolderNamePlaceholder,
    StarredFiles,
    OpenFolder,
    ToolbarSidebarTooltip,
    ToolbarAlignTooltip,
    ToolbarWrapTooltip,

    ToolbarOutlineTooltip,
    ToolbarThemeTooltip,
    NewFile,
    BinaryFileMessage,
    OpenFile,
    SearchPlaceholder,
    ReplacePlaceholder,
    SearchNoResults,
    Searching,
    Replace,
    ReplaceAll,
    QuickOpenPlaceholder,
    CommandPalettePlaceholder,
    QuickOpenEmpty,
    QuickOpenNoResults,
    WorkspaceSearchPlaceholder,
    SidebarFilterPlaceholder,
    Delete,
    Cancel,
    Save,
    Discard,
    UnsavedChangesTitle,
    SaveCurrentFileFirstTitle,
    SaveCurrentFileFirstMessage,
    Acknowledge,
    CurrentFile,
    Current,
    InfoName,
    InfoCreated,
    InfoModified,
    InfoSize,
    InfoWords,
    InfoLines,
    FileInfo,
    Export,
    Reset,
    Restore,
    RestoreUnavailable,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    ChooseWorkspaceFolder,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    SaveFileDialog,
    SaveAs,
    Copied,
    Untitled,
    Unsaved,
    Unavailable,
    Statistics,
    Attachments,
    Images,
    Links,
    Backlinks,
    NoLocalAttachments,
    NoImageLinks,
    NoRemoteLinks,
    NoBacklinks,
    NoFileInfo,
    MenuNewFolder,
    Rename,
    Cut,
    Copy,
    CopyToClipboard,
    CopiedToClipboard,
    ExportToFile,
    Paste,
    CollapseAllDirectories,
    ExpandAllDirectories,
    RevealInFinder,
    OpenLink,
    CopyPlainText,
    SelectAll,
    Star,
    Unstar,
    PinTab,
    UnpinTab,
    SplitTabLeft,
    SplitTabRight,
    SplitTabUp,
    SplitTabDown,
    RevealInFileTree,
    CopyPath,
    CopyRelativePath,
    Close,
    CloseOthers,
    CloseLeft,
    CloseRight,
    CloseSaved,
    AppSettingsMenu,
    HelpManual,
    OfficialWebsite,
    Heading,
    Paragraph,
    EditDescription,
    EditUrl,
    SelectImage,
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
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
    InsertDateTime,
    NoMatchingReferenceFiles,
    NoReferenceFiles,
    SortCreatedDesc,
    SortCreatedAsc,
    SortNameAsc,
    SortNameDesc,
    FileListShowTitle,
    FileListShowFileName,
    SortType,
    FileListEmpty,
    SaveFailed,
    OpenFailed,
    ExportFailed,
    ExportCompleted,
    FileOperationFailed,
    OperationFailed,
    MenuFile,
    MenuEdit,
    MenuFormat,
    MenuView,
    Undo,
    Redo,
    QuitApp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageOption {
    pub language: UiLanguage,
    pub label: String,
    pub search_text: String,
}

impl UiLanguage {
    pub fn supported() -> &'static [Self] {
        &[
            Self::English,
            Self::ChineseSimplified,
            Self::ChineseTraditional,
            Self::Japanese,
            Self::Korean,
            Self::Arabic,
        ]
    }

    pub fn from_code(value: &str) -> Option<Self> {
        let normalized = normalize_locale(value);
        let base = normalized.split('-').next().unwrap_or(normalized.as_str());
        match normalized.as_str() {
            locale if is_traditional_chinese(locale) => Some(Self::ChineseTraditional),
            locale if locale.starts_with("zh") => Some(Self::ChineseSimplified),
            locale if locale.starts_with("ja") => Some(Self::Japanese),
            locale if locale.starts_with("ko") => Some(Self::Korean),
            locale if locale.starts_with("ar") => Some(Self::Arabic),
            locale if locale.starts_with("en") => Some(Self::English),
            _ => match base {
                "zh" => Some(Self::ChineseSimplified),
                "ja" => Some(Self::Japanese),
                "ko" => Some(Self::Korean),
                "ar" => Some(Self::Arabic),
                "en" => Some(Self::English),
                _ => None,
            },
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::ChineseSimplified => "zh-CN",
            Self::ChineseTraditional => "zh-TW",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::Arabic => "ar",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::ChineseSimplified => "简体中文",
            Self::ChineseTraditional => "繁體中文",
            Self::Japanese => "日本語",
            Self::Korean => "한국어",
            Self::Arabic => "العربية",
        }
    }

    pub fn english_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::ChineseSimplified => "Chinese (Simplified)",
            Self::ChineseTraditional => "Chinese (Traditional)",
            Self::Japanese => "Japanese",
            Self::Korean => "Korean",
            Self::Arabic => "Arabic",
        }
    }

    pub fn picker_label_for(self, display_language: UiLanguage) -> String {
        if display_language == UiLanguage::English {
            self.english_name().to_string()
        } else {
            self.native_name().to_string()
        }
    }
}

pub fn detect_system_language() -> UiLanguage {
    sys_locale::get_locale()
        .or_else(read_locale_from_env)
        .as_deref()
        .and_then(UiLanguage::from_code)
        .unwrap_or(UiLanguage::English)
}

pub fn default_language_code() -> String {
    detect_system_language().code().to_string()
}

pub fn application_display_name(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "小语文稿",
        UiLanguage::ChineseTraditional => "小語文稿",
        _ => "Moeka",
    }
}

pub fn system_application_display_name() -> &'static str {
    application_display_name(detect_system_language())
}

pub fn language_picker_options(display_language: UiLanguage) -> Vec<LanguageOption> {
    UiLanguage::supported()
        .iter()
        .copied()
        .map(|language| LanguageOption {
            language,
            label: language.picker_label_for(display_language),
            search_text: format!(
                "{} {} {}",
                language.code().to_lowercase(),
                language.english_name().to_lowercase(),
                language.native_name().to_lowercase(),
            ),
        })
        .collect()
}

pub fn translate(language: UiLanguage, key: TextKey) -> &'static str {
    match language {
        UiLanguage::English => translate_english(key),
        UiLanguage::ChineseSimplified => translate_zh_cn(key),
        UiLanguage::ChineseTraditional => translate_zh_tw(key),
        UiLanguage::Japanese => translate_japanese(key),
        UiLanguage::Korean => translate_korean(key),
        UiLanguage::Arabic => translate_arabic(key),
    }
}

pub fn document_mode_tooltip(language: UiLanguage, mode: &str) -> &'static str {
    match language {
        UiLanguage::English => match mode {
            "reading" => "Reading mode (Left / right click to switch)",
            "source" => "Source mode (Left / right click to switch)",
            _ => "Editing mode (Left / right click to switch)",
        },
        UiLanguage::ChineseSimplified => match mode {
            "reading" => "阅读模式（左键 / 右键切换）",
            "source" => "源码模式（左键 / 右键切换）",
            _ => "编辑模式（左键 / 右键切换）",
        },
        UiLanguage::ChineseTraditional => match mode {
            "reading" => "閱讀模式（左鍵 / 右鍵切換）",
            "source" => "原始碼模式（左鍵 / 右鍵切換）",
            _ => "編輯模式（左鍵 / 右鍵切換）",
        },
        UiLanguage::Japanese => match mode {
            "reading" => "閲覧モード（左クリック / 右クリックで切替）",
            "source" => "ソースモード（左クリック / 右クリックで切替）",
            _ => "編集モード（左クリック / 右クリックで切替）",
        },
        UiLanguage::Korean => match mode {
            "reading" => "읽기 모드 (왼쪽 / 오른쪽 클릭으로 전환)",
            "source" => "소스 모드 (왼쪽 / 오른쪽 클릭으로 전환)",
            _ => "편집 모드 (왼쪽 / 오른쪽 클릭으로 전환)",
        },
        UiLanguage::Arabic => match mode {
            "reading" => "وضع القراءة (التبديل بالنقر الأيسر / الأيمن)",
            "source" => "وضع المصدر (التبديل بالنقر الأيسر / الأيمن)",
            _ => "وضع التحرير (التبديل بالنقر الأيسر / الأيمن)",
        },
    }
}

#[cfg(test)]
#[test]
fn document_mode_tooltips_are_nonempty_and_distinct_for_every_language_and_mode() {
    let mut tooltips = std::collections::HashSet::new();
    for &language in UiLanguage::supported() {
        let mut switch_hint = None;
        for mode in ["edit", "reading", "source"] {
            let tooltip = document_mode_tooltip(language, mode);
            let (current, action) = tooltip
                .split_once(['(', '（'])
                .expect("mode tooltip must include current mode and mouse controls");
            assert!(!current.trim().is_empty(), "{language:?}: {mode}");
            assert!(tooltip.ends_with([')', '）']), "{language:?}: {mode}");
            let (left, right) = action
                .trim_end_matches([')', '）'])
                .split_once(" / ")
                .expect("mode tooltip must describe both mouse buttons");
            assert!(!left.trim().is_empty(), "{language:?}: {mode}");
            assert!(!right.trim().is_empty(), "{language:?}: {mode}");
            if let Some(expected) = switch_hint {
                assert_eq!(action, expected, "{language:?}: {mode}");
            }
            switch_hint = Some(action);
            assert!(tooltips.insert(tooltip), "duplicate: {language:?}: {mode}");
        }
    }
}

#[cfg(test)]
#[test]
fn document_mode_tooltips_describe_the_current_mode_and_both_mouse_buttons() {
    for (language, expected) in [
        (
            UiLanguage::English,
            [
                "Editing mode (Left / right click to switch)",
                "Reading mode (Left / right click to switch)",
                "Source mode (Left / right click to switch)",
            ],
        ),
        (
            UiLanguage::ChineseSimplified,
            [
                "编辑模式（左键 / 右键切换）",
                "阅读模式（左键 / 右键切换）",
                "源码模式（左键 / 右键切换）",
            ],
        ),
    ] {
        for (mode, expected) in ["edit", "reading", "source"].into_iter().zip(expected) {
            assert_eq!(document_mode_tooltip(language, mode), expected);
        }
    }
}

#[cfg(test)]
#[test]
fn document_mode_tooltips_fall_back_to_edit_for_unknown_modes() {
    for &language in UiLanguage::supported() {
        for mode in ["", "unknown", "Reading", "SOURCE"] {
            assert_eq!(
                document_mode_tooltip(language, mode),
                document_mode_tooltip(language, "edit"),
                "{language:?}: {mode}"
            );
        }
    }
}

pub fn front_matter_fold_summary(language: UiLanguage, count: usize) -> String {
    match language {
        UiLanguage::ChineseSimplified => format!("笔记属性：{count} 个条目"),
        UiLanguage::ChineseTraditional => format!("筆記屬性：{count} 個條目"),
        UiLanguage::Japanese => format!("ノートのプロパティ：{count} 項目"),
        UiLanguage::Korean => format!("노트 속성: {count}개 항목"),
        UiLanguage::Arabic => format!("خصائص الملاحظة: {count} عناصر"),
        UiLanguage::English => format!(
            "Note properties: {count} {}",
            if count == 1 { "entry" } else { "entries" }
        ),
    }
}

#[cfg(test)]
#[test]
fn front_matter_summary_is_localized_and_handles_zero_and_plural_counts() {
    assert_eq!(
        front_matter_fold_summary(UiLanguage::ChineseSimplified, 0),
        "笔记属性：0 个条目"
    );
    assert_eq!(
        front_matter_fold_summary(UiLanguage::ChineseSimplified, 12),
        "笔记属性：12 个条目"
    );
    assert_eq!(
        front_matter_fold_summary(UiLanguage::ChineseTraditional, 2),
        "筆記屬性：2 個條目"
    );
    assert_eq!(
        front_matter_fold_summary(UiLanguage::English, 1),
        "Note properties: 1 entry"
    );
    assert_eq!(
        front_matter_fold_summary(UiLanguage::English, 2),
        "Note properties: 2 entries"
    );
}

pub fn sidebar_visibility_action_label(language: UiLanguage, visible: bool) -> &'static str {
    match (language, visible) {
        (UiLanguage::ChineseSimplified, false) => "显示边栏",
        (UiLanguage::ChineseSimplified, true) => "隐藏边栏",
        (UiLanguage::ChineseTraditional, false) => "顯示側邊欄",
        (UiLanguage::ChineseTraditional, true) => "隱藏側邊欄",
        (UiLanguage::Japanese, false) => "サイドバーを表示",
        (UiLanguage::Japanese, true) => "サイドバーを非表示",
        (UiLanguage::Korean, false) => "사이드바 표시",
        (UiLanguage::Korean, true) => "사이드바 숨기기",
        (UiLanguage::Arabic, false) => "إظهار الشريط الجانبي",
        (UiLanguage::Arabic, true) => "إخفاء الشريط الجانبي",
        (UiLanguage::English, false) => "Show Sidebar",
        (UiLanguage::English, true) => "Hide Sidebar",
    }
}

pub fn outline_action_label(language: UiLanguage, visible: bool) -> &'static str {
    match (language, visible) {
        (UiLanguage::ChineseSimplified, false) => "显示大纲",
        (UiLanguage::ChineseSimplified, true) => "隐藏大纲",
        (UiLanguage::ChineseTraditional, false) => "顯示大綱",
        (UiLanguage::ChineseTraditional, true) => "隱藏大綱",
        (UiLanguage::Japanese, false) => "アウトラインを表示",
        (UiLanguage::Japanese, true) => "アウトラインを非表示",
        (UiLanguage::Korean, false) => "개요 표시",
        (UiLanguage::Korean, true) => "개요 숨기기",
        (UiLanguage::Arabic, false) => "إظهار المخطط",
        (UiLanguage::Arabic, true) => "إخفاء المخطط",
        (UiLanguage::English, false) => "Show Outline",
        (UiLanguage::English, true) => "Hide Outline",
    }
}

pub fn theme_action_label(language: UiLanguage, current_is_dark: bool) -> &'static str {
    match (language, current_is_dark) {
        (UiLanguage::ChineseSimplified, false) => "切换深色",
        (UiLanguage::ChineseSimplified, true) => "切换浅色",
        (UiLanguage::ChineseTraditional, false) => "切換深色",
        (UiLanguage::ChineseTraditional, true) => "切換淺色",
        (UiLanguage::Japanese, false) => "ダークに切り替え",
        (UiLanguage::Japanese, true) => "ライトに切り替え",
        (UiLanguage::Korean, false) => "다크 모드로 전환",
        (UiLanguage::Korean, true) => "라이트 모드로 전환",
        (UiLanguage::Arabic, false) => "التبديل إلى المظهر الداكن",
        (UiLanguage::Arabic, true) => "التبديل إلى المظهر الفاتح",
        (UiLanguage::English, false) => "Switch to Dark Theme",
        (UiLanguage::English, true) => "Switch to Light Theme",
    }
}

pub fn command_action_label(language: UiLanguage, key: &str) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => match key {
            "new_document" => "新建文档",
            "new_tab" => "新建编辑器标签页",
            "quick_open" => "快速打开",
            "find_document" => "在文档中查找",
            "find_files" => "在文件中查找",
            "fold_section" => "折叠当前章节",
            "unfold_section" => "展开当前章节",
            "fold_all" => "折叠所有章节",
            "unfold_all" => "展开所有章节",
            "reset_zoom" => "重置缩放",
            _ => "",
        },
        UiLanguage::ChineseTraditional => match key {
            "new_document" => "新增文件",
            "new_tab" => "新增編輯器分頁",
            "quick_open" => "快速開啟",
            "find_document" => "在文件中尋找",
            "find_files" => "在檔案中尋找",
            "fold_section" => "摺疊目前章節",
            "unfold_section" => "展開目前章節",
            "fold_all" => "摺疊所有章節",
            "unfold_all" => "展開所有章節",
            "reset_zoom" => "重設縮放",
            _ => "",
        },
        UiLanguage::Japanese => match key {
            "new_document" => "新規ドキュメント",
            "new_tab" => "新しいエディタタブ",
            "quick_open" => "クイックオープン",
            "find_document" => "ドキュメント内を検索",
            "find_files" => "ファイル内を検索",
            "fold_section" => "セクションを折りたたむ",
            "unfold_section" => "セクションを展開",
            "fold_all" => "すべてのセクションを折りたたむ",
            "unfold_all" => "すべてのセクションを展開",
            "reset_zoom" => "ズームをリセット",
            _ => "",
        },
        UiLanguage::Korean => match key {
            "new_document" => "새 문서",
            "new_tab" => "새 편집기 탭",
            "quick_open" => "빠른 열기",
            "find_document" => "문서에서 찾기",
            "find_files" => "파일에서 찾기",
            "fold_section" => "현재 섹션 접기",
            "unfold_section" => "현재 섹션 펼치기",
            "fold_all" => "모든 섹션 접기",
            "unfold_all" => "모든 섹션 펼치기",
            "reset_zoom" => "확대/축소 재설정",
            _ => "",
        },
        UiLanguage::Arabic => match key {
            "new_document" => "مستند جديد",
            "new_tab" => "علامة تبويب محرر جديدة",
            "quick_open" => "فتح سريع",
            "find_document" => "بحث في المستند",
            "find_files" => "بحث في الملفات",
            "fold_section" => "طي القسم",
            "unfold_section" => "توسيع القسم",
            "fold_all" => "طي جميع الأقسام",
            "unfold_all" => "توسيع جميع الأقسام",
            "reset_zoom" => "إعادة تعيين التكبير",
            _ => "",
        },
        UiLanguage::English => match key {
            "new_document" => "New Document",
            "new_tab" => "New Editor Tab",
            "quick_open" => "Quick Open",
            "find_document" => "Find in Document",
            "find_files" => "Find in Files",
            "fold_section" => "Fold Current Section",
            "unfold_section" => "Unfold Current Section",
            "fold_all" => "Fold All Sections",
            "unfold_all" => "Unfold All Sections",
            "reset_zoom" => "Reset Zoom",
            _ => "",
        },
    }
}

pub fn close_tab_unsaved_message(language: UiLanguage, title: &str) -> String {
    match language {
        UiLanguage::English => format!("Save changes to \"{title}\"?"),
        UiLanguage::ChineseSimplified => format!("\"{title}\" 有未保存更改需要确认。"),
        UiLanguage::ChineseTraditional => format!("\"{title}\" 有尚未儲存的變更需要確認。"),
        UiLanguage::Japanese => format!("\"{title}\" を保存しますか？"),
        UiLanguage::Korean => format!("\"{title}\" 저장할까요?"),
        UiLanguage::Arabic => format!("حفظ \"{title}\"؟"),
    }
}

pub fn delete_path_message(language: UiLanguage, name: &str) -> String {
    match language {
        UiLanguage::English => format!("Delete \"{name}\"?"),
        UiLanguage::ChineseSimplified => format!("确定要删除 \"{name}\" 吗？此操作不可撤销。"),
        UiLanguage::ChineseTraditional => format!("確定要刪除 \"{name}\" 嗎？此操作無法復原。"),
        UiLanguage::Japanese => format!("\"{name}\" を削除？"),
        UiLanguage::Korean => format!("\"{name}\" 삭제?"),
        UiLanguage::Arabic => format!("حذف \"{name}\"؟"),
    }
}

pub fn delete_items_message(language: UiLanguage, count: usize) -> String {
    match language {
        UiLanguage::English => format!("Delete {count} items?"),
        UiLanguage::ChineseSimplified => format!("确定要删除 {count} 项吗？此操作不可撤销。"),
        UiLanguage::ChineseTraditional => format!("確定要刪除 {count} 項嗎？此操作無法復原。"),
        UiLanguage::Japanese => format!("{count} 件を削除？"),
        UiLanguage::Korean => format!("{count}개 삭제?"),
        UiLanguage::Arabic => format!("حذف {count} عناصر؟"),
    }
}

pub fn workspace_search_summary(
    language: UiLanguage,
    total_matches: usize,
    file_count: usize,
) -> String {
    match language {
        UiLanguage::English => format!("{total_matches}/{file_count}"),
        UiLanguage::ChineseSimplified => format!("{total_matches} 个结果，{file_count} 个文件"),
        UiLanguage::ChineseTraditional => format!("{total_matches} 個結果，{file_count} 個檔案"),
        UiLanguage::Japanese => format!("{total_matches}/{file_count}"),
        UiLanguage::Korean => format!("{total_matches}/{file_count}"),
        UiLanguage::Arabic => format!("{total_matches}/{file_count}"),
    }
}

pub fn untitled_title(language: UiLanguage, index: usize) -> String {
    let base = translate(language, TextKey::Untitled);
    if index <= 1 {
        base.to_string()
    } else {
        format!("{base} {index}")
    }
}

pub fn delete_items_label(language: UiLanguage, count: usize) -> String {
    let delete = translate(language, TextKey::Delete);
    action_items_label(language, delete, count)
}

pub fn action_items_label(language: UiLanguage, action: &str, count: usize) -> String {
    match language {
        UiLanguage::English => format!("{action} ({count} items)"),
        UiLanguage::ChineseSimplified => format!("{action} ({count} 项)"),
        UiLanguage::ChineseTraditional => format!("{action} ({count} 項)"),
        UiLanguage::Japanese => format!("{action} ({count} 件)"),
        UiLanguage::Korean => format!("{action} ({count}개)"),
        UiLanguage::Arabic => format!("{action} ({count} عناصر)"),
    }
}

pub fn search_continue_in_file_label(language: UiLanguage, next_line: usize) -> String {
    match language {
        UiLanguage::ChineseSimplified => format!("继续搜索此文件（从第 {next_line} 行起）"),
        UiLanguage::ChineseTraditional => format!("繼續搜尋此檔案（從第 {next_line} 行起）"),
        UiLanguage::Japanese => format!("このファイルを{next_line}行目から続けて検索"),
        UiLanguage::Korean => format!("이 파일을 {next_line}행부터 계속 검색"),
        UiLanguage::Arabic => format!("متابعة البحث من السطر {next_line}"),
        UiLanguage::English => format!("Continue searching from line {next_line}"),
    }
}

pub fn format_markdown_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "格式化 Markdown",
        UiLanguage::ChineseTraditional => "格式化 Markdown",
        UiLanguage::Japanese => "Markdown を整形",
        UiLanguage::Korean => "Markdown 서식 정리",
        UiLanguage::Arabic => "تنسيق Markdown",
        UiLanguage::English => "Format Markdown",
    }
}

pub fn format_whole_document_prompt(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "未选中任何文本。是否格式化全文？",
        UiLanguage::ChineseTraditional => "未選取任何文字。是否格式化全文？",
        UiLanguage::Japanese => "選択範囲がありません。文書全体を整形しますか？",
        UiLanguage::Korean => "선택된 텍스트가 없습니다. 문서 전체를 정리할까요?",
        UiLanguage::Arabic => "لا يوجد تحديد. هل تريد تنسيق المستند بالكامل؟",
        UiLanguage::English => "Nothing is selected. Format the whole document?",
    }
}

pub fn theme_auto_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "自动",
        UiLanguage::ChineseTraditional => "自動",
        UiLanguage::Japanese => "自動",
        UiLanguage::Korean => "자동",
        UiLanguage::Arabic => "تلقائي",
        UiLanguage::English => "Auto",
    }
}

pub fn outline_title(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "大纲",
        UiLanguage::ChineseTraditional => "大綱",
        UiLanguage::Japanese => "アウトライン",
        UiLanguage::Korean => "개요",
        UiLanguage::Arabic => "المخطط",
        UiLanguage::English => "Outline",
    }
}

pub fn outline_empty(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "当前文档没有标题",
        UiLanguage::ChineseTraditional => "目前文件沒有標題",
        UiLanguage::Japanese => "見出しはありません",
        UiLanguage::Korean => "제목이 없습니다",
        UiLanguage::Arabic => "لا توجد عناوين",
        UiLanguage::English => "No headings",
    }
}

pub fn indentation_picker_placeholder(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "搜索缩进方式",
        UiLanguage::ChineseTraditional => "搜尋縮排方式",
        UiLanguage::Japanese => "インデントを検索",
        UiLanguage::Korean => "들여쓰기 검색",
        UiLanguage::Arabic => "بحث عن المسافة البادئة",
        UiLanguage::English => "Search indentation",
    }
}

pub fn no_matches_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "没有匹配项",
        UiLanguage::ChineseTraditional => "沒有相符項目",
        UiLanguage::Japanese => "一致なし",
        UiLanguage::Korean => "일치 없음",
        UiLanguage::Arabic => "لا نتائج",
        UiLanguage::English => "No matches",
    }
}

pub fn indentation_picker_item(language: UiLanguage, tabs: bool, size: usize) -> (String, String) {
    match (language, tabs) {
        (UiLanguage::ChineseSimplified, false) => (
            format!("缩进: 空格 {size}"),
            format!("将文档缩进转换为每级 {size} 个空格"),
        ),
        (UiLanguage::ChineseSimplified, true) => (
            format!("缩进: 制表符 {size}"),
            format!("将文档缩进转换为制表符，宽度 {size}"),
        ),
        (UiLanguage::ChineseTraditional, false) => (
            format!("縮排: 空格 {size}"),
            format!("轉換為每層 {size} 個空格"),
        ),
        (UiLanguage::ChineseTraditional, true) => (
            format!("縮排: Tab {size}"),
            format!("轉換為 Tab，寬度 {size}"),
        ),
        (UiLanguage::Japanese, false) => (
            format!("インデント: スペース {size}"),
            format!("1 段に {size} スペース"),
        ),
        (UiLanguage::Japanese, true) => (
            format!("インデント: タブ {size}"),
            format!("幅 {size} のタブを使用"),
        ),
        (UiLanguage::Korean, false) => (
            format!("들여쓰기: 공백 {size}"),
            format!("단계마다 공백 {size}개 사용"),
        ),
        (UiLanguage::Korean, true) => (
            format!("들여쓰기: 탭 {size}"),
            format!("너비 {size} 탭 사용"),
        ),
        (UiLanguage::Arabic, false) => (
            format!("المسافة: فراغات {size}"),
            format!("{size} فراغات لكل مستوى"),
        ),
        (UiLanguage::Arabic, true) => (
            format!("المسافة: تبويبات {size}"),
            format!("تبويبات بعرض {size}"),
        ),
        (UiLanguage::English, false) => (
            format!("Indent: Spaces {size}"),
            format!("Use {size} spaces per level"),
        ),
        (UiLanguage::English, true) => (
            format!("Indent: Tabs {size}"),
            format!("Use tabs with width {size}"),
        ),
    }
}

pub fn status_indent_parts(
    language: UiLanguage,
    tabs: bool,
    size: usize,
) -> (&'static str, String) {
    match (language, tabs) {
        (UiLanguage::ChineseSimplified, false) => ("缩进", format!("空格 {size}")),
        (UiLanguage::ChineseSimplified, true) => ("缩进", format!("制表符 {size}")),
        (UiLanguage::ChineseTraditional, false) => ("縮排", format!("空格 {size}")),
        (UiLanguage::ChineseTraditional, true) => ("縮排", format!("Tab {size}")),
        (UiLanguage::Japanese, false) => ("インデント", format!("スペース {size}")),
        (UiLanguage::Japanese, true) => ("インデント", format!("タブ {size}")),
        (UiLanguage::Korean, false) => ("들여쓰기", format!("공백 {size}")),
        (UiLanguage::Korean, true) => ("들여쓰기", format!("탭 {size}")),
        (UiLanguage::Arabic, false) => ("المسافة", format!("فراغات {size}")),
        (UiLanguage::Arabic, true) => ("المسافة", format!("تبويبات {size}")),
        (UiLanguage::English, false) => ("Indent", format!("Spaces {size}")),
        (UiLanguage::English, true) => ("Indent", format!("Tabs {size}")),
    }
}

pub fn cursor_status_label(
    language: UiLanguage,
    line: usize,
    col: usize,
    selected_chars: usize,
) -> String {
    if selected_chars > 0 {
        match language {
            UiLanguage::ChineseSimplified => {
                format!("行 {line} 列 {col} (选择 {selected_chars} 字符)")
            }
            UiLanguage::ChineseTraditional => {
                format!("行 {line} 欄 {col} (選取 {selected_chars} 字元)")
            }
            _ => format!("Ln {line}, Col {col} ({selected_chars} selected)"),
        }
    } else {
        match language {
            UiLanguage::ChineseSimplified => format!("行 {line} 列 {col}"),
            UiLanguage::ChineseTraditional => format!("行 {line} 欄 {col}"),
            _ => format!("Ln {line}, Col {col}"),
        }
    }
}

pub fn text_input_menu_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "cut") => "剪切",
        (UiLanguage::ChineseSimplified, "copy") => "复制",
        (UiLanguage::ChineseSimplified, "paste") => "粘贴",
        (UiLanguage::ChineseSimplified, "select_all") => "全选",
        (UiLanguage::ChineseTraditional, "cut") => "剪下",
        (UiLanguage::ChineseTraditional, "copy") => "複製",
        (UiLanguage::ChineseTraditional, "paste") => "貼上",
        (UiLanguage::ChineseTraditional, "select_all") => "全選",
        (UiLanguage::Japanese, "cut") => "切り取り",
        (UiLanguage::Japanese, "copy") => "コピー",
        (UiLanguage::Japanese, "paste") => "貼り付け",
        (UiLanguage::Japanese, "select_all") => "すべて選択",
        (UiLanguage::Korean, "cut") => "잘라내기",
        (UiLanguage::Korean, "copy") => "복사",
        (UiLanguage::Korean, "paste") => "붙여넣기",
        (UiLanguage::Korean, "select_all") => "전체 선택",
        (UiLanguage::Arabic, "cut") => "قص",
        (UiLanguage::Arabic, "copy") => "نسخ",
        (UiLanguage::Arabic, "paste") => "لصق",
        (UiLanguage::Arabic, "select_all") => "تحديد الكل",
        (UiLanguage::English, "cut") => "Cut",
        (UiLanguage::English, "copy") => "Copy",
        (UiLanguage::English, "paste") => "Paste",
        (UiLanguage::English, "select_all") => "Select All",
        _ => "",
    }
}

/// Command palette entries that have no existing `TextKey`. Columns follow the
/// `UiLanguage` declaration order.
const COMMAND_LABELS: &[(&str, [&str; 6])] = &[
    (
        "duplicate_line",
        [
            "Duplicate Line",
            "复制当前行",
            "複製目前行",
            "行を複製",
            "행 복제",
            "تكرار السطر",
        ],
    ),
    (
        "delete_line",
        [
            "Delete Line",
            "删除当前行",
            "刪除目前行",
            "行を削除",
            "행 삭제",
            "حذف السطر",
        ],
    ),
    (
        "move_line_up",
        [
            "Move Line Up",
            "上移当前行",
            "上移目前行",
            "行を上へ移動",
            "행 위로 이동",
            "نقل السطر لأعلى",
        ],
    ),
    (
        "move_line_down",
        [
            "Move Line Down",
            "下移当前行",
            "下移目前行",
            "行を下へ移動",
            "행 아래로 이동",
            "نقل السطر لأسفل",
        ],
    ),
    (
        "join_lines",
        [
            "Join Lines",
            "合并行",
            "合併行",
            "行を結合",
            "행 병합",
            "دمج الأسطر",
        ],
    ),
    (
        "toggle_comment",
        [
            "Toggle Comment",
            "切换注释",
            "切換註解",
            "コメントの切り替え",
            "주석 전환",
            "تبديل التعليق",
        ],
    ),
    (
        "select_next_occurrence",
        [
            "Select Next Occurrence",
            "选择下一个匹配项",
            "選取下一個相符項",
            "次の一致を選択",
            "다음 항목 선택",
            "تحديد التطابق التالي",
        ],
    ),
    (
        "skip_occurrence",
        [
            "Skip Occurrence",
            "跳过下一个匹配项",
            "跳過下一個相符項",
            "次の一致をスキップ",
            "다음 항목 건너뛰기",
            "تخطي التطابق التالي",
        ],
    ),
    (
        "select_all_occurrences",
        [
            "Select All Occurrences",
            "选择所有匹配项",
            "選取所有相符項",
            "すべての一致を選択",
            "모든 항목 선택",
            "تحديد كل التطابقات",
        ],
    ),
    (
        "add_cursor_above",
        [
            "Add Cursor Above",
            "在上方添加光标",
            "在上方新增游標",
            "上にカーソルを追加",
            "위에 커서 추가",
            "إضافة مؤشر أعلى",
        ],
    ),
    (
        "add_cursor_below",
        [
            "Add Cursor Below",
            "在下方添加光标",
            "在下方新增游標",
            "下にカーソルを追加",
            "아래에 커서 추가",
            "إضافة مؤشر أسفل",
        ],
    ),
    (
        "toggle_word_wrap",
        [
            "Toggle Word Wrap",
            "切换自动换行",
            "切換自動換行",
            "折り返しの切り替え",
            "자동 줄바꿈 전환",
            "تبديل التفاف النص",
        ],
    ),
    (
        "toggle_left_align",
        [
            "Toggle Left Alignment",
            "切换左对齐",
            "切換靠左對齊",
            "左揃えの切り替え",
            "왼쪽 정렬 전환",
            "تبديل المحاذاة لليسار",
        ],
    ),
    (
        "split_right",
        [
            "Split Editor Right",
            "向右拆分编辑器",
            "向右分割編輯器",
            "エディタを右に分割",
            "편집기 오른쪽 분할",
            "تقسيم المحرر لليمين",
        ],
    ),
    (
        "split_down",
        [
            "Split Editor Down",
            "向下拆分编辑器",
            "向下分割編輯器",
            "エディタを下に分割",
            "편집기 아래로 분할",
            "تقسيم المحرر لأسفل",
        ],
    ),
    (
        "focus_next_pane",
        [
            "Focus Next Pane",
            "聚焦下一个面板",
            "聚焦下一個窗格",
            "次のペインへ移動",
            "다음 패널로 이동",
            "التركيز على اللوحة التالية",
        ],
    ),
    (
        "reopen_closed_tab",
        [
            "Reopen Closed Tab",
            "重新打开已关闭标签页",
            "重新開啟已關閉分頁",
            "閉じたタブを再度開く",
            "닫은 탭 다시 열기",
            "إعادة فتح علامة التبويب",
        ],
    ),
    (
        "next_tab",
        [
            "Next Tab",
            "下一个标签页",
            "下一個分頁",
            "次のタブ",
            "다음 탭",
            "علامة التبويب التالية",
        ],
    ),
    (
        "previous_tab",
        [
            "Previous Tab",
            "上一个标签页",
            "上一個分頁",
            "前のタブ",
            "이전 탭",
            "علامة التبويب السابقة",
        ],
    ),
];

fn command_label_index(language: UiLanguage) -> usize {
    match language {
        UiLanguage::English => 0,
        UiLanguage::ChineseSimplified => 1,
        UiLanguage::ChineseTraditional => 2,
        UiLanguage::Japanese => 3,
        UiLanguage::Korean => 4,
        UiLanguage::Arabic => 5,
    }
}

pub fn command_label(language: UiLanguage, key: &str) -> &'static str {
    COMMAND_LABELS
        .iter()
        .find(|(label_key, _)| *label_key == key)
        .map(|(_, labels)| labels[command_label_index(language)])
        .unwrap_or("")
}

pub fn format_extra_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "highlight") => "高亮",
        (UiLanguage::ChineseSimplified, "underline") => "下划线",
        (UiLanguage::ChineseSimplified, "superscript") => "上标",
        (UiLanguage::ChineseSimplified, "subscript") => "下标",
        (UiLanguage::ChineseSimplified, "footnote") => "脚注",
        (UiLanguage::ChineseSimplified, "callout_tip") => "提示块",
        (UiLanguage::ChineseSimplified, "more_formats") => "更多格式",
        (UiLanguage::ChineseTraditional, "highlight") => "高亮",
        (UiLanguage::ChineseTraditional, "underline") => "底線",
        (UiLanguage::ChineseTraditional, "superscript") => "上標",
        (UiLanguage::ChineseTraditional, "subscript") => "下標",
        (UiLanguage::ChineseTraditional, "footnote") => "腳註",
        (UiLanguage::ChineseTraditional, "callout_tip") => "提示區塊",
        (UiLanguage::ChineseTraditional, "more_formats") => "更多格式",
        (UiLanguage::Japanese, "highlight") => "ハイライト",
        (UiLanguage::Japanese, "underline") => "下線",
        (UiLanguage::Japanese, "superscript") => "上付き",
        (UiLanguage::Japanese, "subscript") => "下付き",
        (UiLanguage::Japanese, "footnote") => "脚注",
        (UiLanguage::Japanese, "callout_tip") => "ヒント枠",
        (UiLanguage::Japanese, "more_formats") => "その他の書式",
        (UiLanguage::Korean, "highlight") => "강조",
        (UiLanguage::Korean, "underline") => "밑줄",
        (UiLanguage::Korean, "superscript") => "위 첨자",
        (UiLanguage::Korean, "subscript") => "아래 첨자",
        (UiLanguage::Korean, "footnote") => "각주",
        (UiLanguage::Korean, "callout_tip") => "팁 블록",
        (UiLanguage::Korean, "more_formats") => "더 많은 서식",
        (UiLanguage::Arabic, "highlight") => "تمييز",
        (UiLanguage::Arabic, "underline") => "تسطير",
        (UiLanguage::Arabic, "superscript") => "مرتفع",
        (UiLanguage::Arabic, "subscript") => "منخفض",
        (UiLanguage::Arabic, "footnote") => "حاشية",
        (UiLanguage::Arabic, "callout_tip") => "مربع نصيحة",
        (UiLanguage::Arabic, "more_formats") => "تنسيقات أخرى",
        (UiLanguage::English, "highlight") => "Highlight",
        (UiLanguage::English, "underline") => "Underline",
        (UiLanguage::English, "superscript") => "Superscript",
        (UiLanguage::English, "subscript") => "Subscript",
        (UiLanguage::English, "footnote") => "Footnote",
        (UiLanguage::English, "callout_tip") => "Tip Callout",
        (UiLanguage::English, "more_formats") => "More Formats",
        _ => "",
    }
}

pub fn settings_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::English, "ui_corners") => "Corners",
        (UiLanguage::English, "corners_square") => "Square",
        (UiLanguage::English, "corners_half") => "Rounded",
        (UiLanguage::English, "corners_full") => "Fully rounded",
        (UiLanguage::ChineseSimplified, "ui_corners") => "圆角",
        (UiLanguage::ChineseSimplified, "corners_square") => "直角",
        (UiLanguage::ChineseSimplified, "corners_half") => "半圆角",
        (UiLanguage::ChineseSimplified, "corners_full") => "全圆角",
        (UiLanguage::ChineseTraditional, "ui_corners") => "圓角",
        (UiLanguage::ChineseTraditional, "corners_square") => "直角",
        (UiLanguage::ChineseTraditional, "corners_half") => "半圓角",
        (UiLanguage::ChineseTraditional, "corners_full") => "全圓角",
        (UiLanguage::Japanese, "ui_corners") => "角の丸み",
        (UiLanguage::Japanese, "corners_square") => "なし",
        (UiLanguage::Japanese, "corners_half") => "角丸",
        (UiLanguage::Japanese, "corners_full") => "最大",
        (UiLanguage::Korean, "ui_corners") => "모서리",
        (UiLanguage::Korean, "corners_square") => "직각",
        (UiLanguage::Korean, "corners_half") => "둥글게",
        (UiLanguage::Korean, "corners_full") => "완전 둥글게",
        (UiLanguage::Arabic, "ui_corners") => "الزوايا",
        (UiLanguage::Arabic, "corners_square") => "حادة",
        (UiLanguage::Arabic, "corners_half") => "مستديرة",
        (UiLanguage::Arabic, "corners_full") => "مستديرة تمامًا",
        (UiLanguage::ChineseSimplified, "editor_display") => "编辑器显示",
        (UiLanguage::ChineseSimplified, "show_whitespace") => "显示空白符",
        (UiLanguage::ChineseSimplified, "highlight_line") => "高亮行背景",
        (UiLanguage::ChineseSimplified, "default_left_align") => "默认左对齐",
        (UiLanguage::ChineseSimplified, "format_toolbar") => "格式工具栏",
        (UiLanguage::ChineseSimplified, "auto_save") => "自动保存",
        (UiLanguage::ChineseSimplified, "auto_pairing") => "符号自动配对",
        (UiLanguage::ChineseSimplified, "simple_mode") => "简洁模式",
        (UiLanguage::ChineseSimplified, "sidebar_always_dark") => "边栏始终深色",
        (UiLanguage::ChineseTraditional, "editor_display") => "編輯器顯示",
        (UiLanguage::ChineseTraditional, "show_whitespace") => "顯示空白字元",
        (UiLanguage::ChineseTraditional, "highlight_line") => "高亮行背景",
        (UiLanguage::ChineseTraditional, "default_left_align") => "預設靠左對齊",
        (UiLanguage::ChineseTraditional, "format_toolbar") => "格式工具列",
        (UiLanguage::ChineseTraditional, "auto_save") => "自動儲存",
        (UiLanguage::ChineseTraditional, "auto_pairing") => "自動配對",
        (UiLanguage::ChineseTraditional, "simple_mode") => "簡潔模式",
        (UiLanguage::ChineseTraditional, "sidebar_always_dark") => "側邊欄始終深色",
        (UiLanguage::Japanese, "editor_display") => "エディタ表示",
        (UiLanguage::Japanese, "show_whitespace") => "空白を表示",
        (UiLanguage::Japanese, "highlight_line") => "行背景を強調",
        (UiLanguage::Japanese, "default_left_align") => "既定で左揃え",
        (UiLanguage::Japanese, "format_toolbar") => "書式ツールバー",
        (UiLanguage::Japanese, "auto_save") => "自動保存",
        (UiLanguage::Japanese, "auto_pairing") => "自動ペアリング",
        (UiLanguage::Japanese, "simple_mode") => "シンプルモード",
        (UiLanguage::Japanese, "sidebar_always_dark") => "サイドバーを常にダークに",
        (UiLanguage::Korean, "editor_display") => "편집기 표시",
        (UiLanguage::Korean, "show_whitespace") => "공백 표시",
        (UiLanguage::Korean, "highlight_line") => "줄 배경 강조",
        (UiLanguage::Korean, "default_left_align") => "기본 왼쪽 정렬",
        (UiLanguage::Korean, "format_toolbar") => "서식 도구 모음",
        (UiLanguage::Korean, "auto_save") => "자동 저장",
        (UiLanguage::Korean, "auto_pairing") => "자동 짝 맞춤",
        (UiLanguage::Korean, "simple_mode") => "심플 모드",
        (UiLanguage::Korean, "sidebar_always_dark") => "사이드바 항상 다크",
        (UiLanguage::Arabic, "editor_display") => "عرض المحرر",
        (UiLanguage::Arabic, "show_whitespace") => "إظهار الفراغات",
        (UiLanguage::Arabic, "highlight_line") => "تمييز السطر",
        (UiLanguage::Arabic, "default_left_align") => "محاذاة لليسار افتراضيًا",
        (UiLanguage::Arabic, "format_toolbar") => "شريط التنسيق",
        (UiLanguage::Arabic, "auto_save") => "الحفظ التلقائي",
        (UiLanguage::Arabic, "auto_pairing") => "الإقران التلقائي",
        (UiLanguage::Arabic, "simple_mode") => "الوضع البسيط",
        (UiLanguage::Arabic, "sidebar_always_dark") => "الشريط الجانبي داكن دائمًا",
        (UiLanguage::English, "editor_display") => "Editor Display",
        (UiLanguage::English, "show_whitespace") => "Show Whitespace",
        (UiLanguage::English, "highlight_line") => "Highlight Line",
        (UiLanguage::English, "default_left_align") => "Default Left Alignment",
        (UiLanguage::English, "format_toolbar") => "Format Toolbar",
        (UiLanguage::English, "auto_save") => "Auto Save",
        (UiLanguage::English, "auto_pairing") => "Auto-pairing",
        (UiLanguage::English, "simple_mode") => "Simple Mode",
        (UiLanguage::English, "sidebar_always_dark") => "Sidebar Always Dark",
        _ => "",
    }
}

pub fn boolean_option_label(language: UiLanguage, enabled: bool) -> &'static str {
    match (language, enabled) {
        (UiLanguage::ChineseSimplified, false) => "关闭",
        (UiLanguage::ChineseSimplified, true) => "开启",
        (UiLanguage::ChineseTraditional, false) => "關閉",
        (UiLanguage::ChineseTraditional, true) => "開啟",
        (UiLanguage::Japanese, false) => "オフ",
        (UiLanguage::Japanese, true) => "オン",
        (UiLanguage::Korean, false) => "끔",
        (UiLanguage::Korean, true) => "켬",
        (UiLanguage::Arabic, false) => "إيقاف",
        (UiLanguage::Arabic, true) => "تشغيل",
        (UiLanguage::English, false) => "Off",
        (UiLanguage::English, true) => "On",
    }
}

pub fn attachment_settings_label(language: UiLanguage, key: &str) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => match key {
            "section" => "附件与链接",
            "location" => "保存位置",
            "current_file" => "当前文档目录",
            "workspace_root" => "工作区目录",
            "workspace_folder" => "工作区指定目录",
            "current_file_subfolder" => "当前目录子文件夹",
            "external_folder" => "外部指定目录",
            "folder" => "附件目录",
            "folder_template" => "目录模板",
            "file_name_help" => "当前文档名称，不含最后一个扩展名",
            "folder_name_help" => "当前文档所在文件夹名称，仅最后一级",
            "template_error" => "提示：",
            "template_error_variable" => {
                "仅支持 ${fileName} 和 ${folderName}，请检查变量名称和括号；普通 $ 可写为 $$。"
            }
            "template_error_path" => "请使用相对子目录，不可包含 ..、绝对路径或非法文件名。",
            "template_error_file_name" => "当前文档名称无法用作附件目录名。",
            "template_error_folder_name" => "当前文档所在文件夹没有可用的目录名称。",
            "external_folder_path" => "外部目录",
            "choose_external_folder" => "选择外部附件目录",
            "code_block_line_numbers" => "代码块行号",
            "code_block_word_wrap" => "代码块自动换行",
            "syntax" => "链接语法",
            "markdown" => "Markdown",
            "wikilink" => "WikiLink",
            "path_style" => "链接路径格式",
            "relative" => "文档相对",
            "workspace_absolute" => "工作区根相对",
            "shortest" => "仅文件名（重名时补路径）",
            "update_links" => "移动后自动更新链接",
            "search" => "搜索...",
            _ => "",
        },
        UiLanguage::ChineseTraditional => match key {
            "section" => "附件與連結",
            "location" => "儲存位置",
            "current_file" => "目前文件目錄",
            "workspace_root" => "工作區目錄",
            "workspace_folder" => "工作區指定目錄",
            "current_file_subfolder" => "目前目錄子資料夾",
            "external_folder" => "外部指定目錄",
            "folder" => "附件目錄",
            "folder_template" => "目錄範本",
            "file_name_help" => "目前文件名稱，不含最後一個副檔名",
            "folder_name_help" => "目前文件所在資料夾名稱，僅最後一層",
            "template_error" => "提示：",
            "template_error_variable" => {
                "僅支援 ${fileName} 和 ${folderName}，請檢查變數名稱和括號；一般 $ 可寫為 $$。"
            }
            "template_error_path" => "請使用相對子目錄，不可包含 ..、絕對路徑或無效檔名。",
            "template_error_file_name" => "目前文件名稱無法用作附件目錄名。",
            "template_error_folder_name" => "目前文件所在資料夾沒有可用的目錄名稱。",
            "external_folder_path" => "外部目錄",
            "choose_external_folder" => "選擇外部附件目錄",
            "code_block_line_numbers" => "程式碼區塊行號",
            "code_block_word_wrap" => "程式碼區塊自動換行",
            "syntax" => "連結語法",
            "markdown" => "Markdown",
            "wikilink" => "WikiLink",
            "path_style" => "連結路徑格式",
            "relative" => "文件相對",
            "workspace_absolute" => "工作區根相對",
            "shortest" => "僅檔名（重名時補路徑）",
            "update_links" => "移動後自動更新連結",
            "search" => "搜尋...",
            _ => "",
        },
        _ => match key {
            "section" => "Attachments & Links",
            "location" => "Save Location",
            "current_file" => "Document Folder",
            "workspace_root" => "Workspace Folder",
            "workspace_folder" => "Workspace Folder",
            "current_file_subfolder" => "Document Subfolder",
            "external_folder" => "External Folder",
            "folder" => "Attachment Folder",
            "folder_template" => "Folder Template",
            "file_name_help" => "Document name without its final extension",
            "folder_name_help" => "Name of the document's immediate parent folder",
            "template_error" => "Notice:",
            "template_error_variable" => {
                "Only ${fileName} and ${folderName} are supported. Check the variable and braces; use $$ for a literal $."
            }
            "template_error_path" => {
                "Use a relative subfolder without '..', absolute paths or invalid filenames."
            }
            "template_error_file_name" => {
                "The document name cannot be used as an attachment folder name."
            }
            "template_error_folder_name" => {
                "The document's parent folder has no usable directory name."
            }
            "external_folder_path" => "External Folder",
            "choose_external_folder" => "Choose External Attachment Folder",
            "code_block_line_numbers" => "Code Block Line Numbers",
            "code_block_word_wrap" => "Code Block Word Wrap",
            "syntax" => "Link Syntax",
            "markdown" => "Markdown",
            "wikilink" => "WikiLink",
            "path_style" => "Link Path Format",
            "relative" => "Document Relative",
            "workspace_absolute" => "Workspace Relative",
            "shortest" => "Filename (unique path if needed)",
            "update_links" => "Update Links After Move",
            "search" => "Search...",
            _ => "",
        },
    }
}

pub fn daily_notes_settings_label(language: UiLanguage, key: &str) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => match key {
            "section" => "今日日记",
            "folder" => "笔记文件夹",
            "template" => "模板文件",
            "date_format" => "文件名格式",
            "hint" => {
                "相对于工作区。文件夹留空时使用 00-NOTES；模板留空时自动使用 10-TEMPLATES 中的模板。"
            }
            _ => "",
        },
        UiLanguage::ChineseTraditional => match key {
            "section" => "今日日記",
            "folder" => "筆記資料夾",
            "template" => "範本檔案",
            "date_format" => "檔名格式",
            "hint" => {
                "相對於工作區。資料夾留空時使用 00-NOTES；範本留空時自動使用 10-TEMPLATES 中的範本。"
            }
            _ => "",
        },
        UiLanguage::Japanese => match key {
            "section" => "デイリーノート",
            "folder" => "ノートフォルダー",
            "template" => "テンプレートファイル",
            "date_format" => "ファイル名の形式",
            "hint" => {
                "ワークスペースからの相対パスです。フォルダーが空なら 00-NOTES、テンプレートが空なら 10-TEMPLATES を自動使用します。"
            }
            _ => "",
        },
        UiLanguage::Korean => match key {
            "section" => "데일리 노트",
            "folder" => "노트 폴더",
            "template" => "템플릿 파일",
            "date_format" => "파일 이름 형식",
            "hint" => {
                "작업 공간 기준 상대 경로입니다. 폴더가 비어 있으면 00-NOTES, 템플릿이 비어 있으면 10-TEMPLATES를 자동 사용합니다."
            }
            _ => "",
        },
        UiLanguage::Arabic => match key {
            "section" => "الملاحظات اليومية",
            "folder" => "مجلد الملاحظات",
            "template" => "ملف القالب",
            "date_format" => "تنسيق اسم الملف",
            "hint" => {
                "مسار نسبي إلى مساحة العمل. المجلد الفارغ يستخدم 00-NOTES، والقالب الفارغ يُكتشف تلقائيًا في 10-TEMPLATES."
            }
            _ => "",
        },
        UiLanguage::English => match key {
            "section" => "Daily Notes",
            "folder" => "Notes Folder",
            "template" => "Template File",
            "date_format" => "File Name Format",
            "hint" => {
                "Relative to the workspace. Empty folder uses 00-NOTES; empty template auto-detects 10-TEMPLATES."
            }
            _ => "",
        },
    }
}

pub fn config_file_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "配置文件",
        UiLanguage::ChineseTraditional => "設定檔",
        UiLanguage::Japanese => "設定ファイル",
        UiLanguage::Korean => "설정 파일",
        UiLanguage::Arabic => "ملف الإعدادات",
        UiLanguage::English => "Config File",
    }
}

pub fn config_applied_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "配置已生效",
        UiLanguage::ChineseTraditional => "設定已套用",
        UiLanguage::Japanese => "設定を適用しました",
        UiLanguage::Korean => "설정을 적용했습니다",
        UiLanguage::Arabic => "تم تطبيق الإعدادات",
        UiLanguage::English => "Configuration applied",
    }
}

pub fn config_invalid_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "配置格式错误",
        UiLanguage::ChineseTraditional => "設定格式錯誤",
        UiLanguage::Japanese => "設定の形式が不正です",
        UiLanguage::Korean => "설정 형식 오류",
        UiLanguage::Arabic => "تنسيق الإعدادات غير صالح",
        UiLanguage::English => "Invalid configuration",
    }
}

pub fn daily_notes_action_label(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::ChineseSimplified => "打开今日日记",
        UiLanguage::ChineseTraditional => "開啟今日日記",
        UiLanguage::Japanese => "今日のデイリーノートを開く",
        UiLanguage::Korean => "오늘의 데일리 노트 열기",
        UiLanguage::Arabic => "فتح ملاحظة اليوم",
        UiLanguage::English => "Open Today's Daily Note",
    }
}

pub fn move_tab_to_pane_label(language: UiLanguage, pane_number: usize) -> String {
    match language {
        UiLanguage::ChineseSimplified => format!("移动到分屏 {pane_number}"),
        UiLanguage::ChineseTraditional => format!("移動到分割畫面 {pane_number}"),
        UiLanguage::Japanese => format!("ペイン {pane_number} に移動"),
        UiLanguage::Korean => format!("분할 {pane_number}(으)로 이동"),
        UiLanguage::Arabic => format!("نقل إلى الجزء {pane_number}"),
        UiLanguage::English => format!("Move to Pane {pane_number}"),
    }
}

pub fn preview_action_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "fullscreen") => "全屏预览",
        (UiLanguage::ChineseSimplified, "fit_width") => "自适应宽度",
        (UiLanguage::ChineseSimplified, "zoom_in") => "放大",
        (UiLanguage::ChineseSimplified, "zoom_out") => "缩小",
        (UiLanguage::ChineseSimplified, "edit_code") => "编辑代码",
        (UiLanguage::ChineseTraditional, "fullscreen") => "全螢幕預覽",
        (UiLanguage::ChineseTraditional, "fit_width") => "符合寬度",
        (UiLanguage::ChineseTraditional, "zoom_in") => "放大",
        (UiLanguage::ChineseTraditional, "zoom_out") => "縮小",
        (UiLanguage::ChineseTraditional, "edit_code") => "編輯程式碼",
        (UiLanguage::Japanese, "fullscreen") => "全画面プレビュー",
        (UiLanguage::Japanese, "fit_width") => "幅に合わせる",
        (UiLanguage::Japanese, "zoom_in") => "拡大",
        (UiLanguage::Japanese, "zoom_out") => "縮小",
        (UiLanguage::Japanese, "edit_code") => "コードを編集",
        (UiLanguage::Korean, "fullscreen") => "전체 화면 미리보기",
        (UiLanguage::Korean, "fit_width") => "너비에 맞추기",
        (UiLanguage::Korean, "zoom_in") => "확대",
        (UiLanguage::Korean, "zoom_out") => "축소",
        (UiLanguage::Korean, "edit_code") => "코드 편집",
        (UiLanguage::Arabic, "fullscreen") => "معاينة ملء الشاشة",
        (UiLanguage::Arabic, "fit_width") => "ملاءمة العرض",
        (UiLanguage::Arabic, "zoom_in") => "تكبير",
        (UiLanguage::Arabic, "zoom_out") => "تصغير",
        (UiLanguage::Arabic, "edit_code") => "تحرير التعليمات البرمجية",
        (_, "fullscreen") => "Fullscreen Preview",
        (_, "fit_width") => "Fit Width",
        (_, "zoom_in") => "Zoom In",
        (_, "zoom_out") => "Zoom Out",
        (_, "edit_code") => "Edit Code",
        _ => "",
    }
}

pub fn adjustment_label(language: UiLanguage, increase: bool) -> &'static str {
    match (language, increase) {
        (UiLanguage::ChineseSimplified, true) => "增大",
        (UiLanguage::ChineseSimplified, false) => "减小",
        (UiLanguage::ChineseTraditional, true) => "增加",
        (UiLanguage::ChineseTraditional, false) => "減少",
        (UiLanguage::Japanese, true) => "増やす",
        (UiLanguage::Japanese, false) => "減らす",
        (UiLanguage::Korean, true) => "늘리기",
        (UiLanguage::Korean, false) => "줄이기",
        (UiLanguage::Arabic, true) => "زيادة",
        (UiLanguage::Arabic, false) => "تقليل",
        (UiLanguage::English, true) => "Increase",
        (UiLanguage::English, false) => "Decrease",
    }
}

pub fn sidebar_action_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "files") => "文件树",
        (UiLanguage::ChineseSimplified, "search") => "工作区搜索",
        (UiLanguage::ChineseSimplified, "sort") => "排序",
        (UiLanguage::ChineseSimplified, "create") => "新建",
        (UiLanguage::ChineseSimplified, "file_list") => "文件列表",
        (UiLanguage::ChineseTraditional, "files") => "檔案樹",
        (UiLanguage::ChineseTraditional, "search") => "工作區搜尋",
        (UiLanguage::ChineseTraditional, "sort") => "排序",
        (UiLanguage::ChineseTraditional, "create") => "新增",
        (UiLanguage::ChineseTraditional, "file_list") => "檔案列表",
        (UiLanguage::Japanese, "files") => "ファイルツリー",
        (UiLanguage::Japanese, "search") => "ワークスペース検索",
        (UiLanguage::Japanese, "sort") => "並べ替え",
        (UiLanguage::Japanese, "create") => "新規作成",
        (UiLanguage::Japanese, "file_list") => "ファイル一覧",
        (UiLanguage::Korean, "files") => "파일 트리",
        (UiLanguage::Korean, "search") => "작업 영역 검색",
        (UiLanguage::Korean, "sort") => "정렬",
        (UiLanguage::Korean, "create") => "새로 만들기",
        (UiLanguage::Korean, "file_list") => "파일 목록",
        (UiLanguage::Arabic, "files") => "شجرة الملفات",
        (UiLanguage::Arabic, "search") => "بحث مساحة العمل",
        (UiLanguage::Arabic, "sort") => "ترتيب",
        (UiLanguage::Arabic, "create") => "إنشاء",
        (UiLanguage::Arabic, "file_list") => "قائمة الملفات",
        (_, "files") => "File Tree",
        (_, "search") => "Workspace Search",
        (_, "sort") => "Sort",
        (_, "create") => "Create",
        (_, "file_list") => "File List",
        _ => "",
    }
}

pub fn search_option_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "invalid_regex") => "正则表达式无效",
        (UiLanguage::ChineseTraditional, "invalid_regex") => "規則運算式無效",
        (UiLanguage::Japanese, "invalid_regex") => "無効な正規表現",
        (UiLanguage::Korean, "invalid_regex") => "잘못된 정규식",
        (UiLanguage::Arabic, "invalid_regex") => "تعبير نمطي غير صالح",
        (_, "invalid_regex") => "Invalid regular expression",
        (UiLanguage::ChineseSimplified, "case") => "区分大小写",
        (UiLanguage::ChineseSimplified, "word") => "全词匹配",
        (UiLanguage::ChineseSimplified, "regex") => "正则表达式",
        (UiLanguage::ChineseSimplified, "previous") => "上一个匹配",
        (UiLanguage::ChineseSimplified, "next") => "下一个匹配",
        (UiLanguage::ChineseSimplified, "close") => "关闭搜索",
        (UiLanguage::ChineseTraditional, "case") => "區分大小寫",
        (UiLanguage::ChineseTraditional, "word") => "全字匹配",
        (UiLanguage::ChineseTraditional, "regex") => "規則運算式",
        (UiLanguage::ChineseTraditional, "previous") => "上一個符合項目",
        (UiLanguage::ChineseTraditional, "next") => "下一個符合項目",
        (UiLanguage::ChineseTraditional, "close") => "關閉搜尋",
        (UiLanguage::Japanese, "case") => "大文字と小文字を区別",
        (UiLanguage::Japanese, "word") => "単語単位で一致",
        (UiLanguage::Japanese, "regex") => "正規表現",
        (UiLanguage::Japanese, "previous") => "前の一致",
        (UiLanguage::Japanese, "next") => "次の一致",
        (UiLanguage::Japanese, "close") => "検索を閉じる",
        (UiLanguage::Korean, "case") => "대/소문자 구분",
        (UiLanguage::Korean, "word") => "단어 단위 일치",
        (UiLanguage::Korean, "regex") => "정규식",
        (UiLanguage::Korean, "previous") => "이전 일치",
        (UiLanguage::Korean, "next") => "다음 일치",
        (UiLanguage::Korean, "close") => "검색 닫기",
        (UiLanguage::Arabic, "case") => "مطابقة حالة الأحرف",
        (UiLanguage::Arabic, "word") => "كلمة كاملة",
        (UiLanguage::Arabic, "regex") => "تعبير نمطي",
        (UiLanguage::Arabic, "previous") => "التطابق السابق",
        (UiLanguage::Arabic, "next") => "التطابق التالي",
        (UiLanguage::Arabic, "close") => "إغلاق البحث",
        (UiLanguage::ChineseSimplified, "filters") => "包含/排除文件",
        (UiLanguage::ChineseSimplified, "include_placeholder") => "包含",
        (UiLanguage::ChineseSimplified, "exclude_placeholder") => "排除",
        (UiLanguage::ChineseSimplified, "collapse_all") => "全部折叠",
        (UiLanguage::ChineseSimplified, "expand_all") => "全部展开",
        (UiLanguage::ChineseSimplified, "filter_tree_placeholder") => "过滤文件名",
        (UiLanguage::ChineseSimplified, "clear_filter") => "清除过滤",
        (UiLanguage::ChineseTraditional, "filters") => "包含/排除檔案",
        (UiLanguage::ChineseTraditional, "include_placeholder") => "包含",
        (UiLanguage::ChineseTraditional, "exclude_placeholder") => "排除",
        (UiLanguage::ChineseTraditional, "collapse_all") => "全部摺疊",
        (UiLanguage::ChineseTraditional, "expand_all") => "全部展開",
        (UiLanguage::ChineseTraditional, "filter_tree_placeholder") => "篩選檔名",
        (UiLanguage::ChineseTraditional, "clear_filter") => "清除篩選",
        (UiLanguage::Japanese, "filters") => "含める/除外するファイル",
        (UiLanguage::Japanese, "include_placeholder") => "含める",
        (UiLanguage::Japanese, "exclude_placeholder") => "除外",
        (UiLanguage::Japanese, "collapse_all") => "すべて折りたたむ",
        (UiLanguage::Japanese, "expand_all") => "すべて展開",
        (UiLanguage::Japanese, "filter_tree_placeholder") => "ファイル名で絞り込み",
        (UiLanguage::Japanese, "clear_filter") => "絞り込みをクリア",
        (UiLanguage::Korean, "filters") => "포함/제외 파일",
        (UiLanguage::Korean, "include_placeholder") => "포함",
        (UiLanguage::Korean, "exclude_placeholder") => "제외",
        (UiLanguage::Korean, "collapse_all") => "모두 접기",
        (UiLanguage::Korean, "expand_all") => "모두 펼치기",
        (UiLanguage::Korean, "filter_tree_placeholder") => "파일 이름 필터",
        (UiLanguage::Korean, "clear_filter") => "필터 지우기",
        (UiLanguage::Arabic, "filters") => "تضمين/استبعاد الملفات",
        (UiLanguage::Arabic, "include_placeholder") => "تضمين",
        (UiLanguage::Arabic, "exclude_placeholder") => "استبعاد",
        (UiLanguage::Arabic, "collapse_all") => "طي الكل",
        (UiLanguage::Arabic, "expand_all") => "توسيع الكل",
        (UiLanguage::Arabic, "filter_tree_placeholder") => "تصفية الملفات",
        (UiLanguage::Arabic, "clear_filter") => "مسح التصفية",
        (_, "filters") => "Toggle Include/Exclude Filters",
        (_, "include_placeholder") => "Include",
        (_, "exclude_placeholder") => "Exclude",
        (_, "collapse_all") => "Collapse All",
        (_, "expand_all") => "Expand All",
        (_, "filter_tree_placeholder") => "Filter files",
        (_, "clear_filter") => "Clear Filter",
        (_, "case") => "Match Case",
        (_, "word") => "Match Whole Word",
        (_, "regex") => "Use Regular Expression",
        (_, "previous") => "Previous Match",
        (_, "next") => "Next Match",
        (_, "close") => "Close Search",
        _ => "",
    }
}

pub fn search_menu_footer_label(language: UiLanguage, key: &str) -> &'static str {
    match (language, key) {
        (UiLanguage::ChineseSimplified, "select") => "选择",
        (UiLanguage::ChineseSimplified, "open") => "打开",
        (UiLanguage::ChineseSimplified, "execute") => "执行",
        (UiLanguage::ChineseSimplified, "close") => "关闭",
        (UiLanguage::ChineseTraditional, "select") => "選取",
        (UiLanguage::ChineseTraditional, "open") => "開啟",
        (UiLanguage::ChineseTraditional, "execute") => "執行",
        (UiLanguage::ChineseTraditional, "close") => "關閉",
        (UiLanguage::Japanese, "select") => "選択",
        (UiLanguage::Japanese, "open") => "開く",
        (UiLanguage::Japanese, "execute") => "実行",
        (UiLanguage::Japanese, "close") => "閉じる",
        (UiLanguage::Korean, "select") => "선택",
        (UiLanguage::Korean, "open") => "열기",
        (UiLanguage::Korean, "execute") => "실행",
        (UiLanguage::Korean, "close") => "닫기",
        (UiLanguage::Arabic, "select") => "تحديد",
        (UiLanguage::Arabic, "open") => "فتح",
        (UiLanguage::Arabic, "execute") => "تنفيذ",
        (UiLanguage::Arabic, "close") => "إغلاق",
        (_, "select") => "Select",
        (_, "open") => "Open",
        (_, "execute") => "Run",
        (_, "close") => "Close",
        _ => "",
    }
}

pub fn heading_level_label(language: UiLanguage, level: usize) -> String {
    let heading = translate(language, TextKey::Heading);
    match language {
        UiLanguage::ChineseSimplified | UiLanguage::ChineseTraditional | UiLanguage::Japanese => {
            format!("{heading}{level}")
        }
        _ => format!("{heading} {level}"),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn export_dialog_title(language: UiLanguage, format_name: &str) -> String {
    let export = translate(language, TextKey::Export);
    match language {
        UiLanguage::ChineseSimplified
        | UiLanguage::ChineseTraditional
        | UiLanguage::Japanese
        | UiLanguage::Korean => format!("{export} {format_name}"),
        UiLanguage::Arabic => format!("{export} {format_name}"),
        _ => format!("{export} {format_name}"),
    }
}

pub fn format_relative_time(language: UiLanguage, time: std::time::SystemTime) -> String {
    let Ok(delta) = std::time::SystemTime::now().duration_since(time) else {
        return translate(language, TextKey::Current).to_string();
    };

    let seconds = delta.as_secs();
    if seconds < 60 {
        return match language {
            UiLanguage::English => "Just now".to_string(),
            UiLanguage::ChineseSimplified => "刚刚".to_string(),
            UiLanguage::ChineseTraditional => "剛剛".to_string(),
            UiLanguage::Japanese => "たった今".to_string(),
            UiLanguage::Korean => "방금 전".to_string(),
            UiLanguage::Arabic => "الآن".to_string(),
        };
    }

    if seconds < 3_600 {
        let value = seconds / 60;
        return match language {
            UiLanguage::English => format!("{value} min ago"),
            UiLanguage::ChineseSimplified => format!("{value} 分钟前"),
            UiLanguage::ChineseTraditional => format!("{value} 分鐘前"),
            UiLanguage::Japanese => format!("{value} 分前"),
            UiLanguage::Korean => format!("{value}분 전"),
            UiLanguage::Arabic => format!("قبل {value} دقيقة"),
        };
    }

    if seconds < 86_400 {
        let value = seconds / 3_600;
        return match language {
            UiLanguage::English => format!("{value} hr ago"),
            UiLanguage::ChineseSimplified => format!("{value} 小时前"),
            UiLanguage::ChineseTraditional => format!("{value} 小時前"),
            UiLanguage::Japanese => format!("{value} 時間前"),
            UiLanguage::Korean => format!("{value}시간 전"),
            UiLanguage::Arabic => format!("قبل {value} ساعة"),
        };
    }

    if seconds < 86_400 * 365 {
        let value = seconds / 86_400;
        return match language {
            UiLanguage::English => format!("{value} day{} ago", if value == 1 { "" } else { "s" }),
            UiLanguage::ChineseSimplified => format!("{value} 天前"),
            UiLanguage::ChineseTraditional => format!("{value} 天前"),
            UiLanguage::Japanese => format!("{value} 日前"),
            UiLanguage::Korean => format!("{value}일 전"),
            UiLanguage::Arabic => format!("قبل {value} يوم"),
        };
    }

    let value = seconds / (86_400 * 365);
    match language {
        UiLanguage::English => format!("{value} yr{} ago", if value == 1 { "" } else { "s" }),
        UiLanguage::ChineseSimplified => format!("{value} 年前"),
        UiLanguage::ChineseTraditional => format!("{value} 年前"),
        UiLanguage::Japanese => format!("{value} 年前"),
        UiLanguage::Korean => format!("{value}년 전"),
        UiLanguage::Arabic => format!("قبل {value} سنة"),
    }
}

fn normalize_locale(value: &str) -> String {
    value
        .split('.')
        .next()
        .unwrap_or(value)
        .replace('_', "-")
        .to_ascii_lowercase()
}

fn is_traditional_chinese(locale: &str) -> bool {
    locale.starts_with("zh-hant")
        || locale.starts_with("zh-tw")
        || locale.starts_with("zh-hk")
        || locale.starts_with("zh-mo")
}

fn read_locale_from_env() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .into_iter()
        .find_map(|key| {
            std::env::var(key)
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
}

fn translate_english(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "Welcome",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "Settings",
        TextKey::ThemeSection => "Theme",
        TextKey::FontsSection => "Fonts",
        TextKey::FormatSection => "Formats",
        TextKey::ThemeLight => "Light",
        TextKey::ThemeDark => "Dark",
        TextKey::ThemeModeColorful => "Color",
        TextKey::ThemeModeMonochrome => "Mono",
        TextKey::UiFont => "UI Font",
        TextKey::InterfaceLanguage => "Language",
        TextKey::UiScale => "UI Scale",
        TextKey::EditorFont => "Editor",
        TextKey::EditorFontCjk => "Editor CJK",
        TextKey::CodeFont => "Code Font",
        TextKey::DateTimeFormat => "Date Format",
        TextKey::LineHeight => "Line Height",
        TextKey::EditorFontSize => "Editor Font Size",
        TextKey::LetterSpacing => "Spacing",
        TextKey::EditorContentWidth => "Content Width",
        TextKey::SearchFonts => "Search...",
        TextKey::SearchLanguages => "Search...",
        TextKey::SearchDateTimeFormats => "Search...",
        TextKey::RenameNamePlaceholder => "Name...",
        TextKey::FileNamePlaceholder => "File name...",
        TextKey::FolderNamePlaceholder => "Folder name...",
        TextKey::StarredFiles => "Starred Files",
        TextKey::OpenFolder => "Add Folder...",
        TextKey::ToolbarSidebarTooltip => "Show or hide sidebar",
        TextKey::ToolbarAlignTooltip => "Toggle left alignment",
        TextKey::ToolbarWrapTooltip => "Toggle automatic wrapping",

        TextKey::ToolbarOutlineTooltip => "Show or hide outline",
        TextKey::ToolbarThemeTooltip => "Switch light or dark theme",
        TextKey::NewFile => "New File...",
        TextKey::BinaryFileMessage => "This file does not appear to be text",
        TextKey::OpenFile => "Open File",
        TextKey::SearchPlaceholder => "Search...",
        TextKey::ReplacePlaceholder => "Replace...",
        TextKey::SearchNoResults => "No results",
        TextKey::Searching => "Searching...",
        TextKey::Replace => "Replace",
        TextKey::ReplaceAll => "Replace All",
        TextKey::QuickOpenPlaceholder => "Search files...",
        TextKey::CommandPalettePlaceholder => "Search commands...",
        TextKey::QuickOpenEmpty => "Type a file or path",
        TextKey::QuickOpenNoResults => "No files",
        TextKey::WorkspaceSearchPlaceholder => "Search...",
        TextKey::SidebarFilterPlaceholder => "Filter files",
        TextKey::Delete => "Delete",
        TextKey::Cancel => "Cancel",
        TextKey::Save => "Save",
        TextKey::Discard => "Don't Save",
        TextKey::UnsavedChangesTitle => "Unsaved",
        TextKey::SaveCurrentFileFirstTitle => "Save first",
        TextKey::SaveCurrentFileFirstMessage => "Save before pasting images or files.",
        TextKey::Acknowledge => "OK",
        TextKey::CurrentFile => "Current",
        TextKey::Current => "Current",
        TextKey::InfoName => "Name",
        TextKey::InfoCreated => "Created",
        TextKey::InfoModified => "Modified",
        TextKey::InfoSize => "Size",
        TextKey::InfoWords => "Words",
        TextKey::InfoLines => "Lines",
        TextKey::FileInfo => "Info",
        TextKey::Export => "Export",
        TextKey::Reset => "Reset",
        TextKey::Restore => "Restore",
        TextKey::RestoreUnavailable => {
            "This change cannot be restored because the document changed or closed."
        }
        TextKey::ChooseWorkspaceFolder => "Choose Folder",
        TextKey::SaveFileDialog => "Save File",
        TextKey::SaveAs => "Save As",
        TextKey::Copied => "Copied",
        TextKey::Untitled => "Untitled",
        TextKey::Unsaved => "Unsaved",
        TextKey::Unavailable => "Unavailable",
        TextKey::Statistics => "Stats",
        TextKey::Attachments => "Files",
        TextKey::Images => "Images",
        TextKey::Links => "Links",
        TextKey::Backlinks => "Backlinks",
        TextKey::NoLocalAttachments => "No local files.",
        TextKey::NoImageLinks => "No images.",
        TextKey::NoRemoteLinks => "No links.",
        TextKey::NoBacklinks => "No backlinks.",
        TextKey::NoFileInfo => "No info.",
        TextKey::MenuNewFolder => "New Folder",
        TextKey::Rename => "Rename",
        TextKey::Cut => "Cut",
        TextKey::Copy => "Copy",
        TextKey::CopyToClipboard => "Copy to Clipboard",
        TextKey::CopiedToClipboard => "Copied to Clipboard",
        TextKey::ExportToFile => "Export to File",
        TextKey::Paste => "Paste",
        TextKey::CollapseAllDirectories => "Collapse All",
        TextKey::ExpandAllDirectories => "Expand All",
        TextKey::RevealInFinder => {
            if cfg!(target_os = "macos") {
                "Reveal in Finder"
            } else {
                "Reveal in File Manager"
            }
        }
        TextKey::OpenLink => "Open Link",
        TextKey::CopyPlainText => "Copy Text",
        TextKey::SelectAll => "Select All",
        TextKey::Star => "Star",
        TextKey::Unstar => "Unstar",
        TextKey::PinTab => "Pin Tab",
        TextKey::UnpinTab => "Unpin",
        TextKey::SplitTabLeft => "Split Left",
        TextKey::SplitTabRight => "Split Right",
        TextKey::SplitTabUp => "Split Up",
        TextKey::SplitTabDown => "Split Down",
        TextKey::RevealInFileTree => "Reveal in Tree",
        TextKey::CopyPath => "Copy Path",
        TextKey::CopyRelativePath => "Copy Rel Path",
        TextKey::Close => "Close",
        TextKey::CloseOthers => "Close Others",
        TextKey::CloseLeft => "Close Left",
        TextKey::CloseRight => "Close Right",
        TextKey::CloseSaved => "Close Saved",
        TextKey::AppSettingsMenu => "Settings...",
        TextKey::HelpManual => "Help",
        TextKey::OfficialWebsite => "Website",
        TextKey::Heading => "Heading",
        TextKey::Paragraph => "Paragraph",
        TextKey::EditDescription => "Edit Desc",
        TextKey::EditUrl => "Edit URL",
        TextKey::SelectImage => "Select Image...",
        TextKey::Bold => "Bold",
        TextKey::Italic => "Italic",
        TextKey::Strikethrough => "Strike",
        TextKey::InlineCode => "Code",
        TextKey::CodeBlock => "Block Code",
        TextKey::HorizontalRule => "Rule",
        TextKey::Quote => "Quote",
        TextKey::UnorderedList => "Bullets",
        TextKey::OrderedList => "Numbers",
        TextKey::Todo => "Todo",
        TextKey::Link => "Link",
        TextKey::WikiLink => "Wiki Link",
        TextKey::Image => "Image",
        TextKey::Table => "Table",
        TextKey::InsertDateTime => "Date/Time",
        TextKey::NoMatchingReferenceFiles => "No matches",
        TextKey::NoReferenceFiles => "No references",
        TextKey::SortCreatedDesc => "Created (Newest)",
        TextKey::SortCreatedAsc => "Created (Oldest)",
        TextKey::SortNameAsc => "Name (A-Z)",
        TextKey::SortNameDesc => "Name (Z-A)",
        TextKey::FileListShowTitle => "Show Title",
        TextKey::FileListShowFileName => "Show File Name",
        TextKey::SortType => "Type",
        TextKey::FileListEmpty => "No Documents",
        TextKey::SaveFailed => "Save failed",
        TextKey::OpenFailed => "Failed to open",
        TextKey::ExportFailed => "Export failed",
        TextKey::ExportCompleted => "Export completed",
        TextKey::FileOperationFailed => "File operation failed",
        TextKey::OperationFailed => "Operation failed",
        TextKey::MenuFile => "File",
        TextKey::MenuEdit => "Edit",
        TextKey::MenuFormat => "Format",
        TextKey::MenuView => "View",
        TextKey::Undo => "Undo",
        TextKey::Redo => "Redo",
        TextKey::QuitApp => "Quit",
    }
}

fn translate_zh_cn(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "欢迎使用",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "设置",
        TextKey::ThemeSection => "界面主题",
        TextKey::FontsSection => "字体",
        TextKey::FormatSection => "格式",
        TextKey::ThemeLight => "浅色",
        TextKey::ThemeDark => "深色",
        TextKey::ThemeModeColorful => "彩色渲染",
        TextKey::ThemeModeMonochrome => "单色渲染",
        TextKey::UiFont => "界面字体",
        TextKey::InterfaceLanguage => "界面语言",
        TextKey::UiScale => "界面缩放系数",
        TextKey::EditorFont => "编辑器字体",
        TextKey::EditorFontCjk => "编辑器字体(CJK)",
        TextKey::CodeFont => "编辑器代码字体",
        TextKey::DateTimeFormat => "日期时间格式",
        TextKey::LineHeight => "编辑器行间距",
        TextKey::EditorFontSize => "编辑器字体大小",
        TextKey::LetterSpacing => "编辑器字符间距",
        TextKey::EditorContentWidth => "编辑器内容宽度",
        TextKey::SearchFonts => "搜索字体...",
        TextKey::SearchLanguages => "搜索语言...",
        TextKey::SearchDateTimeFormats => "搜索日期时间格式...",
        TextKey::RenameNamePlaceholder => "名称...",
        TextKey::FileNamePlaceholder => "文件名...",
        TextKey::FolderNamePlaceholder => "目录名...",
        TextKey::StarredFiles => "星标文件",
        TextKey::OpenFolder => "添加目录...",
        TextKey::ToolbarSidebarTooltip => "显示或隐藏边栏",
        TextKey::ToolbarAlignTooltip => "切换左对齐",
        TextKey::ToolbarWrapTooltip => "切换自动换行",

        TextKey::ToolbarOutlineTooltip => "显示或隐藏内容大纲",
        TextKey::ToolbarThemeTooltip => "切换浅色或深色主题",
        TextKey::NewFile => "新建文件...",
        TextKey::BinaryFileMessage => "似乎该文件不是文本",
        TextKey::OpenFile => "打开文件",
        TextKey::SearchPlaceholder => "搜索...",
        TextKey::ReplacePlaceholder => "替换...",
        TextKey::SearchNoResults => "无结果",
        TextKey::Searching => "正在搜索...",
        TextKey::Replace => "替换",
        TextKey::ReplaceAll => "全部替换",
        TextKey::QuickOpenPlaceholder => "搜索文件...",
        TextKey::CommandPalettePlaceholder => "搜索命令...",
        TextKey::QuickOpenEmpty => "输入文件名或路径以快速打开",
        TextKey::QuickOpenNoResults => "没有匹配的文件",
        TextKey::WorkspaceSearchPlaceholder => "搜索...",
        TextKey::SidebarFilterPlaceholder => "搜索过滤文件",
        TextKey::Delete => "删除",
        TextKey::Cancel => "取消",
        TextKey::Save => "保存",
        TextKey::Discard => "不保存",
        TextKey::UnsavedChangesTitle => "未保存的更改",
        TextKey::SaveCurrentFileFirstTitle => "请先保存当前文件",
        TextKey::SaveCurrentFileFirstMessage => "粘贴图片或文件前，请先保存当前文档。",
        TextKey::Acknowledge => "确认",
        TextKey::CurrentFile => "当前文件",
        TextKey::Current => "当前",
        TextKey::InfoName => "名称",
        TextKey::InfoCreated => "创建",
        TextKey::InfoModified => "修改",
        TextKey::InfoSize => "大小",
        TextKey::InfoWords => "单词",
        TextKey::InfoLines => "行数",
        TextKey::FileInfo => "文件信息",
        TextKey::Export => "导出",
        TextKey::Reset => "重置",
        TextKey::Restore => "还原",
        TextKey::RestoreUnavailable => "文档已更改或关闭，无法还原此更改。",
        TextKey::ChooseWorkspaceFolder => "选择工作区目录",
        TextKey::SaveFileDialog => "保存文件",
        TextKey::SaveAs => "另存为",
        TextKey::Copied => "已复制",
        TextKey::Untitled => "未命名",
        TextKey::Unsaved => "未保存",
        TextKey::Unavailable => "不可用",
        TextKey::Statistics => "统计",
        TextKey::Attachments => "附件",
        TextKey::Images => "图片",
        TextKey::Links => "链接",
        TextKey::InsertDateTime => "插入日期/时间",
        TextKey::Backlinks => "双向链接",
        TextKey::NoLocalAttachments => "无本地附件。",
        TextKey::NoImageLinks => "无图片链接。",
        TextKey::NoRemoteLinks => "无远端链接。",
        TextKey::NoBacklinks => "无双向链接。",
        TextKey::NoFileInfo => "无文件信息。",
        TextKey::MenuNewFolder => "新建目录",
        TextKey::Rename => "重命名",
        TextKey::Cut => "剪切",
        TextKey::Copy => "复制",
        TextKey::CopyToClipboard => "复制到剪贴板",
        TextKey::CopiedToClipboard => "已复制到剪贴板",
        TextKey::ExportToFile => "导出为文件",
        TextKey::Paste => "粘贴",
        TextKey::CollapseAllDirectories => "折叠所有目录",
        TextKey::ExpandAllDirectories => "展开所有目录",
        TextKey::RevealInFinder => {
            if cfg!(target_os = "macos") {
                "在访达中显示"
            } else {
                "在文件管理器中显示"
            }
        }
        TextKey::OpenLink => "打开链接",
        TextKey::CopyPlainText => "复制纯文本",
        TextKey::SelectAll => "全选",
        TextKey::Star => "星标",
        TextKey::Unstar => "取消星标",
        TextKey::PinTab => "固定标签",
        TextKey::UnpinTab => "取消固定",
        TextKey::SplitTabLeft => "在左侧拆分",
        TextKey::SplitTabRight => "在右侧拆分",
        TextKey::SplitTabUp => "在上方拆分",
        TextKey::SplitTabDown => "在下方拆分",
        TextKey::RevealInFileTree => "定位到文件树",
        TextKey::CopyPath => "复制路径",
        TextKey::CopyRelativePath => "复制相对路径",
        TextKey::Close => "关闭",
        TextKey::CloseOthers => "关闭其他",
        TextKey::CloseLeft => "关闭左侧",
        TextKey::CloseRight => "关闭右侧",
        TextKey::CloseSaved => "关闭已保存",
        TextKey::AppSettingsMenu => "应用设置",
        TextKey::HelpManual => "帮助手册",
        TextKey::OfficialWebsite => "官方网站",
        TextKey::Heading => "标题",
        TextKey::Paragraph => "正文",
        TextKey::EditDescription => "修改描述",
        TextKey::EditUrl => "修改 URL",
        TextKey::SelectImage => "选择图片...",
        TextKey::Bold => "粗体",
        TextKey::Italic => "斜体",
        TextKey::Strikethrough => "删除线",
        TextKey::InlineCode => "行内代码",
        TextKey::CodeBlock => "代码块",
        TextKey::HorizontalRule => "分割线",
        TextKey::Quote => "引用",
        TextKey::UnorderedList => "无序列表",
        TextKey::OrderedList => "有序列表",
        TextKey::Todo => "待办事项",
        TextKey::Link => "链接",
        TextKey::WikiLink => "双向链接",
        TextKey::Image => "图片",
        TextKey::Table => "表格",
        TextKey::NoMatchingReferenceFiles => "无匹配可引用文件",
        TextKey::NoReferenceFiles => "暂无可引用文件",
        TextKey::SortCreatedDesc => "创建时间（新到旧）",
        TextKey::SortCreatedAsc => "创建时间（旧到新）",
        TextKey::SortNameAsc => "名称（A-Z）",
        TextKey::SortNameDesc => "名称（Z-A）",
        TextKey::FileListShowTitle => "显示为标题",
        TextKey::FileListShowFileName => "显示为文件名",
        TextKey::SortType => "类型",
        TextKey::FileListEmpty => "无文档",
        TextKey::SaveFailed => "保存失败",
        TextKey::OpenFailed => "打开失败",
        TextKey::ExportFailed => "导出失败",
        TextKey::ExportCompleted => "导出完成",
        TextKey::FileOperationFailed => "文件操作失败",
        TextKey::OperationFailed => "操作失败",
        TextKey::MenuFile => "文件",
        TextKey::MenuEdit => "编辑",
        TextKey::MenuFormat => "格式",
        TextKey::MenuView => "显示",
        TextKey::Undo => "撤销",
        TextKey::Redo => "重做",
        TextKey::QuitApp => "退出",
    }
}

fn translate_zh_tw(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "歡迎使用",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "設定",
        TextKey::ThemeSection => "介面主題",
        TextKey::FontsSection => "字體",
        TextKey::FormatSection => "格式",
        TextKey::ThemeLight => "淺色",
        TextKey::ThemeDark => "深色",
        TextKey::ThemeModeColorful => "彩色高亮",
        TextKey::ThemeModeMonochrome => "單色高亮",
        TextKey::UiFont => "介面字體",
        TextKey::InterfaceLanguage => "介面語言",
        TextKey::UiScale => "介面縮放",
        TextKey::EditorFont => "編輯器字體",
        TextKey::EditorFontCjk => "編輯器字體(CJK)",
        TextKey::CodeFont => "程式碼字體",
        TextKey::DateTimeFormat => "日期時間格式",
        TextKey::LineHeight => "編輯器行高",
        TextKey::EditorFontSize => "編輯器字體大小",
        TextKey::LetterSpacing => "編輯器字距",
        TextKey::EditorContentWidth => "編輯器內容寬度",
        TextKey::SearchFonts => "搜尋字體...",
        TextKey::SearchLanguages => "搜尋語言...",
        TextKey::SearchDateTimeFormats => "搜尋日期時間格式...",
        TextKey::RenameNamePlaceholder => "名稱...",
        TextKey::FileNamePlaceholder => "檔名...",
        TextKey::FolderNamePlaceholder => "資料夾名稱...",
        TextKey::StarredFiles => "已加星標的檔案",
        TextKey::OpenFolder => "新增資料夾...",
        TextKey::ToolbarSidebarTooltip => "顯示或隱藏側邊欄",
        TextKey::ToolbarAlignTooltip => "切換左對齊",
        TextKey::ToolbarWrapTooltip => "切換自動換行",

        TextKey::ToolbarOutlineTooltip => "顯示或隱藏內容大綱",
        TextKey::ToolbarThemeTooltip => "切換淺色或深色主題",
        TextKey::NewFile => "新增檔案...",
        TextKey::BinaryFileMessage => "此檔案似乎不是文字檔",
        TextKey::OpenFile => "開啟檔案",
        TextKey::SearchPlaceholder => "搜尋...",
        TextKey::ReplacePlaceholder => "取代...",
        TextKey::SearchNoResults => "沒有結果",
        TextKey::Searching => "正在搜尋...",
        TextKey::Replace => "取代",
        TextKey::ReplaceAll => "全部取代",
        TextKey::QuickOpenPlaceholder => "搜尋檔案...",
        TextKey::CommandPalettePlaceholder => "搜尋指令...",
        TextKey::QuickOpenEmpty => "輸入檔名或路徑以快速開啟",
        TextKey::QuickOpenNoResults => "找不到符合的檔案",
        TextKey::WorkspaceSearchPlaceholder => "搜尋...",
        TextKey::SidebarFilterPlaceholder => "搜尋篩選檔案",
        TextKey::Delete => "刪除",
        TextKey::Cancel => "取消",
        TextKey::Save => "儲存",
        TextKey::Discard => "不儲存",
        TextKey::UnsavedChangesTitle => "未儲存的變更",
        TextKey::SaveCurrentFileFirstTitle => "請先儲存目前檔案",
        TextKey::SaveCurrentFileFirstMessage => "貼上圖片或檔案前，請先儲存目前文件。",
        TextKey::Acknowledge => "確認",
        TextKey::CurrentFile => "目前檔案",
        TextKey::Current => "目前",
        TextKey::InfoName => "名稱",
        TextKey::InfoCreated => "建立",
        TextKey::InfoModified => "修改",
        TextKey::InfoSize => "大小",
        TextKey::InfoWords => "單詞",
        TextKey::InfoLines => "行數",
        TextKey::FileInfo => "檔案資訊",
        TextKey::Export => "匯出",
        TextKey::Reset => "重設",
        TextKey::Restore => "還原",
        TextKey::RestoreUnavailable => "文件已變更或關閉，無法還原此變更。",
        TextKey::ChooseWorkspaceFolder => "選擇工作區資料夾",
        TextKey::SaveFileDialog => "儲存檔案",
        TextKey::SaveAs => "另存新檔",
        TextKey::Copied => "已複製",
        TextKey::Untitled => "未命名",
        TextKey::Unsaved => "未儲存",
        TextKey::Unavailable => "不可用",
        TextKey::Statistics => "統計",
        TextKey::Attachments => "附件",
        TextKey::Images => "圖片",
        TextKey::Links => "連結",
        TextKey::Backlinks => "雙向連結",
        TextKey::NoLocalAttachments => "沒有本機附件。",
        TextKey::NoImageLinks => "沒有圖片連結。",
        TextKey::NoRemoteLinks => "沒有遠端連結。",
        TextKey::NoBacklinks => "沒有雙向連結。",
        TextKey::NoFileInfo => "沒有檔案資訊。",
        TextKey::MenuNewFolder => "新增資料夾",
        TextKey::Rename => "重新命名",
        TextKey::Cut => "剪下",
        TextKey::Copy => "複製",
        TextKey::CopyToClipboard => "複製到剪貼簿",
        TextKey::CopiedToClipboard => "已複製到剪貼簿",
        TextKey::ExportToFile => "匯出為檔案",
        TextKey::Paste => "貼上",
        TextKey::CollapseAllDirectories => "摺疊所有資料夾",
        TextKey::ExpandAllDirectories => "展開所有資料夾",
        TextKey::RevealInFinder => "在檔案管理器中顯示",
        TextKey::OpenLink => "開啟連結",
        TextKey::CopyPlainText => "複製純文字",
        TextKey::SelectAll => "全選",
        TextKey::Star => "加上星標",
        TextKey::Unstar => "取消星標",
        TextKey::PinTab => "固定分頁",
        TextKey::UnpinTab => "取消固定",
        TextKey::SplitTabLeft => "在左側分割",
        TextKey::SplitTabRight => "在右側分割",
        TextKey::SplitTabUp => "在上方分割",
        TextKey::SplitTabDown => "在下方分割",
        TextKey::RevealInFileTree => "在檔案樹中定位",
        TextKey::CopyPath => "複製路徑",
        TextKey::CopyRelativePath => "複製相對路徑",
        TextKey::Close => "關閉",
        TextKey::CloseOthers => "關閉其他",
        TextKey::CloseLeft => "關閉左側",
        TextKey::CloseRight => "關閉右側",
        TextKey::CloseSaved => "關閉已儲存",
        TextKey::AppSettingsMenu => "應用程式設定...",
        TextKey::HelpManual => "幫助手冊",
        TextKey::OfficialWebsite => "官方網站",
        TextKey::Heading => "標題",
        TextKey::Paragraph => "正文",
        TextKey::EditDescription => "編輯描述",
        TextKey::EditUrl => "編輯 URL",
        TextKey::SelectImage => "選擇圖片...",
        TextKey::Bold => "粗體",
        TextKey::Italic => "斜體",
        TextKey::Strikethrough => "刪除線",
        TextKey::InlineCode => "行內程式碼",
        TextKey::CodeBlock => "程式碼區塊",
        TextKey::HorizontalRule => "分隔線",
        TextKey::Quote => "引用",
        TextKey::UnorderedList => "項目符號清單",
        TextKey::OrderedList => "編號清單",
        TextKey::Todo => "待辦事項",
        TextKey::Link => "連結",
        TextKey::WikiLink => "雙向連結",
        TextKey::Image => "圖片",
        TextKey::Table => "表格",
        TextKey::NoMatchingReferenceFiles => "沒有符合的可引用檔案",
        TextKey::NoReferenceFiles => "目前沒有可引用檔案",
        TextKey::SortCreatedDesc => "建立時間（新到舊）",
        TextKey::SortCreatedAsc => "建立時間（舊到新）",
        TextKey::SortNameAsc => "名稱（A-Z）",
        TextKey::SortNameDesc => "名稱（Z-A）",
        TextKey::FileListShowTitle => "顯示為標題",
        TextKey::FileListShowFileName => "顯示為檔名",
        TextKey::SortType => "類型",
        TextKey::FileListEmpty => "無文件",
        TextKey::SaveFailed => "儲存失敗",
        TextKey::OpenFailed => "開啟失敗",
        TextKey::ExportFailed => "匯出失敗",
        TextKey::ExportCompleted => "匯出完成",
        TextKey::FileOperationFailed => "檔案操作失敗",
        TextKey::OperationFailed => "操作失敗",
        TextKey::MenuFile => "檔案",
        TextKey::MenuEdit => "編輯",
        TextKey::MenuFormat => "格式",
        TextKey::MenuView => "顯示",
        TextKey::Undo => "復原",
        TextKey::Redo => "重做",
        TextKey::QuitApp => "退出",
        _ => translate_english(key),
    }
}

fn translate_japanese(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "ようこそ",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "設定",
        TextKey::ThemeSection => "テーマ",
        TextKey::FontsSection => "フォント",
        TextKey::FormatSection => "書式",
        TextKey::ThemeLight => "ライト",
        TextKey::ThemeDark => "ダーク",
        TextKey::ThemeModeColorful => "カラー",
        TextKey::ThemeModeMonochrome => "モノ",
        TextKey::UiFont => "UI フォント",
        TextKey::InterfaceLanguage => "表示言語",
        TextKey::UiScale => "UI スケール",
        TextKey::EditorFont => "エディター",
        TextKey::EditorFontCjk => "CJK フォント",
        TextKey::CodeFont => "コードフォント",
        TextKey::DateTimeFormat => "日時形式",
        TextKey::LineHeight => "行間",
        TextKey::EditorFontSize => "エディターの文字サイズ",
        TextKey::LetterSpacing => "文字間隔",
        TextKey::EditorContentWidth => "コンテンツ幅",
        TextKey::SearchFonts => "フォントを検索...",
        TextKey::SearchLanguages => "言語を検索...",
        TextKey::SearchDateTimeFormats => "形式を検索...",
        TextKey::RenameNamePlaceholder => "名前...",
        TextKey::FileNamePlaceholder => "ファイル名...",
        TextKey::FolderNamePlaceholder => "フォルダー名...",
        TextKey::StarredFiles => "スター付きファイル",
        TextKey::OpenFolder => "フォルダーを追加...",
        TextKey::ToolbarSidebarTooltip => "サイドバー切替",
        TextKey::ToolbarAlignTooltip => "左揃えを切り替え",
        TextKey::ToolbarWrapTooltip => "自動折り返しを切り替え",

        TextKey::ToolbarOutlineTooltip => "アウトライン切替",
        TextKey::ToolbarThemeTooltip => "テーマ切替",
        TextKey::NewFile => "新しいファイル...",
        TextKey::BinaryFileMessage => "このファイルはテキストではないようです",
        TextKey::OpenFile => "ファイルを開く",
        TextKey::SearchPlaceholder => "検索...",
        TextKey::ReplacePlaceholder => "置換...",
        TextKey::SearchNoResults => "結果なし",
        TextKey::Searching => "検索中...",
        TextKey::Replace => "置換",
        TextKey::ReplaceAll => "すべて置換",
        TextKey::QuickOpenPlaceholder => "ファイルを検索...",
        TextKey::CommandPalettePlaceholder => "コマンドを検索...",
        TextKey::QuickOpenEmpty => "ファイル名またはパスを入力",
        TextKey::QuickOpenNoResults => "ファイルなし",
        TextKey::WorkspaceSearchPlaceholder => "検索...",
        TextKey::SidebarFilterPlaceholder => "ファイルを絞り込む",
        TextKey::Delete => "削除",
        TextKey::Cancel => "キャンセル",
        TextKey::Save => "保存",
        TextKey::Discard => "保存しない",
        TextKey::UnsavedChangesTitle => "未保存",
        TextKey::SaveCurrentFileFirstTitle => "先に保存",
        TextKey::SaveCurrentFileFirstMessage => "貼り付け前に保存してください。",
        TextKey::Acknowledge => "OK",
        TextKey::CurrentFile => "現在のファイル",
        TextKey::Current => "現在",
        TextKey::InfoName => "名前",
        TextKey::InfoCreated => "作成",
        TextKey::InfoModified => "更新",
        TextKey::InfoSize => "サイズ",
        TextKey::InfoWords => "単語数",
        TextKey::InfoLines => "行数",
        TextKey::FileInfo => "情報",
        TextKey::Export => "書き出し",
        TextKey::Reset => "リセット",
        TextKey::Restore => "復元",
        TextKey::RestoreUnavailable => {
            "ドキュメントが変更または閉じられたため、この変更を復元できません。"
        }
        TextKey::ChooseWorkspaceFolder => "フォルダーを選択",
        TextKey::SaveFileDialog => "ファイルを保存",
        TextKey::SaveAs => "名前を付けて保存",
        TextKey::Copied => "コピー済み",
        TextKey::Untitled => "無題",
        TextKey::Unsaved => "未保存",
        TextKey::Unavailable => "利用不可",
        TextKey::Statistics => "統計",
        TextKey::Attachments => "添付ファイル",
        TextKey::Images => "画像",
        TextKey::Links => "リンク",
        TextKey::Backlinks => "バックリンク",
        TextKey::NoLocalAttachments => "添付なし。",
        TextKey::NoImageLinks => "画像なし。",
        TextKey::NoRemoteLinks => "リンクなし。",
        TextKey::NoBacklinks => "バックリンクなし。",
        TextKey::NoFileInfo => "情報なし。",
        TextKey::MenuNewFolder => "新しいフォルダー",
        TextKey::Rename => "名前を変更",
        TextKey::Cut => "切り取り",
        TextKey::Copy => "コピー",
        TextKey::CopyToClipboard => "クリップボードにコピー",
        TextKey::CopiedToClipboard => "クリップボードにコピーしました",
        TextKey::ExportToFile => "ファイルにエクスポート",
        TextKey::Paste => "貼り付け",
        TextKey::CollapseAllDirectories => "すべて折りたたむ",
        TextKey::ExpandAllDirectories => "すべて展開",
        TextKey::RevealInFinder => "ファイルマネージャーで表示",
        TextKey::OpenLink => "リンクを開く",
        TextKey::CopyPlainText => "テキストコピー",
        TextKey::SelectAll => "すべて選択",
        TextKey::Star => "スターを付ける",
        TextKey::Unstar => "スターを外す",
        TextKey::PinTab => "タブを固定",
        TextKey::UnpinTab => "固定を解除",
        TextKey::SplitTabLeft => "左に分割",
        TextKey::SplitTabRight => "右に分割",
        TextKey::SplitTabUp => "上に分割",
        TextKey::SplitTabDown => "下に分割",
        TextKey::RevealInFileTree => "ツリーで表示",
        TextKey::CopyPath => "パスをコピー",
        TextKey::CopyRelativePath => "相対パスコピー",
        TextKey::Close => "閉じる",
        TextKey::CloseOthers => "他を閉じる",
        TextKey::CloseLeft => "左側を閉じる",
        TextKey::CloseRight => "右側を閉じる",
        TextKey::CloseSaved => "保存済みを閉じる",
        TextKey::AppSettingsMenu => "設定...",
        TextKey::HelpManual => "ヘルプ",
        TextKey::OfficialWebsite => "公式サイト",
        TextKey::Heading => "見出し",
        TextKey::Paragraph => "本文",
        TextKey::EditDescription => "説明を編集",
        TextKey::EditUrl => "URL を編集",
        TextKey::SelectImage => "画像を選択...",
        TextKey::Bold => "太字",
        TextKey::Italic => "斜体",
        TextKey::Strikethrough => "取り消し線",
        TextKey::InlineCode => "コード",
        TextKey::CodeBlock => "コード塊",
        TextKey::HorizontalRule => "線",
        TextKey::Quote => "引用",
        TextKey::UnorderedList => "箇条書き",
        TextKey::OrderedList => "番号リスト",
        TextKey::Todo => "ToDo",
        TextKey::Link => "リンク",
        TextKey::WikiLink => "Wiki リンク",
        TextKey::Image => "画像",
        TextKey::Table => "表",
        TextKey::NoMatchingReferenceFiles => "一致なし",
        TextKey::NoReferenceFiles => "参照なし",
        TextKey::SortCreatedDesc => "作成（新）",
        TextKey::SortCreatedAsc => "作成（旧）",
        TextKey::SortNameAsc => "名前（A-Z）",
        TextKey::SortNameDesc => "名前（Z-A）",
        TextKey::FileListShowTitle => "タイトルで表示",
        TextKey::FileListShowFileName => "ファイル名で表示",
        TextKey::SortType => "種類",
        TextKey::FileListEmpty => "ドキュメントなし",
        TextKey::SaveFailed => "保存に失敗しました",
        TextKey::OpenFailed => "開けませんでした",
        TextKey::ExportFailed => "エクスポートに失敗しました",
        TextKey::ExportCompleted => "エクスポートが完了しました",
        TextKey::FileOperationFailed => "ファイル操作に失敗しました",
        TextKey::OperationFailed => "操作に失敗しました",
        TextKey::MenuFile => "ファイル",
        TextKey::MenuEdit => "編集",
        TextKey::MenuFormat => "フォーマット",
        TextKey::MenuView => "表示",
        TextKey::Undo => "取り消す",
        TextKey::Redo => "やり直す",
        TextKey::QuitApp => "終了",
        _ => translate_english(key),
    }
}

fn translate_korean(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "환영합니다",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "설정",
        TextKey::ThemeSection => "테마",
        TextKey::FontsSection => "글꼴",
        TextKey::FormatSection => "서식",
        TextKey::ThemeLight => "라이트",
        TextKey::ThemeDark => "다크",
        TextKey::ThemeModeColorful => "컬러",
        TextKey::ThemeModeMonochrome => "단색",
        TextKey::UiFont => "UI 글꼴",
        TextKey::InterfaceLanguage => "언어",
        TextKey::UiScale => "UI 배율",
        TextKey::EditorFont => "편집기",
        TextKey::EditorFontCjk => "CJK 글꼴",
        TextKey::CodeFont => "코드 글꼴",
        TextKey::DateTimeFormat => "날짜 형식",
        TextKey::LineHeight => "줄 간격",
        TextKey::EditorFontSize => "편집기 글자 크기",
        TextKey::LetterSpacing => "자간",
        TextKey::EditorContentWidth => "콘텐츠 너비",
        TextKey::SearchFonts => "글꼴 검색...",
        TextKey::SearchLanguages => "언어 검색...",
        TextKey::SearchDateTimeFormats => "형식 검색...",
        TextKey::RenameNamePlaceholder => "이름...",
        TextKey::FileNamePlaceholder => "파일 이름...",
        TextKey::FolderNamePlaceholder => "폴더 이름...",
        TextKey::StarredFiles => "즐겨찾기 파일",
        TextKey::OpenFolder => "폴더 추가...",
        TextKey::ToolbarSidebarTooltip => "사이드바 전환",
        TextKey::ToolbarAlignTooltip => "왼쪽 정렬 전환",
        TextKey::ToolbarWrapTooltip => "자동 줄바꿈 전환",

        TextKey::ToolbarOutlineTooltip => "개요 전환",
        TextKey::ToolbarThemeTooltip => "테마 전환",
        TextKey::NewFile => "새 파일...",
        TextKey::BinaryFileMessage => "이 파일은 텍스트가 아닌 것 같습니다",
        TextKey::OpenFile => "파일 열기",
        TextKey::SearchPlaceholder => "검색...",
        TextKey::ReplacePlaceholder => "바꾸기...",
        TextKey::SearchNoResults => "결과 없음",
        TextKey::Searching => "검색 중...",
        TextKey::Replace => "바꾸기",
        TextKey::ReplaceAll => "모두 바꾸기",
        TextKey::QuickOpenPlaceholder => "파일 검색...",
        TextKey::CommandPalettePlaceholder => "명령 검색...",
        TextKey::QuickOpenEmpty => "파일 이름 또는 경로 입력",
        TextKey::QuickOpenNoResults => "파일 없음",
        TextKey::WorkspaceSearchPlaceholder => "검색...",
        TextKey::SidebarFilterPlaceholder => "파일 필터",
        TextKey::Delete => "삭제",
        TextKey::Cancel => "취소",
        TextKey::Save => "저장",
        TextKey::Discard => "저장 안 함",
        TextKey::UnsavedChangesTitle => "미저장",
        TextKey::SaveCurrentFileFirstTitle => "먼저 저장",
        TextKey::SaveCurrentFileFirstMessage => "붙여넣기 전에 저장하세요.",
        TextKey::Acknowledge => "확인",
        TextKey::CurrentFile => "현재 파일",
        TextKey::Current => "현재",
        TextKey::InfoName => "이름",
        TextKey::InfoCreated => "생성",
        TextKey::InfoModified => "수정",
        TextKey::InfoSize => "크기",
        TextKey::InfoWords => "단어 수",
        TextKey::InfoLines => "줄 수",
        TextKey::FileInfo => "정보",
        TextKey::Export => "내보내기",
        TextKey::Reset => "재설정",
        TextKey::Restore => "복원",
        TextKey::RestoreUnavailable => {
            "문서가 변경되었거나 닫혀 이 변경 사항을 복원할 수 없습니다."
        }
        TextKey::ChooseWorkspaceFolder => "폴더 선택",
        TextKey::SaveFileDialog => "파일 저장",
        TextKey::SaveAs => "다른 이름으로 저장",
        TextKey::Copied => "복사됨",
        TextKey::Untitled => "제목 없음",
        TextKey::Unsaved => "저장 안 됨",
        TextKey::Unavailable => "사용할 수 없음",
        TextKey::Statistics => "통계",
        TextKey::Attachments => "첨부 파일",
        TextKey::Images => "이미지",
        TextKey::Links => "링크",
        TextKey::Backlinks => "백링크",
        TextKey::NoLocalAttachments => "첨부 없음.",
        TextKey::NoImageLinks => "이미지 없음.",
        TextKey::NoRemoteLinks => "링크 없음.",
        TextKey::NoBacklinks => "백링크 없음.",
        TextKey::NoFileInfo => "정보 없음.",
        TextKey::MenuNewFolder => "새 폴더",
        TextKey::Rename => "이름 바꾸기",
        TextKey::Cut => "잘라내기",
        TextKey::Copy => "복사",
        TextKey::CopyToClipboard => "클립보드에 복사",
        TextKey::CopiedToClipboard => "클립보드에 복사됨",
        TextKey::ExportToFile => "파일로 내보내기",
        TextKey::Paste => "붙여넣기",
        TextKey::CollapseAllDirectories => "모두 접기",
        TextKey::ExpandAllDirectories => "모두 펼치기",
        TextKey::RevealInFinder => "파일 관리자에서 보기",
        TextKey::OpenLink => "링크 열기",
        TextKey::CopyPlainText => "텍스트 복사",
        TextKey::SelectAll => "전체 선택",
        TextKey::Star => "즐겨찾기",
        TextKey::Unstar => "즐겨찾기 해제",
        TextKey::PinTab => "탭 고정",
        TextKey::UnpinTab => "고정 해제",
        TextKey::SplitTabLeft => "왼쪽으로 분할",
        TextKey::SplitTabRight => "오른쪽으로 분할",
        TextKey::SplitTabUp => "위로 분할",
        TextKey::SplitTabDown => "아래로 분할",
        TextKey::RevealInFileTree => "트리에서 표시",
        TextKey::CopyPath => "경로 복사",
        TextKey::CopyRelativePath => "상대 경로",
        TextKey::Close => "닫기",
        TextKey::CloseOthers => "다른 것 닫기",
        TextKey::CloseLeft => "왼쪽 닫기",
        TextKey::CloseRight => "오른쪽 닫기",
        TextKey::CloseSaved => "저장됨 닫기",
        TextKey::AppSettingsMenu => "앱 설정...",
        TextKey::HelpManual => "도움말",
        TextKey::OfficialWebsite => "웹사이트",
        TextKey::Heading => "제목",
        TextKey::Paragraph => "본문",
        TextKey::EditDescription => "설명 수정",
        TextKey::EditUrl => "URL 수정",
        TextKey::SelectImage => "이미지 선택...",
        TextKey::Bold => "굵게",
        TextKey::Italic => "기울임꼴",
        TextKey::Strikethrough => "취소선",
        TextKey::InlineCode => "코드",
        TextKey::CodeBlock => "코드 블록",
        TextKey::HorizontalRule => "선",
        TextKey::Quote => "인용",
        TextKey::UnorderedList => "글머리 목록",
        TextKey::OrderedList => "번호 목록",
        TextKey::Todo => "할 일",
        TextKey::Link => "링크",
        TextKey::WikiLink => "위키 링크",
        TextKey::Image => "이미지",
        TextKey::Table => "표",
        TextKey::NoMatchingReferenceFiles => "일치 없음",
        TextKey::NoReferenceFiles => "참조 없음",
        TextKey::SortCreatedDesc => "생성(최신)",
        TextKey::SortCreatedAsc => "생성(오래됨)",
        TextKey::SortNameAsc => "이름(A-Z)",
        TextKey::SortNameDesc => "이름(Z-A)",
        TextKey::FileListShowTitle => "제목으로 표시",
        TextKey::FileListShowFileName => "파일 이름으로 표시",
        TextKey::SortType => "유형",
        TextKey::FileListEmpty => "문서 없음",
        TextKey::SaveFailed => "저장 실패",
        TextKey::OpenFailed => "열기 실패",
        TextKey::ExportFailed => "내보내기 실패",
        TextKey::ExportCompleted => "내보내기 완료",
        TextKey::FileOperationFailed => "파일 작업 실패",
        TextKey::OperationFailed => "작업 실패",
        TextKey::MenuFile => "파일",
        TextKey::MenuEdit => "편집",
        TextKey::MenuFormat => "서식",
        TextKey::MenuView => "보기",
        TextKey::Undo => "실행 취소",
        TextKey::Redo => "다시 실행",
        TextKey::QuitApp => "종료",
        _ => translate_english(key),
    }
}

fn translate_arabic(key: TextKey) -> &'static str {
    match key {
        TextKey::WelcomeTitle => "مرحبًا",
        TextKey::SettingsTitle | TextKey::SettingsPanelTitle => "الإعدادات",
        TextKey::ThemeSection => "السمة",
        TextKey::FontsSection => "الخطوط",
        TextKey::FormatSection => "التنسيقات",
        TextKey::ThemeLight => "فاتح",
        TextKey::ThemeDark => "داكن",
        TextKey::ThemeModeColorful => "ملوّن",
        TextKey::ThemeModeMonochrome => "أحادي",
        TextKey::UiFont => "خط UI",
        TextKey::InterfaceLanguage => "اللغة",
        TextKey::UiScale => "مقياس UI",
        TextKey::EditorFont => "المحرر",
        TextKey::EditorFontCjk => "CJK",
        TextKey::CodeFont => "الشفرة",
        TextKey::DateTimeFormat => "التاريخ",
        TextKey::LineHeight => "ارتفاع السطر",
        TextKey::EditorFontSize => "حجم خط المحرر",
        TextKey::LetterSpacing => "تباعد الأحرف",
        TextKey::EditorContentWidth => "عرض المحتوى",
        TextKey::SearchFonts => "بحث...",
        TextKey::SearchLanguages => "بحث...",
        TextKey::SearchDateTimeFormats => "بحث...",
        TextKey::RenameNamePlaceholder => "الاسم...",
        TextKey::FileNamePlaceholder => "اسم الملف...",
        TextKey::FolderNamePlaceholder => "اسم المجلد...",
        TextKey::StarredFiles => "الملفات المميزة",
        TextKey::OpenFolder => "إضافة مجلد...",
        TextKey::ToolbarSidebarTooltip => "الشريط الجانبي",
        TextKey::ToolbarAlignTooltip => "محاذاة اليسار",
        TextKey::ToolbarWrapTooltip => "التفاف",

        TextKey::ToolbarOutlineTooltip => "المخطط",
        TextKey::ToolbarThemeTooltip => "السمة",
        TextKey::NewFile => "ملف جديد...",
        TextKey::BinaryFileMessage => "يبدو أن هذا الملف ليس نصيًا",
        TextKey::OpenFile => "فتح الملف",
        TextKey::SearchPlaceholder => "بحث...",
        TextKey::ReplacePlaceholder => "استبدال...",
        TextKey::SearchNoResults => "لا توجد نتائج",
        TextKey::Searching => "جارٍ البحث...",
        TextKey::Replace => "استبدال",
        TextKey::ReplaceAll => "استبدال الكل",
        TextKey::QuickOpenPlaceholder => "ابحث في الملفات...",
        TextKey::CommandPalettePlaceholder => "ابحث في الأوامر...",
        TextKey::QuickOpenEmpty => "اسم أو مسار",
        TextKey::QuickOpenNoResults => "لا ملفات",
        TextKey::WorkspaceSearchPlaceholder => "بحث...",
        TextKey::SidebarFilterPlaceholder => "تصفية الملفات",
        TextKey::Delete => "حذف",
        TextKey::Cancel => "إلغاء",
        TextKey::Save => "حفظ",
        TextKey::Discard => "عدم الحفظ",
        TextKey::UnsavedChangesTitle => "غير محفوظ",
        TextKey::SaveCurrentFileFirstTitle => "احفظ أولاً",
        TextKey::SaveCurrentFileFirstMessage => "احفظ قبل اللصق.",
        TextKey::Acknowledge => "حسنًا",
        TextKey::CurrentFile => "الحالي",
        TextKey::Current => "الحالي",
        TextKey::InfoName => "الاسم",
        TextKey::InfoCreated => "تم الإنشاء",
        TextKey::InfoModified => "تم التعديل",
        TextKey::InfoSize => "الحجم",
        TextKey::InfoWords => "الكلمات",
        TextKey::InfoLines => "الأسطر",
        TextKey::FileInfo => "معلومات",
        TextKey::Export => "تصدير",
        TextKey::Reset => "إعادة تعيين",
        TextKey::Restore => "استعادة",
        TextKey::RestoreUnavailable => "لا يمكن استعادة هذا التغيير لأن المستند تغيّر أو أُغلق.",
        TextKey::ChooseWorkspaceFolder => "اختر مجلدًا",
        TextKey::SaveFileDialog => "حفظ الملف",
        TextKey::SaveAs => "حفظ باسم",
        TextKey::Copied => "تم النسخ",
        TextKey::Untitled => "بدون عنوان",
        TextKey::Unsaved => "غير محفوظ",
        TextKey::Unavailable => "غير متاح",
        TextKey::Statistics => "الإحصاءات",
        TextKey::Attachments => "المرفقات",
        TextKey::Images => "الصور",
        TextKey::Links => "الروابط",
        TextKey::Backlinks => "الروابط الخلفية",
        TextKey::NoLocalAttachments => "لا مرفقات.",
        TextKey::NoImageLinks => "لا صور.",
        TextKey::NoRemoteLinks => "لا روابط.",
        TextKey::NoBacklinks => "لا روابط خلفية.",
        TextKey::NoFileInfo => "لا معلومات.",
        TextKey::MenuNewFolder => "مجلد جديد",
        TextKey::Rename => "إعادة التسمية",
        TextKey::Cut => "قص",
        TextKey::Copy => "نسخ",
        TextKey::CopyToClipboard => "نسخ إلى الحافظة",
        TextKey::CopiedToClipboard => "تم النسخ إلى الحافظة",
        TextKey::ExportToFile => "تصدير إلى ملف",
        TextKey::Paste => "لصق",
        TextKey::CollapseAllDirectories => "طي الكل",
        TextKey::ExpandAllDirectories => "توسيع الكل",
        TextKey::RevealInFinder => "إظهار في مدير الملفات",
        TextKey::OpenLink => "فتح الرابط",
        TextKey::CopyPlainText => "نسخ نص",
        TextKey::SelectAll => "تحديد الكل",
        TextKey::Star => "تمييز بنجمة",
        TextKey::Unstar => "إزالة النجمة",
        TextKey::PinTab => "تثبيت التبويب",
        TextKey::UnpinTab => "إلغاء التثبيت",
        TextKey::SplitTabLeft => "تقسيم لليسار",
        TextKey::SplitTabRight => "تقسيم لليمين",
        TextKey::SplitTabUp => "تقسيم للأعلى",
        TextKey::SplitTabDown => "تقسيم للأسفل",
        TextKey::RevealInFileTree => "إظهار في الشجرة",
        TextKey::CopyPath => "نسخ المسار",
        TextKey::CopyRelativePath => "نسخ مسار نسبي",
        TextKey::Close => "إغلاق",
        TextKey::CloseOthers => "إغلاق الأخرى",
        TextKey::CloseLeft => "إغلاق إلى اليسار",
        TextKey::CloseRight => "إغلاق إلى اليمين",
        TextKey::CloseSaved => "إغلاق المحفوظة",
        TextKey::AppSettingsMenu => "إعدادات التطبيق...",
        TextKey::HelpManual => "دليل المساعدة",
        TextKey::OfficialWebsite => "الموقع",
        TextKey::Heading => "عنوان",
        TextKey::Paragraph => "فقرة",
        TextKey::EditDescription => "تعديل الوصف",
        TextKey::EditUrl => "تعديل الرابط",
        TextKey::SelectImage => "اختيار صورة...",
        TextKey::Bold => "عريض",
        TextKey::Italic => "مائل",
        TextKey::Strikethrough => "مشطوب",
        TextKey::InlineCode => "شفرة",
        TextKey::CodeBlock => "كتلة شفرة",
        TextKey::HorizontalRule => "خط",
        TextKey::Quote => "اقتباس",
        TextKey::UnorderedList => "قائمة نقطية",
        TextKey::OrderedList => "قائمة مرقمة",
        TextKey::Todo => "مهمة",
        TextKey::Link => "رابط",
        TextKey::WikiLink => "رابط ويكي",
        TextKey::Image => "صورة",
        TextKey::Table => "جدول",
        TextKey::NoMatchingReferenceFiles => "لا نتائج",
        TextKey::NoReferenceFiles => "لا مراجع",
        TextKey::SortCreatedDesc => "الإنشاء (الأحدث)",
        TextKey::SortCreatedAsc => "الإنشاء (الأقدم)",
        TextKey::SortNameAsc => "الاسم (A-Z)",
        TextKey::SortNameDesc => "الاسم (Z-A)",
        TextKey::FileListShowTitle => "عرض العنوان",
        TextKey::FileListShowFileName => "عرض اسم الملف",
        TextKey::SortType => "النوع",
        TextKey::FileListEmpty => "لا توجد مستندات",
        TextKey::SaveFailed => "فشل الحفظ",
        TextKey::OpenFailed => "فشل الفتح",
        TextKey::ExportFailed => "فشل التصدير",
        TextKey::ExportCompleted => "اكتمل التصدير",
        TextKey::FileOperationFailed => "فشلت عملية الملف",
        TextKey::OperationFailed => "فشلت العملية",
        TextKey::MenuFile => "ملف",
        TextKey::MenuEdit => "تحرير",
        TextKey::MenuFormat => "تنسيق",
        TextKey::MenuView => "عرض",
        TextKey::Undo => "تراجع",
        TextKey::Redo => "إعادة",
        TextKey::QuitApp => "إنهاء",
        _ => translate_english(key),
    }
}

#[cfg(test)]
mod action_label_tests {
    use super::{
        UiLanguage, daily_notes_settings_label, outline_action_label,
        sidebar_visibility_action_label, theme_action_label,
    };

    #[test]
    fn simplified_chinese_visibility_labels_are_explicit_actions() {
        assert_eq!(
            outline_action_label(UiLanguage::ChineseSimplified, false),
            "显示大纲"
        );
        assert_eq!(
            outline_action_label(UiLanguage::ChineseSimplified, true),
            "隐藏大纲"
        );
        assert_eq!(
            sidebar_visibility_action_label(UiLanguage::ChineseSimplified, false),
            "显示边栏"
        );
        assert_eq!(
            sidebar_visibility_action_label(UiLanguage::ChineseSimplified, true),
            "隐藏边栏"
        );
    }

    #[test]
    fn daily_notes_settings_labels_cover_every_language() {
        for &language in UiLanguage::supported() {
            for key in ["section", "folder", "template", "date_format", "hint"] {
                assert!(
                    !daily_notes_settings_label(language, key).is_empty(),
                    "missing {language:?} {key}"
                );
            }
        }
        assert_eq!(
            daily_notes_settings_label(UiLanguage::ChineseSimplified, "section"),
            "今日日记"
        );
    }

    #[test]
    fn simplified_chinese_theme_label_describes_the_target_appearance() {
        assert_eq!(
            theme_action_label(UiLanguage::ChineseSimplified, false),
            "切换深色"
        );
        assert_eq!(
            theme_action_label(UiLanguage::ChineseSimplified, true),
            "切换浅色"
        );
    }
}
mod commands;
pub use commands::menu_command_label;
mod messages;
pub use messages::MessageKey;
