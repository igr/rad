//! Lazy file tree: directories are listed only when expanded.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::review::status::{EntryKind, Status};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub enum DirState {
    Loading,
    Loaded(Vec<Entry>),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub depth: usize,
    pub entry: Entry,
    pub expanded: bool,
    /// Set for placeholder rows such as "Loading…" or an error.
    pub note: Option<String>,
}

pub struct FileTree {
    pub root: PathBuf,
    pub dirs: HashMap<PathBuf, DirState>,
    pub expanded: BTreeSet<PathBuf>,
    pub selected: Option<PathBuf>,
    /// Listed folders that must be read again; their old entries stay visible meanwhile.
    stale: HashSet<PathBuf>,
    /// Folders being read now.
    loading: HashSet<PathBuf>,
}

const HIDDEN_NAMES: &[&str] = &[".git", ".DS_Store"];

/// How Git sees a file, for its color in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitState {
    /// Untracked, or added to the index.
    New,
    /// Changed, renamed or with another type.
    Modified,
    /// Unmerged.
    Conflict,
}

/// The Git state of each changed file that exists, by absolute path.
pub fn git_states(status: &Status, worktree: &Path) -> HashMap<PathBuf, GitState> {
    let mut states = HashMap::new();
    for entry in &status.entries {
        if entry.index == 'D' || entry.worktree == 'D' {
            continue;
        }
        let state = match entry.kind {
            EntryKind::Untracked => GitState::New,
            EntryKind::Unmerged => GitState::Conflict,
            EntryKind::Ignored => continue,
            EntryKind::Renamed { .. } => GitState::Modified,
            EntryKind::Ordinary if entry.index == 'A' => GitState::New,
            EntryKind::Ordinary => GitState::Modified,
        };
        states.insert(worktree.join(entry.path.as_path()), state);
    }
    states
}

/// Lists one directory: folders first, then files, case-insensitive.
pub fn list_dir(dir: &Path) -> Result<Vec<Entry>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if HIDDEN_NAMES.contains(&name.as_str()) {
                return None;
            }
            let path = e.path();
            let is_dir = std::fs::metadata(&path)
                .map(|m| m.is_dir())
                .unwrap_or(false);
            Some(Entry { name, path, is_dir })
        })
        .collect();
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

impl FileTree {
    pub fn new(root: PathBuf, expanded: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut tree = Self {
            expanded: BTreeSet::new(),
            dirs: HashMap::new(),
            selected: None,
            root: root.clone(),
            stale: HashSet::new(),
            loading: HashSet::new(),
        };
        tree.expanded.insert(root.clone());
        for rel in expanded {
            tree.expanded.insert(root.join(rel));
        }
        tree
    }

    /// Visible expanded directories (or the root) that are not listed yet or are stale.
    pub fn dirs_to_load(&self) -> Vec<PathBuf> {
        self.expanded
            .iter()
            .filter(|d| {
                (!self.dirs.contains_key(*d) || self.stale.contains(*d))
                    && !self.loading.contains(*d)
                    && self.is_visible_dir(d)
            })
            .cloned()
            .collect()
    }

    pub fn start_loading(&mut self, dir: &Path) {
        self.loading.insert(dir.to_path_buf());
        self.dirs
            .entry(dir.to_path_buf())
            .or_insert(DirState::Loading);
    }

    pub fn finish_loading(&mut self, dir: PathBuf, result: Result<Vec<Entry>, String>) {
        self.loading.remove(&dir);
        self.stale.remove(&dir);
        self.dirs.insert(
            dir,
            match result {
                Ok(e) => DirState::Loaded(e),
                Err(e) => DirState::Failed(e),
            },
        );
    }

    fn is_visible_dir(&self, dir: &Path) -> bool {
        if dir == self.root {
            return true;
        }
        let mut cur = dir.parent();
        while let Some(p) = cur {
            if p == self.root {
                return true;
            }
            if !self.expanded.contains(p) {
                return false;
            }
            cur = p.parent();
        }
        false
    }

    pub fn toggle(&mut self, dir: &Path) {
        if !self.expanded.remove(dir) {
            self.expanded.insert(dir.to_path_buf());
        }
    }

    /// Expands every ancestor of `path` so it becomes visible.
    pub fn reveal(&mut self, path: &Path) {
        let mut cur = path.parent();
        while let Some(p) = cur {
            if !p.starts_with(&self.root) {
                break;
            }
            self.expanded.insert(p.to_path_buf());
            if p == self.root {
                break;
            }
            cur = p.parent();
        }
        self.selected = Some(path.to_path_buf());
    }

    /// Marks listed directories that contain changed paths as stale so they reload.
    /// Returns true when something needs reloading.
    pub fn invalidate(&mut self, changed: &[PathBuf], all: bool) -> bool {
        let before = self.stale.len();
        for dir in self.dirs.keys() {
            if all
                || changed
                    .iter()
                    .any(|c| c.parent() == Some(dir.as_path()) || c == dir)
            {
                self.stale.insert(dir.clone());
            }
        }
        self.stale.len() != before
    }

    pub fn expanded_relative(&self) -> Vec<PathBuf> {
        self.expanded
            .iter()
            .filter(|p| **p != self.root)
            .filter_map(|p| p.strip_prefix(&self.root).ok().map(Path::to_path_buf))
            .collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.push_rows(&self.root, 0, &mut rows);
        rows
    }

