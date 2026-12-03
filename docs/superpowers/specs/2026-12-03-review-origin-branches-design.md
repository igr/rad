# Origin view in Review

## Why

The owner wants to check out a branch from origin without the Terminal. To pick one, they first need to see origin's branches. A list is enough; the Tree already shows history.

## What

- Review's top row has an **Origin** button before **Tree**. Tree and Origin show in the same panel on the right, so only one is on: opening one closes the other; a click on the one that is on closes the panel. Both states are saved (`review_tree`, `review_origin`).
- The panel lists the branches of the remote `origin` (`refs/remotes/origin/*`, not `origin/HEAD`), newest first by the date of the last commit (name order until the owner changed it on 2026-12-03). Each row has the name, the last commit's subject and its age. The row of the checked-out branch is marked.
- **Fetching (the owner's choice):** when the panel opens, when another project is selected while it is open, and on Refresh (Review's button and ⌘R), RAD runs `git fetch --prune origin` in the background. The list from the last fetch shows at once and is read again when the fetch ends. A failed fetch keeps the list and shows why at the top of the panel. A change in the Git folder (a fetch, a pull, a checkout) reads the list again without a fetch.
- **Checkout** (right-click a row): runs like Pull and Push (one remote action at a time; a note on success, a popup on failure; then Review reads Git again).
  - No local branch of that name: `git switch --track origin/<name>` creates it, tracking `origin/<name>`.
  - A local branch of that name: `git switch <name>`.
  - Uncommitted changes to tracked files or a rebase in progress: refused, as Pull refuses them.
  - Anything else Git refuses (the branch is checked out in another worktree, untracked files in the way) shows Git's message in the popup.
- A project without a remote named `origin` shows that in the panel.

## Approaches considered

1. Fetch when the panel opens and on Refresh (chosen): the list is current, and the same fetch gives Checkout what it needs.
2. Fetch only on a Fetch button: instant and offline, but new branches stay hidden until the button is pressed.
3. `git ls-remote` without a fetch: no local ref changes, but names only, and Checkout needs a second network call.

## Left to the builder

The icon (a cloud), the row layout, no keyboard shortcut for Origin.
