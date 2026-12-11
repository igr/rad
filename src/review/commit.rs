//! Review's Git writes: Stage and Commit of the files the owner checked, and Unstage.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context as _, Result, bail};

use super::git;
use super::status::GitPath;

/// True for an empty message or one with only whitespace.
pub fn is_blank(message: &str) -> bool {
    message.trim().is_empty()
}

/// The Commit button and ⌘Enter commit only when files are checked, the message is not blank and
/// no write runs (`busy`).
pub fn can_commit(busy: bool, some_checked: bool, blank: bool) -> bool {
    !busy && some_checked && !blank
}

/// `git add --all` of `add`: each file as it is on disk, new and deleted files too.
pub fn stage(worktree: &Path, add: &[GitPath]) -> Result<()> {
    if add.is_empty() {
        bail!("No files are checked.");
    }
    run(worktree, &["add", "--all"], add)?;
    Ok(())
}

/// `git reset` of `paths`: the index takes them from HEAD again, or drops them on a branch without
/// commits (`git restore --staged` needs HEAD). The working files stay as they are.
pub fn unstage(worktree: &Path, paths: &[GitPath]) -> Result<()> {
    if paths.is_empty() {
        bail!("No files to unstage.");
    }
    run(worktree, &["reset", "-q"], paths)?;
    Ok(())
}

/// Adds `untracked`, then commits exactly `paths` with `git commit --only`, which takes each path
/// as it is on disk: other staged files stay staged, and a rejected commit leaves the rest of the
/// index as it was (the added `untracked` files are taken out again). Returns the short id of the
/// new commit.
///
/// `deleted` are the deletions in `paths` (staged deletions and old names of renames). Git takes
/// a path that is on disk as it is now, so a deletion whose file is on disk is refused.
pub fn commit(
    worktree: &Path,
    deleted: &[GitPath],
    untracked: &[GitPath],
    paths: &[GitPath],
    message: &str,
) -> Result<String> {
    if paths.is_empty() {
        bail!("No files are checked.");
    }
    if is_blank(message) {
        bail!("The commit message is empty.");
    }
    for path in deleted {
        if worktree
            .join(OsStr::from_bytes(&path.0))
            .symlink_metadata()
            .is_ok()
        {
            bail!(
                "\"{}\" is still on disk, so Git would commit it as it is now, not its deletion. \
                 Commit this change in the Terminal.",
                path.display()
            );
        }
    }
    if !untracked.is_empty() {
        run(worktree, &["add"], untracked)?;
    }
    let committed = run(worktree, &["commit", "--only", "-m", message], paths);
    if committed.is_err() && !untracked.is_empty() {
        // `--force`: a hook may have changed the files after they were added.
        let unstage = ["rm", "--cached", "--force", "--quiet", "--ignore-unmatch"];
        let _ = run(worktree, &unstage, untracked);
    }
    committed?;
    run(worktree, &["rev-parse", "--short", "HEAD"], &[])
}

/// The whole message of the last commit (HEAD), for Review's message box. An error when the
/// branch has no commit yet.
pub fn last_message(worktree: &Path) -> Result<String> {
    // Without `--no-show-signature`, a `log.showSignature` config prints the signature check
    // before the message.
    run(
        worktree,
        &["log", "-1", "--no-show-signature", "--format=%B"],
        &[],
    )
}

/// Runs Git with `args` and `paths`, and returns what it prints, trimmed. The paths go in a file
/// (`--pathspec-from-file`), so any number of them fits. A failure carries Git's own message.
pub(super) fn run(worktree: &Path, args: &[&str], paths: &[GitPath]) -> Result<String> {
    let list = match paths {
        [] => None,
        _ => Some(PathspecFile::write(paths)?),
    };
    let mut all: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    if let Some(list) = &list {
        all.extend([
            OsStr::new("--pathspec-from-file"),
            list.0.as_os_str(),
            OsStr::new("--pathspec-file-nul"),
        ]);
    }
    Ok(git::run(worktree, &all, 1024 * 1024)?.ok()?.text())
}

/// Paths in a new temporary file, each followed by NUL. Dropping it removes the file.
struct PathspecFile(PathBuf);

static PATHSPEC_SEQ: AtomicU64 = AtomicU64::new(0);

impl PathspecFile {
    fn write(paths: &[GitPath]) -> Result<Self> {
        let mut bytes = Vec::new();
        for p in paths {
            bytes.extend_from_slice(&p.0);
            bytes.push(0);
        }
        let seq = PATHSPEC_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rad-paths-{}-{seq}", std::process::id()));
        let mut file =
            File::create_new(&path).with_context(|| format!("cannot create {}", path.display()))?;
        let list = Self(path);
        file.write_all(&bytes)
            .with_context(|| format!("cannot write {}", list.0.display()))?;
        Ok(list)
    }
}

