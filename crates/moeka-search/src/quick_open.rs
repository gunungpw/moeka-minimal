//! Quick-open file collection and fuzzy scoring (direct and
//! pinyin-aware) extracted from the editor; the picker UI and
//! match highlighting stay there.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use moeka_fs::search::should_skip_path;
use moeka_platform::fs_task;
use pinyin::ToPinyin;
#[derive(Clone)]
pub struct QuickOpenResult {
    pub path: PathBuf,
    pub score: i64,
    pub file_name_match_indices: Vec<usize>,
    pub path_match_indices: Vec<usize>,
}

#[derive(Clone)]
pub struct WorkspaceFileCandidate {
    pub path: PathBuf,
    pub relative_path: String,
    pub file_name: String,
}

fn collect_quick_open_results(root: &Path, query: &str) -> Vec<QuickOpenResult> {
    let mut paths = Vec::new();
    let _ = collect_openable_files(root, &mut paths);
    collect_quick_open_results_from_paths(root, query, &paths)
}

pub fn collect_quick_open_results_from_paths(
    root: &Path,
    query: &str,
    paths: &[PathBuf],
) -> Vec<QuickOpenResult> {
    let mut results = Vec::new();
    for path in paths.iter().cloned() {
        if fs_task::check_deadline().is_err() {
            break;
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let relative_path = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .display()
            .to_string();

        let file_match = fuzzy_match(&file_name, query);
        let path_match = fuzzy_match(&relative_path, query);
        if query.is_empty() {
            results.push(QuickOpenResult {
                path,
                score: 0,
                file_name_match_indices: Vec::new(),
                path_match_indices: Vec::new(),
            });
            continue;
        }

        let (file_score, file_matches) = file_match.unwrap_or((0, Vec::new()));
        let (path_score, path_matches) = path_match.unwrap_or((0, Vec::new()));
        if file_score == 0 && path_score == 0 {
            continue;
        }

        results.push(QuickOpenResult {
            path,
            score: file_score * 100 + path_score,
            file_name_match_indices: file_matches,
            path_match_indices: path_matches,
        });
    }

    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| {
                a.path
                    .components()
                    .count()
                    .cmp(&b.path.components().count())
            })
            .then_with(|| a.path.cmp(&b.path))
    });
    results
}

pub fn collect_wiki_link_recent_files(root: &Path, limit: usize) -> Vec<WorkspaceFileCandidate> {
    let mut ranked = Vec::new();
    collect_recent_openable_files(root, root, limit.max(1), &mut ranked);
    ranked.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.relative_path.cmp(&right.1.relative_path))
    });
    ranked
        .into_iter()
        .map(|(_, candidate)| candidate)
        .filter(|candidate| moeka_fs::content::is_markdown_path(&candidate.path))
        .take(limit)
        .collect()
}

pub fn collect_wiki_link_search_results(
    root: &Path,
    query: &str,
    limit: usize,
) -> Vec<QuickOpenResult> {
    let mut results = collect_quick_open_results(root, query);
    results.retain(|result| moeka_fs::content::is_markdown_path(&result.path));
    results.truncate(limit);
    results
}

fn collect_recent_openable_files(
    root: &Path,
    dir: &Path,
    limit: usize,
    ranked: &mut Vec<(SystemTime, WorkspaceFileCandidate)>,
) {
    let Ok(entries) = moeka_fs::local::native::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        if fs_task::check_deadline().is_err() {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let is_dir = kind.is_dir();
        if kind.is_symlink() || should_skip_path(&path, is_dir) {
            continue;
        }
        if is_dir {
            collect_recent_openable_files(root, &path, limit, ranked);
            continue;
        }
        if !moeka_fs::content::is_markdown_path(&path) {
            continue;
        }

        let fallback = SystemTime::UNIX_EPOCH;
        let created = entry
            .metadata()
            .and_then(|meta| meta.created().or_else(|_| meta.modified()))
            .unwrap_or(fallback);
        let relative_path = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .to_string_lossy()
            .replace('\\', "/");
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| relative_path.clone());
        ranked.push((
            created,
            WorkspaceFileCandidate {
                path,
                relative_path,
                file_name,
            },
        ));
        ranked.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.relative_path.cmp(&right.1.relative_path))
        });
        if ranked.len() > limit {
            ranked.truncate(limit);
        }
    }
}

pub fn collect_openable_files(dir: &Path, results: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        fs_task::check_deadline()?;
        let contextual = |error: std::io::Error| {
            std::io::Error::new(
                error.kind(),
                moeka_i18n::runtime::rt!(ReadDirectory, dir.display(), error),
            )
        };
        for entry in moeka_fs::local::native::read_dir(&dir).map_err(contextual)? {
            fs_task::check_deadline()?;
            let entry = entry.map_err(contextual)?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| {
                std::io::Error::new(
                    error.kind(),
                    moeka_i18n::runtime::rt!(InspectPath, path.display(), error),
                )
            })?;
            // Do not follow directory aliases into cycles or unrelated mounts.
            if kind.is_symlink() || should_skip_path(&path, kind.is_dir()) {
                continue;
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                results.push(path);
            }
        }
    }
    Ok(())
}

