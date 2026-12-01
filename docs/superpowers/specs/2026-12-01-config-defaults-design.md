# Missing settings in config.json (design, 2026-12-01)

## Intent

The owner could not find `shell_commands` in their `config.json`. The file is older than the setting, and RAD writes the defaults only into a new file. RAD should show its settings in the file, so they can be found and changed.

## Approaches

- **Add the missing settings to the file** (chosen by the owner): the file shows every setting; once written, a default is the owner's value, so a later default change does not reach it.
- Leave the file and rely on the docs: that is today's behavior, and it hid `shell_commands`.

## Design (approved in the conversation)

- When RAD reads `config.json` (at start and each time the window becomes active) and the file is valid, it adds each missing setting with the value RAD uses for it. Keys missing inside an object are added too (`code_font.size`, `language_servers.kotlin`, a server's `args`). Lists such as `shell_commands` are not merged.
- Present values stay as written, also wrong ones; their notes stay.
- Key order stays, new keys go at the end, and the file is written with 2-space indents, only when something was added.
- An invalid file (invalid JSON, a newer format) is never written, as before.
- `commit_message` is not added: it has no default, and Generate stays off without it.
- An old `theme` object keeps its font: `code_font` gets the font in use, not the default font.
- A failed write gives a note; notes show once until they change.
- Only `config.json`. Theme files and `projects.json` stay as they are.

## Tests

`config.rs`: an old file gets every missing setting at the end, its own keys stay, and what RAD uses does not change; a complete file is not rewritten; missing keys inside objects are added and wrong values stay with their notes; an old `theme` object's font becomes `code_font`; a failed write gives a note.
