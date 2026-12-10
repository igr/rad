# The start command on the line above a terminal — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The line above a terminal shows the command that the session started with, in place of the session's name.

**Architecture:** A pure function `command_line` in `src/terminal/panel.rs` makes the line's text from the session's `ShellCommand` and the login shell. `spawn_session` stores it in a new `TerminalSession::command_line` field, and `render_session` shows it where the name was.

**Tech Stack:** Rust, GPUI (gpui-kit 0.11), gpui-libghostty (RAD's fork).

**Spec:** `docs/superpowers/specs/2026-12-10-terminal-line-start-command-design.md`

## Global Constraints

- Work on branch `terminal-line-command` in this checkout. No commit steps: the owner commits once, at the end, after their OK.
- No GUI run without the owner's OK. Manual check #240 stays "Not run" in this plan.
- The line keeps `ui::header_line`: the same height, padding and extra small text, and Start Again at its right end for an ended session.
- The tab does not change.
- Docs use Simple Technical English: short sentences, one idea in each.

## Review Focus

1. A long command on a narrow line, or in a split half: the folder gets shorter first, then the command, each with "…", and the line stays one line high. Test: #240 (Task 2).
2. A renamed session: the line still shows the command, and the tab shows the new name. Test: #240 (Task 2).
3. Start Again: the line shows the same command as before. Test: #240 (Task 2).
4. A split tab: the command of the half without the focus is grey, and a focus change swaps the grey. Test: #240 (Task 2).
5. A shell session's tab keeps the shell's name, such as `fish`, after its title comes from `command_line`. Test: `a_shell_session_line_shows_the_shells_name_not_its_path` (Task 1).

---

### Task 1: The line shows the start command

**Files:**
- Modify: `src/terminal/panel.rs` (`TerminalSession`, `spawn_session`, `render_session`, the `tests` module)

**Interfaces:**
- Produces: `fn command_line(command: Option<&ShellCommand>, shell: &Path) -> String` and the field `pub command_line: String` on `TerminalSession`.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `src/terminal/panel.rs`

```rust
#[test]
fn a_shell_session_line_shows_the_shells_name_not_its_path() {
    assert_eq!(command_line(None, Path::new("/opt/homebrew/bin/fish")), "fish");
    assert_eq!(command_line(None, Path::new("/")), "shell");
}

#[test]
fn a_command_session_line_shows_its_command_not_its_name() {
    let resume = ShellCommand {
        name: "Penalties request X-Correlation-Id".into(),
        command: "claude --resume 0a-1".into(),
        icon: Some("claude".into()),
    };
    let fish = Path::new("/opt/homebrew/bin/fish");
    assert_eq!(command_line(Some(&resume), fish), "claude --resume 0a-1");
}

#[test]
fn a_command_of_several_lines_shows_on_one_line() {
    let build = ShellCommand {
        name: "Build".into(),
        command: "cd app\n  just build\n".into(),
        icon: None,
    };
    assert_eq!(command_line(Some(&build), Path::new("/bin/zsh")), "cd app just build");
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test terminal::panel::tests`
Expected: FAIL to compile with "cannot find function `command_line`".

- [ ] **Step 3: Implement**

- `command_line`: for `None`, the shell's file name, or `"shell"` when it has none (the fallback that `spawn_session` uses now for the title). For `Some(c)`, the lines of `c.command`, each trimmed, empty lines left out, joined with one space.
- `spawn_session`: compute `command_line(command.as_ref(), &shell)` before `shell` moves into the `LaunchSpec`. A shell session's title is that same text; a command session's title stays `c.name`. Store the text in the new `command_line` field.
- `render_session`: the line shows `s.command_line` where it showed `s.title`, with `.min_w_0().truncate()` and the grey color when `!focused`. The folder keeps `.flex_1().truncate()`, so it gets shorter first. Update the doc comments of `render_session` and of the `focused` parameter: the line has the icon, the command and the folder, and the command of the other half is grey.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test terminal::panel::tests`
Expected: PASS, 3 new tests among them.

- [ ] **Step 5: Run the checks of the whole repository**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no format diff, no clippy warning, `test result: ok` with 0 failed.

### Task 2: Docs

**Files:**
- Modify: `docs/setup.md` (the Terminal paragraph near line 256 and the split paragraph near line 258)
- Modify: `docs/manual-checks.md` (a new section before "## End-to-end walkthrough (M6)"; notes on #175, #217, #222, #226, #231)
- Modify: `docs/progress.md` (a new section before "## Next"; one Next item)

**Interfaces:**
- Consumes: the behavior of Task 1, as the spec describes it.

- [ ] **Step 1: `docs/setup.md`.** Replace "The line above the terminal shows the session's name and its folder." with sentences that say: the line shows the session's icon, the command that the session started with, and its folder; the command is what RAD runs in the login shell, such as `claude` or `claude --resume <id>`; a Terminal session shows the shell's name, such as `fish`; a command of several lines shows on one line; the session's name is on its tab only, so Rename changes the tab. In the split paragraph, "The name on the line of the other half is grey." becomes "The command on the line of the other half is grey."

- [ ] **Step 2: `docs/manual-checks.md`.** Add the section "## The start command on the line above a terminal (added 2026-12-10)" with the table header of the other sections and check #240:
  - Check: in a sandbox, with an agent's command set to `cat` and a `shell_commands` entry whose command has two lines (`echo one` and `echo two`): start Terminal, the agent and the entry. Rename the shell. Type `exit` in the shell and click Start Again. Split the agent's tab with ⌘D, then press ⌘[ and ⌘]. Make the window narrow. Do this in a light and in a dark theme.
  - Expected: each line shows the icon, the command and the folder, and no name. The shell's line shows `fish`, not a path; the agent's shows `cat`; the entry's shows `echo one echo two`. After Rename, the tab shows the new name and the line still shows `fish`. After Start Again, the line still shows `fish`. In the split tab, the command of the half without the focus is grey, and ⌘[ and ⌘] swap the grey. In a narrow window the folder gets shorter first, then the command; each ends with "…", and the line keeps its height.
  - Status: Not run.
  Append to the status of #175, #217, #222, #226 and #231: "(check text outdated: since 2026-12-10 the line above a terminal shows the command that the session started with, not its name; see #240)".

- [ ] **Step 3: `docs/progress.md`.** Add "## The start command on the line above a terminal (2026-12-10)" before "## Next": the owner's ask, the new line, the tab and Rename, the grey half and the narrow line, why the command left the line on 2026-12-06 and why "what runs now" was not chosen (the fork), the three new tests (they failed first), and #240 not run yet. In Next, add: the site's Terminal card says the line shows "the session and its folder"; at the next "update website" after a release with this change, it says the command.

- [ ] **Step 4: Check the docs**

Run: `grep -c "see #240" docs/manual-checks.md && grep -n "^| 240 |" docs/manual-checks.md | cut -c1-60 && grep -n "command that the session started with" docs/setup.md | cut -c1-60 && git diff --check`
Expected: `5`, the #240 row, one setup.md line, and no whitespace errors.
