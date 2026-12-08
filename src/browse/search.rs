//! Go to File's list and the text search over a project. The text search skips what Git ignores;
//! Go to File lists those files after the others.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::document::looks_binary;

/// Directory names skipped by default even when not ignored by Git (build output, caches).
pub const DEFAULT_EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "target",
    "build",
    "out",
    "node_modules",
    ".gradle",
    ".idea",
    ".kotlin",
    "bin",
];

pub const MAX_FILES: usize = 100_000;
pub const MAX_TEXT_MATCHES: usize = 2_000;
const MAX_SEARCH_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Walks `root` without the build folders and `.DS_Store`. With `ignores`, it also skips what Git
/// ignores (also outside a repository) and what `.ignore` files name.
fn walker(root: &Path, ignores: bool) -> ignore::Walk {
    ignore::WalkBuilder::new(root)
        .standard_filters(ignores)
        .hidden(false)
        .follow_links(false)
        .require_git(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_some_and(|t| t.is_dir()) {
                !(e.depth() > 0 && DEFAULT_EXCLUDED_DIRS.contains(&name.as_ref()))
            } else {
                name != ".DS_Store"
            }
        })
        .build()
}

pub struct FileList {
    /// Paths relative to the root, sorted.
    pub files: Vec<PathBuf>,
    /// The files that Git ignores, outside the build folders, sorted.
    pub ignored: Vec<PathBuf>,
    pub truncated: bool,
}

/// The files under `root` as paths from it, sorted, at most `MAX_FILES`; true when there were more.
fn walk_files(root: &Path, ignores: bool, cancel: &AtomicBool) -> (Vec<PathBuf>, bool) {
    let mut files = Vec::new();
    let mut truncated = false;
    for entry in walker(root, ignores).flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if entry.file_type().is_some_and(|t| t.is_file())
            && let Ok(rel) = entry.path().strip_prefix(root)
        {
            files.push(rel.to_path_buf());
            if files.len() >= MAX_FILES {
                truncated = true;
                break;
            }
        }
    }
    files.sort();
    (files, truncated)
}

/// The files that Git does not ignore. `with_ignored` adds the others.
pub fn list_files(root: &Path, cancel: &AtomicBool) -> FileList {
    let (files, truncated) = walk_files(root, true, cancel);
    FileList {
        files,
        ignored: Vec::new(),
        truncated,
    }
}

/// `list` with the files that Git ignores, from a second walk without the ignore rules. That walk
/// can take much longer, so Go to File lists the other files first.
pub fn with_ignored(list: &FileList, root: &Path, cancel: &AtomicBool) -> FileList {
    let (all, more) = walk_files(root, false, cancel);
    let ignored = all
        .into_iter()
        .filter(|p| list.files.binary_search(p).is_err())
        .collect();
    FileList {
        files: list.files.clone(),
        ignored,
        truncated: list.truncated || more,
    }
}

/// Subsequence match with bonuses for word starts, the file name and consecutive characters.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    let cand: Vec<char> = candidate.chars().collect();
    let lower: Vec<char> = cand.iter().map(|c| c.to_ascii_lowercase()).collect();
    let name_start = candidate
        .rfind('/')
        .map(|i| candidate[..=i].chars().count())
        .unwrap_or(0);
    let mut score: i64 = 0;
    let mut ci = 0;
    let mut prev_match: Option<usize> = None;
    for q in query.chars().filter(|c| !c.is_whitespace()) {
        let q = q.to_ascii_lowercase();
        let mut found = None;
        while ci < lower.len() {
            if lower[ci] == q {
                found = Some(ci);
                ci += 1;
                break;
            }
            ci += 1;
        }
        let ix = found?;
        score += 1;
        if prev_match == Some(ix.wrapping_sub(1)) {
            score += 5;
        }
        let boundary = ix == 0
            || matches!(cand[ix - 1], '/' | '_' | '-' | '.' | ' ')
            || (cand[ix].is_uppercase() && cand[ix - 1].is_lowercase());
        if boundary {
            score += 8;
        }
        if ix >= name_start {
            score += 3;
        }
        prev_match = Some(ix);
    }
    score -= (cand.len() as i64) / 8;
    Some(score)
}

/// How well `path` matches `query`, in tiers: the file name (or the name without its extension)
/// is the query, in any case; the name starts with it; the name holds its letters in order; only
/// the whole path does. The score orders the files of a tier.
fn file_rank(query: &str, path: &Path) -> Option<(u8, i64)> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let Some(score) = fuzzy_score(query, &name) else {
        return fuzzy_score(query, &path.to_string_lossy()).map(|score| (0, score));
    };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let tier = if name.eq_ignore_ascii_case(query) || stem.eq_ignore_ascii_case(query) {
        3
    } else if name
        .as_bytes()
        .get(..query.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(query.as_bytes()))
    {
        2
    } else {
        1
    };
    Some((tier, score))
}

