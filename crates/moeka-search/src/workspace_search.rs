//! Batched workspace scan engine: path filtering, per-file
//! windowed matching with resume budgets, and result sorting.

use std::path::PathBuf;
use std::time::SystemTime;

use moeka_fs::content::{ContentKind, classify_content};
use moeka_fs::search::{find_search_matches, should_skip_path};
use moeka_platform::fs_task::check_deadline;
use moeka_session::app_settings::SidebarSortMode;
#[derive(Clone)]
pub struct WorkspaceSearchMatch {
    pub line_number: usize,
    pub line_text: String,
    pub match_start: usize,
    pub match_end: usize,
    pub byte_offset: usize,
    pub byte_end: usize,
}

#[derive(Clone, Copy)]
pub struct WorkspaceSearchResume {
    pub next_line: usize,
    pub next_byte_offset: usize,
}

#[derive(Clone)]
pub struct WorkspaceSearchResult {
    pub path: PathBuf,
    pub matches: Vec<WorkspaceSearchMatch>,
    /// Set when the file was longer than the per-file scan budget.
    pub resume: Option<WorkspaceSearchResume>,
}

fn search_dates() -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, SystemTime>> {
    static DATES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<PathBuf, SystemTime>>,
    > = std::sync::OnceLock::new();
    DATES.get_or_init(Default::default)
}

fn remember_search_date(path: &std::path::Path, metadata: &moeka_fs::local::native::Metadata) {
    let date = metadata
        .created()
        .or_else(|_| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut dates = search_dates()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if dates.len() >= 50_000 {
        dates.clear();
    }
    dates.insert(path.to_path_buf(), date);
}

pub fn take_pending_workspace_search_navigation(
    pending: &mut Option<(usize, PathBuf, WorkspaceSearchMatch)>,
    open_epoch: usize,
    active_path: Option<&std::path::Path>,
) -> Option<(PathBuf, WorkspaceSearchMatch)> {
    let is_current_target = pending.as_ref().is_some_and(|(epoch, path, _)| {
        *epoch == open_epoch && active_path == Some(path.as_path())
    });
    is_current_target
        .then(|| pending.take())
        .flatten()
        .map(|(_, path, search_match)| (path, search_match))
}

pub fn sort_search_results(results: &mut [WorkspaceSearchResult], mode: SidebarSortMode) {
    // Snapshot observations once: sorting never performs filesystem I/O or
    // observes changing timestamps while another worker loads dates.
    let dates = if matches!(
        mode,
        SidebarSortMode::CreatedAsc | SidebarSortMode::CreatedDesc
    ) {
        let cached = search_dates()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        results
            .iter()
            .filter_map(|result| {
                cached
                    .get(&result.path)
                    .map(|date| (result.path.clone(), *date))
            })
            .collect::<std::collections::HashMap<_, _>>()
    } else {
        Default::default()
    };
    results.sort_by(|left, right| {
        let order = if dates.is_empty() {
            std::cmp::Ordering::Equal
        } else {
            let order = dates.get(&left.path).cmp(&dates.get(&right.path));
            if mode == SidebarSortMode::CreatedDesc {
                order.reverse()
            } else {
                order
            }
        };
        order.then_with(|| compare_workspace_search_paths(mode, &left.path, &right.path))
    });
}

/// Include/exclude regexes matched against `/`-separated paths relative to
/// the workspace root. Exclusion prunes whole directories; inclusion only
/// decides which files are read.
#[derive(Clone, Default)]
pub struct SearchPathFilter {
    compiled: moeka_fs::search::CompiledSearchPathFilters,
}

impl SearchPathFilter {
    pub fn new(include: &str, exclude: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            compiled: moeka_fs::search::SearchPathFilters {
                include: include.to_string(),
                exclude: exclude.to_string(),
            }
            .compile()?,
        })
    }

    fn relative_path(root: &std::path::Path, path: &std::path::Path) -> Option<String> {
        let relative = path.strip_prefix(root).ok()?;
        let text = moeka_fs::search::relative_path_text(relative);
        (!text.is_empty()).then_some(text)
    }

    fn excludes_dir(&self, root: &std::path::Path, dir: &std::path::Path) -> bool {
        Self::relative_path(root, dir).is_some_and(|relative| self.compiled.is_excluded(&relative))
    }

    /// Index candidates arrive as bare file paths, so every ancestor is
    /// checked here too to honour directory exclusions a walk would prune.
    fn allows_file(&self, root: &std::path::Path, file: &std::path::Path) -> bool {
        let Some(relative) = Self::relative_path(root, file) else {
            return true;
        };
        self.allows_relative(&relative)
    }

    pub fn allows_relative(&self, relative: &str) -> bool {
        self.compiled.accepts_file(relative)
    }
}

