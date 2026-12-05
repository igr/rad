//! The files checked in Review, per worktree. A file has one state, also when it is listed twice.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::git::Category;
use super::model::{Change, ChangeKind};
use super::status::GitPath;

/// Rows with a checkbox. Staging a conflicted file would mark the conflict as solved.
pub fn checkable(category: Category) -> bool {
    matches!(
        category,
        Category::Staged | Category::Unstaged | Category::Untracked
    )
}

/// Rows whose file `git add` takes: all but staged deletions (Git has no file for them).
fn addable(c: &Change) -> bool {
    !(c.category == Category::Staged && c.kind == ChangeKind::Deleted)
}

#[derive(Default)]
pub struct Checks(HashMap<PathBuf, BTreeSet<GitPath>>);

/// What Stage and Commit get from the checked files.
#[derive(Debug, Default, PartialEq)]
pub struct Picked {
    /// Checked files, each once.
    pub files: usize,
    /// For `git add`: without staged deletions and old names of renames (Git has neither file).
    pub add: Vec<GitPath>,
    /// The checked untracked files: the only ones Commit adds before `git commit --only`.
    pub untracked: Vec<GitPath>,
    /// For `git commit --only`: the checked files and the old names of their staged renames
    /// (not the sources of copies: they stay).
    pub commit: Vec<GitPath>,
    /// The deletions Commit commits: checked staged deletions, also when the file is listed as
    /// untracked too, and old names of staged renames that are not checked themselves.
    pub deleted: Vec<GitPath>,
}

impl Checks {
    pub fn is_checked(&self, worktree: &Path, path: &GitPath) -> bool {
        self.0.get(worktree).is_some_and(|set| set.contains(path))
    }

    pub fn set(&mut self, worktree: &Path, path: &GitPath, on: bool) {
        self.set_all(worktree, std::slice::from_ref(path), on);
    }

    pub fn set_all(&mut self, worktree: &Path, paths: &[GitPath], on: bool) {
        let set = self.0.entry(worktree.to_path_buf()).or_default();
        for path in paths {
            if on {
                set.insert(path.clone());
            } else {
                set.remove(path);
            }
        }
    }

