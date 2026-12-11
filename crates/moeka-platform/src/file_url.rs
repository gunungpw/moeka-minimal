//! `file://` URL conversion (shared by the app and the Linux clipboard).

use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

const FILE_URL_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b']')
    .add(b'\\')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// Converts a `file://` URL into a native path.
pub fn path_from_file_url(url: &str) -> Option<PathBuf> {
    if !is_file_url(url) {
        return None;
    }
    let encoded = url[7..].split(['?', '#']).next()?;
    let encoded_path = if encoded.starts_with('/') {
        encoded.to_string()
    } else {
        let (host, path) = encoded.split_once('/')?;
        if host.is_empty() || path.is_empty() {
            return None;
        }

        if host.eq_ignore_ascii_case("localhost") {
            format!("/{path}")
        } else {
            let host = percent_encoding::percent_decode_str(host)
                .decode_utf8()
                .ok()?;
            let path = percent_encoding::percent_decode_str(path)
                .decode_utf8()
                .ok()?;
            #[cfg(windows)]
            return Some(PathBuf::from(format!(
                r"\\{}\{}",
                host,
                path.replace('/', r"\")
            )));
            #[cfg(not(windows))]
            return Some(PathBuf::from(format!("//{host}/{path}")));
        }
    };

    let decoded = percent_encoding::percent_decode_str(&encoded_path)
        .decode_utf8()
        .ok()?;
    let decoded = decoded.as_ref();

    // `file:///C:/x` carries a leading slash that is not part of the path.
    #[cfg(windows)]
    let decoded = decoded.trim_start_matches('/');

    (!decoded.is_empty()).then(|| PathBuf::from(decoded))
}

pub fn is_file_url(value: &str) -> bool {
    value
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file://"))
}

pub fn path_to_file_url(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let path = path.to_str()?;
    #[cfg(windows)]
    let normalized = path.replace('\\', "/");
    #[cfg(windows)]
    let url = if let Some(unc) = normalized.strip_prefix("//") {
        format!("file://{unc}")
    } else {
        format!("file:///{normalized}")
    };
    #[cfg(not(windows))]
    let url = format!("file://{path}");
    Some(utf8_percent_encode(&url, FILE_URL_ENCODE_SET).to_string())
}