pub fn compare_workspace_search_paths(
    sort_mode: SidebarSortMode,
    left: &std::path::Path,
    right: &std::path::Path,
) -> std::cmp::Ordering {
    let file_name = |path: &std::path::Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    match sort_mode {
        SidebarSortMode::NameAsc => file_name(left).cmp(&file_name(right)),
        SidebarSortMode::NameDesc => file_name(right).cmp(&file_name(left)),
        SidebarSortMode::Type => left
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(
                &right
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
            )
            .then_with(|| file_name(left).cmp(&file_name(right))),
        // Timestamp ordering comes from sort_search_results' cached worker
        // observations, with a deterministic fallback for missing dates.
        SidebarSortMode::CreatedDesc | SidebarSortMode::CreatedAsc => file_name(left)
            .cmp(&file_name(right))
            .then_with(|| left.cmp(right)),
    }
}

pub fn previous_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

pub fn next_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

pub fn byte_index_before(text: &str, end: usize, max_chars: usize) -> usize {
    text[..end]
        .char_indices()
        .rev()
        .nth(max_chars.saturating_sub(1))
        .map_or(0, |(idx, _)| idx)
}

pub fn byte_index_after(text: &str, start: usize, max_chars: usize) -> usize {
    if max_chars == 0 {
        return start;
    }
    text[start..]
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(idx, _)| start + idx)
}

pub struct WorkspaceSearchBatch {
    pub results: Vec<WorkspaceSearchResult>,
    pub pending_paths: Vec<std::path::PathBuf>,
}

/// Per-pass line budget for a single file; the rest is searched on demand so a
/// huge file cannot stall the whole workspace scan.
pub const WORKSPACE_SEARCH_FILE_LINE_LIMIT: usize = 10_000;

/// Byte offset just past the `limit`-th newline at or after `start`, or `None`
/// when the remaining text is within budget.
fn line_budget_end(content: &str, start: usize, limit: usize) -> Option<usize> {
    let mut seen = 0usize;
    for (index, byte) in content.as_bytes().iter().enumerate().skip(start) {
        if *byte == b'\n' {
            seen += 1;
            if seen == limit {
                let end = index + 1;
                return (end < content.len()).then_some(end);
            }
        }
    }
    None
}

/// Searches at most `WORKSPACE_SEARCH_FILE_LINE_LIMIT` lines starting at
/// `start_offset`, reporting where a follow-up pass should resume.
pub fn search_file_window(
    content: &str,
    start_offset: usize,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
) -> (Vec<WorkspaceSearchMatch>, Option<WorkspaceSearchResume>) {
    let budget_end = line_budget_end(content, start_offset, WORKSPACE_SEARCH_FILE_LINE_LIMIT);
    let window_end = budget_end.unwrap_or(content.len());
    let window = &content[start_offset..window_end];
    let mut matches = Vec::new();

    for range in find_search_matches(window, query, case_sensitive, whole_word, use_regex) {
        let byte_offset = start_offset + range.start;
        let byte_end = start_offset + range.end;
        let line_start = content[..byte_offset]
            .rfind('\n')
            .map(|position| position + 1)
            .unwrap_or(0);
        let line_end = content[byte_offset..]
            .find('\n')
            .map(|position| byte_offset + position)
            .unwrap_or(content.len());
        let match_start_in_line = byte_offset - line_start;
        matches.push(WorkspaceSearchMatch {
            line_number: content[..byte_offset].matches('\n').count() + 1,
            line_text: content[line_start..line_end].to_string(),
            match_start: match_start_in_line,
            match_end: match_start_in_line + (byte_end - byte_offset),
            byte_offset,
            byte_end,
        });
    }

    let resume = budget_end.map(|offset| WorkspaceSearchResume {
        next_line: content[..offset].matches('\n').count() + 1,
        next_byte_offset: offset,
    });
    (matches, resume)
}

