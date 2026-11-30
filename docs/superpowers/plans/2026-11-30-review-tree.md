# Review Tree Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tree toggle in Review opens a right-side panel with Git's text graph of HEAD and the local branches; a click shows one commit's files and diffs; a right-click offers Use as Base and Copy Commit Id.

**Architecture:** A new `src/review/history.rs` reads `git log --graph` and one commit's raw diff. `branch.rs` gets the merge-base lookup out of `branch_diff` so the tree can mark the base. A new `Category::Commit` reuses the two-commit patch path (`branch_patch`) with Parent → Commit sides. `view.rs` holds the tree and the shown commit, renders the third panel and handles the menu actions.

**Tech Stack:** Rust 2024, GPUI via gpui-kit 0.11 (`uniform_list`, `h_resizable`, `NativeMenu`), the `git` CLI through `review::git::run`.

**Spec:** `docs/superpowers/specs/2026-11-30-review-tree-design.md`

## Global Constraints

- Read-only Git: no command that writes to `.git` or the worktree.
- `git log --graph --date-order -n 501 --format=%x1f%H%x1f%h%x1f%D%x1f%s%x1f%an%x1f%ar HEAD --branches --`; at most 500 commits shown; more → the line "Showing the newest 500 commits."
- A merge commit's files: against its first parent; a root commit: against the empty tree.
- UI state in `projects.json` `ui`: `review_tree: bool` (default false), `review_tree_width: f32` (default 360, range 220–700).
- Menu items: "Use as Base" (saves the full id as the worktree's base, switches to Branch commits), "Copy Commit Id" (full id).
- Notes: "The selected project is not in a Git worktree.", "No commits yet.", or Git's error text.
- No commit per task: the owner commits at the end (CLAUDE.md: ask first).

## Review Focus

1. A history with thousands of commits and many branches: the load runs in the background, the list shows 500 and the cut note; scrolling stays smooth (`uniform_list`). Test in Task 1 (cut).
2. Unborn HEAD, detached HEAD, a folder without Git: a note or a tree without a branch name, never an error dialog. Tests in Tasks 1–2.
3. Subjects and ref names with spaces, Unicode or `\x1f`-free odd characters, very long lines: fields split only at `\x1f`; rows truncate. Test in Task 1.
4. A shown commit while the worktree changes (a new commit, a checkout): the tree reloads; the shown commit stays shown while its id still exists in Git (its files do not change). Covered by Task 4's design (shown commit keyed by id).
5. Use as Base on a commit outside HEAD's history (another branch's tip): Branch commits compares the merge base with HEAD, and the base mark moves to that merge base. Test in Task 2.

---

### Task 1: Read the history

**Files:** Create `src/review/history.rs` (and `pub mod history;` in `src/review/mod.rs`).

**Interfaces — produces:**
- `pub const HISTORY_LIMIT: usize = 500;`
- `pub struct TreeCommit { pub id: String, pub short: String, pub refs: String, pub subject: String, pub author: String, pub when: String }` (Clone, Debug, PartialEq)
- `pub struct TreeLine { pub graph: String, pub commit: Option<TreeCommit> }` (Clone, Debug, PartialEq)
- `pub struct History { pub lines: Vec<TreeLine>, pub cut: bool, pub base_mark: Option<String> }`
- `pub enum HistoryOutcome { Ready(History), Note(String) }`
- `pub fn parse_history(text: &str, limit: usize) -> (Vec<TreeLine>, bool)` — a line with `\x1f` is a commit line: `graph` is the text before the first `\x1f`, the six fields follow; any other line is graph-only. After `limit` commit lines, the rest is dropped and the flag is true.
- `pub fn load_history(worktree: &Path, base: Option<&str>, limit: usize) -> Result<HistoryOutcome>` — `Note("No commits yet.")` when HEAD does not resolve; else runs the Global Constraints command with `-n limit+1`; `base_mark` comes from Task 2 (set it to `None` in this task).

