//! A guard against reintroducing literal prose at direct UI/error boundaries.
//! Indirect formatted messages still require review; this is not a Rust parser.
use std::path::{Path, PathBuf};

fn rust_sources(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in moeka_fs::local::native::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            rust_sources(&entry.path(), files);
        } else if entry.path().extension().is_some_and(|ext| ext == "rs") {
            files.push(entry.path());
        }
    }
}

fn reviewed_fixture(file: &str, text: &str) -> bool {
    match file {
        // Moved with the store split into moeka-session.
        "config_store.rs" => text == "write failed",
        // Moved with the watch service split into moeka-watch (crate root lib.rs).
        "lib.rs" => text == "filesystem unavailable",
        "editor/notifications.rs" => text == "OS error 13: Permission denied",
        // Assertions in the command-line native export smoke test, not UI copy.
        "editor/export.rs" => matches!(
            text,
            "Clipboard must contain one file reference"
                | "Wrong clipboard file name"
                | "Clipboard file contents changed"
        ),
        // Injected filesystem/native errors must remain verbatim in regressions.
        "editor/sidebar_files.rs" => matches!(
            text,
            "source removal"
                | "late cross-volume rename failure"
                | "rename failed after deadline"
                | "rename unsupported"
                | "cross-volume rename unsupported"
                | "rename failed"
                | "Permission denied while moving to Trash"
                | "trash unavailable: permission denied"
                | "unknown Trash failure"
                | "locked child"
        ),
        // The Trash tests moved with the trait split: the core crate keeps
        // the orchestration fixtures, the Windows crate the COM-worker ones.
        "platform/trash.rs" | "trash.rs" => matches!(
            text,
            "no trash"
                | "trashItemAtURL: volume doesn't have one"
                | "废纸篓不可用 / recycle bin unavailable / .Trash: No such file"
                | "probe failed"
                | "COM failure"
                | "unknown local Trash failure"
        ),
        _ => false,
    }
}

#[test]
fn direct_ui_and_runtime_errors_do_not_embed_untranslated_prose() {
    let direct = regex::Regex::new(
        r#"(?s)(?:\.(?:context|tooltip|placeholder)|\b(?:notify_error|notify_info|notify_diagnostic|anyhow!|bail!))\(\s*(?:format!\(\s*)?"((?:\\.|[^"\\])*)""#,
    ).unwrap();
    let errors = regex::Regex::new(
        r#"(?s)(?:\bensure!|\b(?:io|std::io)::Error::(?:new|other))\([^;]*?"((?:\\.|[^"\\])*)""#,
    )
    .unwrap();
    let prose = regex::Regex::new(r"[A-Za-z]{2,}[ \n]+[A-Za-z]{2,}").unwrap();
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![workspace.join("src")];
    if let Ok(entries) = moeka_fs::local::native::read_dir(workspace.join("crates")) {
        for entry in entries.flatten() {
            let src = entry.path().join("src");
            if src.is_dir() {
                roots.push(src);
            }
        }
    }
    let mut files = Vec::new();
    for root in &roots {
        rust_sources(root, &mut files);
    }
    files.sort();
    let mut violations = Vec::new();
    for path in &files {
        let Some(root) = roots.iter().find(|root| path.starts_with(root)) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // Localization catalogs, this audit module, and the moeka-fs
        // storage layer are not application UI: moeka-fs messages are
        // internal contexts localized at the app boundary (operation_text).
        if relative == "i18n_audit.rs"
            || path
                .components()
                .any(|c| c.as_os_str() == "moeka-i18n" || c.as_os_str() == "moeka-fs")
        {
            continue;
        }
        let source = moeka_fs::local::native::read_to_string(&path).unwrap();
        for pattern in [&direct, &errors] {
            for captures in pattern.captures_iter(&source) {
                let literal = &captures[1];
                if prose.is_match(literal) && !reviewed_fixture(&relative, literal) {
                    let line = source[..captures.get(0).unwrap().start()]
                        .bytes()
                        .filter(|byte| *byte == b'\n')
                        .count()
                        + 1;
                    violations.push(format!("{relative}:{line}: {literal}"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Use a catalog key for first-party UI/runtime prose:\n{}",
        violations.join("\n")
    );
}
