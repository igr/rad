//! Branch comparisons: the merge base with a base branch against HEAD or the working files.

use std::ffi::OsStr;
use std::path::Path;

use anyhow::{Context as _, Result, anyhow, bail};

use super::git::{self, Category, PATCH_FLAGS, Patch, os};
use super::model::{Change, ChangeKind, blob};
use super::status::GitPath;

/// Bases tried in order when the worktree has none saved.
const DEFAULT_BASES: [&str; 2] = ["main", "master"];

pub struct BranchDiff {
    /// The base as typed, or the default that was found.
    pub base: String,
    pub merge_base: String,
    pub head: String,
    /// Commits on HEAD since the merge base.
    pub commits: usize,
    pub changes: Vec<Change>,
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
        return Err(format!("Not a valid base: \"{name}\". Use Change base…"));
    }
    Ok(())
}

/// Commit id that `rev` names, or `None`.
fn resolve(worktree: &Path, rev: &str) -> Result<Option<String>> {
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
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    // `--verify` also accepts `^main`, which prints `^<id>`: only a bare id names one commit.
    let bare = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
    Ok((out.code == Some(0) && bare).then_some(id))
}

fn first_line(out: &git::GitOutput, what: &str) -> Result<String> {
    if out.code != Some(0) {
        bail!("git {what} failed: {}", out.stderr.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Compares the merge base of `base` (default `main`, then `master`) and HEAD with HEAD, or with
/// the working files when `to_working` is set. `untracked` paths join that list as Untracked rows.
pub fn branch_diff(
    worktree: &Path,
    base: Option<&str>,
    to_working: bool,
    untracked: &[GitPath],
) -> Result<BranchOutcome> {
    let note = |text: String| Ok(BranchOutcome::Note(text));
    let Some(head) = resolve(worktree, "HEAD")? else {
        return note("No commits yet.".into());
    };
    let (base, base_id) = match base.map(str::trim).filter(|b| !b.is_empty()) {
        Some(name) => {
            if let Err(text) = check_base(name) {
                return note(text);
            }
            match resolve(worktree, name)? {
                Some(id) => (name.to_string(), id),
                None => return note(format!("Base \"{name}\" not found. Use Change base…")),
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
                        "No base branch: main and master do not exist. Use Change base…".into(),
                    );
                }
            }
        }
    };
    let out = git::run(
        worktree,
        &[os("merge-base"), OsStr::new(&base_id), OsStr::new(&head)],
        4096,
    )?;
    if out.code == Some(1) {
        return note(format!("HEAD and \"{base}\" have no common commit."));
    }
    let merge_base = first_line(&out, "merge-base")?;
    let range = format!("{merge_base}..{head}");
    let out = git::run(
        worktree,
        &[os("rev-list"), os("--count"), OsStr::new(&range)],
        4096,
    )?;
    let commits = first_line(&out, "rev-list")?
        .parse()
        .context("git rev-list --count printed no number")?;
    let mut args = vec![
        os("diff"),
        os("--raw"),
        os("-z"),
        os("--no-abbrev"),
        os("--find-renames"),
        os("--ignore-submodules=none"),
        OsStr::new(&merge_base),
    ];
    if !to_working {
        args.push(OsStr::new(&head));
    }
    let index = to_working
        .then(|| git::PrivateIndex::copy_of(worktree))
        .transpose()?;
    let out = git::run_with(worktree, &args, 64 * 1024 * 1024, index.as_ref())?;
    if out.code != Some(0) {
        bail!("git diff failed: {}", out.stderr.trim());
    }
    if out.truncated {
        bail!("git diff output exceeded 64 MB");
    }
    let category = if to_working {
        Category::BranchAll
    } else {
        Category::BranchCommits
    };
    let mut changes = parse_raw(&out.stdout, category)?;
    if to_working {
        // Untracked rows keep their own category: a path deleted from the index can also be
        // back on disk, and both rows need distinct identities.
        changes.extend(untracked.iter().map(|path| Change {
            category: Category::Untracked,
            path: path.clone(),
            orig_path: None,
            kind: ChangeKind::Untracked,
            mode_change: None,
            submodule_note: None,
            old_blob: None,
            new_blob: None,
        }));
        changes.sort_by(|a, b| (&a.path, a.category).cmp(&(&b.path, b.category)));
    }
    Ok(BranchOutcome::Ready(BranchDiff {
        base,
        merge_base,
        head,
        commits,
        changes,
    }))
}

/// The patch for one row of [`branch_diff`].
pub fn branch_patch(
    worktree: &Path,
    merge_base: &str,
    head: &str,
    change: &Change,
    limit: usize,
) -> Result<Patch> {
    if change.category == Category::Untracked {
        return git::patch(worktree, Category::Untracked, &change.path, None, limit);
    }
    let to_working = change.category == Category::BranchAll;
    let mut args = vec![os("diff")];
    args.extend(PATCH_FLAGS.map(os));
    args.push(OsStr::new(merge_base));
    if !to_working {
        args.push(OsStr::new(head));
    }
    args.push(os("--"));
    args.push(change.path.as_path().as_os_str());
    if let Some(orig) = &change.orig_path {
        args.push(orig.as_path().as_os_str());
    }
    let index = to_working
        .then(|| git::PrivateIndex::copy_of(worktree))
        .transpose()?;
    git::run_patch(worktree, &args, false, limit, index.as_ref())
}

/// Parses `git diff --raw -z --no-abbrev` output into rows of `category`, sorted by path.
pub fn parse_raw(raw: &[u8], category: Category) -> Result<Vec<Change>> {
    let mut fields = raw.split(|b| *b == 0);
    let mut out = Vec::new();
    while let Some(meta) = fields.next() {
        if meta.is_empty() {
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
            category,
            path,
            orig_path,
            kind,
            mode_change: (old_mode != new_mode && old_mode != "000000" && new_mode != "000000")
                .then(|| (old_mode.to_string(), new_mode.to_string())),
            submodule_note: None,
            old_blob: blob(old_id, old_mode),
            new_blob: blob(new_id, new_mode),
        });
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
    use crate::review::model::{ChangeKind, changes};

    fn id(c: char) -> String {
        c.to_string().repeat(40)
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

    fn untracked(root: &Path) -> Vec<GitPath> {
        changes(&git::status(root).unwrap())
            .into_iter()
            .filter(|c| c.category == Category::Untracked)
            .map(|c| c.path)
            .collect()
    }

    /// Runs git with no user or system config, so commits never sign or prompt.
    fn git_isolated(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "VCR Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "VCR Test")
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
    fn branch_commits_use_the_merge_base_not_the_base_tip() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let d = ready(branch_diff(&root, None, false, &[]).unwrap());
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
        let text = patch_text(&root, &d, "change.txt");
        assert!(text.contains("+two committed"), "{text}");
        assert!(text.contains("+four committed"), "{text}");
        assert!(!text.contains("five unstaged"), "{text}");
    }

    #[test]
    fn branch_all_compares_the_merge_base_with_working_files() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let d = ready(branch_diff(&root, None, true, &untracked(&root)).unwrap());
        assert_eq!(d.commits, 2);
        let rows: Vec<(String, Category, ChangeKind)> = d
            .changes
            .iter()
            .map(|c| (c.path.display(), c.category, c.kind.clone()))
            .collect();
        let row = |p: &str, c, k| (p.to_string(), c, k);
        assert_eq!(
            rows,
            [
                row("added.txt", Category::BranchAll, ChangeKind::Added),
                row("change.txt", Category::BranchAll, ChangeKind::Modified),
                // Deleted on the branch and back on disk, not added: two rows, two identities.
                row("delete-me.txt", Category::Untracked, ChangeKind::Untracked),
                row("delete-me.txt", Category::BranchAll, ChangeKind::Deleted),
                row(
                    "renamed.txt",
                    Category::BranchAll,
                    ChangeKind::Renamed { score: 100 }
                ),
                row("staged.txt", Category::BranchAll, ChangeKind::Added),
                row("untracked.txt", Category::Untracked, ChangeKind::Untracked),
            ]
        );
        assert!(patch_text(&root, &d, "change.txt").contains("+five unstaged"));
        assert!(patch_text(&root, &d, "untracked.txt").contains("+not added"));
    }

    /// Porcelain `git diff` against working files rewrites the index when a tracked file was
    /// touched but not changed, even with GIT_OPTIONAL_LOCKS=0. VCR must never write it.
    #[test]
    fn working_tree_diffs_never_write_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git_isolated(&root, &["init", "-q"]);
        std::fs::write(root.join("touched.txt"), "same\n").unwrap();
        std::fs::write(root.join("edited.txt"), "old\n").unwrap();
        git_isolated(&root, &["add", "-A"]);
        git_isolated(&root, &["commit", "-qm", "base"]);
        std::fs::write(root.join("edited.txt"), "new\n").unwrap();
        let past =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_800);
        std::fs::File::options()
            .write(true)
            .open(root.join("touched.txt"))
            .unwrap()
            .set_modified(past)
            .unwrap();
        let index = std::fs::read(root.join(".git/index")).unwrap();
        let unchanged = |what: &str| {
            assert!(
                std::fs::read(root.join(".git/index")).unwrap() == index,
                "{what} wrote .git/index"
            )
        };

        let d = ready(branch_diff(&root, Some("HEAD"), true, &[]).unwrap());
        unchanged("the branch list");
        assert_eq!(rows(&d), [("edited.txt".to_string(), ChangeKind::Modified)]);
        let mut touched = row(&d, "edited.txt").clone();
        touched.path = GitPath(b"touched.txt".to_vec());
        branch_patch(&root, &d.merge_base, &d.head, &touched, PATCH_LIMIT).unwrap();
        unchanged("a branch patch");
        git::patch(&root, Category::Unstaged, &touched.path, None, PATCH_LIMIT).unwrap();
        unchanged("an unstaged patch");
    }

    #[test]
    fn base_choice_and_notes() {
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let on_base = ready(branch_diff(&root, Some("feature"), false, &[]).unwrap());
        assert_eq!((on_base.base.as_str(), on_base.commits), ("feature", 0));
        assert!(on_base.changes.is_empty());
        let one_back = ready(branch_diff(&root, Some("HEAD~1"), false, &[]).unwrap());
        assert_eq!(one_back.commits, 1);
        assert!(note(branch_diff(&root, Some("nope"), false, &[]).unwrap()).contains("not found"));
        // `rev-parse --verify` accepts `^main`, but it names no single commit.
        assert!(note(branch_diff(&root, Some("^main"), false, &[]).unwrap()).contains("not found"));
        for bad in ["-x", "a b"] {
            let n = note(branch_diff(&root, Some(bad), false, &[]).unwrap());
            assert!(n.starts_with("Not a valid base"), "{n}");
        }
        let blank = ready(branch_diff(&root, Some("  "), false, &[]).unwrap());
        assert_eq!((blank.base.as_str(), blank.commits), ("main", 2));
        assert_eq!(
            note(branch_diff(&fx.join("unborn"), None, false, &[]).unwrap()),
            "No commits yet."
        );
        let on_main = ready(branch_diff(&fx.join("repo"), None, false, &[]).unwrap());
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
        assert_eq!(
            ready(branch_diff(&root, None, false, &[]).unwrap()).base,
            "master"
        );
        git_isolated(&root, &["checkout", "-q", "--orphan", "other"]);
        git_isolated(&root, &["commit", "-qm", "other"]);
        let n = note(branch_diff(&root, None, false, &[]).unwrap());
        assert!(n.contains("no common commit"), "{n}");
        git_isolated(&root, &["branch", "-m", "master", "trunk"]);
        let n = note(branch_diff(&root, None, false, &[]).unwrap());
        assert!(n.starts_with("No base branch"), "{n}");
    }

    #[test]
    fn every_branch_patch_in_the_fixtures_loads() {
        let (_dir, fx) = make_fixture();
        for (repo, to_working) in [
            ("repo", true),
            ("conflict", true),
            ("branch", false),
            ("branch", true),
        ] {
            let root = fx.join(repo);
            let d = ready(branch_diff(&root, None, to_working, &untracked(&root)).unwrap());
            for change in &d.changes {
                if matches!(change.kind, ChangeKind::Unmerged { .. }) {
                    continue;
                }
                let label = format!("{repo} {}", change.path.display());
                let p = branch_patch(&root, &d.merge_base, &d.head, change, PATCH_LIMIT)
                    .unwrap_or_else(|e| panic!("{label}: {e:#}"));
                let files = DiffFile::parse(&p.text).unwrap_or_else(|e| panic!("{label}: {e:?}"));
                assert_eq!(files.len(), 1, "{label}");
            }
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

        let list = parse_raw(&raw, Category::BranchAll).unwrap();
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
        assert!(list.iter().all(|c| c.category == Category::BranchAll));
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
        assert_eq!(by("new\ttab.txt").new_blob, Some(d.clone()));
        assert_eq!(by("gone.txt").old_blob, Some(e.clone()));
        assert_eq!(by("gone.txt").new_blob, None);
        assert_eq!(by("libs/sub").old_blob, None);
        assert_eq!(by("libs/sub").new_blob, None);

        let cut = format!(":100644 100644 {a} {b} M\0");
        assert!(parse_raw(cut.as_bytes(), Category::BranchCommits).is_err());
    }
}
