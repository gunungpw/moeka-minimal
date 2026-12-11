use std::path::{Path, PathBuf};

use moeka_i18n::{UiLanguage, default_language_code};
use moeka_theme::{EditorThemeMode, Theme, ThemeKind};

use crate::config_store;

/// How the light/dark appearance is chosen. `Manual` keeps whatever theme the
/// user last picked; `Auto` mirrors the OS appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Auto,
    Manual,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }

    fn from_str(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "manual" | "light" | "dark" => Some(Self::Manual),
            _ => None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct AppSettings {
    #[serde(default)]
    pub ui_corners: moeka_ui::style::UiCorners,
    #[serde(default = "default_theme")]
    pub theme: String,
    /// `auto` follows the system appearance; `light`/`dark` pin it.
    #[serde(default = "default_stored_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_dark_theme")]
    pub dark_theme: String,
    #[serde(default = "default_light_theme")]
    pub light_theme: String,
    #[serde(default = "default_dark_editor_theme_mode")]
    pub dark_editor_theme_mode: String,
    #[serde(default = "default_light_editor_theme_mode")]
    pub light_editor_theme_mode: String,
    #[serde(default = "default_editor_theme_mode")]
    pub editor_theme_mode: String,
    #[serde(default = "default_ui_font")]
    pub ui_font: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "default_body_latin_font")]
    pub body_latin_font: String,
    #[serde(default = "default_body_cjk_font")]
    pub body_cjk_font: String,
    #[serde(default = "default_code_font")]
    pub code_font: String,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    #[serde(default = "default_letter_spacing")]
    pub letter_spacing: f32,
    #[serde(default = "default_editor_content_width")]
    pub editor_content_width: f32,
    #[serde(default = "default_sidebar_sort_mode")]
    pub sidebar_sort_mode: String,
    #[serde(default = "default_file_list_display_mode")]
    pub file_list_display_mode: String,
    #[serde(default)]
    pub file_list_width: Option<f32>,
    #[serde(default)]
    pub workspace_search_width: Option<f32>,
    #[serde(default = "default_file_list_visible")]
    pub file_list_visible: bool,
    #[serde(default = "default_date_time_format")]
    pub date_time_format: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starred_files: Vec<PathBuf>,
    #[serde(default)]
    pub starred_collapsed: bool,
    #[serde(default = "default_outline_rail_visible")]
    pub outline_rail_visible: bool,
    #[serde(default = "default_show_whitespace")]
    pub show_whitespace: bool,
    #[serde(default = "default_highlight_line_background")]
    pub highlight_line_background: bool,
    #[serde(default)]
    pub default_left_align: bool,
    #[serde(default = "default_simple_mode")]
    pub simple_mode: bool,
    #[serde(default)]
    pub auto_save: bool,
    #[serde(default = "default_auto_pairing")]
    pub auto_pairing: bool,
    #[serde(default = "default_attachment_location")]
    pub attachment_location: String,
    #[serde(default = "default_attachment_folder")]
    pub attachment_folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_folder_template: Option<String>,
    #[serde(default = "default_link_syntax")]
    pub link_syntax: String,
    #[serde(default = "default_link_path_style")]
    pub link_path_style: String,
    #[serde(default)]
    pub attachment_external_folder: String,
    #[serde(default)]
    pub attachment_external_folder_bookmark: String,
    /// Workspace-relative folder for daily notes; empty auto-detects `00-NOTES`.
    #[serde(default)]
    pub daily_notes_folder: String,
    /// Workspace-relative Markdown template for daily notes; empty auto-detects
    /// a template under `10-TEMPLATES`.
    #[serde(default)]
    pub daily_notes_template: String,
    /// chrono format for the daily note file name; default `%Y-%m-%d`.
    #[serde(default = "default_daily_notes_date_format")]
    pub daily_notes_date_format: String,
    #[serde(default = "default_sidebar_always_dark")]
    pub sidebar_always_dark: bool,
    /// User keybinding overrides: command id (see `CommandId::config_key`) to
    /// gpui keystroke string, e.g. `save: cmd-shift-s`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub keybindings: std::collections::BTreeMap<String, String>,
}