- [ ] **Step 1: Failing tests** in `history.rs`:
  - `the_text_graph_splits_into_lines_and_commits`: input `"* \x1fAAA\x1faaa\x1fHEAD -> feature\x1fAdd x\x1fAnn\x1f2 days ago\n| * \x1fBBB\x1fbbb\x1fmain\x1fFix: a, b\x1fBo\x1f3 days ago\n|/\n* \x1fCCC\x1fccc\x1f\x1fInitial\x1fCy\x1f4 days ago\n"` with limit 10 → 4 lines; line 0 graph `"* "`, id `AAA`, refs `HEAD -> feature`, subject `Add x`; line 2 graph `"|/"` and no commit; flag false.
  - `the_text_graph_stops_after_the_limit`: same input, limit 2 → lines up to and including `bbb`'s line, plus no later commit line; flag true.
  - `the_history_of_the_branch_fixture_shows_the_split` (uses `crate::review::git::tests::make_fixture`): `load_history(fx/branch, None, 500)` → `Ready`; the commit subjects in order are `feature 2`, `feature 1`, `main moves on`, `base` (date order may put `main moves on` first; assert the set and that `base` is last); some line has `refs` containing `HEAD -> feature`; some line has no commit (the split); `fx/unborn` → `Note("No commits yet.")`.
- [ ] **Step 2:** `cargo test --bin rad review::history` — compile error (module missing).
- [ ] **Step 3:** Implement the interfaces. Run git with `review::git::run` (limit 16 MB) and `branch::resolve(worktree, "HEAD")` for the unborn check. Git's error text → `Err` with that text.
- [ ] **Step 4:** Same command — PASS.

### Task 2: The base mark

**Files:** Modify `src/review/branch.rs` (extract), `src/review/history.rs` (use).

**Interfaces — produces:** `pub fn find_merge_base(worktree: &Path, base: Option<&str>) -> Result<Result<MergeBase, String>>` with `pub struct MergeBase { pub base: String, pub merge_base: String, pub head: String }`; the inner `Err` is the same note text `branch_diff` shows today ("No commits yet.", "Not a valid base…", "Base … not found…", "No base branch…", "HEAD and … have no common commit."). `branch_diff` calls it (no behavior change). `load_history` sets `base_mark` to `merge_base` when it is `Ok(Ok(_))`.

