# Prompt Hooks Before a Command Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Before RAD runs a command in a new terminal session, the shell runs its prompt hooks, so direnv and other tools that hook the prompt load first, as in a terminal.

**Architecture:** `terminal_command` in `src/terminal/launch.rs` builds the `-c` script of a `LaunchSpec::ShellCommand`. A new private `prompt_hooks(shell: &Path) -> Option<&'static str>` gives the hook line for the shell's file name, and the script becomes `<hooks>\n<command>\nexec <shell> -l`. Every command start (agents, resumes, Start Again, justfile ▶, `shell_commands`) goes through `terminal_command`, so no other code changes.

**Tech Stack:** Rust. The launch tests run real shells (`/bin/bash`, `/bin/zsh`, and Homebrew fish and bash when installed) through Ghostty's macOS wrapper.

**Spec:** `docs/superpowers/specs/2026-12-09-prompt-hooks-before-commands-design.md`

## Global Constraints

- The hook lines, verbatim:
  - fish: `emit fish_prompt`
  - zsh: `for __rad_hook in precmd ${precmd_functions-}; do { (( $+functions[$__rad_hook] )) && $__rad_hook; } always { TRY_BLOCK_ERROR=0; }; done; unset __rad_hook`
  - bash: `for __rad_hook in "${PROMPT_COMMAND[@]}"; do eval "$__rad_hook"; done; unset __rad_hook`
  - another shell: no line.
- The shell's file name (`Path::file_name`) selects the line: `fish`, `zsh` or `bash`.
- The script is `<hooks>\n<command>\nexec <shell> -l` (after the final review, the owner chose `exec /usr/bin/env -u DIRENV_WATCHES <shell> -l` for fish, zsh and bash; see the spec). A new line after the hooks, not `&&`: when a hook fails, the command still runs.
- `LaunchSpec::LoginShell` does not change.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (486 passed, 6 ignored at e824d23, the base of the branch).
- No commits during the tasks: the owner approves one commit at the end.

## Review Focus

1. The owner's case: in a project with an allowed `.envrc`, a command started from the New Session page or the top row gets the `.envrc` variables, and direnv's lines show above it. Pinned by manual check #236 (Task 2).
2. A hook that fails (a missing command in `PROMPT_COMMAND`): the command still runs. Pinned by a case of `prompt_hooks_run_before_the_command` (Task 1).
3. bash 5.1 or later with `PROMPT_COMMAND` as an array: every element runs. Pinned by the Homebrew bash case (Task 1, when installed).
4. zsh's own `precmd` function, not only `precmd_functions`: it runs. Pinned by a zsh case (Task 1).
5. A shell other than fish, zsh and bash: the script is as before. Pinned by `another_shell_gets_no_hook_line` (Task 1).

---

### Task 1: The hook line before the command

**Files:**
- Modify: `src/terminal/launch.rs` (`terminal_command` and its doc comment; tests in `mod tests`)

**Interfaces:**
- Consumes: `LaunchSpec::ShellCommand { shell: PathBuf, command: String }`, `shell_quote`.
- Produces: `fn prompt_hooks(shell: &Path) -> Option<&'static str>`, private to `launch.rs`. `terminal_command` keeps its signature.

- [ ] **Step 1: Write the tests**

In `mod tests`:

- `a_shell_command_runs_in_the_login_shell`: the expected string becomes `"/opt/homebrew/bin/fish -i -c 'emit fish_prompt\nclaude --resume\nexec /opt/homebrew/bin/fish -l'"`.
- `another_shell_gets_no_hook_line`: shell `/bin/sh`, command `make` gives `"/bin/sh -i -c 'make\nexec /bin/sh -l'"`. It passes already: it guards the other shells.
- `prompt_hooks_run_before_the_command`: for each case below whose shell exists, a new temp HOME with the config file. Run `terminal_command` with the command `printf %s "$RAD_HOOK" > hook` the way `a_login_shell_follows_the_command_through_ghosttys_wrapper` runs it (`/bin/bash --noprofile --norc -c "exec -l …"`, `env_clear`, `HOME`, `PATH` `/usr/bin:/bin`, the HOME as current folder, stdin null). Assert that `HOME/hook` has the expected text; the message names the shell and the config text and has stderr.

