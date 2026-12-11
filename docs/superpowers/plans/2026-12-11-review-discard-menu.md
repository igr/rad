# Discard, Unstage and a fuller menu in Review's list Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Review's list rows get a native menu with Discard (with Undo in its note), Unstage, Add to .gitignore, Copy Path and Reveal in Finder.

**Architecture:** Git and file work is in pure functions with tests on temporary repositories: `commit::unstage`, and a new `discard` module (Discard, `Undo`, the `.gitignore` line). The view adds three actions that its native menus dispatch, one helper that runs every write in the background, and a note whose Undo button holds the `Undo`.

**Tech Stack:** Rust, GPUI (gpui-pre 0.3.14), gpui-component 0.11.0 (`gpui_kit`, `NativeMenu`, `Notification::action`).

**Spec:** `docs/superpowers/specs/2026-12-11-review-discard-menu-design.md`

## Global Constraints

- Menu labels: Open in Browse, Discard Changes, Discard, Add to .gitignore, Unstage, Copy Path, Reveal in Finder; on group rows Unstage All and Discard All.
- Notes: `done_note(name, text)` with "Discarded N files." (plus Undo), "Unstaged N files.", "Added <path> to .gitignore.", "Put back N files.", "Nothing to discard."; `files(n)` for the counts.
- Failure titles: `failure_title("Discard" | "Unstage" | "Add to .gitignore" | "Undo", name)`; an Undo that skips files: "Undo in <name> skipped N files".
- `UNDO_LIMIT = 64 MiB`. Git paths go through `git_command`, which passes `--literal-pathspecs`.
- Every `push_notification` argument starts with `Notification::success(` or `Notification::error(` (test `every_popup_shows_a_green_check_or_a_red_cross`).
- No commits without the owner's OK (`~/.claude/CLAUDE.md`).

## Review Focus

RAD has no GPUI view tests; these go to manual check #249 or the final review:

- A discard whose note is closed: its Undo data is dropped with the note (no leak, no late Undo).
- Undo clicked while a Commit runs: nothing happens and the note stays.
- Discard All of an Untracked group with an untracked repository inside: the repository stays, the rest goes.
- A discard of a file that is open in Browse: Browse shows the restored file, as after `git restore`.
- A menu on a row of another worktree's list: the write goes to that worktree and its note names it.

---

### Task 1: Unstage

**Files:** Modify `src/review/commit.rs` (new `unstage`; `run` becomes `pub(super)`; test helper `rows` becomes `pub(crate)`).

**Interfaces:** Produces `pub fn unstage(worktree: &Path, paths: &[GitPath]) -> Result<()>` and `pub(super) fn run(worktree: &Path, args: &[&str], paths: &[GitPath]) -> Result<String>`.

- [ ] **Step 1: Failing test** `unstage_takes_files_out_of_the_index_and_keeps_them_on_disk`: in `repo()`, stage a changed `a.txt` and a new `n.txt`, `git mv b.txt moved.txt`; `unstage(a, n, moved, b)` leaves rows `a.txt` Unstaged, `b.txt` Unstaged, `moved.txt` Untracked, `n.txt` Untracked, and `a.txt` keeps its content. In `empty_repo()` a staged `f.txt` becomes Untracked. `unstage(&root, &[])` is an error.
- [ ] **Step 2:** `cargo test --locked unstage_takes` → does not compile (`unstage` missing).
- [ ] **Step 3:** `unstage` runs `git reset -q` with the paths (`git restore --staged` fails without HEAD); no paths → `bail!("No files to unstage.")`.
- [ ] **Step 4:** the test passes.

### Task 2: Discard and Undo

**Files:** Create `src/review/discard.rs`; add `pub mod discard;` to `src/review/mod.rs`.

**Interfaces:**
- Consumes `commit::run`.
- Produces `pub const UNDO_LIMIT: u64`, `pub fn discard(worktree: &Path, category: Category, paths: &[GitPath], limit: u64) -> Result<Discarded>`, `pub struct Discarded { pub undo: Undo, pub failed: Option<String> }`, `pub struct Undo` (Send) with `len`, `is_empty` and `pub fn put_back(self) -> Result<Vec<GitPath>>` (the files that changed since and stay as they are).

The design: before changing anything, read each path (`symlink_metadata`): absent, a file (bytes and `mode & 0o7777`; the sizes count against `limit` before reading) or a symlink (its target); anything else refuses with `"…" is a folder`. Unstaged: `git restore --worktree` of the paths. Untracked: `remove_file` of each one there, then `remove_dir` of its parents up to the worktree while they are empty; errors are collected into `failed`. Then the state of each path (absent, file hash and mode, link target, other) is compared with the saved one; `Undo` keeps the paths that changed, with the saved content and the new state. `put_back` writes the saved content back only where the state is still the new one: it removes what is there, creates the parent folders, writes the bytes and the mode or makes the symlink, or for an absent file removes it and the folders this empties.

