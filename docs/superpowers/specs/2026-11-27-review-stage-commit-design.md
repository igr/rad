# Stage and commit in Review (design)

Date: 2026-11-27. Short design; waiting for the owner's approval.

## Intent

Review shows what an agent changed. The owner wants to commit from Review after looking at the changes, without the Terminal. These are RAD's first Git writes: Stage and Commit, nothing else.

## What gets built

Only in Uncommitted mode. Branch commits mode stays as it is: no checkboxes, no message box, no buttons.

- **Checkboxes.** Every file row under Staged, Unstaged and Untracked has a checkbox. A file has one state: a file listed twice (Staged and Unstaged) shows the same state in both rows, and a click changes both. Nothing is checked at first. A category row (for example "Unstaged (5)") has a checkbox that checks or unchecks all its files; it shows checked when all are. Conflicted rows have no checkbox. A check stays while the file is in the worktree's list (a refresh keeps it), and goes away when the file leaves the list, for example after a commit.
- **Message box.** A small multi-line text box at the bottom of the list, with the placeholder "Commit message". One message per worktree, kept in memory only (not on disk). It is cleared after a successful commit and kept after a failed one.
- **Stage** (button under the box): `git add --all -- <checked files>`. Each checked file goes in as it is on disk; new and deleted files too. Enabled when at least one file is checked.
- **Commit** (button under the box): stages the checked files the same way, then `git commit --only -m <message> -- <checked files>`. The commit has exactly the checked files, as they are on disk. Other staged files stay staged and are not committed. For a staged rename, both paths go in. Enabled when at least one file is checked and the message is not blank (only spaces counts as blank).
- **While Git runs**, both buttons are disabled and show "Staging…" or "Committing…". Then the list refreshes.
- **Result.** A failure shows Git's own message under the buttons (for example a hook that rejects the commit, or Git has no user name). A success shows "Committed N files (abc1234)." there.
- Git runs with RAD's usual settings: no prompts (`GIT_TERMINAL_PROMPT=0`, no input), literal paths. The owner's Git config applies: user name, hooks, signing.

## Goals

- Commit reviewed files from Review in a few clicks.
- What is checked is what is staged or committed, nothing else.

## Non-goals

Unstage, discard, staging part of a file, amend, push, commits in Branch commits mode, solving conflicts.

## Anti-goals

- A commit with files the owner did not check.
- A commit with a blank message.
- Losing the message when a commit fails.
- Git waiting for input (an editor or a password prompt).

## Constraints

- Git through the runner in `src/review/git.rs`. Writes use the real index, not the private copy that Review uses for reads.
- GPUI Kit only (its checkbox and input); no new dependencies.
- Docs: the development plan's rule "Browse and Review features are read-only" and its non-goal "Git writes such as stage … commit" change to "Review can stage and commit the files the owner checks".

## Approaches

1. **One checkbox per file; Stage and Commit take the whole file as it is on disk (chosen).** The owner never stages part of a file, so one state per file is enough.
2. **Follow Git's staging:** staged rows always go into the commit, and checkboxes only add files. Rejected: more rules than the owner needs.

## Calls made while writing (the owner can change them)

- Nothing is checked at first.
- A category row checks or unchecks all its files.
- Conflicted files have no checkbox (staging one marks the conflict as solved, even with conflict markers in the file).
- Commit includes only the checked files; other staged files stay staged.
- One message per worktree, in memory only.

## Left to the builder

- Module layout (for example `src/review/commit.rs` with `stage` and `commit`), the type that holds the checks, and the exact look.
- Tests: Git tests on fixture repos (new, changed, deleted and renamed files; unchecked files untouched; a blank message refused before Git runs; a hook failure reported); tests for the checks (one state for a file listed twice, the category checkbox, dropping files that left the list); manual checks for the UI.
