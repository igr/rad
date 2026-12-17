//! Branch comparisons: the merge base with a base branch against HEAD, or against a branch.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, Result, anyhow, bail};

use super::git::{self, Category, PATCH_FLAGS, Patch, os};
use super::model::{Change, ChangeKind, blob, mode_change};
use super::status::GitPath;

/// Bases tried in order when the worktree has none saved.
pub(crate) const DEFAULT_BASES: [&str; 2] = ["main", "master"];

pub struct BranchDiff {
    /// See [`MergeBase::base`].
    pub base: String,
    pub merge_base: String,
    pub head: String,
    /// Commits on `head` since the merge base.
    pub commits: usize,
    pub changes: Arc<[Change]>,
}

pub enum BranchOutcome {
    Ready(BranchDiff),
    /// Nothing to compare, with the reason to show instead of a list.
    Note(String),
}

/// Text from the user must not become a Git option or split into several words.
pub fn check_base(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('-')
        || name.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!(
            "Not a valid base: \"{name}\". Click Choose base… above."
        ));
    }
    Ok(())
}

/// Commit id that `rev` names, or `None`.
pub(crate) fn resolve(worktree: &Path, rev: &str) -> Result<Option<String>> {
    let spec = format!("{rev}^{{commit}}");
    let out = git::run(
        worktree,
        &[
            os("rev-parse"),
            os("--verify"),
            os("--quiet"),
            OsStr::new(&spec),
        ],
        4096,
    )?;
    let id = out.text();
    // `--verify` also accepts `^main`, which prints `^<id>`: only a bare id names one commit.
    let bare = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
    Ok((out.code == Some(0) && bare).then_some(id))
}

/// HEAD, or the empty tree when there is no commit yet.
pub(crate) fn last_commit(worktree: &Path) -> Result<String> {
    if let Some(head) = resolve(worktree, "HEAD")? {
        return Ok(head);
    }
    let args = [os("hash-object"), os("-t"), os("tree"), os("--stdin")];
    Ok(git::run(worktree, &args, 4096)?.ok()?.text())
}

/// The merge base of a base and a tip: HEAD, or a branch.
#[derive(Debug)]
pub struct MergeBase {
    /// The base as typed, or the default that was found. Its upstream, such as `origin/main`,
    /// when the tip has newer commits from there.
    pub base: String,
    pub merge_base: String,
    pub head: String,
}

/// Compares the merge base of `base` (default `main`, then `master`) and HEAD with HEAD.
pub fn branch_diff(worktree: &Path, base: Option<&str>) -> Result<BranchOutcome> {
    match find_merge_base(worktree, base)? {
        Ok(found) => compare(worktree, found, Category::BranchCommits),
        Err(text) => Ok(BranchOutcome::Note(text)),
    }
}

/// Compares the merge base of `base` and the branch `name`, a full ref name, with that branch.
/// Nothing is checked out. In the result, `head` is the branch's commit.
pub fn branch_changes(worktree: &Path, base: Option<&str>, name: &str) -> Result<BranchOutcome> {
    let Some(tip) = resolve(worktree, name)? else {
        return Ok(BranchOutcome::Note("The branch is gone.".into()));
    };
    let title = name
        .strip_prefix("refs/heads/")
        .or_else(|| name.strip_prefix("refs/remotes/"))
        .unwrap_or(name);
    match merge_base_with(worktree, base, tip, title)? {
        Ok(found) => compare(worktree, found, Category::Branch),
        Err(text) => Ok(BranchOutcome::Note(text)),
    }
}