- [ ] **Step 1: Failing tests**
  - `discarding_unstaged_changes_takes_the_staged_version_and_undo_puts_them_back`: changed `a.txt`, `b.txt` staged then changed again, deleted `c.txt`, a committed then changed `*.txt`, changed `x.txt` not discarded. After the discard of a, b, c and `*.txt`: base contents, `b.txt` its staged content, `x.txt` still changed, `undo.len() == 4`; `put_back` returns no paths and the rows are as before.
  - `discarding_untracked_files_deletes_them_and_the_folders_this_empties_and_undo_puts_them_back`: `n/m/x.txt`, `n/keep.txt`, `top.txt`; the discard of `n/m/x.txt` and `top.txt` removes `n/m`, keeps `n`; Undo brings both files back.
  - `undo_leaves_a_file_that_changed_after_the_discard_as_it_is`: discard a and b, write a again; `put_back` returns `[a.txt]`, a keeps the new text, b is back.
  - `discard_keeps_the_mode_and_symlinks_for_undo`: an untracked `run.sh` with 0o755 and a symlink `link → a.txt`; after Undo the mode is 0o755 and the link points to `a.txt`.
  - `discard_refuses_folders_and_files_over_the_limit_and_changes_nothing`: `nested/` → error naming it and "folder"; 11 bytes with limit 10 → error naming Undo; all files stay.
  - `a_file_that_cannot_be_deleted_is_named_and_the_rest_can_be_undone`: `ro/f.txt` in a folder with mode 0o555 and `top.txt`; `failed` names `ro/f.txt`, `undo.len() == 1`, Undo brings `top.txt` back.
- [ ] **Step 2:** `cargo test --locked discard::` → does not compile.
- [ ] **Step 3:** implement as described.
- [ ] **Step 4:** the tests pass.

### Task 3: Add to .gitignore

**Files:** Modify `src/review/discard.rs`.

**Interfaces:** Produces `pub fn ignore(worktree: &Path, path: &GitPath) -> Result<()>`.

- [ ] **Step 1: Failing test** `ignore_adds_a_line_that_ignores_exactly_the_file`: with `.gitignore` = `target` (no line end) and untracked `*.txt`, `#x`, `t `, `[a]b`, `d/f.txt`, `u.txt`, `ab`, `t`: ignoring the first five gives `.gitignore` = `target\n/\*.txt\n/#x\n/t\ \n/\[a]b\n/d/f.txt\n`, and the rows are `.gitignore`, `ab`, `t`, `u.txt` (Untracked). A name with a line break is an error. In a worktree without `.gitignore`, `ignore(z)` creates it as `/z\n`.
- [ ] **Step 2:** `cargo test --locked ignore_adds` → does not compile.
- [ ] **Step 3:** `ignore_line` escapes `* ? [ \` and trailing spaces after a leading `/`, and refuses `\n` and `\r`; `ignore` appends it (with a line end first when the file does not end with one).
- [ ] **Step 4:** the test passes.

### Task 4: Review's menus, writes and the Undo note; docs

**Files:** Modify `src/review/view.rs`, `docs/setup.md`, `docs/manual-checks.md`, `docs/progress.md`.

**Interfaces:**
- Consumes Tasks 1–3.
- Produces `fn write_paths(changes: &[Change], category: Category) -> Vec<GitPath>` (Staged: each path and the old name of a rename; Unstaged and Untracked: without submodules and paths that end in `/`), `fn write_label(category: Category, group: bool) -> Option<&'static str>`, actions `DiscardRows { worktree, category, paths: Option<Vec<GitPath>> }`, `UnstageRows { worktree, paths: Option<Vec<GitPath>> }`, `IgnoreFile { worktree, path: GitPath }` (`None`: all files of the group), and `ReviewView::run_write`, which `write` (Stage and Commit) uses too.

- [ ] **Step 1: Failing test** `discard_and_unstage_take_the_paths_git_needs`: a Staged rename gives its new and old names; an Unstaged submodule and an Untracked `nested/` are left out; `write_label` gives the labels of the Global Constraints, and `None` for Conflicted, Branch commits and Commit.
- [ ] **Step 2:** `cargo test --locked discard_and_unstage_take` → does not compile.
- [ ] **Step 3:** implement `write_paths`, `write_label`, the actions and their handlers (`on_action` on Review's root), `run_write` (the body of today's `write`: one write at a time, the job in `background_spawn`, then `done`, then `refresh(root)`), the Undo note (`Notification::success(..).action(..)` with an `Rc<RefCell<Option<Undo>>>`; a click while another write runs keeps the note), and the menus of file, folder and group rows (write items off while a write runs; Reveal in Finder off when the path is gone).
- [ ] **Step 4:** the test passes; `cargo build --locked` has no warnings.
- [ ] **Step 5: Docs.** `docs/setup.md`: a **List menu.** passage after **Groups.**. `docs/manual-checks.md`: a section with #249 (Not run) that walks the menus, Discard and Undo of each kind, Undo after a later edit, a close of the note, an untracked repository inside, the 64 MB refusal, Unstage on a branch without commits, Add to .gitignore, a write while a Commit runs, both themes. `docs/progress.md`: a section, and #249 in Next item 1.
- [ ] **Step 6:** `cargo test --locked` (whole suite) passes; `cargo fmt --check` and `git diff --check` are clean.
