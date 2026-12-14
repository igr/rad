# Trim the spaces at the end of edited lines on save — design

Date: 2026-12-14. Approved by the owner.

## Intent

The owner asked for an option to trim the spaces at the end of edited lines, without Git, as IntelliJ's "Strip trailing spaces on Save: Modified Lines" does. Files that the owner edits in Browse get no stray spaces at line ends. Lines that the owner did not touch stay as they are, so diffs show no changes on them. The main source of such spaces in RAD: Enter copies the indent of the line, so a line that stays empty keeps its indent.

## Behavior

- When Browse saves a file in edit mode, it removes the spaces and tabs at the end of each line that is new or changed since the tab loaded the file. All other lines stay as they are, also when they end in spaces.
- The tab loads the file when it opens it, and again when it shows the file after a change on disk. RAD's own saves do not load the file, so a line edited before an earlier save still counts as edited.
- Only spaces and tabs go. The `\r` of a CRLF line end stays.
- While editing goes on, the cursor's line stays as it is: on ⌘S, when the editor loses focus, and on ▶ of a justfile recipe. When editing ends, the cursor's line is trimmed too: on ⌘E or View, when the tab, the project or the window closes, and on quit.
- A save also happens when there are no unsaved changes but a trim is due: for example, a cursor line that an earlier save kept, or ⌘E right after ⌘S.
- Markdown (`.md`, `.markdown`): two or more spaces after text stay, because they make a line break. Diff and patch files are not trimmed.
- The trimmed text goes into the editor as one undo step: one ⌘Z brings the spaces back. The cursor, the selection and the scroll position stay where they were.
- `config.json` has `"trim_edited_lines": true` by default; `false` turns the trim off. A value that is not `true` or `false` gives a note and uses `true`. There is no menu item.
- Limit: when there are several cursors, a save that trims leaves one cursor.

## Approaches

Which lines are edited:

1. **Compare with the text the tab loaded** (chosen). A line diff of the loaded text and the editor's text finds the new and changed lines.
2. **Compare with the last saved text.** It is simpler, but RAD saves each time the editor loses focus. A line that such a save kept because the cursor was on it would not change again, so it would never be trimmed.
3. **Track the edited lines from the editor's edit events.** It is exact, but it must move the line numbers on every edit. It is more code and easy to get wrong.

How the trimmed text goes into the editor:

1. **The editor's `replace_all`** (chosen). It is made for changes such as formatting and gives one undo step. It sets the selection to the start and scrolls to the top, so RAD puts both back, as `show_text` does after a reload.
2. **The editor's `apply_lsp_edits`.** It makes one undo step per line, and it moves the cursor to the last edit.

## Left to the builder

- A pure function in `src/browse/document.rs` gives the byte ranges to cut, from the loaded text, the editor's text, the cursor's place (when its line stays) and the language. Unit tests cover the rules above.
- The line diff uses the `similar` crate, which gpui-component already brings into the build; RAD adds it as a direct dependency.
- When the diff takes longer than a time limit, nothing is trimmed. So a very large change never stops the UI for long and never trims lines that the owner did not edit.
- The tab keeps the text it loaded; `show_text` sets it.
- Docs: `docs/setup.md`, a manual check, and a section in `docs/progress.md`.
