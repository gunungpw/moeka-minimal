//! Daily notes: open (or create) today's note from a workspace template.

use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Local};
use gpui::{Context, Window};

use super::*;
use crate::i18n::MessageKey;
use crate::platform::fs_task;

const DAILY_NOTES_FOLDER: &str = "00-NOTES";
const TEMPLATE_FOLDER: &str = "10-TEMPLATES";
const PREFERRED_TEMPLATE: &str = "tp-daily-todolist.md";
const DEFAULT_TEMPLATE: &str = "# {{date:dddd, YYYY-MM-DD}}\n\n## Tasks\n- [ ] \n";

impl EditorView {
    pub(crate) fn on_open_daily_note(
        &mut self,
        _: &OpenDailyNote,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_today_daily_note(cx);
    }

    fn open_today_daily_note(&mut self, cx: &mut Context<Self>) {
        if self.remote_workspace_active {
            self.notify_error(self.message(MessageKey::DailyNoteFailed), cx);
            return;
        }
        let root = if self.sidebar_root.as_os_str().is_empty() {
            self.workspaces.first().cloned().unwrap_or_default()
        } else {
            self.sidebar_root.clone()
        };
        if root.as_os_str().is_empty() {
            self.notify_error(self.message(MessageKey::DailyNoteFailed), cx);
            return;
        }

        let folder = self.app_settings.daily_notes_folder.trim().to_string();
        let template = self.app_settings.daily_notes_template.trim().to_string();
        let date_format = self.app_settings.daily_notes_date_format.clone();
        cx.spawn(async move |this, cx| {
            let created = fs_task::run("Create daily note", root.clone(), move || {
                create_daily_note(&root, &folder, &template, &date_format)
            })
            .await;
            this.update(cx, |editor, cx| match created {
                Ok(path) => editor.open_path_in_permanent_tab(path, true, cx),
                Err(error) => {
                    let message = editor.message(MessageKey::DailyNoteFailed).to_string();
                    editor.notify_error(format!("{message}: {error}"), cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

fn create_daily_note(
    root: &Path,
    folder_setting: &str,
    template_setting: &str,
    date_format: &str,
) -> io::Result<PathBuf> {
    create_daily_note_at(
        root,
        folder_setting,
        template_setting,
        date_format,
        &Local::now(),
    )
}

fn create_daily_note_at(
    root: &Path,
    folder_setting: &str,
    template_setting: &str,
    date_format: &str,
    now: &DateTime<Local>,
) -> io::Result<PathBuf> {
    let stem = daily_note_stem(now, date_format);
    let folder = daily_notes_folder(root, folder_setting)?;
    moeka_fs::local::native::create_dir_all(&folder)?;
    let path = folder.join(format!("{stem}.md"));
    let template = daily_notes_template(root, template_setting)?;
    let content = expand_daily_template(&template, now, &stem);

    match moeka_fs::local::native::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            file.write_all(content.as_bytes())?;
            file.flush()?;
            Ok(path)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(path),
        Err(error) => Err(error),
    }
}

fn daily_notes_folder(root: &Path, setting: &str) -> io::Result<PathBuf> {
    let setting = setting.trim();
    if setting.is_empty() {
        let candidate = root.join(DAILY_NOTES_FOLDER);
        if moeka_fs::local::native::metadata(&candidate).is_ok_and(|metadata| metadata.is_dir()) {
            return Ok(candidate);
        }
        return Ok(root.to_path_buf());
    }
    Ok(root.join(relative_workspace_path(setting)?))
}

fn daily_notes_template(root: &Path, setting: &str) -> io::Result<String> {
    let setting = setting.trim();
    if !setting.is_empty() {
        let configured = Path::new(setting);
        let path = if configured.is_absolute() {
            configured.to_path_buf()
        } else {
            root.join(relative_workspace_path(setting)?)
        };
        return moeka_fs::local::native::read_to_string(&path);
    }
    match find_daily_template(root) {
        Some(path) => moeka_fs::local::native::read_to_string(path),
        None => Ok(DEFAULT_TEMPLATE.to_string()),
    }
}

fn find_daily_template(root: &Path) -> Option<PathBuf> {
    for folder in [TEMPLATE_FOLDER, "Templates"] {
        let directory = root.join(folder);
        let preferred = directory.join(PREFERRED_TEMPLATE);
        if moeka_fs::local::native::metadata(&preferred).is_ok_and(|metadata| metadata.is_file()) {
            return Some(preferred);
        }
        let Ok(entries) = moeka_fs::local::native::read_dir(&directory) else {
            continue;
        };
        let mut templates = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            })
            .collect::<Vec<_>>();
        templates.sort();
        if let Some(template) = templates.into_iter().next() {
            return Some(template);
        }
    }
    None
}

fn relative_workspace_path(value: &str) -> io::Result<PathBuf> {
    let path = Path::new(value.trim());
    if path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "daily-note paths must be relative to the workspace",
        ));
    }
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "daily-note paths cannot leave the workspace",
                ));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "daily-note path is empty",
        ));
    }
    Ok(relative)
}

fn daily_note_stem(now: &DateTime<Local>, date_format: &str) -> String {
    let stem = format_with_moment_tokens(now, date_format, "%Y-%m-%d");
    let invalid = stem.is_empty()
        || stem.chars().any(|character| {
            character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
        });
    if invalid {
        now.format("%Y-%m-%d").to_string()
    } else {
        stem
    }
}

