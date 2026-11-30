# Review Tree (design)

Date: 2026-11-30. Full design; approved by the owner on 2026-11-30.

## Intent

The owner wants to see the Git history in Review, to do three things: pick a point in history to compare against, see what one commit changed, and see where branches split and joined. A **Tree** toggle in Review's top row opens a panel with the commit graph.

## What gets built

- **Toggle.** A "Tree" button in Review's top row, on the right, before Refresh (filled while the tree is open). Open or closed is saved in `projects.json` (`ui.review_tree`), like the Browse outline.
- **Panel.** A third panel on the right of the diff, with a kept width like the outline (`ui.review_tree_width`, default 360 px, from 220 to 700 px) and the side-panel background. It shows the history of the worktree that Review shows (the selected project's worktree).
- **Content.** Git's text graph: `git log --graph --date-order` of `HEAD` and the local branches, newest first, at most 500 commits; when there are more, a last line says "Showing the newest 500 commits." Each line starts with Git's graph characters (`* | / \ _ -`) in the code font. A commit line then has the short id (7 characters), its ref names (`HEAD -> feature`, other local branches, tags), the subject, and the author and relative date in muted text. A line with only graph characters shows only those.
- **Marks.** The commit that Branch commits compares against (the merge base of the base and HEAD) has a "base" mark. The commit that is shown in the list (see Click) is highlighted.
- **Click a commit.** The left list shows that commit: a header row with the short id and the subject, then its changed files against its first parent (a root commit: against the empty tree), with the usual change letters and icons. There are no checkboxes and no commit box. Clicking a file shows its change in that commit in the diff panel; Open in Browse opens the file as it is in that commit, read-only. The Uncommitted and Branch commits buttons go back to their lists; no mode button is filled while a commit is shown.
- **Right-click a commit** (a macOS menu, like the session menu):
  - **Use as Base** saves the commit's full id as the worktree's base (the setting that Change base… edits) and switches to Branch commits. Branch commits then compares the merge base of that commit and HEAD with HEAD; for a commit in HEAD's history that is the commit itself.
  - **Copy Commit Id** copies the full id.
- **Updates.** The tree loads in the background when it opens, when the selected project changes, on Refresh, and after Git changes (a commit, a checkout, a fetch) in the same way the lists refresh. The first load shows "Loading…"; a reload keeps the old tree on screen until the new one is ready.
- **Notes instead of a tree.** "The selected project is not in a Git worktree." for a folder without Git; "No commits yet." before the first commit; Git's error text when `git log` fails.

## Non-goals

Remote branches (`--all`); search or filter; a commit details panel (full message, parents, author email); anything that writes to Git (checkout, cherry-pick, reset, revert); more than 500 commits; colored lanes drawn by RAD.

## Anti-goals

- RAD writes to Git or to the worktree.
- A large history blocks the window.
- The saved base changes without the owner asking for it. Only Change base… and Use as Base change it; selecting a commit, switching modes or a reload never does.

## Constraints

- Git is read through the `git` executable with the login shell's `PATH`, as Review does today.
- The graph is Git's own text graph (the owner's choice).
- The tree uses the code font, so the graph lines stay aligned.

## Approaches

1. **Git's text graph (chosen by the owner).** `git log --graph` computes the layout; RAD shows the lines as text in the code font. Quick to build; looks like the terminal.
2. **RAD's own lines.** RAD computes lanes from the parent ids and draws colored lines and dots, like IntelliJ's Git log. Nicer to look at, several times the work. Not now.

Placement: the tree could also replace the left list while it is open. A third panel on the right keeps the commit's files and its diff in view next to the tree, as the outline does in Browse (my call).

## Calls made while writing (the owner can change them)

- The panel is on the right of the diff; the toggle sits next to Refresh; its state and width are saved.
- HEAD and the local branches only; 500 commits at most.
- A click shows the commit's files in the left list; the mode buttons go back.
- Use as Base also switches to Branch commits. It asks no question first: the menu choice is the request, like the OK of Change base…; Change base… brings a typed base back.
- The tree finds the base mark itself (the merge base of the saved base, or main, then master, and HEAD), so the mark shows in every mode.
- Selecting a project in another worktree ends a shown commit and goes back to the mode's list; a project in the same worktree keeps it (found in the final review).
- A merge commit's files are shown against its first parent.
- The tree marks the base; HEAD shows through its ref name.

## Left to the builder

The `git log` format and how to split graph text from commit fields; the data types; how Review holds the commit list next to the mode lists; how the reload is triggered; row height; how ref names look; keyboard use in the tree (not needed).
