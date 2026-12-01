# Claude and Codex folders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Built-in Claude and Codex buttons in the Terminal view, hidden or shown from the Terminal menu, each opening like a folder with the 5 newest sessions of the project to resume.

**Architecture:** `config.rs` gets `show_claude` / `show_codex`; a new `terminal/history.rs` reads past sessions from `~/.claude` and `~/.codex` (pure functions over a home folder, tested with temp folders); `terminal/panel.rs` draws the rows and loads the lists in the background; `app/mod.rs` and `app/window/mod.rs` add the menu items.

**Tech Stack:** Rust 2024, GPUI (gpui-kit 0.11), serde_json.

**Spec:** `docs/superpowers/specs/2026-12-01-claude-codex-folders-design.md`

## Global Constraints

- Never read the owner's real `~/.claude` or `~/.codex` in tests; every reader takes the home folder as a parameter.
- Session files can be 70 MB: read only the end (Claude, 256 KB) or the start (Codex, first line; 64 KB for a fallback title).
- A session id goes into a shell command: quote it (`launch::shell_quote`).

## Review Focus

- A Claude file whose end has no title line, or whose last line is cut.
- A Codex index with several lines for one id (the last wins), and rollouts of other folders.
- Missing folders (`~/.claude/projects/<folder>`, `~/.codex/sessions`): an empty list, no error.
- A `config.json` that lists `claude` or `codex` in `shell_commands`: no second button.
- Switching projects while a list loads: the list of the new project shows, not the old one.

---

### Task 1: Config keys and the empty default

**Files:** Modify `src/config.rs` (and its tests).

- [ ] Tests: `shell_commands_are_empty_by_default`; `show_claude_and_codex_are_on_unless_the_file_says_false` (missing: true; false read; a wrong type: a note and true); `the_menu_writes_show_claude_and_keeps_the_rest`; update `missing_settings_are_added_with_the_values_in_use` (the key list gains `show_claude`, `show_codex`).
- [ ] Run `cargo test config::` — expect the new tests to fail.
- [ ] Implement `AppConfig.show_claude`, `show_codex` (after `compact_folders`), `Notes.show_agents`, `update_show_agent(dir, key: &str, on: bool)`, a global `ShowAgents { claude: bool, codex: bool }`, and `default_shell_commands()` → empty.
- [ ] Run `cargo test config::` — PASS.

### Task 2: Past sessions

**Files:** Create `src/terminal/history.rs`; modify `src/terminal/mod.rs`.

- [ ] Tests: `claude_folder_names_replace_every_other_character`; `claude_titles_prefer_the_custom_name_then_the_ai_title_then_the_last_prompt`; `claude_lists_the_five_newest_sessions_of_the_folder`; `claude_reads_the_title_from_the_end_of_a_long_file`; `codex_lists_the_newest_sessions_of_the_folder_only`; `codex_titles_come_from_the_index_then_the_first_message`; `missing_folders_give_no_sessions`; `ages_read_now_minutes_hours_days`; `claude_and_codex_entries_of_config_are_not_shown_twice`.
- [ ] Run `cargo test terminal::history` — expect failure (module missing).
- [ ] Implement `Agent { Claude, Codex }`, `PastSession { id, title, modified }`, `claude_sessions(home, folder, limit)`, `codex_sessions(home, folder, limit)`, `age(now, then) -> String`, `extra_commands(&[ShellCommand]) -> Vec<ShellCommand>`, `Agent::command()`, `Agent::resume(&PastSession) -> ShellCommand`.
- [ ] Run `cargo test terminal::history` — PASS.

### Task 3: The rows, the folders and the menu

**Files:** Modify `src/terminal/panel.rs`, `src/app/mod.rs`, `src/app/window/mod.rs`; docs.

- [ ] Panel: Terminal, Claude and Codex rows (Claude and Codex only when shown), then `extra_commands`; arrows; open folders; background loads keyed by (agent, folder); rows of past sessions; a click resumes.
- [ ] Menu: Terminal → New Shell…, a separator, Claude ✓, Codex ✓; the handlers save and set the global.
- [ ] `cargo clippy --all-targets`, `cargo test` — all pass. Docs: `docs/setup.md`, `README.md`, `docs/progress.md`, `docs/manual-checks.md` (#93).
