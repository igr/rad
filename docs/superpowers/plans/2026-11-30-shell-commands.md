# Shell Commands Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Terminal view starts the built-in Terminal or a command from `config.json` (`shell_commands`: Claude and Codex by default) in the login shell, with icons; the per-project saved commands (Launch Settings) go away.

**Architecture:** `config.rs` reads `shell_commands` into a global, like `commit_message`. `terminal/launch.rs` turns a command into `<shell> -i -c '<command>; exec <shell> -l'`. `terminal/panel.rs` shows one button per command and the command's icon on its sessions. `LaunchConfig` and everything that only it used is deleted.

**Tech Stack:** Rust 2024, GPUI via gpui-kit 0.11, gpui-libghostty 0.4.1-rc.1, serde_json, rust-embed (`RadIcons`).

**Spec:** `docs/superpowers/specs/2026-11-30-shell-commands-design.md`

## Global Constraints

- Config key `shell_commands`: array of `{ "name": string, "command": string, "icon": string (optional) }`.
- Missing key or `null`: `[{ "name": "Claude", "command": "claude", "icon": "claude" }, { "name": "Codex", "command": "codex", "icon": "codex" }]`. `[]`: no commands.
- The built-in button is labelled "Terminal" (was "Shell"), comes first, and keeps ⌘T. No menu items or shortcuts for configured commands.
- Icon path: `rad/icons/<icon>.svg` when `assets/icons/<icon>.svg` exists, else the kit's `SquareTerminal`. Copy `claude.svg` from `~/Downloads/vscode-material-icon-theme-5.40.0/icons/` (unchanged, mode 644). No Codex icon.
- No new crates. No commits per task: the owner commits once at the end (ask first, per CLAUDE.md).
- Code and docs in Simple Technical English; no new comments that repeat the code.

## Review Focus

1. A command that fails or is not found (`nosuchcmd`): the shell prints its error and a login shell still follows; the session does not end. Test in Task 2.
2. Command text with quotes and spaces (`printf '%s' "a b"`): reaches the shell unchanged through Ghostty's `bash -c "exec -l …"` wrapper. Test in Task 2.
3. A config entry with a blank name or command, or of the wrong type: left out with one note; the other entries stay. Test in Task 1.
4. "Start Again" on a session whose command was removed from `config.json` since: restarts with the session's own copy of the command. Covered by keeping `ShellCommand` on the session (Task 3).
5. An old `projects.json` with `launch_configs`: still loads, and the next save drops the key. Test in Task 4.

---

### Task 1: `shell_commands` in config.json

**Files:**
- Modify: `src/config.rs` (struct `AppConfig`, `Notes`, `from_value`, tests module)
- Modify: `src/main.rs:21` and `src/app/window/mod.rs` `reload_config` (set the global next to `CommitMessage`)

**Interfaces:**
- Produces: `pub struct ShellCommand { pub name: String, pub command: String, #[serde(default, skip_serializing_if = "Option::is_none")] pub icon: Option<String> }` (Clone, Debug, PartialEq, Serialize, Deserialize); `pub fn default_shell_commands() -> Vec<ShellCommand>`; `AppConfig.shell_commands: Vec<ShellCommand>` (serialized, so a new `config.json` lists the two defaults); `Notes.shell_commands: Option<String>` (part of `Notes::all`); `pub struct ShellCommands(pub Vec<ShellCommand>)` implementing `gpui_kit::Global`.

- [ ] **Step 1: Write the failing tests** in `src/config.rs` tests:
  - `shell_commands_default_to_claude_and_codex`: `from_value(&json!({}))` gives `default_shell_commands()` (names `["Claude", "Codex"]`, commands `["claude", "codex"]`, icons `[Some("claude"), Some("codex")]`); `{"shell_commands": null}` the same; `{"shell_commands": []}` gives `vec![]`; no note in any case. A config file created by `load` on an empty dir contains `"shell_commands"` with both names.
  - `bad_shell_commands_are_left_out_with_a_note`: `{"shell_commands": [{"name":"A","command":"a"}, {"name":" ","command":"b"}, {"name":"C"}, 7]}` keeps only `A` (icon `None`) and `notes.shell_commands` contains `"shell_commands"`; `{"shell_commands": "claude"}` gives the defaults and a note.
- [ ] **Step 2: Run** `cargo test --bin rad config::` — expect compile errors (`default_shell_commands`, field `shell_commands` missing).
- [ ] **Step 3: Implement** the interfaces. Parse with `Value::as_array`; each entry `serde_json::from_value::<ShellCommand>`; drop an entry that fails or has a blank (trimmed) `name` or `command`. Note texts: `"config.json shell_commands: an entry needs a name and a command; it is left out."` (once, for any number of bad entries) and `"config.json shell_commands is not a list; using Claude and Codex."`. Set `ShellCommands` wherever `CommitMessage` is set.
- [ ] **Step 4: Run** `cargo test --bin rad config::` — PASS.

### Task 2: Start a command in the login shell

**Files:**
- Modify: `src/terminal/launch.rs`

**Interfaces:**
- Produces: `LaunchSpec::ShellCommand { shell: PathBuf, command: String }` replacing `LaunchSpec::Program`; `terminal_command(&LaunchSpec) -> String` gives `{q(shell)} -i -c {q("{command}; exec {q(shell)} -l")}` where `q` is `shell_quote`.
- Removes: `LaunchSpec::Program`, `read_status_file`, `split_args`, `join_args`, `parse_args_and_env` and their tests (`split_and_join_round_trip`, `launch_settings_text_reads_back_and_bad_entries_are_named`, `program_command_survives_ghosttys_macos_login_wrapper`). Keep `shell_quote`, `quotes_only_when_needed`, `login_shell_is_bare_path`. `platform::is_env_name` stays (platform uses it).

