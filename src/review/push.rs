//! Review's Pull, Push and Force Push of the checked-out branch.

use std::ffi::OsStr;
use std::path::Path;

use anyhow::{Result, anyhow, bail};

use super::git::{self, os};

/// The checked-out branch; `None` when HEAD is detached. Not `--short`: it gives `heads/main`
/// when a tag is also named `main`.
fn checked_out_branch(worktree: &Path) -> Result<Option<String>> {
    let head = [os("symbolic-ref"), os("--quiet"), os("HEAD")];
    let out = git::run(worktree, &head, 4096)?;
    let name = out.text();
    Ok((out.code == Some(0))
        .then(|| name.strip_prefix("refs/heads/").map(str::to_string))
        .flatten())
}

fn config(worktree: &Path, key: &str) -> Result<Option<String>> {
    let out = git::run(
        worktree,
        &[os("config"), os("--get"), OsStr::new(key)],
        4096,
    )?;
    Ok((out.code == Some(0))
        .then(|| out.text())
        .filter(|v| !v.is_empty()))
}

/// Pushes the checked-out branch to its upstream; a branch without one goes to `origin`, which
/// becomes its upstream. `force` replaces the remote branch, but only while it is where this
/// clone last saw it (`--force-with-lease`), so commits that others pushed meanwhile stay.
/// Returns the text to show.
pub fn push(worktree: &Path, force: bool) -> Result<String> {
    let Some(branch) = checked_out_branch(worktree)? else {
        bail!("HEAD is detached: check out a branch to push it.");
    };
    let upstream = (
        config(worktree, &format!("branch.{branch}.remote"))?,
        config(worktree, &format!("branch.{branch}.merge"))?,
    );
    let (remote, target, new_upstream) = match upstream {
        (Some(remote), Some(merge)) if remote != "." => (remote, merge, false),
        _ => {
            let remotes = git::run(worktree, &[os("remote")], 64 * 1024)?.ok()?.text();
            if !remotes.lines().any(|r| r == "origin") {
                bail!(
                    "{branch} has no upstream and there is no remote named origin. Push it from \
                     the Terminal."
                );
            }
            ("origin".to_string(), format!("refs/heads/{branch}"), true)
        }
    };
    let refspec = format!("HEAD:{target}");
    let mut args = vec![os("push")];
    if force {
        args.push(os("--force-with-lease"));
    }
    if new_upstream {
        args.push(os("--set-upstream"));
    }
    args.extend([OsStr::new(&remote), OsStr::new(&refspec)]);
    let out = git::run(worktree, &args, 1024 * 1024)?.ok()?;
    let name = format!(
        "{remote}/{}",
        target.strip_prefix("refs/heads/").unwrap_or(&target)
    );
    if out.stderr.contains("Everything up-to-date") {
        return Ok(format!("{name} is up to date."));
    }
    let done = if force { "Force pushed" } else { "Pushed" };
    Ok(format!("{done} {branch} to {name}."))
}

