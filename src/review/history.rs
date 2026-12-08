//! Review's Tree: Git's text graph of HEAD and the local branches, or of one picked branch, with
//! the names of origin's branches on its commits, what Checkout offers for a commit, and one
//! commit's files.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};

use super::branch;
use super::git::{self, Category, os};
use super::model::Change;

/// Commits the Tree shows at most.
pub const HISTORY_LIMIT: usize = 500;

/// Starts each field of a commit's first line in the `git log` output.
const FIELD: char = '\x1f';
/// Starts the subject on a commit's second line.
const SUBJECT: char = '\x1e';
/// Two lines per commit, so Git draws the lanes of the second line too.
const FORMAT: &str = "--format=%x1f%H%x1f%h%x1f%D%x1f%an%x1f%at%n%x1e%s";

#[derive(Clone, Debug, PartialEq)]
pub struct TreeCommit {
    pub id: String,
    pub short: String,
    /// Branch and tag names, as `git log` shows them (`HEAD -> feature, main`).
    pub refs: String,
    pub subject: String,
    pub author: String,
    /// The author date, in seconds since 1970. The Tree shows it as an age, such as "2 days ago".
    pub time: i64,
}

/// One item of the text graph: a commit on two lines, or a line with only graph characters.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeLine {
    pub graph: String,
    /// The graph characters of a commit's second line (the lanes that go on).
    pub graph2: String,
    pub commit: Option<TreeCommit>,
}

/// A ref name shown as a badge in the Tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub name: String,
    pub kind: RefKind,
}

/// In the order the badges show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefKind {
    Head,
    /// A local branch.
    Branch,
    /// A branch of origin, as the last fetch saw it (`origin/main`).
    Remote,
    Tag,
}

/// The badges of a commit's ref names, such as `HEAD -> feature, main, origin/main, tag: v1`:
/// HEAD, local branches, origin's branches, then tags, each kind in Git's order.
pub fn ref_badges(refs: &str) -> Vec<Badge> {
    let mut badges = Vec::new();
    for part in refs.split(", ").filter(|p| !p.is_empty()) {
        let badge = |name: &str, kind| Badge {
            name: name.to_string(),
            kind,
        };
        if let Some(branch) = part.strip_prefix("HEAD -> ") {
            badges.push(badge("HEAD", RefKind::Head));
            badges.push(badge(branch, RefKind::Branch));
        } else if let Some(tag) = part.strip_prefix("tag: ") {
            badges.push(badge(tag, RefKind::Tag));
        } else if part == "HEAD" {
            badges.push(badge(part, RefKind::Head));
        } else if part.starts_with("origin/") {
            badges.push(badge(part, RefKind::Remote));
        } else {
            badges.push(badge(part, RefKind::Branch));
        }
    }
    badges.sort_by_key(|b| b.kind);
    badges
}

/// A branch or a tag that Checkout switches to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckoutTarget {
    /// A branch by name: the local one, or a new one that tracks origin's.
    Branch(String),
    /// HEAD is detached at the tag's commit.
    Tag(String),
}

/// The badges of a commit's ref names (as `ref_badges` gives them), each with what its Checkout
/// switches to, as `checkout_targets` says; a badge whose target an earlier badge has gets none.
pub fn checkout_badges(refs: &str, current: Option<&str>) -> Vec<(Badge, Option<CheckoutTarget>)> {
    let detached_here = refs.split(", ").any(|p| p == "HEAD");
    let mut offered = Vec::new();
    ref_badges(refs)
        .into_iter()
        .map(|badge| {
            let target = match badge.kind {
                RefKind::Head => None,
                RefKind::Branch => Some(CheckoutTarget::Branch(badge.name.clone())),
                RefKind::Remote => {
                    let name = badge.name.strip_prefix("origin/").unwrap_or(&badge.name);
                    Some(CheckoutTarget::Branch(name.to_string()))
                }
                RefKind::Tag if detached_here => None,
                RefKind::Tag => Some(CheckoutTarget::Tag(badge.name.clone())),
            };
            let target = target.filter(|t| {
                let checked_out =
                    matches!(t, CheckoutTarget::Branch(name) if current == Some(name.as_str()));
                !checked_out && !offered.contains(t)
            });
            offered.extend(target.clone());
            (badge, target)
        })
        .collect()
}

