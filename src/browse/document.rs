//! Document identities and content snapshots.

use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::ImageFormat;
use similar::{Algorithm, DiffTag};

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

impl GitRev {
    /// The side's word after a snapshot's file name, as in a note that names the file. The tab
    /// shows an icon for the side instead.
    pub fn label(self) -> &'static str {
        match self {
            GitRev::Head => "HEAD",
            GitRev::Index => "Index",
            GitRev::Base => "base",
            GitRev::Commit => "commit",
            GitRev::Parent => "parent",
        }
    }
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
            DocUri::Git { rev, path, .. } => format!("{} ({})", path.file_name(), rev.label()),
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

/// The language of a file name or path: by the extension, or by the whole name when it has no dot.
pub fn language_for_name(name: &str) -> &'static str {
    let file = name
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let Some((_, ext)) = file.rsplit_once('.') else {
        return match file.as_str() {
            "makefile" | "gnumakefile" => "make",
            _ => "text",
        };
    };
    match ext {
        "java" | "class" => "java",
        "kt" | "kts" => "kotlin",
        "rs" => "rust",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "json" => "json",
        "md" | "markdown" => "markdown",
        "sh" | "bash" | "zsh" => "bash",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "py" | "pyi" => "python",
        "go" => "go",
        "swift" => "swift",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "sql" => "sql",
        "mk" => "make",
        "diff" | "patch" => "diff",
        "astro" => "astro",
        _ => "text",
    }
}

const URI_SAFE: &[u8] = b"-_.~/";

pub fn file_uri(path: &Path) -> Option<lsp_types::Uri> {
    if !path.is_absolute() {
        return None;
    }
    format!("file://{}", percent_encode(path.as_os_str().as_bytes()))
        .parse()
        .ok()
}

/// Percent-encodes everything but letters, digits and `-_.~/`.
pub fn percent_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len());
    for b in bytes {
        if b.is_ascii_alphanumeric() || URI_SAFE.contains(b) {
            s.push(*b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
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
    /// A picture file; GPUI reads and draws it, so the bytes are not kept here.
    Image {
        size: u64,
        modified: Option<SystemTime>,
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
            Content::Text(_) | Content::LossyText { .. } | Content::Image { .. } => None,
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

/// The file to open in its default app: a file on disk that Browse cannot show as text.
pub fn default_app_path<'a>(uri: &'a DocUri, content: &Content) -> Option<&'a Path> {
    match (uri, content) {
        (DocUri::File(path), Content::Binary { .. } | Content::TooLarge { .. }) => Some(path),
        _ => None,
    }
}

/// Whether new content differs from what a document holds.
pub fn content_changed(old: &Content, new: &Content) -> bool {
    match (old, new) {
        (Content::Text(a), Content::Text(b)) => a != b,
        (
            Content::Image {
                size: a,
                modified: m,
            },
            Content::Image {
                size: b,
                modified: n,
            },
        ) => (a, m) != (b, n),
        _ => true,
    }
}

/// Picture files that Browse shows as an image: the formats GPUI draws.
const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff", "svg",
];

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
}

pub fn is_image(path: &Path) -> bool {
    extension(path).is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.as_str()))
}

/// The format that GPUI decodes a picture file with, from its extension.
pub fn image_format(path: &Path) -> Option<ImageFormat> {
    Some(match extension(path)?.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "tif" | "tiff" => ImageFormat::Tiff,
        "svg" => ImageFormat::Svg,
        _ => return None,
    })
}

/// An SVG is a picture and also text: it can be shown as either.
pub fn is_svg(path: &Path) -> bool {
    extension(path).as_deref() == Some("svg")
}

/// Whether Browse shows the document as a picture: a picture file on disk, and an SVG unless its
/// source is asked for.
pub fn shows_image(uri: &DocUri, content: &Content, source: bool) -> bool {
    match (uri, content) {
        (DocUri::File(_), Content::Image { .. }) => true,
        (DocUri::File(path), content) => is_svg(path) && !source && content.text().is_some(),
        _ => false,
    }
}

/// Whether Browse can show the document as formatted Markdown (Preview): a Markdown text.
pub fn has_preview(uri: &DocUri, content: &Content) -> bool {
    uri.language() == "markdown" && content.text().is_some()
}

/// Whether Toggle Preview (⇧⌘V) switches the file between its text and another view: the preview
/// of a Markdown file or the picture of an SVG file.
pub fn has_other_view(uri: &DocUri, content: &Content) -> bool {
    has_preview(uri, content)
        || (matches!(uri, DocUri::File(path) if is_svg(path)) && content.text().is_some())
}

