# Agent Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Terminal → Agent check items with an Agent Settings… dialog, and keep each agent's settings in `config.json` `agents.<name>`: `enabled`, `command`, `hooks`.

**Architecture:** `src/config.rs` gets `AgentSettings` and `Agents`; `Agents` is a GPUI global that replaces `ShowAgents`. The Terminal panel reads it to know which buttons show and which command starts or resumes an agent. A new `AgentSettingsView` in `src/app/settings.rs`, opened by `OpenAgentSettings` from the Terminal menu, saves the section and sets the global; every window already observes the global and follows.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11 (gpui-component `Checkbox`, `Input`, dialogs), serde_json with key order kept.

**Spec:** `docs/superpowers/specs/2026-12-06-agent-settings-design.md`

## Global Constraints

- Work on branch `agent-settings`, made from `main`. Commit only when the owner says "commit" (subject only, imperative, no attribution lines).
- `config.json` shape, keys in this order: `"agents": { "claude": { "enabled": true, "command": "claude", "hooks": false }, "codex": { "enabled": true, "command": "codex", "hooks": false }, "opencode": { "enabled": true, "command": "opencode" } }`. OpenCode has no `hooks`.
- `show_claude`, `show_codex` and `show_opencode` are not read, written or removed.
- Menu item `Agent Settings…` (one ellipsis character) in the Terminal menu, where the Agent submenu was.
- Dialog title `Agent Settings`. Per agent: a checkbox with the agent's name (`Claude`, `Codex`, `OpenCode`) and a `Command` field; Claude and Codex also have a checkbox `Pass hook information`. Footer: Cancel, Save.
- A command is used as written, trimmed, by the login shell. An empty one is the agent's default (`claude`, `codex`, `opencode`). Resume: `<command> --resume <id>` (Claude), `<command> resume <id>` (Codex), `<command> --session <id>` (OpenCode). The icon stays the agent's own.
- `hooks` (Claude and Codex only) is saved and shown; nothing else reads it. A `hooks` key under `opencode` is ignored.
- Checks: `cargo fmt`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`.

## Review Focus

1. The owner's file today has `show_*` and no `agents`: all three agents are on, `agents` is added at the end, and the `show_*` keys stay untouched. (Task 2: `the_old_show_keys_are_ignored`.)
2. A command with arguments, `claude --model opus`: it starts as written, and resume runs `claude --model opus --resume <id>`. (Task 1.)
3. A command of only spaces, in the file or in the dialog: the default, with no note. (Task 2.)
4. Save while `config.json` is not valid JSON: Save fails, the dialog shows why and stays open, the file does not change. (Task 2: `update_agents_refuses_a_file_it_cannot_read`.)
5. `shell_commands` with the agent's own command (`clauded`) is not listed twice; `claude` while Claude runs `clauded` is listed as an extra command. (Task 1.)

---

### Task 1: Agent commands take the configured command

**Files:**
- Modify: `src/terminal/history.rs:43-110` and its tests (`:680-770`)
- Modify: `src/terminal/panel.rs:683`, `:735-748` (pass `agent.program()` for now)

**Interfaces:**
- Produces: `Agent::program(self) -> &'static str` (now `pub`: the default command); `Agent::has_hooks(self) -> bool` (Claude and Codex); `Agent::command(self, program: &str) -> ShellCommand`; `Agent::resume(self, program: &str, past: &PastSession) -> ShellCommand`; `extra_commands(commands: &[ShellCommand], built_in: &[&str]) -> Vec<ShellCommand>`.

- [ ] **Step 1: Change the tests first.** In `a_resumed_session_runs_the_agent_with_its_id_and_title`, call the new signatures with `"claude"`/`"codex"`/`"opencode"` and keep today's expected strings. Add `a_custom_command_starts_and_resumes_the_agent`:

```rust
let past = PastSession { id: "0a-1".into(), title: "Fix it".into(), modified: SystemTime::UNIX_EPOCH };
let start = Agent::Claude.command("clauded");
assert_eq!((start.name.as_str(), start.command.as_str(), start.icon.as_deref()), ("Claude", "clauded", Some("claude")));
assert_eq!(Agent::Claude.resume("claude --model opus", &past).command, "claude --model opus --resume 0a-1");
assert_eq!(Agent::Codex.resume("~/bin/codex2", &past).command, "~/bin/codex2 resume 0a-1");
assert_eq!(Agent::OpenCode.resume("oc", &past).command, "oc --session 0a-1");
assert_eq!(Agent::ALL.map(Agent::has_hooks), [true, true, false]);
```

  Update the `extra_commands` tests to pass `&["claude", "codex", "opencode"]`, and add `extra_commands_skip_only_the_agents_own_commands`: with `built_in = ["clauded", "codex", "opencode"]` and commands named `clauded`, `claude`, `cargo test`, the result is the `claude` and `cargo test` commands.

- [ ] **Step 2:** `cargo test --locked terminal::history` fails to compile (old signatures).
- [ ] **Step 3:** Change the three functions; `extra_commands` drops a command whose trimmed text equals one of `built_in`. In `panel.rs`, pass `agent.program()` and `&Agent::ALL.map(Agent::program)`.
- [ ] **Step 4:** `cargo test --locked terminal::history` passes; `cargo clippy --all-targets --locked -- -D warnings` is clean.

### Task 2: The `agents` section of config.json

**Files:**
- Modify: `src/config.rs`: `AppConfig` (`:20-53`), `ShowAgents`…`show_key` (`:90-141`), `Notes` (`:202-232`), `from_value` (`:370-432`), `update_show_agent` (`:895-903`), tests (`:1045-1110`, `:1145-1175`)
- Modify: `src/main.rs:26-30`, `src/app/window/mod.rs` (`:49`, `:95-112`, `:159-188`, `:231`, `:275`), `src/app/mod.rs` (`:331`, `:457-468`, test `:602-622`), `src/terminal/panel.rs` (`:267`, `:683`, `:735-748`)

**Interfaces:**
- Consumes: Task 1's `Agent::program`, `command`, `resume`, `extra_commands`.
- Produces, in `src/config.rs`:
  - `pub struct AgentSettings { pub enabled: bool, pub command: String, pub hooks: Option<bool> }` (`Clone, Debug, PartialEq, Serialize`; `hooks` is skipped when `None`), with `pub fn new(agent: Agent, enabled: bool, command: &str, hooks: bool) -> Self` (command trimmed, empty → `agent.program()`; `hooks` is `None` unless `agent.has_hooks()`).
  - `pub struct Agents { pub claude: AgentSettings, pub codex: AgentSettings, pub opencode: AgentSettings }` (`Clone, Debug, PartialEq, Serialize`, `Default` = on, default command, no hooks; `impl gpui_kit::Global`), with `pub fn get(&self, agent: Agent) -> &AgentSettings` and `pub fn get_mut(&mut self, agent: Agent) -> &mut AgentSettings`.
  - `pub fn agents(cx: &gpui_kit::App) -> Agents` (the global, or the defaults before a config is read).
  - `AppConfig.agents: Agents` replaces `show_claude`, `show_codex`, `show_opencode`; `Notes.agents: Vec<String>` replaces `Notes.show_agents` and stays in `Notes::all`.
  - `pub fn update_agents(dir: &Path, agents: &Agents) -> io::Result<()>`: sets `agents` in the file and keeps the rest, as `update_show_agent` did. Fails without writing when the file exists but is not valid JSON.
  - Removed: `ShowAgents`, `show_agents`, `SHOW_CLAUDE`, `SHOW_CODEX`, `SHOW_OPENCODE`, `show_key`, `update_show_agent`.