/// What Checkout offers for a commit with these ref names: its local branches, origin's
/// branches by name (without `origin/`, once when a local branch has the name too), then its
/// tags. Not the checked-out branch `current`, and no tag when HEAD is detached at this commit.
pub fn checkout_targets(refs: &str, current: Option<&str>) -> Vec<CheckoutTarget> {
    checkout_badges(refs, current)
        .into_iter()
        .filter_map(|(_, target)| target)
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub lines: Arc<[TreeLine]>,
    /// More commits than the limit exist.
    pub cut: bool,
    /// The commit that Branch commits compares against, when there is a base.
    pub base_mark: Option<String>,
    /// What the history shows: HEAD and the local branches, or one picked branch.
    pub pick: TreePick,
}

impl History {
    /// The author date of the newest commit.
    pub fn newest(&self) -> Option<i64> {
        self.lines
            .iter()
            .filter_map(|l| l.commit.as_ref())
            .map(|c| c.time)
            .max()
    }

    /// The ref names of commit `id` as this history shows them. A commit that is not in HEAD's and
    /// the local branches' history has none (it left every branch), unless the history is cut:
    /// then it may be older (`None`). A picked branch's history does not know (`None`).
    pub fn refs_of(&self, id: &str) -> Option<&str> {
        let found = self
            .lines
            .iter()
            .filter_map(|l| l.commit.as_ref())
            .find(|c| c.id == id);
        match found {
            Some(c) => Some(&c.refs),
            None if self.cut || self.pick != TreePick::HeadAndLocal => None,
            None => Some(""),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HistoryOutcome {
    Ready(History),
    /// No tree, with the reason to show instead.
    Note(String),
}

/// Seconds since 1970.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The age of `time` at `now` (both in seconds since 1970), as Git's relative dates say it.
pub fn relative_age(time: i64, now: i64) -> String {
    let count = |n: i64, one: &str| {
        let s = if n == 1 { "" } else { "s" };
        format!("{n} {one}{s}")
    };
    let Some(seconds) = now.checked_sub(time).filter(|d| *d >= 0) else {
        return "in the future".into();
    };
    if seconds < 90 {
        return format!("{} ago", count(seconds, "second"));
    }
    let minutes = (seconds + 30) / 60;
    if minutes < 90 {
        return format!("{} ago", count(minutes, "minute"));
    }
    let hours = (minutes + 30) / 60;
    if hours < 36 {
        return format!("{} ago", count(hours, "hour"));
    }
    let days = (hours + 12) / 24;
    if days < 14 {
        return format!("{} ago", count(days, "day"));
    }
    if days < 70 {
        return format!("{} ago", count((days + 3) / 7, "week"));
    }
    if days < 365 {
        return format!("{} ago", count((days + 15) / 30, "month"));
    }
    if days < 1825 {
        let months = (days * 12 * 2 + 365) / (365 * 2);
        let years = count(months / 12, "year");
        return match months % 12 {
            0 => format!("{years} ago"),
            m => format!("{years}, {} ago", count(m, "month")),
        };
    }
    format!("{} ago", count((days + 183) / 365, "year"))
}

/// How soon the Tree's ages may read differently: in a second while the newest commit's age
/// counts seconds, else in half a minute.
pub fn age_refresh(newest: Option<i64>, now: i64) -> Duration {
    match newest.map(|t| now - t) {
        Some(age) if (0..90).contains(&age) => Duration::from_secs(1),
        _ => Duration::from_secs(30),
    }
}

/// Splits the `git log --graph` output into items: a commit's two lines become one item. Keeps
/// the first `limit` commits; the flag is true when more followed.
pub fn parse_history(text: &str, limit: usize) -> (Vec<TreeLine>, bool) {
    let mut lines = Vec::new();
    let mut commits = 0;
    let mut input = text.lines().peekable();
    while let Some(line) = input.next() {
        let Some((graph, fields)) = line.split_once(FIELD) else {
            if commits < limit {
                lines.push(TreeLine {
                    graph: line.to_string(),
                    graph2: String::new(),
                    commit: None,
                });
            }
            continue;
        };
        if commits == limit {
            return (lines, true);
        }
        let mut field = fields.split(FIELD).map(str::to_string);
        let mut next = move || field.next().unwrap_or_default();
        let (id, short, refs, author, time) = (next(), next(), next(), next(), next());
        let second = input
            .peek()
            .and_then(|l| l.split_once(SUBJECT))
            .map(|(graph, subject)| (graph.to_string(), subject.to_string()));
        if second.is_some() {
            input.next();
        }
        let (graph2, subject) = second.unwrap_or_default();
        commits += 1;
        lines.push(TreeLine {
            graph: graph.to_string(),
            graph2,
            commit: Some(TreeCommit {
                id,
                short,
                refs,
                subject,
                author,
                time: time.trim().parse().unwrap_or_default(),
            }),
        });
    }
    (lines, false)
}

/// One commit's changed files, against its first parent.
pub struct CommitChanges {
    /// The first parent, or the empty tree for a root commit.
    pub parent: String,
    pub changes: Arc<[Change]>,
}

/// The files that `commit` changed against its first parent (a root commit: against the empty
/// tree), as [`Category::Commit`] rows. A row's patch is `branch::branch_patch` between
/// `parent` and `commit`.
pub fn commit_changes(worktree: &Path, commit: &str) -> Result<CommitChanges> {
    let first_parent = format!("{commit}^1");
    let parent = match branch::resolve(worktree, &first_parent)? {
        Some(id) => id,
        None => {
            let args = [os("hash-object"), os("-t"), os("tree"), os("--stdin")];
            git::run(worktree, &args, 4096)?.ok()?.text()
        }
    };
    let args = [
        os("diff"),
        os("--raw"),
        os("--numstat"),
        os("-z"),
        os("--no-abbrev"),
        os("--find-renames"),
        os("--ignore-submodules=none"),
        OsStr::new(&parent),
        OsStr::new(commit),
    ];
    let out = git::run(worktree, &args, 64 * 1024 * 1024)?
        .ok()
        .context("git diff failed")?;
    if out.truncated {
        bail!("git diff output exceeded 64 MB");
    }
    let mut changes = branch::parse_raw(&out.stdout)?;
    for change in &mut changes {
        change.category = Category::Commit;
    }
    Ok(CommitChanges {
        parent,
        changes: changes.into(),
    })
}

/// Who made a commit and when, its ref names and its whole message, for the block above its
/// files.
#[derive(Clone, Debug, PartialEq)]
pub struct CommitDetails {
    pub id: String,
    /// `Name <email>`.
    pub author: String,
    /// Local time in the long form, such as "30 November 2026 at 10:45:48 CET".
    pub author_date: String,
    pub committer: String,
    pub committer_date: String,
    /// As `git log` shows them (`HEAD -> main, tag: v1`): HEAD, local branches, origin's
    /// branches and tags.
    pub refs: String,
    pub message: String,
}

pub fn commit_details(worktree: &Path, commit: &str) -> Result<CommitDetails> {
    let args = [
        os("show"),
        os("-s"),
        os("--no-color"),
        os("--no-show-signature"),
        // The ref names of the Tree.
        os("--decorate=short"),
        os("--decorate-refs=HEAD"),
        os("--decorate-refs=refs/heads/"),
        os("--decorate-refs=refs/remotes/origin/"),
        os("--decorate-refs-exclude=refs/remotes/origin/HEAD"),
        os("--decorate-refs=refs/tags/"),
        os("--date=format-local:%e %B %Y at %H:%M:%S %Z"),
        os("--format=%H%x1f%an <%ae>%x1f%ad%x1f%cn <%ce>%x1f%cd%x1f%D%x1f%B"),
        OsStr::new(commit),
    ];
    let text = git::run(worktree, &args, 1024 * 1024)?
        .ok()
        .context("git show failed")?
        .text();
    let mut parts = text.splitn(7, '\u{1f}').map(str::trim);
    let mut next = || {
        parts
            .next()
            .map(str::to_string)
            .context("git show gave too few fields")
    };
    Ok(CommitDetails {
        id: next()?,
        author: next()?,
        author_date: next()?,
        committer: next()?,
        committer_date: next()?,
        refs: next()?,
        message: next()?,
    })
}

/// What the Tree shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TreePick {
    /// HEAD and the local branches: the picker's first row.
    #[default]
    HeadAndLocal,
    /// One branch, by its full ref name: `refs/heads/main`, `refs/remotes/origin/main`.
    Branch(String),
}

impl TreePick {
    pub fn local(name: &str) -> Self {
        Self::Branch(format!("refs/heads/{name}"))
    }

    pub fn origin(name: &str) -> Self {
        Self::Branch(format!("refs/remotes/origin/{name}"))
    }
}

/// The text graph of HEAD and the local branches, or of the picked branch alone, newest first,
/// at most `limit` commits. Origin's branches only name commits of this graph.
pub fn load_history(
    worktree: &Path,
    pick: &TreePick,
    base: Option<&str>,
    limit: usize,
) -> Result<HistoryOutcome> {
    let revisions = match pick {
        TreePick::HeadAndLocal => {
            if branch::resolve(worktree, "HEAD")?.is_none() {
                return Ok(HistoryOutcome::Note("No commits yet.".into()));
            }
            vec!["HEAD", "--branches"]
        }
        TreePick::Branch(name) => {
            if branch::resolve(worktree, name)?.is_none() {
                return Ok(HistoryOutcome::Note("The branch is gone.".into()));
            }
            vec![name.as_str()]
        }
    };
    let count = format!("-n{}", limit + 1);
    let mut args = vec![
        os("log"),
        os("--graph"),
        os("--date-order"),
        os("--no-color"),
        os("--no-show-signature"),
        // Ref names: HEAD, local branches, origin's branches (not origin/HEAD) and tags, short,
        // whatever log.decorate says.
        os("--decorate=short"),
        os("--decorate-refs=HEAD"),
        os("--decorate-refs=refs/heads/"),
        os("--decorate-refs=refs/remotes/origin/"),
        os("--decorate-refs-exclude=refs/remotes/origin/HEAD"),
        os("--decorate-refs=refs/tags/"),
        OsStr::new(&count),
        os(FORMAT),
    ];
    args.extend(revisions.into_iter().map(os));
    args.push(os("--"));
    let out = git::run(worktree, &args, 16 * 1024 * 1024)?.ok()?;
    let (lines, cut) = parse_history(&String::from_utf8_lossy(&out.stdout), limit);
    let base_mark = branch::find_merge_base(worktree, base)?
        .ok()
        .map(|found| found.merge_base);
    Ok(HistoryOutcome::Ready(History {
        lines: lines.into(),
        cut,
        base_mark,
        pick: pick.clone(),
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::review::git::tests::make_fixture;

    /// Git's id of the empty tree (SHA-1 repositories).
    const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

    /// Two lines per commit, as Git prints them with `--graph`: the fields, then the subject
    /// under the lanes that go on.
    const LOG: &str = "* \x1fAAA\x1faaa\x1fHEAD -> feature\x1fAnn\x1f1700000300\n\
| \x1eAdd x\n\
| * \x1fBBB\x1fbbb\x1fmain\x1fBo\x1f1700000200\n\
| | \x1eFix: a, b\n\
|/\n\
* \x1fCCC\x1fccc\x1f\x1fCy\x1f1700000100\n  \x1eInitial\n";

    #[test]
    fn ages_read_as_git_writes_them() {
        let now = 1_700_000_000;
        let age = |seconds: i64| relative_age(now - seconds, now);
        assert_eq!(age(0), "0 seconds ago");
        assert_eq!(age(1), "1 second ago");
        assert_eq!(age(89), "89 seconds ago");
        assert_eq!(age(90), "2 minutes ago");
        assert_eq!(age(60), "60 seconds ago");
        assert_eq!(age(60 * 89 + 29), "89 minutes ago");
        assert_eq!(age(60 * 90), "2 hours ago");
        assert_eq!(age(3600), "60 minutes ago");
        assert_eq!(age(3600 * 35), "35 hours ago");
        assert_eq!(age(3600 * 36), "2 days ago");
        assert_eq!(age(86_400), "24 hours ago");
        assert_eq!(age(86_400 * 13), "13 days ago");
        assert_eq!(age(86_400 * 14), "2 weeks ago");
        assert_eq!(age(86_400 * 69), "10 weeks ago");
        assert_eq!(age(86_400 * 70), "2 months ago");
        assert_eq!(age(86_400 * 364), "12 months ago");
        assert_eq!(age(86_400 * 365), "1 year ago");
        assert_eq!(age(86_400 * 400), "1 year, 1 month ago");
        assert_eq!(age(86_400 * 800), "2 years, 2 months ago");
        assert_eq!(age(86_400 * 1825), "5 years ago");
        assert_eq!(relative_age(now + 5, now), "in the future");
    }

    #[test]
    fn the_tree_redraws_each_second_while_its_newest_age_counts_seconds() {
        let now = 1_700_000_000;
        assert_eq!(age_refresh(Some(now - 1), now), Duration::from_secs(1));
        assert_eq!(age_refresh(Some(now - 89), now), Duration::from_secs(1));
        assert_eq!(age_refresh(Some(now - 90), now), Duration::from_secs(30));
        assert_eq!(age_refresh(Some(now + 5), now), Duration::from_secs(30));
        assert_eq!(age_refresh(None, now), Duration::from_secs(30));
        let (lines, _) = parse_history(LOG, 10);
        let history = History {
            lines: lines.into(),
            cut: false,
            base_mark: None,
            pick: TreePick::HeadAndLocal,
        };
        assert_eq!(history.newest(), Some(1_700_000_300));
    }

    #[test]
    fn the_text_graph_splits_into_lines_and_commits() {
        let (lines, cut) = parse_history(LOG, 10);
        assert!(!cut);
        assert_eq!(lines.len(), 4);
        assert_eq!(
            (lines[0].graph.as_str(), lines[0].graph2.as_str()),
            ("* ", "| ")
        );
        let first = lines[0].commit.as_ref().unwrap();
        assert_eq!(
            (first.id.as_str(), first.short.as_str(), first.refs.as_str()),
            ("AAA", "aaa", "HEAD -> feature")
        );
        assert_eq!(
            (first.subject.as_str(), first.author.as_str()),
            ("Add x", "Ann")
        );
        assert_eq!(first.time, 1_700_000_300);
        assert_eq!(lines[1].graph2, "| | ");
        assert_eq!(lines[1].commit.as_ref().unwrap().subject, "Fix: a, b");
        assert_eq!(
            lines[2],
            TreeLine {
                graph: "|/".into(),
                graph2: String::new(),
                commit: None
            }
        );
        assert_eq!(
            (
                lines[3].graph2.as_str(),
                lines[3].commit.as_ref().unwrap().subject.as_str()
            ),
            ("  ", "Initial")
        );
        assert_eq!(lines[3].commit.as_ref().unwrap().refs, "");
    }

    #[test]
    fn the_text_graph_stops_after_the_limit() {
        let (lines, cut) = parse_history(LOG, 2);
        assert!(cut);
        let shorts: Vec<&str> = lines
            .iter()
            .filter_map(|l| l.commit.as_ref().map(|c| c.short.as_str()))
            .collect();
        assert_eq!(shorts, ["aaa", "bbb"]);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn a_commit_shows_its_files_against_its_parent() {
        use crate::review::git::Category;
        use crate::review::model::ChangeKind;
        let (_dir, fx) = make_fixture();
        let root = fx.join("branch");
        let id = |rev: &str| branch::resolve(&root, rev).unwrap().unwrap();
        let rows = |c: &CommitChanges| {
            assert!(c.changes.iter().all(|ch| ch.category == Category::Commit));
            let mut rows: Vec<(String, ChangeKind)> = c
                .changes
                .iter()
                .map(|ch| (ch.path.display(), ch.kind.clone()))
                .collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            rows
        };
        let feature_1 = commit_changes(&root, &id("HEAD~1")).unwrap();
        assert_eq!(feature_1.parent, id("main~1"));
        assert_eq!(
            rows(&feature_1),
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
        let change = feature_1
            .changes
            .iter()
            .find(|c| c.path.display() == "change.txt");
        assert_eq!(change.unwrap().lines, Some((1, 1)));
        let renamed = feature_1
            .changes
            .iter()
            .find(|c| c.path.display() == "renamed.txt");
        assert_eq!(
            renamed
                .and_then(|c| c.orig_path.as_ref())
                .map(|p| p.display()),
            Some("rename-me.txt".to_string())
        );
        let root_commit = commit_changes(&root, &id("main~1")).unwrap();
        assert_eq!(root_commit.parent, EMPTY_TREE);
        assert!(
            rows(&root_commit)
                .iter()
                .all(|(_, kind)| *kind == ChangeKind::Added)
        );
        assert_eq!(rows(&root_commit).len(), 4);
    }

    #[test]
    fn ref_names_become_badges() {
        let badge = |name: &str, kind| Badge {
            name: name.into(),
            kind,
        };
        // HEAD, local branches, origin's branches, then tags, each in Git's order.
        assert_eq!(
            ref_badges("HEAD -> feature, tag: v1, origin/main, main"),
            [
                badge("HEAD", RefKind::Head),
                badge("feature", RefKind::Branch),
                badge("main", RefKind::Branch),
                badge("origin/main", RefKind::Remote),
                badge("v1", RefKind::Tag)
            ]
        );
        assert_eq!(ref_badges("HEAD"), [badge("HEAD", RefKind::Head)]);
        assert!(ref_badges("").is_empty());
    }

    #[test]
    fn each_ref_has_a_checkout_only_where_it_makes_sense() {
        let badge = |name: &str, kind| Badge {
            name: name.into(),
            kind,
        };
        let branch = |name: &str| Some(CheckoutTarget::Branch(name.into()));
        let refs = "HEAD -> main, feature, origin/feature, origin/main, origin/pr-1, tag: v1";
        assert_eq!(
            checkout_badges(refs, Some("main")),
            [
                (badge("HEAD", RefKind::Head), None),
                // Checked out.
                (badge("main", RefKind::Branch), None),
                (badge("feature", RefKind::Branch), branch("feature")),
                // The same Checkout as feature's.
                (badge("origin/feature", RefKind::Remote), None),
                (badge("origin/main", RefKind::Remote), None),
                (badge("origin/pr-1", RefKind::Remote), branch("pr-1")),
                (
                    badge("v1", RefKind::Tag),
                    Some(CheckoutTarget::Tag("v1".into()))
                ),
            ]
        );
    }

    #[test]
    fn checkout_offers_each_branch_and_tag_once_but_not_what_is_checked_out() {
        let branch = |name: &str| CheckoutTarget::Branch(name.into());
        let tag = |name: &str| CheckoutTarget::Tag(name.into());
        assert_eq!(
            checkout_targets(
                "feature, origin/feature, origin/pr-1, tag: v1",
                Some("main")
            ),
            [branch("feature"), branch("pr-1"), tag("v1")]
        );
        assert_eq!(
            checkout_targets("HEAD -> main, origin/main, tag: v1", Some("main")),
            [tag("v1")]
        );
        assert_eq!(checkout_targets("origin/main", Some("main")), []);
        // HEAD is detached at this commit: its tags are checked out already.
        assert_eq!(
            checkout_targets("HEAD, tag: v1, main", None),
            [branch("main")]
        );
        assert_eq!(checkout_targets("", None), []);
    }

    #[test]
    fn the_history_of_the_branch_fixture_shows_the_split() {
        let (_dir, fx) = make_fixture();
        // Origin's branches name the commits of the history; one that is not in it (a new pull
        // request branch) adds no commit. Other remotes and origin/HEAD do not show.
        let branch_dir = fx.join("branch");
        let main = branch::resolve(&branch_dir, "main").unwrap().unwrap();
        let git = |args: &[&str]| git_env(&branch_dir, args, &[]);
        git(&["update-ref", "refs/remotes/origin/main", &main]);
        git(&["update-ref", "refs/remotes/upstream/main", &main]);
        git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        let pr = git(&[
            "commit-tree",
            "main^{tree}",
            "-p",
            "main",
            "-m",
            "pull request",
        ]);
        git(&["update-ref", "refs/remotes/origin/pr-1", &pr]);
        let HistoryOutcome::Ready(history) =
            load_history(&fx.join("branch"), &TreePick::HeadAndLocal, None, 500).unwrap()
        else {
            panic!("no history");
        };
        assert!(!history.cut);
        let subjects: Vec<&str> = history
            .lines
            .iter()
            .filter_map(|l| l.commit.as_ref().map(|c| c.subject.as_str()))
            .collect();
        let mut sorted = subjects.clone();
        sorted.sort();
        assert_eq!(sorted, ["base", "feature 1", "feature 2", "main moves on"]);
        assert!(
            history
                .lines
                .iter()
                .filter_map(|l| l.commit.as_ref())
                .all(|c| !c.refs.contains("pr-1") && !c.refs.contains("HEAD,")),
            "no pull request branch, no origin/HEAD"
        );
        assert_eq!(subjects.last(), Some(&"base"));
        let refs = |s: &str| {
            history
                .lines
                .iter()
                .filter_map(|l| l.commit.as_ref())
                .find(|c| c.subject == s)
                .map(|c| c.refs.clone())
                .unwrap()
        };
        assert!(
            refs("feature 2").contains("HEAD -> feature"),
            "{}",
            refs("feature 2")
        );
        let names =
            |s: &str| -> Vec<String> { ref_badges(&refs(s)).into_iter().map(|b| b.name).collect() };
        assert_eq!(names("main moves on"), ["main", "origin/main"]);
        // Git draws the split on a commit's second line, or on a line of its own.
        assert!(
            history
                .lines
                .iter()
                .any(|l| l.graph.contains('/') || l.graph2.contains('/')),
            "the split shows"
        );
        let base = crate::review::branch::resolve(&fx.join("branch"), "main~1").unwrap();
        assert_eq!(
            history.base_mark, base,
            "the base mark is the merge base with main"
        );
        assert!(matches!(
            load_history(&fx.join("unborn"), &TreePick::HeadAndLocal, None, 500).unwrap(),
            HistoryOutcome::Note(n) if n == "No commits yet."
        ));
    }

    #[test]
    fn a_picked_branch_shows_alone() {
        let (_dir, fx) = make_fixture();
        let dir = fx.join("branch");
        let git = |args: &[&str]| git_env(&dir, args, &[]);
        let pr = git(&[
            "commit-tree",
            "main^{tree}",
            "-p",
            "main",
            "-m",
            "pull request",
        ]);
        git(&["update-ref", "refs/remotes/origin/pr-1", &pr]);
        // A tag with the branch's name does not change what the Tree shows.
        git(&["tag", "main", "main~1"]);
        let subjects = |pick: &TreePick| -> Vec<String> {
            let HistoryOutcome::Ready(h) = load_history(&dir, pick, None, 500).unwrap() else {
                panic!("no history");
            };
            h.lines
                .iter()
                .filter_map(|l| l.commit.as_ref().map(|c| c.subject.clone()))
                .collect()
        };
        assert_eq!(
            subjects(&TreePick::local("main")),
            ["main moves on", "base"]
        );
        assert_eq!(
            subjects(&TreePick::origin("pr-1")),
            ["pull request", "main moves on", "base"]
        );
        let mut all = subjects(&TreePick::HeadAndLocal);
        all.sort();
        assert_eq!(all, ["base", "feature 1", "feature 2", "main moves on"]);
    }

    #[test]
    fn a_picked_branch_that_is_gone_says_so() {
        let (_dir, fx) = make_fixture();
        assert!(matches!(
            load_history(&fx.join("branch"), &TreePick::origin("gone"), None, 500).unwrap(),
            HistoryOutcome::Note(n) if n == "The branch is gone."
        ));
    }

    #[test]
    fn the_shown_ref_names_come_from_the_tree_as_it_is_now() {
        let line = |id: &str, refs: &str| TreeLine {
            graph: "*".into(),
            graph2: "|".into(),
            commit: Some(TreeCommit {
                id: id.into(),
                short: id.into(),
                refs: refs.into(),
                subject: "s".into(),
                author: "a".into(),
                time: 0,
            }),
        };
        let history = |cut| History {
            lines: vec![line("aaa", "HEAD -> main"), line("bbb", "")].into(),
            cut,
            base_mark: None,
            pick: TreePick::HeadAndLocal,
        };
        assert_eq!(history(false).refs_of("aaa"), Some("HEAD -> main"));
        assert_eq!(history(false).refs_of("bbb"), Some(""));
        // A commit that left every branch has no names; in a cut history it may be older.
        assert_eq!(history(false).refs_of("ccc"), Some(""));
        assert_eq!(history(true).refs_of("ccc"), None);
        // A picked branch shows only its own commits: one outside it may be on another branch.
        let picked = History {
            pick: TreePick::origin("pr-1"),
            ..history(false)
        };
        assert_eq!(picked.refs_of("aaa"), Some("HEAD -> main"));
        assert_eq!(picked.refs_of("ccc"), None);
    }

    /// Runs git in `dir` without the user's or the system's config, so commits never sign.
    pub(crate) fn git_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "RAD Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "RAD Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .envs(env.iter().copied())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn commit_details_show_who_when_the_refs_and_the_whole_message() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_env(repo, &["init", "-q", "-b", "main"], &[]);
        git_env(repo, &["commit", "-q", "--allow-empty", "-m", "first"], &[]);
        let first = branch::resolve(repo, "HEAD").unwrap().unwrap();
        std::fs::write(repo.join("a.txt"), "a\n").unwrap();
        git_env(repo, &["add", "a.txt"], &[]);
        let message = "Subject line\n\nBody line one.\nBody line two.";
        git_env(
            repo,
            &["commit", "-q", "-m", message],
            &[
                ("GIT_AUTHOR_NAME", "Ana Šimić"),
                ("GIT_AUTHOR_EMAIL", "ana@example.invalid"),
                // A one-digit day: `%e` pads it with a space.
                ("GIT_AUTHOR_DATE", "2026-11-05T10:45:48+01:00"),
                ("GIT_COMMITTER_NAME", "Cid Committer"),
                ("GIT_COMMITTER_EMAIL", "cid@example.invalid"),
                ("GIT_COMMITTER_DATE", "2026-11-30T12:34:15+01:00"),
            ],
        );
        git_env(repo, &["tag", "v1"], &[]);
        git_env(
            repo,
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
            &[],
        );
        git_env(
            repo,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ],
            &[],
        );
        let id = branch::resolve(repo, "HEAD").unwrap().unwrap();
        let d = commit_details(repo, &id).unwrap();
        assert_eq!(d.id, id);
        assert_eq!(d.author, "Ana Šimić <ana@example.invalid>");
        assert_eq!(d.committer, "Cid Committer <cid@example.invalid>");
        // As in the Tree: origin's branches, but not origin/HEAD.
        let names: Vec<String> = ref_badges(&d.refs).into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["HEAD", "main", "origin/main", "v1"]);
        assert_eq!(d.message, message);
        // Local time in the long form, such as "30 November 2026 at 10:45:48 CET".
        for date in [&d.author_date, &d.committer_date] {
            assert!(date.contains(" 2026 at "), "{date}");
            assert!(!date.starts_with(' '), "{date}");
        }
        assert_ne!(d.author_date, d.committer_date);
        assert_eq!(commit_details(repo, &first).unwrap().refs, "");
    }
}
