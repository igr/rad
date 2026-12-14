# Replace in File and the trim menu option: design

Date: 2026-12-14. The owner approved this design ("Yes, build it").

## Intent

- The owner asked for Replace in a file, and for a menu option for the trim of edited lines on save that RAD got earlier the same day.
- The editor engine (gpui-base 0.11.0) has a find bar with a Replace row: Replace and Replace All. Its key is ⌘⇧F, but RAD binds ⌘⇧F to Find in Project in Browse and in the editor, so the engine's Replace never opens.
- Today only `config.json` turns the trim off (`"trim_edited_lines": false`).

## Behavior

Replace in File:

- Edit → Replace in File, after Find in File. The key is ⌥⌘F in Browse.
- It opens the find bar of the active tab with its Replace row (`open_search(true)`), with the selected text or the last search, as Find in File does.
- A tab in view mode goes to edit mode first, as ⌘E does. When the file cannot be edited, ⌘E's note says why and only the find bar opens, without the Replace row.
- A Markdown preview or an SVG picture shows its text first, as Find in File does.
- Replaced text follows the save rule of typed text: unsaved changes last only while the editor has the focus. A replace from the find bar happens without it, so RAD saves it at once, and the save trims the edited lines. (Changed after the final review, which found that no Blur saved such a replace.)

Trim option:

- Edit → Trim Trailing Spaces on Save, a checked item after Toggle Edit Mode. The check shows `trim_edited_lines`. What it trims does not change: the edited lines only.
- A click flips the value, writes it into `config.json` (the other keys stay), and applies it in every window at once. When `config.json` cannot be written, a note says so and the new value applies anyway, as View → Show Hidden Files does.
- A hand edit of `config.json` applies when a window becomes active, and the check follows it.
- The command palette lists the item with its check, as it lists the View menu's checked items.

## Approaches

- Replace key: ⌥⌘F (VS Code, Xcode), IntelliJ's ⌘R, or ⌘⇧F given back to Replace. ⌘R is RAD's Refresh, and ⌘⇧F would move Find in Project to a new key. Chosen: ⌥⌘F, which is free and changes no key.
- View mode: turn edit mode on first, open Find only, or do nothing. Chosen: edit mode first, because Replace means the user wants to change the text.
- Place of the trim option: a checked Edit menu item, a View menu item next to the file tree options, or a settings window. Chosen: the Edit menu, because the option is about editing; it works as the View menu's checked items do.

## Non-goals

- Replace across files, and search options that the engine does not have.
- The other editor features from the list (line commands, diagnostics, and so on).

## Left to the builder

- Names: actions `ReplaceInFile` and `ToggleTrimEditedLines`; `config::update_trim_edited_lines(dir, on)`; an `edit_menu(trim: bool) -> Menu` taken out of `menus`, as `view_menu` is.
- Edit mode makes the editor writable at render (`.readonly(!editing)`). The Replace handler must make the editor writable before `open_search(true)`, or the engine opens the find bar without its Replace row.