/// The file of a picture that a Markdown file in folder `dir` shows: a path from `dir` without its
/// `?query` or `#fragment`, an absolute path, or a `file://` URL. `None` for another URL, such as
/// a web address or a `data:` URL.
pub fn local_picture(dir: &Path, url: &str) -> Option<PathBuf> {
    if let Some(path) = url.strip_prefix("file://") {
        return Some(PathBuf::from(percent_decode(path)));
    }
    let is_url = url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    let path = url.split(['?', '#']).next().unwrap_or_default();
    (!is_url && !path.is_empty()).then(|| dir.join(percent_decode(path)))
}

/// The size line of a picture: `1280 × 820 · 245 KB`.
pub fn image_info(width: u32, height: u32, bytes: u64) -> String {
    let size = match bytes {
        b if b < 1024 => format!("{b} bytes"),
        b if b < 1_048_576 => format!("{} KB", (b as f64 / 1024.0).round()),
        b => format!("{:.1} MB", b as f64 / 1_048_576.0),
    };
    format!("{width} × {height} · {size}")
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
        Ok(meta) if is_image(path) && !is_svg(path) => Content::Image {
            size: meta.len(),
            modified: meta.modified().ok(),
        },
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

/// Why the user cannot edit a document, or `None` when they can. `outside`: a file outside the
/// project's folder and Git checkout, such as a crate's source that Go to Definition opened.
pub fn edit_refusal(uri: &DocUri, content: &Content, outside: bool) -> Option<&'static str> {
    match (uri, content) {
        (DocUri::Git { .. }, _) => Some("A Git snapshot is read-only."),
        (DocUri::Virtual(_), _) => Some("A library source is read-only."),
        (DocUri::File(_), _) if outside => Some("A file outside the project is read-only."),
        (DocUri::File(_), Content::Text(_)) => None,
        (DocUri::File(_), Content::LossyText { .. }) => {
            Some("This file is not valid UTF-8, so RAD cannot save it.")
        }
        (DocUri::File(_), Content::Loading) => Some("The file is still loading."),
        (DocUri::File(_), _) => Some("Only a text file can be edited."),
    }
}

/// The label of the button under the editor that does what ⌘E does: "View" in edit mode, "Edit"
/// for a file that can be edited, and no button for other files.
pub fn edit_button_label(
    editing: bool,
    uri: &DocUri,
    content: Option<&Content>,
    outside: bool,
) -> Option<&'static str> {
    if editing {
        return Some("View");
    }
    content
        .filter(|c| edit_refusal(uri, c, outside).is_none())
        .map(|_| "Edit")
}

/// Whether a tab of `uri` has a reference for Copy Path: a text file on disk in the project
/// (`outside`: whether it is outside the project and its checkout).
pub fn has_reference(uri: &DocUri, content: Option<&Content>, outside: bool) -> bool {
    !outside && matches!(uri, DocUri::File(_)) && content.is_some_and(|c| c.text().is_some())
}

/// Whether `path` is outside the project's folder `root` and its Git checkout `checkout`.
pub fn outside_project(path: &Path, root: &Path, checkout: Option<&Path>) -> bool {
    !path.starts_with(root) && !checkout.is_some_and(|c| path.starts_with(c))
}

