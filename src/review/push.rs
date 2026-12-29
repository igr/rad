//! Review's Pull, Update, Push and Force Push of the checked-out branch, the local and origin's
//! branches for the Tree's picker, Checkout of a branch or a tag, the update of a branch that is
//! not checked out, and origin's GitHub pages.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use anyhow::{Result, anyhow, bail};

use super::branch::{DEFAULT_BASES, check_base, resolve};
use super::git::{self, os};
use crate::browse::document::percent_encode;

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
            if !has_origin(worktree)? {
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
    let out = git::run(worktree, &args, 1024 * 1024)?;
    if out.code != Some(0) {
        // Git passes a pre-push hook's stdout on to its own stdout; it comes before Git's error.
        bail!(
            "{}",
            format!("{}\n{}", out.text(), out.stderr.trim()).trim()
        );
    }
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

fn has_origin(worktree: &Path) -> Result<bool> {
    let remotes = git::run(worktree, &[os("remote")], 64 * 1024)?.ok()?.text();
    Ok(remotes.lines().any(|r| r == "origin"))
}

/// The GitHub page of origin, such as `https://github.com/owner/repo`; `None` when origin is
/// not on GitHub.
pub fn origin_web_url(worktree: &Path) -> Option<String> {
    github_web_url(&config(worktree, "remote.origin.url").ok()??)
}

/// The GitHub page of a remote URL in any of Git's forms: `git@github.com:owner/repo.git`,
/// `ssh://`, `https://` (a user name or token is dropped) and `git://`.
fn github_web_url(remote: &str) -> Option<String> {
    let (host, path) = match remote.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        // The scp form, `[user@]host:path`, has no slash before its colon.
        None => remote
            .split_once(':')
            .filter(|(host, _)| !host.contains('/'))?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let path = path.trim_matches('/');
    let (owner, repo) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    (!owner.is_empty() && !repo.is_empty() && !repo.contains('/'))
        .then(|| format!("https://github.com/{owner}/{repo}"))
}

/// GitHub's page that opens a pull request for `branch`.
pub fn pull_request_url(web: &str, branch: &str) -> String {
    format!("{web}/pull/new/{}", percent_encode(branch.as_bytes()))
}

pub fn commit_url(web: &str, id: &str) -> String {
    format!("{web}/commit/{id}")
}

/// GitHub's page of origin's branch `name`.
pub fn branch_url(web: &str, name: &str) -> String {
    format!("{web}/tree/{}", percent_encode(name.as_bytes()))
}

/// GitHub's page of the file at `path` (from the worktree's root) in commit `id`. With `lines`, the
/// first and the last from 1, the page marks them; `?plain=1` shows a Markdown file as text, as
/// lines need.
pub fn file_url(web: &str, id: &str, path: &Path, lines: Option<(usize, usize)>) -> String {
    let page = format!(
        "{web}/blob/{id}/{}",
        percent_encode(path.as_os_str().as_bytes())
    );
    match lines {
        Some((first, last)) if first == last => format!("{page}?plain=1#L{first}"),
        Some((first, last)) => format!("{page}?plain=1#L{first}-L{last}"),
        None => page,
    }
}

/// The GitHub link of `file` in the last commit (HEAD) of its worktree, with `lines` marked (see
/// [`file_url`]). The error says why there is none.
pub fn github_link(file: &Path, lines: Option<(usize, usize)>) -> Result<String> {
    let not_in_git = || anyhow!("the file is not in a Git repository");
    let folder = file.parent().ok_or_else(not_in_git)?;
    let info = git::discover(folder)?.ok_or_else(not_in_git)?;
    let web = origin_web_url(&info.root)
        .ok_or_else(|| anyhow!("the origin of the repository is not on GitHub"))?;
    let id =
        resolve(&info.root, "HEAD")?.ok_or_else(|| anyhow!("the repository has no commit yet"))?;
    // Git gives the root with its links resolved.
    let file = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let path = file.strip_prefix(&info.root).map_err(|_| not_in_git())?;
    let mut spec = OsString::from(format!("{id}:"));
    spec.push(path);
    let found = git::run(&info.root, &[os("cat-file"), os("-e"), &spec], 4096)?;
    if found.code != Some(0) {
        bail!("the file is not in the last commit");
    }
    Ok(file_url(&web, &id, path, lines))
}

/// A branch and its last commit.
#[derive(Clone, Debug, PartialEq)]
pub struct BranchTip {
    /// The name without `refs/heads/` or `origin/`.
    pub name: String,
    pub subject: String,
    /// The last commit's age, such as "2 hours ago".
    pub when: String,
    /// The remote branch that a local branch follows, such as `origin/main`.
    pub upstream: Option<String>,
}

/// The branches of the Tree's picker, each list newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BranchLists {
    pub local: Vec<BranchTip>,
    pub origin: Vec<BranchTip>,
}

/// Fetches origin's branches and drops the ones origin no longer has (`--prune`). Without a
/// remote named origin there is nothing to fetch.
pub fn fetch_origin(worktree: &Path) -> Result<()> {
    if !has_origin(worktree)? {
        return Ok(());
    }
    let fetch = [os("fetch"), os("--quiet"), os("--prune"), os("origin")];
    git::run(worktree, &fetch, 1024 * 1024)?.ok()?;
    Ok(())
}

/// The branches under `refs`, newest first (by the date of the last commit), with `lstrip`
/// parts of their ref names taken off. Symbolic refs, such as `origin/HEAD`, are left out.
fn branch_tips(worktree: &Path, refs: &str, lstrip: u8) -> Result<Vec<BranchTip>> {
    let format = format!(
        "--format=%(refname:lstrip={lstrip})%1f%(symref)%1f%(subject)%1f%(committerdate:relative)\
         %1f%(upstream:short)%1f%(upstream:remotename)"
    );
    let args = [
        os("for-each-ref"),
        os("--sort=-committerdate"),
        OsStr::new(&format),
        OsStr::new(refs),
    ];
    let out = git::run(worktree, &args, 4 * 1024 * 1024)?.ok()?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| match line.split('\x1f').collect::<Vec<_>>()[..] {
            [name, "", subject, when, upstream, remote] => Some(BranchTip {
                name: name.to_string(),
                subject: subject.to_string(),
                when: when.to_string(),
                // The remote `.` is this repository: a local branch follows another one.
                upstream: (!remote.is_empty() && remote != ".").then(|| upstream.to_string()),
            }),
            _ => None,
        })
        .collect())
}

/// The local branches, newest first.
pub fn local_branches(worktree: &Path) -> Result<Vec<BranchTip>> {
    branch_tips(worktree, "refs/heads/", 2)
}

/// Origin's branches from the last fetch, newest first, without `origin/HEAD`. None without a
/// remote named origin.
pub fn origin_branches(worktree: &Path) -> Result<Vec<BranchTip>> {
    if !has_origin(worktree)? {
        return Ok(Vec::new());
    }
    branch_tips(worktree, "refs/remotes/origin/", 3)
}

pub fn branch_lists(worktree: &Path) -> Result<BranchLists> {
    Ok(BranchLists {
        local: local_branches(worktree)?,
        origin: origin_branches(worktree)?,
    })
}