/// Rebases the checked-out branch onto its upstream (`git pull --rebase`). Refuses a detached
/// HEAD, a branch without upstream, uncommitted changes and a rebase in progress. A rebase that
/// stops (on a conflict) is aborted, so the branch and its files stay as they were. Returns the
/// text to show.
pub fn pull(worktree: &Path) -> Result<String> {
    if rebase_in_progress(worktree)? {
        bail!("A rebase is in progress. Finish or abort it in the Terminal first.");
    }
    let Some(branch) = checked_out_branch(worktree)? else {
        bail!("HEAD is detached: check out a branch to pull into it.");
    };
    let (Some(remote), Some(merge)) = (
        config(worktree, &format!("branch.{branch}.remote"))?,
        config(worktree, &format!("branch.{branch}.merge"))?,
    ) else {
        bail!("{branch} has no upstream to pull from. Push it first, or set one in the Terminal.");
    };
    let merge = merge.strip_prefix("refs/heads/").unwrap_or(&merge);
    let upstream = match remote.as_str() {
        "." => merge.to_string(),
        remote => format!("{remote}/{merge}"),
    };
    let status = [os("status"), os("--porcelain"), os("--untracked-files=no")];
    let changes = git::run(worktree, &status, 64 * 1024)?.ok()?.text();
    if !changes.is_empty() {
        bail!("{branch} has uncommitted changes. Commit or stash them, then pull.");
    }
    let head = || -> Result<String> {
        let rev = [os("rev-parse"), os("--verify"), os("HEAD")];
        Ok(git::run(worktree, &rev, 4096)?.ok()?.text())
    };
    let before = head()?;
    let pull = [
        os("pull"),
        os("--quiet"),
        os("--rebase"),
        os("--no-autostash"),
    ];
    let out = git::run(worktree, &pull, 1024 * 1024)?;
    if out.code != Some(0) && rebase_in_progress(worktree)? {
        return Err(abort_rebase(worktree, &branch, &upstream, &out.stderr));
    }
    out.ok()?;
    if head()? == before {
        return Ok(format!("{branch} is up to date with {upstream}."));
    }
    let range = format!("{before}..@{{u}}");
    let count = git::run(
        worktree,
        &[os("rev-list"), os("--count"), OsStr::new(&range)],
        4096,
    )?
    .ok()
    .map_or(0, |out| out.text().parse().unwrap_or(0));
    Ok(match count {
        0 => format!("Rebased {branch} onto {upstream}."),
        1 => format!("Pulled 1 commit into {branch} from {upstream}."),
        n => format!("Pulled {n} commits into {branch} from {upstream}."),
    })
}

/// A rebase (or `git am`) is stopped in this worktree.
fn rebase_in_progress(worktree: &Path) -> Result<bool> {
    let args = [
        os("rev-parse"),
        os("--path-format=absolute"),
        os("--git-path"),
        os("rebase-merge"),
        os("--git-path"),
        os("rebase-apply"),
    ];
    let out = git::run(worktree, &args, 4096)?.ok()?;
    Ok(out.text().lines().any(|p| Path::new(p).exists()))
}