- [ ] **Step 1: Write the failing tests:**
  - `a_shell_command_runs_in_the_login_shell`: shell `/opt/homebrew/bin/fish`, command `claude --resume` gives exactly `/opt/homebrew/bin/fish -i -c 'claude --resume; exec /opt/homebrew/bin/fish -l'`.
  - `a_login_shell_follows_the_command_through_ghosttys_wrapper`: in a temp dir used as `HOME` and cwd, write `.bash_profile` with `echo login >> "$HOME/logins"`. For each command in [`printf '%s' "a b" > out`, `nosuchcmd-rad-test`], run `/bin/bash -c "exec -l <terminal_command(ShellCommand { shell: /bin/bash, command })>"` with `env_clear()`, `HOME`, `PATH=/usr/bin:/bin` and stdin from `/dev/null`; it exits (the last shell reads end of input). Assert `out` is `a b` after the first, and `logins` has 2 more lines after each run (the login shell that ran the command, then the one after it).
- [ ] **Step 2: Run** `cargo test --bin rad terminal::launch` — expect a compile error (no `ShellCommand` variant).
- [ ] **Step 3: Implement** the variant and `terminal_command`; delete what this task removes. Expect `panel.rs` and `settings.rs` to stop compiling until Tasks 3–4.
- [ ] **Step 4: Run** the two new tests after Task 4 compiles: PASS.

### Task 3: Terminal view: the list, sessions and icons

**Files:**
- Modify: `src/app/assets.rs` (icon lookup), `src/terminal/panel.rs`
- Create: `assets/icons/claude.svg` (copy)

**Interfaces:**
- Consumes: `ShellCommand`, `ShellCommands` (Task 1); `LaunchSpec::ShellCommand` (Task 2).
- Produces: `pub fn rad_icon(name: &str) -> Option<SharedString>` in `assets.rs` (`Some("rad/icons/<name>.svg")` when `RadIcons` has `<name>.svg`); `TerminalPanel::start(project, command: Option<ShellCommand>, window, cx)` (`None` = built-in Terminal); `TerminalSession.command: Option<ShellCommand>` replacing `launch`; `SessionState::Exited` without a status.

- [ ] **Step 1: Write the failing test** `rad_icons_are_found_by_name` in `assets.rs`: `rad_icon("claude") == Some("rad/icons/claude.svg")`, `rad_icon("codex") == None`, `rad_icon("../claude") == None`, `rad_icon("") == None`.
- [ ] **Step 2: Run** `cargo test --bin rad app::assets` — compile error, then (after the function exists) FAIL until `claude.svg` is copied.
- [ ] **Step 3: Implement:** copy `claude.svg`; `rad_icon` (refuse names with `/`); in `panel.rs`: `spawn_session` builds `LaunchSpec::ShellCommand { shell: ws.login_shell.clone(), command }` for `Some`, title = `name`, header label = `command`; no `login_env` wait, no status files (`status_dir`, `status_file`, the temp-dir cleanup go); `restart` passes the session's `command`. The "New in <project>" column: button "Terminal" (`SquareTerminal`), then one button per `cx.global::<ShellCommands>()` entry with its icon (`img(path).size_3p5()` for `rad_icon`, else `SquareTerminal`), label `name`, tooltip `command`; the "Edit Commands…" button goes. Session rows and the session header show the same icon before the title.
- [ ] **Step 4: Run** `cargo test --bin rad app::assets` — PASS (with Task 4, the whole crate compiles).

### Task 4: Remove the saved commands

**Files:**
- Modify: `src/projects/model.rs` (`LaunchConfig`, `LaunchConfigId`, `Project.launch_configs`), `src/projects/persistence.rs` (`projects_round_trip`), `src/app/settings.rs` (`LaunchSettingsView` and helpers only it uses), `src/app/mod.rs` (`EditLaunchConfigs`, the "Launch Settings…" menu item), `src/app/window/mod.rs` (`open_launch_settings`, its import and `on_action`), `tests/fixtures/make-test-workspace.sh` (the `claude` entry and the `launch` parameter)

- [ ] **Step 1: Write the failing test** `an_old_projects_file_with_saved_commands_loads_and_drops_them` in `persistence.rs`: write a `projects.json` whose project has `"launch_configs": [{"id": "<uuid>", "name": "Claude", "executable": "claude"}]`; `load_projects` succeeds; after `save_projects`, the file text has no `launch_configs`.
- [ ] **Step 2: Run** `cargo test --bin rad projects::persistence` — FAIL on the last assertion (the key is still saved).
- [ ] **Step 3: Implement** the removals; `projects_round_trip` no longer adds a launch config.
- [ ] **Step 4: Run** `cargo test` (all), `cargo clippy --all-targets` (no warnings), `cargo fmt --check`, and `sh tests/fixtures/make-test-workspace.sh "$(mktemp -d)/ws"` (prints the data dir; its `projects.json` has no `launch_configs`). All pass.

### Task 5: Docs

**Files:**
- Modify: `docs/setup.md` (replace the "Saved commands" bullet; add `shell_commands` to the config keys table), `docs/support-matrix.md:78` (sessions show "Exited"), `docs/manual-checks.md` (#14: "check text outdated: saved commands were replaced by shell commands on 2026-11-30"; new check row: Terminal, Claude and Codex buttons with icons, `exit` in Claude leaves a shell, `[]` in config hides them), `docs/progress.md` (section with the tests), `THIRD_PARTY_NOTICES.md` (82 SVG files)

- [ ] **Step 1:** Write the doc changes.
- [ ] **Step 2:** Ask the owner before committing.