pub fn fuzzy_match(text: &str, query: &str) -> Option<(i64, Vec<usize>)> {
    let direct_match = fuzzy_match_direct(text, query);
    let pinyin_match = fuzzy_match_via_pinyin(text, query);

    match (direct_match, pinyin_match) {
        (Some(direct), Some(pinyin)) => {
            if direct.0 >= pinyin.0 {
                Some(direct)
            } else {
                Some(pinyin)
            }
        }
        (Some(direct), None) => Some(direct),
        (None, Some(pinyin)) => Some(pinyin),
        (None, None) => None,
    }
}

fn fuzzy_match_direct(text: &str, query: &str) -> Option<(i64, Vec<usize>)> {
    if query.is_empty() {
        return Some((0, Vec::new()));
    }

    let text_chars: Vec<char> = text.chars().collect();
    let query_chars: Vec<char> = query.chars().collect();
    let source_indices: Vec<usize> = (0..text_chars.len()).collect();
    fuzzy_match_chars(&text_chars, &query_chars, &text_chars, &source_indices)
}

fn fuzzy_match_via_pinyin(text: &str, query: &str) -> Option<(i64, Vec<usize>)> {
    if !should_try_pinyin_match(text, query) {
        return None;
    }

    let normalized_query: Vec<char> = query
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(lowercase_char)
        .collect();
    if normalized_query.is_empty() {
        return None;
    }

    let text_chars: Vec<char> = text.chars().collect();
    let (normalized_text, source_indices) = build_pinyin_index(&text_chars);
    let (score, matched_indices) = fuzzy_match_chars(
        &normalized_text,
        &normalized_query,
        &text_chars,
        &source_indices,
    )?;
    Some((score - 25, matched_indices))
}

fn should_try_pinyin_match(text: &str, query: &str) -> bool {
    !query.is_empty()
        && query.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '/' | '\\' | '-' | '_' | '.' | ' ')
        })
        && text.chars().any(is_cjk_character)
}

fn build_pinyin_index(text_chars: &[char]) -> (Vec<char>, Vec<usize>) {
    let mut normalized_text = Vec::new();
    let mut source_indices = Vec::new();

    for (source_index, ch) in text_chars.iter().copied().enumerate() {
        if let Some(pinyin) = ch.to_pinyin() {
            for normalized in pinyin.plain().chars().map(lowercase_char) {
                normalized_text.push(normalized);
                source_indices.push(source_index);
            }
            continue;
        }

        normalized_text.push(lowercase_char(ch));
        source_indices.push(source_index);
    }

    (normalized_text, source_indices)
}

fn fuzzy_match_chars(
    text_chars: &[char],
    query_chars: &[char],
    original_chars: &[char],
    source_indices: &[usize],
) -> Option<(i64, Vec<usize>)> {
    if query_chars.is_empty() {
        return Some((0, Vec::new()));
    }

    let mut query_index = 0usize;
    let mut matched_indices = Vec::new();
    let mut score = 0i64;
    let mut last_match: Option<usize> = None;

    for (index, ch) in text_chars.iter().enumerate() {
        if query_index >= query_chars.len() {
            break;
        }
        if chars_equal(*ch, query_chars[query_index]) {
            let source_index = source_indices.get(index).copied().unwrap_or(index);
            if matched_indices.last().copied() != Some(source_index) {
                matched_indices.push(source_index);
            }
            score += 10;
            if source_index == 0 {
                score += 30;
            }
            if matches!(last_match, Some(prev) if index == prev + 1) {
                score += 20;
            }
            if source_index > 0 {
                let prev = original_chars[source_index - 1];
                if is_match_boundary(prev) {
                    score += 15;
                }
            }
            last_match = Some(index);
            query_index += 1;
        }
    }

    if query_index == query_chars.len() {
        score += (200i64 - text_chars.len() as i64).max(0);
        Some((score, matched_indices))
    } else {
        None
    }
}

fn chars_equal(left: char, right: char) -> bool {
    if left.is_ascii() && right.is_ascii() {
        left.eq_ignore_ascii_case(&right)
    } else {
        left == right
    }
}

fn lowercase_char(ch: char) -> char {
    if ch.is_ascii() {
        ch.to_ascii_lowercase()
    } else {
        ch
    }
}

fn is_match_boundary(ch: char) -> bool {
    matches!(ch, '/' | '\\' | '-' | '_' | ' ' | '.')
}

fn is_cjk_character(ch: char) -> bool {
    let code = ch as u32;
    (0x3400..=0x4DBF).contains(&code)
        || (0x4E00..=0x9FFF).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
        || (0x20000..=0x2FA1F).contains(&code)
}

#[cfg(test)]
mod filesystem_tests {
    use super::*;

    #[test]
    fn missing_directory_is_an_error_not_a_cached_empty_index() {
        let directory = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        let error =
            collect_openable_files(&directory.path().join("missing"), &mut paths).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn directory_cycles_are_not_followed() {
        let directory = tempfile::tempdir().unwrap();
        moeka_fs::local::native::write(directory.path().join("note.md"), "text").unwrap();
        std::os::unix::fs::symlink(directory.path(), directory.path().join("cycle")).unwrap();
        let mut paths = Vec::new();
        collect_openable_files(directory.path(), &mut paths).unwrap();
        assert_eq!(paths, vec![directory.path().join("note.md")]);
    }
}