fn default_theme() -> String {
    "One Dark".to_string()
}

/// Settings files written before the auto mode existed keep their explicit
/// light/dark choice; only fresh installs (see `Default`) start on auto.
fn default_stored_theme_mode() -> String {
    ThemeMode::Manual.as_str().to_string()
}

fn default_dark_theme() -> String {
    "One Dark".to_string()
}

fn default_light_theme() -> String {
    "Porcelain Mist".to_string()
}

fn default_ui_font() -> String {
    moeka_ui::fonts::MONOSPACE.to_string()
}

fn default_language() -> String {
    default_language_code()
}

fn default_editor_theme_mode() -> String {
    EditorThemeMode::Colorful.as_str().to_string()
}

fn default_dark_editor_theme_mode() -> String {
    EditorThemeMode::Colorful.as_str().to_string()
}

fn default_light_editor_theme_mode() -> String {
    EditorThemeMode::Colorful.as_str().to_string()
}

fn default_ui_scale() -> f32 {
    1.2
}

fn default_body_latin_font() -> String {
    moeka_ui::fonts::MONOSPACE.to_string()
}

fn default_body_cjk_font() -> String {
    moeka_ui::fonts::MONOSPACE.to_string()
}

fn default_code_font() -> String {
    moeka_ui::fonts::MONOSPACE.to_string()
}

fn default_font_size() -> f32 {
    15.0
}

fn default_line_height() -> f32 {
    1.7
}

fn default_letter_spacing() -> f32 {
    1.0
}

fn default_editor_content_width() -> f32 {
    700.0
}

fn default_sidebar_sort_mode() -> String {
    "created_desc".to_string()
}

fn default_file_list_display_mode() -> String {
    "title".to_string()
}

fn default_date_time_format() -> String {
    "%Y-%m-%d %H:%M".to_string()
}

fn default_file_list_visible() -> bool {
    true
}

fn default_outline_rail_visible() -> bool {
    true
}

fn default_show_whitespace() -> bool {
    false
}

fn default_highlight_line_background() -> bool {
    true
}

fn default_simple_mode() -> bool {
    true
}

fn default_attachment_location() -> String {
    "workspace_folder".to_string()
}

fn default_attachment_folder() -> String {
    "attachments".to_string()
}

fn default_link_syntax() -> String {
    "markdown".to_string()
}

fn default_link_path_style() -> String {
    "relative".to_string()
}

fn default_daily_notes_date_format() -> String {
    "%Y-%m-%d".to_string()
}

fn default_sidebar_always_dark() -> bool {
    true
}

fn default_auto_pairing() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ui_corners: moeka_ui::style::UiCorners::default(),
            theme: default_theme(),
            theme_mode: ThemeMode::Auto.as_str().to_string(),
            dark_theme: default_dark_theme(),
            light_theme: default_light_theme(),
            dark_editor_theme_mode: default_dark_editor_theme_mode(),
            light_editor_theme_mode: default_light_editor_theme_mode(),
            editor_theme_mode: default_editor_theme_mode(),
            ui_font: default_ui_font(),
            language: default_language(),
            ui_scale: default_ui_scale(),
            body_latin_font: default_body_latin_font(),
            body_cjk_font: default_body_cjk_font(),
            code_font: default_code_font(),
            font_size: default_font_size(),
            line_height: default_line_height(),
            letter_spacing: default_letter_spacing(),
            editor_content_width: default_editor_content_width(),
            sidebar_sort_mode: default_sidebar_sort_mode(),
            file_list_display_mode: default_file_list_display_mode(),
            file_list_width: None,
            workspace_search_width: None,
            file_list_visible: default_file_list_visible(),
            date_time_format: default_date_time_format(),
            starred_files: Vec::new(),
            starred_collapsed: false,
            outline_rail_visible: default_outline_rail_visible(),
            show_whitespace: default_show_whitespace(),
            highlight_line_background: default_highlight_line_background(),
            default_left_align: false,
            simple_mode: default_simple_mode(),
            auto_save: false,
            auto_pairing: default_auto_pairing(),
            attachment_location: default_attachment_location(),
            attachment_folder: default_attachment_folder(),
            attachment_folder_template: None,
            link_syntax: default_link_syntax(),
            link_path_style: default_link_path_style(),
            attachment_external_folder: String::new(),
            attachment_external_folder_bookmark: String::new(),
            daily_notes_folder: String::new(),
            daily_notes_template: String::new(),
            daily_notes_date_format: default_daily_notes_date_format(),
            sidebar_always_dark: default_sidebar_always_dark(),
            keybindings: std::collections::BTreeMap::new(),
        }
    }
}