/// Writes `text` into the file at `path`. The file itself is written, not replaced, so its mode
/// and a link to it stay as they are.
pub fn save_file(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

/// Whether the file at `path` holds exactly `text`: no other program changed it since RAD read or
/// wrote it.
pub fn file_holds(path: &Path, text: &str) -> bool {
    std::fs::read(path).is_ok_and(|bytes| bytes == text.as_bytes())
}

/// How long the line diff of [`spaces_to_trim`] may take; a slower diff cuts nothing.
const DIFF_TIME: Duration = Duration::from_millis(100);

/// The byte ranges of `text` to cut when it is saved: the spaces and tabs at the end of each line
/// that is new or changed since `loaded`. The line of byte `keep` is not cut. In Markdown, two or
/// more spaces after text stay (a line break); diff files are not cut. Ascending and disjoint.
pub fn spaces_to_trim(
    loaded: &str,
    text: &str,
    keep: Option<usize>,
    language: &str,
) -> Vec<Range<usize>> {
    if language == "diff" || loaded == text {
        return Vec::new();
    }
    let old: Vec<&str> = lines(loaded).map(|(_, line)| line).collect();
    let new: Vec<(usize, &str)> = lines(text).collect();
    let contents: Vec<&str> = new.iter().map(|(_, line)| *line).collect();
    let start = Instant::now();
    let ops = similar::capture_diff_slices_deadline(
        Algorithm::Myers,
        &old,
        &contents,
        Some(start + DIFF_TIME),
    );
    if start.elapsed() >= DIFF_TIME {
        return Vec::new();
    }
    let kept = keep.map(|at| {
        let before = &text.as_bytes()[..at.min(text.len())];
        before.iter().filter(|&&b| b == b'\n').count()
    });
    ops.iter()
        .filter(|op| matches!(op.tag(), DiffTag::Insert | DiffTag::Replace))
        .flat_map(|op| op.new_range())
        .filter(|&ix| Some(ix) != kept)
        .filter_map(|ix| {
            let (at, line) = new[ix];
            let body = line.trim_end_matches([' ', '\t']);
            let end = &line[body.len()..];
            let line_break =
                language == "markdown" && !body.is_empty() && end.len() >= 2 && !end.contains('\t');
            (!end.is_empty() && !line_break).then_some(at + body.len()..at + line.len())
        })
        .collect()
}

/// The lines of `text`, each with the byte where it starts, without `\n` and a `\r` before it.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len();
        let line = line
            .strip_suffix('\n')
            .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l));
        Some((start, line))
    })
}