/// Checks out origin's branch `name`: switches to the local branch of that name, or creates it
/// tracking `origin/<name>`. Takes the uncommitted changes along, as `carrying` does, and refuses a
/// rebase in progress, as Pull does. Returns the text to show.
pub fn checkout(worktree: &Path, name: &str) -> Result<String> {
    if rebase_in_progress(worktree)? {
        bail!("A rebase is in progress. Finish or abort it in the Terminal first.");
    }
    let current = checked_out_branch(worktree)?;
    if current.as_deref() == Some(name) {
        return Ok(format!("{name} is already checked out."));
    }
    let check_out = || switch_to(worktree, name);
    let (tracking, changes) = carrying(worktree, current.as_deref(), name, check_out)?;
    Ok(match (tracking, changes) {
        (Some(tracking), true) => {
            format!("Checked out {name}, tracking {tracking}, with your changes.")
        }
        (Some(tracking), false) => format!("Checked out {name}, tracking {tracking}."),
        (None, true) => format!("Switched to {name} with your changes."),
        (None, false) => format!("Switched to {name}."),
    })
}

/// Switches to the local branch `name`, or creates it tracking `origin/<name>` and returns
/// `origin/<name>`.
fn switch_to(worktree: &Path, name: &str) -> Result<Option<String>> {
    let local = resolve(worktree, &format!("refs/heads/{name}"))?.is_some();
    let tracking = format!("origin/{name}");
    let args = if local {
        vec![os("switch"), os("--quiet"), OsStr::new(name)]
    } else {
        vec![os("switch"), os("--quiet"), os("--track"), os(&tracking)]
    };
    git::run(worktree, &args, 1024 * 1024)?.ok()?;
    Ok((!local).then_some(tracking))
}

/// Runs `check_out`, which checks out `to`, and takes the uncommitted changes along: Git stashes
/// them, new files too, and applies the stash after the checkout. When the checkout fails, or the
/// stash does not apply on `to`, RAD goes back and applies the stash where it was made, so the
/// changes are as before. `current`: the checked-out branch. Returns what `check_out` returned,
/// and whether there were changes to take along.
fn carrying<T>(
    worktree: &Path,
    current: Option<&str>,
    to: &str,
    check_out: impl FnOnce() -> Result<T>,
) -> Result<(T, bool)> {
    let Some(head) = resolve(worktree, "HEAD")? else {
        // No commit yet, so nothing to stash on: Git itself refuses to overwrite the files.
        return Ok((check_out()?, false));
    };
    let from = current.map_or_else(|| head[..7].to_string(), str::to_string);
    let before = resolve(worktree, "refs/stash")?;
    let message = format!("RAD Checkout from {from} to {to}");
    let stash = [
        os("stash"),
        os("push"),
        os("--include-untracked"),
        os("--quiet"),
        os("--message"),
        OsStr::new(&message),
    ];
    git::run_with_magic_pathspecs(worktree, &stash, 64 * 1024)?.ok()?;
    let stashed = resolve(worktree, "refs/stash")?.filter(|id| Some(id) != before.as_ref());
    let Some(id) = stashed else {
        return Ok((check_out()?, false));
    };
    let in_stash = |e: anyhow::Error| {
        anyhow!(
            "{e:#}\n\nYour changes are in the stash \"{message}\". Apply them with git stash pop in the Terminal."
        )
    };
    let pop = [os("stash"), os("pop"), os("--quiet")];
    let done = match check_out() {
        Ok(done) => done,
        Err(e) => {
            git::run(worktree, &pop, 1024 * 1024)?
                .ok()
                .map_err(in_stash)?;
            bail!("{e:#}\n\nYour changes are still on {from}.");
        }
    };
    let out = git::run(worktree, &pop, 1024 * 1024)?;
    if out.code == Some(0) {
        return Ok((done, true));
    }
    let files = stash_conflicts(worktree, &out.stderr)?;
    let why = match files.as_slice() {
        [] => format!("Your changes do not apply on {to}: {}", out.stderr.trim()),
        files => format!("Your changes to {} conflict with {to}", file_list(files)),
    };
    if resolve(worktree, "refs/stash")?.as_deref() != Some(id.as_str()) {
        bail!(
            "{why}. Git did not keep the stash, so RAD stayed on {to}: your changes are in the files."
        );
    }
    go_back(worktree, &id, current.unwrap_or(&head))
        .map_err(|e| in_stash(anyhow!("{why}. RAD could not go back to {from}: {e:#}")))?;
    bail!("{why}. RAD went back to {from} and put your changes back.")
}

/// Undoes a stash `id` that did not apply, which Git kept: it resets the files of the branch and
/// removes the new files that the stash put back, then checks out `to`, a branch or a commit,
/// where the stash was made, and applies the stash there.
fn go_back(worktree: &Path, id: &str, to: &str) -> Result<()> {
    let reset = [os("reset"), os("--hard"), os("--quiet")];
    git::run(worktree, &reset, 64 * 1024)?.ok()?;
    let files = [
        os("ls-tree"),
        os("-r"),
        os("-z"),
        os("--name-only"),
        os("--full-tree"),
        os("HEAD"),
    ];
    let out = git::run(worktree, &files, 256 * 1024 * 1024)?.ok()?;
    let tracked: HashSet<String> = nul_list(&out.stdout).into_iter().collect();
    for file in stashed_new_files(worktree, id)? {
        if !tracked.contains(&file) {
            let _ = std::fs::remove_file(worktree.join(file));
        }
    }
    let branch = resolve(worktree, &format!("refs/heads/{to}"))?.is_some();
    let back = if branch {
        vec![os("switch"), os("--quiet"), OsStr::new(to)]
    } else {
        vec![os("switch"), os("--quiet"), os("--detach"), OsStr::new(to)]
    };
    git::run(worktree, &back, 1024 * 1024)?.ok()?;
    let pop = [os("stash"), os("pop"), os("--quiet")];
    git::run(worktree, &pop, 1024 * 1024)?.ok()?;
    Ok(())
}

/// The new files that the stash `id` holds, in its third commit.
fn stashed_new_files(worktree: &Path, id: &str) -> Result<Vec<String>> {
    let Some(new) = resolve(worktree, &format!("{id}^3"))? else {
        return Ok(Vec::new());
    };
    let list = [
        os("ls-tree"),
        os("-r"),
        os("-z"),
        os("--name-only"),
        os("--full-tree"),
        OsStr::new(&new),
    ];
    Ok(nul_list(
        &git::run(worktree, &list, 64 * 1024 * 1024)?.ok()?.stdout,
    ))
}

/// The files that a stash did not apply on: those with conflicts, and the new files of the stash
/// that the checked-out branch has too, which Git names in its `stderr`.
fn stash_conflicts(worktree: &Path, stderr: &str) -> Result<Vec<String>> {
    let unmerged = [
        os("diff"),
        os("--name-only"),
        os("-z"),
        os("--diff-filter=U"),
    ];
    let out = git::run(worktree, &unmerged, 1024 * 1024)?.ok()?;
    let mut files = nul_list(&out.stdout);
    files.extend(
        stderr
            .lines()
            .filter_map(|l| l.strip_suffix(" already exists, no checkout"))
            .map(str::to_string),
    );
    files.sort();
    files.dedup();
    Ok(files)
}

fn nul_list(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect()
}

