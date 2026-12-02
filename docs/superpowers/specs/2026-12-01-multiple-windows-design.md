# Multiple windows (design, 2026-12-01)

## Intent

The owner wants to work on different projects in different RAD windows at the same time, as in IntelliJ, where each project has its own window. Today RAD has one window. That window owns the `Session` (the `projects.json` data, the file watcher, the login environment) and, through Browse, the language servers.

## Goals

- RAD shows several windows. Each window has its own open projects.
- A window works on its own: its view, selection, layout and terminal sessions do not change when you work in another window.
- The project list, the groups, the settings and the language servers are shared and are the same in every window.
- Closing one window leaves the others running.
- The next start opens again every window that was open at quit.

## Non-goals

- The same project open in two windows at once.
- Moving an open project, with its running terminal sessions, to another window. Close it, then open it in the other window.
- macOS window tabs, a welcome window, a theme per window.
- Coming back in full screen or minimized.

## Anti-goals (a failure even if the rest works)

- A change of open projects, selection, view or layout in one window shows in another window.
- Two windows overwrite each other's changes in `projects.json`.
- Two language servers run for the same backend and build root.
- Closing one window stops the terminal sessions of another window.

## Approaches

1. **One shared part for the app, plus a `Session` per window (chosen).** A new app-wide `Projects` entity holds the project list, the groups, the saved per-project UI state, Git discovery, the file watcher, the login environment, saving, and the state of every window. One `LanguageManager` serves the whole app. Each window's `Session` reads and changes only its own window's state, and it forwards the events of its window to Browse, Review and Terminal. Most view code stays as it is.
2. **One app-wide `Session` that every view calls with its window id**, and checks the id on every event. Fewer new types, but every call site and event handler changes, and one missed check shows one window's change in another.
3. **One RAD process per window** (`open -n`). Almost no code, but the processes overwrite each other's `projects.json`, run every language server twice and show several Dock icons, and ⌘N cannot open a window in another process.

The owner decided what a window is (below) and left the how to the builder. Approach 1 is the builder's pick.

## Design

The owner decided: different projects in each window, as in IntelliJ. The owner approved the model in this section, from "What a window owns" to "Window menu and Dock menu". Items marked "builder's call" were added later.

### What a window owns, what windows share

| Each window has its own | All windows share |
| --- | --- |
| Open projects (the top of the Projects bar and the title bar's Project menu) | The project list and the groups (add, remove, rename, move, fold) |
| Selected project (shown in the window title, as today) | Each project's saved tabs, cursor and scroll positions, and expanded folders |
| View: Browse, Review or Terminal | Review's base branch for each worktree |
| Terminal sessions | The `config.json` settings: theme, code font, Compact Folders, Claude and Codex, shell commands, commit message, language servers |
| Layout: the Projects bar (shown, width), the Browse and Review panel widths, Review's split, mode and Tree | The language servers: one per backend and build root, for the whole app |
| Size and place on the screen | Git discovery, file watching and the login environment |

A change of a shared item shows in every window at once. A change of a window's own item never changes another window.

Two windows can show the same Git worktree in Review (two projects in one repository, for example a repository and one of its folders). Review's checked files, typed commit messages and running Stage, Commit, Generate, Pull and Push then stay per window, as today; only the base branch is shared. (Builder's call.)

### One project, one window

A project is open in at most one window at a time.

- In the full list of the Projects bar, a project that is open in this window has the dot, as today. A project that is open in another window has a ring: a circle of the same color, not filled.
- A click on a ring row brings the other window to the front and selects the project there.
- A project's right-click menu starts with "Open" and "Open in New Window" while the project is closed, "Close" while it is open in this window, and "Show Window" while it is open in another window. (Builder's call.)
- Open Group opens, in this window, the group's projects that are not open in any window. The group's projects that are open in other windows stay there. Close Group closes only the group's projects that are open in this window. (Builder's call.)
- Add Project Folder…: a chosen folder that is already open in another window stays there. When no other chosen folder opened, that window comes to the front. (Builder's call.)
- Remove… also works on a project that is open in another window. The question counts the running terminal sessions in that window, and those sessions stop in that window.

```
PROJECTS
 rad
 ──────────
 Work
   rad      ●   open in this window
   api      ○   open in another window
   site
```

### New window

- File → New Window (⌘N), and New Window in the Dock icon's menu, open an empty window: no open projects, the Browse view, the Projects bar shown. The panel widths and Review's split, mode and Tree come from the window in front; with no window in front, the defaults. (Builder's call.)
- "Open in New Window" (project menu, while the project is closed) opens a new window with that project open and selected.
- A group's menu gets "Open Group in New Window" while at least one of its projects is closed. It opens those projects in a new window. (Builder's call.)
- A new window has the size of the window in front. It opens 28 px lower and 28 px to the right of that window, on the same display. When that place does not fit in the display's visible area, the window opens in the middle of that display. With no RAD window in front, it opens 1280 × 820 in the middle of the main display. (Builder's call: the 28 px.)

