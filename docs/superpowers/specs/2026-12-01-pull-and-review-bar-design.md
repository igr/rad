# Pull and Review's bottom bar (design, 2026-12-01)

## Intent

Bring the remote's new commits into the checked-out branch from RAD, without a terminal, and put the remote actions in one place: a bottom bar in Review.

## Goals

- Review has a bottom bar, one row, like the top row and as high as the Projects bar's bottom row: **Pull** on the left; **Force Push** and **Push** (moved from under the Tree) on the right. It shows in every mode, with or without the Tree, for the selected project's worktree. It never wraps to a second line.
- **Pull** runs `git pull --rebase` on the checked-out branch from its upstream.
  - Success: a short note ("Pulled 3 commits into main from origin/main", or "main is up to date with origin/main"), then Review reads Git again.
  - A conflict: RAD runs `git rebase --abort`, so the branch and the files are as before, and a popup names the conflicting files.
  - Uncommitted changes (staged or not): Pull stops before it starts, with a popup ("commit or stash them first"); no autostash.
  - No upstream, a detached HEAD, a network or login error: a popup with the reason; nothing changes.
- Push and Force Push keep their behavior; their result becomes a note (success) or a popup (error), like Pull's. The note and the popup name the worktree's folder, because another project may be selected when the action ends; a long error scrolls in the popup.
- One action at a time: the clicked button reads "Pulling…", "Pushing…" or "Force Pushing…", and all three are off meanwhile.

## Non-goals

- Fetch without merge, merge instead of rebase, choosing a remote or a branch, resolving conflicts in RAD.

## Design

- `review::push::pull(worktree) -> Result<String>` next to `push`: refuses a rebase already in progress (so it never aborts one it did not start), a detached HEAD, a branch without upstream and uncommitted tracked changes; runs `git pull --quiet --rebase --no-autostash`; on failure with a rebase in progress (`git rev-parse --git-path rebase-merge` or `rebase-apply` exists) lists the unmerged files, aborts the rebase and returns an error naming them; counts the pulled commits as `old HEAD..@{u}`.
- The view: `render_bottom_bar` below the panels; the Tree loses its push bar and result text; the one running action is an enum (Pull, Push, Force Push); notes and popups come from the finished task (`spawn_in` with the window).

## Tests

`push.rs`: new commits arrive; local commits are rebased onto them; a conflict is aborted (same HEAD, no rebase in progress, clean status) and the error names the file; uncommitted changes stop Pull and stay; no upstream and a detached HEAD are refused; nothing new says up to date. The bar's look: manual check.
