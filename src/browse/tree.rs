//! Lazy file tree: directories are listed only when expanded.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::config::TreeOptions;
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
    /// What the row's name leads to: the entry, or the last folder of a compact row. The row's
    /// menu and a drag of it are for this path.
    pub target: PathBuf,
    pub expanded: bool,
    /// Set for placeholder rows such as "Loading…" or an error.
    pub note: Option<String>,
}

/// The most folders one compact row joins. It also ends a loop of folder links.
pub const MAX_CHAIN: usize = 16;

/// Folders of build output, at any depth. Not `bin`: a Rust project keeps code in `src/bin`.
pub const BUILD_FOLDERS: [&str; 7] = [
    "target",
    "build",
    "out",
    "dist",
    "node_modules",
    ".gradle",
    ".kotlin",
];

pub struct FileTree {
    pub root: PathBuf,
    pub dirs: HashMap<PathBuf, DirState>,
    pub expanded: BTreeSet<PathBuf>,
    pub selected: Option<PathBuf>,
    /// Compact rows, and which entries the tree shows.
    pub options: TreeOptions,
    /// Listed folders that must be read again; their old entries stay visible meanwhile.
    stale: HashSet<PathBuf>,
    /// Folders being read now.
    loading: HashSet<PathBuf>,
    /// The file `locate` waits to show, until `located_row` gives its row.
    locating: Option<PathBuf>,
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
            EntryKind::Ordinary if entry.index == 'A' => GitState::New,
            EntryKind::Renamed { .. } | EntryKind::Ordinary => GitState::Modified,
        };
        states.insert(worktree.join(entry.path.as_path()), state);
    }
    states
}

/// The changed files of `states` in `root`, as `list_dir` would list each folder that leads to
/// them. A folder that Git reports, such as a submodule or a repository inside the project, is no
/// file.
pub fn changed_dirs(
    root: &Path,
    states: &HashMap<PathBuf, GitState>,
) -> HashMap<PathBuf, Vec<Entry>> {
    let entry = |path: &Path, is_dir| Entry {
        name: (path.file_name().unwrap_or_default())
            .to_string_lossy()
            .into_owned(),
        path: path.to_path_buf(),
        is_dir,
    };
    let mut dirs: HashMap<PathBuf, Vec<Entry>> = HashMap::from([(root.to_path_buf(), Vec::new())]);
    for file in states.keys() {
        if !file.starts_with(root) || !file.is_file() {
            continue;
        }
        let mut child = entry(file, false);
        if HIDDEN_NAMES.contains(&child.name.as_str()) {
            continue;
        }
        while let Some(dir) = child.path.parent().map(Path::to_path_buf) {
            let known = dirs.contains_key(&dir);
            let folder = entry(&dir, true);
            dirs.entry(dir).or_default().push(child);
            if known {
                break;
            }
            child = folder;
        }
    }
    dirs.values_mut().for_each(|entries| sort(entries));
    dirs
}

/// New File… and New Folder… of the file tree: makes the file or folder `name` in `folder`, and
/// the folders that a name with `/` needs. Gives its path, or the note to show.
pub fn create_entry(folder: &Path, name: &str, is_dir: bool) -> Result<PathBuf, String> {
    if name
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(format!("“{name}” is not a name of a file or a folder."));
    }
    let path = folder.join(name);
    let note = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("“{name}” already exists."),
        _ => format!("Could not make “{name}”: {e}"),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(note)?;
    }
    if is_dir {
        std::fs::create_dir(&path).map_err(note)?;
    } else {
        std::fs::File::create_new(&path).map_err(note)?;
    }
    Ok(path)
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
    sort(&mut entries);
    Ok(entries)
}

/// Folders first, then files, case-insensitive.
fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

impl FileTree {
    pub fn new(
        root: PathBuf,
        expanded: impl IntoIterator<Item = PathBuf>,
        options: TreeOptions,
    ) -> Self {
        let mut tree = Self {
            expanded: BTreeSet::new(),
            dirs: HashMap::new(),
            selected: None,
            options,
            root: root.clone(),
            stale: HashSet::new(),
            loading: HashSet::new(),
            locating: None,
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
            dir.clone(),
            match result {
                Ok(e) => DirState::Loaded(e),
                Err(e) => DirState::Failed(e),
            },
        );
        self.open_chains();
    }

    /// Takes the folders of `changed_dirs` in place of the old ones. A folder that was not there
    /// opens; the others stay open or closed.
    pub fn set_changed(&mut self, dirs: HashMap<PathBuf, Vec<Entry>>) {
        let new = dirs.keys().filter(|d| !self.dirs.contains_key(*d));
        self.expanded.extend(new.cloned());
        self.dirs = (dirs.into_iter())
            .map(|(dir, entries)| (dir, DirState::Loaded(entries)))
            .collect();
        self.open_chains();
    }