/// `text` without the byte ranges `cuts` (ascending and disjoint).
pub fn cut_ranges(text: &str, cuts: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for cut in cuts {
        out.push_str(&text[at..cut.start]);
        at = cut.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Where byte `offset` of a text is once `cuts` are removed from it. An offset inside a cut goes to
/// the cut's start.
pub fn offset_after_cuts(offset: usize, cuts: &[Range<usize>]) -> usize {
    offset
        - cuts
            .iter()
            .map(|cut| offset.clamp(cut.start, cut.end) - cut.start)
            .sum::<usize>()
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
    fn every_picture_extension_has_a_format() {
        for ext in IMAGE_EXTENSIONS {
            assert!(
                image_format(Path::new(&format!("a.{ext}"))).is_some(),
                "{ext}"
            );
        }
        assert_eq!(image_format(Path::new("a.JPG")), Some(ImageFormat::Jpeg));
        assert_eq!(image_format(Path::new("a.txt")), None);
    }

    #[test]
    fn makefiles_have_colors_by_file_name() {
        for path in ["/p/Makefile", "/p/src/GNUmakefile", "/p/rules.mk"] {
            assert_eq!(
                DocUri::File(PathBuf::from(path)).language(),
                "make",
                "{path}"
            );
        }
        // A name without a dot has no extension: a script named `go` is not Go.
        for path in ["/p/bin/go", "/p/ts", "/p.d/c"] {
            assert_eq!(
                DocUri::File(PathBuf::from(path)).language(),
                "text",
                "{path}"
            );
        }
    }

    #[test]
    fn more_languages_have_colors() {
        use gpui_kit::component::highlighter::Language;
        for (file, language) in [
            ("a.ts", "typescript"),
            ("a.mts", "typescript"),
            ("a.cts", "typescript"),
            ("a.tsx", "tsx"),
            ("a.js", "javascript"),
            ("a.mjs", "javascript"),
            ("a.cjs", "javascript"),
            ("a.jsx", "javascript"),
            ("a.py", "python"),
            ("a.pyi", "python"),
            ("a.go", "go"),
            ("a.swift", "swift"),
            ("a.c", "c"),
            ("a.h", "c"),
            ("a.cpp", "cpp"),
            ("a.cc", "cpp"),
            ("a.cxx", "cpp"),
            ("a.hpp", "cpp"),
            ("a.hh", "cpp"),
            ("a.hxx", "cpp"),
            ("a.html", "html"),
            ("a.htm", "html"),
            ("a.css", "css"),
            ("a.scss", "css"),
            ("a.sql", "sql"),
            ("Makefile", "make"),
            ("makefile", "make"),
            ("a.mk", "make"),
            ("a.diff", "diff"),
            ("a.patch", "diff"),
            ("a.astro", "astro"),
        ] {
            assert_eq!(language_for_name(file), language, "{file}");
            assert_eq!(
                Language::from_str(language).name(),
                language,
                "no colors for {language}"
            );
        }
    }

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
    fn pictures_are_known_by_their_extension() {
        for name in [
            "a.png", "b.JPG", "c.jpeg", "d.gif", "e.webp", "f.bmp", "g.ico", "h.tif", "i.tiff",
            "j.svg",
        ] {
            assert!(is_image(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "png", ".png", "a.png.txt", "Makefile"] {
            assert!(!is_image(Path::new(name)), "{name}");
        }
        assert!(is_svg(Path::new("/p/icon.SVG")));
        assert!(!is_svg(Path::new("/p/icon.png")));
    }

    #[test]
    fn a_file_outside_the_project_and_its_checkout_is_read_only() {
        let (root, checkout) = (Path::new("/w/app"), Some(Path::new("/w")));
        assert!(!outside_project(
            Path::new("/w/app/src/a.rs"),
            root,
            checkout
        ));
        // A file of the checkout that Review opens, outside the project's folder.
        assert!(!outside_project(Path::new("/w/lib/b.rs"), root, checkout));
        // A crate's source that Go to Definition opened.
        let source = Path::new("/home/u/.cargo/registry/src/serde/lib.rs");
        assert!(outside_project(source, root, checkout));
        assert!(outside_project(source, root, None));
        let file = DocUri::File(source.to_path_buf());
        let text = Content::Text(Arc::from("pub trait Serialize {}\n"));
        assert_eq!(
            edit_refusal(&file, &text, true),
            Some("A file outside the project is read-only.")
        );
        assert_eq!(edit_button_label(false, &file, Some(&text), true), None);
    }

    #[test]
    fn a_file_outside_the_project_has_no_reference_to_copy() {
        let text = Content::Text(Arc::from("pub trait Serialize {}\n"));
        let source = DocUri::file("/home/u/.cargo/registry/src/serde/lib.rs");
        assert!(!has_reference(&source, Some(&text), true));
        assert!(has_reference(
            &DocUri::file("/w/app/src/a.rs"),
            Some(&text),
            false
        ));
        assert!(!has_reference(
            &DocUri::file("/w/app/src/a.rs"),
            None,
            false
        ));
    }

    #[test]
    fn only_a_text_file_on_disk_can_be_edited() {
        let file = DocUri::file("/p/a.rs");
        let text = Content::Text(Arc::from("fn main() {}\n"));
        assert_eq!(edit_refusal(&file, &text, false), None);
        let snapshot = DocUri::Git {
            worktree: PathBuf::from("/w"),
            rev: GitRev::Head,
            path: GitPath(b"a.rs".to_vec()),
            blob: "abc".into(),
        };
        assert_eq!(
            edit_refusal(&snapshot, &text, false),
            Some("A Git snapshot is read-only.")
        );
        let library = DocUri::Virtual("jdt://contents/rt.jar/java.lang/String.class".into());
        assert_eq!(
            edit_refusal(&library, &text, false),
            Some("A library source is read-only.")
        );
        let lossy = Content::LossyText {
            text: Arc::from("a\u{FFFD}"),
        };
        assert_eq!(
            edit_refusal(&file, &lossy, false),
            Some("This file is not valid UTF-8, so RAD cannot save it.")
        );
        assert_eq!(
            edit_refusal(&file, &Content::Loading, false),
            Some("The file is still loading.")
        );
        for content in [
            Content::Missing,
            Content::Binary { size: 3 },
            Content::TooLarge { size: 9 },
            Content::Image {
                size: 3,
                modified: None,
            },
        ] {
            assert_eq!(
                edit_refusal(&file, &content, false),
                Some("Only a text file can be edited.")
            );
        }
    }

    #[test]
    fn saving_writes_into_the_file_and_keeps_its_mode_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("run.sh");
        std::fs::write(&script, "echo old\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = dir.path().join("link.sh");
        std::os::unix::fs::symlink(&script, &link).unwrap();
        save_file(&link, "echo new\n").unwrap();
        assert_eq!(std::fs::read_to_string(&script).unwrap(), "echo new\n");
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn a_picture_is_not_read_as_text_but_an_svg_is() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        assert!(matches!(read_file(&png), Content::Image { size: 8, .. }));
        let big = dir.path().join("big.jpg");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(MAX_TEXT_BYTES as u64 + 1)
            .unwrap();
        assert!(matches!(read_file(&big), Content::Image { .. }));
        let svg = dir.path().join("a.svg");
        std::fs::write(&svg, "<svg/>").unwrap();
        assert!(matches!(read_file(&svg), Content::Text(t) if &*t == "<svg/>"));
    }

    #[test]
    fn a_file_on_disk_shows_as_a_picture_and_an_svg_also_as_its_source() {
        let picture = Content::Image {
            size: 1,
            modified: None,
        };
        let text = Content::Text(Arc::from("<svg/>"));
        let png = DocUri::file("/p/a.png");
        let svg = DocUri::file("/p/a.svg");
        assert!(shows_image(&png, &picture, false));
        assert!(shows_image(&png, &picture, true));
        assert!(shows_image(&svg, &text, false));
        assert!(!shows_image(&svg, &text, true));
        assert!(!shows_image(&svg, &Content::Loading, false));
        assert!(!shows_image(&svg, &Content::Missing, false));
        let snapshot = DocUri::Git {
            worktree: PathBuf::from("/p"),
            rev: GitRev::Head,
            path: GitPath(b"a.svg".to_vec()),
            blob: "abc".into(),
        };
        assert!(!shows_image(&snapshot, &text, false));
    }

    #[test]
    fn a_markdown_text_has_a_preview() {
        let text = Content::Text(Arc::from("# Title"));
        assert!(has_preview(&DocUri::file("/p/Readme.MD"), &text));
        assert!(has_preview(&DocUri::file("/p/notes.markdown"), &text));
        let snapshot = DocUri::Git {
            worktree: PathBuf::from("/p"),
            rev: GitRev::Head,
            path: GitPath(b"docs/a.md".to_vec()),
            blob: "abc".into(),
        };
        assert!(has_preview(&snapshot, &text));
        assert!(!has_preview(
            &DocUri::file("/p/Readme.MD"),
            &Content::Loading
        ));
        assert!(!has_preview(&DocUri::file("/p/main.rs"), &text));
        assert!(!has_preview(&DocUri::file("/p/a.svg"), &text));
    }

    #[test]
    fn toggle_preview_switches_a_markdown_or_svg_text_only() {
        let text = Content::Text(Arc::from("<svg/>"));
        assert!(has_other_view(&DocUri::file("/p/Readme.md"), &text));
        assert!(has_other_view(&DocUri::file("/p/a.svg"), &text));
        assert!(!has_other_view(&DocUri::file("/p/main.rs"), &text));
        let png = Content::Image {
            size: 1,
            modified: None,
        };
        assert!(!has_other_view(&DocUri::file("/p/a.png"), &png));
    }

    #[test]
    fn a_markdown_picture_is_a_file_from_its_folder_unless_it_is_a_url() {
        let dir = Path::new("/p/docs");
        let file = |url: &str| local_picture(dir, url);
        assert_eq!(file("shot.png"), Some(PathBuf::from("/p/docs/shot.png")));
        assert_eq!(
            file("./img/a%20b.png"),
            Some(PathBuf::from("/p/docs/img/a b.png"))
        );
        assert_eq!(
            file("../logo.png#gh-dark-mode-only"),
            Some(PathBuf::from("/p/docs/../logo.png"))
        );
        assert_eq!(file("a.png?raw=true"), Some(PathBuf::from("/p/docs/a.png")));
        assert_eq!(file("/abs/a.png"), Some(PathBuf::from("/abs/a.png")));
        assert_eq!(
            file("file:///tmp/a%20b.png"),
            Some(PathBuf::from("/tmp/a b.png"))
        );
        assert_eq!(file("https://example.com/a.png"), None);
        assert_eq!(file("HTTP://example.com/a.png"), None);
        assert_eq!(file("data:image/png;base64,iVBORw0KGgo="), None);
        assert_eq!(file(""), None);
    }

    #[test]
    fn a_picture_changed_only_when_its_size_or_time_changed() {
        let t = std::time::SystemTime::UNIX_EPOCH;
        let picture = |size, modified| Content::Image { size, modified };
        assert!(!content_changed(&picture(1, Some(t)), &picture(1, Some(t))));
        assert!(content_changed(&picture(1, Some(t)), &picture(2, Some(t))));
        let later = t + std::time::Duration::from_secs(1);
        assert!(content_changed(
            &picture(1, Some(t)),
            &picture(1, Some(later))
        ));
        let text = |s: &str| Content::Text(Arc::from(s));
        assert!(!content_changed(&text("x"), &text("x")));
        assert!(content_changed(&text("x"), &text("y")));
        assert!(content_changed(&Content::Loading, &picture(1, None)));
    }

    #[test]
    fn the_size_line_of_a_picture_has_its_pixels_and_bytes() {
        assert_eq!(image_info(1280, 820, 250_880), "1280 × 820 · 245 KB");
        assert_eq!(image_info(16, 16, 512), "16 × 16 · 512 bytes");
        assert_eq!(image_info(4000, 3000, 3_250_585), "4000 × 3000 · 3.1 MB");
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

    #[test]
    fn binary_and_too_large_files_offer_their_default_app() {
        let file = DocUri::File("/p/app.bin".into());
        assert_eq!(
            default_app_path(&file, &Content::Binary { size: 3 }),
            Some(Path::new("/p/app.bin"))
        );
        assert_eq!(
            default_app_path(&file, &Content::TooLarge { size: 9 }),
            Some(Path::new("/p/app.bin"))
        );
        assert_eq!(default_app_path(&file, &Content::Text("a".into())), None);
        assert_eq!(default_app_path(&file, &Content::Missing), None);
        let not_a_file = DocUri::Virtual("jdt://contents/a.class".into());
        assert_eq!(
            default_app_path(&not_a_file, &Content::Binary { size: 3 }),
            None
        );
    }

    #[test]
    fn the_edit_button_shows_for_files_that_can_be_edited() {
        let file = DocUri::File("/p/a.rs".into());
        let text = Content::Text("a".into());
        assert_eq!(
            edit_button_label(false, &file, Some(&text), false),
            Some("Edit")
        );
        assert_eq!(
            edit_button_label(true, &file, Some(&text), false),
            Some("View")
        );
        assert_eq!(
            edit_button_label(true, &file, Some(&Content::Missing), false),
            Some("View")
        );
        assert_eq!(
            edit_button_label(false, &file, Some(&Content::Binary { size: 3 }), false),
            None
        );
        assert_eq!(
            edit_button_label(false, &file, Some(&Content::Loading), false),
            None
        );
        assert_eq!(edit_button_label(false, &file, None, false), None);
        let library = DocUri::Virtual("jdt://contents/a.class".into());
        assert_eq!(edit_button_label(false, &library, Some(&text), false), None);
    }

    #[test]
    fn only_new_and_changed_lines_lose_their_end_spaces() {
        let (loaded, text) = ("a  \nb\nc\n", "a  \nb x \n\t\nc\n");
        assert_eq!(
            cut_ranges(text, &spaces_to_trim(loaded, text, None, "rust")),
            "a  \nb x\n\nc\n"
        );
        assert!(spaces_to_trim(text, text, None, "rust").is_empty());
    }

    #[test]
    fn the_line_of_keep_is_not_cut() {
        let text = "x \ny \n";
        assert_eq!(
            cut_ranges(text, &spaces_to_trim("", text, Some(4), "rust")),
            "x\ny \n"
        );
        assert_eq!(
            cut_ranges(text, &spaces_to_trim("", text, Some(2), "rust")),
            "x \ny\n"
        );
    }

    #[test]
    fn crlf_line_ends_and_text_before_the_spaces_stay() {
        let text = "a\r\nž \t\r\nlast  ";
        assert_eq!(
            cut_ranges(text, &spaces_to_trim("a\r\n", text, None, "rust")),
            "a\r\nž\r\nlast"
        );
    }

    #[test]
    fn markdown_keeps_two_or_more_spaces_after_text() {
        let text = "one  \ntwo   \nthree \nfour \t\n   \n";
        assert_eq!(
            cut_ranges(text, &spaces_to_trim("", text, None, "markdown")),
            "one  \ntwo   \nthree\nfour\n\n"
        );
    }

    #[test]
    fn diff_files_are_not_cut() {
        assert!(spaces_to_trim("", "+a \n \n", None, "diff").is_empty());
    }

    #[test]
    fn the_file_holds_the_text_until_another_program_changes_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.rs");
        std::fs::write(&path, "fn a() {}  \r\n").unwrap();
        assert!(file_holds(&path, "fn a() {}  \r\n"));
        std::fs::write(&path, "fn b() {}  \r\n").unwrap();
        assert!(!file_holds(&path, "fn a() {}  \r\n"));
        assert!(!file_holds(&dir.path().join("gone.rs"), ""));
    }

    #[test]
    fn offsets_move_back_by_the_cut_bytes_before_them() {
        let cuts = [2..4, 7..8];
        assert_eq!(offset_after_cuts(1, &cuts), 1);
        assert_eq!(offset_after_cuts(3, &cuts), 2);
        assert_eq!(offset_after_cuts(4, &cuts), 2);
        assert_eq!(offset_after_cuts(9, &cuts), 6);
    }
}
