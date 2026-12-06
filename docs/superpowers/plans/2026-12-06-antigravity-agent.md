# Antigravity Agent Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Antigravity (`agy`) becomes the fourth built-in agent of the Terminal view and of Agent Settings, with a button only; the hook setting goes away for every agent.

**Architecture:** Every agent comes from `Agent::ALL` (`src/terminal/history.rs`), and `Agents` (`src/config.rs`) holds one `AgentSettings` per agent; the Terminal view, the dialog and `config.json` follow them. Antigravity is a new `Agent` variant and an `Agents` field, as OpenCode is; it lists no sessions. `AgentSettings` loses `hooks`.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11, serde_json.

**Spec:** `docs/superpowers/specs/2026-12-06-antigravity-agent-design.md`

## Global Constraints

- Name "Antigravity", program and default command `agy`, config key `agents.antigravity`, after OpenCode everywhere.
- Icon: `assets/icons/agy.svg`, a byte-for-byte copy of Material Icon Theme 5.40.0 `icons/gemini-ai.svg` (`~/Downloads/vscode-material-icon-theme-5.40.0/icons/gemini-ai.svg`, MIT). No `_light` file.
- No folder for Antigravity: RAD does not read agy's files.
- No hook setting for any agent. An old `hooks` key is ignored: not read, no note; `load` does not remove it; Save (`update_agents`) writes the agents without it.
- No commit steps: the owner commits on request.
- Checks: `cargo fmt`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`.

## Review Focus

1. The owner's file today: `agents` with `"hooks": false` under Claude and Codex and no `antigravity` — no note, `antigravity` is added at the end of `agents`, `hooks` stays until a Save, and Save drops it. (Task 1: `an_old_hooks_key_is_ignored`; Task 2: `an_agents_section_without_antigravity_gets_it_added`.)
2. A `shell_commands` entry `agy` is not listed while Antigravity is on, is listed while it is off, and `agy -c` is always listed. (Task 2: `antigravity_is_on_with_agy`.)
3. Bad values under `agents.antigravity` (`"enabled": "yes"`, `"command": 5`) give notes in the existing style and the defaults `true` and `agy`. (Task 2: `antigravity_is_on_with_agy`.)
4. The light theme shows the same star (there is no `agy_light`). (Task 2: the `rad_icon("agy", false)` assertion.)
5. Agent Settings with four blocks fits the dialog, and Save writes all four. (Task 3: GUI check #184.)

---

### Task 1: No hook setting

**Files:** `src/config.rs` (`AgentSettings`, `AgentSettings::new`, `agents_from`, tests from `fn settings` on), `src/terminal/history.rs` (`has_hooks` and its assertion in `a_custom_command_starts_and_resumes_the_agent`), `src/app/settings.rs` (`AgentRow`, `AgentSettingsView`)

**Interfaces:**
- Produces: `AgentSettings { pub enabled: bool, pub command: String }`; `AgentSettings::new(agent: Agent, enabled: bool, command: &str) -> AgentSettings`. `Agent::has_hooks` is gone.

- [ ] **Step 1: Tests.** The helper becomes `fn settings(enabled: bool, command: &str) -> AgentSettings`. Rename `agents_are_on_with_their_own_commands_and_no_hooks` to `agents_are_on_with_their_own_commands`; it asserts `serde_json::to_value(Agents::default()).unwrap()["claude"] == json!({"enabled": true, "command": "claude"})`. In `agents_read_each_setting_and_note_bad_values`, Claude's entry keeps `"hooks": true` and reads as `settings(false, "clauded")`; the two `hooks` cases at its end move to the new test. In `missing_settings_are_added_with_the_values_in_use`, `written["agents"]["claude"] == json!({"enabled": true, "command": "claude"})`.

```rust
#[test]
fn an_old_hooks_key_is_ignored() {
    // from_value({"agents": {"claude": {"hooks": true}, "codex": {"hooks": "yes"}, "opencode": {"hooks": true}}})
    //   → config.agents == Agents::default(), notes == Notes::default()
    // A file with {"theme": "default-dark", "agents": {"claude": {"enabled": true, "command": "claude", "hooks": true}}}:
    //   load() leaves written["agents"]["claude"]["hooks"] == true;
    //   update_agents(dir, &Agents::default()) makes it json!({"enabled": true, "command": "claude"}).
}
```

- [ ] **Step 2: Run** `cargo test --locked agents` — Expected: does not compile (the helper builds `AgentSettings` without `hooks`).
- [ ] **Step 3: Implement.** Remove `hooks` from `AgentSettings` and from `AgentSettings::new`, the `hooks` read in `agents_from` (and its doc line), `Agent::has_hooks`, and in the dialog the `hooks` field of `AgentRow` and the "Pass hook information" checkbox; the view's doc comment loses "for Claude and Codex also the hook setting".
- [ ] **Step 4: Run** `cargo test --locked` — Expected: all pass. `cargo clippy --all-targets --locked -- -D warnings` — Expected: no warnings.

### Task 2: Antigravity

**Files:** `src/terminal/history.rs` (`Agent`, its methods, tests near `opencode_is_built_in_without_a_list_of_sessions`), `src/config.rs` (`Agents`, `Default`, `get`, `get_mut`, `agent_key`), `src/terminal/panel.rs:674-678` (the `(id, more_id)` match), `src/app/assets.rs` (test), `assets/icons/agy.svg` (new), doc comments that list the agents (`src/app/settings.rs` `AgentSettingsView`, `src/app/mod.rs` `terminal_menu`, `Agent::lists_sessions`)

**Interfaces:**
- Consumes: `AgentSettings::new(agent, enabled, command)` (Task 1).
- Produces: `Agent::Antigravity`; `Agent::ALL: [Agent; 4]`; `Agents { claude, codex, opencode, antigravity }` (serialized in that order).

- [ ] **Step 1: Tests.**

```rust
// history.rs
#[test]
fn antigravity_is_built_in_without_a_list_of_sessions() {
    // Agent::ALL == [Claude, Codex, OpenCode, Antigravity]
    // Agent::Antigravity.command("agy") == ShellCommand { name: "Antigravity", command: "agy", icon: Some("agy") }
    // !Agent::Antigravity.lists_sessions(); Agent::Antigravity.sessions(home, folder, LISTED).is_empty()
    // Agent::Antigravity.resume("agy", &past).command == "agy --conversation 0a-1"
}
// config.rs
#[test]
fn antigravity_is_on_with_agy() {
    // Agents::default().antigravity == settings(true, "agy")
    // from_value({"agents": {"antigravity": {"enabled": false, "command": " agy2 "}}}) → settings(false, "agy2")
    // from_value({"agents": {"antigravity": {"enabled": "yes", "command": 5}}}) → settings(true, "agy"), notes.agents ==
    //   ["config.json agents.antigravity.enabled is not true or false; using true.",
    //    "config.json agents.antigravity.command is not text; using agy."]
    // extra_commands([agy, "agy -c"], &defaults.built_in_commands()) == ["agy -c"];
    //   with antigravity.enabled = false: both are listed
}
#[test]
fn an_agents_section_without_antigravity_gets_it_added() {
    // A file {"agents": {"claude": {"enabled": false, "command": "claude"}}}: after load(),
    //   no notes, written["agents"]["claude"]["enabled"] == false,
    //   written["agents"]["antigravity"] == json!({"enabled": true, "command": "agy"}),
    //   and "antigravity" is the last key of written["agents"].
}
```

In `missing_settings_are_added_with_the_values_in_use`: `written["agents"]["antigravity"] == json!({"enabled": true, "command": "agy"})`. In `rad_icons_load_from_the_app_assets` (or the test with the `opencode` icon assertions): `rad_icon("agy", true)` and `rad_icon("agy", false)` are `Some("rad/icons/agy.svg")`.

- [ ] **Step 2: Run** `cargo test --locked antigravity` — Expected: does not compile (no `Agent::Antigravity`).
- [ ] **Step 3: Implement.** `Agent::Antigravity` after `OpenCode`: program `agy`, name `Antigravity`, `lists_sessions` false (OpenCode and Antigravity keep their sessions in their own databases), resume `{program} --conversation {id}`, `sessions` empty. `Agents.antigravity` with key `antigravity`. The panel match gets `("past-antigravity", "more-antigravity")`. Copy the icon file. Update the doc comments that name the three agents.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: all pass. `cargo clippy --all-targets --locked -- -D warnings` — Expected: no warnings.

### Task 3: Docs and the GUI check

**Files:** `docs/setup.md` (example config, the `shell_commands`, `agents.*` and `show_*` rows, the Terminal text), `README.md:15`, `docs/progress.md`, `docs/manual-checks.md` (the Licenses of `docs/compatibility.md` already name Material Icon Theme)

- [ ] **Step 1: setup.md.** The example `agents` block has four agents and no `hooks`. `<name>` is `claude`, `codex`, `opencode` or `antigravity`; the `hooks` row goes; the old-settings row also names `hooks` under `agents`. The `shell_commands` row: default commands include `agy`, and the shipped icon names include `agy`. The Terminal text names **Antigravity** (`agy`) and says OpenCode and Antigravity have no folder: they keep their sessions in their own databases, and RAD does not read them. `README.md:15` names Antigravity.
- [ ] **Step 2: progress.md** gets "## Antigravity agent (2026-12-06)"; **manual-checks.md** gets #184: start with a `config.json` whose `agents` has `"hooks": false` under Claude and Codex and no `antigravity`; look at the Terminal view in both themes; in Agent Settings set Antigravity's command to a sandbox script and Save; click Antigravity. Expected: `antigravity` is added with `agy` and the `hooks` keys stay until Save; "New in" lists Antigravity after OpenCode with the star and no arrow; the dialog has four blocks and no Pass hook information; after Save the file has the script and no `hooks`; the click starts a session "Antigravity" that runs the script, with the star.
- [ ] **Step 3:** Run #184 in the test copy (sandbox `HOME`, `RAD_DATA_DIR`, `RAD_CONFIG_DIR`) when the owner is away, and record the result.
