//! Review's Push and Force Push of the checked-out branch.

use std::ffi::OsStr;
use std::path::Path;

use anyhow::{Result, bail};

use super::git::{self, os};

/// Pushes the checked-out branch to its upstream; a branch without one goes to `origin`, which
/// becomes its upstream. `force` replaces the remote branch, but only while it is where this
/// clone last saw it (`--force-with-lease`), so commits that others pushed meanwhile stay.
/// Returns the text to show.
pub fn push(worktree: &Path, force: bool) -> Result<String> {
    let head = [os("symbolic-ref"), os("--quiet"), os("--short"), os("HEAD")];
    let symbolic = git::run(worktree, &head, 4096)?;
    if symbolic.code != Some(0) {
        bail!("HEAD is detached: check out a branch to push it.");
    }
    let branch = symbolic.text();
    let config = |key: String| -> Result<Option<String>> {
        let out = git::run(
            worktree,
            &[os("config"), os("--get"), OsStr::new(&key)],
            4096,
        )?;
        Ok((out.code == Some(0))
            .then(|| out.text())
            .filter(|v| !v.is_empty()))
    };
    let upstream = (
        config(format!("branch.{branch}.remote"))?,
        config(format!("branch.{branch}.merge"))?,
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::review::commit::tests::{git_ok, repo};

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
        let other = dir.path().join("other");
        git_ok(
            dir.path(),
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
}