    /// Opens every folder that is read.
    pub fn open_all(&mut self) {
        self.expanded.extend(self.dirs.keys().cloned());
    }

    /// Whether the folder of `path` is read and has it.
    pub fn lists(&self, path: &Path) -> bool {
        match path.parent().and_then(|dir| self.dirs.get(dir)) {
            Some(DirState::Loaded(entries)) => entries.iter().any(|e| e.path == path),
            _ => false,
        }
    }

    /// Takes new options. Compact rows on opens the rest of each open chain that is already
    /// read; off keeps the chains' folders open, as normal rows.
    pub fn set_options(&mut self, options: TreeOptions) {
        self.options = options;
        self.open_chains();
    }

    /// With `compact`, opens the next folder of each open folder whose only entry is a folder,
    /// until nothing changes. So every folder of an open row is open, also when a read makes a
    /// chain longer through folders that were read before.
    fn open_chains(&mut self) {
        if !self.options.compact_folders {
            return;
        }
        loop {
            let open: Vec<PathBuf> = self.expanded.iter().cloned().collect();
            let mut opened = false;
            for dir in &open {
                opened |= self.open_next(dir);
            }
            if !opened {
                break;
            }
        }
    }

    /// With `compact`, an open folder whose only entry is a folder opens that folder too, so a
    /// chain opens with one click. Returns true when it opened one.
    fn open_next(&mut self, dir: &Path) -> bool {
        if !self.options.compact_folders
            || dir == self.root
            || !self.expanded.contains(dir)
            || self.row_position(dir) >= MAX_CHAIN
        {
            return false;
        }
        match self.only_folder(dir).map(|e| e.path.clone()) {
            Some(next) => self.expanded.insert(next),
            None => false,
        }
    }

    /// The only entry that a read folder shows, when it is a folder.
    fn only_folder(&self, dir: &Path) -> Option<&Entry> {
        let Some(DirState::Loaded(entries)) = self.dirs.get(dir) else {
            return None;
        };
        let mut shown = entries.iter().filter(|e| !self.hides(&e.name, e.is_dir));
        match (shown.next(), shown.next()) {
            (Some(only), None) if only.is_dir => Some(only),
            _ => None,
        }
    }

    /// Whether the tree hides an entry: `.git` and `.DS_Store` always, the others by the options.
    fn hides(&self, name: &str, is_dir: bool) -> bool {
        HIDDEN_NAMES.contains(&name)
            || (!self.options.show_hidden_files && name.starts_with('.'))
            || (!self.options.show_build_folders && is_dir && BUILD_FOLDERS.contains(&name))
    }

    /// Whether the tree shows each part of `path` below the root: its folders, and its last part
    /// as a folder or a file. The root itself shows; a path outside it does not.
    fn shows_path(&self, path: &Path, is_dir: bool) -> bool {
        let Ok(rel) = path.strip_prefix(&self.root) else {
            return false;
        };
        let mut parts = rel.iter().peekable();
        while let Some(name) = parts.next() {
            let folder = is_dir || parts.peek().is_some();
            if self.hides(&name.to_string_lossy(), folder) {
                return false;
            }
        }
        true
    }

    /// Whether the file at `path` can have a row: it is in the project, and the options show it
    /// and its folders.
    pub fn shows_file(&self, path: &Path) -> bool {
        self.shows_path(path, false)
    }

    /// The folders of the row that starts at `head`: with `compact`, each read folder whose only
    /// entry is a folder adds that folder, up to `MAX_CHAIN` folders.
    fn chain(&self, head: &Path) -> Vec<PathBuf> {
        let mut chain = vec![head.to_path_buf()];
        while self.options.compact_folders && chain.len() < MAX_CHAIN {
            match self.only_folder(chain.last().expect("a chain has a head")) {
                Some(next) => chain.push(next.path.clone()),
                None => break,
            }
        }
        chain
    }

    /// The place of `dir` in its compact row: 1 for the first folder. A run of more than
    /// `MAX_CHAIN` folders goes on in a new row, as `chain` cuts it. The root's only folder starts
    /// a row: the root has no row.
    fn row_position(&self, dir: &Path) -> usize {
        let mut run = 1;
        let mut cur = dir;
        while let Some(parent) = cur.parent() {
            if parent == self.root || self.only_folder(parent).is_none_or(|e| e.path != cur) {
                break;
            }
            run += 1;
            cur = parent;
        }
        (run - 1) % MAX_CHAIN + 1
    }

