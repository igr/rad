# Browse Tree: the Show Popup — Design

Date: 2026-12-08. Approved by the owner.

## Intent

Browse's file tree shows every file and folder except `.git` and `.DS_Store`. Build output
(`target`, `node_modules`) and dot folders (`.idea`, `.gradle`) make the tree long. The owner wants
to choose what the tree shows, in one place above the tree.

## Goals

- An icon-only Show button at the left end of Browse's top row, before Go to File…. The icon is a
  funnel.
- The button opens a popup with three checkboxes, Build folders, Hidden files and Compact folders,
  and an Apply button at the bottom.
- A checked box shows those entries; a checked Compact folders turns compact rows on. Every box is
  checked by default, so the tree looks as today until the owner changes it.
- The checkboxes change nothing until Apply. Apply saves `show_build_folders`,
  `show_hidden_files` and `compact_folders` in `config.json`, reloads the tree in every window and
  closes the popup. A click outside the popup closes it without changes.
- Build folders: folders named `target`, `build`, `out`, `dist`, `node_modules`, `.gradle` or
  `.kotlin`, at any depth. Not `bin`: a Rust project keeps code in `src/bin`.
- Hidden files: files and folders whose names start with a dot. `.git` and `.DS_Store` stay hidden
  always.
- View → Compact Folders stays. It and the popup change the same setting.
- A file that the tree hides has no row. As for a file outside the project, it has no Locate
  buttons, and Navigate → Locate in Project Tree is grey.

## Non-goals

- Go to File and Find in Project keep their own rules.
- No list of folder names in `config.json`.
- No setting per project: `config.json` applies to all projects and windows.
- No macOS hidden flag: only names that start with a dot.

## Constraints

- A hand edit of `config.json` applies when a window becomes active, as for `compact_folders`
  now. A value that is not `true` or `false` gives a note and uses `true`.
- All windows share the settings, as they share Compact Folders now.

## Approaches

1. **Filter when the tree makes its rows (picked, the builder's call).** The tree keeps the full
   listing of each folder it read. Its rows, its compact chains and its folder reads skip the
   hidden entries. A change needs no new read, so a read that is in progress cannot bring back the
   old choice. Apply still reads the open folders again, as the owner asked.
2. Filter in `list_dir`, when a folder is read. Each change must read every open folder again, and
   a read in progress during Apply gives a listing with the old choice.
3. Hide what Git ignores. This is exact for each project, but it needs Git and a slower walk, and
   it is not what the owner named (`target`, `build`, npm).

## Left to the builder

- Type and function names.
- The popup's spacing and text sizes.
