//! The files checked in Review, per worktree, and what Git gets for the files of the list.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::git::Category;
use super::model::{Change, ChangeKind};
use super::status::GitPath;

/// Groups with checkboxes. A commit of a conflicted file would mark the conflict as solved.
pub fn checkable(category: Category) -> bool {
    matches!(category, Category::Changes | Category::Untracked)
}

/// Rows with a checkbox. A commit of a repository inside this one would add it as a submodule that
/// has no URL.
pub fn can_check(change: &Change) -> bool {
    checkable(change.category) && !change.is_repository()
}

#[derive(Default)]
pub struct Checks(HashMap<PathBuf, BTreeSet<GitPath>>);

/// What Commit and Discard get from the files of the list that they take.
#[derive(Debug, Default, PartialEq)]
pub struct Picked {
    /// The files, each once: one that Git does not track any more can be listed twice, as deleted
    /// and as untracked.
    pub files: usize,
    /// The files and the old names of the renamed ones (not the sources of copies: they stay).
    pub paths: Vec<GitPath>,
    /// The untracked files: the only ones Commit adds before `git commit --only`.
    pub untracked: Vec<GitPath>,
    /// What the changes take away: deleted files, and old names of renamed ones that are not
    /// picked themselves.
    pub deleted: Vec<GitPath>,
}

pub fn pick<'a>(changes: impl IntoIterator<Item = &'a Change>) -> Picked {
    let mut picked = Picked::default();
    let mut seen = HashSet::new();
    let mut old_names = Vec::new();
    for c in changes {
        if seen.insert(&c.path) {
            picked.paths.push(c.path.clone());
        }
        if !matches!(c.kind, ChangeKind::Copied { .. }) {
            old_names.extend(&c.orig_path);
        }
        if c.kind == ChangeKind::Deleted {
            picked.deleted.push(c.path.clone());
        }
        if c.category == Category::Untracked {
            picked.untracked.push(c.path.clone());
        }
    }
    picked.files = picked.paths.len();
    for old in old_names {
        if seen.insert(old) {
            picked.paths.push(old.clone());
            picked.deleted.push(old.clone());
        }
    }
    picked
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

    /// The listed files with a check.
    fn checked<'a>(
        &self,
        worktree: &Path,
        listed: &'a [Change],
    ) -> impl Iterator<Item = &'a Change> {
        let set = self.0.get(worktree).filter(|set| !set.is_empty());
        set.into_iter().flat_map(move |set| {
            listed
                .iter()
                .filter(move |c| can_check(c) && set.contains(&c.path))
        })
    }

    pub fn any_checked(&self, worktree: &Path, listed: &[Change]) -> bool {
        self.checked(worktree, listed).next().is_some()
    }

    pub fn picked(&self, worktree: &Path, listed: &[Change]) -> Picked {
        pick(self.checked(worktree, listed))
    }

    /// Drops the checks of files that are no longer listed.
    pub fn retain_listed(&mut self, worktree: &Path, listed: &[Change]) {
        if let Some(set) = self.0.get_mut(worktree) {
            let listed: HashSet<&GitPath> = listed
                .iter()
                .filter(|c| can_check(c))
                .map(|c| &c.path)
                .collect();
            set.retain(|path| listed.contains(path));
        }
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
        // After `git rm --cached a`.
        let mut gone = change(Category::Changes, "a", None);
        gone.kind = ChangeKind::Deleted;
        let listed = [
            gone,
            change(Category::Untracked, "a", None),
            change(Category::Untracked, "b", None),
        ];
        let mut c = Checks::default();
        c.set(w(), &p("a"), true);
        assert!(c.is_checked(w(), &p("a")));
        assert_eq!(
            c.picked(w(), &listed),
            Picked {
                files: 1,
                paths: vec![p("a")],
                untracked: vec![p("a")],
                deleted: vec![p("a")]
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
        c.retain_listed(w(), &[change(Category::Changes, "a", None)]);
        assert!(c.is_checked(w(), &p("a")));
        assert!(!c.is_checked(w(), &p("b")));
    }

    #[test]
    fn a_rename_brings_its_old_path_and_a_copy_not_its_source() {
        let row = |kind, path, orig| Change {
            kind,
            ..change(Category::Changes, path, orig)
        };
        let renamed = ChangeKind::Renamed { score: 100 };
        let picked = |changes: &[Change]| {
            let picked = pick(changes);
            (picked.files, picked.paths, picked.deleted)
        };
        assert_eq!(
            picked(&[row(renamed.clone(), "new", Some("old"))]),
            (1, vec![p("new"), p("old")], vec![p("old")])
        );
        assert_eq!(
            picked(&[row(
                ChangeKind::Copied { score: 100 },
                "copy",
                Some("source")
            )]),
            (1, vec![p("copy")], vec![])
        );
        // Renamed, then deleted.
        assert_eq!(
            picked(&[row(ChangeKind::Deleted, "new", Some("old"))]),
            (1, vec![p("new"), p("old")], vec![p("new"), p("old")])
        );
        // A new file with the old name, picked too.
        let again = change(Category::Untracked, "old", None);
        assert_eq!(
            picked(&[row(renamed, "new", Some("old")), again]),
            (2, vec![p("new"), p("old")], vec![])
        );
    }

    #[test]
    fn the_commit_button_asks_only_for_a_listed_file_with_a_check() {
        let listed = [
            change(Category::Changes, "a", None),
            change(Category::Conflicted, "c", None),
        ];
        let mut c = Checks::default();
        assert!(!c.any_checked(w(), &listed));
        c.set_all(w(), &[p("c"), p("not listed")], true);
        assert!(!c.any_checked(w(), &listed));
        c.set(w(), &p("a"), true);
        assert!(c.any_checked(w(), &listed));
        assert!(!c.any_checked(Path::new("/other"), &listed));
    }

    #[test]
    fn a_repository_inside_this_one_is_never_picked() {
        let listed = ["a", "nested/"].map(|path| change(Category::Untracked, path, None));
        assert_eq!(listed.each_ref().map(can_check), [true, false]);
        // The checkbox of the group sets both.
        let mut c = Checks::default();
        c.set_all(w(), &[p("a"), p("nested/")], true);
        assert_eq!(c.picked(w(), &listed).paths, [p("a")]);
        c.set(w(), &p("a"), false);
        assert!(!c.any_checked(w(), &listed));
        c.retain_listed(w(), &listed);
        assert!(!c.is_checked(w(), &p("nested/")));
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