/// `a.txt`, `a.txt and b.txt`, `a.txt, b.txt and c.txt`; past three files, the count of the rest.
fn file_list(files: &[String]) -> String {
    match files {
        [one] => one.clone(),
        [first @ .., last] if files.len() <= 3 => format!("{} and {last}", first.join(", ")),
        _ => format!(
            "{} and {} more files",
            files[..3].join(", "),
            files.len() - 3
        ),
    }
}

/// Checks out the tag `name`: HEAD is detached at its commit. Takes the uncommitted changes along
/// and refuses a rebase in progress, as Checkout of a branch does. Returns the text to show.
pub fn checkout_tag(worktree: &Path, name: &str) -> Result<String> {
    if rebase_in_progress(worktree)? {
        bail!("A rebase is in progress. Finish or abort it in the Terminal first.");
    }
    let current = checked_out_branch(worktree)?;
    let tag = format!("refs/tags/{name}");
    let switch = [
        os("switch"),
        os("--quiet"),
        os("--detach"),
        OsStr::new(&tag),
    ];
    let to = format!("tag {name}");
    let check_out = || git::run(worktree, &switch, 1024 * 1024)?.ok().map(drop);
    let ((), changes) = carrying(worktree, current.as_deref(), &to, check_out)?;
    let with = if changes { " with your changes" } else { "" };
    Ok(format!("Checked out tag {name}{with}. HEAD is detached."))
}

/// Creates the branch `name` at the checked-out commit and switches to it (`git switch -c`).
/// Uncommitted changes stay in the files. The branch gets no upstream, also when Git's
/// `branch.autoSetupMerge` would give it the upstream of the checked-out branch, so Push
/// publishes it under its own name. Refuses a name that Git does not allow or that a branch has,
/// and a rebase in progress. Returns the text to show.
pub fn new_branch(worktree: &Path, name: &str) -> Result<String> {
    if rebase_in_progress(worktree)? {
        bail!("A rebase is in progress. Finish or abort it in the Terminal first.");
    }
    let format = [os("check-ref-format"), os("--branch"), OsStr::new(name)];
    if git::run(worktree, &format, 4096)?.code != Some(0) {
        bail!("\"{name}\" is not a valid branch name.");
    }
    if resolve(worktree, &format!("refs/heads/{name}"))?.is_some() {
        bail!("A branch named {name} already exists.");
    }
    let switch = [
        os("switch"),
        os("--quiet"),
        os("--no-track"),
        os("--create"),
        OsStr::new(name),
    ];
    git::run(worktree, &switch, 1024 * 1024)?.ok()?;
    Ok(format!("Created {name} and switched to it."))
}

/// How many commits only the local branch `name` has: on no other local branch, on no remote's
/// branch and under no tag. Delete Branch says this number before it deletes.
pub fn own_commits(worktree: &Path, name: &str) -> Result<usize> {
    let tip = format!("refs/heads/{name}");
    let exclude = format!("--exclude={name}");
    let args = [
        os("rev-list"),
        os("--count"),
        OsStr::new(&tip),
        os("--not"),
        OsStr::new(&exclude),
        os("--branches"),
        os("--remotes"),
        os("--tags"),
        os("--"),
    ];
    git::run(worktree, &args, 4096)?
        .ok()?
        .text()
        .parse()
        .map_err(|_| anyhow!("git rev-list --count printed no number"))
}

