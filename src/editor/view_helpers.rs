// Shared editor helpers: timing/layout constants, bracket matching,
// clipboard image normalization, file-kind classification, Markdown
// target/heading helpers, task-list helpers, and welcome-tab
// construction, split out of mod.rs (Phase 2; behaviour unchanged).
use super::*;

pub(super) const CODE_BLOCK_COPY_FEEDBACK_MS: u64 = 1000;
pub(super) const PANEL_ANIMATION_FRAME_MS: u64 = 8;
/// Maximum gap between consecutive single-character edits for them to be merged
/// into one undo step (word and pause grouping).
pub(super) const UNDO_GROUP_INTERVAL: Duration = Duration::from_millis(1000);

pub(super) fn typing_starts_undo_group(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|character| character.is_whitespace() || character.is_ascii_punctuation())
}
pub(super) const LINE_DISPLAY_CACHE_TRIM_MIN_LINES: usize = 20_000;
pub(super) const LINE_DISPLAY_CACHE_MAX_CACHED_LINES: usize = 2_000;
pub(super) const LINE_DISPLAY_CACHE_VISIBLE_MARGIN_LINES: usize = 600;
pub(super) const LINE_DISPLAY_CACHE_CURSOR_MARGIN_LINES: usize = 200;
pub(super) const LINE_DISPLAY_CACHE_TRIM_UPDATE_INTERVAL: usize = 64;
pub(super) const SPARSE_LINE_GEOMETRY_BLOCK_LINES: usize = 256;
pub(super) const WELCOME_TAB_ID: &str = "welcome-1";