    fn is_visible_dir(&self, dir: &Path) -> bool {
        if !self.shows_path(dir, true) {
            return false;
        }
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

    /// Opens or closes the row of `dir`: with `compact`, all folders of its chain.
    pub fn toggle(&mut self, dir: &Path) {
        let chain = self.chain(dir);
        if self.expanded.contains(dir) {
            for d in &chain {
                self.expanded.remove(d);
            }
        } else {
            self.expanded.extend(chain);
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

    /// Reveals `path` and waits for its row, so the tree can scroll to it (see `located_row`).
    pub fn locate(&mut self, path: &Path) {
        self.reveal(path);
        self.locating = Some(path.to_path_buf());
    }

    /// The row of the file that `locate` waits for, once the folders above it are read. The tree
    /// stops waiting then, and also when all folders are read and the file has no row.
    pub fn located_row(&mut self) -> Option<usize> {
        let path = self.locating.clone()?;
        let row = self.rows().iter().position(|r| r.entry.path == path);
        if row.is_some() || (self.loading.is_empty() && self.dirs_to_load().is_empty()) {
            self.locating = None;
        }
        row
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
                target: dir.to_path_buf(),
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
                target: dir.to_path_buf(),
                expanded: false,
                note: Some(format!("Cannot list folder: {e}")),
            }),
            Some(DirState::Loaded(entries)) => {
                for e in entries.iter().filter(|e| !self.hides(&e.name, e.is_dir)) {
                    if !e.is_dir {
                        rows.push(Row {
                            depth,
                            entry: e.clone(),
                            target: e.path.clone(),
                            expanded: false,
                            note: None,
                        });
                        continue;
                    }
                    // A compact row: the head's path, the joined names, the last folder's entries.
                    let chain = self.chain(&e.path);
                    let name = chain
                        .iter()
                        .map(|d| {
                            d.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                        .join("/");
                    let expanded = self.expanded.contains(&e.path);
                    let last = chain.last().expect("a chain has a head");
                    rows.push(Row {
                        depth,
                        entry: Entry {
                            name,
                            path: e.path.clone(),
                            is_dir: true,
                        },
                        target: last.clone(),
                        expanded,
                        note: None,
                    });
                    if expanded {
                        self.push_rows(last, depth + 1, rows);
                    }
                }
            }
        }
    }
}

/// The file after (`forward`) or before `current` among the file rows of `rows`, or `None` at an
/// end. Without `current` among them: the first or the last file.
pub fn step_file(rows: &[Row], current: Option<&Path>, forward: bool) -> Option<PathBuf> {
    let files: Vec<&Path> = rows
        .iter()
        .filter(|r| !r.entry.is_dir && r.note.is_none())
        .map(|r| r.entry.path.as_path())
        .collect();
    let at = current.and_then(|c| files.iter().position(|f| *f == c));
    let next = match (at, forward) {
        (Some(ix), true) => files.get(ix + 1),
        (Some(ix), false) => ix.checked_sub(1).and_then(|ix| files.get(ix)),
        (None, true) => files.first(),
        (None, false) => files.last(),
    };
    next.map(|f| f.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_entry_gets_the_folders_its_name_needs() {
        let dir = tempfile::tempdir().unwrap();
        let file = create_entry(dir.path(), "notes/todo.md", false).unwrap();
        assert_eq!(file, dir.path().join("notes/todo.md"));
        assert!(file.is_file());
        let folder = create_entry(dir.path(), "src/new", true).unwrap();
        assert!(folder.is_dir());
        assert_eq!(
            create_entry(dir.path(), "notes/todo.md", false),
            Err("“notes/todo.md” already exists.".to_string())
        );
        for name in ["../x", "a//b", "/x", "a/", "./x", "a/../b"] {
            assert_eq!(
                create_entry(dir.path(), name, false),
                Err(format!("“{name}” is not a name of a file or a folder.")),
            );
        }
        assert!(!dir.path().join("a").exists());
    }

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
        let mut tree = FileTree::new(root.clone(), [], showing(true, true));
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

    fn write(root: &Path, rel: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn folder(files: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            write(dir.path(), f);
        }
        let root = dir.path().to_path_buf();
        (dir, root)
    }

    /// Fixture F of the plan.
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        folder(&[
            "README.md",
            "src/main/java/Main.java",
            "src/main/java/com/acme/App.java",
        ])
    }

    /// Reads every folder the tree waits for, until none is left.
    fn load_all(tree: &mut FileTree) {
        for _ in 0..100 {
            let dirs = tree.dirs_to_load();
            if dirs.is_empty() {
                return;
            }
            for d in dirs {
                let listing = list_dir(&d);
                tree.finish_loading(d, listing);
            }
        }
        panic!("the tree kept loading");
    }

    /// Each row as (name or note, depth, expanded).
    fn shown(tree: &FileTree) -> Vec<(String, usize, bool)> {
        tree.rows()
            .into_iter()
            .map(|r| (r.note.unwrap_or(r.entry.name), r.depth, r.expanded))
            .collect()
    }

    fn row(name: &str, depth: usize, expanded: bool) -> (String, usize, bool) {
        (name.into(), depth, expanded)
    }

    /// The default options with compact rows on or off.
    fn compact(on: bool) -> TreeOptions {
        TreeOptions {
            compact_folders: on,
            ..TreeOptions::default()
        }
    }

    /// A tree of `root`, read as far as it is open.
    fn tree_of(root: &Path, on: bool) -> FileTree {
        let mut tree = FileTree::new(root.to_path_buf(), [], compact(on));
        load_all(&mut tree);
        tree
    }

    /// The fixture with `src` opened and read.
    fn src_open(compact: bool) -> (tempfile::TempDir, PathBuf, FileTree) {
        let (dir, root) = fixture();
        let mut tree = tree_of(&root, compact);
        tree.toggle(&root.join("src"));
        load_all(&mut tree);
        (dir, root, tree)
    }

    /// `files` of `root` as Git reports them, all modified.
    fn changed_in(root: &Path, files: &[&str]) -> HashMap<PathBuf, GitState> {
        (files.iter().map(|f| (root.join(f), GitState::Modified))).collect()
    }

    /// The tree of the changed files `files` of `root`.
    fn changed_tree(root: &Path, files: &[&str], on: bool) -> FileTree {
        let mut tree = FileTree::new(root.to_path_buf(), [], compact(on));
        tree.set_changed(changed_dirs(root, &changed_in(root, files)));
        tree
    }

    #[test]
    fn changed_files_show_with_their_folders_open() {
        let (_dir, root) = folder(&[
            "a.txt",
            "README.md",
            "docs/guide.md",
            "src/main/Other.java",
            "src/main/java/App.java",
            "src/main/java/Main.java",
        ]);
        let files = ["a.txt", "docs/guide.md", "src/main/java/App.java"];
        assert_eq!(
            shown(&changed_tree(&root, &files, false)),
            [
                row("docs", 0, true),
                row("guide.md", 1, false),
                row("src", 0, true),
                row("main", 1, true),
                row("java", 2, true),
                row("App.java", 3, false),
                row("a.txt", 0, false),
            ]
        );
        assert_eq!(
            shown(&changed_tree(&root, &files, true)),
            [
                row("docs", 0, true),
                row("guide.md", 1, false),
                row("src/main/java", 0, true),
                row("App.java", 1, false),
                row("a.txt", 0, false),
            ]
        );
    }

    #[test]
    fn only_changed_files_of_the_project_on_disk_show() {
        let (_dir, checkout) = folder(&[
            "app/a.txt",
            "app/.DS_Store",
            "app/nested/in.txt",
            "other/b.txt",
        ]);
        let root = checkout.join("app");
        // A repository inside the project is a folder, which Git reports with a slash.
        let states = changed_in(
            &checkout,
            &[
                "app/a.txt",
                "app/.DS_Store",
                "app/nested/",
                "app/gone.txt",
                "other/b.txt",
            ],
        );
        let mut tree = FileTree::new(root.clone(), [], compact(true));
        tree.set_changed(changed_dirs(&root, &states));
        assert_eq!(shown(&tree), [row("a.txt", 0, false)]);
        assert!(tree.lists(&root.join("a.txt")));
        assert!(!tree.lists(&root.join("gone.txt")));
    }

    #[test]
    fn the_changed_files_wait_for_git_and_can_be_none() {
        let (_dir, root) = folder(&["a.txt"]);
        let mut tree = FileTree::new(root.clone(), [], compact(true));
        assert_eq!(shown(&tree), [row("Loading…", 0, false)]);
        tree.finish_loading(root.clone(), Err("git status failed".into()));
        assert_eq!(shown(&tree).len(), 1);
        tree.set_changed(changed_dirs(&root, &HashMap::new()));
        assert_eq!(shown(&tree), []);
    }

    #[test]
    fn a_closed_folder_of_changed_files_stays_closed_and_a_new_one_opens() {
        let (_dir, root) = folder(&["docs/a.md", "docs/b.md", "src/a.rs"]);
        let mut tree = changed_tree(&root, &["docs/a.md"], true);
        tree.toggle(&root.join("docs"));
        let more = changed_in(&root, &["docs/a.md", "docs/b.md", "src/a.rs"]);
        tree.set_changed(changed_dirs(&root, &more));
        assert_eq!(
            shown(&tree),
            [
                row("docs", 0, false),
                row("src", 0, true),
                row("a.rs", 1, false),
            ]
        );
        tree.open_all();
        assert_eq!(shown(&tree)[0], row("docs", 0, true));
    }

    #[test]
    fn a_chain_of_single_folders_is_one_row() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, true);
        // Before the first click "src" is not read, so it shows its own name.
        assert_eq!(
            shown(&tree),
            [row("src", 0, false), row("README.md", 0, false)]
        );
        tree.toggle(&root.join("src"));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("src/main/java", 0, true),
                row("com", 1, false),
                row("Main.java", 1, false),
                row("README.md", 0, false)
            ]
        );
        assert_eq!(tree.rows()[0].entry.path, root.join("src"));
    }

    #[test]
    fn a_compact_row_stands_for_its_last_folder() {
        let (_dir, root, mut tree) = src_open(true);
        let targets = |tree: &FileTree| -> Vec<PathBuf> {
            tree.rows().into_iter().map(|r| r.target).collect()
        };
        let java = root.join("src/main/java");
        let inside = [java.join("com"), java.join("Main.java")];
        let readme = root.join("README.md");
        assert_eq!(targets(&tree)[0], java);
        assert_eq!(targets(&tree)[1..3], inside);
        assert_eq!(targets(&tree)[3], readme);
        // Closed, the row keeps its name, so it still stands for the last folder.
        tree.toggle(&root.join("src"));
        assert_eq!(targets(&tree), [java, readme]);
    }

    #[test]
    fn one_click_closes_a_chain_and_keeps_its_name() {
        let (_dir, root, mut tree) = src_open(true);
        tree.toggle(&root.join("src"));
        assert_eq!(
            shown(&tree),
            [row("src/main/java", 0, false), row("README.md", 0, false)]
        );
        assert!(tree.expanded_relative().is_empty());
        tree.toggle(&root.join("src"));
        assert!(
            tree.dirs_to_load().is_empty(),
            "the chain is known, nothing to read"
        );
        assert_eq!(shown(&tree)[0], row("src/main/java", 0, true));
        assert_eq!(
            tree.expanded_relative(),
            [
                PathBuf::from("src"),
                PathBuf::from("src/main"),
                PathBuf::from("src/main/java")
            ]
        );
    }

    #[test]
    fn a_chain_stops_at_a_folder_with_a_file_or_two_folders() {
        let (_dir, root) = folder(&["a/b/c/x.txt", "a/b/d/y.txt", "e/f.txt", "e/g/h.txt"]);
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("a"));
        tree.toggle(&root.join("e"));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("a/b", 0, true),
                row("c", 1, false),
                row("d", 1, false),
                row("e", 0, true),
                row("g", 1, false),
                row("f.txt", 1, false)
            ]
        );
    }

    #[test]
    fn hidden_names_do_not_break_a_chain() {
        let (_dir, root) = folder(&["src/.DS_Store", "src/main/x.txt"]);
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("src"));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [row("src/main", 0, true), row("x.txt", 1, false)]
        );
    }

    #[test]
    fn without_compact_the_tree_is_as_before() {
        let (_dir, _root, tree) = src_open(false);
        assert_eq!(
            shown(&tree),
            [
                row("src", 0, true),
                row("main", 1, false),
                row("README.md", 0, false)
            ]
        );
    }

    #[test]
    fn the_roots_only_folder_stays_closed() {
        let (_dir, root) = folder(&["src/main/x.txt"]);
        std::fs::create_dir(root.join(".git")).unwrap();
        let tree = tree_of(&root, true);
        assert_eq!(shown(&tree), [row("src", 0, false)]);
        assert!(tree.dirs_to_load().is_empty());
    }

    #[test]
    fn revealing_a_file_in_a_chain_shows_it() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, true);
        let file = root.join("src/main/java/com/acme/App.java");
        tree.reveal(&file);
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("src/main/java", 0, true),
                row("com/acme", 1, true),
                row("App.java", 2, false),
                row("Main.java", 1, false),
                row("README.md", 0, false)
            ]
        );
        assert_eq!(tree.selected, Some(file));
    }

    #[test]
    fn a_located_file_gets_its_row_once_the_folders_above_it_are_read() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, true);
        let file = root.join("src/main/java/com/acme/App.java");
        tree.locate(&file);
        assert_eq!(tree.located_row(), None, "its folders are not read yet");
        load_all(&mut tree);
        assert_eq!(tree.rows()[2].entry.path, file);
        assert_eq!(tree.located_row(), Some(2));
        assert_eq!(tree.located_row(), None, "the row is given once");
        assert_eq!(tree.selected, Some(file));
    }

    #[test]
    fn a_located_file_that_shows_gets_its_row_at_once() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, false);
        tree.locate(&root.join("README.md"));
        assert_eq!(tree.located_row(), Some(1));
    }

    #[test]
    fn a_located_file_without_a_row_is_not_awaited_after_its_folders_are_read() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, false);
        let file = root.join("src/new.txt");
        tree.locate(&file);
        load_all(&mut tree);
        assert_eq!(tree.located_row(), None);
        write(&root, "src/new.txt");
        assert!(tree.invalidate(std::slice::from_ref(&file), false));
        load_all(&mut tree);
        assert!(tree.rows().iter().any(|r| r.entry.path == file));
        assert_eq!(
            tree.located_row(),
            None,
            "a file that shows later does not move the tree"
        );
    }

    #[test]
    fn a_chain_splits_when_a_file_appears() {
        let (_dir, root, mut tree) = src_open(true);
        write(&root, "src/main/notes.txt");
        assert!(tree.invalidate(&[root.join("src/main/notes.txt")], false));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("src/main", 0, true),
                row("java", 1, true),
                row("com", 2, false),
                row("Main.java", 2, false),
                row("notes.txt", 1, false),
                row("README.md", 0, false)
            ]
        );
    }

    #[test]
    fn turning_compact_on_opens_the_rest_of_an_open_chain() {
        let (_dir, _root, mut tree) = src_open(false);
        tree.set_options(compact(true));
        load_all(&mut tree);
        assert_eq!(shown(&tree)[0], row("src/main/java", 0, true));
    }

    #[test]
    fn turning_compact_off_keeps_the_chain_open() {
        let (_dir, _root, mut tree) = src_open(true);
        tree.set_options(compact(false));
        assert_eq!(
            shown(&tree),
            [
                row("src", 0, true),
                row("main", 1, true),
                row("java", 2, true),
                row("com", 3, false),
                row("Main.java", 3, false),
                row("README.md", 0, false)
            ]
        );
    }

    #[test]
    fn a_failed_folder_ends_the_chain() {
        let (_dir, root) = fixture();
        let mut tree = tree_of(&root, true);
        let src = root.join("src");
        tree.toggle(&src);
        tree.finish_loading(src.clone(), list_dir(&src));
        tree.finish_loading(src.join("main"), Err("denied".into()));
        assert_eq!(
            shown(&tree),
            [
                row("src/main", 0, true),
                row("Cannot list folder: denied", 1, false),
                row("README.md", 0, false)
            ]
        );
        assert!(tree.dirs_to_load().is_empty());
    }

    #[test]
    fn a_chain_that_grows_after_a_change_opens_all_its_read_folders() {
        let (_dir, root) = folder(&["a/x.txt", "a/b/c/y.txt", "a/b/c/d/z.txt"]);
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("a"));
        load_all(&mut tree);
        tree.toggle(&root.join("a/b"));
        load_all(&mut tree);
        tree.toggle(&root.join("a/b"));
        // An agent deletes the file, so "a" now holds only "b".
        std::fs::remove_file(root.join("a/x.txt")).unwrap();
        assert!(tree.invalidate(&[root.join("a/x.txt")], false));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("a/b/c", 0, true),
                row("d", 1, false),
                row("y.txt", 1, false)
            ]
        );
        // Every folder of the open row is open, so its subfolders load.
        tree.toggle(&root.join("a/b/c/d"));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree)[1..],
            [
                row("d", 1, true),
                row("z.txt", 2, false),
                row("y.txt", 1, false)
            ]
        );
    }

    #[test]
    fn folders_read_before_the_option_was_on_open_after_a_change() {
        let (_dir, root) = folder(&["a/x.txt", "a/b/c/y.txt"]);
        let mut tree = tree_of(&root, false);
        tree.toggle(&root.join("a"));
        load_all(&mut tree);
        tree.toggle(&root.join("a/b"));
        load_all(&mut tree);
        tree.toggle(&root.join("a/b"));
        tree.set_options(compact(true));
        std::fs::remove_file(root.join("a/x.txt")).unwrap();
        assert!(tree.invalidate(&[root.join("a/x.txt")], false));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [row("a/b/c", 0, true), row("y.txt", 1, false)]
        );
    }

    #[test]
    fn a_long_chain_that_splits_opens_the_folders_of_its_new_row() {
        let names: Vec<String> = (1..=20).map(|i| format!("f{i:02}")).collect();
        let (_dir, root) = folder(&[&format!("{}/x.txt", names.join("/"))]);
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("f01"));
        load_all(&mut tree);
        let new = format!("{}/new.txt", names[..5].join("/"));
        write(&root, &new);
        assert!(tree.invalidate(&[root.join(&new)], false));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row(&names[..5].join("/"), 0, true),
                row(&names[5..].join("/"), 1, true),
                row("x.txt", 2, false),
                row("new.txt", 1, false)
            ]
        );
    }

    #[test]
    fn a_longer_chain_goes_on_in_a_new_row_that_opens_with_one_click() {
        let names: Vec<String> = (1..=20).map(|i| format!("f{i:02}")).collect();
        let (_dir, root) = folder(&[&format!("{}/x.txt", names.join("/"))]);
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("f01"));
        load_all(&mut tree);
        assert_eq!(shown(&tree)[0], row(&names[..16].join("/"), 0, true));
        assert_eq!(shown(&tree)[1], row("f17", 1, false));
        let f17 = root.join(names[..17].join("/"));
        tree.toggle(&f17);
        load_all(&mut tree);
        assert_eq!(
            shown(&tree)[1..],
            [row(&names[16..].join("/"), 1, true), row("x.txt", 2, false)]
        );
    }

    #[test]
    fn a_folder_loop_stops_after_sixteen_folders() {
        let (_dir, root) = folder(&[]);
        std::fs::create_dir(root.join("src")).unwrap();
        std::os::unix::fs::symlink(root.join("src"), root.join("src/loop")).unwrap();
        let mut tree = tree_of(&root, true);
        tree.toggle(&root.join("src"));
        load_all(&mut tree);
        let rows = shown(&tree);
        let name = std::iter::once("src")
            .chain(std::iter::repeat_n("loop", MAX_CHAIN - 1))
            .collect::<Vec<_>>()
            .join("/");
        assert_eq!(rows[0], (name, 0, true));
        assert_eq!(rows[1], row("loop", 1, false));
    }

    /// Compact rows off; build folders and hidden files as given.
    fn showing(build_folders: bool, hidden_files: bool) -> TreeOptions {
        TreeOptions {
            compact_folders: false,
            show_build_folders: build_folders,
            show_hidden_files: hidden_files,
        }
    }

    /// The names of the root's rows with `options`.
    fn names(root: &Path, options: TreeOptions) -> Vec<String> {
        let mut tree = FileTree::new(root.to_path_buf(), [], options);
        load_all(&mut tree);
        tree.rows().into_iter().map(|r| r.entry.name).collect()
    }

    #[test]
    fn build_folders_and_hidden_files_can_be_hidden() {
        let (_dir, root) = folder(&[
            ".env",
            ".github/ci.yml",
            ".gradle/x",
            "node_modules/y",
            "src/main.rs",
            "target/z",
            "README.md",
        ]);
        assert_eq!(
            names(&root, showing(true, true)),
            [
                ".github",
                ".gradle",
                "node_modules",
                "src",
                "target",
                ".env",
                "README.md"
            ]
        );
        assert_eq!(
            names(&root, showing(false, true)),
            [".github", "src", ".env", "README.md"]
        );
        assert_eq!(
            names(&root, showing(true, false)),
            ["node_modules", "src", "target", "README.md"]
        );
        assert_eq!(names(&root, showing(false, false)), ["src", "README.md"]);
    }

    #[test]
    fn a_build_folder_is_hidden_at_any_depth_but_a_file_with_its_name_is_not() {
        let (_dir, root) = folder(&["app/build/out.txt", "app/src/x.kt", "build"]);
        let mut tree = FileTree::new(root.clone(), [PathBuf::from("app")], showing(false, true));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row("app", 0, true),
                row("src", 1, false),
                row("build", 0, false)
            ]
        );
    }

    #[test]
    fn entries_the_tree_hides_do_not_break_a_chain() {
        let (_dir, root) = folder(&["src/.idea/x", "src/target/y", "src/main/x.txt"]);
        let options = TreeOptions {
            compact_folders: true,
            ..showing(false, false)
        };
        let mut tree = FileTree::new(root.clone(), [], options);
        load_all(&mut tree);
        tree.toggle(&root.join("src"));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [row("src/main", 0, true), row("x.txt", 1, false)]
        );
    }

    #[test]
    fn hidden_folders_are_not_read_and_come_back_open() {
        let (_dir, root) = folder(&[".github/workflows/ci.yml", "src/a.rs"]);
        let open = [PathBuf::from(".github"), PathBuf::from(".github/workflows")];
        let mut tree = FileTree::new(root.clone(), open, showing(true, false));
        load_all(&mut tree);
        assert!(
            !tree.dirs.contains_key(&root.join(".github")),
            "a hidden folder is not read"
        );
        assert_eq!(shown(&tree), [row("src", 0, false)]);
        tree.set_options(showing(true, true));
        load_all(&mut tree);
        assert_eq!(
            shown(&tree),
            [
                row(".github", 0, true),
                row("workflows", 1, true),
                row("ci.yml", 2, false),
                row("src", 0, false)
            ]
        );
    }

    #[test]
    fn a_hidden_file_has_no_row_and_the_tree_does_not_wait_for_it() {
        let (_dir, root) = folder(&["target/debug/app.d", "src/a.rs"]);
        let mut tree = FileTree::new(root.clone(), [], showing(false, true));
        load_all(&mut tree);
        let file = root.join("target/debug/app.d");
        assert!(!tree.shows_file(&file));
        tree.locate(&file);
        load_all(&mut tree);
        assert_eq!(tree.located_row(), None);
        assert_eq!(shown(&tree), [row("src", 0, false)]);
        assert!(!tree.dirs.contains_key(&root.join("target")));
    }

    #[test]
    fn shows_file_follows_the_options() {
        let root = Path::new("/p");
        let none = FileTree::new(root.to_path_buf(), [], showing(false, false));
        assert!(none.shows_file(&root.join("src/build.rs")));
        assert!(none.shows_file(&root.join("build")), "a file named build");
        assert!(!none.shows_file(&root.join("app/build/gen.rs")));
        assert!(!none.shows_file(&root.join(".github/ci.yml")));
        assert!(!none.shows_file(&root.join("src/.env")));
        assert!(!none.shows_file(Path::new("/other/a.rs")));
        let all = FileTree::new(root.to_path_buf(), [], showing(true, true));
        assert!(all.shows_file(&root.join(".github/ci.yml")));
        assert!(all.shows_file(&root.join("app/build/gen.rs")));
        assert!(!all.shows_file(&root.join(".git/config")));
    }

    #[test]
    fn the_project_folder_itself_is_never_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(".config/build");
        write(&root, "src/a.rs");
        assert_eq!(names(&root, showing(false, false)), ["src"]);
        let tree = FileTree::new(root.clone(), [], showing(false, false));
        assert!(tree.shows_file(&root.join("src/a.rs")));
    }

    fn file_row(path: &str) -> Row {
        Row {
            depth: 0,
            entry: Entry {
                name: path.into(),
                path: PathBuf::from(path),
                is_dir: false,
            },
            target: PathBuf::from(path),
            expanded: false,
            note: None,
        }
    }

    fn dir_row(path: &str) -> Row {
        let mut r = file_row(path);
        r.entry.is_dir = true;
        r
    }

    fn note_row(path: &str) -> Row {
        Row {
            note: Some("Loading…".into()),
            ..file_row(path)
        }
    }

    #[test]
    fn a_step_shows_the_file_row_below_or_above() {
        let rows = [
            dir_row("/p/a"),
            file_row("/p/a/x"),
            file_row("/p/a/y"),
            file_row("/p/z"),
        ];
        let at = |p: &str| Some(PathBuf::from(p));
        assert_eq!(
            step_file(&rows, Some(Path::new("/p/a/x")), true),
            at("/p/a/y")
        );
        assert_eq!(
            step_file(&rows, Some(Path::new("/p/a/y")), true),
            at("/p/z")
        );
        assert_eq!(
            step_file(&rows, Some(Path::new("/p/a/y")), false),
            at("/p/a/x")
        );
    }

    #[test]
    fn stepping_skips_folders_and_placeholder_rows() {
        let rows = [
            file_row("/p/a"),
            dir_row("/p/b"),
            note_row("/p/b/\u{0}loading"),
            file_row("/p/c"),
        ];
        let at = |p: &str| Some(PathBuf::from(p));
        assert_eq!(step_file(&rows, Some(Path::new("/p/a")), true), at("/p/c"));
        assert_eq!(step_file(&rows, Some(Path::new("/p/c")), false), at("/p/a"));
    }

    #[test]
    fn stepping_stops_at_the_first_and_the_last_file() {
        let rows = [file_row("/p/a"), file_row("/p/b")];
        assert_eq!(step_file(&rows, Some(Path::new("/p/b")), true), None);
        assert_eq!(step_file(&rows, Some(Path::new("/p/a")), false), None);
    }

    #[test]
    fn without_the_current_file_in_the_rows_a_step_starts_at_an_end() {
        let rows = [dir_row("/p/a"), file_row("/p/b"), file_row("/p/c")];
        for current in [None, Some(Path::new("/p/a/closed.rs"))] {
            assert_eq!(step_file(&rows, current, true), Some(PathBuf::from("/p/b")));
            assert_eq!(
                step_file(&rows, current, false),
                Some(PathBuf::from("/p/c"))
            );
        }
        assert_eq!(step_file(&[dir_row("/p/a")], None, true), None);
    }
}
