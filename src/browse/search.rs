//! Filename and text search over a project, honoring ignore rules.

use std::collections::HashSet;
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

fn walker(root: &Path) -> ignore::Walk {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .parents(true)
        .follow_links(false)
        .require_git(false)
        .filter_entry(|e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_dir
                && e.depth() > 0
                && DEFAULT_EXCLUDED_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        })
        .build()
}

pub struct FileList {
    /// Paths relative to the root.
    pub files: Vec<PathBuf>,
    pub truncated: bool,
}

pub fn list_files(root: &Path, cancel: &AtomicBool) -> FileList {
    let mut files = Vec::new();
    let mut truncated = false;
    for entry in walker(root).flatten() {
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
    FileList { files, truncated }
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

pub fn rank_files(files: &[PathBuf], query: &str, limit: usize) -> Vec<PathBuf> {
    let mut scored: Vec<(i64, &PathBuf)> = files
        .iter()
        .filter_map(|p| fuzzy_score(query, &p.to_string_lossy()).map(|s| (s, p)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, p)| p.clone())
        .collect()
}

/// Go to File's list. With an empty field: the recent files (newest first) that still exist,
/// without the active one. Without such files, or with a query: the files that match, best first.
pub fn go_to_file_list(
    files: &[PathBuf],
    recent: &[PathBuf],
    active: Option<&Path>,
    query: &str,
    limit: usize,
) -> Vec<PathBuf> {
    if query.is_empty() {
        let known: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
        let shown: Vec<PathBuf> = recent
            .iter()
            .filter(|r| Some(r.as_path()) != active && known.contains(r.as_path()))
            .take(limit)
            .cloned()
            .collect();
        if !shown.is_empty() {
            return shown;
        }
    }
    rank_files(files, query, limit)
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
    for entry in walker(root).flatten() {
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
        let files = ["b.rs", "a.rs", "c.rs"].map(PathBuf::from);
        let recent = ["c.rs", "gone.rs", "b.rs", "a.rs"].map(PathBuf::from);
        // Newest first, without a file that is gone and without the active one.
        assert_eq!(
            go_to_file_list(&files, &recent, Some(Path::new("b.rs")), "", 50),
            ["c.rs", "a.rs"].map(PathBuf::from)
        );
        // A query, or no recent file, lists the files that match, best first.
        assert_eq!(
            go_to_file_list(&files, &recent, None, "a", 50),
            rank_files(&files, "a", 50)
        );
        assert_eq!(
            go_to_file_list(&files, &[], None, "", 50),
            rank_files(&files, "", 50)
        );
        assert_eq!(
            go_to_file_list(&files, &recent[..1], Some(Path::new("c.rs")), "", 50),
            rank_files(&files, "", 50)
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
        let ranked = rank_files(&files, "main", 3);
        assert_eq!(ranked.len(), 3);
        assert!(!ranked.contains(&PathBuf::from("zz.txt")));
    }

    #[test]
    fn listing_and_text_search_respect_ignores_and_build_dirs() {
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
        let cancel = Arc::new(AtomicBool::new(false));
        let list = list_files(root, &cancel);
        assert_eq!(
            list.files,
            vec![
                PathBuf::from(".gitignore"),
                PathBuf::from("src/A.java"),
                PathBuf::from("src/bin.dat")
            ]
        );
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
