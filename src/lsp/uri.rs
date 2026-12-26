//! File URIs, as code editors write them, to paths and back.

use std::path::{Path, PathBuf};

use gen_lsp_types::Uri;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// What a path in a URI has to escape: everything but the characters
/// RFC 3986 allows there.
const ESCAPED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b':')
    .remove(b'@')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=');

/// The path `uri` names, or `None` when it isn't a file, such as an
/// unsaved new one.
pub(super) fn to_path(uri: &Uri) -> Option<PathBuf> {
    let rest = uri.0.strip_prefix("file://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    let path = percent_decode_str(path).decode_utf8().ok()?;
    let host = if host == "localhost" { "" } else { host };
    if cfg!(windows) {
        Some(windows_path(host, &path).into())
    } else {
        host.is_empty().then(|| PathBuf::from(path.as_ref()))
    }
}

/// The URI of the file at `path`, which is absolute.
pub(super) fn from_path(path: &Path) -> Uri {
    let path = path.to_string_lossy();
    Uri(if cfg!(windows) {
        windows_uri(&path)
    } else {
        format!("file://{}", utf8_percent_encode(&path, ESCAPED))
    })
}

/// `/c:/game/main.lua` as `C:\game\main.lua`. Code editors differ in the
/// drive letter's case, and paths are compared, so it is always upper. A
/// `host` is a share's: `\\host\share\main.lua`.
fn windows_path(host: &str, path: &str) -> String {
    let path = path.replace('/', "\\");
    if !host.is_empty() {
        return format!("\\\\{host}{path}");
    }
    let path = path.trim_start_matches('\\');
    match path.split_at_checked(1) {
        Some((drive, rest)) if rest.starts_with(':') => drive.to_ascii_uppercase() + rest,
        _ => path.into(),
    }
}

fn windows_uri(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = utf8_percent_encode(&path, ESCAPED);
    match path.to_string().strip_prefix("//") {
        Some(share) => format!("file://{share}"),
        None => format!("file:///{path}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_come_back_from_every_spelling() {
        for uri in ["/c%3A/my%20game/main.lua", "/C:/my%20game/main.lua"] {
            let path = percent_decode_str(uri).decode_utf8().unwrap();
            assert_eq!(windows_path("", &path), "C:\\my game\\main.lua");
        }
        assert_eq!(
            windows_uri("C:\\my game\\é.lua"),
            "file:///C:/my%20game/%C3%A9.lua"
        );
        assert_eq!(
            windows_path("nas", "/games/main.lua"),
            r"\\nas\games\main.lua"
        );
        assert_eq!(
            windows_uri(r"\\nas\games\main.lua"),
            "file://nas/games/main.lua"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn a_path_and_its_uri_name_each_other() {
        let path = Path::new("/home/me/50% done/é#1?/main.lua");
        let uri = from_path(path);
        assert_eq!(uri.0, "file:///home/me/50%25%20done/%C3%A9%231%3F/main.lua");
        assert_eq!(to_path(&uri).unwrap(), path);
    }

    #[test]
    fn a_file_that_is_not_on_disk_has_no_path() {
        for uri in ["untitled:Untitled-1", "git:/home/me/main.lua", "file:"] {
            assert_eq!(to_path(&uri.into()), None, "{uri}");
        }
    }
}