pub fn search_directory_batch(
    workspace_root: &std::path::Path,
    mut pending_paths: Vec<std::path::PathBuf>,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
    path_filter: &SearchPathFilter,
    row_budget: usize,
) -> std::io::Result<WorkspaceSearchBatch> {
    let mut results = Vec::new();
    let mut loaded_rows = 0usize;
    let mut scanned_paths = 0usize;
    while let Some(path) = pending_paths.pop() {
        check_deadline()?;
        if scanned_paths >= 128 {
            pending_paths.push(path);
            break;
        }
        scanned_paths += 1;
        let observed = if path == workspace_root {
            moeka_fs::local::native::metadata(&path)
        } else {
            moeka_fs::local::native::symlink_metadata(&path)
        };
        let metadata = match observed {
            Ok(metadata) => metadata,
            Err(error)
                if path != workspace_root && error.kind() == std::io::ErrorKind::NotFound =>
            {
                continue;
            }
            Err(error) => {
                return Err(std::io::Error::new(
                    error.kind(),
                    format!("Inspect {}: {error}", path.display()),
                ));
            }
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        let is_dir = metadata.is_dir();
        if path != workspace_root
            && (should_skip_path(&path, is_dir)
                || if is_dir {
                    path_filter.excludes_dir(workspace_root, &path)
                } else {
                    !path_filter.allows_file(workspace_root, &path)
                })
        {
            continue;
        }
        if is_dir {
            let mut children = Vec::new();
            let entries = moeka_fs::local::native::read_dir(&path).map_err(|error| {
                std::io::Error::new(error.kind(), format!("List {}: {error}", path.display()))
            })?;
            for entry in entries {
                check_deadline()?;
                children.push(
                    entry
                        .map_err(|error| {
                            std::io::Error::new(
                                error.kind(),
                                format!("List {}: {error}", path.display()),
                            )
                        })?
                        .path(),
                );
            }
            children.sort();
            pending_paths.extend(children.into_iter().rev());
        } else if metadata.is_file() {
            remember_search_date(&path, &metadata);
            let bytes = match moeka_fs::local::native::read(&path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(std::io::Error::new(
                        error.kind(),
                        format!("Read {}: {error}", path.display()),
                    ));
                }
            };
            // Mirrors FileKind::supports_text_search in the editor.
            if matches!(
                classify_content(&path, &bytes),
                ContentKind::Markdown | ContentKind::Text
            ) {
                let content = String::from_utf8_lossy(&bytes).into_owned();
                let (matches, resume) =
                    search_file_window(&content, 0, query, case_sensitive, whole_word, use_regex);
                if matches.is_empty() && resume.is_none() {
                    continue;
                }

                loaded_rows += 1 + matches.len().min(50) + usize::from(resume.is_some());
                results.push(WorkspaceSearchResult {
                    path,
                    matches,
                    resume,
                });
                if loaded_rows >= row_budget {
                    break;
                }
            }
        }
        // A no-match query must yield too, not just a query with many rows.
        if scanned_paths >= 128 {
            break;
        }
    }
    check_deadline()?;
    Ok(WorkspaceSearchBatch {
        results,
        pending_paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;
    use std::path::Path;

    fn sample_match() -> WorkspaceSearchMatch {
        WorkspaceSearchMatch {
            line_number: 1,
            line_text: "x".to_string(),
            match_start: 0,
            match_end: 1,
            byte_offset: 0,
            byte_end: 1,
        }
    }

    #[test]
    fn char_boundary_helpers_clamp_and_snap() {
        let text = "aäb"; // ä occupies bytes 1..3, len 4
        assert_eq!(previous_char_boundary(text, 2), 1);
        assert_eq!(previous_char_boundary(text, 3), 3);
        assert_eq!(previous_char_boundary(text, 0), 0);
        assert_eq!(previous_char_boundary(text, 99), 4);
        assert_eq!(next_char_boundary(text, 2), 3);
        assert_eq!(next_char_boundary(text, 0), 0);
        assert_eq!(next_char_boundary(text, 4), 4);
        assert_eq!(next_char_boundary(text, 99), 4);
        assert_eq!(previous_char_boundary("", 5), 0);
        assert_eq!(next_char_boundary("", 0), 0);
    }

    #[test]
    fn byte_index_before_after_by_char_count() {
        let text = "aäbc"; // char byte indices 0, 1, 3, 4
        assert_eq!(byte_index_before(text, 4, 1), 3);
        assert_eq!(byte_index_before(text, 4, 2), 1);
        assert_eq!(byte_index_before(text, 4, 99), 0);
        // Zero chars requested saturates to nth(0): the last char's start.
        assert_eq!(byte_index_before(text, 4, 0), 3);
        assert_eq!(byte_index_after(text, 0, 0), 0);
        assert_eq!(byte_index_after(text, 0, 1), 1);
        assert_eq!(byte_index_after(text, 0, 2), 3);
        assert_eq!(byte_index_after(text, 3, 1), 4);
        assert_eq!(byte_index_after(text, 0, 99), 5);
    }

    #[test]
    fn search_file_window_reports_line_positions() {
        let content = "Foo\nbar foo\nFOO foo";
        let (matches, resume) = search_file_window(content, 0, "foo", false, false, false);
        assert!(resume.is_none());
        let got: Vec<(usize, usize, usize, usize, usize)> = matches
            .iter()
            .map(|m| {
                (
                    m.line_number,
                    m.match_start,
                    m.match_end,
                    m.byte_offset,
                    m.byte_end,
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (1, 0, 3, 0, 3),
                (2, 4, 7, 8, 11),
                (3, 0, 3, 12, 15),
                (3, 4, 7, 16, 19),
            ]
        );
        assert_eq!(matches[1].line_text, "bar foo");
    }

    #[test]
    fn search_file_window_start_offset_and_modes() {
        let content = "cat scatter\ncat";
        let (matches, _) = search_file_window(content, 0, "cat", true, true, false);
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[1].line_number, 2);

        let (matches, _) = search_file_window(content, 12, "cat", true, false, false);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].byte_offset, 12);

        let (matches, _) = search_file_window("a1\nb22", 0, r"\d+", true, false, true);
        assert_eq!(matches.len(), 2);
        assert_eq!((matches[0].line_number, matches[0].match_start), (1, 1));
        assert_eq!((matches[1].line_number, matches[1].match_start), (2, 1));

        // Empty query matches nothing.
        let (matches, resume) = search_file_window("abc", 0, "", false, false, false);
        assert!(matches.is_empty());
        assert!(resume.is_none());

        // Unicode case folding.
        let (matches, _) = search_file_window("Äpfel\näpfel", 0, "ÄPFEL", false, false, false);
        assert_eq!(matches.len(), 2);
    }

    #[test]
    fn search_file_window_resume_after_line_budget() {
        let content = "x\n".repeat(WORKSPACE_SEARCH_FILE_LINE_LIMIT + 1);
        let (matches, resume) = search_file_window(&content, 0, "nomatch", true, false, false);
        assert!(matches.is_empty());
        let resume = resume.expect("budget resume");
        assert_eq!(resume.next_line, WORKSPACE_SEARCH_FILE_LINE_LIMIT + 1);
        assert_eq!(
            resume.next_byte_offset,
            WORKSPACE_SEARCH_FILE_LINE_LIMIT * 2
        );
        // Resuming there finds the remaining line's match.
        let (matches, resume) =
            search_file_window(&content, resume.next_byte_offset, "x", true, false, false);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].line_number, WORKSPACE_SEARCH_FILE_LINE_LIMIT + 1);
        assert!(resume.is_none());
    }

    #[test]
    fn pending_navigation_taken_only_for_current_epoch_and_path() {
        let path = PathBuf::from("ws/a.md");
        let mut pending = Some((3, path.clone(), sample_match()));
        // Wrong epoch: not taken, still pending.
        assert!(take_pending_workspace_search_navigation(&mut pending, 4, Some(&path)).is_none());
        assert!(pending.is_some());
        // Wrong active path.
        assert!(
            take_pending_workspace_search_navigation(&mut pending, 3, Some(Path::new("ws/b.md")))
                .is_none()
        );
        // No active path.
        assert!(take_pending_workspace_search_navigation(&mut pending, 3, None).is_none());
        assert!(pending.is_some());
        // Current: taken exactly once.
        let taken = take_pending_workspace_search_navigation(&mut pending, 3, Some(&path)).unwrap();
        assert_eq!(taken.0, path);
        assert_eq!(taken.1.line_number, 1);
        assert!(pending.is_none());
        assert!(take_pending_workspace_search_navigation(&mut pending, 3, Some(&path)).is_none());
    }

    #[test]
    fn search_path_filter_include_exclude_and_ancestors() {
        let open = SearchPathFilter::new("", "").unwrap();
        assert!(open.allows_relative("a/b.md"));
        assert!(open.allows_relative(""));

        let markdown_only = SearchPathFilter::new(r"\.md$", "").unwrap();
        assert!(markdown_only.allows_relative("a/b.md"));
        assert!(!markdown_only.allows_relative("a/b.txt"));

        let skipping = SearchPathFilter::new("", "^skip$").unwrap();
        assert!(!skipping.allows_relative("skip"));
        assert!(!skipping.allows_relative("skip/file.md"));
        assert!(skipping.allows_relative("skipfile/file.md"));
        assert!(skipping.allows_relative("notes/file.md"));

        // Exclusion wins over inclusion.
        let both = SearchPathFilter::new(r"\.md$", "^skip$").unwrap();
        assert!(!both.allows_relative("skip/file.md"));
        assert!(both.allows_relative("keep/file.md"));

        assert!(SearchPathFilter::new("(", "").is_err());
        assert!(SearchPathFilter::new("", "(").is_err());
    }

    #[test]
    fn compare_workspace_search_paths_by_mode() {
        let mode = SidebarSortMode::NameAsc;
        assert_eq!(
            compare_workspace_search_paths(mode, Path::new("b.md"), Path::new("A.md")),
            Ordering::Greater
        );
        assert_eq!(
            compare_workspace_search_paths(mode, Path::new("a.md"), Path::new("A.md")),
            Ordering::Equal
        );
        assert_eq!(
            compare_workspace_search_paths(
                SidebarSortMode::NameDesc,
                Path::new("b.md"),
                Path::new("A.md")
            ),
            Ordering::Less
        );
        // Type: extension first (md < rs), then file name.
        assert_eq!(
            compare_workspace_search_paths(
                SidebarSortMode::Type,
                Path::new("x.rs"),
                Path::new("y.md")
            ),
            Ordering::Greater
        );
        assert_eq!(
            compare_workspace_search_paths(
                SidebarSortMode::Type,
                Path::new("b.rs"),
                Path::new("a.rs")
            ),
            Ordering::Greater
        );
        // Created modes fall back to file name, then full path.
        assert_eq!(
            compare_workspace_search_paths(
                SidebarSortMode::CreatedAsc,
                Path::new("dir/b.md"),
                Path::new("a.md")
            ),
            Ordering::Greater
        );
        assert_eq!(
            compare_workspace_search_paths(
                SidebarSortMode::CreatedAsc,
                Path::new("a/b.md"),
                Path::new("b/b.md")
            ),
            Ordering::Less
        );
    }

    #[test]
    fn sort_search_results_by_name_is_case_insensitive() {
        let result = |path: &str| WorkspaceSearchResult {
            path: PathBuf::from(path),
            matches: Vec::new(),
            resume: None,
        };
        let mut results = vec![result("b.md"), result("A.md"), result("c.txt")];
        sort_search_results(&mut results, SidebarSortMode::NameAsc);
        let paths: Vec<String> = results
            .iter()
            .map(|r| r.path.display().to_string())
            .collect();
        assert_eq!(paths, vec!["A.md", "b.md", "c.txt"]);
    }
}
