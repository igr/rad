# Branch picker for the Tree

> **Changed after review (2026-12-04):** the owner did not like the popup. A Branches button in Review's top row, just before Tree, shows the same rows as a list in place of the graph, with a search field. Tree and Branches each open the right panel on their own view, switch to it, or close the panel when it shows already. A pick or Esc goes back to the graph. The line above the panel names what the Tree shows. The rest of this design stands.

## Why

The owner wants to see the history of any branch, local or origin's, without a checkout. Today the Tree shows HEAD and all local branches. Commits that only origin has never show. The Origin panel lists origin's branches, but it shows no history. With a picker in the Tree, the Origin panel has no job left, so it goes.

## What

- **The line.** The Tree panel gets a line at its top, above the graph. The line does not scroll with the graph. It shows the name of what the Tree shows, with a chevron. A click opens the picker.
- **The picker** is a popup under the line: the kit's searchable `Select`, with a search field and groups. Its rows:
  1. **HEAD and local branches** (first row, the default): the Tree as today, `git log --graph HEAD --branches`.
  2. **Local**: `refs/heads/*`, newest first.
  3. **Origin**: `refs/remotes/origin/*` without `origin/HEAD`, newest first.

  A branch row shows the name, the age of the last commit and its subject, as the Origin panel does now. The checked-out branch has the branch badge's colors. The search matches the name. The line shows `main` for a local branch and `origin/main` for origin's.
- **A picked branch shows alone** (the owner's choice): `git log --graph <full ref name>`. The rest of the Tree stays as it is: at most 500 commits, the badges (HEAD, local branches, origin's branches, tags), a click shows a commit's files, the right-click menu, and the base mark when its commit is in the graph.
- **The pick** stays per worktree while RAD runs. A restart goes back to the first row. So does a picked branch that a fetch removed.
- **Fetching** moves from the Origin panel to the Tree, at the same moments: `git fetch --prune origin` runs in the background when the Tree opens, when another project is selected while the Tree is open, and on Refresh (the button and ⌘R). The kit's popup sends no event when it opens, so the fetch cannot wait for that. The line shows "Fetching…" while a fetch runs, and the reason when it fails. A change in the Git folder reads the branch lists again without a fetch.
- **Checkout** stays in the Tree: the right-click menu and the Checkout buttons in the commit details, on a commit that has the branch's name. The picker has no Checkout.
- **Removed:** the Origin button, View → Toggle Origin (`ToggleOrigin`), the Origin panel and its saved state (`review_origin`). A saved state that still has `review_origin` loads without an error.
- A project without a remote named `origin` has no Origin group, and no fetch runs.

## Approaches considered

1. **A popup on a line above the Tree** (chosen): one panel. Search and arrow keys come from the kit. The cost: Checkout is one step further (pick the branch, then right-click its newest commit).
2. **Rename Origin to "Branches" and pick there:** the least new code. But the owner switches between two tabs: picks in one, looks in the other.
3. **The list folds out in the Tree panel:** keeps the Origin rows as they are, but the search and the keys need RAD's own code.

For a picked branch, two ways: only that branch (the owner's choice), or that branch with the checked-out branch, so the graph shows where they split (not chosen).

## Calls made for the owner

The first row and its label, the row layout, the pick kept only while RAD runs, fetching when the Tree opens, no Checkout in the picker.

## Not in scope

Tags in the picker, other remotes, more than one picked branch, a keyboard shortcut for the picker.

## Left to the builder

How the `Select` looks as a line (`appearance(false)`, a branch icon), keeping the pick when a fetch changes the list, and the docs: the Tree and Origin paragraphs in `docs/setup.md`, manual checks 124 and 141, and `docs/progress.md`.
