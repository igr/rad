# Compact folders in Browse's file tree (design, 2026-12-01)

## Intent

Maven and Gradle projects have chains of folders such as `src/main/java/com/acme`, where each folder holds only the next one. Today each folder of the chain is its own row and needs its own click. With compact folders, a chain is one row, `src/main/java`, and one click opens it.

## Goals

- A folder whose only entry is a folder shares its row with that folder. The chain continues while this is true. The row shows the joined name, `src/main/java`.
- One click on a compact row opens or closes the whole chain.
- `config.json` has `"compact_folders"`, `true` by default. View → Compact Folders turns it on and off, has a check mark while it is on, and writes `config.json` (as View → Theme does). A hand edit applies when the window becomes active.
- The hidden names (`.git`, `.DS_Store`) are not in the tree, so they do not break a chain.

## Non-goals

- Compact names for folders that RAD has not read (approach B).
- A click on one part of a compact row (VS Code can do this).
- Compact rows in other lists (the Review list, the outline, Find in Project).

## Approaches

- **A, picked:** compact the folders that RAD has already read. The tree reads a folder only when it opens. A folder that was never opened shows its own name. One click opens it; RAD reads the chain, and the row becomes `src/main/java`. The row stays compact when it closes, and after a restart for the folders that were open. No extra disk reads.
- **B, not picked:** read every visible folder in the background to find chains before they open. It costs one read for each visible folder (opening a folder with 500 subfolders reads all 500), and rows change their names a moment after they show.

## Design

- The tree model (`src/browse/tree.rs`) gets a `compact` flag.
- A compact row starts at a folder entry (its head) and follows each read folder whose only entry is a folder. The row has the joined name and the head's path. Its children are the entries of the last folder of the chain.
- The row is open when its head is open. A click opens or closes all folders of the chain. When an open folder is read and its only entry is a folder, that folder opens too, so the chain opens with one click. The chain's folders are saved as open folders, as if each one was opened by hand. So turning the option off keeps them open, as normal rows.
- A row joins at most 16 folders; a longer chain goes on in a new row. This also ends a loop of folder links (a folder whose only entry is a link to itself).
- Turning the option on opens the rest of each open chain that RAD has already read.
- The project root has no row, so its only folder is not opened by itself.
- Revealing a file still opens all its folders, so the file shows inside its compact rows.
- `AppConfig` gets `compact_folders: bool`. A value that is not `true` or `false` gives a note and uses `true`. A global (as `ShellCommands`) carries the value to Browse.

## Tests

- Tree: a chain is one row with the joined name; one click opens and closes it; a chain stops at a folder with a file or with two folders; a hidden name does not break a chain; with the option off the tree is as before; the root's only folder stays closed; revealing a file inside a chain shows it; a chain splits when a file appears in it; turning the option on opens the rest of an open chain, turning it off keeps the chain open; a folder that cannot be read ends the chain; a loop of folder links stops after 16 folders.
- Config: the default is `true`; `false` is read; a wrong value gives a note and `true`; the menu writes the key and keeps the rest of the file.
- Not tested automatically: the menu's check mark, the look of the rows (manual check).

## Left to the builder

The names of the action and the helper functions, and how Browse passes the flag to each project's tree.
