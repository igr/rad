# Projects and groups instead of workspaces (design)

Date: 2026-11-27. Approved by the owner in conversation ("approve").

## Intent

Workspaces are too abstract, and the owner manages them outside the GUI (menus and dialogs). A workspace is only a group of projects that the owner wants to keep together. RAD replaces workspaces with one list of projects and groups that the owner sees and changes in the Projects bar.

The screens also change order: Browse, Review, Terminal (already done on the branch `projects-and-groups`: ⌘1 Browse, ⌘2 Review, ⌘3 Terminal, the View menu and the README follow).

## Words

- **Project:** a folder that RAD knows. It has a name, a root, an optional build root, and saved terminal commands (launch configs). Same as today.
- **Group:** a named folder in the Projects bar that holds projects. Groups are one level deep: a group holds projects, not other groups. A project is in one group or in no group.
- **Open project:** a project that is active now. RAD runs Git discovery and file watching for it, Browse keeps its tabs, it can have terminals and language servers, and Review lists its changes. Today all projects of the current workspace are open.
- **Selected project:** one of the open projects. Browse and Terminal show it. Review shows it when "Selected project" is chosen.

## What gets built

### Projects bar

```
PROJECTS                         +
  rad                git  ⌨2   ×     ← open projects, in the order they were opened
  petstore           git       ×
 ─────────────────────────────────
  v Work                              ← group; click folds or unfolds it
      billing
      petstore        ●               ← ● = open
      rad             ●
  > Experiments
    notes                             ← project in no group
```

- **Open section (top):** the open projects, without groups, in the order they were opened. Each row keeps today's details: name, Git status, number of running terminals. The selected project has today's highlight (`projects_active`). An × closes the project. A click selects it.
- **Full list (below a divider):** all projects and groups. Groups come first, then the projects in no group. Groups, and the projects in each group, are sorted by name (case-insensitive). A group row has the file tree's chevron (`>` folded, `V` unfolded) and its name; a click folds or unfolds it, and RAD saves the fold state. A project row shows its name and a ● when it is open. A click on a project opens it (when it is closed) and selects it.
- **Empty state:** with no projects, the bar shows today's "No projects yet" text and the Add Project button.
- **+ button (header):** a menu with Add Project… and New Group….
- **Right-click a group:** Open Group, Close Group, Add Project…, Rename Group…, Delete Group.
- **Right-click a project (in either section):** Open or Close, Move to Group (each group, and "No Group"), Remove….
- **Drag and drop:** drag a project row onto a group row to move the project into that group. Drop it on the full list outside any group to take it out of its group.

### Actions

- **Open a project:** add it to the end of the open section and select it. RAD starts Git discovery and file watching. Browse restores the project's saved tabs and expanded folders when the project is first selected, as today, so Open Group does not start a language server for every project at once.
- **Close a project:** if it has running terminals, ask first ("N terminal sessions will be stopped"). Browse saves the project's tabs and expanded folders. Then RAD stops its terminals, stops the language servers that no other open project uses, drops its Browse state, and Review no longer lists it. The selection moves to the next open project (else the previous one, else none). The project stays in the full list.
- **Open Group:** open every project of the group that is not open, in name order. Select the group's first project (by name), unless the selected project is already in the group.
- **Close Group:** close every open project of the group, with one question if any of them has running terminals.
- **Add Project…:** the folder picker (several folders allowed). A new project goes into the group whose menu was used, else into no group. It opens and is selected. A folder that RAD already knows is not added again: RAD opens and selects the existing project and leaves it in its group.
- **New Group…:** a name dialog. **Rename Group…:** the same dialog with the current name. Names are trimmed and cannot be empty. Two groups can have the same name.
- **Delete Group:** no question; the projects stay and move to "no group".
- **Move to Group / drag and drop:** change the project's group.
- **Remove…:** today's confirmation ("Only RAD's record is removed; files on disk are not touched", with the terminal count). RAD closes the project and deletes its record and saved state.

### Other parts of the UI

- **Window title:** "<selected project> — RAD", or "RAD" when no project is selected.
- **Title bar:** the workspace name (click to rename) goes away.
- **File menu:** New Workspace…, Open Workspace… and Rename Workspace… go away. It has Add Project Folder… (⌘⇧O), New Group…, Close Project (the selected one), Remove Selected Project…, and Close Window.
- **Review:** the "All projects" choice becomes "All open projects". Review lists only the worktrees of open projects.
- **No open project:** Browse, Review and Terminal show a short note: open a project from the Projects bar.
- No UI text says "workspace" (for example, the remove dialog says "Remove “rad” from RAD?" and the close dialog says "Close the RAD window?").

### Storage

