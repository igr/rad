# The start command on the line above a terminal — design

Date: 2026-12-10. Approved by the owner.

## Intent

The line above a terminal repeats what the tab and the window show. Its icon and name are the tab's icon and name. Its folder is always the project folder: RAD sets it once, when the session starts. The owner asked to remove the name from the line and to show something more useful there, such as the shell command.

## Behavior

- The line shows the session's icon, the command that the session started with, and the folder. It does not show the session's name.
- The command is what RAD runs in the login shell, as Agent Settings, `shell_commands` in `config.json` or a resume give it. Examples: `claude`, `claude --resume <id>`, `codex resume <id>`. The line does not show the shell command that RAD wraps around it (`fish -i -c '…'`).
- A Terminal session (the login shell) shows the name of the shell, such as `fish`, not its path.
- A command that has more than one line shows on one line, with one space between its lines.
- Start Again starts the same command, so the line does not change.
- The tab does not change: it shows the icon, the name, the number and the dot. Rename changes the name on the tab only.
- In a split tab, the command of the half that has the focus is in the text color. The command of the other half is grey, as its name is now. The folder stays grey. The tab names only the half that has the focus, so the name of the other half shows only when that half gets the focus.
- When the line is too narrow, the folder gets shorter first, then the command. Each ends with "…".
- All other parts of the line do not change: the height, the extra small text, and Start Again at the right end when the session has ended.

## Approaches

1. **The start command** (chosen by the owner). RAD already has it, so the change is small.
2. **What runs now**: the folder after a `cd`, and the program that runs, such as `mvn test`. RAD's gpui-libghostty fork gives RAD only the drawing and the link clicks, so this needs a change and a push in the fork. In an agent session the agent is the program that runs, so the line would show almost the same as in approach 1. The live folder stays a parked idea.

## Left to the builder

- A small function makes the text of the line from the session's command and the login shell, and a unit test checks it.
- Docs: the Terminal paragraphs of `docs/setup.md` (the line, and the grey name in a split tab), a manual check, and a section in `docs/progress.md`.
