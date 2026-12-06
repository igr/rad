# Antigravity as a fourth agent

## Why

The owner uses the Antigravity CLI (`agy`) and wants it in RAD next to Claude, Codex and OpenCode: a button that starts it in the project folder, and its part in Agent Settings. The owner also asked to remove the hook setting from all agents for now: the hook feature is parked, and it will bring its own setting.

## What

- **Agent.** Antigravity is the fourth built-in agent, after OpenCode. Its button reads "Antigravity" and runs `agy` in the project folder, as OpenCode's button runs `opencode`. Its icon is the Gemini star of Material Icon Theme 5.40.0 (`gemini-ai.svg`, MIT), shipped as `agy.svg`, since an agent's icon has its program's name; Material Icon Theme has no Antigravity icon.
- **No folder.** Antigravity has no folder of past conversations, as OpenCode has none: agy keeps them only in a SQLite database (`~/.gemini/antigravity-cli/conversation_summaries.db`), and the owner does not want RAD to read it. agy resumes inside itself (`agy -c`, `agy --conversation <id>`).

  ```
   [ Terminal    ]
  >[ Claude      ]
  >[ Codex       ]
   [ OpenCode    ]
   [ Antigravity ]
  ```

- **Agent Settings and config.json.** Antigravity gets a block in the dialog and `agents.antigravity` in `config.json`, on by default with the command `agy`. A file without it gets it added, as for every missing setting. A `shell_commands` entry that runs Antigravity's command is not listed while Antigravity is on, as for the other agents.
- **No hook setting.** "Pass hook information" and the `hooks` key go away for Claude and Codex. RAD ignores an old `hooks` key: it does not read it, and Save in Agent Settings writes the agents without it.

  ```
  Agent Settings
   [✓] Claude
       Command   [ claude    ]
   [✓] Codex
       Command   [ codex     ]
   [✓] OpenCode
       Command   [ opencode  ]
   [✓] Antigravity
       Command   [ agy       ]
                 Cancel  Save
  ```

  ```json
  "agents": {
    "claude":      { "enabled": true, "command": "claude" },
    "codex":       { "enabled": true, "command": "codex" },
    "opencode":    { "enabled": true, "command": "opencode" },
    "antigravity": { "enabled": true, "command": "agy" }
  }
  ```

## Not in this change

- A folder of Antigravity's past conversations (it would need RAD to read agy's SQLite database).
- Hooks and notifications (parked).
- The Antigravity IDE.

## Approaches considered

1. **Button only, as OpenCode** (chosen by the owner): small, no new library.
2. **Button and folder, as Claude and Codex:** RAD would read agy's SQLite database, with a Rust library or with macOS's `sqlite3` tool, and depend on agy's internal format. The owner chose not to. `agy conversations list` cannot replace it: it shows no folder per conversation.

## Left to the builder

The names in the code, the order of the work and the tests.
