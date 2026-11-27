# Generate the Commit Message Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Generate button in Review runs the owner's `commit_message` command with the diff of the checked files on stdin and puts its output into the commit message box.

**Architecture:** `config.rs` reads an optional `commit_message` section into a global. A new `src/review/message.rs` builds the diff of the checked files with the private index copy and runs the command with the login shell's environment and a time limit. `src/review/view.rs` adds the button and runs both in the background.

**Tech Stack:** Rust 2024, GPUI via gpui-kit 0.11, `libc` (already a dependency) to stop a process group, the installed `git`.

**Spec:** `docs/superpowers/specs/2026-11-27-commit-message-command-design.md`

## Global Constraints

- Config: `"commit_message": { "command": "<path, ~ allowed, or a name on the login PATH>", "args": [] }`. Missing by default and not written into a new `config.json`. A bad section gives a note and turns Generate off; the rest of the file still applies.
- The command runs in the worktree folder, with the login shell's environment (the process environment when it is not known yet), plus `RAD_WORKTREE` (the folder) and `RAD_FILES` (the checked files, one per line). Its stdin is the diff; its stdout, trimmed, is the message.
- The diff: the checked files as Commit would commit them (`Picked::commit`), each as it is on disk against HEAD (the empty tree when there is no commit yet); new files as additions, deletions as deletions. Read with `PrivateIndex`, so the real index never changes. Cut at 200 KB with the note `[RAD: the rest of the diff was cut]`.
- Time limit 2 minutes; then RAD stops the command's whole process group. Errors: exit code not 0 (stderr, or "exited with status N"), empty output, time-out, command not found. On an error the message box stays as it is and the error shows under the buttons (first 8 lines, like Git errors).
- Button: "Generate" with the `Sparkles` icon, on the left of Stage and Commit; "Generating…" while it runs; enabled when the command is set, `picked.files > 0` and it is not running. Without a command its tooltip is "Set commit_message in config.json (see docs/setup.md)". The output replaces the message box text.
- No Git writes. No new dependencies. Docs in Simple Technical English. Tests use temporary folders only. Do not commit during the tasks: the owner approves commits.

## Review Focus