pub(super) fn ease_in_out_cubic(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub(super) fn text_tab_is_dirty(saved_text: Option<&str>, current_text: &str) -> bool {
    match saved_text {
        Some(saved_text) => saved_text != current_text,
        None => !current_text.is_empty(),
    }
}

/// Finds the nesting-aware matching bracket for the ASCII bracket located at
/// `bracket_offset` (a byte offset). Brackets are ASCII so byte scanning is safe
/// even for multi-byte UTF-8 text. Returns the partner's byte offset.
pub(super) fn matching_bracket_offset(text: &str, bracket_offset: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let ch = *bytes.get(bracket_offset)?;
    let (open, close, forward) = match ch {
        b'(' => (b'(', b')', true),
        b'[' => (b'[', b']', true),
        b'{' => (b'{', b'}', true),
        b')' => (b'(', b')', false),
        b']' => (b'[', b']', false),
        b'}' => (b'{', b'}', false),
        _ => return None,
    };

    let mut depth: i32 = 0;
    if forward {
        let mut i = bracket_offset;
        while i < bytes.len() {
            let b = bytes[i];
            if b == open {
                depth += 1;
            } else if b == close {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            i += 1;
        }
    } else {
        let mut i = bracket_offset as isize;
        while i >= 0 {
            let b = bytes[i as usize];
            if b == close {
                depth += 1;
            } else if b == open {
                depth -= 1;
                if depth == 0 {
                    return Some(i as usize);
                }
            }
            i -= 1;
        }
    }
    None
}

pub(super) fn timestamp_file_stem() -> String {
    Local::now().format("%Y%m%d%H%M%S").to_string()
}

pub(super) fn image_extension(format: gpui::ImageFormat) -> &'static str {
    match format {
        gpui::ImageFormat::Png => "png",
        gpui::ImageFormat::Jpeg => "jpg",
        gpui::ImageFormat::Webp => "webp",
        gpui::ImageFormat::Gif => "gif",
        gpui::ImageFormat::Svg => "svg",
        gpui::ImageFormat::Bmp => "bmp",
        gpui::ImageFormat::Tiff => "tiff",
        gpui::ImageFormat::Ico => "ico",
        gpui::ImageFormat::Pnm => "pnm",
    }
}

pub(super) fn normalize_clipboard_image(image: &gpui::Image) -> gpui::Image {
    if image.format == gpui::ImageFormat::Png {
        return image.clone();
    }

    let Ok(decoded) = image::load_from_memory(&image.bytes) else {
        return image.clone();
    };

    let mut cursor = IoCursor::new(Vec::new());
    if decoded
        .write_to(&mut cursor, image::ImageFormat::Png)
        .is_err()
    {
        return image.clone();
    }

    gpui::Image::from_bytes(gpui::ImageFormat::Png, cursor.into_inner())
}

pub(super) fn is_image_path(path: &Path) -> bool {
    crate::platform::image_decode::is_image_path(path)
}

#[cfg(test)]
pub(super) fn unique_import_path(directory: &Path, stem: &str, extension: Option<&str>) -> PathBuf {
    let normalized_extension = extension
        .map(str::trim)
        .filter(|extension| !extension.is_empty())
        .map(|extension| extension.trim_start_matches('.'));
    let mut suffix = 0usize;

    loop {
        let file_name = match (suffix, normalized_extension) {
            (0, Some(extension)) => format!("{stem}.{extension}"),
            (0, None) => stem.to_string(),
            (_, Some(extension)) => format!("{stem}-{suffix}.{extension}"),
            (_, None) => format!("{stem}-{suffix}"),
        };
        let candidate = directory.join(&file_name);
        if moeka_fs::local::native::metadata(&candidate).is_err() {
            return candidate;
        }
        suffix += 1;
    }
}

pub(super) fn parse_file_urls_from_text(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(crate::platform::paths::path_from_file_url)
        .collect()
}

pub(super) fn normalize_ordered_list_numbers_in_buffer(
    buffer: &mut Buffer,
) -> Option<(usize, usize)> {
    if buffer.line_count() == 0 {
        return None;
    }

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut number_stack: Vec<(usize, u32)> = Vec::new();
    let mut changed_line_range: Option<(usize, usize)> = None;
    let decorations = markdown::parse_decorations(buffer.text());

    for line in 0..buffer.line_count() {
        let line_content = buffer.line_content(line);
        if line_content.trim().is_empty() {
            number_stack.clear();
            continue;
        }

        let leading_ws = line_content.len() - line_content.trim_start_matches([' ', '\t']).len();
        while number_stack
            .last()
            .is_some_and(|(indent, _)| *indent > leading_ws)
        {
            number_stack.pop();
        }

        let trimmed = &line_content[leading_ws..];
        let prefix_len = markdown::ordered_list_prefix_len(trimmed);
        let is_list = decorations.get(line).is_some_and(|decoration| {
            matches!(
                decoration.block_type,
                BlockType::OrderedList | BlockType::TaskList(_)
            )
        });
        let current_number = if is_list && prefix_len >= 2 {
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            trimmed[..digits].parse::<u32>().ok()
        } else {
            None
        };

        let Some(current_number) = current_number else {
            if number_stack
                .last()
                .is_some_and(|(indent, _)| *indent == leading_ws)
            {
                number_stack.pop();
            }
            continue;
        };

        let expected_number = match number_stack.last_mut() {
            Some((indent, next_number)) if *indent == leading_ws => {
                let expected = *next_number;
                *next_number = next_number.saturating_add(1);
                expected
            }
            Some((indent, _)) if *indent < leading_ws => {
                number_stack.push((leading_ws, current_number.saturating_add(1)));
                current_number
            }
            _ => {
                number_stack.push((leading_ws, current_number.saturating_add(1)));
                current_number
            }
        };

        if current_number == expected_number {
            continue;
        }

        let number_text = &trimmed[..prefix_len - 2];
        let number_start = buffer.line_start(line) + leading_ws;
        let number_end = number_start + number_text.len();
        edits.push((number_start, number_end, expected_number.to_string()));
        changed_line_range = Some(match changed_line_range {
            Some((first, last)) => (first.min(line), last.max(line)),
            None => (line, line),
        });
    }

    for (number_start, number_end, new_number) in edits.into_iter().rev() {
        buffer.replace(number_start..number_end, &new_number);
    }
    changed_line_range
}

// ── Free functions ──────────────────────────────────────────────────

pub(crate) fn is_markdown_file(path: &Path) -> bool {
    moeka_fs::content::is_markdown_path(path)
}

pub(super) fn split_external_paths(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths
        .iter()
        .cloned()
        .partition(|path| is_markdown_file(path))
}

pub(crate) fn classify_file_kind_for_bytes(path: &Path, bytes: &[u8]) -> FileKind {
    use moeka_fs::content::{ContentKind, classify_content};
    match classify_content(path, bytes) {
        ContentKind::Pdf => return FileKind::Binary,
        ContentKind::Markdown => return FileKind::Markdown,
        ContentKind::Image => return FileKind::Image,
        ContentKind::Binary => return FileKind::Binary,
        ContentKind::Text => {}
    }

    FileKind::Text
}

pub(crate) fn file_kind_badge_text(path: &Path) -> Option<String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(file_kind_badge_text_for_name)
}