### Closing a window

- The red button, or File → Close Window (⇧⌘W). ⌘W still closes the editor tab or the terminal session, never the window.
- When the window has running terminal sessions, RAD asks first, as today ("Close the RAD window? 2 terminal sessions are still running. Their processes will be stopped.").
- Then Browse saves the tabs of the window's projects, and the window's terminal sessions stop.
- When other RAD windows stay open: the window's projects close (they stay in the list), RAD forgets the window, and the language servers that no open project of another window uses stop.
- When it is the last RAD window: RAD remembers the window with its size and place and quits, as today. The next start opens it again.

### Quit

- ⌘Q and RAD → Quit RAD count the running terminal sessions of all windows. With none, RAD quits. Otherwise RAD asks once, in the window in front: "Quit RAD? 3 terminal sessions are still running. Their processes will be stopped."
- Every quit (also Dock → Quit and logout, which RAD cannot cancel) does these steps in this order: each window saves its Browse state and its size and place, and stops its terminal sessions; then RAD writes `projects.json` once, synchronously; then RAD kills the process groups of the language servers.

### Next start

- RAD opens every window that was open at quit, each with its open projects, selected project, view, layout, size and place. The window that was in front comes back in front.
- A saved place on a display that is gone opens in the middle of the main display with the saved size. A saved size or place that does not fit on its display is made to fit. (Builder's call.)
- A window that was full screen or minimized comes back as a normal window with its last normal size and place. (Builder's call.)
- A window that was saved without open projects comes back empty. With no saved window, RAD opens one empty window, as today.
- Notes about `projects.json` (for example a file that RAD cannot read) show in the window in front.

### Window menu and Dock menu

- A new Window menu: Minimize (⌘M), Zoom, Next Window (⌘`), then the list of RAD windows. macOS fills in the list, because GPUI makes a menu named "Window" the app's windows menu. macOS's own ⌘` (move focus to the next window) does not switch GPUI windows, so RAD binds ⌘` itself: it brings the next RAD window, in the order they opened, to the front. (Builder's call, found in the GUI check.)
- The Dock icon's menu: New Window.

### Settings in every window

A change of the theme, the code font, Compact Folders, or Claude and Codex, from the menu or from an edit of `config.json`, shows in every window at once: the colors (also of running terminals), the file trees, and the Terminal view's buttons and folders. Today only the window where the change happens updates its own views. RAD still reads `config.json` again when a window becomes active.

### Language servers

- One `LanguageManager` for the app. A server for a build root serves the documents of every window.
- A server stops when no open project in any window uses it (today's rule, over all windows).
- A document stays open in its server while any window shows it.
- File changes reach the language servers once, not once per window.
- The title bar's server status shows only the servers of the window's own open projects.
- Language → Restart Language Server, Reimport Project, Set Build Root and Clear Build Root work on the selected project of the window where they are chosen, as today.

### Refresh

⌘R, and a window that becomes active, read Git and the disk again for that window's open projects and refresh that window's views. Other windows do not change.

## `projects.json` format 2

```json
{
  "schema_version": 2,
  "projects": [ … ],
  "groups": [ … ],
  "windows": [
    {
      "open": ["<project id>", "…"],
      "ui": {
        "active_view": "browse",
        "selected_project": "<project id>",
        "sidebar_width": 220.0,
        "sidebar_visible": true,
        "outline_width": 240.0,
        "file_panel_width": 260.0,
        "review_list_width": 320.0,
        "review_split": false,
        "review_mode": "uncommitted",
        "review_tree": false,
        "review_tree_width": 360.0
      },
      "bounds": { "display": "<display UUID>", "x": 120.0, "y": 80.0, "width": 1280.0, "height": 820.0 }
    }
  ],
  "review_base": { "/path/to/worktree": "develop" },
  "project_ui": { "<project id>": { "open_documents": [ … ], "active_document": 0, "expanded_dirs": [ … ] } }
}
```

- `windows` lists the windows from back to front. `bounds` is missing when RAD does not know the window's place (for example on the first start after this change). `x` and `y` are relative to the top-left corner of the display. `display` is missing when GPUI cannot give the display's UUID.
- Reading a format 1 file: its `open` and `ui` become the first window, `ui.projects` becomes `project_ui`, and `ui.review_base` becomes `review_base`. RAD writes format 2 and never writes the old top-level `open` and `ui`.
- An older RAD (format 1) does not read a format 2 file: it shows its note, starts with an empty list and saves nothing (today's rule for a newer format). (Builder's call: the version goes to 2, so that an older RAD cannot drop the windows of a newer file.)
- When RAD reads the file, it drops ids that name nothing, as today, in each window. A project that is in more than one window's `open` stays only in the first window that lists it. A window's selection must be one of its open projects (else its first open project, else none).

## How it is built (builder's calls)

- `Projects` (new, in `src/projects/`): created once in `main` and kept as an app global. It owns the `ProjectStore` with every window's `WindowState`, the Git discovery (`runtime`) of every open project, one file watcher for all of them, the login environment (resolved once), the load notes, and saving (the debounced save, and the synchronous save at quit). Its events say which window they belong to, when they belong to one.
- `ProjectStore` (model): `projects`, `groups`, `windows: Vec<WindowState>`, `review_base`, `project_ui`. `WindowState` holds `open`, `ui` (the window part of today's `UiState`) and `bounds`. The rules to open, close, open a group, remove and sanitize work on one window of the store, so tests need no GPUI.
- `Session` stays per window. It knows its window's entry in `Projects`, reads and changes only that entry, and turns `Projects` events into today's `SessionEvent`s: the events of its own window (selection, closed projects, refresh) and the shared ones (project list, discovery, file changes, notes). Browse, Review and Terminal keep their `Entity<Session>` and their event handlers.
- `LanguageManager` moves out of `BrowseView`. It is created once, reads the projects and worktrees from `Projects`, receives the file changes from `Projects` (not from each Browse), and counts which Browse views show each document.
- A list of the open `RadWindow`s (an app global) finds the window that has a project open, counts the running sessions for Quit, and gives the window in front for the place of a new window.
- Actions: `NewWindow` (⌘N) and `Quit` (⌘Q) get app-wide handlers, so they work from the Dock menu and from every window. `CloseWindow` gets ⇧⌘W. New actions `Minimize` (⌘M) and `Zoom`. ⌘N, ⇧⌘W and ⌘M also work while a terminal has focus, as ⌘1–⌘3 do.
- One app quit handler runs the quit steps in order (see Quit), instead of one handler per window.
- Settings reach every window: each window applies a changed shared setting to its own views, and only when it differs from what the window shows.
- Pure helpers with tests: the place of a new window, the place of a restored window, the format 1 migration, sanitize, and the count of Browse views that show a document.

## Tests

- Model and persistence (`model.rs`, `persistence.rs`): the format 1 migration (open projects, selection, view, layout, per-project tabs and base branches); a format 2 round trip with two windows and bounds; sanitize (stale ids in each window, a project in two windows, a selection outside the window); open a closed project in a window; open a project that is open in this window; open a project that is open in another window (the result names that window); open group skips projects that are open elsewhere; close and remove reach the window that has the project; forgetting a window closes its projects; a file with a newer format is still refused and never overwritten.
- Places: a new window (the 28 px step, no fit → middle of the display, no window in front); a restored window (display found, display gone, a size larger than the display).
- Language: a document that two windows show stays open when one window closes it; the status shows only the window's servers; servers in use are counted over all windows.
- Keys: ⌘N, ⇧⌘W and ⌘M reach their actions in Browse, Review, the Terminal view and a focused terminal.
- Manual check #95 covers what tests cannot: windows, menus, the Dock, terminals in two windows, and the restore.

## Docs

- README: several windows, each with its own projects; `projects.json` also holds the windows.
- `docs/setup.md`: the `projects.json` row (windows); format 2 and the note about an older RAD; "Quitting RAD or closing its window" (closing one window of several); the new shortcuts ⌘N, ⇧⌘W and ⌘M.
- `docs/progress.md`: a section for this change.
- `docs/manual-checks.md`: #95, below.

### Manual check #95 (draft)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 95 | With projects A and B (B a Java project) in the test folders: open A in the first window; press ⌘N; in the new window click A, then B; open a Java file of B and run `while true; do date; sleep 1; done` in a shell of B; look at the first window's Projects bar; pick another theme in View → Theme; count the jdtls processes in Activity Monitor; press ⇧⌘W in the second window, click Cancel, press ⇧⌘W again and click Terminate and Close; right-click B → Open in New Window; open the Window menu and press ⌘`; right-click RAD's Dock icon → New Window; move and resize the windows; run a shell in two windows; press ⌘Q and click Terminate and Quit; start RAD again | The new window is empty, its title is "RAD" and the Projects bar shows; the click on A brings the first window to the front with A selected; B opens in the second window, whose title is "B — RAD"; the first window shows B with a ring and A with a dot; the theme changes in both windows at once, the running terminal too; one jdtls process for B; the close asks about 1 terminal session, Cancel keeps the window and the shell, then the window closes and the first window shows B with no mark; Open in New Window opens B in a window 28 px lower and to the right; the Window menu lists the windows and ⌘` switches between them; the Dock menu has New Window, which opens an empty window; ⌘Q asks once about 2 terminal sessions; after the start every window comes back at its place and size with its projects, view and selection, and the front window is in front | Not run yet |

## Risks

- The terminal component (libghostty) was used in one window only. Terminals in two windows at once are checked by hand (#95).
- GPUI does not let code read an entity while that entity is being changed. Every window's state lives in `Projects`, so a save reads only `Projects` and never a window's `Session`.

## Left to the builder

The names of new types and files, the window key type, how windows find each other, how settings reach every window, the order of the items in the File menu, and the step size of a new window's place.