impl AppSettings {
    pub fn ui_style_spec(&self) -> moeka_ui::style::UiStyleSpec {
        moeka_ui::style::UiStyleSpec {
            appearance: moeka_ui::style::UiAppearance {
                corners: self.ui_corners,
            },
            ..Default::default()
        }
    }

    pub fn effective_editor_font_size(&self) -> f32 {
        (self.font_size - 1.0).clamp(9.0, 29.0)
    }

    pub fn effective_editor_content_width(&self) -> f32 {
        self.editor_content_width.round().clamp(320.0, 1600.0)
    }

    pub fn attachment_base_location(&self) -> &'static str {
        match self.attachment_location.as_str() {
            "workspace_root" | "workspace_folder" => "workspace_root",
            "external_folder" => "external_folder",
            _ => "current_file",
        }
    }

    pub fn effective_attachment_folder_template(&self) -> String {
        self.attachment_folder_template.clone().unwrap_or_else(|| {
            if matches!(
                self.attachment_location.as_str(),
                "workspace_folder" | "current_file_subfolder"
            ) {
                self.attachment_folder.replace('$', "$$")
            } else {
                String::new()
            }
        })
    }

    pub fn load() -> Self {
        config_store::load_settings()
    }

    pub fn save(&self) {
        config_store::save_settings(self);
    }

    pub fn theme_kind(&self) -> ThemeKind {
        Self::parse_theme_kind(&self.theme).unwrap_or_else(|| {
            if self.theme.eq_ignore_ascii_case("light") {
                self.light_theme_kind()
            } else {
                self.dark_theme_kind()
            }
        })
    }

    pub fn theme_mode(&self) -> ThemeMode {
        ThemeMode::from_str(&self.theme_mode).unwrap_or(ThemeMode::Manual)
    }

    pub fn ui_language(&self) -> UiLanguage {
        UiLanguage::from_code(&self.language).unwrap_or_else(moeka_i18n::detect_system_language)
    }

    pub fn ui_theme_for(&self, editor_theme_kind: ThemeKind) -> Theme {
        editor_theme_kind.build()
    }

    pub fn dark_theme_kind(&self) -> ThemeKind {
        match Self::parse_theme_kind(&self.dark_theme) {
            Some(kind) if kind.is_dark() => kind,
            _ => match Self::parse_theme_kind(&self.theme) {
                Some(kind) if kind.is_dark() => kind,
                _ => ThemeKind::OneDark,
            },
        }
    }

    pub fn light_theme_kind(&self) -> ThemeKind {
        match Self::parse_theme_kind(&self.light_theme) {
            Some(kind) if !kind.is_dark() => kind,
            _ => match Self::parse_theme_kind(&self.theme) {
                Some(kind) if !kind.is_dark() => kind,
                _ => ThemeKind::PorcelainMist,
            },
        }
    }

    fn parse_theme_kind(value: &str) -> Option<ThemeKind> {
        ThemeKind::dark_themes()
            .iter()
            .chain(ThemeKind::light_themes())
            .copied()
            .find(|kind| kind.label() == value)
    }

    pub fn sidebar_sort_mode(&self) -> SidebarSortMode {
        match self.sidebar_sort_mode.as_str() {
            "created_asc" => SidebarSortMode::CreatedAsc,
            "name_asc" => SidebarSortMode::NameAsc,
            "name_desc" => SidebarSortMode::NameDesc,
            "type" => SidebarSortMode::Type,
            _ => SidebarSortMode::CreatedDesc,
        }
    }

    pub fn editor_theme_mode(&self) -> EditorThemeMode {
        EditorThemeMode::from_str(&self.editor_theme_mode).unwrap_or(EditorThemeMode::Colorful)
    }

    pub fn dark_editor_theme_mode(&self) -> EditorThemeMode {
        EditorThemeMode::from_str(&self.dark_editor_theme_mode)
            .or_else(|| {
                self.theme_kind()
                    .is_dark()
                    .then(|| self.editor_theme_mode())
            })
            .unwrap_or(EditorThemeMode::Colorful)
    }

    pub fn light_editor_theme_mode(&self) -> EditorThemeMode {
        EditorThemeMode::from_str(&self.light_editor_theme_mode)
            .or_else(|| (!self.theme_kind().is_dark()).then(|| self.editor_theme_mode()))
            .unwrap_or(EditorThemeMode::Colorful)
    }

    pub fn editor_theme_mode_for_appearance(&self, is_dark: bool) -> EditorThemeMode {
        if is_dark {
            self.dark_editor_theme_mode()
        } else {
            self.light_editor_theme_mode()
        }
    }

    pub fn set_editor_theme_mode_for_appearance(&mut self, is_dark: bool, mode: EditorThemeMode) {
        if is_dark {
            self.dark_editor_theme_mode = mode.as_str().to_string();
        } else {
            self.light_editor_theme_mode = mode.as_str().to_string();
        }
        self.editor_theme_mode = mode.as_str().to_string();
    }

    pub fn set_sidebar_sort_mode(&mut self, mode: SidebarSortMode) {
        self.sidebar_sort_mode = match mode {
            SidebarSortMode::CreatedDesc => "created_desc",
            SidebarSortMode::CreatedAsc => "created_asc",
            SidebarSortMode::NameAsc => "name_asc",
            SidebarSortMode::NameDesc => "name_desc",
            SidebarSortMode::Type => "type",
        }
        .to_string();
    }

    pub fn file_list_display_mode(&self) -> FileListDisplayMode {
        match self.file_list_display_mode.as_str() {
            "file_name" => FileListDisplayMode::FileName,
            _ => FileListDisplayMode::Title,
        }
    }

    pub fn set_file_list_display_mode(&mut self, mode: FileListDisplayMode) {
        self.file_list_display_mode = match mode {
            FileListDisplayMode::Title => "title",
            FileListDisplayMode::FileName => "file_name",
        }
        .to_string();
    }

    pub fn date_time_format(&self) -> &str {
        if self.date_time_format.trim().is_empty() {
            "%Y-%m-%d %H:%M"
        } else {
            &self.date_time_format
        }
    }

    pub fn set_date_time_format(&mut self, format: String) {
        self.date_time_format = format;
    }

    pub fn is_starred_file(&self, path: &Path) -> bool {
        self.starred_files.iter().any(|candidate| candidate == path)
    }

    pub fn add_starred_file(&mut self, path: PathBuf) {
        self.starred_files.retain(|candidate| candidate != &path);
        self.starred_files.insert(0, path);
    }

    pub fn remove_starred_file(&mut self, path: &Path) -> bool {
        let original_len = self.starred_files.len();
        self.starred_files.retain(|candidate| candidate != path);
        self.starred_files.len() != original_len
    }

    /// An unavailable mount is not evidence of deletion. Only remove duplicate
    /// records here; confirmed deletes/renames use the explicit prefix helpers.
    #[cfg(test)]
    pub fn prune_missing_starred_files(&mut self) -> bool {
        let original_len = self.starred_files.len();
        let mut seen = std::collections::HashSet::new();
        self.starred_files.retain(|path| seen.insert(path.clone()));
        self.starred_files.len() != original_len
    }

    pub fn rename_starred_prefix(&mut self, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for path in &mut self.starred_files {
            if path == from {
                *path = to.to_path_buf();
                changed = true;
                continue;
            }
            if let Ok(relative) = path.strip_prefix(from) {
                *path = to.join(relative);
                changed = true;
            }
        }
        if changed {
            let mut deduped = Vec::with_capacity(self.starred_files.len());
            for path in std::mem::take(&mut self.starred_files) {
                if !deduped.contains(&path) {
                    deduped.push(path);
                }
            }
            self.starred_files = deduped;
        }
        changed
    }

    pub fn remove_starred_prefix(&mut self, prefix: &Path) -> bool {
        let original_len = self.starred_files.len();
        self.starred_files.retain(|path| !path.starts_with(prefix));
        self.starred_files.len() != original_len
    }
}

