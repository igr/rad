//! Document identities and content snapshots.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::review::status::GitPath;

/// Largest file shown as text.
pub const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GitRev {
    Head,
    Index,
    /// The merge base of a branch view.
    Base,
    /// A commit shown from Review's Tree.
    Commit,
    /// The first parent of that commit.
    Parent,
}

/// Identity of a document. Display strings are never identities.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocUri {
    File(PathBuf),
    /// Read-only Git snapshot of a path at HEAD or in the index.
    Git {
        worktree: PathBuf,
        rev: GitRev,
        path: GitPath,
        /// Object id of the exact content. Part of the identity, so a snapshot never changes.
        blob: String,
    },
    /// A language-server virtual document (for example `jdt://...`), kept verbatim.
    Virtual(String),
}

impl DocUri {
    #[cfg(test)]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        DocUri::File(path.into())
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            DocUri::File(p) => Some(p),
            _ => None,
        }
    }

    /// `file://` URI for the language server, or the virtual URI itself.
    pub fn to_lsp(&self) -> Option<lsp_types::Uri> {
        match self {
            DocUri::File(p) => file_uri(p),
            DocUri::Virtual(s) => s.parse().ok(),
            DocUri::Git { .. } => None,
        }
    }

    pub fn from_lsp(uri: &lsp_types::Uri) -> Self {
        match path_from_file_uri(uri.as_str()) {
            Some(p) => DocUri::File(p),
            None => DocUri::Virtual(uri.as_str().to_string()),
        }
    }

    /// Stable string used for persistence.
    pub fn to_persisted(&self) -> Option<String> {
        match self {
            DocUri::File(p) => file_uri(p).map(|u| u.as_str().to_string()),
            DocUri::Virtual(s) => Some(s.clone()),
            DocUri::Git { .. } => None,
        }
    }

    pub fn from_persisted(s: &str) -> Option<Self> {
        if let Some(p) = path_from_file_uri(s) {
            return Some(DocUri::File(p));
        }
        s.contains(':').then(|| DocUri::Virtual(s.to_string()))
    }

    pub fn file_name(&self) -> String {
        match self {
            DocUri::File(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string()),
            DocUri::Git { rev, path, .. } => format!(
                "{} ({})",
                path.file_name(),
                match rev {
                    GitRev::Head => "HEAD",
                    GitRev::Index => "Index",
                    GitRev::Base => "base",
                    GitRev::Commit => "commit",
                    GitRev::Parent => "parent",
                }
            ),
            DocUri::Virtual(s) => virtual_name(s),
        }
    }

    pub fn language(&self) -> &'static str {
        let name = match self {
            DocUri::File(p) => p.to_string_lossy().into_owned(),
            DocUri::Git { path, .. } => path.display(),
            DocUri::Virtual(s) => {
                if s.starts_with("jdt:") {
                    return "java";
                }
                s.clone()
            }
        };
        language_for_name(&name)
    }
}

fn virtual_name(s: &str) -> String {
    // jdt://contents/rt.jar/java.lang/String.class?=... -> String.class
    let before_query = s.split(['?', '#']).next().unwrap_or(s);
    let last = before_query.rsplit('/').next().unwrap_or(before_query);
    percent_decode(last)
}

pub fn language_for_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or_default();
    match ext {
        "java" | "class" => "java",
        "kt" | "kts" => "kotlin",
        "rs" => "rust",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "json" => "json",
        "md" | "markdown" => "markdown",
        "sh" | "bash" | "zsh" => "bash",
        _ => "text",
    }
}

const URI_SAFE: &[u8] = b"-_.~/";

pub fn file_uri(path: &Path) -> Option<lsp_types::Uri> {
    if !path.is_absolute() {
        return None;
    }
    let mut s = String::from("file://");
    for b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || URI_SAFE.contains(b) {
            s.push(*b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s.parse().ok()
}

pub fn percent_decode(s: &str) -> String {
    String::from_utf8_lossy(&percent_decode_bytes(s)).into_owned()
}

fn percent_decode_bytes(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(&[h, l]) = bytes.get(i + 1..i + 3)
            && let (Some(h), Some(l)) = ((h as char).to_digit(16), (l as char).to_digit(16))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

pub fn path_from_file_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // Accept file:///path and file://localhost/path.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let bytes = percent_decode_bytes(rest);
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)))
}

/// What a document currently holds.
#[derive(Clone, Debug)]
pub enum Content {
    Loading,
    Text(Arc<str>),
    Binary {
        size: u64,
    },
    TooLarge {
        size: u64,
    },
    /// Not valid UTF-8; shown read-only with replacement characters.
    LossyText {
        text: Arc<str>,
    },
    Missing,
    Unsupported(String),
    Failed(String),
}

impl Content {
    pub fn text(&self) -> Option<&Arc<str>> {
        match self {
            Content::Text(t) | Content::LossyText { text: t } => Some(t),
            _ => None,
        }
    }