/// The files that match `query`, best first. In a tier, the `ignored` files (by Git) come after the
/// others.
pub fn rank_files(
    files: &[PathBuf],
    ignored: &[PathBuf],
    query: &str,
    limit: usize,
) -> Vec<PathBuf> {
    let mut scored: Vec<((u8, bool, i64), &PathBuf)> = files
        .iter()
        .map(|p| (p, true))
        .chain(ignored.iter().map(|p| (p, false)))
        .filter_map(|(p, kept)| file_rank(query, p).map(|(tier, score)| ((tier, kept, score), p)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, p)| p.clone())
        .collect()
}

/// Go to File's list. With an empty field: the recent files (newest first) that are still in
/// `root`, without the active one. Without such files, or with a query: the files that match, best
/// first.
pub fn go_to_file_list(
    list: &FileList,
    root: &Path,
    recent: &[PathBuf],
    active: Option<&Path>,
    query: &str,
    limit: usize,
) -> Vec<PathBuf> {
    if query.is_empty() {
        let shown: Vec<PathBuf> = recent
            .iter()
            .filter(|r| Some(r.as_path()) != active && root.join(r).is_file())
            .take(limit)
            .cloned()
            .collect();
        if !shown.is_empty() {
            return shown;
        }
    }
    rank_files(&list.files, &list.ignored, query, limit)
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextMatch {
    pub path: PathBuf,
    /// Zero-based line number.
    pub line: usize,
    /// Byte offset of the match in the file.
    pub offset: usize,
    pub len: usize,
    pub line_text: String,
}

#[derive(Clone, Debug, Default)]
pub struct TextSearchOutcome {
    pub matches: Vec<TextMatch>,
    pub files_searched: usize,
    pub truncated: bool,
    pub cancelled: bool,
}

pub fn build_regex(
    query: &str,
    case_sensitive: bool,
    is_regex: bool,
) -> Result<regex::bytes::Regex, String> {
    let pattern = if is_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    regex::bytes::RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|e| e.to_string())
}

pub fn search_bytes(
    path: &Path,
    bytes: &[u8],
    re: &regex::bytes::Regex,
    out: &mut Vec<TextMatch>,
    limit: usize,
) {
    let mut line_start = 0;
    for (line_no, line) in bytes.split(|b| *b == b'\n').enumerate() {
        for m in re.find_iter(line) {
            if out.len() >= limit {
                return;
            }
            if m.start() == m.end() {
                continue;
            }
            let text = String::from_utf8_lossy(line);
            let text = text.trim_end_matches('\r');
            let shown: String = text.chars().take(240).collect();
            out.push(TextMatch {
                path: path.to_path_buf(),
                line: line_no,
                offset: line_start + m.start(),
                len: m.end() - m.start(),
                line_text: shown,
            });
        }
        line_start += line.len() + 1;
    }
}