fn expand_daily_template(template: &str, now: &DateTime<Local>, title: &str) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        result.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            result.push_str(&rest[start..]);
            return result;
        };
        let key = after[..end].trim();
        let value = if key == "title" {
            title.to_string()
        } else if key == "date" {
            now.format("%Y-%m-%d").to_string()
        } else if key == "time" {
            now.format("%H:%M").to_string()
        } else if let Some(format) = key.strip_prefix("date:") {
            format_with_moment_tokens(now, format.trim(), "%Y-%m-%d")
        } else if let Some(format) = key.strip_prefix("time:") {
            format_with_moment_tokens(now, format.trim(), "%H:%M")
        } else {
            rest[start..start + 2 + end + 2].to_string()
        };
        result.push_str(&value);
        rest = &after[end + 2..];
    }
    result.push_str(rest);
    result
}

/// Daily-note templates usually use Moment/Obsidian tokens (`dddd`, `YYYY`).
/// Plain chrono formats (containing `%`) are accepted unchanged.
fn format_with_moment_tokens(now: &DateTime<Local>, format: &str, fallback: &str) -> String {
    use chrono::format::{Item, StrftimeItems};

    let format = format.trim();
    if format.is_empty() {
        return now.format(fallback).to_string();
    }
    let chrono_format = if format.contains('%') {
        format.to_string()
    } else {
        moment_to_chrono_format(format)
    };
    if StrftimeItems::new(&chrono_format).any(|item| matches!(item, Item::Error)) {
        return now.format(fallback).to_string();
    }
    now.format_with_items(StrftimeItems::new(&chrono_format))
        .to_string()
}

fn moment_to_chrono_format(format: &str) -> String {
    const TOKENS: &[(&str, &str)] = &[
        ("YYYY", "%Y"),
        ("MMMM", "%B"),
        ("dddd", "%A"),
        ("DDDD", "%j"),
        ("MMM", "%b"),
        ("ddd", "%a"),
        ("YY", "%y"),
        ("MM", "%m"),
        ("DD", "%d"),
        ("HH", "%H"),
        ("hh", "%I"),
        ("mm", "%M"),
        ("ss", "%S"),
        ("ZZ", "%z"),
        ("dd", "%a"),
        ("M", "%-m"),
        ("D", "%-d"),
        ("H", "%-H"),
        ("h", "%-I"),
        ("m", "%-M"),
        ("s", "%-S"),
        ("A", "%p"),
        ("a", "%P"),
        ("Z", "%:z"),
        ("X", "%s"),
    ];

    let mut output = String::with_capacity(format.len());
    let mut rest = format;
    'outer: while !rest.is_empty() {
        if let Some(literal) = rest.strip_prefix('[')
            && let Some(end) = literal.find(']')
        {
            output.push_str(&literal[..end]);
            rest = &literal[end + 1..];
            continue;
        }
        for (token, replacement) in TOKENS {
            if let Some(after) = rest.strip_prefix(token) {
                output.push_str(replacement);
                rest = after;
                continue 'outer;
            }
        }
        let character = rest.chars().next().expect("non-empty format");
        output.push(character);
        rest = &rest[character.len_utf8()..];
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::fs;

    fn fixed_now() -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 1, 8, 38, 0)
            .single()
            .expect("valid local time")
    }

    #[test]
    fn expands_obsidian_and_chrono_placeholders() {
        assert_eq!(
            expand_daily_template(
                "# {{date:dddd, YYYY-MM-DD HH:mm}}\n{{title}} {{date}} {{time}}",
                &fixed_now(),
                "2026-12-01",
            ),
            "# Tuesday, 2026-12-01 08:38\n2026-12-01 2026-12-01 08:38"
        );
        assert_eq!(
            format_with_moment_tokens(&fixed_now(), "%Y/%m/%d", "%Y-%m-%d"),
            "2026/12/01"
        );
    }

    #[test]
    fn workspace_relative_paths_reject_escapes() {
        assert!(relative_workspace_path("../outside.md").is_err());
        assert!(relative_workspace_path("C:\\outside.md").is_err());
        assert_eq!(
            relative_workspace_path("10-TEMPLATES/tp-daily-todolist.md").unwrap(),
            Path::new("10-TEMPLATES").join("tp-daily-todolist.md")
        );
    }

    #[test]
    fn creates_today_note_from_detected_template_without_overwriting() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::create_dir_all(root.join("10-TEMPLATES")).unwrap();
        fs::create_dir_all(root.join("00-NOTES")).unwrap();
        fs::write(
            root.join("10-TEMPLATES/tp-daily-todolist.md"),
            "# {{date:dddd, YYYY-MM-DD HH:mm}}\n\n# WORK\n- [ ] task\n",
        )
        .unwrap();

        let now = fixed_now();
        let path = create_daily_note_at(root, "", "", "%Y-%m-%d", &now).unwrap();
        assert_eq!(path, root.join("00-NOTES").join("2026-12-01.md"));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Tuesday, 2026-12-01 08:38\n\n# WORK\n- [ ] task\n"
        );

        fs::write(&path, "edited").unwrap();
        let again = create_daily_note_at(root, "", "", "%Y-%m-%d", &now).unwrap();
        assert_eq!(again, path);
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited");
    }
}
