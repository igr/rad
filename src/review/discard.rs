//! Review's menu actions on the working files: Discard, its Undo, and Add to .gitignore.

use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use super::commit;
use super::git::Category;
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
    files: Vec<Kept>,
}

/// A discard's Undo for the files it changed, and what it could not do.
pub struct Discarded {
    pub undo: Undo,
    pub failed: Option<String>,
}

/// Discards the changes of `paths`: an Unstaged file goes back to its staged version (`git
/// restore`), and an Untracked file is deleted with the folders that this leaves empty. First it
/// reads every path for Undo; a folder or another path that is not a file or a symlink, or more
/// than `limit` bytes, refuses the whole discard.
pub fn discard(
    worktree: &Path,
    category: Category,
    paths: &[GitPath],
    limit: u64,
) -> Result<Discarded> {
    if !matches!(category, Category::Unstaged | Category::Untracked) {
        bail!("Only unstaged and untracked changes can be discarded.");
    }
    let full = |path: &GitPath| worktree.join(path.as_path());
    let mut size = 0;
    for path in paths {
        match full(path).symlink_metadata() {
            Ok(meta) if meta.is_file() => size += meta.len(),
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
    for path in paths {
        let before = Saved::read(&full(path))
            .with_context(|| format!("cannot read \"{}\"", path.display()))?;
        saved.push((path.clone(), before));
    }
    let failed = if category == Category::Unstaged {
        let restored = commit::run(worktree, &["restore", "--worktree"], paths);
        restored.err().map(|e| format!("{e:#}"))
    } else {
        delete(worktree, &saved)
    };
    let files = saved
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
            files,
        },
        failed,
    })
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
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Puts back each file that is still as the discard left it. A file that fails does not stop
    /// the others.
    pub fn put_back(self) -> PutBack {
        let mut back = PutBack {
            put: 0,
            changed: Vec::new(),
            failed: None,
            rest: Undo {
                worktree: self.worktree.clone(),
                files: Vec::new(),
            },
        };
        let mut failed = Vec::new();
        for mut kept in self.files {
            let full = self.worktree.join(kept.path.as_path());
            let now = Seen::at(&full);
            if now == Seen::Other || now != kept.after {
                back.changed.push(kept.path);
                continue;
            }
            match put(&self.worktree, &full, &kept) {
                Ok(()) => back.put += 1,
                Err(e) => {
                    failed.push(format!("{}: {e}", kept.path.display()));
                    // The next Undo compares with what this one left, such as a half-written file.
                    kept.after = Seen::at(&full);
                    back.rest.files.push(kept);
                }
            }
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
    use crate::review::commit::tests::{git_ok, p, repo, rows};
    use crate::review::git::Category;
    use crate::review::status::GitPath;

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
    fn discarding_unstaged_changes_takes_the_staged_version_and_undo_puts_them_back() {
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
        let paths = [p("a.txt"), p("b.txt"), p("c.txt"), p("*.txt")];
        let d = discard(&root, Category::Unstaged, &paths, UNDO_LIMIT).unwrap();
        assert_eq!((d.undo.len(), d.failed), (4, None));
        assert_eq!(read(&root, "a.txt"), "a base\n");
        assert_eq!(read(&root, "b.txt"), "b staged\n");
        assert_eq!(read(&root, "c.txt"), "c base\n");
        assert_eq!(read(&root, "*.txt"), "star base\n");
        assert_eq!(read(&root, "x.txt"), "x changed\n");
        assert_eq!(undo(d.undo), Vec::<GitPath>::new());
        assert_eq!(rows(&root), before);
        assert_eq!(read(&root, "a.txt"), "a changed\n");
        assert_eq!(read(&root, "b.txt"), "b on disk\n");
        assert!(!root.join("c.txt").exists());
        assert_eq!(read(&root, "*.txt"), "star changed\n");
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
        let d = discard(&root, Category::Untracked, &paths, UNDO_LIMIT).unwrap();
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
        let paths = [p("a.txt"), p("b.txt")];
        let d = discard(&root, Category::Unstaged, &paths, UNDO_LIMIT).unwrap();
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
        let d = discard(&root, Category::Untracked, &paths, UNDO_LIMIT).unwrap();
        assert!(root.join("link").symlink_metadata().is_err());
        assert!(undo(d.undo).is_empty());
        assert_eq!(mode("run.sh"), 0o755);
        assert_eq!(
            fs::read_link(root.join("link")).unwrap(),
            Path::new("a.txt")
        );
        // Only the mode of a tracked file changed.
        fs::set_permissions(root.join("a.txt"), fs::Permissions::from_mode(0o755)).unwrap();
        let d = discard(&root, Category::Unstaged, &[p("a.txt")], UNDO_LIMIT).unwrap();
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
            let result = discard(&root, Category::Untracked, paths, limit);
            result.err().expect("refused").to_string()
        };
        let err = refused(&[p("small.txt"), p("nested/")], UNDO_LIMIT);
        assert!(err.contains("nested/") && err.contains("folder"), "{err}");
        let err = refused(&[p("small.txt"), p("big.txt")], 10);
        assert!(err.contains("Undo"), "{err}");
        for name in ["small.txt", "big.txt", "nested/f"] {
            assert!(root.join(name).exists(), "{name}");
        }
        assert!(discard(&root, Category::Staged, &[p("a.txt")], UNDO_LIMIT).is_err());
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
        let result = discard(&root, Category::Untracked, &paths, UNDO_LIMIT);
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
        let d = discard(&root, Category::Untracked, &paths, UNDO_LIMIT).unwrap();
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
            files: vec![kept],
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
            let result = discard(&worktree, Category::Unstaged, &[p("a.txt")], UNDO_LIMIT);
            let _ = tx.send(result.err().map(|e| e.to_string()));
        });
        let ended = rx.recv_timeout(std::time::Duration::from_secs(10));
        let err = ended.expect("Discard ended").expect("Discard refused");
        assert!(err.contains("a.txt") && err.contains("not a file"), "{err}");
    }
}
