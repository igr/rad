//! Review's menu actions on the working files: Discard, its Undo, and Add to .gitignore.

use std::collections::HashSet;
use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use super::branch;
use super::checks::Picked;
use super::commit::{self, on_disk};
use super::git::Category;
use super::model::{Change, ChangeKind};
use super::status::GitPath;

/// The most that Undo keeps in memory for one discard.
pub const UNDO_LIMIT: u64 = 64 << 20;

/// A path as Discard found it: what Undo writes back.
enum Saved {
    Absent,
    File { bytes: Vec<u8>, mode: u32 },
    Link(PathBuf),
}

impl Saved {
    fn read(path: &Path) -> std::io::Result<Self> {
        let meta = match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Saved::Absent),
            meta => meta?,
        };
        if meta.is_symlink() {
            return Ok(Saved::Link(fs::read_link(path)?));
        }
        let mode = meta.permissions().mode() & 0o7777;
        Ok(Saved::File {
            bytes: fs::read(path)?,
            mode,
        })
    }

    fn seen(&self) -> Seen {
        match self {
            Saved::Absent => Seen::Absent,
            Saved::File { bytes, mode } => Seen::File {
                hash: hash(bytes),
                mode: *mode,
            },
            Saved::Link(target) => Seen::Link(target.clone()),
        }
    }
}

/// What is at a path, to tell whether it is still as a discard left it.
#[derive(PartialEq)]
enum Seen {
    Absent,
    File { hash: u64, mode: u32 },
    Link(PathBuf),
    Other,
}

impl Seen {
    fn at(path: &Path) -> Self {
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => Seen::Absent,
            Ok(meta) if meta.is_symlink() || meta.is_file() => {
                Saved::read(path).map_or(Seen::Other, |saved| saved.seen())
            }
            _ => Seen::Other,
        }
    }
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// A path that a discard changed: what it was, and what the discard left.
struct Kept {
    path: GitPath,
    before: Saved,
    after: Seen,
}

/// What Undo of one discard needs. It lives only in memory, with the note of the discard.
pub struct Undo {
    worktree: PathBuf,
    category: Category,
    /// How many files of the list the discard took. A renamed one has two paths.
    count: usize,
    paths: Vec<Kept>,
}

/// A discard's Undo for the files it changed, and what it could not do.
pub struct Discarded {
    pub undo: Undo,
    pub failed: Option<String>,
}

/// Undo cannot keep a submodule or an untracked folder (another repository).
pub fn can_discard(change: &Change) -> bool {
    change.kind != ChangeKind::Submodule && !change.path.0.ends_with(b"/")
}

/// Discards the changes of the `picked` files: a file of Changes goes back to the last commit
/// (`restore`), and an Untracked file is deleted with the folders that this leaves empty. First it
/// reads every path for Undo; a folder or another path that is not a file or a symlink, or more
/// than `limit` bytes, refuses the whole discard.
pub fn discard(
    worktree: &Path,
    category: Category,
    picked: &Picked,
    limit: u64,
) -> Result<Discarded> {
    if !matches!(category, Category::Changes | Category::Untracked) {
        bail!("Only changed and untracked files can be discarded.");
    }
    let paths = &picked.paths;
    let full = |path: &GitPath| worktree.join(path.as_path());
    let deleted = picked.deleted.iter();
    let stay: HashSet<&GitPath> = deleted.filter(|path| on_disk(worktree, path)).collect();
    let mut size = 0;
    for path in paths {
        match full(path).symlink_metadata() {
            Ok(meta) if meta.is_file() => {
                if !stay.contains(path) {
                    size += meta.len();
                }
            }
            Ok(meta) if !meta.is_symlink() => {
                let what = if meta.is_dir() {
                    "a folder"
                } else {
                    "not a file"
                };
                bail!(
                    "\"{}\" is {what}, so Discard cannot keep it for Undo. Delete it in Finder \
                     or in the Terminal.",
                    path.display()
                )
            }
            _ => {}
        }
    }
    if size > limit {
        let mb = |bytes: u64| bytes.div_ceil(1 << 20);
        bail!(
            "These files hold {} MB, and Undo keeps at most {} MB in memory. Discard them in the \
             Terminal or in Finder.",
            mb(size),
            mb(limit)
        );
    }
    let mut saved = Vec::new();
    for path in paths.iter().filter(|path| !stay.contains(path)) {
        let before = Saved::read(&full(path))
            .with_context(|| format!("cannot read \"{}\"", path.display()))?;
        saved.push((path.clone(), before));
    }
    let failed = if category == Category::Changes {
        restore(worktree, picked).err().map(|e| format!("{e:#}"))
    } else {
        delete(worktree, &saved)
    };
    let paths: Vec<Kept> = saved
        .into_iter()
        .filter_map(|(path, before)| {
            let after = Seen::at(&full(&path));
            (after != before.seen()).then_some(Kept {
                path,
                before,
                after,
            })
        })
        .collect();
    Ok(Discarded {
        undo: Undo {
            worktree: worktree.to_path_buf(),
            category,
            count: if failed.is_none() {
                picked.files
            } else {
                paths.len()
            },
            paths,
        },
        failed,
    })
}

