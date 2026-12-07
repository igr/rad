# Edit/View button under the editor — design

Date: 2026-12-07. Approved by the owner.

## Intent

Edit mode is easy to miss. Only ⌘E and Edit → Toggle Edit Mode start it, and since the green tab is gone, only a bold tab name shows it. A button in the bar under the editor makes edit mode easy to find, and its label shows the mode.

## Behavior (approved)

- The bar under the editor has a small button just left of Copy Path, the same size as Copy Path.
- It reads "Edit" while the file is read-only and "View" in edit mode.
- A click does what ⌘E does. Edit makes the file editable and puts the caret in the text. View saves the changes and makes the file read-only. When the save fails, a note says why, and the tab stays in edit mode.
- The tooltip names ⌘E: "Edit this file (⌘E)" and "Save the changes and make this file read-only (⌘E)".
- Only a file that can be edited has the button: a text file on disk, for which `document::edit_refusal` gives no reason. A tab in edit mode always has it (View). Git versions, library sources, pictures, binary files, files that are not valid UTF-8 and files still loading have no button.
- ⌘E and Edit → Toggle Edit Mode do not change.

## Approaches

1. **A button that runs `toggle_edit`, the ⌘E handler** (chosen): one code path for the key, the menu and the button.
2. **A disabled button** for files that cannot be edited, with the reason in its tooltip: it says why, but Browse hides the buttons that do not work for a file (Copy Path, Preview, Outline). The owner chose to hide it.
3. **A switch "Read-only / Edit"**: a new kind of control in RAD for one place.

## Left to the builder

- The icons: a pencil for Edit, and for View an icon other than the eye of Markdown Preview.
- Docs: the ⌘E paragraph in `docs/setup.md`, README line 13, `docs/progress.md`, and a manual check.