pub fn text_search(
    root: &Path,
    re: &regex::bytes::Regex,
    cancel: &Arc<AtomicBool>,
) -> TextSearchOutcome {
    let mut outcome = TextSearchOutcome::default();
    for entry in walker(root, true).flatten() {
        if cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        if entry
            .metadata()
            .map(|m| m.len() > MAX_SEARCH_FILE_BYTES)
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if looks_binary(&bytes) {
            continue;
        }
        outcome.files_searched += 1;
        search_bytes(path, &bytes, re, &mut outcome.matches, MAX_TEXT_MATCHES);
        if outcome.matches.len() >= MAX_TEXT_MATCHES {
            outcome.truncated = true;
            break;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_field_lists_the_recent_files_that_still_exist() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.rs", "a.rs", "c.rs", "local.rs"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        // The files that Git ignores (local.rs) are not listed yet.
        let list = FileList {
            files: ["b.rs", "a.rs", "c.rs"].map(PathBuf::from).to_vec(),
            ignored: Vec::new(),
            truncated: false,
        };
        let (files, ignored) = (&list.files, &list.ignored);
        let recent = ["c.rs", "gone.rs", "local.rs", "b.rs", "a.rs"].map(PathBuf::from);
        // Newest first, without a file that is gone and without the active one. A file that Git
        // ignores counts too, also before the ignored files are listed.
        assert_eq!(
            go_to_file_list(&list, dir.path(), &recent, Some(Path::new("b.rs")), "", 50),
            ["c.rs", "local.rs", "a.rs"].map(PathBuf::from)
        );
        // A query, or no recent file, lists the files that match, best first.
        assert_eq!(
            go_to_file_list(&list, dir.path(), &recent, None, "a", 50),
            rank_files(files, ignored, "a", 50)
        );
        assert_eq!(
            go_to_file_list(&list, dir.path(), &[], None, "", 50),
            rank_files(files, ignored, "", 50)
        );
        assert_eq!(
            go_to_file_list(
                &list,
                dir.path(),
                &recent[..1],
                Some(Path::new("c.rs")),
                "",
                50
            ),
            rank_files(files, ignored, "", 50)
        );
    }

    #[test]
    fn fuzzy_prefers_file_name_and_word_starts() {
        assert!(
            fuzzy_score("gr", "src/Greeter.kt").unwrap()
                > fuzzy_score("gr", "src/program/x.kt").unwrap()
        );
        assert!(fuzzy_score("xyz", "abc").is_none());
        let files: Vec<PathBuf> = [
            "a/b/Main.java",
            "app/src/MainActivity.kt",
            "docs/main.md",
            "zz.txt",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let ranked = rank_files(&files, &[], "main", 3);
        assert_eq!(ranked.len(), 3);
        assert!(!ranked.contains(&PathBuf::from("zz.txt")));
    }

    #[test]
    fn go_to_file_lists_the_files_named_as_the_query_first() {
        let files: Vec<PathBuf> = [
            "frontend/src/main/java/com/acme/Foo.java",
            "src/FooBar.java",
            "src/main/java/com/acme/AFoo.java",
            "src/main/java/com/acme/FooService.java",
            "src/main/java/com/acme/foo/Bar.java",
            "zz.txt",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let ranked = |query| rank_files(&files, &[], query, 10);
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        // The name is the query, in any case; then the names that start with it; then the names
        // that hold its letters in order; then the paths that do.
        assert_eq!(
            ranked("Foo.java"),
            paths(&[
                "frontend/src/main/java/com/acme/Foo.java",
                "src/FooBar.java",
                "src/main/java/com/acme/FooService.java",
                "src/main/java/com/acme/AFoo.java",
                "src/main/java/com/acme/foo/Bar.java",
            ])
        );
        assert_eq!(ranked("foo.java")[0], files[0]);
        // The name without its extension counts as the name.
        assert_eq!(
            ranked("Foo")[..3],
            paths(&[
                "frontend/src/main/java/com/acme/Foo.java",
                "src/FooBar.java",
                "src/main/java/com/acme/FooService.java",
            ])
        );
        // A path still finds its file.
        assert_eq!(ranked("acme/foo/Bar")[0], files[4]);
    }

    #[test]
    fn go_to_file_lists_ignored_files_after_the_others_of_their_tier() {
        let files = ["src/main.rs", "src/model.rs", "src/environment.rs"].map(PathBuf::from);
        let ignored = [".tools/zig/main.zig", ".tools/zig/mod.zig", ".env"].map(PathBuf::from);
        let ranked = |query| rank_files(&files, &ignored, query, 10);
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        // Both names are the query: the project's own file comes first.
        assert_eq!(
            ranked("main"),
            paths(&["src/main.rs", ".tools/zig/main.zig"])
        );
        // An ignored file whose name is the query comes before a name that only starts with it.
        assert_eq!(
            ranked("mod"),
            paths(&[".tools/zig/mod.zig", "src/model.rs"])
        );
        // A file that Git ignores is found.
        assert_eq!(ranked(".env"), paths(&[".env"]));
    }

    #[test]
    fn listing_keeps_ignored_files_apart_and_skips_build_dirs_and_ds_store() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("target/classes")).unwrap();
        std::fs::create_dir_all(root.join("gen")).unwrap();
        std::fs::write(root.join(".gitignore"), "gen/\n").unwrap();
        std::fs::write(
            root.join("src/A.java"),
            "class A {\r\n  int target = compute();\r\n}\n",
        )
        .unwrap();
        std::fs::write(root.join("target/classes/A.class"), "target target").unwrap();
        std::fs::write(root.join("gen/G.java"), "target").unwrap();
        std::fs::write(root.join("src/bin.dat"), b"target\0\0").unwrap();
        std::fs::write(root.join(".DS_Store"), b"\0").unwrap();
        std::fs::write(root.join("gen/.DS_Store"), b"\0").unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let list = list_files(root, &cancel);
        assert!(list.ignored.is_empty());
        let list = with_ignored(&list, root, &cancel);
        assert_eq!(
            list.files,
            vec![
                PathBuf::from(".gitignore"),
                PathBuf::from("src/A.java"),
                PathBuf::from("src/bin.dat")
            ]
        );
        assert_eq!(list.ignored, vec![PathBuf::from("gen/G.java")]);
        let re = build_regex("TARGET", false, false).unwrap();
        let out = text_search(root, &re, &cancel);
        assert_eq!(out.matches.len(), 1);
        let m = &out.matches[0];
        assert_eq!(m.line, 1);
        assert_eq!(m.line_text, "  int target = compute();");
        let content = std::fs::read_to_string(root.join("src/A.java")).unwrap();
        assert_eq!(&content[m.offset..m.offset + m.len], "target");
        assert!(build_regex("(", false, true).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(text_search(root, &re, &cancel).cancelled);
    }
}