    fn push_rows(&self, dir: &Path, depth: usize, rows: &mut Vec<Row>) {
        match self.dirs.get(dir) {
            None | Some(DirState::Loading) => rows.push(Row {
                depth,
                entry: Entry {
                    name: String::new(),
                    path: dir.join("\u{0}loading"),
                    is_dir: false,
                },
                expanded: false,
                note: Some("Loading…".into()),
            }),
            Some(DirState::Failed(e)) => rows.push(Row {
                depth,
                entry: Entry {
                    name: String::new(),
                    path: dir.join("\u{0}error"),
                    is_dir: false,
                },
                expanded: false,
                note: Some(format!("Cannot list folder: {e}")),
            }),
            Some(DirState::Loaded(entries)) => {
                for e in entries {
                    let expanded = e.is_dir && self.expanded.contains(&e.path);
                    rows.push(Row {
                        depth,
                        entry: e.clone(),
                        expanded,
                        note: None,
                    });
                    if expanded {
                        self.push_rows(&e.path, depth + 1, rows);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_states_mark_new_changed_and_conflicted_files() {
        let h = "1111111111111111111111111111111111111111";
        let z = "0000000000000000000000000000000000000000";
        let records = [
            format!("1 .M N... 100644 100644 100644 {h} {h} src/changed.rs"),
            format!("1 A. N... 000000 100644 100644 {z} {h} src/added.rs"),
            format!("1 AM N... 000000 100644 100644 {z} {h} src/added then changed.rs"),
            "? notes/new.md".to_string(),
            format!("2 R. N... 100644 100644 100644 {h} {h} R100 src/renamed.rs"),
            "src/old.rs".to_string(),
            format!("u UU N... 100644 100644 100644 100644 {h} {h} {h} conflict.txt"),
            format!("1 D. N... 100644 000000 000000 {h} {z} gone.rs"),
            format!("1 .D N... 100644 100644 000000 {h} {h} removed.rs"),
        ];
        let mut out = Vec::new();
        for r in &records {
            out.extend_from_slice(r.as_bytes());
            out.push(0);
        }
        let status = crate::review::status::parse(&out).unwrap();
        let states = git_states(&status, Path::new("/w"));
        let at = |p: &str| states.get(Path::new(p)).copied();
        assert_eq!(at("/w/src/changed.rs"), Some(GitState::Modified));
        assert_eq!(at("/w/src/added.rs"), Some(GitState::New));
        assert_eq!(at("/w/src/added then changed.rs"), Some(GitState::New));
        assert_eq!(at("/w/notes/new.md"), Some(GitState::New));
        assert_eq!(at("/w/src/renamed.rs"), Some(GitState::Modified));
        assert_eq!(at("/w/conflict.txt"), Some(GitState::Conflict));
        assert_eq!(at("/w/gone.rs"), None, "deleted files are not in the tree");
        assert_eq!(at("/w/removed.rs"), None);
        assert_eq!(states.len(), 6);
    }

    #[test]
    fn lists_lazily_and_flattens_expanded_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("src/main")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("b.txt"), "").unwrap();
        std::fs::write(root.join("A.txt"), "").unwrap();
        std::fs::write(root.join("src/main/X.java"), "").unwrap();
        let mut tree = FileTree::new(root.clone(), []);
        assert_eq!(tree.dirs_to_load(), vec![root.clone()]);
        tree.dirs
            .insert(root.clone(), DirState::Loaded(list_dir(&root).unwrap()));
        let names: Vec<String> = tree.rows().iter().map(|r| r.entry.name.clone()).collect();
        assert_eq!(names, ["src", "A.txt", "b.txt"]);
        tree.toggle(&root.join("src"));
        assert_eq!(tree.dirs_to_load(), vec![root.join("src")]);
        tree.reveal(&root.join("src/main/X.java"));
        let mut loads = tree.dirs_to_load();
        loads.sort();
        assert_eq!(loads, vec![root.join("src"), root.join("src/main")]);
        for d in loads {
            let entries = list_dir(&d).unwrap();
            tree.dirs.insert(d, DirState::Loaded(entries));
        }
        let rows = tree.rows();
        assert_eq!(
            rows.iter().map(|r| r.depth).collect::<Vec<_>>(),
            [0, 1, 2, 0, 0]
        );
        assert_eq!(
            tree.expanded_relative(),
            vec![PathBuf::from("src"), PathBuf::from("src/main")]
        );
        let before = tree.rows().len();
        assert!(tree.invalidate(&[root.join("src/main/New.java")], false));
        // The stale folder reloads, but its old entries stay visible meanwhile (no flash).
        assert_eq!(tree.dirs_to_load(), vec![root.join("src/main")]);
        assert_eq!(tree.rows().len(), before);
        tree.start_loading(&root.join("src/main"));
        assert!(
            tree.dirs_to_load().is_empty(),
            "a folder is not loaded twice at once"
        );
        tree.finish_loading(
            root.join("src/main"),
            Ok(list_dir(&root.join("src/main")).unwrap()),
        );
        assert!(tree.dirs_to_load().is_empty());
        tree.invalidate(&[], true);
        assert_eq!(tree.rows().len(), before);
        assert_eq!(tree.dirs_to_load().len(), 3);
    }
}