/// The commits and the changed files from the merge base to the tip, as rows of `category`.
fn compare(worktree: &Path, found: MergeBase, category: Category) -> Result<BranchOutcome> {
    let MergeBase {
        base,
        merge_base,
        head,
    } = found;
    let range = format!("{merge_base}..{head}");
    let commits = git::run(
        worktree,
        &[os("rev-list"), os("--count"), OsStr::new(&range)],
        4096,
    )?
    .ok()
    .context("git rev-list failed")?
    .text()
    .parse()
    .context("git rev-list --count printed no number")?;
    let args = [
        os("diff"),
        os("--raw"),
        os("--numstat"),
        os("-z"),
        os("--no-abbrev"),
        os("--find-renames"),
        os("--ignore-submodules=none"),
        OsStr::new(&merge_base),
        OsStr::new(&head),
    ];
    let out = git::run(worktree, &args, 64 * 1024 * 1024)?
        .ok()
        .context("git diff failed")?;
    if out.truncated {
        bail!("git diff output exceeded 64 MB");
    }
    let mut changes = parse_raw(&out.stdout)?;
    for change in &mut changes {
        change.category = category;
    }
    Ok(BranchOutcome::Ready(BranchDiff {
        base,
        merge_base,
        head,
        commits,
        changes: changes.into(),
    }))
}

/// Finds the merge base of `base` (default `main`, then `master`) and HEAD. The inner error is
/// the note to show instead of a comparison.
pub fn find_merge_base(worktree: &Path, base: Option<&str>) -> Result<Result<MergeBase, String>> {
    let Some(head) = resolve(worktree, "HEAD")? else {
        return Ok(Err("No commits yet.".into()));
    };
    merge_base_with(worktree, base, head, "HEAD")
}

/// The merge base of `base` and the commit `head`, which the notes call `title`.
fn merge_base_with(
    worktree: &Path,
    base: Option<&str>,
    head: String,
    title: &str,
) -> Result<Result<MergeBase, String>> {
    let note = |text: String| Ok(Err(text));
    let (base, base_id) = match base.map(str::trim).filter(|b| !b.is_empty()) {
        Some(name) => {
            if let Err(text) = check_base(name) {
                return note(text);
            }
            match resolve(worktree, name)? {
                Some(id) => (name.to_string(), id),
                None => {
                    return note(format!(
                        "Base \"{name}\" not found. Click Choose base… above."
                    ));
                }
            }
        }
        None => {
            let mut found = None;
            for name in DEFAULT_BASES {
                if let Some(id) = resolve(worktree, name)? {
                    found = Some((name.to_string(), id));
                    break;
                }
            }
            match found {
                Some(found) => found,
                None => {
                    return note(
                        "No base branch: main and master do not exist. Click Choose base… above."
                            .into(),
                    );
                }
            }
        }
    };
    let Some(merge_base) = shared_commit(worktree, &head, &[&base_id])? else {
        return note(format!("{title} and \"{base}\" have no common commit."));
    };
    let mut found = MergeBase {
        base,
        merge_base,
        head,
    };
    // A fetch moves the upstream, but not the local base. Commits that the tip has from the
    // upstream are not its own. The upstream itself is compared with the local base.
    if let Some(upstream) = upstream(worktree, &found.base)?
        && upstream != title
        && let Some(newest) = shared_commit(worktree, &found.head, &[&base_id, &upstream])?
        && newest != found.merge_base
    {
        (found.base, found.merge_base) = (upstream, newest);
    }
    Ok(Ok(found))
}

/// The newest commit that `head` shares with any of `bases`, or `None`.
fn shared_commit(worktree: &Path, head: &str, bases: &[&str]) -> Result<Option<String>> {
    let mut args = vec![os("merge-base"), OsStr::new(head)];
    args.extend(bases.iter().map(OsStr::new));
    let out = git::run(worktree, &args, 4096)?;
    if out.code == Some(1) {
        return Ok(None);
    }
    Ok(Some(out.ok().context("git merge-base failed")?.text()))
}

/// The upstream of the local branch `name`, such as `origin/main`, or `None`.
fn upstream(worktree: &Path, name: &str) -> Result<Option<String>> {
    let spec = format!("{name}@{{upstream}}");
    let args = [os("rev-parse"), os("--abbrev-ref"), OsStr::new(&spec)];
    let out = git::run(worktree, &args, 4096)?;
    let name = out.text();
    Ok((out.code == Some(0) && !name.is_empty()).then_some(name))
}