| Shell | Config file | Config text | `hook` |
| --- | --- | --- | --- |
| `/bin/bash` | `.bash_profile` | `PROMPT_COMMAND='export RAD_HOOK=ran'` | `ran` |
| `/bin/bash` | `.bash_profile` | `PROMPT_COMMAND='nosuchcmd-rad-hook'` | empty (the command ran) |
| `/opt/homebrew/bin/bash` | `.bash_profile` | `PROMPT_COMMAND=(true 'export RAD_HOOK=ran')` | `ran` |
| `/bin/zsh` | `.zshrc` | `h() { export RAD_HOOK=ran }`, a new line, `precmd_functions+=(h)` | `ran` |
| `/bin/zsh` | `.zshrc` | `precmd() { export RAD_HOOK=ran }` | `ran` |
| `/opt/homebrew/bin/fish` | `.config/fish/config.fish` | `function h --on-event fish_prompt; set -gx RAD_HOOK ran; end` | `ran` |

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test launch::tests`
Expected: FAIL in `a_shell_command_runs_in_the_login_shell` (no `emit fish_prompt` line) and in `prompt_hooks_run_before_the_command` (left `""`, right `"ran"`, first for `/bin/bash`). The other four pass.

- [ ] **Step 3: Implement `prompt_hooks(shell: &Path) -> Option<&'static str>` and use it in `terminal_command`**

A match on the shell's file name gives the lines of Global Constraints (raw strings: they have `"` and `$`). `terminal_command` puts the line and a new line before `command` when there is one. Its doc comment says that the shell first runs its prompt hooks, as before a prompt, so direnv loads the project's `.envrc`.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test launch::tests`
Expected: `test result: ok. 6 passed`.

- [ ] **Step 5: Run the checks**

Run: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
Expected: no output from fmt, no warnings, `488 passed; 0 failed; 6 ignored`.

### Task 2: The docs and manual check #236

**Files:**
- Modify: `docs/setup.md` (§5 Terminal notes, the New Session page bullet: the sentence that starts "A command runs as")
- Modify: `docs/manual-checks.md` (a new section after "Terminal top row (added 2026-12-09)")
- Modify: `docs/progress.md` (a new section before `## Next`, and item 1 of `## Next`)

**Interfaces:**
- Consumes: the behavior of Task 1.
- Produces: nothing for code.

- [ ] **Step 1: setup.md**

The sentence says: the shell first runs its prompt hooks, as before a prompt (fish's `fish_prompt` event, zsh's `precmd`, bash's `PROMPT_COMMAND`), so direnv loads the project's `.envrc` before the command and its lines show above it; fish's greeting, which is on by default, also shows there. The rest of the sentence stays (`PATH` and aliases, a Finder launch, the new login shell, the history, the Ctrl-C limit).

- [ ] **Step 2: manual-checks.md**

A section `## Prompt hooks before a command (added 2026-12-09)` with this row:

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 236 | In a project folder, write `.envrc` with `export RAD_PROBE=from-envrc`, and allow it with `direnv allow`. Add `{ "name": "Probe", "command": "printenv RAD_PROBE" }` to `shell_commands`. In that project's Terminal view, start Probe on the New Session page. Then click Terminal in the top row and run `printenv RAD_PROBE` | Probe's session shows direnv's lines, then `from-envrc`, then a new prompt. The Terminal session also prints `from-envrc` | Not run yet |

- [ ] **Step 3: progress.md**

A section `## Prompt hooks before a command (2026-12-09)`: the owner's report (Claude in `~/prj/red` started without the token of its `.envrc`, because fish ran it before its first prompt), the spec and plan paths, the hook line per shell, the test names (failed first), and #236 not run yet. Item 1 of `## Next` gets #236.

- [ ] **Step 4: Run the checks**

Run: `cargo test` and `git diff --check`
Expected: `488 passed; 0 failed; 6 ignored`, and no output from `git diff --check`.
