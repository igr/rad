# Shell commands in the Terminal view (design)

Date: 2026-11-30. Short design; approved by the owner on 2026-11-30.

## Intent

The owner starts the same few programs in every project: a shell, Claude Code and Codex. One list in `config.json` says what the Terminal view can start. It replaces the per-project saved commands (Launch Settings).

## What gets built

- **The list.** In the Terminal view, under "New in <project>": **Terminal** first (built in: the login shell, ⌘T, the button was called "Shell"), then the commands from `config.json`. Each is a button with its icon and name.
- **Config.**
  ```json
  "shell_commands": [
    { "name": "Claude", "command": "claude", "icon": "claude" },
    { "name": "Codex", "command": "codex", "icon": "codex" }
  ]
  ```
  `command` is the text the shell runs, in the shell's own syntax, so it can carry arguments (`"claude --resume"`). `icon` names an icon RAD ships; without it, or for an unknown name, the button gets the terminal icon. A missing key gives these two commands; `[]` gives none. An entry without a name or a command gives a note and is left out. The list applies when the window becomes active, like the other keys.
- **How a command runs.** RAD starts the login shell in the project folder as `<shell> -i -c '<command>` + new line + `exec <shell> -l'`: the shell runs the command with the owner's `PATH` and aliases, and when the program ends a new login shell takes over in the same session. The command is not added to the shell's history. The session's title is the command's name (Rename… still works).
- **Icons.** Each button and each session row shows the command's icon. Claude: `claude.svg` of Material Icon Theme 5.40.0 (MIT), copied to `assets/icons`. Codex: that theme has no icon; the owner chose the Codex app icon from `ChatGPT.app` (dark and light versions, as PNG). Terminal: the kit's terminal icon, as now.
- **Removed.** Launch Settings (the dialog, the Terminal menu item, the "Edit Commands…" button), `launch_configs` in `projects.json` (an old file's list is ignored and dropped on the next save), and the Claude command of the test fixture.

## Non-goals

Commands per project; a start folder or environment per command (the shell's own config sets the environment); menu items or shortcuts for the commands; a settings dialog.

## Anti-goals

- Rules that differ per shell (fish, zsh, bash).
- The session ends when the program ends.

## Approaches

1. **Type the command into the login shell.** The command would be in the shell's history. Chosen first, then dropped: the terminal component (gpui-libghostty 0.4.1-rc.1) has no way to send input to a session.
2. **Start `<shell> -i -c '<command>; exec <shell> -l'` (chosen, approved by the owner).** RAD passes the owner's command text unchanged; only a new line and `exec <shell> -l` are added. The command is not in the history. Found in the final review: a program that dies of Ctrl-C makes fish, zsh and bash 5 cancel the rest of the script, so that session ends. The owner keeps this limit (2026-11-30).
3. **Run the program directly, as saved commands do today.** No shell to come back to. Rejected: the owner asked for a shell.

The owner chose to replace the saved commands rather than keep both lists.

## Calls made while writing (the owner can change them)

- The key name `shell_commands`, and the label "Terminal" for the built-in button.
- Claude and Codex are the defaults when the key is missing.
- No menu items or shortcuts for the configured commands; ⌘T stays the built-in Terminal.
- The Codex icon is shown at 14 px from 64 px PNG copies.
