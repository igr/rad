# Claude and Codex in the Terminal view (design, 2026-12-01)

## Intent

Claude and Codex are the two programs the owner starts most. They should be built in like the Terminal button, not entries in `config.json`, and each should show its recent sessions of the project, so one click resumes one.

## Approaches

- **Built-in rows that open like folders** (chosen by the owner): Claude and Codex are buttons after Terminal; an arrow opens a folder with the 7 newest sessions of the project folder, and "…more" for older ones.
- Keep them in `shell_commands` and add a resume list elsewhere: the defaults would stay in every `config.json`, which the owner asked to remove.

## Design (approved in the conversation)

- "New in <project>" lists Terminal, Claude and Codex (built in), then the `shell_commands` of `config.json`. The default `shell_commands` is empty. An entry whose command is exactly `claude` or `codex` is not shown: the built-in button already is (the previous build wrote both into `config.json`).
- Terminal menu: "Claude" and "Codex" with a check mark while shown; a click hides or shows the button and its folder and saves `show_claude` / `show_codex` in `config.json` (default `true`; a wrong value gives a note and `true`).
- Claude and Codex rows have an arrow. The arrow opens or closes the folder; the name starts a new session as before. An open folder lists the 7 newest sessions whose folder is the selected project's folder (exactly that folder): title and age ("now", "5 min", "3 h", "2 d"). A click starts a new terminal session that resumes it (`claude --resume <id>`, `codex resume <id>`), named after the session. "…more" under the list, shown while there are more, lists 7 more on each click; a folder opens with 7 again (owner's request of 2026-12-01; it was 5 with no "…more").
  - Claude: the files `~/.claude/projects/<folder>/*.jsonl`, where `<folder>` is the project path with every character other than a letter or a digit replaced by `-`; newest first by change time. The title is the last `customTitle` (the name the owner gave), else the last `aiTitle`, else the last `lastPrompt`, read from the end of the file only (files reach 70 MB); else "Untitled".
  - Codex: the newest rollout files `~/.codex/sessions/<year>/<month>/<day>/rollout-*.jsonl` (at most 40 read for each session asked for; Claude reads at most 10 files for each) whose first line (`session_meta`) has the project path as `cwd`. The title is the last `thread_name` of that id in `~/.codex/session_index.jsonl`, else the first typed message in the rollout's first 64 KB, else "Untitled". Archived sessions are not listed.
  - The lists are read in the background when a folder opens, when the selected project changes and when the Terminal view shows. Open folders are remembered while RAD runs.

## Tests

`config.rs`: the new keys, their notes, the menu's write, the empty default. `terminal/history.rs` (new): the Claude folder name, titles by priority and from the file's end, the newest and reading further back for a longer list, the Codex `cwd` match and titles, ages, and the filter of `claude` / `codex` entries. The panel and the menu: manual check.