/// The patch for one row of [`branch_diff`].
pub fn branch_patch(
    worktree: &Path,
    merge_base: &str,
    head: &str,
    change: &Change,
    limit: usize,
) -> Result<Patch> {
    let mut args = vec![os("diff")];
    args.extend(PATCH_FLAGS.map(os));
    args.push(OsStr::new(merge_base));
    args.push(OsStr::new(head));
    args.push(os("--"));
    args.push(change.path.as_path().as_os_str());
    if let Some(orig) = &change.orig_path {
        args.push(orig.as_path().as_os_str());
    }
    git::run_patch(worktree, &args, false, limit, None)
}

/// Parses `git diff --raw -z --no-abbrev` output into Branch commits rows, sorted by path. With
/// `--numstat` too, its records come after the raw ones and give the rows their line counts.
pub fn parse_raw(raw: &[u8]) -> Result<Vec<Change>> {
    let mut fields = raw.split(|b| *b == 0);
    let mut out = Vec::new();
    let mut lines = std::collections::HashMap::new();
    while let Some(meta) = fields.next() {
        if meta.is_empty() {
            continue;
        }
        if meta[0] != b':' {
            lines.extend(git::numstat_record(meta, &mut fields));
            continue;
        }
        let meta = std::str::from_utf8(meta).map_err(|_| anyhow!("raw diff record is not text"))?;
        let parts: Vec<&str> = meta
            .strip_prefix(':')
            .ok_or_else(|| anyhow!("malformed raw diff record: {meta}"))?
            .split(' ')
            .collect();
        let [old_mode, new_mode, old_id, new_id, status] = parts[..] else {
            bail!("malformed raw diff record: {meta}");
        };
        let mut next_path = || {
            fields
                .next()
                .filter(|p| !p.is_empty())
                .map(|p| GitPath(p.to_vec()))
                .ok_or_else(|| anyhow!("raw diff record without a path: {meta}"))
        };
        let code = status.chars().next().unwrap_or(' ');
        let score = status.get(1..).and_then(|s| s.parse().ok()).unwrap_or(0);
        let first = next_path()?;
        let (path, orig_path) = if matches!(code, 'R' | 'C') {
            (next_path()?, Some(first))
        } else {
            (first, None)
        };
        let kind = match code {
            'U' => ChangeKind::Unmerged { code: "U".into() },
            _ if old_mode == "160000" || new_mode == "160000" => ChangeKind::Submodule,
            'A' => ChangeKind::Added,
            'D' => ChangeKind::Deleted,
            'T' => ChangeKind::TypeChanged,
            'R' => ChangeKind::Renamed { score },
            'C' => ChangeKind::Copied { score },
            'M' if old_mode != new_mode && old_id == new_id => ChangeKind::ModeChanged,
            _ => ChangeKind::Modified,
        };
        out.push(Change {
            category: Category::BranchCommits,
            path,
            orig_path,
            kind,
            mode_change: mode_change(old_mode, new_mode),
            submodule_note: None,
            old_blob: blob(old_id, old_mode),
            new_blob: blob(new_id, new_mode),
            lines: None,
        });
    }
    for change in &mut out {
        change.lines = lines.get(&change.path).copied();
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use gpui_kit::component::diff::DiffFile;

    use super::*;
    use crate::review::git::tests::make_fixture;
    use crate::review::git::{self, Category, PATCH_LIMIT};
    use crate::review::model::ChangeKind;

    fn id(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn the_merge_base_is_found_for_a_saved_or_default_base() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let id = |rev: &str| resolve(&root, rev).unwrap().unwrap();
        let found = find_merge_base(&root, None).unwrap().unwrap();
        assert_eq!(found.base, "main");
        assert_eq!(found.merge_base, id("main~1"));
        assert_eq!(found.head, id("HEAD"));
        let tip = find_merge_base(&root, Some(&id("main"))).unwrap().unwrap();
        assert_eq!(
            tip.merge_base,
            id("main~1"),
            "another branch's tip: the fork point"
        );
        let ancestor = find_merge_base(&root, Some(&id("HEAD~1")))
            .unwrap()
            .unwrap();
        assert_eq!(
            ancestor.merge_base,
            id("HEAD~1"),
            "an ancestor of HEAD is its own merge base"
        );
        let note = find_merge_base(&root, Some("-x")).unwrap().unwrap_err();
        assert!(note.starts_with("Not a valid base"), "{note}");
    }

    fn ready(outcome: BranchOutcome) -> BranchDiff {
        match outcome {
            BranchOutcome::Ready(d) => d,
            BranchOutcome::Note(n) => panic!("expected a branch diff, got the note: {n}"),
        }
    }

    fn note(outcome: BranchOutcome) -> String {
        match outcome {
            BranchOutcome::Note(n) => n,
            BranchOutcome::Ready(d) => panic!("expected a note, got {} rows", d.changes.len()),
        }
    }

    fn rows(d: &BranchDiff) -> Vec<(String, ChangeKind)> {
        d.changes
            .iter()
            .map(|c| (c.path.display(), c.kind.clone()))
            .collect()
    }

    fn row<'a>(d: &'a BranchDiff, path: &str) -> &'a Change {
        d.changes
            .iter()
            .find(|c| c.path.display() == path)
            .unwrap_or_else(|| panic!("no row for {path}"))
    }

    fn patch_text(root: &Path, d: &BranchDiff, path: &str) -> String {
        branch_patch(root, &d.merge_base, &d.head, row(d, path), PATCH_LIMIT)
            .unwrap()
            .text
    }

    /// Runs git with no user or system config, so commits never sign or prompt.
    fn git_isolated(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "RAD Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "RAD Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn numstat_records_after_the_raw_ones_give_line_counts() {
        let (a, b) = ("1".repeat(40), "2".repeat(40));
        let mut raw = Vec::new();
        for field in [
            format!(":100644 100644 {a} {b} M"),
            "src/a.txt".into(),
            format!(":100644 100644 {a} {b} R090"),
            "old.txt".into(),
            "new.txt".into(),
            "3\t1\tsrc/a.txt".into(),
            "2\t0\t".into(),
            "old.txt".into(),
            "new.txt".into(),
        ] {
            raw.extend_from_slice(field.as_bytes());
            raw.push(0);
        }
        let list = parse_raw(&raw).unwrap();
        assert_eq!(list.len(), 2);
        let by = |p: &str| list.iter().find(|c| c.path.display() == p).unwrap();
        assert_eq!(by("src/a.txt").lines, Some((3, 1)));
        assert_eq!(by("new.txt").lines, Some((2, 0)));
    }

    #[test]
    fn branch_commits_use_the_merge_base_not_the_base_tip() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let d = ready(branch_diff(&root, None).unwrap());
        assert_eq!(d.base, "main");
        assert_eq!(d.commits, 2);
        assert_eq!(
            rows(&d),
            [
                ("added.txt".to_string(), ChangeKind::Added),
                ("change.txt".to_string(), ChangeKind::Modified),
                ("delete-me.txt".to_string(), ChangeKind::Deleted),
                (
                    "renamed.txt".to_string(),
                    ChangeKind::Renamed { score: 100 }
                ),
            ]
        );
        assert!(
            d.changes
                .iter()
                .all(|c| c.category == Category::BranchCommits)
        );
        assert_eq!(
            row(&d, "renamed.txt")
                .orig_path
                .as_ref()
                .map(|p| p.display()),
            Some("rename-me.txt".to_string())
        );
        assert_eq!(row(&d, "change.txt").lines, Some((2, 1)));
        assert_eq!(row(&d, "added.txt").lines, Some((1, 0)));
        assert_eq!(row(&d, "delete-me.txt").lines, Some((0, 1)));
        let text = patch_text(&root, &d, "change.txt");
        assert!(text.contains("+two committed"), "{text}");
        assert!(text.contains("+four committed"), "{text}");
        assert!(!text.contains("five unstaged"), "{text}");
    }

    #[test]
    fn a_branch_is_compared_with_the_base_without_a_checkout() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let head = ready(branch_diff(&root, None).unwrap());
        let d = ready(branch_changes(&root, None, "refs/heads/feature").unwrap());
        assert_eq!((d.base.as_str(), d.commits), ("main", 2));
        assert_eq!((&d.merge_base, &d.head), (&head.merge_base, &head.head));
        assert_eq!(rows(&d), rows(&head));
        assert!(d.changes.iter().all(|c| c.category == Category::Branch));
        assert!(patch_text(&root, &d, "change.txt").contains("+four committed"));
        // The base's own branch has nothing since the base.
        let main = ready(branch_changes(&root, None, "refs/heads/main").unwrap());
        assert_eq!(main.commits, 0);
        assert!(main.changes.is_empty());
        // Another branch than HEAD's: what main has since the two split.
        let other = ready(branch_changes(&root, Some("feature"), "refs/heads/main").unwrap());
        assert_eq!((other.base.as_str(), other.commits), ("feature", 1));
        assert_eq!(other.merge_base, head.merge_base);
        assert_eq!(
            rows(&other),
            [("keep.txt".to_string(), ChangeKind::Modified)]
        );
    }

    #[test]
    fn a_branch_that_is_gone_or_unrelated_gives_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git_isolated(&root, &["-c", "init.defaultBranch=master", "init", "-q"]);
        std::fs::write(root.join("a.txt"), "a\n").unwrap();
        git_isolated(&root, &["add", "a.txt"]);
        git_isolated(&root, &["commit", "-qm", "a"]);
        git_isolated(&root, &["checkout", "-q", "--orphan", "other"]);
        git_isolated(&root, &["commit", "-qm", "other"]);
        git_isolated(&root, &["checkout", "-q", "master"]);
        let note_of = |name: &str| note(branch_changes(&root, None, name).unwrap());
        assert_eq!(note_of("refs/heads/gone"), "The branch is gone.");
        assert_eq!(note_of("refs/remotes/origin/x"), "The branch is gone.");
        assert_eq!(
            note_of("refs/heads/other"),
            "other and \"master\" have no common commit."
        );
    }

    /// Porcelain `git diff` against working files rewrites the index when a tracked file was
    /// touched but not changed, even with GIT_OPTIONAL_LOCKS=0. RAD must never write it.
    #[test]
    fn working_tree_diffs_never_write_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git_isolated(&root, &["init", "-q"]);
        std::fs::write(root.join("touched.txt"), "same\n").unwrap();
        git_isolated(&root, &["add", "-A"]);
        git_isolated(&root, &["commit", "-qm", "base"]);
        let past =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_800);
        std::fs::File::options()
            .write(true)
            .open(root.join("touched.txt"))
            .unwrap()
            .set_modified(past)
            .unwrap();
        let index = std::fs::read(root.join(".git/index")).unwrap();
        let touched = GitPath(b"touched.txt".to_vec());
        git::patch(&root, Category::Changes, &touched, None, PATCH_LIMIT).unwrap();
        let mut list = [Change {
            category: Category::Changes,
            path: touched,
            orig_path: None,
            kind: ChangeKind::Modified,
            mode_change: None,
            submodule_note: None,
            old_blob: None,
            new_blob: None,
            lines: None,
        }];
        git::count_lines(&root, &mut list);
        assert!(
            std::fs::read(root.join(".git/index")).unwrap() == index,
            "a diff wrote .git/index"
        );
    }

    #[test]
    fn base_choice_and_notes() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let on_base = ready(branch_diff(&root, Some("feature")).unwrap());
        assert_eq!((on_base.base.as_str(), on_base.commits), ("feature", 0));
        assert!(on_base.changes.is_empty());
        let one_back = ready(branch_diff(&root, Some("HEAD~1")).unwrap());
        assert_eq!(one_back.commits, 1);
        assert!(note(branch_diff(&root, Some("nope")).unwrap()).contains("not found"));
        // `rev-parse --verify` accepts `^main`, but it names no single commit.
        assert!(note(branch_diff(&root, Some("^main")).unwrap()).contains("not found"));
        for bad in ["-x", "a b"] {
            let n = note(branch_diff(&root, Some(bad)).unwrap());
            assert!(n.starts_with("Not a valid base"), "{n}");
        }
        let blank = ready(branch_diff(&root, Some("  ")).unwrap());
        assert_eq!((blank.base.as_str(), blank.commits), ("main", 2));
        assert_eq!(
            note(branch_diff(&fx.join("unborn"), None).unwrap()),
            "No commits yet."
        );
        let on_main = ready(branch_diff(&fx.join("repo"), None).unwrap());
        assert_eq!((on_main.base.as_str(), on_main.commits), ("main", 0));
        assert!(on_main.changes.is_empty());
    }

    #[test]
    fn master_is_the_fallback_and_unrelated_history_is_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git_isolated(&root, &["-c", "init.defaultBranch=master", "init", "-q"]);
        std::fs::write(root.join("a.txt"), "a\n").unwrap();
        git_isolated(&root, &["add", "a.txt"]);
        git_isolated(&root, &["commit", "-qm", "a"]);
        assert_eq!(ready(branch_diff(&root, None).unwrap()).base, "master");
        git_isolated(&root, &["checkout", "-q", "--orphan", "other"]);
        git_isolated(&root, &["commit", "-qm", "other"]);
        let n = note(branch_diff(&root, None).unwrap());
        assert!(n.contains("no common commit"), "{n}");
        git_isolated(&root, &["branch", "-m", "master", "trunk"]);
        let n = note(branch_diff(&root, None).unwrap());
        assert!(n.starts_with("No base branch"), "{n}");
    }

    /// Adds `<name>.txt` in a commit.
    fn commit(root: &Path, name: &str) {
        std::fs::write(root.join(format!("{name}.txt")), name).unwrap();
        git_isolated(root, &["add", "."]);
        git_isolated(root, &["commit", "-qm", name]);
    }

    /// A repository on `main`, whose upstream `origin/main` has one more commit, "theirs".
    fn behind_origin() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git_isolated(&root, &["init", "-q", "-b", "main"]);
        git_isolated(&root, &["remote", "add", "origin", "."]);
        commit(&root, "first");
        git_isolated(&root, &["switch", "-q", "--detach"]);
        commit(&root, "theirs");
        git_isolated(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git_isolated(&root, &["switch", "-q", "main"]);
        git_isolated(&root, &["branch", "-q", "-u", "origin/main"]);
        (dir, root)
    }

    /// The base, the commits and the files of a comparison.
    fn since(d: BranchDiff) -> (String, usize, Vec<String>) {
        let files = d.changes.iter().map(|c| c.path.display()).collect();
        (d.base, d.commits, files)
    }

    #[test]
    fn commits_of_the_bases_upstream_are_not_the_branchs_own() {
        let (_dir, root) = behind_origin();
        let head = || since(ready(branch_diff(&root, None).unwrap()));
        let own = |base: &str, commits, files: &[&str]| {
            let files = files.iter().map(|f| f.to_string()).collect::<Vec<_>>();
            (base.to_string(), commits, files)
        };
        git_isolated(&root, &["switch", "-qc", "new", "origin/main"]);
        assert_eq!(head(), own("origin/main", 0, &[]));
        commit(&root, "mine");
        assert_eq!(head(), own("origin/main", 1, &["mine.txt"]));
        let picked = branch_changes(&root, Some("main"), "refs/heads/new").unwrap();
        assert_eq!(since(ready(picked)), own("origin/main", 1, &["mine.txt"]));
        // A branch from main has none of them until it merges origin/main.
        git_isolated(&root, &["switch", "-qc", "old", "main"]);
        commit(&root, "mine");
        assert_eq!(head(), own("main", 1, &["mine.txt"]));
        git_isolated(&root, &["merge", "-q", "--no-edit", "origin/main"]);
        assert_eq!(head(), own("origin/main", 2, &["mine.txt"]));
    }

    #[test]
    fn a_local_base_stays_for_its_upstream_and_for_its_own_commits() {
        let (_dir, root) = behind_origin();
        // The upstream against the base: what the last fetch brought.
        let picked = branch_changes(&root, None, "refs/remotes/origin/main").unwrap();
        assert_eq!(
            since(ready(picked)),
            ("main".into(), 1, vec!["theirs.txt".into()])
        );
        // A commit of main that is not on origin/main is not the branch's own.
        commit(&root, "unpushed");
        git_isolated(&root, &["switch", "-qc", "new"]);
        commit(&root, "mine");
        assert_eq!(
            since(ready(branch_diff(&root, None).unwrap())),
            ("main".into(), 1, vec!["mine.txt".into()])
        );
    }

    #[test]
    fn every_branch_patch_in_the_fixtures_loads() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let d = ready(branch_diff(&root, None).unwrap());
        assert!(!d.changes.is_empty());
        for change in d.changes.iter() {
            let label = change.path.display();
            let p = branch_patch(&root, &d.merge_base, &d.head, change, PATCH_LIMIT)
                .unwrap_or_else(|e| panic!("{label}: {e:#}"));
            let files = DiffFile::parse(&p.text).unwrap_or_else(|e| panic!("{label}: {e:?}"));
            assert_eq!(files.len(), 1, "{label}");
        }
    }

    #[test]
    fn parses_raw_records_with_renames_modes_submodules_and_odd_names() {
        let zero = id('0');
        let (a, b, c, d, e, f, g, h, i) = (
            id('a'),
            id('b'),
            id('c'),
            id('d'),
            id('e'),
            id('f'),
            id('1'),
            id('2'),
            id('3'),
        );
        let mut raw = Vec::new();
        let mut rec = |meta: String, paths: &[&[u8]]| {
            raw.extend_from_slice(meta.as_bytes());
            raw.push(0);
            for p in paths {
                raw.extend_from_slice(p);
                raw.push(0);
            }
        };
        rec(format!(":100644 100644 {a} {b} M"), &[b"src/a b.txt"]);
        rec(format!(":100644 100755 {c} {c} M"), &[b"run.sh"]);
        rec(format!(":000000 100644 {zero} {d} A"), &[b"new\ttab.txt"]);
        rec(format!(":100644 000000 {e} {zero} D"), &[b"gone.txt"]);
        rec(
            format!(":100644 100644 {f} {g} R087"),
            &[b"old name.txt", b"new name.txt"],
        );
        rec(format!(":160000 160000 {h} {i} M"), &[b"libs/sub"]);
        rec(
            format!(":000000 000000 {zero} {zero} U"),
            &[b"conflict.txt"],
        );

        let list = parse_raw(&raw).unwrap();
        let paths: Vec<String> = list.iter().map(|c| c.path.display()).collect();
        assert_eq!(
            paths,
            [
                "conflict.txt",
                "gone.txt",
                "libs/sub",
                "new\ttab.txt",
                "new name.txt",
                "run.sh",
                "src/a b.txt"
            ]
        );
        assert!(list.iter().all(|c| c.category == Category::BranchCommits));
        let kinds: Vec<ChangeKind> = list.iter().map(|c| c.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                ChangeKind::Unmerged { code: "U".into() },
                ChangeKind::Deleted,
                ChangeKind::Submodule,
                ChangeKind::Added,
                ChangeKind::Renamed { score: 87 },
                ChangeKind::ModeChanged,
                ChangeKind::Modified,
            ]
        );
        let by = |p: &str| list.iter().find(|c| c.path.display() == p).unwrap();
        assert_eq!(
            by("new name.txt").orig_path.as_ref().map(|p| p.display()),
            Some("old name.txt".to_string())
        );
        assert_eq!(
            by("run.sh").mode_change,
            Some(("100644".to_string(), "100755".to_string()))
        );
        assert_eq!(by("src/a b.txt").mode_change, None);
        assert_eq!(by("new\ttab.txt").old_blob, None);
        assert_eq!(by("new\ttab.txt").new_blob, Some(d));
        assert_eq!(by("gone.txt").old_blob, Some(e));
        assert_eq!(by("gone.txt").new_blob, None);
        assert_eq!(by("libs/sub").old_blob, None);
        assert_eq!(by("libs/sub").new_blob, None);

        let cut = format!(":100644 100644 {a} {b} M\0");
        assert!(parse_raw(cut.as_bytes()).is_err());
    }
}