- [ ] **Step 1: Write the tests** (they replace the four `show_*` tests):
  - `agents_are_on_with_their_own_commands_and_no_hooks`: `from_value(&json!({}))` gives `Agents::default()`, whose `claude` is `{ enabled: true, command: "claude", hooks: Some(false) }`, `codex` the same with `"codex"`, `opencode` `{ true, "opencode", None }`, and `Notes::default()`. `serde_json::to_value(Agents::default())["opencode"] == json!({"enabled": true, "command": "opencode"})`.
  - `agents_read_each_setting_and_note_bad_values`: `{"agents": {"claude": {"enabled": false, "command": " clauded ", "hooks": true}, "codex": {"enabled": "no", "command": 5}, "opencode": 3}}` gives claude `{false, "clauded", Some(true)}`, codex `{true, "codex", Some(false)}`, opencode the defaults, and `notes.agents` equal to `["config.json agents.codex.enabled is not true or false; using true.", "config.json agents.codex.command is not text; using codex.", "config.json agents.opencode is not an object; using the defaults."]`. `{"agents": []}` gives the defaults and `["config.json agents is not an object; using the defaults."]`. A bad `hooks` gives `config.json agents.<name>.hooks is not true or false; using false.` `{"agents": {"opencode": {"hooks": true}}}` gives opencode `hooks: None` and no note.
  - `an_empty_command_is_the_agents_own`: `{"agents": {"claude": {"command": "  "}}}` gives `"claude"` and no note; `AgentSettings::new(Agent::Codex, true, "", false).command == "codex"`.
  - `the_old_show_keys_are_ignored`: a file `{"show_claude": false, "show_codex": "no"}` loads with every agent enabled and `Notes::default()`; afterwards the file still has `"show_claude": false` and `"show_codex": "no"`, and its `agents` equals `serde_json::to_value(Agents::default())`.
  - `update_agents_writes_the_section_and_keeps_the_rest`: file `{"theme": "default-dark", "show_codex": false}`; save agents with claude command `clauded` and codex off; `load` gives those agents and theme `default-dark`; the file keeps `show_codex`.
  - `update_agents_refuses_a_file_it_cannot_read`: file text `{ not json`; `update_agents` is an error and the text is unchanged.
  - In `missing_settings_are_added_with_the_values_in_use`, the key list ends `…, "compact_folders", "agents"`, and `written["agents"]["claude"] == json!({"enabled": true, "command": "claude", "hooks": false})`, `written["agents"]["opencode"] == json!({"enabled": true, "command": "opencode"})`.
- [ ] **Step 2:** `cargo test --locked config::` fails to compile (no `Agents`).
- [ ] **Step 3:** Implement the config part. `from_value` reads `agents` with its own function; the key of an agent in `agents` is `claude`, `codex` or `opencode`.
- [ ] **Step 4:** Move every reader to `Agents`, keeping the app working until Task 3:
  - `main.rs` sets `config.agents.clone()` as the global.
  - Window: `agents_shown: Agents`; `agents_changed` compares with `config::agents(cx)`; `reload_config` calls `use_agents(config.agents.clone(), cx)` when it differs; `use_show_agents` becomes `use_agents(&mut self, agents: Agents, cx)` (sets the global and the menus); `observe_global_in::<Agents>`.
  - `toggle_agent` flips `agents.get_mut(agent).enabled`, saves with `update_agents`, then `use_agents` (removed in Task 3).
  - Menu: `terminal_menu(agents: &Agents)` checks with `agents.get(a).enabled`; its test builds an `Agents` with codex off.
  - Panel: `agents.get(agent).enabled`, `agent.command(&agents.get(agent).command)`, `agent.resume(&agents.get(agent).command, past)`, `extra_commands(&c.0, &Agent::ALL.map(|a| agents.get(a).command.as_str()))`.
- [ ] **Step 5:** `cargo fmt`, clippy clean, `cargo test --locked` all pass.

