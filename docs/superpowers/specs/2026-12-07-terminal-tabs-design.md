# Terminal tabs and the New Session page (design)

Approved by the owner on 2026-12-07. A project: this is the full design.

## Intent

- The Terminal view has a bar on the left. The bar has the start buttons (Terminal, the agents, the `shell_commands`), the Claude and Codex folders of past sessions, and the list of running sessions of all open projects. The owner wants the terminal to have that width, and wants sessions to work like Browse's editor tabs.
- The start buttons move to a **New Session** page. RAD shows that page when a project has no session, and a new session always starts from that page.

## Behavior (the owner's)

- The bar on the left goes away.
- Each session has a tab, as each file has a tab in Browse.
- The New Session page lists the buttons that the bar has today.
- The page shows when no session is active.
- A new session always opens the New Session page first; a click on the page starts the real terminal session.
- The tabs are per project, as in Browse: the tab row shows only the selected project's sessions.

## Calls I made (the owner did not object to them in the conversation)

- **The page is a tab.** ⌘T, and a + button after the last tab, open the selected project's New Session tab (or select it when it is open) and show the Terminal view. A click on a start button or on a past session starts the session in the selected project. The New Session tab closes, and the session's new tab is selected in its place, at the end of the row. A project has at most one New Session tab.
- **Claude and Codex folders** move onto the page, under their buttons, and work as today: the arrow, the 7 newest sessions, "…more", "Reading…", "No sessions in this folder", a click resumes.
- **Keys.** ⌥1–⌥9 select the first nine tabs of the row. ⇧⌘[ and ⇧⌘] select the tab before and after the selected one, and go round at the ends. ⌘W closes the selected tab. The New Session tab counts as a tab for all three.
- **Rename.** A double-click on a session's tab, or Rename in its right-click menu, opens the Rename Session dialog (as a double-click on a list row does today). The Rename button in the bottom bar stays.
- **Close.** × on a session's tab, ⌘W and the bottom bar's Terminate or Close do what Terminate and Close do today: an ended session closes at once; for a running one, RAD asks first ("Terminate “<name>”?").
- **Start at once.** New Shell in a project's menu in the Projects bar and Browse's justfile ▶ start their session at once, without the page, as today. A New Session tab that is open stays open.

## Calls I made (new in this document)

- **The tab row.** It is under the Terminal view's top edge, over the whole width. It looks like Browse's tab row: the same background, borders, active tab color, muted text for the other tabs, a horizontal scroll when the tabs do not fit, and the same × button.
- **A session's tab** shows the command's icon, the name with its number as the list shows it today ("Claude #2"), the state dot (green while it runs, red when it ended), and ×. No tooltip.
- **The New Session tab** shows a + icon and "New Session", and × to close it. Its place is always the end of the row.
- **A project without a session** shows its New Session tab alone, without ×. ⌘W there does nothing. This lone tab only stands for "no session": ⌘T and + select it, and when a session starts at once (New Shell, justfile ▶), it goes away and the row has only the session's tab. "Stays open" above is for a New Session tab next to sessions.
- **The + button** is after the last tab. Its tooltip is "New Session (⌘T)". When the New Session tab is open, + selects it.
- **Per project.** Each project keeps its selected tab while RAD runs. Selecting another project in the Projects bar shows that project's row and its selected tab. The other projects' sessions keep running; the Projects bar counts them, as today.
- **After a tab closes**, the tab now at its place is selected, or the one before when it was the last, as in Browse. When no session is left, the New Session page shows.
- **Start Again** keeps the tab at its place. (Today the restarted session goes to the end of the list.) It gets a new number, as today.
- **A failed start** (for example, the project folder is missing) shows the red message as today, and the New Session tab stays.
- **The menu.** Terminal → New Session (⌘T) takes the place of New Shell in Selected Project. Previous Session, Next Session and Agent Settings… stay. In Review, ⌘T still opens and closes the Tree.
- **What stays.** The line above the terminal (project, name, folder, Running or Exited), the bottom bar, the red message (now under the tab row), the text "No open project. Open one in the Projects bar." when no project is open (then without the tab row), and the Projects bar's count of running sessions.
- **What goes.** The left bar with the "Sessions" caption, "No sessions yet" and the session rows; the drag to resize it; its width in `projects.json` (`terminal_list_width`; an old file that has it still loads); the empty page with "No terminal session selected" and "Start a Shell in the Selected Project".

## The New Session page

A column about 420 px wide, centered left to right, near the top. It scrolls when an open folder makes it taller than the view. The background is the view's background. The page has no title line: on 2026-12-06 the owner removed the "New in <project>" line above the start buttons (manual check #173), so the buttons start at the top.

```
 [▣ fish #1 ●  ×][✳ Claude #2 ●  ×][+ New Session  ×]  +
 ───────────────────────────────────────────────────────────

                    [ ▣  Terminal                    ]
                 ▸  [ ✳  Claude                      ]
                 ▾  [ ◎  Codex                       ]
                        Fix the tab bar           2 h
                        Picture zoom in Review    1 d
                        …more
                    [ ◇  OpenCode                    ]
                    [ △  Antigravity                 ]
                    [ ▣  npm run dev                 ]
```

The rows are today's rows: the same buttons with icon and name, the command as the tooltip, the arrow slot before each button, and the same past-session rows.

## Approaches

1. **Change the Terminal panel in place** (chosen). The window keeps its one list of sessions; the selected tab is kept per project. The panel draws a tab row in Browse's style, and today's start rows and folders move onto the New Session page. Only the Terminal panel, its keys, its menu and the docs change.
2. **Share Browse's tab row.** One piece of code would draw both rows. But Browse's tabs also have preview, edit mode, unsaved changes and missing files, which sessions do not have, and Browse would change for no gain.
3. **gpui-component's `TabBar`.** RAD does not use it; the Terminal's tabs would look different from Browse's.

## Non-goals

- No drag to reorder tabs.
- No row with the sessions of all projects.
- Sessions still end when RAD quits; tabs are not saved.
- No change to Browse's tabs.
- No name from the shell's title (OSC); the name stays as today.
- No keyboard moves inside the New Session page (arrows, Tab).

## Left to the builder

- How the selected tab per project is kept, and the names.
- Sizes and spacing of the page, within the sketch.
- How the old manual checks that describe the list are marked as replaced.

## What the tests pin

- A project's row: its sessions in start order, then the New Session tab when it is open; another project's sessions never show.
- A project without a session: the row is the New Session tab alone, and it cannot close. A session that starts at once there leaves only the session's tab; next to sessions, an open New Session tab stays.
- ⌥1–⌥9 and ⇧⌘[ ⇧⌘] over the row, with the New Session tab, going round at the ends.
- The selection after a tab closes: the next tab, or the one before for the last tab; the New Session page when no session is left.
- Opening the New Session tab twice gives one tab. A start closes it and selects the new session; a failed start keeps it.
- Start Again keeps the tab's place: a manual check, because the list holds live terminals, which the tests do not start.
- The Terminal menu has New Session; ⌘T reaches New Session in Browse and the Terminal view, and the Tree in Review.
- `projects.json` without `terminal_list_width` loads, and one with it loads too.
- The look and the clicks get manual checks.
