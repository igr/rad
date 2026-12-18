//! Review categories derived from `git status`.

use super::git::Category;
use super::status::{EntryKind, GitPath, Status, StatusEntry};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Modified,
    Added,
    Deleted,
    Renamed {
        score: u32,
    },
    Copied {
        score: u32,
    },
    TypeChanged,
    /// Only the file mode changed (content hash equal).
    ModeChanged,
    Submodule,
    Untracked,
    Unmerged {
        code: String,
    },
}

impl ChangeKind {
    pub fn letter(&self) -> &'static str {
        match self {
            ChangeKind::Modified => "M",
            ChangeKind::Added => "A",
            ChangeKind::Deleted => "D",
            ChangeKind::Renamed { .. } => "R",
            ChangeKind::Copied { .. } => "C",
            ChangeKind::TypeChanged => "T",
            ChangeKind::ModeChanged => "X",
            ChangeKind::Submodule => "S",
            ChangeKind::Untracked => "U",
            ChangeKind::Unmerged { .. } => "!",
        }
    }

    pub fn describe(&self) -> String {
        match self {
            ChangeKind::Modified => "modified".into(),
            ChangeKind::Added => "added".into(),
            ChangeKind::Deleted => "deleted".into(),
            ChangeKind::Renamed { score } => format!("renamed ({score}% similar)"),
            ChangeKind::Copied { score } => format!("copied ({score}% similar)"),
            ChangeKind::TypeChanged => "type changed".into(),
            ChangeKind::ModeChanged => "mode changed".into(),
            ChangeKind::Submodule => "submodule".into(),
            ChangeKind::Untracked => "untracked".into(),
            ChangeKind::Unmerged { code } => format!("unmerged ({code})"),
        }
    }
}

/// One row in Review. Identity is (worktree, category, path), never just the file name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub category: Category,
    pub path: GitPath,
    pub orig_path: Option<GitPath>,
    pub kind: ChangeKind,
    /// Old and new octal modes when they differ for this comparison.
    pub mode_change: Option<(String, String)>,
    pub submodule_note: Option<String>,
    /// Blob id of the left side (HEAD for Changes), when it is a file blob.
    pub old_blob: Option<String>,
    /// Blob id of the right side when it is not the working file.
    pub new_blob: Option<String>,
    /// Lines added and deleted (`git diff --numstat`); `None` for a binary or untracked file.
    pub lines: Option<(u32, u32)>,
}

impl Change {
    /// A repository inside this one. Git lists it as one untracked path that ends with `/`.
    pub fn is_repository(&self) -> bool {
        self.path.0.ends_with(b"/")
    }
}

/// A blob id usable for a snapshot: not all zeros and not a submodule commit.
pub(crate) fn blob(hash: &str, mode: &str) -> Option<String> {
    let usable = !hash.is_empty() && !hash.bytes().all(|b| b == b'0') && mode != "160000";
    usable.then(|| hash.to_string())
}

/// Old and new octal modes when they differ and the file is on both sides.
pub(crate) fn mode_change(old: &str, new: &str) -> Option<(String, String)> {
    (old != new && old != NO_FILE && new != NO_FILE).then(|| (old.to_string(), new.to_string()))
}

/// The mode of a side that has no file.
const NO_FILE: &str = "000000";

/// What happened to a tracked file from the last commit to the disk, staged or not.
fn kind_of(entry: &StatusEntry) -> ChangeKind {
    let (head, disk) = (&entry.mode_head, &entry.mode_worktree);
    if entry.submodule.is_some() || head == "160000" || entry.mode_index == "160000" {
        return ChangeKind::Submodule;
    }
    match &entry.kind {
        EntryKind::Renamed { score, .. } if entry.index == 'C' || entry.worktree == 'C' => {
            ChangeKind::Copied { score: *score }
        }
        _ if disk == NO_FILE => ChangeKind::Deleted,
        EntryKind::Renamed { score, .. } => ChangeKind::Renamed { score: *score },
        _ if head == NO_FILE => ChangeKind::Added,
        // The first two digits are the type: a file or a symlink.
        _ if head.get(..2) != disk.get(..2) => ChangeKind::TypeChanged,
        // Git knows the content on disk only when it is the staged one.
        _ if head != disk && entry.worktree == '.' && entry.hash_head == entry.hash_index => {
            ChangeKind::ModeChanged
        }
        _ => ChangeKind::Modified,
    }
}

fn submodule_note(entry: &StatusEntry) -> Option<String> {
    let sub = entry.submodule.as_ref()?;
    let mut parts = Vec::new();
    if sub.commit_changed {
        parts.push("checked-out commit differs");
    }
    if sub.tracked_changes {
        parts.push("has modified tracked files");
    }
    if sub.untracked_changes {
        parts.push("has untracked files");
    }
    Some(if parts.is_empty() {
        "submodule entry changed".into()
    } else {
        parts.join(", ")
    })
}

pub fn changes(status: &Status) -> Vec<Change> {
    let mut out = Vec::new();
    for entry in &status.entries {
        match &entry.kind {
            EntryKind::Ignored => {}
            EntryKind::Untracked => out.push(Change {
                category: Category::Untracked,
                path: entry.path.clone(),
                orig_path: None,
                kind: ChangeKind::Untracked,
                mode_change: None,
                submodule_note: None,
                old_blob: None,
                new_blob: None,
                lines: None,
            }),
            EntryKind::Unmerged => out.push(Change {
                category: Category::Conflicted,
                path: entry.path.clone(),
                orig_path: None,
                kind: ChangeKind::Unmerged {
                    code: format!("{}{}", entry.index, entry.worktree),
                },
                mode_change: None,
                submodule_note: None,
                old_blob: None,
                new_blob: None,
                lines: None,
            }),
            EntryKind::Ordinary | EntryKind::Renamed { .. } => {
                let orig_path = match &entry.kind {
                    EntryKind::Renamed { orig_path, .. } => Some(orig_path.clone()),
                    _ => None,
                };
                out.push(Change {
                    category: Category::Changes,
                    path: entry.path.clone(),
                    orig_path,
                    kind: kind_of(entry),
                    mode_change: mode_change(&entry.mode_head, &entry.mode_worktree),
                    submodule_note: submodule_note(entry),
                    old_blob: blob(&entry.hash_head, &entry.mode_head),
                    new_blob: None,
                    lines: None,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}