pub(crate) fn file_kind_has_indicator(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(file_kind_has_indicator_for_name)
}

pub(crate) fn file_kind_badge_text_for_name(name: &str) -> Option<String> {
    let ext = Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| !ext.is_empty())?;
    if matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdx") {
        None
    } else {
        Some(ext.to_ascii_uppercase())
    }
}

pub(crate) fn file_kind_has_indicator_for_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| !ext.is_empty())
}

pub(crate) fn split_file_name_for_display(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(index) if index > 0 && index + 1 < name.len() => {
            (&name[..index], Some(&name[index..]))
        }
        _ => (name, None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MarkdownNavigationTarget {
    ExternalUrl(String),
    CurrentAnchor(String),
    File {
        path: PathBuf,
        anchor: Option<String>,
    },
}

pub(super) fn split_markdown_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor)),
        None => (target, None),
    }
}

fn strip_heading_attribute_block(text: &str) -> (&str, Option<&str>) {
    let trimmed = text.trim_end();
    if !trimmed.ends_with('}') {
        return (trimmed, None);
    }

    let Some(open_brace) = trimmed.rfind('{') else {
        return (trimmed, None);
    };
    let attrs = &trimmed[open_brace + 1..trimmed.len() - 1];
    if !attrs.split_whitespace().any(|token| token.starts_with('#')) {
        return (trimmed, None);
    }

    (trimmed[..open_brace].trim_end(), Some(attrs))
}