- A command that starts child processes (Codex does) and runs too long: the whole group stops, not only the first process: `a_command_that_runs_too_long_is_stopped` checks that the script's `sleep` child is gone.
- A diff bigger than the pipe buffer while the command reads slowly or not at all: RAD writes stdin from its own thread, so it cannot block: `the_command_reads_the_diff_and_prints_the_message` sends 1 MB.
- A checked staged deletion or the old name of a rename in the diff: shown as deleted, and the real index unchanged: `the_diff_shows_the_checked_files_as_they_would_be_committed`.
- A Finder start (short `PATH`): the command is found on the login shell's `PATH`: `the_command_is_found_with_a_tilde_or_on_the_login_path`.
- The selection moves to another worktree while generating: the text goes into the box of the worktree it was made for (Task 3, step 3; manual check #73).

---

### Task 1: The `commit_message` config section

**Files:**
- Modify: `src/config.rs`, `src/main.rs`, `src/app/window/mod.rs` (`reload_config`)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct MessageCommand { pub command: String, #[serde(default)] pub args: Vec<String> }`
  - `AppConfig.commit_message: Option<MessageCommand>` (`#[serde(skip_serializing_if = "Option::is_none")]`)
  - `Notes.commit_message: Option<String>`, included in `Notes::all()`
  - `pub struct CommitMessage(pub Option<MessageCommand>)` with `impl gpui_kit::Global`; set in `main.rs` after `config::load` and in `reload_config` on every reload

- [ ] **Step 1: Write the failing test** in `src/config.rs`:

```rust
#[test]
fn the_commit_message_command_is_optional_and_read_from_config() {
    let dir = tempfile::tempdir().unwrap();
    let (config, _) = load(dir.path(), dir.path());
    assert_eq!(config.commit_message, None);
    let text = fs::read_to_string(config_path(dir.path())).unwrap();
    assert!(!text.contains("commit_message"), "{text}");
    fs::write(config_path(dir.path()),
        r#"{"commit_message":{"command":"~/bin/m.sh","args":["-q"]}}"#).unwrap();
    let (config, notes) = load(dir.path(), dir.path());
    assert_eq!(notes, Notes::default());
    assert_eq!(config.commit_message,
        Some(MessageCommand { command: "~/bin/m.sh".into(), args: vec!["-q".into()] }));
    for bad in [r#"{"commit_message":{"args":[]}}"#, r#"{"commit_message":{"command":"  "}}"#,
                r#"{"commit_message":"codex"}"#] {
        fs::write(config_path(dir.path()), bad).unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(config.commit_message, None, "{bad}");
        assert!(notes.commit_message.is_some_and(|n| n.contains("commit_message")), "{bad}");
        assert_eq!(notes.file, None, "{bad}");
    }
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --locked config::tests::the_commit_message 2>&1 | tail -5`
Expected: compile errors (`commit_message`, `MessageCommand` not found).

- [ ] **Step 3: Implement.** `from_value` reads `commit_message` like `language_servers`: missing → `None`; a value that does not parse, or a blank `command`, → `None` and the note "config.json commit_message is invalid (<reason>); Generate is off." Add the global and set it at start and in `reload_config`.

- [ ] **Step 4: Run it to see it pass**

Run: `cargo test --locked config:: 2>&1 | tail -3`
Expected: all config tests pass (19).

### Task 2: The diff and the command

**Files:**
- Create: `src/review/message.rs`
- Modify: `src/review/mod.rs` (`pub mod message;`), `src/review/commit.rs` (make the test module and its helpers `pub(crate)`, as `git::tests::make_fixture` is)

**Interfaces:**
- Consumes: `git::{run, run_with, PrivateIndex, PATCH_FLAGS, os}`, `config::MessageCommand`, `platform::{LoginEnvironment, find_executable}`, `status::GitPath`.
- Produces:
  - `pub const DIFF_LIMIT: usize = 200 * 1024;` and `pub const TIME_LIMIT: Duration = Duration::from_secs(120);`
  - `pub fn checked_diff(worktree: &Path, paths: &[GitPath], limit: usize) -> Result<String>`
  - `pub fn generate(command: &MessageCommand, env: &LoginEnvironment, worktree: &Path, files: &[GitPath], diff: &str, time_limit: Duration) -> Result<String>`
  - `fn program(command: &str, env: &LoginEnvironment, home: Option<&Path>, worktree: &Path) -> Result<PathBuf>`

- [ ] **Step 1: Write the failing tests** in `src/review/message.rs` (use `commit::tests::{repo, empty_repo, git_ok, p}`; write scripts with mode 0o755 into the temp folder):

```rust
#[test]
fn the_diff_shows_the_checked_files_as_they_would_be_committed() {
    let (_dir, root) = repo();
    fs::write(root.join("a.txt"), "a changed\n").unwrap();
    fs::write(root.join("n.txt"), "brand new\n").unwrap();
    fs::remove_file(root.join("b.txt")).unwrap();
    git_ok(&root, &["rm", "-q", "x.txt"]); // a staged deletion
    fs::write(root.join("c.txt"), "c changed\n").unwrap(); // not checked
    let index = fs::read(root.join(".git/index")).unwrap();
    let diff = checked_diff(&root, &[p("a.txt"), p("n.txt"), p("b.txt"), p("x.txt")], DIFF_LIMIT).unwrap();
    assert!(diff.contains("+a changed"), "{diff}");
    assert!(diff.contains("+++ b/n.txt") && diff.contains("+brand new"), "{diff}");
    assert!(diff.contains("--- a/b.txt") && diff.contains("--- a/x.txt"), "{diff}");
    assert!(!diff.contains("c.txt"), "{diff}");
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn an_unborn_repository_diffs_against_the_empty_tree() {
    let (_dir, root) = empty_repo();
    fs::write(root.join("f.txt"), "first\n").unwrap();
    assert!(checked_diff(&root, &[p("f.txt")], DIFF_LIMIT).unwrap().contains("+first"));
}

#[test]
fn a_big_diff_is_cut_with_a_note() {
    let (_dir, root) = repo();
    fs::write(root.join("a.txt"), "x".repeat(10_000)).unwrap();
    let diff = checked_diff(&root, &[p("a.txt")], 1000).unwrap();
    assert!(diff.len() < 1100 && diff.ends_with("[RAD: the rest of the diff was cut]\n"), "{diff}");
}

#[test]
fn the_command_reads_the_diff_and_prints_the_message() {
    // script: prints "Lines: <stdin line count>", a blank line, "In <cwd name>: <RAD_FILES>"
    // diff: 1 MB of "+line\n" (more than a pipe buffer); files: [a.txt, b.txt]
    // expect: Ok("Lines: <n>\n\nIn repo: a.txt\nb.txt") (trimmed)
}

#[test]
fn a_failing_or_silent_command_is_an_error() {
    // `echo 'no key' >&2; exit 3` → Err containing "no key"
    // `exit 4` (no output) → Err containing "exited with status 4"
    // `true` → Err containing "printed nothing"
}

#[test]
fn a_command_that_runs_too_long_is_stopped() {
    // script `sleep 30 & echo $! > <temp>/child.pid; wait`, time limit 300 ms → Err containing
    // "did not finish"; returns within 5 s; afterwards `kill -0 <child pid>` fails (the child is gone too)
}

#[test]
fn the_command_is_found_with_a_tilde_or_on_the_login_path() {
    // temp home with bin/m.sh (0o755): program("~/bin/m.sh", default env, Some(home), root) → home/bin/m.sh
    // temp dir d with tool (0o755), env.vars PATH = d: program("tool", env, None, root) → d/tool
    // program("missing-tool", env, None, root) → Err containing "Cannot find"
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked review::message 2>&1 | tail -5`
Expected: compile errors (`checked_diff`, `generate`, `program` not found).

- [ ] **Step 3: Implement** `src/review/message.rs`:
  - `checked_diff`: `PrivateIndex::copy_of(worktree)`; `git add --intent-to-add -- <paths that exist on disk>` into the private index (skip when none: a path on neither the disk nor the index makes `git add` fail); base = `HEAD` when `rev-parse --verify --quiet HEAD^{commit}` succeeds, else the output of `git hash-object -t tree --stdin` (empty stdin); then `git diff <PATCH_FLAGS> <base> -- <paths>` with the private index and `limit`; a truncated output gets `\n[RAD: the rest of the diff was cut]\n`.
  - `program`: trim; `~/` → `home` (from `HOME` in the caller); then `find_executable(command, &env.path_dirs(), worktree)`; none → "Cannot find the commit message command \"<command>\"."
  - `generate`: `Command::new(program).args(&command.args).current_dir(worktree)`, the login environment (`env.vars`, when not empty) plus `RAD_WORKTREE` and `RAD_FILES`, `process_group(0)`, piped stdin/stdout/stderr. Write stdin and read both outputs in threads. Wait with `try_wait` every 20 ms until `time_limit`; then `libc::kill(-pid, libc::SIGKILL)`, wait, and fail with "The commit message command did not finish within <s> s." Exit code not 0 → stderr (trimmed, else "The commit message command exited with status N."); empty output → "The commit message command printed nothing."; else the trimmed output.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo test --locked review::message 2>&1 | tail -3`
Expected: 7 passed.

### Task 3: The Generate button, the example script and the docs

**Files:**
- Modify: `src/app/assets.rs` (add `Sparkles`), `src/review/view.rs`
- Create: `scripts/commit-message-codex.sh` (mode 755)
- Modify: `docs/setup.md`, `docs/support-matrix.md`, `docs/manual-checks.md`, `docs/progress.md`, `README.md`

**Interfaces:**
- Consumes: Task 1 (`config::CommitMessage`), Task 2 (`message::{checked_diff, generate, DIFF_LIMIT, TIME_LIMIT}`), `Session::login_env`, `Checks::picked`.

- [ ] **Step 1: State.** `ReviewView` gets `generating: Option<PathBuf>` and `_generate_task: Option<Task<()>>`.
- [ ] **Step 2: Button.** In `render_commit_box`, the buttons row becomes: Generate (`Button::new("generate").small().ghost().icon(IconName::Sparkles)`), a spacer, Stage, Commit. Label and enabled rules as in Global Constraints; the tooltip only when no command is set.
- [ ] **Step 3: Running it.** `fn generate_message(&mut self, window: &mut Window, cx: &mut Context<Self>)`: take the shown worktree's root, the paths `picked.commit` (for the diff and for `RAD_FILES`), the command (from the global) and the login environment (`session.login_env`, else `LoginEnvironment::default()`). Set `generating`, clear that root's result, and `cx.spawn_in(window, …)`: in `background_spawn`, `checked_diff` then `generate` with `DIFF_LIMIT` and `TIME_LIMIT`. In `update_in`: clear `generating`; on `Ok(text)` set **that** root's message box to `text` (`set_value`); on `Err(e)` store `Err(first_lines(&format!("{e:#}"), 8))` as **that** root's result.
- [ ] **Step 4: Example script** `scripts/commit-message-codex.sh`:

```sh
#!/bin/sh
# RAD commit_message command: reads a diff on stdin, prints a commit message.
set -eu
out=$(mktemp)
trap 'rm -f "$out"' EXIT
codex exec --ephemeral --sandbox read-only --skip-git-repo-check --color never -o "$out" \
  "Write a Git commit message for the diff in <stdin>. First line: a summary of at most 72 characters. Then a blank line and short bullet points. Print only the message." >/dev/null
cat "$out"
```

- [ ] **Step 5: Build, lint and the full tests**

Run: `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked 2>&1 | grep -E "^test result|FAILED"`
Expected: clippy clean; `test result: ok. 152 passed` (144 + 8 new).

- [ ] **Step 6: Docs.** `docs/setup.md`: the `commit_message` key in the example and the key table, what the command gets (stdin, `RAD_WORKTREE`, `RAD_FILES`, the worktree folder, the login environment), what it must print, the limits, and the example script (`"command": "/path/to/rad/scripts/commit-message-codex.sh"`). `docs/support-matrix.md`: a row "Generate the commit message with a command": verified headless; GUI unverified. `README.md`: one line in the Review bullet. `docs/manual-checks.md`: #72 (no command: button disabled with the tooltip; set the example script, check two files, Generate: "Generating…", then the message box has Codex's message; Commit works), #73 (a command that fails, one that prints nothing, one that sleeps past the limit; your typed message stays and the error shows; select another project while it runs: the text goes into the first worktree's box). `docs/progress.md`: a section with the tests table; "Next: run the manual checks #27–#73".

- [ ] **Step 7: Ask the owner to commit.**