pub fn theme_kind_to_string(kind: ThemeKind) -> String {
    kind.label().to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidebarSortMode {
    CreatedDesc,
    CreatedAsc,
    NameAsc,
    NameDesc,
    Type,
}

impl SidebarSortMode {
    pub fn label_key(self) -> moeka_i18n::TextKey {
        match self {
            Self::CreatedDesc => moeka_i18n::TextKey::SortCreatedDesc,
            Self::CreatedAsc => moeka_i18n::TextKey::SortCreatedAsc,
            Self::NameAsc => moeka_i18n::TextKey::SortNameAsc,
            Self::NameDesc => moeka_i18n::TextKey::SortNameDesc,
            Self::Type => moeka_i18n::TextKey::SortType,
        }
    }
}

/// Whether FileList items show the extracted document title or the file name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileListDisplayMode {
    Title,
    FileName,
}

impl FileListDisplayMode {
    pub fn label_key(self) -> moeka_i18n::TextKey {
        match self {
            Self::Title => moeka_i18n::TextKey::FileListShowTitle,
            Self::FileName => moeka_i18n::TextKey::FileListShowFileName,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, theme_kind_to_string};

    #[test]
    fn auto_pairing_defaults_on_and_persists_off() {
        let legacy: AppSettings = serde_yaml_ng::from_str("{}").unwrap();
        assert!(legacy.auto_pairing);
        let disabled: AppSettings = serde_yaml_ng::from_str("auto_pairing: false").unwrap();
        assert!(!disabled.auto_pairing);
        let restored: AppSettings =
            serde_yaml_ng::from_str(&serde_yaml_ng::to_string(&disabled).unwrap()).unwrap();
        assert!(!restored.auto_pairing);
    }

    use moeka_theme::{EditorThemeMode, ThemeKind};

    #[test]
    fn legacy_animation_setting_is_ignored_and_not_written_back() {
        let legacy: AppSettings = serde_yaml_ng::from_str("{}").unwrap();
        assert!(legacy.ui_style_spec().animations_enabled);
        let off: AppSettings = serde_yaml_ng::from_str("animations_enabled: false").unwrap();
        assert!(off.ui_style_spec().animations_enabled);
        assert!(
            !serde_yaml_ng::to_string(&off)
                .unwrap()
                .contains("animations_enabled")
        );
    }
    #[test]
    fn interface_appearance_defaults_and_roundtrips_without_changing_document_settings() {
        use moeka_ui::style::UiCorners;
        let legacy: AppSettings = serde_yaml_ng::from_str("{}").unwrap();
        assert_eq!(legacy.ui_corners, UiCorners::Half);
        assert_eq!(
            legacy.ui_style_spec().appearance,
            moeka_ui::style::UiAppearance::default()
        );
        for corners in UiCorners::ALL {
            let settings = AppSettings {
                ui_corners: corners,
                ..legacy.clone()
            };
            let encoded = serde_yaml_ng::to_string(&settings).unwrap();
            let restored: AppSettings = serde_yaml_ng::from_str(&encoded).unwrap();
            assert_eq!(restored, settings);
            assert_eq!(restored.ui_style_spec().appearance.corners, corners);
            assert_eq!(restored.font_size, legacy.font_size);
            assert_eq!(restored.editor_theme_mode, legacy.editor_theme_mode);
        }
        let old_elevation: AppSettings = serde_yaml_ng::from_str("ui_elevation: true").unwrap();
        assert_eq!(old_elevation, legacy);
        assert!(
            !serde_yaml_ng::to_string(&old_elevation)
                .unwrap()
                .contains("ui_elevation")
        );
        // Configs written while the removed preset existed keep loading.
        let removed: AppSettings = serde_yaml_ng::from_str("ui_style: shadcn").unwrap();
        assert_eq!(removed, legacy);
        let removed_paper: AppSettings = serde_yaml_ng::from_str("ui_look: paper_shell").unwrap();
        assert_eq!(removed_paper, legacy);
        for (old, expected) in [
            ("small", UiCorners::Half),
            ("standard", UiCorners::Half),
            ("large", UiCorners::Full),
        ] {
            let restored: AppSettings =
                serde_yaml_ng::from_str(&format!("ui_corners: {old}")).unwrap();
            assert_eq!(restored.ui_corners, expected);
        }
        assert!(serde_yaml_ng::from_str::<AppSettings>("ui_corners: round").is_err());
    }

    #[test]
    fn starred_pruning_preserves_unknown_offline_paths_and_only_removes_duplicates() {
        let mut settings = AppSettings::default();
        let unknown = std::path::PathBuf::from("offline-workspace/unavailable.md");
        let known = std::path::PathBuf::from("workspace/note.md");
        settings.starred_files = vec![unknown.clone(), known.clone(), unknown.clone()];
        assert!(settings.prune_missing_starred_files());
        assert_eq!(settings.starred_files, vec![unknown, known]);
        assert!(!settings.prune_missing_starred_files());
    }

    #[test]
    fn default_left_align_is_off_for_existing_settings_and_roundtrips_when_enabled() {
        let mut json = serde_json::to_value(AppSettings::default()).unwrap();
        json.as_object_mut().unwrap().remove("default_left_align");
        let mut settings: AppSettings = serde_json::from_value(json).unwrap();
        assert!(!settings.default_left_align);
        settings.default_left_align = true;
        let restored: AppSettings =
            serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
        assert!(restored.default_left_align);
    }

    #[test]
    fn curated_theme_names_round_trip() {
        for kind in ThemeKind::dark_themes()
            .iter()
            .chain(ThemeKind::light_themes())
            .copied()
        {
            assert_eq!(
                AppSettings::parse_theme_kind(&theme_kind_to_string(kind)),
                Some(kind)
            );
        }
        assert_eq!(ThemeKind::dark_themes().len(), 16);
        assert_eq!(ThemeKind::light_themes().len(), 16);
        assert!(
            ThemeKind::dark_themes()
                .iter()
                .chain(ThemeKind::light_themes())
                .all(|kind| kind.label().split_whitespace().count() >= 2)
        );
    }

    #[test]
    fn every_curated_theme_drives_the_complete_ui() {
        let settings = AppSettings::default();
        for kind in ThemeKind::dark_themes()
            .iter()
            .chain(ThemeKind::light_themes())
            .copied()
        {
            let editor = kind.build();
            let ui = settings.ui_theme_for(kind);
            assert_eq!(ui.bg_primary, editor.bg_primary, "{}", kind.label());
            assert_eq!(ui.bg_secondary, editor.bg_secondary, "{}", kind.label());
            assert_eq!(ui.text_primary, editor.text_primary, "{}", kind.label());
        }
    }

    #[test]
    fn default_fonts_all_use_the_platform_monospace_family() {
        let settings = AppSettings::default();
        let expected = moeka_ui::fonts::MONOSPACE;

        assert_eq!(settings.ui_font, expected);
        assert_eq!(settings.body_latin_font, expected);
        assert_eq!(settings.body_cjk_font, expected);
        assert_eq!(settings.code_font, expected);
    }

    #[test]
    fn defaults_enable_simple_mode_and_use_workspace_attachments_folder() {
        let settings = AppSettings::default();

        assert!(settings.simple_mode);
        assert_eq!(settings.attachment_location, "workspace_folder");
        assert_eq!(settings.attachment_folder, "attachments");

        let missing_fields: AppSettings =
            serde_yaml_ng::from_str("{}\n").expect("default settings");
        assert!(missing_fields.simple_mode);
        assert_eq!(missing_fields.attachment_location, "workspace_folder");
        assert_eq!(missing_fields.attachment_folder, "attachments");
        assert_eq!(missing_fields.link_syntax, "markdown");
        assert_eq!(missing_fields.link_path_style, "relative");
    }

    #[test]
    fn removed_mermaid_settings_are_ignored_and_not_saved() {
        let settings: AppSettings =
            serde_yaml_ng::from_str("mermaid_style: editorial\nmermaid_theme: mermaid-dark\n")
                .unwrap();
        let yaml = serde_yaml_ng::to_string(&settings).unwrap();
        assert!(!yaml.contains("mermaid_style"));
        assert!(!yaml.contains("mermaid_theme"));
    }

    #[test]
    fn editor_body_font_size_is_one_point_smaller_than_the_legacy_setting() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.font_size, 15.0);
        assert_eq!(settings.effective_editor_font_size(), 14.0);

