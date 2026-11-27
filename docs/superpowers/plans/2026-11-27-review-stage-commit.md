# Stage and Commit in Review Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Review's Uncommitted mode, the owner checks files and stages or commits exactly those files, with a commit message that cannot be blank.

**Architecture:** A new `src/review/commit.rs` runs the two Git writes through the existing runner (`git::run`). A new `src/review/checks.rs` holds the checked files per worktree and turns them into the paths for Git. `src/review/view.rs` draws the checkboxes, the message box and the buttons, and runs the writes in the background.

**Tech Stack:** Rust 2024, GPUI via gpui-kit 0.11 (gpui-component `Checkbox`, `Textarea`/`TextareaState`, `Button`), the installed `git`.

**Spec:** `docs/superpowers/specs/2026-11-27-review-stage-commit-design.md`

## Global Constraints

- Only in Uncommitted mode. Branch commits mode has no checkboxes, no message box and no buttons.
- Stage runs `git add --all -- <add paths>`. Commit runs the same `git add` (skipped when the add list is empty), then `git commit --only -m <message> -- <commit paths>`. The add paths leave out staged deletions and the old path of a staged rename: they are in neither the index nor the folder, and `git add` fails on them ("pathspec did not match"). The commit paths have them.
- Commit refuses a blank message (empty or only whitespace) before any Git call. Stage refuses an empty add list and Commit an empty commit list, before any Git call (`git add --all --` with no paths would stage everything).
- Git runs through `git::git_command` (via `git::run`): no prompts, no input, `--literal-pathspecs`. Writes use the real index, never `PrivateIndex`.
- Checkable rows: Staged, Unstaged, Untracked. Conflicted rows have no checkbox. Nothing is checked at first.
- Copy: placeholder "Commit message"; buttons "Stage" and "Commit"; while running "Staging…" and "Committing…"; success "Staged N files." and "Committed N files (abc1234)." ("1 file" for one); a failure shows Git's own message.
- One message per worktree, in memory only; cleared after a successful commit, kept after a failure.
- GPUI Kit only; no new dependencies. Docs in Simple Technical English.
- Tests use temporary repositories only. A test repository gets local config (user, no signing, its own hooks folder), so the owner's global Git config cannot sign, run hooks or prompt.
- Do not commit to Git during the tasks: the owner approves commits (CLAUDE.md).

## Review Focus

