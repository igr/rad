# Agent Settings

## Why

The owner wants the settings of Claude, Codex and OpenCode in one place. Today the Terminal → Agent submenu only shows or hides each agent. The owner also wants to start an agent with another program, for example `clauded` in place of `claude`. A later change will pass hook callback information to the agents; this change only adds its flag.

## What

- **Menu.** Terminal → Agent (the submenu with three check items) becomes one item: Terminal → Agent Settings…. It opens a dialog, as Language → Language Settings… does.
- **The dialog**, one block per agent:

  ```
  Agent Settings
   [✓] Claude
       Command   [ claude          ]
       [ ] Pass hook information
   [✓] Codex
       Command   [ codex           ]
       [ ] Pass hook information
   [✓] OpenCode
       Command   [ opencode        ]
                       Cancel   Save
  ```

- **config.json** gets one section per agent:

  ```json
  "agents": {
    "claude":   { "enabled": true, "command": "claude",   "hooks": false },
    "codex":    { "enabled": true, "command": "codex",    "hooks": false },
    "opencode": { "enabled": true, "command": "opencode" }
  }
  ```

- **Enabled** does what `show_claude`, `show_codex` and `show_opencode` do today: it shows or hides the agent's button in the Terminal view, and its folder of past sessions.
- **Command** is what the login shell runs, as in `shell_commands`: a name (`clauded`), a path, or a name with arguments. An empty field uses the default (`claude`, `codex`, `opencode`). New sessions use it, and so do resumes: `clauded --resume <id>`, `<command> resume <id>` for Codex, `<command> --session <id>` for OpenCode. Running sessions do not change.
- **Pass hook information** (`hooks`) is only for Claude and Codex; OpenCode has no hook setting (the owner's choice). It is saved and shown, but RAD does nothing with it yet.
- **Save** applies the settings at once, in every window. Cancel changes nothing.
- **The old keys** `show_claude`, `show_codex` and `show_opencode` are ignored: RAD does not read, write or remove them. The owner removes them by hand.

## Not in this change

- What the hook flag does.
- Other agents than Claude, Codex and OpenCode.
- An `args` list: arguments go in the command.
- Moving the old `show_*` values into `agents` (the owner's choice).

## Approaches considered

1. **A dialog, as Language Settings** (chosen): the same pattern as an existing screen, small.
2. **A settings view next to Browse, Review and Terminal:** too big for three agents.
3. **Keep the check items in the menu and add a dialog for the rest:** the settings of one agent would be in two places.

## Left to the builder

The layout details of the dialog, the notes for bad values in `config.json` (as for the other settings), and the names in the code.