/// Takes the `picked` files back to the last commit, on disk and in the index. A deletion whose
/// file is on disk, such as after `git rm --cached`, goes back only in the index: the file stays
/// as it is.
fn restore(worktree: &Path, picked: &Picked) -> Result<()> {
    let source = format!("--source={}", branch::last_commit(worktree)?);
    let index = ["restore", &source, "--staged"];
    let both = ["restore", &source, "--staged", "--worktree"];
    let run = |args: &[&str], paths: Vec<GitPath>| {
        if paths.is_empty() {
            return Ok(String::new());
        }
        commit::run(worktree, args, &paths)
    };
    let deleted: HashSet<&GitPath> = picked.deleted.iter().collect();
    let changed = picked.paths.iter().filter(|path| !deleted.contains(path));
    run(&both, changed.cloned().collect())?;
    // Only now: a file renamed from `a.txt` to `A.txt` was on disk under both names.
    let deleted = picked.deleted.iter().cloned();
    let (stay, gone) = deleted.partition(|path| on_disk(worktree, path));
    run(&both, gone)?;
    run(&index, stay)?;
    Ok(())
}

/// Deletes the untracked files of `saved`, and the folders this leaves empty. Names the files it
/// could not delete.
fn delete(worktree: &Path, saved: &[(GitPath, Saved)]) -> Option<String> {
    let mut failed = Vec::new();
    for (path, before) in saved {
        if matches!(before, Saved::Absent) {
            continue;
        }
        let full = worktree.join(path.as_path());
        match fs::remove_file(&full) {
            Ok(()) => remove_empty_folders(worktree, &full),
            Err(e) => failed.push(format!("{}: {e}", path.display())),
        }
    }
    (!failed.is_empty()).then(|| failed.join("\n"))
}