- File names with spaces, non-ASCII letters or a leading `-` reach Git literally (`--` and `--literal-pathspecs`): `stage_adds_the_checked_files_as_they_are_on_disk` uses `new file.txt` and `-dash.txt`.
- A checked deleted file is staged and committed as a deletion: covered in the stage test and `commit_takes_exactly_the_checked_files`.
- Another Git process holds `index.lock` (an agent runs `git` at the same time): Git's message is shown and nothing else changes: `a_locked_index_is_reported`.
- The first commit of a repository with no commits yet works: `the_first_commit_of_a_new_repository_works`.
- The selection moves to another project while a write runs: the result and the refresh go to the worktree that was written, not the one shown now (Task 3, step 4; manual check #70).

---

### Task 1: Git writes

**Files:**
- Create: `src/review/commit.rs`
- Modify: `src/review/mod.rs` (add `pub mod commit;`)

**Interfaces:**
- Consumes: `git::run(cwd: &Path, args: &[&OsStr], limit: usize) -> Result<GitOutput>`, `git::os`, `status::GitPath`.
- Produces:
  - `pub fn stage(worktree: &Path, add: &[GitPath]) -> Result<()>`
  - `pub fn commit(worktree: &Path, add: &[GitPath], paths: &[GitPath], message: &str) -> Result<String>` (stages `add`, commits exactly `paths`; returns the short id of the new commit)
  - `pub fn is_blank(message: &str) -> bool`

- [ ] **Step 1: Write the failing tests** in `src/review/commit.rs` (`#[cfg(test)] mod tests`). Helpers in the test module:
  - `repo() -> (tempfile::TempDir, PathBuf)`: `git init -q` in `<temp>/repo` (canonicalized; the root), local config `user.name "RAD Test"`, `user.email test@example.invalid`, `commit.gpgsign false`, `core.hooksPath <temp>/hooks` (folder created outside the worktree), files `a.txt`, `b.txt`, `c.txt`, `x.txt` (contents `"<name> base\n"`), `git add -A`, `git commit -qm base`. Setup commands run with `GIT_CONFIG_NOSYSTEM=1` and `GIT_CONFIG_GLOBAL=/dev/null`, like `git_isolated` in `branch.rs`.
  - `rows(root) -> Vec<(String, Category)>` from `model::changes(&git::status(root)?)`, sorted.
  - `show(root, spec) -> String` (`git show <spec>`), `head(root) -> String` (`git rev-parse HEAD`), `message(root) -> String` (`git log -1 --format=%B`), `git_ok(root, args)` and `git_fails(root, args) -> bool` (setup Git calls), `empty_repo()` (`repo()` without the files and the base commit), `p(s) -> GitPath`.

```rust
#[test]
fn stage_adds_the_checked_files_as_they_are_on_disk() {
    let (_dir, root) = repo();
    fs::write(root.join("a.txt"), "a changed\n").unwrap();
    fs::remove_file(root.join("b.txt")).unwrap();
    fs::write(root.join("new file.txt"), "new\n").unwrap();
    fs::write(root.join("-dash.txt"), "dash\n").unwrap();
    fs::write(root.join("c.txt"), "c changed\n").unwrap();
    stage(&root, &[p("a.txt"), p("b.txt"), p("new file.txt"), p("-dash.txt")]).unwrap();
    let row = |path: &str, c| (path.to_string(), c);
    assert_eq!(rows(&root), [
        row("-dash.txt", Category::Staged),
        row("a.txt", Category::Staged),
        row("b.txt", Category::Staged),
        row("c.txt", Category::Unstaged),
        row("new file.txt", Category::Staged),
    ]);
}

#[test]
fn commit_takes_exactly_the_checked_files() {
    let (_dir, root) = repo();
    fs::write(root.join("x.txt"), "x staged\n").unwrap();
    stage(&root, &[p("x.txt")]).unwrap();
    fs::write(root.join("a.txt"), "a staged\n").unwrap();
    stage(&root, &[p("a.txt")]).unwrap();
    fs::write(root.join("a.txt"), "a on disk\n").unwrap();
    fs::write(root.join("n.txt"), "new\n").unwrap();
    fs::remove_file(root.join("b.txt")).unwrap();
    stage(&root, &[p("b.txt")]).unwrap(); // a staged deletion: not added again
    fs::remove_file(root.join("c.txt")).unwrap(); // an unstaged deletion: added
    let add = [p("a.txt"), p("n.txt"), p("c.txt")];
    let paths = [p("a.txt"), p("n.txt"), p("c.txt"), p("b.txt")];
    let id = commit(&root, &add, &paths, "Add n\n\nBody").unwrap();
    assert!(head(&root).starts_with(&id), "{id}");
    assert_eq!(show(&root, "HEAD:a.txt"), "a on disk\n");
    assert_eq!(show(&root, "HEAD:n.txt"), "new\n");
    assert_eq!(show(&root, "HEAD:x.txt"), "x base\n");
    assert!(git_fails(&root, &["cat-file", "-e", "HEAD:b.txt"]));
    assert!(git_fails(&root, &["cat-file", "-e", "HEAD:c.txt"]));
    assert_eq!(rows(&root), [("x.txt".to_string(), Category::Staged)]);
    assert_eq!(message(&root).trim_end(), "Add n\n\nBody");
}

#[test]
fn blank_messages_and_empty_lists_are_refused_before_git_runs() {
    let (_dir, root) = repo();
    fs::write(root.join("a.txt"), "a changed\n").unwrap();
    let (index, before) = (fs::read(root.join(".git/index")).unwrap(), head(&root));
    for blank in ["", "  ", "\n\t\n"] {
        assert!(is_blank(blank));
        assert!(commit(&root, &[p("a.txt")], &[p("a.txt")], blank).is_err());
    }
    assert!(commit(&root, &[], &[], "msg").is_err());
    assert!(stage(&root, &[]).is_err());
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    assert_eq!(head(&root), before);
    assert!(!is_blank(" a "));
}

#[test]
fn a_rejecting_hook_shows_its_message_and_commits_nothing() {
    let (dir, root) = repo();
    let hook = dir.path().join("hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(root.join("a.txt"), "a changed\n").unwrap();
    let before = head(&root);
    let err = commit(&root, &[p("a.txt")], &[p("a.txt")], "msg").unwrap_err().to_string();
    assert!(err.contains("lint failed"), "{err}");
    assert_eq!(head(&root), before);
}

#[test]
fn a_locked_index_is_reported() {
    let (_dir, root) = repo();
    fs::write(root.join("a.txt"), "a changed\n").unwrap();
    fs::write(root.join(".git/index.lock"), "").unwrap();
    let err = stage(&root, &[p("a.txt")]).unwrap_err().to_string();
    assert!(err.contains("index.lock"), "{err}");
}

#[test]
fn a_staged_rename_commits_both_paths() {
    let (_dir, root) = repo();
    git_ok(&root, &["mv", "a.txt", "renamed.txt"]);
    commit(&root, &[p("renamed.txt")], &[p("renamed.txt"), p("a.txt")], "Rename").unwrap();
    assert_eq!(show(&root, "HEAD:renamed.txt"), "a base\n");
    assert!(git_fails(&root, &["cat-file", "-e", "HEAD:a.txt"]));
    assert!(rows(&root).is_empty());
}

#[test]
fn the_first_commit_of_a_new_repository_works() {
    let (_dir, root) = empty_repo(); // `repo()` without the files and the base commit
    fs::write(root.join("f.txt"), "first\n").unwrap();
    commit(&root, &[p("f.txt")], &[p("f.txt")], "First").unwrap();
    assert_eq!(show(&root, "HEAD:f.txt"), "first\n");
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test --locked review::commit 2>&1 | tail -20`
Expected: compile errors (`stage`, `commit`, `is_blank` not found).

- [ ] **Step 3: Implement** `stage`, `commit` and `is_blank` in `src/review/commit.rs`. Paths go to Git as `OsStr::from_bytes(&path.0)` after `--`. `stage` (empty `add`) and `commit` (empty `paths`) bail with "No files are checked."; `commit` bails with "The commit message is empty." when `is_blank`, both before any Git call. A failed Git call (exit code not 0) bails with Git's stderr, or stdout when stderr is empty, trimmed. After the commit, `git rev-parse --short HEAD` gives the id.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test --locked review::commit 2>&1 | tail -20`
Expected: 7 passed.

### Task 2: Checked files

**Files:**
- Create: `src/review/checks.rs`
- Modify: `src/review/mod.rs` (add `pub mod checks;`)

**Interfaces:**
- Consumes: `model::Change`, `git::Category`, `status::GitPath`.
- Produces:
  - `#[derive(Default)] pub struct Checks` (checked paths per worktree root)
  - `pub fn checkable(category: Category) -> bool` (Staged, Unstaged, Untracked)
  - `impl Checks`: `is_checked(&self, worktree: &Path, path: &GitPath) -> bool`; `set(&mut self, worktree: &Path, path: &GitPath, on: bool)`; `set_all(&mut self, worktree: &Path, paths: &[GitPath], on: bool)`; `state(&self, worktree: &Path, paths: &[GitPath]) -> (bool, bool)` (all checked, some checked); `retain_listed(&mut self, worktree: &Path, listed: &[Change])`; `picked(&self, worktree: &Path, listed: &[Change]) -> Picked`
  - `pub struct Picked { pub files: usize, pub add: Vec<GitPath>, pub commit: Vec<GitPath> }`: `files` counts checked files once each. `commit` has each checked path once, plus the old path of a checked staged rename. `add` is `commit` without the old rename paths and without paths whose only rows are staged deletions.

- [ ] **Step 1: Write the failing tests** in `src/review/checks.rs`, with a helper `change(category, path, orig: Option<&str>) -> Change` and the worktree `/w`:

```rust
#[test]
fn a_file_listed_twice_has_one_check() {
    let listed = [change(Category::Staged, "a", None), change(Category::Unstaged, "a", None),
                  change(Category::Untracked, "b", None)];
    let mut c = Checks::default();
    c.set(w(), &p("a"), true);
    assert!(c.is_checked(w(), &p("a")));
    assert_eq!(c.picked(w(), &listed), Picked { files: 1, add: vec![p("a")], commit: vec![p("a")] });
    c.set(w(), &p("a"), false);
    assert_eq!(c.picked(w(), &listed).files, 0);
}

#[test]
fn the_category_check_sets_all_and_shows_some() {
    let mut c = Checks::default();
    let all = [p("a"), p("b")];
    c.set_all(w(), &all, true);
    assert_eq!(c.state(w(), &all), (true, true));
    c.set(w(), &p("b"), false);
    assert_eq!(c.state(w(), &all), (false, true));
    c.set_all(w(), &all, false);
    assert_eq!(c.state(w(), &all), (false, false));
}

#[test]
fn checks_of_files_that_left_the_list_go_away() {
    let mut c = Checks::default();
    c.set_all(w(), &[p("a"), p("b")], true);
    c.retain_listed(w(), &[change(Category::Unstaged, "a", None)]);
    assert!(c.is_checked(w(), &p("a")));
    assert!(!c.is_checked(w(), &p("b")));
}

#[test]
fn a_staged_rename_brings_its_old_path() {
    let mut c = Checks::default();
    c.set(w(), &p("new"), true);
    let listed = [change(Category::Staged, "new", Some("old"))];
    assert_eq!(c.picked(w(), &listed),
               Picked { files: 1, add: vec![p("new")], commit: vec![p("new"), p("old")] });
}

#[test]
fn a_staged_deletion_is_committed_but_not_added() {
    let mut c = Checks::default();
    c.set_all(w(), &[p("gone"), p("back")], true);
    let mut gone = change(Category::Staged, "gone", None);
    gone.kind = ChangeKind::Deleted;
    let mut back = change(Category::Staged, "back", None);
    back.kind = ChangeKind::Deleted;
    let listed = [gone, back, change(Category::Untracked, "back", None)];
    assert_eq!(c.picked(w(), &listed),
               Picked { files: 2, add: vec![p("back")], commit: vec![p("gone"), p("back")] });
}

#[test]
fn conflicted_files_are_never_picked() {
    assert!(!checkable(Category::Conflicted));
    let mut c = Checks::default();
    c.set(w(), &p("c"), true);
    let listed = [change(Category::Conflicted, "c", None)];
    assert_eq!(c.picked(w(), &listed).files, 0);
    c.retain_listed(w(), &listed);
    assert!(!c.is_checked(w(), &p("c")));
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test --locked review::checks 2>&1 | tail -20`
Expected: compile errors (`Checks`, `Picked`, `checkable` not found).

- [ ] **Step 3: Implement** `src/review/checks.rs`: a `HashMap<PathBuf, BTreeSet<GitPath>>`. `picked` walks `listed` in order and takes checkable rows whose path is checked, each path once (first-seen order); for a checked Staged row with `orig_path`, it adds that path to `commit` once. `Picked` derives `Debug, PartialEq`.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test --locked review::checks 2>&1 | tail -20`
Expected: 6 passed.

### Task 3: Review UI, docs and manual checks

**Files:**
- Modify: `src/review/view.rs`
- Modify: `README.md`, `VCR_DEVELOPMENT_PLAN.md`, `docs/support-matrix.md`, `docs/compatibility.md`, `docs/manual-checks.md`, `docs/progress.md`

**Interfaces:**
- Consumes: Task 1 (`commit::{stage, commit, is_blank}`), Task 2 (`checks::{Checks, Picked, checkable}`), `gpui_kit::component::checkbox::Checkbox`, `gpui_kit::component::input::{Textarea, TextareaState}`.

- [ ] **Step 1: State.** Add to `ReviewView`: `checks: Checks`, `messages: HashMap<PathBuf, Entity<TextareaState>>`, `writing: Option<(PathBuf, &'static str)>` (worktree and "Staging…" or "Committing…"), `results: HashMap<PathBuf, Result<String, String>>`, `_write_task: Option<Task<()>>`. When a refresh of a worktree gives a ready Uncommitted list, call `self.checks.retain_listed(&root, &list)`.

- [ ] **Step 2: Checkboxes.** `Row::Change` gets `checked: Option<bool>`; `Row::Category` gets `check: Option<(bool, bool)>`, `worktree: PathBuf` and `paths: Vec<GitPath>` (all paths of the category, not only the listed 2000). `push_category` fills them only in Uncommitted mode and when `checkable(category)`; otherwise `None`. `render_list` draws a `Checkbox` (`.checked(all)`, `.indeterminate(some && !all)` for a category) before the letter or the label; its `on_click` updates `checks` (`set` or `set_all`), calls `cx.notify()`, and stops propagation, so a click on the box does not select the row.

- [ ] **Step 3: Message box and buttons.** In Uncommitted mode, with a shown worktree whose status is ready, the list column is a `v_flex`: the list (`flex_1`), then a bottom area with border on top and padding: `Textarea` for that worktree's `TextareaState` (created on first use in `render` with `TextareaState::new(window, cx).placeholder("Commit message").auto_grow(2, 6)`), the result line for that worktree (danger color for `Err`, muted for `Ok`), and a row with `Button::new("stage")` and `Button::new("commit").primary()`. Stage is enabled when `!picked.add.is_empty()` and nothing is running; Commit when `picked.files > 0`, `!is_blank(message)` and nothing is running. While running, the running button shows its "…" label and both are disabled. `ReviewView::render` takes `window` (rename `_window`).

- [ ] **Step 4: Running the writes.** `fn write(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>)`: takes the shown worktree's root, `picked` and the message; sets `writing`; spawns with `cx.spawn_in(window, ...)`, runs `commit::stage(root, &picked.add)` or `commit::commit(root, &picked.add, &picked.commit, &message)` in `background_spawn`, then in `update_in`: clears `writing`; stores the result text for **that** root ("Staged N files.", "Committed N files (id).", or the error); after a successful commit clears **that** root's message (`set_value("", window, cx)`); refreshes the worktree with **that** root (find its index again; it may have moved).

- [ ] **Step 5: Build, lint and the full tests**

Run: `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked 2>&1 | grep -E "^test result|FAILED"`
Expected: clippy clean; `test result: ok. 140 passed` (127 + 13 new).

- [ ] **Step 6: Docs.**
  - `README.md`: Review shows the Git changes of the selected project's worktree and can stage and commit the files you check.
  - `VCR_DEVELOPMENT_PLAN.md`: the non-goal "Git writes such as stage, unstage, commit, …" keeps unstage, discard, checkout, merge and push; "Browse and Review features are read-only" becomes "Browse is read-only. Review only writes to Git when the owner clicks Stage or Commit for the files they checked."
  - `docs/compatibility.md`: Stage and Commit use the real index (reads keep the private copy); the owner's hooks, signing and user name apply; Git never prompts (no input).
  - `docs/support-matrix.md`: a row "Stage and Commit of checked files (Uncommitted mode)": verified headless (temporary repositories); GUI unverified.
  - `docs/manual-checks.md`: #68 checkboxes (a file listed twice changes both rows; category box all and some; no boxes on conflicted rows and in Branch commits), #69 Stage (unstaged, untracked and deleted files move to Staged and stay checked; "Staged 3 files."), #70 Commit (blank message keeps Commit disabled; only the checked files are in `git log -1 --stat`; an unchecked staged file stays staged; the message clears; "Committed N files (id)."; select another project while it runs: the result shows on the first worktree), #71 failures (a pre-commit hook that exits 1 shows its message and keeps the message; an `index.lock` shows Git's message).
  - `docs/progress.md`: a section "Stage and Commit in Review (2026-11-27)" with the tests table; "Next: run the manual checks #27–#71".

- [ ] **Step 7: Ask the owner to commit.** Show the test result and the manual checks that are not run. Commit only after the owner says so.
