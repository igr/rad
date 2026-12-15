# Branch list: right-click menu, Delete Branch and a branch's changes: design

Date: 2026-12-15. The owner approved this design and chose "Branch changes" for the click.

## Intent

- The owner wants a right-click menu on the rows of Review's branch list, with an item that deletes a branch.
- The owner wants a click on a branch to show the branch on the left and to keep the branch list open. Why: the owner moves between the branch list and the Tree when they choose. A click must not jump to the Tree.
- A later GitHub list of pull requests can use the same left side: a pull request is a branch and a base.

## Behavior

### A click shows the branch on the left

- A click or Enter on a branch row keeps the branch list open. The branch becomes the Tree's pick, as before: its row has the check, the line names it, and Tree or Esc shows its graph.
- The list on the left shows the files that the branch changed since the base, from the merge base of the branch and the base to the branch's last commit. The base is Review's base of the project: main, then master, or the chosen one. No checkout runs.
- The rows are a new group, Branch, with the sides Base → Branch. A click on a file shows its diff. Open in Browse opens the read-only snapshots. The rows have no checkboxes, and the commit box does not show.
- A block above the files names the branch as a badge and says "N commits since <base>".
- The base button shows in the top row while a branch shows, with the base of this comparison. A new base compares again.
- Back to the mode's list: the first row (HEAD and local branches), the Uncommitted and Branch commits buttons, and closing the panel. A click on a commit in the Tree shows that commit in place of the branch.
- RAD reads the branch again when Git's folders change (a commit, a fetch) and on Refresh. When the branch is no longer in the list, the mode's list comes back.
- In place of the files, a note says why there are none: "No commits since <base>.", "The branch is gone.", "<branch> and "<base>" have no common commit.", or the note of a missing base.

### Right-click menu

On a branch row; the first row has none.

- **Checkout <name>**: as Checkout in the Tree. Off for the checked-out branch and while a Git action runs.
- **Show in Tree**: picks the branch and shows its graph. This is what a click did before.
- **Use as Base**: Branch commits compares HEAD with this branch.
- **Copy Branch Name**: `main`, or `origin/main` on origin's rows.
- **Open on GitHub**: on origin's rows, when origin is a GitHub repository. It opens the branch's page.
- **Delete Branch…**: on local rows. Off for the checked-out branch and while a Git action runs.

### Delete Branch…

- RAD counts the commits that only this branch has: on no other local branch, on no remote's branch and under no tag.
- A dialog asks "Delete Branch <name>?". It says that no commit is lost, or that N commits are lost. Its buttons are Cancel and Delete Branch.
- Then `git branch -D <name>` runs. The popup says "Deleted <name> (was <short id>).", so the owner can make the branch again from that commit. When the delete loses commits, the popup stays until the owner closes it (added on 2026-12-15, after the first GUI run).
- Git refuses a branch that a worktree has checked out. Its message shows in the failure dialog.
- Origin's branches have no Delete: it would delete the branch on GitHub for everyone.

## Approaches

- What a click shows: the branch's changes since the base (the owner's choice), or only its last commit (less code, but one commit is not the branch).
- The rows: a new category, Branch (chosen: the list and Browse's snapshots name the sides Base and Branch), or commit rows with the merge base as the parent (no: the list would say Parent → Commit).
- Delete: one dialog that says how many commits are lost, then `-D` (chosen), or `-d` first and a second dialog when Git refuses (no: after a squash merge on GitHub, Git refuses every time).

## Non-goals

- Deleting a branch on origin. Renaming or merging a branch.
- A preview while ↑ and ↓ move in the branch list.
- GitHub pull requests.

## Left to the builder

- Names: `Category::Branch`; `branch::branch_changes(worktree, base, name)`; `push::own_commits`, `push::delete_branch`, `push::branch_url`; the view's `ShownBranch`, `show_branch`, `leave_shown`; the actions `ShowInTree`, `CopyText` (the old `CopyCommitId`) and `DeleteBranch`; `RemoteAction::DeleteBranch`.
- The menu's items come from a pure function, so tests cover which items a row has and which are off.
- Delete runs in the worktree whose branch list showed the row, also when another project is selected meanwhile.
