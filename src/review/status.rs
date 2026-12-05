//! Parser for `git status --porcelain=v2 -z --branch --untracked-files=all`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A repository-relative path exactly as Git reported it (raw bytes, no quoting).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GitPath(pub Vec<u8>);

impl GitPath {
    pub fn as_path(&self) -> &Path {
        Path::new(OsStr::from_bytes(&self.0))
    }

    /// Human-readable label. Not an identity: never use it to find files.
    pub fn display(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }

    pub fn file_name(&self) -> String {
        self.as_path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.display())
    }
}

/// One side of an XY status code. `'.'` means unmodified.
pub type StatusCode = char;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Ordinary,
    /// `2` record: a rename or, with `C` in the XY code, a copy.
    Renamed {
        orig_path: GitPath,
        score: u32,
    },
    Unmerged,
    Untracked,
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submodule {
    pub commit_changed: bool,
    pub tracked_changes: bool,
    pub untracked_changes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusEntry {
    pub kind: EntryKind,
    pub index: StatusCode,
    pub worktree: StatusCode,
    pub path: GitPath,
    pub submodule: Option<Submodule>,
    /// Octal modes: HEAD, index, worktree (for ordinary/renamed records).
    pub mode_head: String,
    pub mode_index: String,
    pub mode_worktree: String,
    pub hash_head: String,
    pub hash_index: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchInfo {
    /// `None` on an unborn branch (`# branch.oid (initial)`).
    pub oid: Option<String>,
    pub head: Option<String>,
    /// The upstream branch, such as `origin/main`.
    pub upstream: Option<String>,
    /// Commits ahead of and behind the upstream; `None` when it is gone.
    pub ahead_behind: Option<(u32, u32)>,
}

impl BranchInfo {
    pub fn is_unborn(&self) -> bool {
        self.oid.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub branch: BranchInfo,
    pub entries: Vec<StatusEntry>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot parse git status output: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

fn split_fields(record: &[u8], count: usize) -> Result<(Vec<&str>, &[u8]), ParseError> {
    // The first `count` space-separated fields are ASCII; the remainder is the raw path.
    let mut fields = Vec::with_capacity(count);
    let mut rest = record;
    for _ in 0..count {
        let space = rest.iter().position(|b| *b == b' ').ok_or_else(|| {
            ParseError(format!(
                "record too short: {:?}",
                String::from_utf8_lossy(record)
            ))
        })?;
        let field = std::str::from_utf8(&rest[..space]).map_err(|e| ParseError(e.to_string()))?;
        fields.push(field);
        rest = &rest[space + 1..];
    }
    Ok((fields, rest))
}

fn xy(field: &str) -> Result<(char, char), ParseError> {
    let mut chars = field.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some(x), Some(y), None) => Ok((x, y)),
        _ => Err(ParseError(format!("bad XY field {field:?}"))),
    }
}

fn submodule(field: &str) -> Result<Option<Submodule>, ParseError> {
    let bytes = field.as_bytes();
    match bytes.first() {
        Some(b'N') => Ok(None),
        Some(b'S') if bytes.len() == 4 => Ok(Some(Submodule {
            commit_changed: bytes[1] == b'C',
            tracked_changes: bytes[2] == b'M',
            untracked_changes: bytes[3] == b'U',
        })),
        _ => Err(ParseError(format!("bad submodule field {field:?}"))),
    }
}

pub fn parse(output: &[u8]) -> Result<Status, ParseError> {
    let mut status = Status::default();
    let mut records = output.split(|b| *b == 0).peekable();
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        match record[0] {
            b'#' => {
                let line = String::from_utf8_lossy(record);
                let mut parts = line.splitn(3, ' ');
                let _hash = parts.next();
                let key = parts.next().unwrap_or_default();
                let value = parts.next().unwrap_or_default().to_string();
                match key {
                    "branch.oid" => {
                        status.branch.oid = (value != "(initial)").then_some(value);
                    }
                    "branch.head" => {
                        status.branch.head = (value != "(detached)").then_some(value);
                    }
                    "branch.upstream" => status.branch.upstream = Some(value),
                    "branch.ab" => {
                        status.branch.ahead_behind = value.split_once(' ').and_then(|(a, b)| {
                            Some((
                                a.strip_prefix('+')?.parse().ok()?,
                                b.strip_prefix('-')?.parse().ok()?,
                            ))
                        });
                    }
                    _ => {}
                }
            }
            b'1' | b'2' => {
                let renamed = record[0] == b'2';
                let (f, path) = split_fields(record, if renamed { 9 } else { 8 })?;
                let (x, y) = xy(f[1])?;
                let kind = if renamed {
                    let score_field = f[8];
                    let score = score_field
                        .get(1..)
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(|| ParseError(format!("bad rename score {score_field:?}")))?;
                    let orig = records
                        .next()
                        .ok_or_else(|| ParseError("rename record without original path".into()))?;
                    EntryKind::Renamed {
                        orig_path: GitPath(orig.to_vec()),
                        score,
                    }
                } else {
                    EntryKind::Ordinary
                };
                status.entries.push(StatusEntry {
                    kind,
                    index: x,
                    worktree: y,
                    path: GitPath(path.to_vec()),
                    submodule: submodule(f[2])?,
                    mode_head: f[3].into(),
                    mode_index: f[4].into(),
                    mode_worktree: f[5].into(),
                    hash_head: f[6].into(),
                    hash_index: f[7].into(),
                });
            }
            b'u' => {
                let (f, path) = split_fields(record, 10)?;
                let (x, y) = xy(f[1])?;
                status.entries.push(StatusEntry {
                    kind: EntryKind::Unmerged,
                    index: x,
                    worktree: y,
                    path: GitPath(path.to_vec()),
                    submodule: submodule(f[2])?,
                    mode_head: f[3].into(),
                    mode_index: f[4].into(),
                    mode_worktree: f[6].into(),
                    hash_head: f[7].into(),
                    hash_index: f[8].into(),
                });
            }
            b'?' | b'!' => {
                let path = record
                    .get(2..)
                    .ok_or_else(|| ParseError("short untracked record".into()))?;
                let untracked = record[0] == b'?';
                status.entries.push(StatusEntry {
                    kind: if untracked {
                        EntryKind::Untracked
                    } else {
                        EntryKind::Ignored
                    },
                    index: if untracked { '?' } else { '!' },
                    worktree: if untracked { '?' } else { '!' },
                    path: GitPath(path.to_vec()),
                    submodule: None,
                    mode_head: String::new(),
                    mode_index: String::new(),
                    mode_worktree: String::new(),
                    hash_head: String::new(),
                    hash_index: String::new(),
                });
            }
            other => {
                return Err(ParseError(format!(
                    "unknown record type {:?}",
                    other as char
                )));
            }
        }
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z40: &str = "0000000000000000000000000000000000000000";
    const H1: &str = "1111111111111111111111111111111111111111";
    const H2: &str = "2222222222222222222222222222222222222222";

    fn rec(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    }

    #[test]
    fn parses_headers_and_ordinary_entries_with_odd_names() {
        let mut out = Vec::new();
        out.extend(rec("# branch.oid abc123"));
        out.extend(rec("# branch.head main"));
        out.extend(rec(&format!(
            "1 MM N... 100644 100644 100644 {H1} {H2} dir with space/both staged.txt"
        )));
        out.extend(rec(&format!(
            "1 .M N... 100644 100644 100644 {H1} {H1} tab\there\nnewline.txt"
        )));
        out.extend(rec("? untracked dir/new file.txt"));
        let status = parse(&out).unwrap();
        assert_eq!(status.branch.oid.as_deref(), Some("abc123"));
        assert_eq!(status.branch.head.as_deref(), Some("main"));
        assert!(!status.branch.is_unborn());
        assert_eq!(status.entries.len(), 3);
        let both = &status.entries[0];
        assert_eq!((both.index, both.worktree), ('M', 'M'));
        assert_eq!(both.path.display(), "dir with space/both staged.txt");
        assert_eq!(both.path.file_name(), "both staged.txt");
        assert_eq!(status.entries[1].path.0, b"tab\there\nnewline.txt");
        assert_eq!(status.entries[2].kind, EntryKind::Untracked);
        assert_eq!(
            status.entries[2].path.display(),
            "untracked dir/new file.txt"
        );
    }

    #[test]
    fn parses_upstream_and_ahead_behind() {
        let mut out = Vec::new();
        out.extend(rec("# branch.oid abc123"));
        out.extend(rec("# branch.head feature"));
        out.extend(rec("# branch.upstream origin/feature"));
        out.extend(rec("# branch.ab +3 -2"));
        let branch = parse(&out).unwrap().branch;
        assert_eq!(branch.upstream.as_deref(), Some("origin/feature"));
        assert_eq!(branch.ahead_behind, Some((3, 2)));

        // Git prints no `branch.ab` when the upstream branch is gone.
        let mut out = Vec::new();
        out.extend(rec("# branch.head feature"));
        out.extend(rec("# branch.upstream origin/gone"));
        let branch = parse(&out).unwrap().branch;
        assert_eq!(branch.upstream.as_deref(), Some("origin/gone"));
        assert_eq!(branch.ahead_behind, None);

        let branch = parse(&rec("# branch.ab +x -1")).unwrap().branch;
        assert_eq!(branch.ahead_behind, None);
    }

    #[test]
    fn parses_rename_with_original_path_record() {
        let mut out = Vec::new();
        out.extend(rec(&format!(
            "2 RM N... 100644 100644 100644 {H1} {H2} R87 new name.txt"
        )));
        out.extend(rec("old name.txt"));
        out.extend(rec("? after.txt"));
        let status = parse(&out).unwrap();
        assert_eq!(status.entries.len(), 2);
        match &status.entries[0].kind {
            EntryKind::Renamed { orig_path, score } => {
                assert_eq!(orig_path.display(), "old name.txt");
                assert_eq!(*score, 87);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(status.entries[0].path.display(), "new name.txt");
        assert_eq!(status.entries[1].path.display(), "after.txt");
    }

    #[test]
    fn parses_unborn_unmerged_submodule_and_mode_change() {
        let mut out = Vec::new();
        out.extend(rec("# branch.oid (initial)"));
        out.extend(rec("# branch.head (detached)"));
        out.extend(rec(&format!(
            "u UU N... 100644 100644 100644 100644 {H1} {H2} {H1} conflict.txt"
        )));
        out.extend(rec(&format!(
            "1 .M SC.. 160000 160000 160000 {H1} {H1} libs/sub"
        )));
        out.extend(rec(&format!(
            "1 M. N... 100644 100755 100755 {H1} {H1} run.sh"
        )));
        out.extend(rec(&format!(
            "1 A. N... 000000 100644 100644 {Z40} {H2} added.bin"
        )));
        let status = parse(&out).unwrap();
        assert!(status.branch.is_unborn());
        assert_eq!(status.branch.head, None);
        assert_eq!(status.entries[0].kind, EntryKind::Unmerged);
        assert_eq!(status.entries[0].path.display(), "conflict.txt");
        let sub = status.entries[1].submodule.as_ref().unwrap();
        assert!(sub.commit_changed && !sub.tracked_changes && !sub.untracked_changes);
        let mode = &status.entries[2];
        assert_eq!(
            (mode.mode_head.as_str(), mode.mode_index.as_str()),
            ("100644", "100755")
        );
        assert_eq!(mode.hash_head, mode.hash_index);
        assert_eq!(status.entries[3].index, 'A');
    }

    #[test]
    fn preserves_non_utf8_path_bytes() {
        let mut out = format!("1 .M N... 100644 100644 100644 {H1} {H1} caf").into_bytes();
        out.extend([0xE9, b'.', b't', b'x', b't', 0]);
        let status = parse(&out).unwrap();
        assert_eq!(status.entries[0].path.0, b"caf\xE9.txt");
        assert_eq!(status.entries[0].path.display(), "caf\u{FFFD}.txt");
    }

    #[test]
    fn rejects_truncated_records() {
        assert!(parse(b"1 M. N... 100644\0").is_err());
        assert!(
            parse(format!("2 R. N... 100644 100644 100644 {H1} {H2} R100 new").as_bytes()).is_err()
        );
        // An empty score field is an error, not a panic.
        assert!(
            parse(format!("2 R. N... 100644 100644 100644 {H1} {H2}  new\0old\0").as_bytes())
                .is_err()
        );
    }
}