### Task 3: The Agent Settings dialog

**Files:**
- Modify: `src/app/settings.rs` (module doc, new `AgentSettingsView`)
- Modify: `src/app/mod.rs` (`actions!` `:60-90`, `menus` `:328-331`, `terminal_menu` `:457-468`, test `:602-622`)
- Modify: `src/app/window/mod.rs` (`open_agent_settings`, actions `:919-927`, remove `toggle_agent`)

**Interfaces:**
- Consumes: Task 2's `Agents`, `AgentSettings::new`, `agents(cx)`, `update_agents`.
- Produces: action `OpenAgentSettings` (replaces `ToggleClaude`, `ToggleCodex`, `ToggleOpenCode`); `terminal_menu() -> Menu`; `AgentSettingsView::new(config_dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self`; `AgentSettingsView::save(&mut self, cx: &mut Context<Self>) -> bool`.

- [ ] **Step 1: Test.** Rename the menu test to `the_terminal_menu_opens_agent_settings`; `terminal_menu()` items are `["New Shell in Selected Project (rad::NewShell)", "-", "Previous Session (rad::PreviousSession)", "Next Session (rad::NextSession)", "-", "Agent Settings… (rad::OpenAgentSettings)"]`.
- [ ] **Step 2:** `cargo test --locked app::tests::the_terminal_menu` fails.
- [ ] **Step 3:** Menu and action: `OpenAgentSettings` in `actions!`; the three toggles, their handlers and `toggle_agent` go; `menus` no longer reads the agents; `use_agents` only sets the global.
- [ ] **Step 4:** `AgentSettingsView` keeps `config_dir`, one row per `Agent::ALL` (`agent`, `enabled: bool`, `command: Entity<InputState>`, `hooks: bool`) and `error: Option<String>`, filled from `config::agents(cx)`. It renders, per agent, `Checkbox` with `agent.name()`; under it, indented, `Command` with an `Input` (placeholder: the agent's default) and, when `agent.has_hooks()`, `Checkbox` `Pass hook information`; then the error in the theme's danger color, as Language Settings shows its error. `save` builds `Agents` with `AgentSettings::new` from the rows, calls `update_agents`; on success sets the global and returns true; on failure sets `error` to `Could not save config.json: <error>` and returns false.
- [ ] **Step 5:** `RadWindow::open_agent_settings(&mut self, _: &OpenAgentSettings, window, cx)` opens it as `open_language_settings` does: title `Agent Settings`, footer `ok_cancel_footer("Save", false)`, `on_ok` returns `save`.
- [ ] **Step 6:** fmt, clippy clean, all tests pass.

### Task 4: Docs and the GUI check

**Files:** `docs/setup.md` (example config `:146-165`, key table `:176`, Terminal text `:243`), `README.md:15`, `docs/progress.md`, `docs/manual-checks.md`

- [ ] **Step 1:** `setup.md`: the example has the `agents` block in place of the `show_*` lines; the table has `agents.<name>.enabled`, `agents.<name>.command`, `agents.claude.hooks` and `agents.codex.hooks` rows (Terminal → Agent Settings… sets them; `show_*` keys are ignored and can be removed); the Terminal text says Terminal → Agent Settings… turns the buttons on or off and that start and resume use the agent's command. `README.md:15` says the same in one sentence.
- [ ] **Step 2:** `progress.md` gets "## Agent Settings (2026-12-06)"; `manual-checks.md` gets #183: in Agent Settings, turn Codex off, set Claude's command to a sandbox script, turn on Pass hook information for Claude, Save. Expected: Codex's button goes away at once; Claude starts the script; `config.json` has those values and still its `show_*` keys; Agent Settings… shows them again.
- [ ] **Step 3:** Run #183 in the test copy (sandbox `HOME`, `RAD_DATA_DIR`, `RAD_CONFIG_DIR`) when the owner is away, and record the result.