- One file: `~/.config/rad/projects.json` (with `RAD_CONFIG_DIR` / `RAD_DATA_DIR` as today). It holds:
  - the projects (id, name, root, build root, launch configs, group),
  - the groups (id, name, folded),
  - the open projects in order, and the selected project,
  - the UI state that the workspace file holds today: active view, Projects bar width and visibility, panel widths, Review layout, mode and "selected project only", the Review base branch per worktree, and the saved state per project (tabs, cursor and scroll, expanded folders).
- Saving works as today: debounced, atomic, and synchronous at quit.
- A `projects.json` that RAD cannot read (invalid JSON, newer `schema_version`) is never changed. RAD shows a note, starts with an empty list, and does not save during that run.
- `app-state.json` and the `workspaces/` folder are no longer used. RAD leaves them on disk.

### First start: moving from workspaces

When `projects.json` does not exist and `workspaces/` has workspace files:

- Today's one-time copy from `~/Library/Application Support/RAD` runs first, so workspaces that are only in that folder are moved too.

- Each readable workspace becomes a group with the workspace's name. Its projects go into that group with their ids, names, roots, build roots, launch configs and saved per-project state.
- A project folder that is in several workspaces becomes one project. It goes into the group of the last open workspace (`app-state.json`) when it is there, else into the group whose name comes first. The copy from that workspace is the main copy:
  - The project keeps the main copy's id, name and saved tabs. The tabs of the other copies are dropped (one project has one set of tabs).
  - The saved terminal commands of the other copies are added when the project does not have them yet (same id, or same name and command).
  - The build root is the main copy's; when it has none, another copy's. When two copies have different build roots, RAD shows a note that names the project.
- The projects of the last open workspace become the open projects, in that workspace's order. Its selected project, view, panel sizes and Review settings become the new UI state. Review base branches from all workspaces are kept; the last open workspace wins when two disagree.
- An unreadable workspace file is skipped, with a note. RAD never changes or deletes the old files.
- RAD then writes `projects.json`. After that, it does not read `workspaces/` again.

## Goals

- All projects and groups are visible and managed in the Projects bar.
- One click opens a whole group, as switching a workspace did, without closing projects from other groups.
- The owner's current workspaces, projects, saved commands, tabs and build roots survive the change.

## Non-goals

- Groups inside groups. A project in several groups. Manual ordering (lists are sorted by name).
- More than one window.
- Settings per group.

## Anti-goals

- Losing any existing project, saved command, build root, or tab state in the move from workspaces.
- Stopping running terminals without a question.
- Changing or deleting the old workspace files, or anything in the project folders.

## Constraints

- GPUI Kit only: `ContextMenuExt` for right-click menus, GPUI `on_drag` / `on_drop` for drag and drop. No new dependencies.
- Tests and GUI runs use `RAD_DATA_DIR` / `RAD_CONFIG_DIR` folders and never touch the owner's `~/.config/rad`.
- GUI checks run only when the owner says they are away from the Mac.
- Docs use Simple Technical English.

## Approaches

1. **Replace workspaces in the code too (chosen).** One store (`projects.json`) holds every project, the groups, the open set and the UI state. The views use "open projects" where they use the workspace's projects today. Each piece of project data has one place. It touches more code (Browse, Review, Terminal, the language manager, the window and the session read `workspace.projects` and `workspace.ui` today), but most changes are mechanical.
2. **Keep a hidden workspace as the open set, and store the full list and groups next to it.** Fewer changes now, but the saved commands, build roots and tabs of a project would be in two places that must stay in sync, and the code would keep a concept the UI no longer has. Rejected.

## Calls made while writing (the owner can change them)

- One `projects.json`; the old `workspaces/` folder and `app-state.json` stay on disk and are not used.
- An unreadable `projects.json` is never overwritten: a note, an empty list, no saving in that run.
- A folder that is in several workspaces becomes one project, with the merge rules above.
- Open Group selects the group's first project unless the selected project is in the group. Tabs restore when a project is first selected.
- Delete Group asks nothing. Close asks only when terminals are running.
- The window title shows the selected project. The File menu gets New Group… and Close Project. The header keeps only the + button; Remove is in the right-click menu and the File menu.
- Two groups can have the same name.

## Left to the builder

- Field names and layout inside `projects.json`, within the rules above.
- New names for the code types and modules (`Workspace`, `WorkspaceSession`, the `workspace` module), so that the code uses the words project, group and open project.
- Row visuals: icons, spacing, the drag preview, the look of the divider, how the × appears (always or on hover).
- How Browse, Review, Terminal and the language manager learn about open and close (for example a new session event next to today's `ProjectRemoved`).
- Whether closed projects with a missing folder get a mark in the full list, and when RAD checks for it.
- Tests: model tests for open, close, groups and the move from workspaces; manual checks for the Projects bar.