fn slugify_heading_text(text: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = false;

    for ch in text.trim().chars() {
        let mut appended_alnum = false;
        for lower in ch.to_lowercase() {
            if lower.is_alphanumeric() {
                slug.push(lower);
                last_was_dash = false;
                appended_alnum = true;
            }
        }

        if appended_alnum {
            continue;
        }

        if (ch.is_whitespace() || ch == '-') && !slug.is_empty() && !last_was_dash {
            slug.push('-');
            last_was_dash = true;
        }
    }

    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

pub(super) fn heading_matches_anchor(raw_line: &str, anchor: &str) -> bool {
    let trimmed = raw_line.trim_start();
    if !trimmed.starts_with('#') {
        return false;
    }

    let heading_text = trimmed.trim_start_matches('#').trim_start();
    let (text_without_attrs, attrs) = strip_heading_attribute_block(heading_text);
    if let Some(attrs) = attrs
        && attrs
            .split_whitespace()
            .filter_map(|token| token.strip_prefix('#'))
            .any(|id| id == anchor)
    {
        return true;
    }

    slugify_heading_text(text_without_attrs) == anchor
}

// Worker/test helper. Render and hover paths must use lexical classification.
pub(super) fn resolve_markdown_target_path(
    sidebar_root: &Path,
    current_file_path: Option<&Path>,
    target: &str,
) -> Option<PathBuf> {
    let (path_part, _) = split_markdown_target(target);
    let path_part = path_part.trim();
    if path_part.is_empty() {
        return current_file_path.map(Path::to_path_buf);
    }

    if crate::platform::fs_task::check_deadline().is_err() {
        return None;
    }
    let index = attachments::WorkspaceLinkIndex::build(sidebar_root);
    if crate::platform::fs_task::check_deadline().is_err() {
        return None;
    }
    index.resolve(current_file_path, path_part)
}

/// Refresh only parsed rows after an incremental edit or lazy viewport parse.
/// The canonical decorations stay intact for subsequent parser boundary checks.
pub(super) fn source_markdown_presentation(
    mut previous: Vec<LineDecoration>,
    canonical: &[LineDecoration],
    transfer: Option<&PendingLineDisplayTransfer>,
    parsed_range: Range<usize>,
) -> Vec<LineDecoration> {
    let new_presentation = previous.is_empty();
    if !new_presentation && let Some(transfer) = transfer {
        let start = transfer.start_line.min(previous.len());
        let end = transfer
            .old_end_line_exclusive
            .min(previous.len())
            .max(start);
        previous.splice(
            start..end,
            std::iter::repeat_with(LineDecoration::default).take(
                transfer
                    .new_end_line_exclusive
                    .saturating_sub(transfer.start_line),
            ),
        );
    }
    previous.resize_with(canonical.len(), LineDecoration::default);
    previous.truncate(canonical.len());
    let range = if new_presentation {
        0..canonical.len()
    } else {
        parsed_range.start.min(canonical.len())..parsed_range.end.min(canonical.len())
    };
    for line in range {
        let mut decoration = canonical[line].clone();
        helpers::source_markdown_decoration(&mut decoration);
        previous[line] = decoration;
    }
    previous
}

pub(crate) fn parse_decorations_for_file_kind(
    text: &str,
    file_kind: &FileKind,
) -> Vec<LineDecoration> {
    match file_kind {
        FileKind::Markdown => markdown::parse_decorations(text),
        FileKind::Text | FileKind::Image | FileKind::Binary => plain_text_decorations(text),
    }
}

fn plain_text_decorations(text: &str) -> Vec<LineDecoration> {
    let line_count = text.lines().count().max(1);
    let line_count = if text.ends_with('\n') {
        line_count + 1
    } else {
        line_count
    };

    let decorations: Vec<LineDecoration> =
        (0..line_count).map(|_| LineDecoration::default()).collect();
    decorations
}

pub(super) fn editor_is_read_only(embedded_read_only: bool, reading_mode: bool) -> bool {
    embedded_read_only || reading_mode
}

pub(super) fn editor_can_start_content_edit(
    embedded_read_only: bool,
    supports_text_buffer: bool,
) -> bool {
    !embedded_read_only && supports_text_buffer
}

pub(super) fn markdown_syntax_expansion_allowed(
    embedded_read_only: bool,
    reading_mode: bool,
) -> bool {
    !embedded_read_only && !reading_mode
}

pub(super) fn edit_may_change_leading_indent(
    buffer: &Buffer,
    replaced_range: &Range<usize>,
    inserted_text: &str,
) -> bool {
    if inserted_text.contains('\n') {
        return true;
    }

    let start = replaced_range.start.min(buffer.len());
    let end = replaced_range.end.min(buffer.len());
    let (start_line, start_column) = buffer.offset_to_line_col(start);
    let (end_line, _) = buffer.offset_to_line_col(end);
    if start_line != end_line {
        return true;
    }

    let leading_bytes = buffer
        .line_content(start_line)
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    start_column < leading_bytes
        || (start_column == leading_bytes
            && inserted_text
                .as_bytes()
                .first()
                .is_some_and(|byte| matches!(byte, b' ' | b'\t')))
}

pub(crate) fn default_document_text(ui_language: UiLanguage) -> String {
    // The first window must not consult the process working directory, which
    // itself may be an unavailable remote mount.
    bundled_help_document(ui_language).to_string()
}

fn bundled_help_document(ui_language: UiLanguage) -> &'static str {
    match ui_language {
        UiLanguage::English => include_str!("../../docs/help-en.md"),
        UiLanguage::ChineseSimplified => include_str!("../../docs/help-zh-cn.md"),
        UiLanguage::ChineseTraditional => include_str!("../../docs/help-zh-tw.md"),
        UiLanguage::Japanese => include_str!("../../docs/help-ja.md"),
        UiLanguage::Korean => include_str!("../../docs/help-ko.md"),
        UiLanguage::French => include_str!("../../docs/help-fr.md"),
        UiLanguage::German => include_str!("../../docs/help-de.md"),
        UiLanguage::Spanish => include_str!("../../docs/help-es.md"),
        UiLanguage::Portuguese => include_str!("../../docs/help-pt.md"),
        UiLanguage::Russian => include_str!("../../docs/help-ru.md"),
        UiLanguage::Arabic => include_str!("../../docs/help-ar.md"),
        UiLanguage::Hindi => include_str!("../../docs/help-hi.md"),
    }
}

