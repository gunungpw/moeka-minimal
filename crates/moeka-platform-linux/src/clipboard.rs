//! Linux clipboard backend (`text/uri-list` via wl-copy/xclip/wl-paste).

use std::path::{Path, PathBuf};

pub fn write_file(path: &Path) -> anyhow::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    anyhow::ensure!(
        moeka_platform::capabilities::CHILD_PROCESSES,
        moeka_i18n::runtime::RuntimeText::FeatureUnavailable.to_string()
    );
    let uri = moeka_platform::file_url::path_to_file_url(path).ok_or_else(|| {
        anyhow::anyhow!(moeka_i18n::runtime::RuntimeText::InvalidPath.to_string())
    })?;
    let (program, args): (&str, &[&str]) = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        ("wl-copy", &["--type", "text/uri-list"])
    } else {
        ("xclip", &["-selection", "clipboard", "-t", "text/uri-list"])
    };
    // Helpers fork to retain clipboard ownership. Do not wait for EOF on a
    // stderr pipe inherited by that long-lived owner.
    let errors = tempfile::NamedTempFile::new()?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(errors.reopen()?)
        .spawn()
        .map_err(|error| {
            anyhow::anyhow!(moeka_i18n::runtime::rt!(HelperUnavailable, program, error))
        })?;
    let input = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!(moeka_i18n::runtime::rt!(ClipboardFailed, program)))?
        .write_all(format!("{uri}\r\n").as_bytes());
    let status = child.wait()?;
    input?;
    anyhow::ensure!(
        status.success(),
        moeka_i18n::runtime::rt!(
            ClipboardFailed,
            program,
            moeka_fs::local::native::read_to_string(errors.path())?
        )
    );
    Ok(())
}

/// Paths of files copied to the system clipboard, newest selection first.
pub fn file_paths() -> Vec<PathBuf> {
    const URI_LIST: &str = "text/uri-list";

    read_clipboard("wl-paste", &["--no-newline", "--type", URI_LIST])
        .or_else(|| read_clipboard("xclip", &["-selection", "clipboard", "-o", "-t", URI_LIST]))
        .map(|text| parse_uri_list(&text))
        .unwrap_or_default()
}

fn read_clipboard(program: &str, args: &[&str]) -> Option<String> {
    use std::process::{Command, Stdio};

    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8(output.stdout).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        // RFC 2483 reserves lines starting with `#` for comments.
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(moeka_platform::file_url::path_from_file_url)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uri_list_entries_and_skips_comments() {
        let list = "# some comment\nfile:///tmp/a.md\r\n\nfile:///tmp/my%20b.md\n";
        assert_eq!(
            parse_uri_list(list),
            vec![PathBuf::from("/tmp/a.md"), PathBuf::from("/tmp/my b.md")]
        );
    }

    #[test]
    fn ignores_entries_that_are_not_file_urls() {
        let list = "https://moeka.app/\nfile:///tmp/a.md\n";
        assert_eq!(parse_uri_list(list), vec![PathBuf::from("/tmp/a.md")]);
    }
}
