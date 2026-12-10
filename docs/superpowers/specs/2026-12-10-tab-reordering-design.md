# Reordering tabs in Browse and Terminal — design

Date: 2026-12-10. A small change: this is the short design. Approved by the owner on 2026-12-10.

## Intent

The owner wants to put the tabs in a logical order: the file tabs of Browse and the session tabs of the Terminal view. In the owner's words: "I just want to logically reorder files and terminals. That is literally all." Today a new tab goes to the end of the bar, and no tab can move.

## Behavior

The owner asked for drag and drop and for keys, as in VS Code or Zed. The owner picked the drop mark (Approaches, below) and approved the other points as I proposed them.

With the mouse:

- Drag a tab and drop it on another tab of the same bar. The dragged tab takes the place of that tab: a tab that moves right lands after it, and a tab that moves left lands before it. The Projects bar and Zed use this rule.
- While you drag, the tab under the mouse gets a background and a 2 px line on the side where the dragged tab will land.
- A drop on the empty part of the bar, after the last tab, moves the tab to the end.
- A drop on the dragged tab itself, or outside the bar, changes nothing.
- After a drop, the dragged tab is the shown tab.
- A drag starts only after the mouse moves 2 px, so a click and a double click on a tab work as before.
- The bar does not scroll by itself during a drag. For a far move, use the keys.

With the keys:

- ⌥⇧⌘[ and ⌥⇧⌘] move the shown tab one place to the left or to the right. In Browse they are Navigate → Move Tab Left and Move Tab Right. In the Terminal view they are Terminal → Move Session Left and Move Session Right. The menus show the keys.
- At the first tab, a move to the left does nothing. At the last tab, a move to the right does nothing. A move does not go round to the other end.
- In the Terminal view, the keys work also while a terminal has the focus. They do not go to the terminal program.
- After a move, the bar scrolls if the moved tab is out of view.
- RAD and the editor of the UI kit do not use these keys now.

In Browse:

- A moved preview tab (its name in italic) becomes a kept tab. VS Code and Zed do the same. If it stayed the preview tab, the next click in the tree would put another file in it, and the order would be lost.
- `projects.json` saves the new order, so it stays after a restart.

In the Terminal view:

- A split tab moves as one tab, with both halves.
- The New Session tab stays last. It does not move, and a drag does not start on it. A drop on it moves the session to the end, before it.
- Sessions end when RAD quits, so their order lasts only while RAD runs.

## Approaches

For the mark that shows where a dragged tab will land:

1. **As in Zed** (chosen by the owner): the tab under the mouse gets a background and a 2 px line on the side where the dragged tab will land. The side comes from the places of the two tabs. GPUI gives the dragged value to the `drag_over` style, so RAD does not follow the mouse.
2. **As in VS Code**: a line on the left or the right half of the tab under the mouse, where the mouse is. RAD must follow the mouse over each tab, keep the line in its state, and remove it when a drag ends somewhere else. More code and more ways to break, for the same places to drop.

Keys only, without a drag, was not an option: the owner asked for the mouse too.

## Non-goals

- Moving a tab to another project, view or window.
- Pinned tabs or groups of tabs.
- A bar that scrolls during a drag.
- Keeping the order of terminal sessions after a restart.

## Left to the builder

- Names in code, and the drag preview: a small box with the tab's name, as the Projects bar shows for a project.
- The colors of the mark: the theme's drop target background and drag border, which the UI kit uses for its own tabs.
- Tests: a pure function that moves a tab and keeps the active tab on the same tab, with unit tests (the active tab follows, a move out of range does nothing, the preview rule). For the Terminal view, a pure function that gives the new order of the sessions and keeps a second half right after its first, with unit tests. Tests of the keys and the menus, as for the other shortcuts.
- Docs: the keys and the drag in `docs/setup.md` and the README, manual check #245 (status Not run), and a section in `docs/progress.md`.