pub(super) fn builtin_welcome_tab(ui_language: UiLanguage) -> OpenTab {
    let initial_text = default_document_text(ui_language);
    let first_line_end = initial_text.find('\n').unwrap_or(initial_text.len());

    OpenTab {
        id: WELCOME_TAB_ID.to_string(),
        title: crate::i18n::translate(ui_language, TextKey::WelcomeTitle).to_string(),
        heading_title_cache: Default::default(),
        kind: TabKind::Editor,
        path: None,
        file_kind: Some(FileKind::Markdown),
        editor_left_aligned: false,
        reading_mode: false,
        source_mode: false,
        source_word_wrap: true,
        snapshot: EditorSnapshot {
            text: initial_text,
            cursor_offset: first_line_end,
            cursor_anchor: first_line_end,
            scroll_offset: 0.0,
            extra_cursors: Vec::new(),
        },
        image_view: ImageViewState::default(),
        is_preview: false,
        is_dirty: false,
        is_deleted: false,
        is_pinned: false,
        recovery: config_store::TabRecoveryState::default(),
        history: history_store::TabHistory::new(
            Some(history_store::default_source_identity(WELCOME_TAB_ID, None)),
            Some(history_store::default_journal_path(WELCOME_TAB_ID, None)),
        ),
    }
}

pub(crate) fn task_prefix_len(trimmed: &str) -> usize {
    let core_len = task_core_syntax_len(trimmed);
    if core_len > 0
        && trimmed
            .as_bytes()
            .get(core_len)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        core_len + 1
    } else {
        0
    }
}

pub(crate) fn task_core_syntax_len(trimmed: &str) -> usize {
    let marker_len = markdown::unordered_list_prefix_len(trimmed)
        .max(markdown::ordered_list_prefix_len(trimmed));
    if marker_len == 0
        || !trimmed
            .as_bytes()
            .get(marker_len - 1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
    {
        return 0;
    }
    let checkbox = trimmed.as_bytes().get(marker_len..marker_len + 3);
    match checkbox {
        Some([b'[', b' ' | b'x' | b'X', b']']) => marker_len + 3,
        _ => 0,
    }
}

pub(crate) fn task_list_continuation(trimmed: &str) -> Option<(String, Option<u32>)> {
    if task_prefix_len(trimmed) == 0 {
        return None;
    }
    let ordered_len = markdown::ordered_list_prefix_len(trimmed);
    if ordered_len > 0 {
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let number = trimmed[..digits].parse::<u32>().ok()?;
        let next = number.saturating_add(1).min(999_999_999);
        Some((
            format!("{next}{}[ ] ", &trimmed[digits..ordered_len]),
            Some(number),
        ))
    } else {
        let marker_len = markdown::unordered_list_prefix_len(trimmed);
        Some((format!("{}[ ] ", &trimmed[..marker_len]), None))
    }
}

pub(super) fn task_checkbox_edit(line: &str) -> Option<(Range<usize>, &'static str)> {
    let leading = helpers::list_marker_indent(line);
    let core_len = task_core_syntax_len(&line[leading..]);
    if core_len == 0
        || line
            .as_bytes()
            .get(leading + core_len)
            .is_some_and(|byte| !matches!(byte, b' ' | b'\t' | b'\r'))
    {
        return None;
    }
    let index = leading + core_len - 2;
    let replacement = match line.as_bytes()[index] {
        b' ' => "x",
        b'x' | b'X' => " ",
        _ => return None,
    };
    Some((index..index + 1, replacement))
}

pub(super) fn normalize_pasted_newlines(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\r') {
        return std::borrow::Cow::Borrowed(text);
    }

    let mut normalized = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            normalized.push('\n');
        } else {
            normalized.push(character);
        }
    }
    std::borrow::Cow::Owned(normalized)
}

pub(super) fn markdown_table_from_tsv(text: &str) -> Option<String> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let rows = text
        .split('\n')
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let column_count = rows.first()?.len();
    if rows.len() < 2 || column_count < 2 || rows.iter().any(|row| row.len() != column_count) {
        return None;
    }

    let row = |cells: &[&str]| {
        format!(
            "| {} |",
            cells
                .iter()
                .map(|cell| escape_markdown_table_cell(cell))
                .collect::<Vec<_>>()
                .join(" | ")
        )
    };

    let mut output = Vec::with_capacity(rows.len() + 1);
    output.push(row(&rows[0]));
    output.push(format!("| {} |", vec!["---"; column_count].join(" | ")));
    output.extend(rows[1..].iter().map(|cells| row(cells)));
    Some(output.join("\n"))
}

#[cfg(test)]
pub(super) fn markdown_table_cell_from_paste(text: &str) -> String {
    text.split('\n')
        .map(escape_markdown_table_cell)
        .collect::<Vec<_>>()
        .join("<br>")
}

pub(super) fn escape_markdown_table_cell(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for (index, character) in text.char_indices() {
        if character == '|' && !crate::markdown::is_escaped_at(text, index) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}