impl Drop for PathspecFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    use super::*;
    use crate::review::checks::Checks;
    use crate::review::git::{self, Category};
    use crate::review::model::changes;
    use crate::review::status::GitPath;

    #[test]
    fn commit_needs_checked_files_a_message_and_no_running_write() {
        assert!(can_commit(false, true, false));
        assert!(!can_commit(true, true, false), "a commit or a stage runs");
        assert!(!can_commit(false, false, false), "no file is checked");
        assert!(!can_commit(false, true, true), "the message is blank");
    }

    /// Setup Git calls: no user or system config.
    fn setup(dir: &Path, args: &[&str]) -> Output {
        Command::new("git")
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .unwrap()
    }

    pub(crate) fn git_ok(dir: &Path, args: &[&str]) -> String {
        let out = setup(dir, args);
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    pub(crate) fn git_fails(dir: &Path, args: &[&str]) -> bool {
        !setup(dir, args).status.success()
    }

    /// A repository whose local config keeps the owner's Git config out of RAD's Git calls: a
    /// fixed user, no signing, and hooks from `<temp>/hooks`.
    pub(crate) fn empty_repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        fs::create_dir_all(&hooks).unwrap();
        fs::create_dir_all(dir.path().join("repo")).unwrap();
        let root = dir.path().join("repo").canonicalize().unwrap();
        git_ok(&root, &["init", "-q"]);
        for (key, value) in [
            ("user.name", "RAD Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", hooks.to_str().unwrap()),
        ] {
            git_ok(&root, &["config", key, value]);
        }
        (dir, root)
    }

    pub(crate) fn repo() -> (tempfile::TempDir, PathBuf) {
        let (dir, root) = empty_repo();
        for name in ["a", "b", "c", "x"] {
            fs::write(root.join(format!("{name}.txt")), format!("{name} base\n")).unwrap();
        }
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-qm", "base"]);
        (dir, root)
    }

    #[test]
    fn the_last_message_is_the_whole_message_of_head() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        git_ok(
            &root,
            &["commit", "-qam", "Fix the thing\n\nWhy: because.\n"],
        );
        assert_eq!(
            last_message(&root).unwrap(),
            "Fix the thing\n\nWhy: because."
        );
        let (_empty_dir, empty) = empty_repo();
        assert!(last_message(&empty).is_err());
    }

    pub(crate) fn rows(root: &Path) -> Vec<(String, Category)> {
        let mut rows: Vec<(String, Category)> = changes(&git::status(root).unwrap())
            .into_iter()
            .map(|c| (c.path.display(), c.category))
            .collect();
        rows.sort();
        rows
    }

    fn show(root: &Path, spec: &str) -> String {
        git_ok(root, &["show", spec])
    }

    fn head(root: &Path) -> String {
        git_ok(root, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn message(root: &Path) -> String {
        git_ok(root, &["log", "-1", "--format=%B"])
    }

    pub(crate) fn p(s: &str) -> GitPath {
        GitPath(s.as_bytes().to_vec())
    }

    /// Commits the checked `files` as Review does: with the lists `Checks::picked` gives.
    fn commit_checked(root: &Path, files: &[&str], message: &str) -> Result<String> {
        let listed = changes(&git::status(root).unwrap());
        let files: Vec<GitPath> = files.iter().map(|f| p(f)).collect();
        let mut checks = Checks::default();
        checks.set_all(root, &files, true);
        let picked = checks.picked(root, &listed);
        commit(
            root,
            &picked.deleted,
            &picked.untracked,
            &picked.commit,
            message,
        )
    }

    #[test]
    fn stage_adds_the_checked_files_as_they_are_on_disk() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::remove_file(root.join("b.txt")).unwrap();
        fs::write(root.join("new file.txt"), "new\n").unwrap();
        fs::write(root.join("-dash.txt"), "dash\n").unwrap();
        fs::write(root.join("c.txt"), "c changed\n").unwrap();
        stage(
            &root,
            &[p("a.txt"), p("b.txt"), p("new file.txt"), p("-dash.txt")],
        )
        .unwrap();
        let row = |path: &str, c| (path.to_string(), c);
        assert_eq!(
            rows(&root),
            [
                row("-dash.txt", Category::Staged),
                row("a.txt", Category::Staged),
                row("b.txt", Category::Staged),
                row("c.txt", Category::Unstaged),
                row("new file.txt", Category::Staged),
            ]
        );
    }

    #[test]
    fn unstage_takes_files_out_of_the_index_and_keeps_them_on_disk() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a staged\n").unwrap();
        fs::write(root.join("n.txt"), "new\n").unwrap();
        git_ok(&root, &["add", "a.txt", "n.txt"]);
        git_ok(&root, &["mv", "b.txt", "moved.txt"]);
        unstage(&root, &[p("a.txt"), p("n.txt"), p("moved.txt"), p("b.txt")]).unwrap();
        let row = |path: &str, c| (path.to_string(), c);
        assert_eq!(
            rows(&root),
            [
                row("a.txt", Category::Unstaged),
                row("b.txt", Category::Unstaged),
                row("moved.txt", Category::Untracked),
                row("n.txt", Category::Untracked),
            ]
        );
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap(),
            "a staged\n"
        );
        assert!(unstage(&root, &[]).is_err());
        // A branch without commits: the index drops the file.
        let (_empty_dir, empty) = empty_repo();
        fs::write(empty.join("f.txt"), "first\n").unwrap();
        git_ok(&empty, &["add", "f.txt"]);
        unstage(&empty, &[p("f.txt")]).unwrap();
        assert_eq!(rows(&empty), [row("f.txt", Category::Untracked)]);
    }

    #[test]
    fn commit_takes_exactly_the_checked_files() {
        let (_dir, root) = repo();
        fs::write(root.join("x.txt"), "x staged\n").unwrap();
        stage(&root, &[p("x.txt")]).unwrap();
        fs::write(root.join("a.txt"), "a staged\n").unwrap();
        stage(&root, &[p("a.txt")]).unwrap();
        fs::write(root.join("a.txt"), "a on disk\n").unwrap();
        fs::write(root.join("n.txt"), "new\n").unwrap();
        fs::remove_file(root.join("b.txt")).unwrap();
        stage(&root, &[p("b.txt")]).unwrap(); // a staged deletion: not added again
        fs::remove_file(root.join("c.txt")).unwrap(); // an unstaged deletion: added
        let paths = [p("a.txt"), p("n.txt"), p("c.txt"), p("b.txt")];
        let id = commit(&root, &[p("b.txt")], &[p("n.txt")], &paths, "Add n\n\nBody").unwrap();
        assert!(head(&root).starts_with(&id), "{id}");
        assert_eq!(show(&root, "HEAD:a.txt"), "a on disk\n");
        assert_eq!(show(&root, "HEAD:n.txt"), "new\n");
        assert_eq!(show(&root, "HEAD:x.txt"), "x base\n");
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:b.txt"]));
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:c.txt"]));
        assert_eq!(rows(&root), [("x.txt".to_string(), Category::Staged)]);
        assert_eq!(message(&root).trim_end(), "Add n\n\nBody");
    }

    #[test]
    fn blank_messages_and_empty_lists_are_refused_before_git_runs() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        let (index, before) = (fs::read(root.join(".git/index")).unwrap(), head(&root));
        for blank in ["", "  ", "\n\t\n"] {
            assert!(is_blank(blank));
            assert!(commit(&root, &[], &[], &[p("a.txt")], blank).is_err());
        }
        assert!(commit(&root, &[], &[], &[], "msg").is_err());
        assert!(stage(&root, &[]).is_err());
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(head(&root), before);
        assert!(!is_blank(" a "));
    }

    #[test]
    fn a_rejecting_hook_shows_its_message_and_commits_nothing() {
        let (dir, root) = repo();
        let hook = dir.path().join("hooks/pre-commit");
        fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 1\n").unwrap();
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        let before = head(&root);
        let err = commit(&root, &[], &[], &[p("a.txt")], "msg")
            .unwrap_err()
            .to_string();
        assert!(err.contains("lint failed"), "{err}");
        assert_eq!(head(&root), before);
    }

    #[test]
    fn a_locked_index_is_reported() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join(".git/index.lock"), "").unwrap();
        let err = stage(&root, &[p("a.txt")]).unwrap_err().to_string();
        assert!(err.contains("index.lock"), "{err}");
    }

    #[test]
    fn a_staged_rename_commits_both_paths() {
        let (_dir, root) = repo();
        git_ok(&root, &["mv", "a.txt", "renamed.txt"]);
        commit(
            &root,
            &[p("a.txt")],
            &[],
            &[p("renamed.txt"), p("a.txt")],
            "Rename",
        )
        .unwrap();
        assert_eq!(show(&root, "HEAD:renamed.txt"), "a base\n");
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:a.txt"]));
        assert!(rows(&root).is_empty());
    }

    #[test]
    fn a_staged_deletion_of_a_file_still_on_disk_is_refused() {
        let (_dir, root) = repo();
        git_ok(&root, &["rm", "-q", "--cached", "x.txt"]);
        fs::write(root.join("x.txt"), "x local\n").unwrap();
        let before = head(&root);
        // Listed twice (Staged deleted and Untracked), with one check, as Review shows it.
        let err = commit_checked(&root, &["x.txt"], "Stop tracking x")
            .unwrap_err()
            .to_string();
        assert!(err.contains("x.txt") && err.contains("on disk"), "{err}");
        assert_eq!(head(&root), before);
        assert_eq!(
            rows(&root),
            [
                ("x.txt".to_string(), Category::Staged),
                ("x.txt".to_string(), Category::Untracked)
            ]
        );
    }

    #[test]
    fn a_rename_whose_old_name_is_back_on_disk_is_refused() {
        let (_dir, root) = repo();
        git_ok(&root, &["mv", "a.txt", "renamed.txt"]);
        fs::write(root.join("a.txt"), "a again\n").unwrap();
        let before = head(&root);
        let err = commit(
            &root,
            &[p("a.txt")],
            &[],
            &[p("renamed.txt"), p("a.txt")],
            "Rename",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("a.txt") && err.contains("on disk"), "{err}");
        assert_eq!(head(&root), before);
    }

    #[test]
    fn the_first_commit_of_a_new_repository_works() {
        let (_dir, root) = empty_repo();
        fs::write(root.join("f.txt"), "first\n").unwrap();
        commit(&root, &[], &[p("f.txt")], &[p("f.txt")], "First").unwrap();
        assert_eq!(show(&root, "HEAD:f.txt"), "first\n");
    }

    #[test]
    fn an_added_then_deleted_file_does_not_stop_the_commit() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join("n.txt"), "new\n").unwrap();
        git_ok(&root, &["add", "n.txt"]);
        fs::remove_file(root.join("n.txt")).unwrap();
        commit_checked(&root, &["a.txt", "n.txt"], "Change a").unwrap();
        assert_eq!(show(&root, "HEAD:a.txt"), "a changed\n");
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:n.txt"]));
        assert!(rows(&root).is_empty());
    }

    #[test]
    fn a_renamed_then_deleted_file_commits_the_deletion() {
        let (_dir, root) = repo();
        git_ok(&root, &["mv", "a.txt", "renamed.txt"]);
        fs::remove_file(root.join("renamed.txt")).unwrap();
        commit_checked(&root, &["renamed.txt"], "Remove a").unwrap();
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:a.txt"]));
        assert!(git_fails(&root, &["cat-file", "-e", "HEAD:renamed.txt"]));
        assert!(rows(&root).is_empty());
    }

    #[test]
    fn a_rejected_commit_leaves_the_index_as_it_was() {
        let (dir, root) = repo();
        fs::write(root.join("a.txt"), "a staged\n").unwrap();
        stage(&root, &[p("a.txt")]).unwrap();
        fs::write(root.join("a.txt"), "a on disk\n").unwrap();
        fs::write(root.join("b.txt"), "b changed\n").unwrap();
        let hook = dir.path().join("hooks/pre-commit");
        fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        assert!(commit_checked(&root, &["a.txt", "b.txt"], "msg").is_err());
        assert!(
            fs::read(root.join(".git/index")).unwrap() == index,
            "a rejected commit changed .git/index"
        );
    }

    #[test]
    fn a_rejected_commit_leaves_checked_new_files_untracked() {
        let (dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join("n.txt"), "new\n").unwrap();
        // Like a formatter hook: it changes the new file, then rejects the commit.
        let hook = dir.path().join("hooks/pre-commit");
        fs::write(&hook, "#!/bin/sh\necho formatted >> n.txt\nexit 1\n").unwrap();
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert!(commit_checked(&root, &["a.txt", "n.txt"], "msg").is_err());
        assert_eq!(
            rows(&root),
            [
                ("a.txt".to_string(), Category::Unstaged),
                ("n.txt".to_string(), Category::Untracked)
            ]
        );
        assert_eq!(
            fs::read_to_string(root.join("n.txt")).unwrap(),
            "new\nformatted\n"
        );
    }

    #[test]
    fn more_paths_than_a_command_line_holds_are_committed() {
        let (_dir, root) = empty_repo();
        // 1.2 MB of names: more than macOS takes on one command line (1 MiB).
        let names: Vec<GitPath> = (0..6000)
            .map(|i| p(&format!("{i:04}-{}.txt", "x".repeat(190))))
            .collect();
        for name in &names {
            fs::write(root.join(name.as_path()), "").unwrap();
        }
        commit(&root, &[], &names, &names, "Many").unwrap();
        let tree = git_ok(&root, &["ls-tree", "--name-only", "HEAD"]);
        assert_eq!(tree.lines().count(), names.len());
    }
}
