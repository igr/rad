# Terminal Start Buttons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Terminal button and one button for each agent that is on, at the left end of the Terminal top row.

**Architecture:** `Agents::enabled_commands()` in `src/config.rs` gives the agents that are on, each with the command that starts it. The New Session page and the top row both use it. `render_top_row` in `src/terminal/panel.rs` puts the start buttons before a spacer, and Rename, Split Right and Split Down after it. A click runs `start_in` with `from_page` set when the New Session tab shows.

**Tech Stack:** Rust, GPUI through gpui_kit 0.11 (gpui-component 0.11 `Button`).

**Spec:** `docs/superpowers/specs/2026-12-09-terminal-start-buttons-design.md`

## Global Constraints

- The buttons are `ui::line_button`s, as Rename is.
- Order: Terminal, then the agents of `Agent::ALL` (Claude, Codex, OpenCode, Antigravity) whose `enabled` is true.
- Icon and name as on the New Session page: `command_icon(command, dark)`, and `"Terminal"` or `ShellCommand::name`. Tooltip: `ShellCommand::command`; Terminal has none.
- No buttons for `shell_commands`, no resume, no new shortcuts, no change to `site/`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (485 passed, 6 ignored before this plan).
- No commits during the tasks: the owner approves one commit at the end.

## Review Focus

The repo has no GPUI window tests, so manual check #234 (Task 2) pins these:

1. A click while the New Session tab shows: the new session takes the New Session tab's place, and no New Session tab stays.
2. A click while a session tab shows and a New Session tab is open: the New Session tab stays open.
3. An agent turned off in Agent Settings while the Terminal view shows: its button goes at once.
4. After a click, typed keys go to the new session's terminal.
5. The buttons' text has the size of Rename's.

---

### Task 1: One list of the agents that are on

**Files:**
- Modify: `src/config.rs` (`impl Agents`, near `built_in_commands`; tests near `agents_are_on_with_their_own_commands`)
- Modify: `src/terminal/panel.rs` (`render_new_session_page`, the `for agent in Agent::ALL` loop)

**Interfaces:**
- Produces: `Agents::enabled_commands(&self) -> Vec<(Agent, ShellCommand)>`: the agents that are on, in the order of `Agent::ALL`, each with `agent.command(&settings.command)`.

- [ ] **Step 1: Write the failing test** in `src/config.rs` tests

```rust
#[test]
fn enabled_commands_list_the_agents_that_are_on_in_order() {
    let mut agents = Agents::default();
    agents.codex.enabled = false;
    agents.claude = AgentSettings::new(Agent::Claude, true, "clauded");
    assert_eq!(
        agents.enabled_commands(),
        vec![
            (Agent::Claude, Agent::Claude.command("clauded")),
            (Agent::OpenCode, Agent::OpenCode.command("opencode")),
            (Agent::Antigravity, Agent::Antigravity.command("agy")),
        ]
    );
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test enabled_commands_list_the_agents_that_are_on_in_order`
Expected: compile error, no method named `enabled_commands`.

- [ ] **Step 3: Implement `Agents::enabled_commands`** in `src/config.rs`.

- [ ] **Step 4: Run it to see it pass**

Run: `cargo test enabled_commands_list_the_agents_that_are_on_in_order`
Expected: PASS.

- [ ] **Step 5: Let the New Session page use it.** The loop goes over `agents.enabled_commands()`; it keeps the folder arrow (`lists_sessions`) and the open folders. The page does not change.

Run: `cargo test`
Expected: 486 passed, 0 failed, 6 ignored.

### Task 2: The start buttons, the docs and manual check #234

**Files:**
- Modify: `src/terminal/panel.rs` (`render_top_row` and its call in `render`)
- Modify: `docs/setup.md:256`, `docs/manual-checks.md` (new row after #233), `docs/progress.md` (new section before `## Next`)

**Interfaces:**
- Consumes: `Agents::enabled_commands()` (Task 1); `start_in(project, command, from_page, window, cx)`; `command_icon(Option<&ShellCommand>, dark) -> AnyElement`.

- [ ] **Step 1: Give `render_top_row` the project and the theme:** `fn render_top_row(&self, project: ProjectId, shown: Tab, dark: bool, cx: &Context<Self>) -> impl IntoElement`. The call in `render` passes them.

- [ ] **Step 2: Put the start buttons in the row.** Drop `.justify_end()`. Children: the start buttons, `div().flex_1()`, then Rename, Split Right and Split Down as now. A start button for `command: Option<ShellCommand>` (`None` first, then each command of `crate::config::agents(cx).enabled_commands()`):
  - `ui::line_button(("terminal-start", ix))`, `.accessibility_label(name)`, `.child(command_icon(command.as_ref(), dark))`, `.child(name)`. The children take the button's text size, after the icon and the label, so the icon goes in as a child too.
  - `.when_some(command.as_ref(), |b, c| b.tooltip(c.command.clone()))`.
  - `on_click`: `this.start_in(project, command.clone(), shown == Tab::New, window, cx)`.
  - Update the doc comment of `render_top_row`.

- [ ] **Step 3: Run the checks**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no output from fmt, no clippy warnings, 486 passed, 0 failed, 6 ignored.

- [ ] **Step 4: Update the docs.**
  - `docs/setup.md:256`: the top row also has, at its left end, Terminal and a button for each agent that is on. A click starts that session in a new tab, as the New Session page does. When the New Session tab shows, it closes.
  - `docs/manual-checks.md`, row #234, status "Not run yet". Steps: with all agents on, look at the left end of the top row; in Agent Settings turn Codex off, then on; click Terminal on the New Session tab of a project without sessions and type letters; click Claude while that shell shows; open the New Session tab with ⌘T, select the shell's tab, and click Terminal; resize the window to its smallest size. Expected: Terminal, Claude, Codex, OpenCode and Antigravity with the page's icons and names, text as large as Rename's; Codex goes and comes back at once; each click opens a new tab that shows, and the letters go to its terminal; from the New Session tab the new session takes its place; with a session tab shown, the open New Session tab stays; in the smallest window the buttons at the right end are cut off and nothing else breaks.
  - `docs/progress.md`: a section `## Terminal start buttons (2026-12-09)` with the owner's request, the design and plan paths, the new test, and #234.

- [ ] **Step 5: GUI check #234 on a RAD Test copy**, only after the owner says they are away from the Mac. Record the result in #234 and in `docs/progress.md`.