/// Deletes the local branch `name`, merged or not (`git branch -D`). Git refuses a branch that a
/// worktree has checked out. Returns the text to show: it names the commit the branch was at, so
/// the branch can be made again.
pub fn delete_branch(worktree: &Path, name: &str) -> Result<String> {
    let tip = format!("refs/heads/{name}");
    let short = [
        os("rev-parse"),
        os("--verify"),
        os("--quiet"),
        os("--short"),
        OsStr::new(&tip),
    ];
    let was = git::run(worktree, &short, 4096)?;
    if was.code != Some(0) {
        bail!("There is no local branch named {name}.");
    }
    let delete = [os("branch"), os("-D"), os("--"), OsStr::new(name)];
    git::run(worktree, &delete, 64 * 1024)?.ok()?;
    Ok(format!("Deleted {name} (was {}).", was.text()))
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
    if has_changes(worktree)? {
        bail!("{branch} has uncommitted changes. Commit or stash them, then pull.");
    }
    let before = head(worktree)?;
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
    if head(worktree)? == before {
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

/// Brings the local branch `name` up to date with the remote branch it follows, without a
/// checkout: fetches that branch, then moves `name` only by a fast-forward. Refuses the
/// checked-out branch, which Pull updates, and a branch without a remote branch. Returns the text
/// to show.
pub fn update_branch(worktree: &Path, name: &str) -> Result<String> {
    let Some(old) = resolve(worktree, &format!("refs/heads/{name}"))? else {
        bail!("There is no local branch named {name}.");
    };
    if checked_out_branch(worktree)?.as_deref() == Some(name) {
        bail!("{name} is checked out: use Pull to update it.");
    }
    fast_forward(worktree, name, &old)?.ok_or_else(|| {
        anyhow!("{name} has no upstream to update from. Push it first, or set one in the Terminal.")
    })
}

/// Brings Review's base branch up to date, then rebases the checked-out branch onto it
/// (Review's Update). `base` is Review's base of the worktree; without one, `main`, then
/// `master`. A local base with an upstream is fetched and fast-forwarded, never merged; a remote
/// base (`origin/main`) is fetched; a local base without an upstream is used as it is. Refuses
/// what Pull refuses, and the base itself. A rebase that stops (on a conflict) is aborted, so the
/// branch and its files stay as they were. Returns the text to show.
pub fn update(worktree: &Path, base: Option<&str>) -> Result<String> {
    if rebase_in_progress(worktree)? {
        bail!("A rebase is in progress. Finish or abort it in the Terminal first.");
    }
    let Some(branch) = checked_out_branch(worktree)? else {
        bail!("HEAD is detached: check out a branch to update it.");
    };
    let base = match base.map(str::trim).filter(|b| !b.is_empty()) {
        Some(name) => {
            check_base(name).map_err(|e| anyhow!(e))?;
            name.to_string()
        }
        None => DEFAULT_BASES
            .into_iter()
            .find(|name| {
                matches!(
                    resolve(worktree, &format!("refs/heads/{name}")),
                    Ok(Some(_))
                )
            })
            .ok_or_else(|| anyhow!("No base branch: main and master do not exist."))?
            .to_string(),
    };
    if base == branch {
        bail!("{branch} is the base branch: use Pull to update it.");
    }
    if has_changes(worktree)? {
        bail!("{branch} has uncommitted changes. Commit or stash them, then update.");
    }
    let base_text = update_base(worktree, &base)?;
    let before = head(worktree)?;
    let rebase = [
        os("rebase"),
        os("--quiet"),
        os("--no-autostash"),
        OsStr::new(&base),
    ];
    let out = git::run(worktree, &rebase, 1024 * 1024)?;
    if out.code != Some(0) && rebase_in_progress(worktree)? {
        return Err(abort_rebase(worktree, &branch, &base, &out.stderr));
    }
    out.ok()?;
    let rebase_text = if head(worktree)? == before {
        format!("{branch} is already on {base}.")
    } else {
        format!("Rebased {branch} onto {base}.")
    };
    Ok(format!("{base_text} {rebase_text}"))
}

/// Brings Update's base up to date and says what happened to it.
fn update_base(worktree: &Path, base: &str) -> Result<String> {
    if let Some(old) = resolve(worktree, &format!("refs/heads/{base}"))? {
        return Ok(fast_forward(worktree, base, &old)?
            .unwrap_or_else(|| format!("{base} has no upstream to pull from.")));
    }
    let tracking = format!("refs/remotes/{base}");
    if let (Some(old), Some((remote, name))) = (resolve(worktree, &tracking)?, base.split_once('/'))
    {
        fetch(worktree, remote, name, &tracking)?;
        let new = resolve(worktree, &tracking)?
            .ok_or_else(|| anyhow!("{base} was not found after the fetch."))?;
        if new == old {
            return Ok(format!("{base} is up to date."));
        }
        return Ok(if is_ancestor(worktree, &old, &new)? {
            format!("Fetched {} into {base}.", count(worktree, &old, &new)?)
        } else {
            format!("Fetched {base}.")
        });
    }
    bail!("\"{base}\" is not a branch. Choose a branch as the base, then update.")
}

/// Fetches the remote branch that the local `branch` follows and fast-forwards `branch`, now at
/// commit `old`, to it. Returns the text to show; `None` when `branch` follows no remote branch.
fn fast_forward(worktree: &Path, branch: &str, old: &str) -> Result<Option<String>> {
    let upstream = (
        config(worktree, &format!("branch.{branch}.remote"))?,
        config(worktree, &format!("branch.{branch}.merge"))?,
    );
    let (Some(remote), Some(merge)) = upstream else {
        return Ok(None);
    };
    if remote == "." {
        return Ok(None);
    }
    let merge = merge.strip_prefix("refs/heads/").unwrap_or(&merge);
    let tracking = format!("refs/remotes/{remote}/{merge}");
    let upstream = format!("{remote}/{merge}");
    fetch(worktree, &remote, merge, &tracking)?;
    let new = resolve(worktree, &tracking)?
        .ok_or_else(|| anyhow!("{upstream} was not found after the fetch."))?;
    if new == old || is_ancestor(worktree, &new, old)? {
        return Ok(Some(format!("{branch} is up to date with {upstream}.")));
    }
    if !is_ancestor(worktree, old, &new)? {
        bail!(
            "{branch} and {upstream} have both moved on. Bring {branch} up to date in the \
             Terminal, then update."
        );
    }
    let count = count(worktree, old, &new)?;
    // Only a fast-forward; Git refuses a branch that a worktree has checked out.
    let refspec = format!("{tracking}:refs/heads/{branch}");
    git::run(
        worktree,
        &[os("fetch"), os("--quiet"), os("."), OsStr::new(&refspec)],
        64 * 1024,
    )?
    .ok()
    .map_err(|e| anyhow!("Could not move {branch} to {upstream}: {e:#}"))?;
    Ok(Some(format!(
        "Pulled {count} into {branch} from {upstream}."
    )))
}

/// Fetches `branch` of `remote` into `tracking`.
fn fetch(worktree: &Path, remote: &str, branch: &str, tracking: &str) -> Result<()> {
    let refspec = format!("+refs/heads/{branch}:{tracking}");
    git::run(
        worktree,
        &[
            os("fetch"),
            os("--quiet"),
            OsStr::new(remote),
            OsStr::new(&refspec),
        ],
        1024 * 1024,
    )?
    .ok()?;
    Ok(())
}

/// Whether commit `a` is an ancestor of commit `b`.
fn is_ancestor(worktree: &Path, a: &str, b: &str) -> Result<bool> {
    let args = [
        os("merge-base"),
        os("--is-ancestor"),
        OsStr::new(a),
        OsStr::new(b),
    ];
    let out = git::run(worktree, &args, 4096)?;
    match out.code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(out
            .ok()
            .err()
            .unwrap_or_else(|| anyhow!("git merge-base failed"))),
    }
}

/// "1 commit" or "<n> commits": the commits in `old..new`.
fn count(worktree: &Path, old: &str, new: &str) -> Result<String> {
    let range = format!("{old}..{new}");
    let n: usize = git::run(
        worktree,
        &[os("rev-list"), os("--count"), OsStr::new(&range)],
        4096,
    )?
    .ok()?
    .text()
    .parse()
    .unwrap_or(0);
    Ok(match n {
        1 => "1 commit".to_string(),
        n => format!("{n} commits"),
    })
}

/// The commit id of HEAD.
fn head(worktree: &Path) -> Result<String> {
    let rev = [os("rev-parse"), os("--verify"), os("HEAD")];
    Ok(git::run(worktree, &rev, 4096)?.ok()?.text())
}

/// Whether tracked files have changes, staged or not; untracked files do not count.
fn has_changes(worktree: &Path) -> Result<bool> {
    let status = [os("status"), os("--porcelain"), os("--untracked-files=no")];
    Ok(!git::run(worktree, &status, 64 * 1024)?
        .ok()?
        .text()
        .is_empty())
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
    use crate::review::commit::tests::{empty_repo, git_fails, git_ok, repo};
    use crate::review::history::tests::git_env;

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
    fn a_rejecting_pre_push_hook_shows_its_output_before_gits_error() {
        let (dir, root) = repo();
        add_origin(&root);
        // Git passes a pre-push hook's stdout on to its own stdout, not to stderr.
        let hook = dir.path().join("hooks/pre-push");
        let script = "#!/bin/sh\necho 'line 1'\necho 'line 2'\necho 'on stderr' >&2\nexit 1\n";
        std::fs::write(&hook, script).unwrap();
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        for force in [false, true] {
            let err = format!("{:#}", push(&root, force).unwrap_err());
            assert!(err.starts_with("line 1\nline 2\non stderr\n"), "{err}");
            assert!(
                err.lines().last().unwrap().contains("failed to push"),
                "{err}"
            );
        }
    }

    /// Publishes `root` to a new `origin`; then a second clone pushes the branch `feature/x`
    /// with the commit "x subject".
    fn origin_with_feature(dir: &Path, root: &Path) {
        let remote = add_origin(root);
        push(root, false).unwrap();
        let other = other_clone(dir, &remote);
        git_ok(&other, &["switch", "-qc", "feature/x"]);
        std::fs::write(other.join("x.txt"), "x\n").unwrap();
        git_ok(&other, &["add", "x.txt"]);
        git_ok(&other, &["commit", "-qm", "x subject"]);
        git_ok(&other, &["push", "-q", "origin", "feature/x"]);
    }

    fn origin_names(root: &Path) -> Vec<String> {
        origin_branches(root)
            .unwrap()
            .into_iter()
            .map(|b| b.name)
            .collect()
    }

    /// The second clone pushes a new branch `name` whose last commit has the date `date`.
    fn push_dated(other: &Path, name: &str, date: &str) {
        git_ok(other, &["switch", "-qc", name]);
        git_env(
            other,
            &["commit", "-q", "--allow-empty", "-m", name],
            &[("GIT_COMMITTER_DATE", date)],
        );
        git_ok(other, &["push", "-q", "origin", name]);
    }

    #[test]
    fn origin_branches_are_newest_first() {
        let (dir, root) = repo();
        origin_with_feature(dir.path(), &root);
        let other = dir.path().join("other");
        push_dated(&other, "a-2019", "2019-01-01T12:00:00+00:00");
        push_dated(&other, "z-2020", "2020-01-01T12:00:00+00:00");
        fetch_origin(&root).unwrap();
        assert_eq!(origin_names(&root)[2..], ["z-2020", "a-2019"]);
    }

    #[test]
    fn origin_branches_are_the_fetched_ones_without_head() {
        let (dir, root) = repo();
        let b = branch(&root);
        origin_with_feature(dir.path(), &root);
        assert_eq!(origin_names(&root), std::slice::from_ref(&b));
        fetch_origin(&root).unwrap();
        git_ok(&root, &["remote", "set-head", "origin", &b]);
        let mut names = origin_names(&root);
        names.sort();
        let mut expected = vec!["feature/x".to_string(), b];
        expected.sort();
        assert_eq!(names, expected);
        let branches = origin_branches(&root).unwrap();
        let x = branches.iter().find(|b| b.name == "feature/x").unwrap();
        assert_eq!(x.subject, "x subject");
        assert!(x.when.ends_with(" ago"), "{}", x.when);
    }

    #[test]
    fn a_fetch_drops_branches_deleted_on_origin() {
        let (dir, root) = repo();
        origin_with_feature(dir.path(), &root);
        fetch_origin(&root).unwrap();
        assert!(origin_names(&root).contains(&"feature/x".to_string()));
        let other = dir.path().join("other");
        git_ok(&other, &["push", "-q", "origin", "--delete", "feature/x"]);
        fetch_origin(&root).unwrap();
        assert_eq!(origin_names(&root), [branch(&root)]);
    }

    #[test]
    fn local_branches_are_newest_first_with_subject_and_age() {
        let (_dir, root) = repo();
        let b = branch(&root);
        for (name, date) in [
            ("a-2019", "2019-01-01T12:00:00+00:00"),
            ("z-2020", "2020-01-01T12:00:00+00:00"),
        ] {
            git_ok(&root, &["switch", "-qc", name]);
            git_env(
                &root,
                &["commit", "-q", "--allow-empty", "-m", name],
                &[("GIT_COMMITTER_DATE", date)],
            );
        }
        let local = local_branches(&root).unwrap();
        let names: Vec<&str> = local.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, [b.as_str(), "z-2020", "a-2019"]);
        assert_eq!(local[1].subject, "z-2020");
        assert!(local[1].when.ends_with(" ago"), "{}", local[1].when);
    }

    #[test]
    fn local_branches_know_the_remote_branch_they_follow() {
        let (_dir, root) = repo();
        let b = branch(&root);
        add_origin(&root);
        push(&root, false).unwrap();
        git_ok(&root, &["branch", "plain"]);
        git_ok(&root, &["branch", "--track", "side", &b]);
        let local = local_branches(&root).unwrap();
        let upstream = |name: &str| {
            let tip = local.iter().find(|t| t.name == name).unwrap();
            tip.upstream.clone()
        };
        assert_eq!(upstream(&b), Some(format!("origin/{b}")));
        assert_eq!(upstream("plain"), None);
        // It follows a local branch: nothing to fetch.
        assert_eq!(upstream("side"), None);
    }

    #[test]
    fn branch_lists_hold_the_local_and_origins_branches() {
        let (dir, root) = repo();
        let b = branch(&root);
        origin_with_feature(dir.path(), &root);
        fetch_origin(&root).unwrap();
        let lists = branch_lists(&root).unwrap();
        assert_eq!(
            lists
                .local
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            [b.as_str()]
        );
        assert!(lists.origin.iter().any(|t| t.name == "feature/x"));
    }

    #[test]
    fn without_origin_nothing_is_fetched_or_listed() {
        let (_dir, root) = repo();
        fetch_origin(&root).unwrap();
        assert!(origin_branches(&root).unwrap().is_empty());
        assert_eq!(branch_lists(&root).unwrap().local.len(), 1);
    }

    #[test]
    fn checkout_creates_a_tracking_branch_or_switches_to_the_local_one() {
        let (dir, root) = repo();
        let b = branch(&root);
        origin_with_feature(dir.path(), &root);
        fetch_origin(&root).unwrap();
        assert_eq!(
            checkout(&root, "feature/x").unwrap(),
            "Checked out feature/x, tracking origin/feature/x."
        );
        assert_eq!(branch(&root), "feature/x");
        let upstream = git_ok(&root, &["rev-parse", "--abbrev-ref", "@{u}"]);
        assert_eq!(upstream.trim(), "origin/feature/x");
        assert_eq!(checkout(&root, &b).unwrap(), format!("Switched to {b}."));
        assert_eq!(branch(&root), b);
        assert_eq!(
            checkout(&root, &b).unwrap(),
            format!("{b} is already checked out.")
        );
    }

    #[test]
    fn a_new_branch_starts_at_the_checked_out_commit_and_keeps_the_changes() {
        let (_dir, root) = repo();
        let start = head(&root, "HEAD");
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        assert_eq!(
            new_branch(&root, "feature/y").unwrap(),
            "Created feature/y and switched to it."
        );
        assert_eq!(branch(&root), "feature/y");
        assert_eq!(head(&root, "HEAD"), start);
        assert_eq!(read(&root, "a.txt"), "changed\n");
    }

    #[test]
    fn a_new_branch_has_no_upstream_so_push_publishes_it_under_its_own_name() {
        let (_dir, root) = repo();
        add_origin(&root);
        push(&root, false).unwrap();
        git_ok(&root, &["config", "branch.autoSetupMerge", "inherit"]);
        new_branch(&root, "feature/y").unwrap();
        assert!(git_fails(
            &root,
            &["config", "--get", "branch.feature/y.merge"]
        ));
        assert_eq!(
            push(&root, false).unwrap(),
            "Pushed feature/y to origin/feature/y."
        );
    }

    #[test]
    fn a_new_branch_needs_a_free_valid_name() {
        let (_dir, root) = repo();
        let b = branch(&root);
        for (name, error) in [
            (b.as_str(), "already exists"),
            ("two words", "not a valid branch name"),
            ("-x", "not a valid branch name"),
            ("a..b", "not a valid branch name"),
            ("", "not a valid branch name"),
        ] {
            let err = new_branch(&root, name).unwrap_err().to_string();
            assert!(err.contains(error), "{name}: {err}");
        }
        assert_eq!(branch(&root), b);
    }

    #[test]
    fn checkout_without_a_commit_yet_has_nothing_to_stash() {
        let (dir, root) = repo();
        origin_with_feature(dir.path(), &root);
        let (_empty_dir, empty) = empty_repo();
        let remote = root.parent().unwrap().join("remote.git");
        git_ok(
            &empty,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        fetch_origin(&empty).unwrap();
        std::fs::write(empty.join("new.txt"), "new\n").unwrap();
        assert_eq!(
            checkout(&empty, "feature/x").unwrap(),
            "Checked out feature/x, tracking origin/feature/x."
        );
        assert_eq!(read(&empty, "new.txt"), "new\n");
        assert_eq!(read(&empty, "x.txt"), "x\n");
    }

    /// Commits `files` on a new local branch `name` and goes back to the branch of `root`.
    fn other_branch(root: &Path, name: &str, files: &[(&str, &str)]) {
        let b = branch(root);
        git_ok(root, &["switch", "-qc", name]);
        for (file, text) in files {
            std::fs::write(root.join(file), text).unwrap();
        }
        git_ok(root, &["add", "-A"]);
        git_ok(root, &["commit", "-qm", name]);
        git_ok(root, &["switch", "-q", &b]);
    }

    #[test]
    fn checkout_takes_the_changes_and_the_new_files_along() {
        let (_dir, root) = repo();
        other_branch(&root, "other", &[("b.txt", "b on other\n")]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        assert_eq!(
            checkout(&root, "other").unwrap(),
            "Switched to other with your changes."
        );
        assert_eq!(branch(&root), "other");
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(read(&root, "new.txt"), "new\n");
        assert_eq!(read(&root, "b.txt"), "b on other\n");
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
    }

    #[test]
    fn checkout_takes_the_changes_to_a_new_tracking_branch() {
        let (dir, root) = repo();
        origin_with_feature(dir.path(), &root);
        fetch_origin(&root).unwrap();
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        assert_eq!(
            checkout(&root, "feature/x").unwrap(),
            "Checked out feature/x, tracking origin/feature/x, with your changes."
        );
        let upstream = git_ok(&root, &["rev-parse", "--abbrev-ref", "@{u}"]);
        assert_eq!(upstream.trim(), "origin/feature/x");
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(read(&root, "x.txt"), "x\n");
    }

    #[test]
    fn checkout_without_changes_makes_no_stash() {
        let (_dir, root) = repo();
        git_ok(&root, &["branch", "other"]);
        assert_eq!(checkout(&root, "other").unwrap(), "Switched to other.");
        assert_eq!(
            checkout(&root, "other").unwrap(),
            "other is already checked out."
        );
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
    }

    #[test]
    fn checkout_goes_back_with_the_changes_when_they_conflict_with_the_branch() {
        let (_dir, root) = repo();
        let b = branch(&root);
        let files = [("a.txt", "theirs\n"), ("n.txt", "on other\n")];
        other_branch(&root, "other", &files);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        std::fs::write(root.join("n.txt"), "my new file\n").unwrap();
        std::fs::write(root.join("m.txt"), "only mine\n").unwrap();
        assert_eq!(
            checkout(&root, "other").unwrap_err().to_string(),
            format!(
                "Your changes to a.txt and n.txt conflict with other. RAD went back to {b} and put \
                 your changes back."
            )
        );
        assert_eq!(branch(&root), b);
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(read(&root, "n.txt"), "my new file\n");
        assert_eq!(read(&root, "m.txt"), "only mine\n");
        assert_eq!(
            git_ok(&root, &["status", "--porcelain"]),
            " M a.txt\n?? m.txt\n?? n.txt\n"
        );
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
    }

    #[test]
    fn checkout_from_a_detached_head_goes_back_to_its_commit() {
        let (_dir, root) = repo();
        let start = head(&root, "HEAD");
        other_branch(&root, "other", &[("a.txt", "theirs\n")]);
        git_ok(&root, &["switch", "-q", "--detach", &start]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        let short = git_ok(&root, &["rev-parse", "--short", "HEAD"]);
        let err = checkout(&root, "other").unwrap_err().to_string();
        assert!(
            err.contains(&format!("RAD went back to {}", short.trim())),
            "{err}"
        );
        assert!(git_fails(&root, &["symbolic-ref", "-q", "HEAD"]));
        assert_eq!(head(&root, "HEAD"), start);
        assert_eq!(read(&root, "a.txt"), "mine\n");
    }

    #[test]
    fn checkout_keeps_the_changes_when_the_branch_cannot_be_checked_out() {
        let (dir, root) = repo();
        let b = branch(&root);
        let elsewhere = dir.path().join("elsewhere");
        let path = elsewhere.to_str().unwrap();
        git_ok(&root, &["worktree", "add", "-q", "-b", "other", path]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        let err = checkout(&root, "other").unwrap_err().to_string();
        assert!(err.contains("already used by worktree"), "{err}");
        assert!(
            err.ends_with(&format!("Your changes are still on {b}.")),
            "{err}"
        );
        assert_eq!(branch(&root), b);
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(read(&root, "new.txt"), "new\n");
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
    }

    #[test]
    fn checking_out_a_tag_detaches_head_at_its_commit() {
        let (_dir, root) = repo();
        let tagged = head(&root, "HEAD");
        git_ok(&root, &["tag", "-a", "-m", "release", "v1"]);
        std::fs::write(root.join("a.txt"), "later\n").unwrap();
        git_ok(&root, &["commit", "-qam", "later"]);
        assert_eq!(
            checkout_tag(&root, "v1").unwrap(),
            "Checked out tag v1. HEAD is detached."
        );
        assert!(git_fails(&root, &["symbolic-ref", "-q", "HEAD"]));
        assert_eq!(head(&root, "HEAD"), tagged);
    }

    #[test]
    fn checking_out_a_tag_takes_the_changes_along() {
        let (_dir, root) = repo();
        git_ok(&root, &["tag", "v1"]);
        git_ok(&root, &["commit", "-q", "--allow-empty", "-m", "later"]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        assert_eq!(
            checkout_tag(&root, "v1").unwrap(),
            "Checked out tag v1 with your changes. HEAD is detached."
        );
        assert!(git_fails(&root, &["symbolic-ref", "-q", "HEAD"]));
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(read(&root, "new.txt"), "new\n");
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
    }

    #[test]
    fn checking_out_a_tag_goes_back_when_the_changes_conflict_with_it() {
        let (_dir, root) = repo();
        let b = branch(&root);
        git_ok(&root, &["tag", "v1"]);
        std::fs::write(root.join("a.txt"), "later\n").unwrap();
        git_ok(&root, &["commit", "-qam", "later"]);
        std::fs::write(root.join("a.txt"), "mine\n").unwrap();
        assert_eq!(
            checkout_tag(&root, "v1").unwrap_err().to_string(),
            format!(
                "Your changes to a.txt conflict with tag v1. RAD went back to {b} and put your \
                 changes back."
            )
        );
        assert_eq!(branch(&root), b);
        assert_eq!(read(&root, "a.txt"), "mine\n");
        assert_eq!(git_ok(&root, &["stash", "list"]), "");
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
    fn status_counts_the_commits_ahead_of_and_behind_the_upstream() {
        let (dir, root) = repo();
        theirs(dir.path(), &root, "a.txt");
        std::fs::write(root.join("b.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        git_ok(&root, &["fetch", "-q"]);
        let info = git::status(&root).unwrap().branch;
        assert_eq!(info.upstream, Some(format!("origin/{}", branch(&root))));
        assert_eq!(info.ahead_behind, Some((1, 1)));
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

    /// `root` published to `origin` on its first branch, then a `feature` branch with a commit
    /// that changes `mine` and a commit pushed by someone else to the first branch that changes
    /// `theirs`. Returns the first branch and the other clone's commit.
    fn feature_behind(dir: &Path, root: &Path, mine: &str, theirs_file: &str) -> (String, String) {
        let base = branch(root);
        let (_other, id) = theirs(dir, root, theirs_file);
        git_ok(root, &["checkout", "-q", "-b", "feature"]);
        std::fs::write(root.join(mine), "mine\n").unwrap();
        git_ok(root, &["commit", "-qam", "mine"]);
        (base, id)
    }

    #[test]
    fn update_pulls_the_base_and_rebases_the_branch_onto_it() {
        let (dir, root) = repo();
        let (base, id) = feature_behind(dir.path(), &root, "b.txt", "a.txt");
        let text = update(&root, Some(&base)).unwrap();
        assert_eq!(
            text,
            format!("Pulled 1 commit into {base} from origin/{base}. Rebased feature onto {base}.")
        );
        assert_eq!(head(&root, &base), id);
        assert_eq!(branch(&root), "feature");
        assert_eq!(head(&root, "HEAD~1"), id);
        assert_eq!(git_ok(&root, &["log", "-1", "--format=%s"]).trim(), "mine");
        assert_eq!(read(&root, "a.txt"), "theirs\n");
        assert_eq!(read(&root, "b.txt"), "mine\n");
        // Again: nothing new. Without a saved base, Review's default (main, then master) is used.
        assert_eq!(
            update(&root, None).unwrap(),
            format!("{base} is up to date with origin/{base}. feature is already on {base}.")
        );
    }

    #[test]
    fn update_from_a_remote_base_fetches_it() {
        let (dir, root) = repo();
        let (base, id) = feature_behind(dir.path(), &root, "b.txt", "a.txt");
        let remote_base = format!("origin/{base}");
        let before = head(&root, &base);
        let text = update(&root, Some(&remote_base)).unwrap();
        assert_eq!(
            text,
            format!("Fetched 1 commit into {remote_base}. Rebased feature onto {remote_base}.")
        );
        assert_eq!(head(&root, "HEAD~1"), id);
        // The local base branch stays where it was.
        assert_eq!(head(&root, &base), before);
    }

    #[test]
    fn update_from_a_local_base_without_upstream_rebases_onto_it() {
        let (_dir, root) = repo();
        let base = branch(&root);
        git_ok(&root, &["checkout", "-q", "-b", "feature"]);
        std::fs::write(root.join("b.txt"), "mine\n").unwrap();
        git_ok(&root, &["commit", "-qam", "mine"]);
        git_ok(&root, &["checkout", "-q", &base]);
        std::fs::write(root.join("a.txt"), "base moved\n").unwrap();
        git_ok(&root, &["commit", "-qam", "base moved"]);
        git_ok(&root, &["checkout", "-q", "feature"]);
        assert_eq!(
            update(&root, Some(&base)).unwrap(),
            format!("{base} has no upstream to pull from. Rebased feature onto {base}.")
        );
        assert_eq!(head(&root, "HEAD~1"), head(&root, &base));
    }

    #[test]
    fn a_conflict_during_update_aborts_the_rebase() {
        let (dir, root) = repo();
        let (base, _) = feature_behind(dir.path(), &root, "a.txt", "a.txt");
        let before = head(&root, "HEAD");
        let err = update(&root, Some(&base)).unwrap_err().to_string();
        assert!(err.contains("conflict in a.txt"), "{err}");
        assert!(err.contains("aborted"), "{err}");
        assert_eq!(branch(&root), "feature");
        assert_eq!(head(&root, "HEAD"), before);
        assert!(!root.join(".git/rebase-merge").exists());
        assert_eq!(read(&root, "a.txt"), "mine\n");
    }

    #[test]
    fn update_refuses_the_base_itself_uncommitted_changes_and_a_diverged_base() {
        let (dir, root) = repo();
        let (base, _) = feature_behind(dir.path(), &root, "b.txt", "a.txt");
        std::fs::write(root.join("b.txt"), "unsaved\n").unwrap();
        let err = update(&root, Some(&base)).unwrap_err().to_string();
        assert!(err.contains("uncommitted changes"), "{err}");
        git_ok(&root, &["checkout", "-q", "--", "b.txt"]);
        git_ok(&root, &["checkout", "-q", &base]);
        let err = update(&root, Some(&base)).unwrap_err().to_string();
        assert!(err.contains("use Pull"), "{err}");
        // The local base has its own commit while its remote moved on.
        std::fs::write(root.join("c.txt"), "local\n").unwrap();
        git_ok(&root, &["commit", "-qam", "local"]);
        let local = head(&root, &base);
        git_ok(&root, &["checkout", "-q", "feature"]);
        let err = update(&root, Some(&base)).unwrap_err().to_string();
        assert!(err.contains("in the Terminal"), "{err}");
        assert_eq!(head(&root, &base), local);
    }

    #[test]
    fn update_branch_brings_a_branch_that_is_not_checked_out_up_to_date() {
        let (dir, root) = repo();
        let (base, id) = feature_behind(dir.path(), &root, "b.txt", "a.txt");
        let a = read(&root, "a.txt");
        assert_eq!(
            update_branch(&root, &base).unwrap(),
            format!("Pulled 1 commit into {base} from origin/{base}.")
        );
        assert_eq!(head(&root, &base), id);
        // The checked-out branch and its files stay as they were.
        assert_eq!(branch(&root), "feature");
        assert_eq!(read(&root, "a.txt"), a);
        assert_eq!(read(&root, "b.txt"), "mine\n");
        assert_eq!(
            update_branch(&root, &base).unwrap(),
            format!("{base} is up to date with origin/{base}.")
        );
    }

    #[test]
    fn update_branch_refuses_the_checked_out_branch_one_without_upstream_and_a_diverged_one() {
        let (dir, root) = repo();
        let (base, _) = feature_behind(dir.path(), &root, "b.txt", "a.txt");
        let err = update_branch(&root, "feature").unwrap_err().to_string();
        assert!(err.contains("use Pull"), "{err}");
        git_ok(&root, &["branch", "plain"]);
        let err = update_branch(&root, "plain").unwrap_err().to_string();
        assert!(err.contains("no upstream"), "{err}");
        let err = update_branch(&root, "nope").unwrap_err().to_string();
        assert!(err.contains("no local branch named nope"), "{err}");
        // The branch has its own commit while its remote branch moved on.
        git_ok(&root, &["checkout", "-q", &base]);
        std::fs::write(root.join("c.txt"), "local\n").unwrap();
        git_ok(&root, &["commit", "-qam", "local"]);
        let local = head(&root, &base);
        git_ok(&root, &["checkout", "-q", "feature"]);
        let err = update_branch(&root, &base).unwrap_err().to_string();
        assert!(err.contains("in the Terminal"), "{err}");
        assert_eq!(head(&root, &base), local);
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
        let err = new_branch(&root, "x").unwrap_err().to_string();
        assert!(err.contains("rebase is in progress"), "{err}");
        assert!(root.join(".git/rebase-merge").exists());
    }

    #[test]
    fn github_web_url_reads_every_remote_url_form() {
        let web = Some("https://github.com/igr/rad".to_string());
        for remote in [
            "git@github.com:igr/rad.git",
            "github.com:igr/rad",
            "ssh://git@github.com/igr/rad.git",
            "ssh://git@github.com:22/igr/rad",
            "https://github.com/igr/rad.git",
            "https://github.com/igr/rad/",
            "https://x-access-token:secret@github.com/igr/rad.git",
            "git://github.com/igr/rad.git",
        ] {
            assert_eq!(github_web_url(remote), web, "{remote}");
        }
        for remote in [
            "git@gitlab.com:igr/rad.git",
            "https://github.com.evil.example/igr/rad",
            "/srv/git/rad.git",
            "../rad.git",
            "./a:b/igr/rad",
            "https://github.com/igr",
            "https://github.com/igr/rad/extra",
        ] {
            assert_eq!(github_web_url(remote), None, "{remote}");
        }
    }

    #[test]
    fn origin_web_url_comes_from_origins_url() {
        let (_dir, root) = repo();
        assert_eq!(origin_web_url(&root), None);
        git_ok(
            &root,
            &["remote", "add", "origin", "git@github.com:igr/rad.git"],
        );
        assert_eq!(
            origin_web_url(&root).as_deref(),
            Some("https://github.com/igr/rad")
        );
    }

    #[test]
    fn a_file_has_its_page_on_github_with_the_lines_marked() {
        let web = "https://github.com/o/r";
        let path = Path::new("docs/a b#1.md");
        let page = "https://github.com/o/r/blob/abc123/docs/a%20b%231.md";
        assert_eq!(file_url(web, "abc123", path, None), page);
        assert_eq!(
            file_url(web, "abc123", path, Some((7, 7))),
            format!("{page}?plain=1#L7")
        );
        assert_eq!(
            file_url(web, "abc123", path, Some((7, 9))),
            format!("{page}?plain=1#L7-L9")
        );
    }

    #[test]
    fn the_github_link_of_a_file_is_at_the_last_commit() {
        let (dir, root) = repo();
        let error = |file: &Path| github_link(file, None).unwrap_err().to_string();
        assert!(error(&root.join("a.txt")).contains("GitHub"));
        git_ok(
            &root,
            &["remote", "add", "origin", "git@github.com:o/r.git"],
        );
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/b.txt"), "b\n").unwrap();
        assert!(error(&root.join("sub/b.txt")).contains("last commit"));
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-qm", "b"]);
        let head = git_ok(&root, &["rev-parse", "HEAD"]);
        // The temporary folder's path has a link in it, which Git resolves.
        let file = dir.path().join("repo/sub/b.txt");
        assert_ne!(file, root.join("sub/b.txt"));
        assert_eq!(
            github_link(&file, Some((1, 1))).unwrap(),
            format!(
                "https://github.com/o/r/blob/{}/sub/b.txt?plain=1#L1",
                head.trim()
            )
        );
        let (_empty_dir, empty) = empty_repo();
        git_ok(
            &empty,
            &["remote", "add", "origin", "https://github.com/o/r"],
        );
        std::fs::write(empty.join("n.txt"), "n\n").unwrap();
        assert!(error(&empty.join("n.txt")).contains("no commit"));
        let plain = tempfile::tempdir().unwrap();
        std::fs::write(plain.path().join("p.txt"), "p\n").unwrap();
        assert!(error(&plain.path().join("p.txt")).contains("Git repository"));
    }

    #[test]
    fn pull_request_and_commit_urls() {
        let web = "https://github.com/igr/rad";
        assert_eq!(
            pull_request_url(web, "fix/tree#2"),
            "https://github.com/igr/rad/pull/new/fix/tree%232"
        );
        assert_eq!(
            commit_url(web, "abc123"),
            "https://github.com/igr/rad/commit/abc123"
        );
    }

    #[test]
    fn a_branch_has_its_page_on_github() {
        assert_eq!(
            branch_url("https://github.com/o/r", "feature/x y"),
            "https://github.com/o/r/tree/feature/x%20y"
        );
    }

    /// A new branch `name` at HEAD with `n` commits of its own; HEAD goes back to its branch.
    fn branch_with_commits(root: &Path, name: &str, n: usize) {
        let back = branch(root);
        git_ok(root, &["switch", "-qc", name]);
        for i in 0..n {
            let file = format!("{}-{i}.txt", name.replace('/', "-"));
            std::fs::write(root.join(&file), "x\n").unwrap();
            git_ok(root, &["add", &file]);
            git_ok(root, &["commit", "-qm", &format!("{name} {i}")]);
        }
        git_ok(root, &["switch", "-q", &back]);
    }

    #[test]
    fn own_commits_are_the_ones_no_other_branch_or_tag_has() {
        let (_dir, root) = repo();
        branch_with_commits(&root, "feature/x", 2);
        assert_eq!(own_commits(&root, "feature/x").unwrap(), 2);
        git_ok(&root, &["branch", "keep", "feature/x~1"]);
        assert_eq!(own_commits(&root, "feature/x").unwrap(), 1);
        git_ok(&root, &["tag", "v1", "feature/x"]);
        assert_eq!(own_commits(&root, "feature/x").unwrap(), 0);
    }

    #[test]
    fn commits_that_origin_has_are_not_a_branchs_own() {
        let (_dir, root) = repo();
        add_origin(&root);
        branch_with_commits(&root, "pushed", 1);
        assert_eq!(own_commits(&root, "pushed").unwrap(), 1);
        git_ok(&root, &["push", "-q", "origin", "pushed"]);
        assert_eq!(own_commits(&root, "pushed").unwrap(), 0);
    }

    #[test]
    fn delete_branch_deletes_an_unmerged_branch_and_says_where_it_was() {
        let (_dir, root) = repo();
        branch_with_commits(&root, "feature/x", 1);
        let short = git_ok(&root, &["rev-parse", "--short", "feature/x"]);
        let text = delete_branch(&root, "feature/x").unwrap();
        assert_eq!(text, format!("Deleted feature/x (was {}).", short.trim()));
        assert!(git_fails(
            &root,
            &["rev-parse", "--verify", "-q", "refs/heads/feature/x"]
        ));
    }

    #[test]
    fn a_file_with_the_path_of_the_ref_does_not_stop_the_count_or_the_delete() {
        let (_dir, root) = repo();
        branch_with_commits(&root, "feature/x", 1);
        std::fs::create_dir_all(root.join("refs/heads/feature")).unwrap();
        std::fs::write(root.join("refs/heads/feature/x"), "x\n").unwrap();
        assert_eq!(own_commits(&root, "feature/x").unwrap(), 1);
        let text = delete_branch(&root, "feature/x").unwrap();
        assert!(text.starts_with("Deleted feature/x (was "), "{text}");
    }

    #[test]
    fn git_refuses_to_delete_a_branch_that_another_worktree_has_checked_out() {
        let (_dir, root) = repo();
        let other = tempfile::tempdir().unwrap();
        let path = other.path().join("wt");
        git_ok(
            &root,
            &["worktree", "add", "-q", "-b", "wt", path.to_str().unwrap()],
        );
        let err = format!("{:#}", delete_branch(&root, "wt").unwrap_err());
        assert!(err.contains("branch 'wt'"), "{err}");
        git_ok(&root, &["rev-parse", "--verify", "-q", "refs/heads/wt"]);
    }

    #[test]
    fn git_refuses_to_delete_the_checked_out_branch() {
        let (_dir, root) = repo();
        let b = branch(&root);
        let err = format!("{:#}", delete_branch(&root, &b).unwrap_err());
        assert!(err.contains(&b), "{err}");
        assert_eq!(branch(&root), b);
        let none = format!("{:#}", delete_branch(&root, "no-such").unwrap_err());
        assert_eq!(none, "There is no local branch named no-such.");
    }
}