/// Aborts the rebase that Pull started and stopped, and says why it stopped.
fn abort_rebase(worktree: &Path, branch: &str, upstream: &str, stderr: &str) -> anyhow::Error {
    let unmerged = [os("diff"), os("--name-only"), os("--diff-filter=U")];
    let files = git::run(worktree, &unmerged, 64 * 1024)
        .map(|out| out.text())
        .unwrap_or_default();
    let files: Vec<&str> = files.lines().collect();
    let shown = files[..files.len().min(5)].join(", ");
    let why = match files.len() {
        0 => format!("stopped: {}", stderr.trim()),
        1 => format!("stopped on a conflict in {shown}."),
        2..=5 => format!("stopped on conflicts in {shown}."),
        n => format!("stopped on conflicts in {shown} and {} more files.", n - 5),
    };
    let what = format!("Rebasing {branch} onto {upstream} {why}");
    match git::run(worktree, &[os("rebase"), os("--abort")], 64 * 1024).and_then(|o| o.ok()) {
        Ok(_) => anyhow!("{what}\n\nRAD aborted the rebase: {branch} and its files are as before."),
        Err(e) => anyhow!(
            "{what}\n\nRAD could not abort the rebase ({e:#}). Finish or abort it in the Terminal."
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::review::commit::tests::{git_fails, git_ok, repo};

    /// A bare repository next to `root`, added as `origin`.
    fn add_origin(root: &Path) -> PathBuf {
        let remote = root.parent().unwrap().join("remote.git");
        git_ok(root, &["init", "--bare", "-q", remote.to_str().unwrap()]);
        git_ok(root, &["remote", "add", "origin", remote.to_str().unwrap()]);
        remote
    }

    fn head(dir: &Path, rev: &str) -> String {
        git_ok(dir, &["rev-parse", rev]).trim().to_string()
    }

    fn branch(root: &Path) -> String {
        git_ok(root, &["symbolic-ref", "--short", "HEAD"])
            .trim()
            .to_string()
    }

    /// A second clone of `remote`, as on someone else's computer.
    fn other_clone(dir: &Path, remote: &Path) -> PathBuf {
        let other = dir.join("other");
        git_ok(
            dir,
            &[
                "clone",
                "-q",
                remote.to_str().unwrap(),
                other.to_str().unwrap(),
            ],
        );
        for (key, value) in [("user.name", "Other"), ("user.email", "o@example.invalid")] {
            git_ok(&other, &["config", key, value]);
        }
        other
    }

    /// Publishes `root` to a new `origin`; then a second clone pushes a commit that changes
    /// `file`. Returns the second clone and its commit.
    fn theirs(dir: &Path, root: &Path, file: &str) -> (PathBuf, String) {
        let remote = add_origin(root);
        push(root, false).unwrap();
        let other = other_clone(dir, &remote);
        std::fs::write(other.join(file), "theirs\n").unwrap();
        git_ok(&other, &["commit", "-qam", "theirs"]);
        git_ok(&other, &["push", "-q", "origin", "HEAD"]);
        let id = head(&other, "HEAD");
        (other, id)
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap()
    }

    #[test]
    fn push_publishes_the_branch_and_sets_its_upstream() {
        let (_dir, root) = repo();
        let remote = add_origin(&root);
        let b = branch(&root);
        let text = push(&root, false).unwrap();
        assert!(text.contains(&format!("origin/{b}")), "{text}");
        assert_eq!(head(&remote, &b), head(&root, "HEAD"));
        assert_eq!(
            git_ok(&root, &["config", &format!("branch.{b}.remote")]).trim(),
            "origin"
        );
        std::fs::write(root.join("a.txt"), "a again\n").unwrap();
        git_ok(&root, &["commit", "-qam", "again"]);
        push(&root, false).unwrap();
        assert_eq!(head(&remote, &b), head(&root, "HEAD"));
        let again = push(&root, false).unwrap();
        assert!(again.contains("up to date"), "{again}");
    }

    #[test]
    fn a_rewritten_branch_needs_force_push() {
        let (_dir, root) = repo();
        let remote = add_origin(&root);
        let b = branch(&root);
        push(&root, false).unwrap();
        git_ok(&root, &["commit", "--amend", "-qm", "rewritten"]);
        let err = push(&root, false).unwrap_err().to_string();
        assert!(err.contains("rejected"), "{err}");
        let text = push(&root, true).unwrap();
        assert!(text.starts_with("Force pushed"), "{text}");
        assert_eq!(head(&remote, &b), head(&root, "HEAD"));
    }

    #[test]
    fn force_push_keeps_commits_it_has_not_seen() {
        let (dir, root) = repo();
        let remote = add_origin(&root);
        let b = branch(&root);
        push(&root, false).unwrap();
        // Someone else pushes a commit that this clone has not fetched.
        let other = other_clone(dir.path(), &remote);
        git_ok(&other, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
        git_ok(&other, &["push", "-q", "origin", &b]);
        let theirs = head(&remote, &b);
        git_ok(&root, &["commit", "--amend", "-qm", "mine"]);
        assert!(push(&root, true).is_err());
        assert_eq!(head(&remote, &b), theirs);
    }

    #[test]
    fn a_detached_head_or_a_missing_remote_is_refused() {
        let (_dir, root) = repo();
        let err = push(&root, false).unwrap_err().to_string();
        assert!(
            err.contains("no upstream") && err.contains("origin"),
            "{err}"
        );
        git_ok(&root, &["checkout", "-q", "--detach"]);
        let err = push(&root, false).unwrap_err().to_string();
        assert!(err.contains("detached"), "{err}");
    }

    #[test]
    fn pull_brings_in_new_commits() {
        let (dir, root) = repo();
        let (_other, id) = theirs(dir.path(), &root, "a.txt");
        let b = branch(&root);
        // Untracked files do not stop Pull.
        std::fs::write(root.join("new.txt"), "untracked\n").unwrap();
        let text = pull(&root).unwrap();
        assert_eq!(text, format!("Pulled 1 commit into {b} from origin/{b}."));
        assert_eq!(head(&root, "HEAD"), id);
        assert_eq!(read(&root, "a.txt"), "theirs\n");
        assert_eq!(read(&root, "new.txt"), "untracked\n");
    }

    #[test]
    fn pull_rebases_local_commits_onto_new_ones() {
        let (dir, root) = repo();
        let (other, _) = theirs(dir.path(), &root, "a.txt");
        std::fs::write(other.join("c.txt"), "theirs too\n").unwrap();
        git_ok(&other, &["commit", "-qam", "theirs too"]);
        git_ok(&other, &["push", "-q", "origin", "HEAD"]);
        std::fs::write(root.join("b.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        let b = branch(&root);
        let text = pull(&root).unwrap();
        assert_eq!(text, format!("Pulled 2 commits into {b} from origin/{b}."));
        assert_eq!(head(&root, "HEAD~1"), head(&other, "HEAD"));
        assert_eq!(git_ok(&root, &["log", "-1", "--format=%s"]).trim(), "mine");
        assert_eq!(git_ok(&root, &["rev-list", "--merges", "HEAD"]), "");
        assert_eq!(read(&root, "a.txt"), "theirs\n");
        assert_eq!(read(&root, "b.txt"), "mine\n");
    }

    #[test]
    fn a_conflict_aborts_the_rebase_and_names_the_file() {
        let (dir, root) = repo();
        theirs(dir.path(), &root, "a.txt");
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        let b = branch(&root);
        let before = head(&root, "HEAD");
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("conflict in a.txt"), "{err}");
        assert!(err.contains("aborted"), "{err}");
        assert_eq!(branch(&root), b);
        assert_eq!(head(&root, "HEAD"), before);
        assert!(!root.join(".git/rebase-merge").exists());
        assert_eq!(git_ok(&root, &["status", "--porcelain"]), "");
        assert_eq!(read(&root, "a.txt"), "mine\n");
    }

    #[test]
    fn uncommitted_changes_stop_pull() {
        let (dir, root) = repo();
        theirs(dir.path(), &root, "a.txt");
        let before = head(&root, "HEAD");
        std::fs::write(root.join("b.txt"), "unsaved\n").unwrap();
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("uncommitted changes"), "{err}");
        git_ok(&root, &["add", "b.txt"]);
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("Commit or stash them, then pull"), "{err}");
        assert_eq!(head(&root, "HEAD"), before);
        assert_eq!(read(&root, "b.txt"), "unsaved\n");
        assert_eq!(git_ok(&root, &["status", "--porcelain"]), "M  b.txt\n");
    }

    #[test]
    fn a_tag_named_like_the_branch_changes_nothing() {
        let (dir, root) = repo();
        let b = branch(&root);
        theirs(dir.path(), &root, "a.txt");
        git_ok(&root, &["tag", &b]);
        assert_eq!(
            pull(&root).unwrap(),
            format!("Pulled 1 commit into {b} from origin/{b}.")
        );
        std::fs::write(root.join("b.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        assert_eq!(
            push(&root, false).unwrap(),
            format!("Pushed {b} to origin/{b}.")
        );
        let merge = format!("branch.{b}.merge");
        assert_eq!(
            git_ok(&root, &["config", &merge]).trim(),
            format!("refs/heads/{b}")
        );
    }

    #[test]
    fn pull_without_upstream_or_on_a_detached_head_is_refused() {
        let (_dir, root) = repo();
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("no upstream"), "{err}");
        git_ok(&root, &["checkout", "-q", "--detach"]);
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("detached"), "{err}");
    }

    #[test]
    fn pull_with_nothing_new_says_up_to_date() {
        let (_dir, root) = repo();
        add_origin(&root);
        push(&root, false).unwrap();
        let b = branch(&root);
        assert_eq!(
            pull(&root).unwrap(),
            format!("{b} is up to date with origin/{b}.")
        );
    }

    #[test]
    fn a_rebase_already_in_progress_is_left_alone() {
        let (_dir, root) = repo();
        add_origin(&root);
        push(&root, false).unwrap();
        let b = branch(&root);
        git_ok(&root, &["checkout", "-q", "-b", "side"]);
        std::fs::write(root.join("a.txt"), "side\n").unwrap();
        git_ok(&root, &["commit", "-qam", "side"]);
        git_ok(&root, &["checkout", "-q", &b]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        assert!(git_fails(&root, &["rebase", "side"]));
        let err = pull(&root).unwrap_err().to_string();
        assert!(err.contains("rebase is in progress"), "{err}");
        assert!(root.join(".git/rebase-merge").exists());
    }
}