    pub fn describe(&self) -> Option<String> {
        match self {
            Content::Loading => Some("Loading…".into()),
            Content::Text(_) | Content::LossyText { .. } => None,
            Content::Binary { size } => {
                Some(format!("Binary file ({size} bytes) — not shown as text."))
            }
            Content::TooLarge { size } => Some(format!(
                "File is too large to show ({:.1} MB; limit {} MB).",
                *size as f64 / 1_048_576.0,
                MAX_TEXT_BYTES / 1_048_576
            )),
            Content::Missing => Some("This file no longer exists on disk.".into()),
            Content::Unsupported(m) => Some(m.clone()),
            Content::Failed(m) => Some(format!("Could not read the file: {m}")),
        }
    }
}

/// Whether `bytes` look binary: a NUL byte in the first 8 KB.
pub fn looks_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(8192)].contains(&0)
}

/// Classifies raw bytes. Never rewrites the file.
pub fn classify(bytes: Vec<u8>) -> Content {
    let size = bytes.len() as u64;
    if bytes.len() > MAX_TEXT_BYTES {
        return Content::TooLarge { size };
    }
    if looks_binary(&bytes) {
        return Content::Binary { size };
    }
    match String::from_utf8(bytes) {
        Ok(s) => Content::Text(Arc::from(s)),
        Err(e) => {
            let text = String::from_utf8_lossy(e.as_bytes()).into_owned();
            Content::LossyText {
                text: Arc::from(text),
            }
        }
    }
}

/// Reads a file from disk on a background thread.
pub fn read_file(path: &Path) -> Content {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Content::Missing,
        Err(e) => Content::Failed(e.to_string()),
        Ok(meta) if meta.is_dir() => Content::Unsupported("This is a directory.".into()),
        Ok(meta) => {
            if meta.len() as usize > MAX_TEXT_BYTES {
                return Content::TooLarge { size: meta.len() };
            }
            match std::fs::read(path) {
                Ok(bytes) => classify(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Content::Missing,
                Err(e) => Content::Failed(e.to_string()),
            }
        }
    }
}

/// Reads a Git blob of `worktree` on a background thread.
pub fn read_blob(worktree: &Path, blob: &str) -> Content {
    match crate::review::git::show_blob(worktree, blob.as_bytes(), MAX_TEXT_BYTES) {
        Ok(bytes) => classify(bytes),
        Err(e) => Content::Failed(format!("{e:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_snapshot_is_labelled() {
        let uri = DocUri::Git {
            worktree: PathBuf::from("/w"),
            rev: GitRev::Base,
            path: GitPath(b"src/A.java".to_vec()),
            blob: "abc".into(),
        };
        assert_eq!(uri.file_name(), "A.java (base)");
    }

    #[test]
    fn file_uris_round_trip_with_spaces_and_unicode() {
        let p = Path::new("/tmp/with space/héllo #1/A.java");
        let uri = file_uri(p).unwrap();
        assert_eq!(
            uri.as_str(),
            "file:///tmp/with%20space/h%C3%A9llo%20%231/A.java"
        );
        assert_eq!(path_from_file_uri(uri.as_str()).unwrap(), p);
        assert_eq!(DocUri::from_lsp(&uri), DocUri::File(p.to_path_buf()));
        assert!(file_uri(Path::new("relative")).is_none());
        assert_eq!(
            path_from_file_uri("file://localhost/a/b").unwrap(),
            Path::new("/a/b")
        );
    }

    #[test]
    fn percent_decoding_keeps_invalid_escapes_as_text() {
        assert_eq!(percent_decode("a%20b%2F"), "a b/");
        assert_eq!(percent_decode("/tmp/%aé"), "/tmp/%aé");
        assert_eq!(percent_decode("%+5%4"), "%+5%4");
        assert_eq!(
            path_from_file_uri("file:///x/%é").unwrap(),
            Path::new("/x/%é")
        );
    }

    #[test]
    fn virtual_uris_are_kept_verbatim() {
        let s = "jdt://contents/commons-lang3-3.17.0.jar/org.apache.commons.lang3/StringUtils.class?=fixture/%5C/m2";
        let uri: lsp_types::Uri = s.parse().unwrap();
        let doc = DocUri::from_lsp(&uri);
        assert_eq!(doc, DocUri::Virtual(s.to_string()));
        assert_eq!(doc.to_lsp().unwrap().as_str(), s);
        assert_eq!(doc.file_name(), "StringUtils.class");
        assert_eq!(doc.language(), "java");
        assert_eq!(DocUri::from_persisted(s), Some(doc));
    }

    #[test]
    fn classify_detects_binary_large_and_invalid_utf8() {
        assert!(
            matches!(classify(b"plain\r\ntext".to_vec()), Content::Text(t) if &*t == "plain\r\ntext")
        );
        assert!(matches!(
            classify(vec![0, 1, 2]),
            Content::Binary { size: 3 }
        ));
        assert!(matches!(
            classify(vec![b'a'; MAX_TEXT_BYTES + 1]),
            Content::TooLarge { .. }
        ));
        assert!(matches!(
            classify(b"caf\xE9".to_vec()),
            Content::LossyText { .. }
        ));
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            read_file(&dir.path().join("nope")),
            Content::Missing
        ));
    }
}