- [ ] **Step 1: Failing test** in `branch.rs`: `the_merge_base_is_found_for_a_saved_or_default_base` — on `fx/branch`: `None` → base `main`, merge base = `git rev-parse base-commit` (the commit with subject `base`); `Some("<id of 'main moves on'>")` → the same merge base (another branch's tip); `Some("-x")` → `Err` note starting `Not a valid base`. In `history.rs`, extend the fixture test: `base_mark` is the id of `base`.
- [ ] **Step 2:** `cargo test --bin rad review::` — compile error.
- [ ] **Step 3:** Extract and use. All existing branch tests stay green.
- [ ] **Step 4:** `cargo test --bin rad review::` — PASS.

### Task 3: One commit's files

**Files:** Modify `src/review/git.rs` (`Category::Commit`: label "Commit", sides `("Parent", "Commit")`, patch path), `src/review/history.rs`, `src/browse/document.rs` and `src/browse/mod.rs` (`GitRev::Commit` "commit", `GitRev::Parent` "parent commit"), `src/review/view.rs` (`is_branch` covers `Commit`; `browse_target`: Commit → `GitRev::Commit` new side, `GitRev::Parent` original side).

**Interfaces — produces:** `pub struct CommitChanges { pub parent: String, pub changes: Arc<[Change]> }` and `pub fn commit_changes(worktree: &Path, commit: &str) -> Result<CommitChanges>` — parent = `rev-parse --verify --quiet <commit>^1^{commit}`, else the empty tree id (`hash-object -t tree --stdin`, as `message::base` does); `git diff --raw -z --no-abbrev --find-renames --ignore-submodules=none <parent> <commit>` → `branch::parse_raw`, each change's category set to `Category::Commit`. The diff of a row uses `branch::branch_patch(worktree, &parent, commit, change, limit)`.

- [ ] **Step 1: Failing tests:**
  - `a_commit_shows_its_files_against_its_parent` (fixture `fx/branch`): the `feature 1` commit has `change.txt` Modified, `added.txt` Added, `renamed.txt` Renamed from `rename-me.txt`, `delete-me.txt` Deleted, all `Category::Commit`; the `base` commit (root) has every file Added.
  - In `view.rs` `browse_target_maps_each_category_and_side`: add `Category::Commit` → Modified side `GitRev::Commit` with `new_blob`, Original side `GitRev::Parent` with `old_blob`.
- [ ] **Step 2:** `cargo test --bin rad review::` — compile error.
- [ ] **Step 3:** Implement; every `match` on `Category` and `GitRev` gets its arm.
- [ ] **Step 4:** `cargo test --bin rad` — PASS.

### Task 4: The Tree panel in Review

**Files:** Modify `src/projects/model.rs` (`review_tree`, `review_tree_width` + defaults), `src/review/view.rs`, `src/app/mod.rs` only if the menu actions live there (else in `view.rs`, `namespace = review`).

**Interfaces — consumes:** Tasks 1–3. **Produces (in `view.rs`):** actions `UseAsBase { worktree: PathBuf, id: String }` and `CopyCommitId { id: String }` (`#[action(namespace = review, no_json)]`); `ReviewView` fields `tree: Option<TreeState>` (worktree root, `Load<HistoryOutcome>`, task) and `shown_commit: Option<ShownCommit>` (worktree, id, short id + subject, `Load<CommitChanges>`, task).

- [ ] **Step 1: Failing test** in `projects/model.rs`: `the_tree_toggle_and_width_are_saved` — `UiState` from `{}` has `review_tree == false` and `review_tree_width == 360.0`; a round trip keeps `true` and `420.0`.
- [ ] **Step 2:** `cargo test --bin rad projects::model` — compile error.
- [ ] **Step 3: Implement** (UI, no GPUI tests here; manual check #82 covers it):
  - Header: "Tree" button (`IconName::GitBranch`) before Refresh; `primary` when open; click toggles `review_tree`, saves, loads the tree. Mode buttons are not filled while `shown_commit` is set.
  - Layout: a third `resizable_panel` (`.size(review_tree_width).size_range(220..700).fixed()`, panel background) when open; `on_resize` saves `sizes[2]`.
  - Panel: a note row for `Note`/`Failed`/first `Loading`; otherwise a `uniform_list` of lines in the code font: graph text (muted), then for commits the short id, refs (accent color), subject (truncate) and `author · when` (muted); the base mark as a small "base" label on `base_mark`'s line; the shown commit's line highlighted; the cut note last.
  - Click a commit line: `shown_commit` = that commit, loads `commit_changes` in the background; `list_rows` shows a header row (short id + subject) and the `Category::Commit` rows (no checkboxes: `checkable` is false for Commit) instead of the mode's rows; no commit box; `load_preview` uses `(parent, id)` for `Category::Commit`.
  - Right-click a commit line: `NativeMenu` with "Use as Base" → `set_base(worktree, id)`, `set_mode(BranchCommits)`, clear `shown_commit`; "Copy Commit Id" → clipboard.
  - Clear `shown_commit` on `set_mode` and when the selected project changes to another worktree.
  - Reload the tree (keep the old one on screen) when it opens, when the shown worktree changes, in `refresh_all`, and in `refresh(root)` for the shown worktree (Git changes arrive there).
- [ ] **Step 4:** `cargo test` (all), `cargo clippy --all-targets`, `cargo fmt --check` — all clean.

### Task 5: Docs

**Files:** `docs/progress.md` (section with the tests), `docs/manual-checks.md` (new check #82: open Tree on `branch`; graph shows the split, `HEAD -> feature`, `main`, the base mark on `base`; click `feature 1` → its four files, diffs Parent → Commit, Open in Browse opens the commit's file; Use as Base on `main moves on` → Branch commits with that base; Copy Commit Id; toggle and width kept after restart; `unborn` → "No commits yet."), `docs/setup.md` (one line under Review if there is a Review section, else in progress only).

- [ ] **Step 1:** Write the docs.
- [ ] **Step 2:** Ask the owner before committing.
