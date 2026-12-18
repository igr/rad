# Move to Trash in Browse's file tree — design

Date: 2026-12-10. Approved by the owner.

## Intent

The owner wants to delete a file or a folder from Browse, without Finder or a terminal. Today the right-click menu of the file tree has Copy Path, Reveal in Finder and, for a file, Open with Default App. Nothing in it changes files.

## Behavior

- The right-click menu of a file or a folder in the file tree ends with "Move to Trash", after a separator line.
- It asks first, in a dialog:
  - Title: `Move “name” to the Trash?`
  - Text for a file: `You can get it back from the Trash.`
  - Text for a folder: `The folder and everything in it go to the Trash. You can get them back from there.`
  - Buttons: "Move to Trash" and "Cancel". Cancel changes nothing.
- "Move to Trash" moves the file or the folder to the macOS Trash. RAD does not delete it for good.
- Then the tabs of the file, or of the files in the folder, close. The tabs of other files stay. Read-only Git snapshot tabs stay.
- The tree and Review update by themselves, as for any change on disk.
- When macOS cannot move it (for example, without permission), a popup with the red cross says `Could not move name to the Trash: reason`. The file and its tabs stay.
- A symbolic link goes to the Trash as a link. The file or folder that it points to stays.
- There is no key for it: ⌘⌫ deletes to the start of the line in the editor.

## Approaches

1. **The macOS call `-[NSFileManager trashItemAtURL:resultingItemURL:error:]`** (chosen by the owner). RAD calls it through `objc2`, which it already uses. It needs no new crate and shows no permission prompt. Finder may not offer Put Back for these items: the person drags them out of the Trash.
2. **Ask Finder to move it, with AppleScript.** Finder then offers Put Back. But macOS asks once to let RAD control Finder.
3. **Delete for good.** Not chosen: a mistake cannot be undone.

The owner chose the dialog over no dialog.

## Non-goals

- Several rows at once, Rename, New File, a key for Move to Trash, and Move to Trash in Find in Project or in Review.

## Left to the builder

- A platform function that moves a path to the Trash and returns macOS's reason when it cannot. Its test uses a path that does not exist, so tests put nothing in the Trash.
- Small tested functions for the dialog's question and text, and for the tabs that close.
- Docs: `docs/setup.md`, a manual check, and a section in `docs/progress.md`.
