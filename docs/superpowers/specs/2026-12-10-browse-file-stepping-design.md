# Stepping through files in Browse with ⌃⌘↑ and ⌃⌘↓ — design

Date: 2026-12-10. Approved by the owner.

## Intent

The owner wants to move through the files of a project in Browse with the up and down arrow keys and a modifier, without the mouse. Today the arrow keys move the cursor in the editor. A file opens with a click in the file tree, with Go to File… (⌘K) or with a link.

## Behavior

- ⌃⌘↓ shows the next file and ⌃⌘↑ shows the previous file. Navigate → Next File and Previous File do the same, and the menu shows these keys.
- The order is the order of the rows of the file tree as it shows now, from top to bottom. Folders, the files in closed folders, and placeholder rows such as "Loading…" are skipped. A step does not open or close folders.
- The file opens as a single click on its row opens it: in the preview tab, so stepping adds no tabs. A file that has a kept tab shows that tab. A tab in edit mode is never the preview tab, so a step does not replace it.
- The tree selects the file and scrolls to it. The left side keeps what it shows: a step does not close Find in Project.
- A step starts at the file of the active tab. When the active tab shows no file of the tree's rows (its folder is closed, the file is outside the project, or no tab is open), ⌃⌘↓ shows the first file and ⌃⌘↑ shows the last file.
- At the last file ⌃⌘↓ does nothing. At the first file ⌃⌘↑ does nothing. A step does not go around from the last file to the first.
- The keys work everywhere in Browse: in the editor, in a search field and on the file tree. They do nothing in Review and in Terminal.

## Approaches

1. **⌃⌘↑ and ⌃⌘↓** (chosen by the owner). RAD and the editor of the UI kit do not use them. The editor uses ⌘↑ and ⌘↓ (start and end of the text) and ⌥⌘↑ and ⌥⌘↓ (add a cursor). macOS uses ⌃↑ and ⌃↓ for Mission Control.
2. **⌥↑ and ⌥↓.** They are easier to press. But code editors use them to move a line up or down, so they could clash with Edit mode later.

## Left to the builder

- A small function picks the next or the previous file from the tree's rows, and unit tests check it.
- Two actions with the keys in Browse, two items in the Navigate menu, and tests of the keys and the menu.
- Docs: the Browse keys in `docs/setup.md`, a manual check, and a section in `docs/progress.md`.
