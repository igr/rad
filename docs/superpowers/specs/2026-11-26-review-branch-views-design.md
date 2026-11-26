# Review: branch views (design)

Date: 2026-11-26. Approved by the owner in conversation ("all good, go").

## Intent

Review shows only uncommitted changes. When Claude commits its work, that work leaves Review. The owner wants to see the work of a branch too: the commits alone, the uncommitted work alone, and both together.

## What gets built

- A three-way switch in the Review header: **Uncommitted** (today's view, the default), **Branch commits**, **Branch + uncommitted**. Review shows one view at a time. The choice is saved with the workspace (`WorkspaceUi.review_mode`).
- **Uncommitted**: no change (Conflicts, Staged, Unstaged, Untracked).
- **Branch commits**: one list of files, compared from the merge base of the base branch and HEAD to HEAD.
- **Branch + uncommitted**: one list of files, compared from the merge base to the working files. Untracked files are in the list as new files.
- For each worktree, a row "N commits since `<base>`" with **Change base…**. The base is saved for each worktree root (`WorkspaceUi.review_base`). The default is `main`, then `master`. Any revision that Git can resolve is accepted, for example `origin/main` or `develop`.
- Open in Browse: the old side opens a read-only snapshot at the merge base (new `GitRev::Base`). The new side opens a read-only HEAD snapshot (Branch commits) or the working file (Branch + uncommitted).
- A note replaces the list when: the branch has no commits yet; the base is not found; there are no commits since the base (for example on `main` itself); there is no common commit.
- Refresh: the same triggers as today (files and `.git`). A new commit or a moved base updates the branch views.

## Non-goals

- No commit list or history browsing (plan §2.2).
- No Git writes. VCR still never changes the repository.
- No menu items or shortcuts for the switch in this change.
- No view that shows all three at the same time. Rejected: one file could show up to five times.

## Constraints

- Read-only Git through the installed `git`, the same as the rest of Review (`src/review/git.rs`).
- The base text comes from the user. Reject text that starts with `-` or has whitespace or control characters, so it cannot become a Git option.
- Plan §8.1: the Uncommitted view keeps its four groups. One HEAD-to-working-tree diff does not replace them.

## Approaches

1. **Git command line, extend the Review model (chosen).** Two new `Category` values. `git merge-base`, `git rev-list --count` and `git diff --raw -z` make the lists; `git diff` makes the patches. The same process runner, limits and background threads as today.
2. libgit2 (`git2` crate). Rejected: a C dependency and a second Git implementation with different rename and config behaviour.
3. Build Branch + uncommitted inside VCR from the commit diff and the uncommitted diffs. Rejected: two patches for each file and hunk merging are error-prone, and Git compares a commit with the working tree directly.

## Left to the builder

- Exact labels and layout of the switch.
- Caching, for example no new branch diff when HEAD and the base did not move.
- Tests: a fixture repository where `main` moves after the split (this proves merge-base semantics, not a two-dot diff), with a rename, a delete, and staged, unstaged and untracked work.