        settings.font_size = 20.0;
        assert_eq!(settings.effective_editor_font_size(), 19.0);
    }

    #[test]
    fn editor_content_width_defaults_to_700() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.editor_content_width, 700.0);
        assert_eq!(settings.effective_editor_content_width(), 700.0);

        settings.editor_content_width = 100.0;
        assert_eq!(settings.effective_editor_content_width(), 320.0);

        settings.editor_content_width = 2000.0;
        assert_eq!(settings.effective_editor_content_width(), 1600.0);
    }

    #[test]
    fn auto_save_defaults_to_disabled() {
        assert!(!AppSettings::default().auto_save);
    }

    #[test]
    fn legacy_terminal_settings_are_ignored_and_not_written_back() {
        let mut yaml = serde_yaml_ng::to_string(&AppSettings::default()).unwrap();
        yaml.push_str(
            "terminal_cursor_shape: bar\nterminal_copy_on_select: false\nterminal_launch_command: claude_code\nterminal_command_args: claude\nterminal_font: Menlo\nterminal_font_size: 20\n",
        );
        let settings: AppSettings = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(settings, AppSettings::default());
        assert!(
            !serde_yaml_ng::to_string(&settings)
                .unwrap()
                .contains("terminal_")
        );
    }

    #[test]
    fn editor_theme_mode_defaults_to_colorful() {
        assert_eq!(
            AppSettings::default().editor_theme_mode(),
            EditorThemeMode::Colorful
        );
        assert_eq!(
            AppSettings::default().dark_editor_theme_mode(),
            EditorThemeMode::Colorful
        );
        assert_eq!(
            AppSettings::default().light_editor_theme_mode(),
            EditorThemeMode::Colorful
        );
    }

    #[test]
    fn invalid_editor_theme_mode_falls_back_to_colorful() {
        let settings = AppSettings {
            editor_theme_mode: "unexpected".to_string(),
            ..AppSettings::default()
        };

        assert_eq!(settings.editor_theme_mode(), EditorThemeMode::Colorful);
    }

    #[test]
    fn appearance_specific_editor_theme_mode_uses_matching_slot() {
        let settings = AppSettings {
            theme: "One Dark".to_string(),
            dark_editor_theme_mode: "monochrome".to_string(),
            light_editor_theme_mode: "colorful".to_string(),
            ..AppSettings::default()
        };

        assert_eq!(
            settings.editor_theme_mode_for_appearance(true),
            EditorThemeMode::Monochrome
        );
        assert_eq!(
            settings.editor_theme_mode_for_appearance(false),
            EditorThemeMode::Colorful
        );
    }
}