/// Removes the folders of `file` up to `root` while they are empty.
fn remove_empty_folders(root: &Path, file: &Path) {
    let mut dir = file.parent();
    while let Some(d) = dir.filter(|d| *d != root && d.starts_with(root)) {
        if fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

impl Undo {
    pub fn len(&self) -> usize {
        self.count
    }

    /// No path on disk changed: only the index had the change.
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Puts back each file that is still as the discard left it. A file that fails does not stop
    /// the others. Nothing is staged again, but an added file is listed as added again.
    pub fn put_back(self) -> PutBack {
        let mut back = PutBack {
            put: 0,
            changed: Vec::new(),
            failed: None,
            rest: Undo {
                worktree: self.worktree.clone(),
                category: self.category,
                count: 0,
                paths: Vec::new(),
            },
        };
        let mut failed = Vec::new();
        let mut on_disk = Vec::new();
        for mut kept in self.paths {
            let full = self.worktree.join(kept.path.as_path());
            let now = Seen::at(&full);
            if now == Seen::Other || now != kept.after {
                back.changed.push(kept.path);
                continue;
            }
            match put(&self.worktree, &full, &kept) {
                Ok(()) => {
                    back.put += 1;
                    if !matches!(kept.before, Saved::Absent) {
                        on_disk.push(kept.path);
                    }
                }
                Err(e) => {
                    failed.push(format!("{}: {e}", kept.path.display()));
                    // The next Undo compares with what this one left, such as a half-written file.
                    kept.after = Seen::at(&full);
                    back.rest.count += 1;
                    back.rest.paths.push(kept);
                }
            }
        }
        if self.category == Category::Changes && !on_disk.is_empty() {
            // Without it, an added file would be listed as untracked, or not at all when Git
            // ignores it. Files that Git tracks stay as they are.
            let add = ["add", "--intent-to-add", "--force"];
            let _ = commit::run(&self.worktree, &add, &on_disk);
        }
        if back.changed.is_empty() && failed.is_empty() {
            back.put = self.count;
        }
        back.failed = (!failed.is_empty()).then(|| failed.join("\n"));
        back
    }
}

/// What an Undo did: how many files it put back, the files that changed after the discard,
/// which it left as they are, and the files it could not write, with their Undo in `rest`.
pub struct PutBack {
    pub put: usize,
    pub changed: Vec<GitPath>,
    pub failed: Option<String>,
    pub rest: Undo,
}

/// Writes back at `full` what `kept` was before the discard.
fn put(worktree: &Path, full: &Path, kept: &Kept) -> std::io::Result<()> {
    if kept.after != Seen::Absent {
        fs::remove_file(full)?;
    }
    let parent = || fs::create_dir_all(full.parent().unwrap_or(worktree));
    match &kept.before {
        Saved::Absent => remove_empty_folders(worktree, full),
        Saved::File { bytes, mode } => {
            parent()?;
            fs::write(full, bytes)?;
            fs::set_permissions(full, fs::Permissions::from_mode(*mode))?;
        }
        Saved::Link(target) => {
            parent()?;
            std::os::unix::fs::symlink(target, full)?;
        }
    }
    Ok(())
}

/// Adds a line that ignores exactly `path` to the worktree's top `.gitignore`, which it creates
/// when missing.
pub fn add_to_gitignore(worktree: &Path, path: &GitPath) -> Result<()> {
    let Some(line) = ignore_line(&path.0) else {
        bail!(
            "\"{}\" has a line break in its name, which .gitignore cannot hold.",
            path.display()
        );
    };
    let file = worktree.join(".gitignore");
    let old = match fs::read(&file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        old => old.context("cannot read .gitignore")?,
    };
    let mut add = Vec::new();
    if !old.is_empty() && !old.ends_with(b"\n") {
        add.push(b'\n');
    }
    add.extend(line);
    add.push(b'\n');
    let mut out = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&file)
        .context("cannot open .gitignore")?;
    out.write_all(&add).context("cannot write .gitignore")
}

/// `/path` with `* ? [ \` and trailing spaces escaped, so it matches only `path` from the top of
/// the worktree. `None` for a name with a line break.
fn ignore_line(path: &[u8]) -> Option<Vec<u8>> {
    if path.iter().any(|b| matches!(b, b'\n' | b'\r')) {
        return None;
    }
    let trailing = path.len() - path.iter().rev().take_while(|b| **b == b' ').count();
    let mut line = vec![b'/'];
    for (i, &b) in path.iter().enumerate() {
        if matches!(b, b'*' | b'?' | b'[' | b'\\') || i >= trailing {
            line.push(b'\\');
        }
        line.push(b);
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::review::checks::pick;
    use crate::review::commit::tests::{empty_repo, git_ok, p, repo, rows};
    use crate::review::git::{self, Category};
    use crate::review::model::changes;
    use crate::review::status::GitPath;

    fn only(paths: &[GitPath]) -> Picked {
        Picked {
            files: paths.len(),
            paths: paths.to_vec(),
            ..Picked::default()
        }
    }

    /// Discards the listed Changes of `files` as Review does: with the paths `pick` gives.
    fn discard_changes(root: &Path, files: &[&str]) -> Discarded {
        let listed = changes(&git::status(root).unwrap());
        let chosen = |c: &&Change| {
            c.category == Category::Changes && files.contains(&c.path.display().as_str())
        };
        let picked = pick(listed.iter().filter(chosen));
        discard(root, Category::Changes, &picked, UNDO_LIMIT).unwrap()
    }

    fn short_status(root: &Path) -> String {
        git_ok(root, &["status", "--short"])
    }

    fn read(root: &Path, name: &str) -> String {
        fs::read_to_string(root.join(name)).unwrap()
    }

    /// Undo that writes every file it puts back. Returns the files that changed since the discard.
    fn undo(undo: Undo) -> Vec<GitPath> {
        let back = undo.put_back();
        assert_eq!(back.failed, None);
        back.changed
    }

    #[test]
    fn discarding_changes_takes_the_last_commit_and_undo_puts_them_back() {
        let (_dir, root) = repo();
        fs::write(root.join("*.txt"), "star base\n").unwrap();
        git_ok(&root, &["add", "*.txt"]);
        git_ok(&root, &["commit", "-qm", "star"]);
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join("b.txt"), "b staged\n").unwrap();
        git_ok(&root, &["add", "b.txt"]);
        fs::write(root.join("b.txt"), "b on disk\n").unwrap();
        fs::remove_file(root.join("c.txt")).unwrap();
        fs::write(root.join("*.txt"), "star changed\n").unwrap();
        fs::write(root.join("x.txt"), "x changed\n").unwrap();
        let before = rows(&root);
        let d = discard_changes(&root, &["a.txt", "b.txt", "c.txt", "*.txt"]);
        assert_eq!((d.undo.len(), d.failed), (4, None));
        assert_eq!(short_status(&root), " M x.txt\n");
        assert_eq!(read(&root, "a.txt"), "a base\n");
        assert_eq!(read(&root, "b.txt"), "b base\n");
        assert_eq!(read(&root, "c.txt"), "c base\n");
        assert_eq!(read(&root, "*.txt"), "star base\n");
        assert_eq!(read(&root, "x.txt"), "x changed\n");
        assert_eq!(undo(d.undo), Vec::<GitPath>::new());
        assert_eq!(rows(&root), before);
        assert_eq!(read(&root, "a.txt"), "a changed\n");
        assert_eq!(read(&root, "b.txt"), "b on disk\n");
        assert!(!root.join("c.txt").exists());
        assert_eq!(read(&root, "*.txt"), "star changed\n");
        // Undo stages nothing.
        assert_eq!(
            short_status(&root),
            " M *.txt\n M a.txt\n M b.txt\n D c.txt\n M x.txt\n"
        );
    }

    #[test]
    fn discarding_an_added_file_deletes_it_and_undo_lists_it_as_added_again() {
        let (_dir, root) = repo();
        fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        git_ok(&root, &["add", ".gitignore"]);
        git_ok(&root, &["commit", "-qm", "ignore"]);
        fs::create_dir_all(root.join("n/m")).unwrap();
        fs::write(root.join("n/m/new.txt"), "new\n").unwrap();
        fs::write(root.join("run.log"), "log\n").unwrap();
        fs::write(root.join("intent.txt"), "intent\n").unwrap();
        git_ok(&root, &["add", "--force", "n", "run.log"]);
        git_ok(&root, &["add", "--intent-to-add", "intent.txt"]);
        fs::write(root.join("n/m/new.txt"), "new, then changed\n").unwrap();
        let before = rows(&root);
        let d = discard_changes(&root, &["n/m/new.txt", "run.log", "intent.txt"]);
        assert_eq!((d.undo.len(), d.failed), (3, None));
        assert!(!root.join("n").exists());
        assert!(!root.join("run.log").exists());
        assert_eq!(rows(&root), []);
        assert!(undo(d.undo).is_empty());
        assert_eq!(read(&root, "n/m/new.txt"), "new, then changed\n");
        assert_eq!(rows(&root), before);
    }

    #[test]
    fn discarding_a_rename_brings_the_old_name_back_and_undo_renames_again() {
        let (_dir, root) = repo();
        git_ok(&root, &["mv", "a.txt", "moved.txt"]);
        let d = discard_changes(&root, &["moved.txt"]);
        // One file of the list, with two paths.
        assert_eq!((d.undo.len(), d.failed), (1, None));
        assert_eq!(rows(&root), []);
        assert_eq!(read(&root, "a.txt"), "a base\n");
        let back = d.undo.put_back();
        assert_eq!((back.put, back.changed, back.failed), (1, vec![], None));
        assert_eq!(read(&root, "moved.txt"), "a base\n");
        assert!(!root.join("a.txt").exists());
        assert_eq!(rows(&root), [("moved.txt".to_string(), Category::Changes)]);
    }

    /// On a Mac both names of such a rename find the same file.
    #[test]
    fn discarding_a_rename_of_only_the_letter_case_brings_the_old_name_back() {
        for (old, new) in [("readme.txt", "README.txt"), ("README.txt", "readme.txt")] {
            let (_dir, root) = empty_repo();
            let names = || -> Vec<String> {
                let entries = fs::read_dir(&root).unwrap();
                let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
                names.filter(|n| n != ".git").collect()
            };
            fs::write(root.join(old), "one\ntwo\nthree\nfour\n").unwrap();
            git_ok(&root, &["add", "-A"]);
            git_ok(&root, &["commit", "-qm", "base"]);
            git_ok(&root, &["mv", old, new]);
            fs::write(root.join(new), "one\ntwo\nthree\nchanged\n").unwrap();
            let d = discard_changes(&root, &[new]);
            assert_eq!(d.failed, None);
            assert_eq!(names(), [old]);
            assert_eq!(read(&root, old), "one\ntwo\nthree\nfour\n");
            assert_eq!(rows(&root), []);
            assert!(undo(d.undo).is_empty());
            assert_eq!(names(), [new]);
            assert_eq!(read(&root, new), "one\ntwo\nthree\nchanged\n");
        }
    }

    #[test]
    fn discarding_before_the_first_commit_deletes_the_added_file() {
        let (_dir, root) = empty_repo();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        git_ok(&root, &["add", "a.txt"]);
        let d = discard_changes(&root, &["a.txt"]);
        assert_eq!((d.undo.len(), d.failed), (1, None));
        assert!(!root.join("a.txt").exists());
        assert_eq!(rows(&root), []);
        assert!(undo(d.undo).is_empty());
        assert_eq!(rows(&root), [("a.txt".to_string(), Category::Changes)]);
    }

    #[test]
    fn discarding_a_deletion_leaves_a_file_that_is_on_disk_as_it_is() {
        let (_dir, root) = repo();
        git_ok(&root, &["rm", "--cached", "-q", "a.txt"]);
        fs::write(root.join("a.txt"), "a on disk\n").unwrap();
        git_ok(&root, &["mv", "b.txt", "moved.txt"]);
        fs::write(root.join("b.txt"), "b again\n").unwrap();
        let d = discard_changes(&root, &["a.txt", "moved.txt"]);
        assert_eq!((d.undo.len(), d.failed), (2, None));
        assert_eq!(read(&root, "a.txt"), "a on disk\n");
        assert_eq!(read(&root, "b.txt"), "b again\n");
        assert_eq!(short_status(&root), " M a.txt\n M b.txt\n");
        assert!(undo(d.undo).is_empty());
        assert_eq!(read(&root, "moved.txt"), "b base\n");
    }

    #[test]
    fn a_change_that_only_the_index_has_is_discarded_with_nothing_to_undo() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a staged\n").unwrap();
        fs::write(root.join("new.txt"), "new\n").unwrap();
        git_ok(&root, &["add", "a.txt", "new.txt"]);
        fs::write(root.join("a.txt"), "a base\n").unwrap();
        fs::remove_file(root.join("new.txt")).unwrap();
        assert_eq!(rows(&root).len(), 2);
        let d = discard_changes(&root, &["a.txt", "new.txt"]);
        assert_eq!((d.undo.len(), d.failed), (2, None));
        assert!(d.undo.is_empty());
        assert_eq!(rows(&root), []);
    }

    #[test]
    fn a_submodule_and_an_untracked_folder_have_no_discard() {
        let change = |path: &str, kind| Change {
            category: Category::Changes,
            path: p(path),
            orig_path: None,
            kind,
            mode_change: None,
            submodule_note: None,
            old_blob: None,
            new_blob: None,
            lines: None,
        };
        assert!(can_discard(&change("a.rs", ChangeKind::Modified)));
        assert!(!can_discard(&change("sub", ChangeKind::Submodule)));
        assert!(!can_discard(&change("nested/", ChangeKind::Untracked)));
    }

    #[test]
    fn discarding_untracked_files_deletes_them_and_the_folders_this_empties_and_undo_puts_them_back()
     {
        let (_dir, root) = repo();
        fs::create_dir_all(root.join("n/m")).unwrap();
        fs::write(root.join("n/m/x.txt"), "x\n").unwrap();
        fs::write(root.join("n/keep.txt"), "keep\n").unwrap();
        fs::write(root.join("top.txt"), "top\n").unwrap();
        let paths = [p("n/m/x.txt"), p("top.txt")];
        let d = discard(&root, Category::Untracked, &only(&paths), UNDO_LIMIT).unwrap();
        assert_eq!((d.undo.len(), d.failed), (2, None));
        assert!(!root.join("n/m").exists());
        assert!(!root.join("top.txt").exists());
        assert_eq!(read(&root, "n/keep.txt"), "keep\n");
        assert!(undo(d.undo).is_empty());
        assert_eq!(read(&root, "n/m/x.txt"), "x\n");
        assert_eq!(read(&root, "top.txt"), "top\n");
    }

    #[test]
    fn undo_leaves_a_file_that_changed_after_the_discard_as_it_is() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join("b.txt"), "b changed\n").unwrap();
        let d = discard_changes(&root, &["a.txt", "b.txt"]);
        fs::write(root.join("a.txt"), "a edited later\n").unwrap();
        assert_eq!(undo(d.undo), [p("a.txt")]);
        assert_eq!(read(&root, "a.txt"), "a edited later\n");
        assert_eq!(read(&root, "b.txt"), "b changed\n");
    }

    #[test]
    fn discard_keeps_the_mode_and_symlinks_for_undo() {
        let (_dir, root) = repo();
        let mode = |name: &str| fs::metadata(root.join(name)).unwrap().permissions().mode() & 0o777;
        fs::write(root.join("run.sh"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(root.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("a.txt", root.join("link")).unwrap();
        let paths = [p("run.sh"), p("link")];
        let d = discard(&root, Category::Untracked, &only(&paths), UNDO_LIMIT).unwrap();
        assert!(root.join("link").symlink_metadata().is_err());
        assert!(undo(d.undo).is_empty());
        assert_eq!(mode("run.sh"), 0o755);
        assert_eq!(
            fs::read_link(root.join("link")).unwrap(),
            Path::new("a.txt")
        );
        // Only the mode of a tracked file changed.
        fs::set_permissions(root.join("a.txt"), fs::Permissions::from_mode(0o755)).unwrap();
        let d = discard_changes(&root, &["a.txt"]);
        assert_eq!(mode("a.txt"), 0o644);
        assert!(undo(d.undo).is_empty());
        assert_eq!(mode("a.txt"), 0o755);
    }

    #[test]
    fn discard_refuses_folders_and_files_over_the_limit_and_changes_nothing() {
        let (_dir, root) = repo();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/f"), "f\n").unwrap();
        fs::write(root.join("big.txt"), "0123456789").unwrap();
        fs::write(root.join("small.txt"), "1").unwrap();
        let refused = |paths: &[GitPath], limit| {
            let result = discard(&root, Category::Untracked, &only(paths), limit);
            result.err().expect("refused").to_string()
        };
        let err = refused(&[p("small.txt"), p("nested/")], UNDO_LIMIT);
        assert!(err.contains("nested/") && err.contains("folder"), "{err}");
        let err = refused(&[p("small.txt"), p("big.txt")], 10);
        assert!(err.contains("Undo"), "{err}");
        for name in ["small.txt", "big.txt", "nested/f"] {
            assert!(root.join(name).exists(), "{name}");
        }
        let a = only(&[p("a.txt")]);
        assert!(discard(&root, Category::Conflicted, &a, UNDO_LIMIT).is_err());
        // A file that stays on disk needs no Undo.
        git_ok(&root, &["rm", "--cached", "-q", "a.txt"]);
        let a = Picked {
            deleted: a.paths.clone(),
            ..a
        };
        assert!(discard(&root, Category::Changes, &a, 1).is_ok());
        assert_eq!(read(&root, "a.txt"), "a base\n");
    }

    #[test]
    fn ignore_adds_a_line_that_ignores_exactly_the_file() {
        let (_dir, root) = repo();
        fs::write(root.join(".gitignore"), "target").unwrap();
        fs::create_dir(root.join("d")).unwrap();
        for name in ["*.txt", "#x", "t ", "[a]b", "d/f.txt", "u.txt", "ab", "t"] {
            fs::write(root.join(name), "").unwrap();
        }
        for name in ["*.txt", "#x", "t ", "[a]b", "d/f.txt"] {
            add_to_gitignore(&root, &p(name)).unwrap();
        }
        assert!(add_to_gitignore(&root, &p("a\nb")).is_err());
        assert_eq!(
            read(&root, ".gitignore"),
            "target\n/\\*.txt\n/#x\n/t\\ \n/\\[a]b\n/d/f.txt\n"
        );
        let untracked = |name: &str| (name.to_string(), Category::Untracked);
        assert_eq!(
            rows(&root),
            [
                untracked(".gitignore"),
                untracked("ab"),
                untracked("t"),
                untracked("u.txt")
            ]
        );
        let (_other_dir, other) = repo();
        add_to_gitignore(&other, &p("z")).unwrap();
        assert_eq!(read(&other, ".gitignore"), "/z\n");
    }

    #[test]
    fn a_file_that_cannot_be_deleted_is_named_and_the_rest_can_be_undone() {
        let (_dir, root) = repo();
        fs::create_dir(root.join("ro")).unwrap();
        fs::write(root.join("ro/f.txt"), "f\n").unwrap();
        fs::write(root.join("top.txt"), "top\n").unwrap();
        fs::set_permissions(root.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();
        let paths = [p("ro/f.txt"), p("top.txt")];
        let result = discard(&root, Category::Untracked, &only(&paths), UNDO_LIMIT);
        fs::set_permissions(root.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();
        let d = result.unwrap();
        let failed = d.failed.unwrap_or_default();
        assert!(failed.contains("ro/f.txt"), "{failed}");
        assert_eq!(d.undo.len(), 1);
        assert!(undo(d.undo).is_empty());
        assert_eq!(read(&root, "top.txt"), "top\n");
        assert_eq!(read(&root, "ro/f.txt"), "f\n");
    }

    #[test]
    fn undo_goes_on_after_a_file_that_cannot_be_put_back_and_keeps_it_for_another_undo() {
        let (_dir, root) = repo();
        fs::create_dir(root.join("ro")).unwrap();
        fs::write(root.join("ro/keep.txt"), "keep\n").unwrap();
        fs::write(root.join("ro/f.txt"), "f\n").unwrap();
        fs::write(root.join("first.txt"), "first\n").unwrap();
        fs::write(root.join("last.txt"), "last\n").unwrap();
        let paths = [p("first.txt"), p("ro/f.txt"), p("last.txt")];
        let d = discard(&root, Category::Untracked, &only(&paths), UNDO_LIMIT).unwrap();
        fs::set_permissions(root.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();
        let back = d.undo.put_back();
        fs::set_permissions(root.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(read(&root, "first.txt"), "first\n");
        assert_eq!(read(&root, "last.txt"), "last\n");
        assert!(!root.join("ro/f.txt").exists());
        assert_eq!((back.put, back.changed.len(), back.rest.len()), (2, 0, 1));
        let failed = back.failed.unwrap_or_default();
        assert!(failed.contains("ro/f.txt"), "{failed}");
        assert!(undo(back.rest).is_empty());
        assert_eq!(read(&root, "ro/f.txt"), "f\n");
    }

    #[test]
    fn undo_leaves_a_path_that_it_cannot_read_as_it_is() {
        let (_dir, root) = repo();
        fs::create_dir(root.join("d")).unwrap();
        fs::write(root.join("d/x.txt"), "x\n").unwrap();
        let kept = Kept {
            path: p("d"),
            before: Saved::Absent,
            after: Seen::Other,
        };
        let undo = Undo {
            worktree: root.clone(),
            category: Category::Untracked,
            count: 1,
            paths: vec![kept],
        };
        let back = undo.put_back();
        assert_eq!((back.changed, back.failed), (vec![p("d")], None));
        assert_eq!(read(&root, "d/x.txt"), "x\n");
    }

    #[test]
    fn discard_refuses_what_is_not_a_file_or_a_symlink_at_once() {
        let (_dir, root) = repo();
        fs::remove_file(root.join("a.txt")).unwrap();
        let fifo = std::process::Command::new("mkfifo")
            .arg(root.join("a.txt"))
            .status();
        assert!(fifo.unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        let worktree = root.clone();
        std::thread::spawn(move || {
            let a = only(&[p("a.txt")]);
            let result = discard(&worktree, Category::Changes, &a, UNDO_LIMIT);
            let _ = tx.send(result.err().map(|e| e.to_string()));
        });
        let ended = rx.recv_timeout(std::time::Duration::from_secs(10));
        let err = ended.expect("Discard ended").expect("Discard refused");
        assert!(err.contains("a.txt") && err.contains("not a file"), "{err}");
    }
}
