# Commit details in Review (design, 2026-12-01)

## Intent

A click on a commit in the Tree shows its files in Review's list, with one title row (branch icon, short id, subject). The owner wants to see the commit better, as in a screenshot of another Git tool: who made it and when, its ref names, its full id and its whole message.

## Goals

- When a commit is shown, a details block is at the top of Review's left panel, above the list of its files. It replaces the title row.
- Fields, each a grey right-aligned label and a value: Author (`Name <email>`), Author Date, Committer, Committer Date, Refs, Commit Hash. A value that is too long ends in "…".
- Dates in local time, in the screenshot's long form: `30 November 2026 at 10:45:48 CET`.
- Refs: the Tree's badges and colors (HEAD red, branches green, tags grey), all of the commit's names, wrapping to more lines when needed. The line is left out when the commit has none. As in the Tree: HEAD, local branches and tags, no remote-tracking names.
- Then a line, and the whole message (subject, blank line, body), wrapped.
- The block grows up to half of the panel; longer content scrolls inside the block, so the files stay visible.

## Non-goals

- Avatars, the parent hash, the tree hash (the owner said so).
- Copying from the block (the Tree's right-click has Copy Commit Id).

## Approach

The list draws rows of one height (`uniform_list`), so the block is a separate element above the list in the left panel. One `git show -s` call reads the details, in the same background task that reads the commit's files. Git formats the dates (`--date=format-local:…`), so RAD needs no date library.

## Tests

- History: the details of a commit made with a known author, committer, dates, message, branch, tag and remote-tracking ref: names with e-mails, the whole message, the ref names without the remote one, dates in the long form with no leading space.
- The block's look: manual check.