    /// Whether all `paths` are checked, and whether some are.
    pub fn state<'a>(
        &self,
        worktree: &Path,
        paths: impl IntoIterator<Item = &'a GitPath>,
    ) -> (bool, bool) {
        let Some(set) = self.0.get(worktree).filter(|set| !set.is_empty()) else {
            return (false, false);
        };
        let (mut checked, mut unchecked) = (false, false);
        for path in paths {
            if set.contains(path) {
                checked = true;
            } else {
                unchecked = true;
            }
            if checked && unchecked {
                break;
            }
        }
        (checked && !unchecked, checked)
    }

    /// What the Stage and Commit buttons need, without building [`Picked`]: whether a listed file
    /// is checked, and whether `git add` takes one of them.
    pub fn any_picked(&self, worktree: &Path, listed: &[Change]) -> (bool, bool) {
        let Some(set) = self.0.get(worktree).filter(|set| !set.is_empty()) else {
            return (false, false);
        };
        let mut checked = false;
        for c in listed
            .iter()
            .filter(|c| checkable(c.category) && set.contains(&c.path))
        {
            if addable(c) {
                return (true, true);
            }
            checked = true;
        }
        (checked, false)
    }

    /// Drops the checks of files that are no longer listed.
    pub fn retain_listed(&mut self, worktree: &Path, listed: &[Change]) {
        if let Some(set) = self.0.get_mut(worktree) {
            let listed: HashSet<&GitPath> = listed
                .iter()
                .filter(|c| checkable(c.category))
                .map(|c| &c.path)
                .collect();
            set.retain(|path| listed.contains(path));
        }
    }

    pub fn picked(&self, worktree: &Path, listed: &[Change]) -> Picked {
        let Some(set) = self.0.get(worktree) else {
            return Picked::default();
        };
        let mut picked = Picked::default();
        let mut seen = HashSet::new();
        let mut to_add = HashSet::new();
        let mut old_names = Vec::new();
        for c in listed
            .iter()
            .filter(|c| checkable(c.category) && set.contains(&c.path))
        {
            if seen.insert(&c.path) {
                picked.commit.push(c.path.clone());
            }
            if c.category == Category::Staged && matches!(c.kind, ChangeKind::Renamed { .. }) {
                old_names.extend(&c.orig_path);
            }
            if addable(c) {
                to_add.insert(&c.path);
            } else {
                picked.deleted.push(c.path.clone());
            }
            if c.category == Category::Untracked {
                picked.untracked.push(c.path.clone());
            }
        }
        picked.files = picked.commit.len();
        picked.add = picked
            .commit
            .iter()
            .filter(|p| to_add.contains(p))
            .cloned()
            .collect();
        for old in old_names {
            if seen.insert(old) {
                picked.commit.push(old.clone());
                picked.deleted.push(old.clone());
            }
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::review::git::Category;
    use crate::review::model::{Change, ChangeKind};
    use crate::review::status::GitPath;

    fn w() -> &'static Path {
        Path::new("/w")
    }

    fn p(s: &str) -> GitPath {
        GitPath(s.as_bytes().to_vec())
    }

    fn change(category: Category, path: &str, orig: Option<&str>) -> Change {
        Change {
            category,
            path: p(path),
            orig_path: orig.map(p),
            kind: ChangeKind::Modified,
            mode_change: None,
            submodule_note: None,
            old_blob: None,
            new_blob: None,
            lines: None,
        }
    }

    #[test]
    fn a_file_listed_twice_has_one_check() {
        let listed = [
            change(Category::Staged, "a", None),
            change(Category::Unstaged, "a", None),
            change(Category::Untracked, "b", None),
        ];
        let mut c = Checks::default();
        c.set(w(), &p("a"), true);
        assert!(c.is_checked(w(), &p("a")));
        assert_eq!(
            c.picked(w(), &listed),
            Picked {
                files: 1,
                add: vec![p("a")],
                untracked: vec![],
                commit: vec![p("a")],
                deleted: vec![]
            }
        );
        c.set(w(), &p("a"), false);
        assert_eq!(c.picked(w(), &listed).files, 0);
    }

    #[test]
    fn the_category_check_sets_all_and_shows_some() {
        let mut c = Checks::default();
        let all = [p("a"), p("b")];
        c.set_all(w(), &all, true);
        assert_eq!(c.state(w(), &all), (true, true));
        c.set(w(), &p("b"), false);
        assert_eq!(c.state(w(), &all), (false, true));
        c.set_all(w(), &all, false);
        assert_eq!(c.state(w(), &all), (false, false));
    }

    #[test]
    fn checks_of_files_that_left_the_list_go_away() {
        let mut c = Checks::default();
        c.set_all(w(), &[p("a"), p("b")], true);
        c.retain_listed(w(), &[change(Category::Unstaged, "a", None)]);
        assert!(c.is_checked(w(), &p("a")));
        assert!(!c.is_checked(w(), &p("b")));
    }

    #[test]
    fn a_staged_rename_brings_its_old_path() {
        let mut c = Checks::default();
        c.set(w(), &p("new"), true);
        let mut rename = change(Category::Staged, "new", Some("old"));
        rename.kind = ChangeKind::Renamed { score: 100 };
        let listed = [rename];
        assert_eq!(
            c.picked(w(), &listed),
            Picked {
                files: 1,
                add: vec![p("new")],
                untracked: vec![],
                commit: vec![p("new"), p("old")],
                deleted: vec![p("old")]
            }
        );
    }

    #[test]
    fn a_staged_copy_does_not_bring_its_source() {
        let mut c = Checks::default();
        c.set(w(), &p("copy"), true);
        let mut copy = change(Category::Staged, "copy", Some("source"));
        copy.kind = ChangeKind::Copied { score: 100 };
        assert_eq!(
            c.picked(w(), &[copy]),
            Picked {
                files: 1,
                add: vec![p("copy")],
                untracked: vec![],
                commit: vec![p("copy")],
                deleted: vec![]
            }
        );
    }

    #[test]
    fn a_staged_deletion_is_committed_but_not_added() {
        let mut c = Checks::default();
        c.set_all(w(), &[p("gone"), p("back")], true);
        let mut gone = change(Category::Staged, "gone", None);
        gone.kind = ChangeKind::Deleted;
        let mut back = change(Category::Staged, "back", None);
        back.kind = ChangeKind::Deleted;
        let listed = [gone, back, change(Category::Untracked, "back", None)];
        assert_eq!(
            c.picked(w(), &listed),
            Picked {
                files: 2,
                add: vec![p("back")],
                untracked: vec![p("back")],
                commit: vec![p("gone"), p("back")],
                deleted: vec![p("gone"), p("back")]
            }
        );
    }

    #[test]
    fn the_buttons_get_what_picked_gives() {
        let mut gone = change(Category::Staged, "gone", None);
        gone.kind = ChangeKind::Deleted;
        let listed = [
            gone,
            change(Category::Unstaged, "a", None),
            change(Category::Conflicted, "c", None),
        ];
        assert_eq!(Checks::default().any_picked(w(), &listed), (false, false));
        let mut c = Checks::default();
        for (path, want) in [
            ("c", (false, false)),
            ("gone", (true, false)),
            ("a", (true, true)),
        ] {
            c.set(w(), &p(path), true);
            let picked = c.picked(w(), &listed);
            assert_eq!((picked.files > 0, !picked.add.is_empty()), want, "{path}");
            assert_eq!(c.any_picked(w(), &listed), want, "{path}");
        }
    }

    #[test]
    fn conflicted_files_are_never_picked() {
        assert!(!checkable(Category::Conflicted));
        let mut c = Checks::default();
        c.set(w(), &p("c"), true);
        let listed = [change(Category::Conflicted, "c", None)];
        assert_eq!(c.picked(w(), &listed).files, 0);
        c.retain_listed(w(), &listed);
        assert!(!c.is_checked(w(), &p("c")));
    }
}
