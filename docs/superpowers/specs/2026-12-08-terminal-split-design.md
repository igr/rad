# Split terminals (design)

Approved by the owner on 2026-12-08 ("Yes, build it", to the picks below). A small change: this is the short design.

## Intent

- The owner asked for split terminals, as in iTerm, "but only in half, vertical or horizontal". One tab of the Terminal view can show two sessions: side by side, or one above the other. There is no split in a half.

## Behavior (agreed in the conversation)

- **Split.** Terminal → Split Right (⌘D) puts a second half on the right of the shown session. Terminal → Split Down (⇧⌘D) puts it under the session. The new half starts a shell in the project folder, as iTerm does, and gets the focus.
- **Halves.** Each half is half of the tab: there is no divider to drag.
- **One tab.** The tab holds both halves. It shows the icon, name, number and dot of the half that has the focus.
- **The focused half.** ⌘[ and ⌘] move the focus to the other half. A click in a half also gives it the focus.
- **Commands.** Each half keeps its line above the terminal (icon, name, folder) and its bar under it (Rename, Start Again, Terminate or Close). ⌘W and Terminate act on the focused half. When a half closes, the other half fills the tab, in the tab's place in the row.

## Approaches

1. **What starts in the new half.** (a) A shell in the project folder, as iTerm does. (b) The New Session page, to pick Terminal, Claude or Codex. The owner took (a): one key gives a working shell. (b) would need the page to fit in a half.
2. **Tabs.** (a) One tab holds both halves, as in iTerm. (b) Each half keeps its own tab, and the view shows two tabs. The owner took (a): the row stays short, and a click on a tab never has to choose a half.

## Constraints

- gpui-fast keeps a list of native views and places each one by its own bounds, so two Ghostty terminals can show at the same time. RAD has not done this before: the first manual check looks at it.
- ⌘D, ⇧⌘D, ⌘[ and ⌘] are free in RAD's Terminal view. iTerm and Ghostty use the same keys for splits. ⌥⌘ and the arrows, and ⌥ and a digit, stay with the terminal program.

## Calls I made

- **Names.** The menu items are Split Right, Split Down and Switch Half. ⌘[ and ⌘] both do Switch Half.
- **No second split.** ⌘D and ⇧⌘D do nothing on a tab that is already split, and on the New Session tab.
- **× closes the tab.** The × on a split tab closes both halves. When a half runs, RAD asks first, once, and names the running halves.
- **Start Again** keeps the half in its place and gives it the focus.
- **The focused half shows.** In a split tab, the name on the other half's line is muted. Ghostty also draws the other half's cursor as an outline.
- **Order.** The second half stays right after the first in the panel's list of sessions. So when the first half closes, the second takes its place in the row.
- **Focus.** The terminal tells the panel when it gets the focus, so the panel knows the focused half also after a click.

## Not in scope

- A split in a half, more than two halves, a divider to drag, moving a session into or out of a split, a split of the New Session page.
- Splits do not outlive RAD; sessions do not either.
