# Start buttons in the Terminal top row: design

Date: 2026-12-09. Approved by the owner ("Approve").

## Intent

The owner wants to start a shell or an agent with one click from the Terminal view, without the New Session tab (⌘T). The left end of the Terminal top row is empty since Rename moved to the right end (a23ad8c).

## Goals

- At the left end of the Terminal top row: a Terminal button, then one button for each agent that Agent Settings has on, in the order of the New Session page (Claude, Codex, OpenCode, Antigravity).
- Each button has the icon and the name of its row on the New Session page. The tooltip is the command, as on the page; Terminal has no tooltip.
- A click starts that session in the shown project in a new tab. The tab shows and its terminal gets the focus. The click runs the code of the page's buttons (`start_in`).
- When the New Session tab shows, a click closes it, as a click on the page does. When a session tab shows, an open New Session tab stays open.
- An agent that is off in Agent Settings has no button. The row changes at once.

## Non-goals

- No buttons for the `shell_commands` of `config.json`, and no resume of past sessions. These stay on the New Session page.
- No new shortcuts.
- No change to the site now: it shows the released RAD.

## Constraints

- The buttons are `ui::line_button`s, as the other buttons of the top row.
- With four agents on, the row needs about 700 pt. In RAD's smallest window (720 pt) with the Projects bar open, the view is about 530 pt wide, and the buttons at the right end are cut off. The owner accepted this.

## Approaches

1. Icon and name on each button (chosen): the same as the top rows of Browse and Review and the New Session page. Cut off in very narrow windows.
2. Icons only, with the name in the tooltip: always fits, but is harder to read.

## Left to the builder

- One list of the agents that are on, with the commands that start them, for the page and the top row.
- How the icon and the name go in a line button, so that the button looks like Rename.
