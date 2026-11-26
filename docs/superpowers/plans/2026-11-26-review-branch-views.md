# Review Branch Views Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Review gets a three-way switch: Uncommitted (today), Branch commits (merge base → HEAD) and Branch + uncommitted (merge base → working files, untracked included), with a base branch per worktree.

**Architecture:** A new `src/review/branch.rs` runs read-only `git` commands (rev-parse, merge-base, rev-list, `diff --raw -z`) and parses them into the existing `Change` rows under two new `Category` values. `ReviewView` computes the branch outcome in the same background refresh as `git status`, and shows one mode at a time. Mode and bases persist in `WorkspaceUi`.

**Tech Stack:** Rust, GPUI + GPUI Kit, the installed `git` CLI, serde.

**Spec:** `docs/superpowers/specs/2026-11-26-review-branch-views-design.md`

## Global Constraints

- Read-only Git through `git::run` / `git_command`. VCR never writes to a repository.
- No new dependencies.
- No commit per task. The owner approves every commit (CLAUDE.md): one commit request at the end.
- No GUI automation while the owner is at the Mac. GUI checks go to `docs/manual-checks.md` as "Not run yet".
- Keep code simple; no unnecessary comments or docstrings (CLAUDE.md).
- UI copy: "Uncommitted", "Branch commits", "Branch + uncommitted", "Change base…", "N commits since <base>" ("1 commit since <base>").
- Base text: trimmed; empty means the default (`main`, then `master`); reject a leading `-`, whitespace or control characters.
- Uncommitted mode keeps its four groups unchanged (plan §8.1).

## Review Focus

1. Odd base text (`-x`, `a b`, `HEAD~1`, a tag, `origin/main`): only option-like or whitespace text is rejected; anything Git resolves works. Test: Task 2 `base_choice_and_notes`.
2. Paths with spaces, tabs or non-ASCII, and renames, in `-z` raw output: parsed as bytes, renames keep both paths. Tests: Task 1 parser test; Task 2 `every_branch_patch_in_the_fixtures_loads` over the `repo` fixture.
3. A commit or a moved base while a branch diff is shown: the list and the open diff follow the new merge base and HEAD; a diff never stays on an old merge base under the new list. Owner check: manual check #29.
4. Switching modes with a selection: the selection clears; no diff from the old mode stays under the new mode. Owner check: manual check #27.
5. Two linked worktrees with different bases: each keeps its own base and list. Test: Task 3 `review_mode_and_bases_default_and_round_trip` (two roots); owner check #28.

---

### Task 1: Raw diff parser and the two branch categories

**Files:**
- Create: `src/review/branch.rs`
- Modify: `src/review/mod.rs` (add `pub mod branch;`), `src/review/git.rs:196-223` (`Category`), `src/review/model.rs:76` (`blob` → `pub(crate)`)

**Interfaces:**
- Produces: `Category::BranchCommits`, `Category::BranchAll` (declared after `Untracked`). `label()`: "Branch commits", "Branch + uncommitted". `sides()`: `("Base", "HEAD")`, `("Base", "Working file")`.
- Produces: `pub fn parse_raw(raw: &[u8], category: Category) -> anyhow::Result<Vec<Change>>` in `branch.rs`. Input is `git diff --raw -z --no-abbrev` output; result sorted by path.

- [ ] **Step 1: Write the failing test** `parses_raw_records_with_renames_modes_submodules_and_odd_names` in `branch.rs`. Build the input from records `:<old mode> <new mode> <old id> <new id> <status>\0<path>\0` (R and C have a second path). Cover: `M` on `src/a b.txt`; `M` with `100644 → 100755` and equal ids on `run.sh`; `A` on `new\ttab.txt` (old id all zeros); `D` on `gone.txt`; `R087` from `old name.txt` to `new name.txt`; `M` with `160000` modes on `libs/sub`; `U` with zero modes and ids on `conflict.txt`. Assert, in path order: kinds `Modified`, `ModeChanged`, `Added`, `Deleted`, `Renamed { score: 87 }` (path `new name.txt`, `orig_path` `old name.txt`), `Submodule`, `Unmerged { code: "U" }`; `mode_change == Some(("100644", "100755"))` for `run.sh`; `Added` has `old_blob None`, `new_blob Some`; `Deleted` the reverse; submodule blobs `None`; every `category` equals the argument. A record cut off after the status → `Err`.
- [ ] **Step 2: Run it.** `cargo test parses_raw_records` → FAIL (`parse_raw` not defined).
- [ ] **Step 3: Implement** `parse_raw` and the `Category` additions. Kinds follow `model::kind_for`: either mode `160000` → `Submodule`; `M` with different modes and equal ids → `ModeChanged`; `T` → `TypeChanged`; `C<score>` → `Copied`. `mode_change` only when both modes are non-zero and differ. Blob ids through `model::blob`. Fix every `match` on `Category` the compiler reports (`view.rs` uses `_` arms or explicit arms; branch categories are not reachable from Uncommitted rows yet).
- [ ] **Step 4: Run it.** `cargo test parses_raw_records` → PASS; `cargo test` → all pass.

### Task 2: Branch comparisons against real repositories

**Files:**
- Modify: `tests/fixtures/make-git-fixture.sh` (new `branch` repository, before `echo "$TARGET"`), `src/review/branch.rs`, `src/review/git.rs` (share the diff flags and the patch exit/size handling with `branch.rs`; `os` → `pub(crate)`)

**Interfaces:**
- Consumes: `parse_raw`, the two categories (Task 1); `git::run`, `git::patch`, `git::Patch`.
- Produces in `branch.rs`:
  - `pub struct BranchDiff { pub base: String, pub merge_base: String, pub head: String, pub commits: usize, pub changes: Vec<Change> }` (`base` as typed or the default found; ids are full).
  - `pub enum BranchOutcome { Ready(BranchDiff), Note(String) }`
  - `pub fn check_base(name: &str) -> Result<(), String>`
  - `pub fn branch_diff(worktree: &Path, base: Option<&str>, to_working: bool, untracked: &[GitPath]) -> anyhow::Result<BranchOutcome>` (`to_working` false → `BranchCommits` rows, true → `BranchAll` rows plus one `Untracked`-kind row per `untracked` path).
  - `pub fn branch_patch(worktree: &Path, merge_base: &str, head: &str, change: &Change, limit: usize) -> anyhow::Result<Patch>`

Fixture `branch` (deterministic like the others): on `main` commit `base` with `keep.txt`, `change.txt` (`one/two/three`), `rename-me.txt` (8 lines), `delete-me.txt`. Branch `feature`: commit 1 changes line 2 of `change.txt` to `two committed`, adds `added.txt`, renames `rename-me.txt` → `renamed.txt` unchanged, deletes `delete-me.txt`; commit 2 appends `four committed`. Back on `main`, commit a change to `keep.txt`. On `feature` again, leave uncommitted: `change.txt` gets `five unstaged` (not staged), new `staged.txt` staged, new `untracked.txt` not added.

Notes (exact copy): unborn → `No commits yet.`; default base missing → `No base branch: main and master do not exist. Use Change base…`; typed base missing → `Base "<name>" not found. Use Change base…`; invalid → `Not a valid base: "<name>". Use Change base…`; no merge base → `HEAD and "<name>" have no common commit.`

- [ ] **Step 1: Write the failing tests** in `branch.rs` (fixture via `git::tests::make_fixture`):
  - `branch_commits_use_the_merge_base_not_the_base_tip`: `branch_diff(branch, None, false, &[])` → `Ready`, `base == "main"`, `commits == 2`; rows exactly `added.txt` Added, `change.txt` Modified, `delete-me.txt` Deleted, `renamed.txt` `Renamed { score: 100 }` from `rename-me.txt`; no `keep.txt`, `staged.txt`, `untracked.txt`. The `change.txt` patch has `+two committed` and `+four committed`, and no `five unstaged`.
  - `branch_all_compares_the_merge_base_with_working_files`: `to_working = true` with `untracked = [untracked.txt]` → the rows above plus `staged.txt` Added and `untracked.txt` Untracked, all `BranchAll`; no `keep.txt`. Patches: `change.txt` has `+five unstaged`; `untracked.txt` has `+not added`.
  - `base_choice_and_notes`: on `branch`, `Some("feature")` → `Ready`, `commits == 0`, no rows; `Some("HEAD~1")` → `commits == 1`; `Some("nope")` → `Note` containing `not found`; `Some("-x")` and `Some("a b")` → `Note` starting `Not a valid base`; `Some("  ")` → same as `None`. `unborn` → `Note("No commits yet.")`. `repo` with `None` → `Ready`, `base == "main"`, `commits == 0`, no rows.
  - `master_is_the_fallback_and_unrelated_history_is_a_note`: a temp repo made with `git -c init.defaultBranch=master` and one commit → `base == "master"`; after an orphan branch with its own commit → `Note` containing `no common commit`.
  - `every_branch_patch_in_the_fixtures_loads`: for `repo` (`to_working = true`, with its untracked paths) and `branch` (both modes), every row except `Unmerged` gets `Ok` from `branch_patch`, and every non-empty text parses with `DiffFile::parse`.
- [ ] **Step 2: Run them.** `cargo test review::branch` → FAIL (functions missing).
- [ ] **Step 3: Implement.** `git rev-parse --verify --quiet <rev>^{commit}` resolves HEAD and the base (validate with `check_base` first); `git merge-base <base> <head>` (exit 1 → the no-common-commit note); `git rev-list --count <mb>..<head>`; `git diff --raw -z --no-abbrev --find-renames <mb> [<head>]`. `branch_patch`: an `Untracked`-kind row → `git::patch(.., Category::Untracked, ..)`; `BranchCommits` → `git diff <flags> <mb> <head> -- <path> [<orig>]`; `BranchAll` → `git diff <flags> <mb> -- <path> [<orig>]`, with the same flags and limits as `git::patch`.
- [ ] **Step 4: Run them.** `cargo test review::branch` → PASS; `cargo test` → all pass.

### Task 3: Persisted mode and bases

**Files:**
- Modify: `src/workspace/model.rs:166-212` (`WorkspaceUi`, its `Default`, tests)

**Interfaces:**
- Produces: `#[serde(rename_all = "snake_case")] pub enum ReviewMode { #[default] Uncommitted, BranchCommits, BranchAll }` (`Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize`); `WorkspaceUi.review_mode: ReviewMode` and `WorkspaceUi.review_base: BTreeMap<PathBuf, String>` (key: worktree root), both `#[serde(default)]`.

- [ ] **Step 1: Write the failing test** `review_mode_and_bases_default_and_round_trip`: a workspace JSON with a `ui` object that has neither field loads with `ReviewMode::Uncommitted` and an empty map; with `BranchAll` and bases `/w/a → origin/main`, `/w/b → develop` it serializes with `"review_mode": "branch_all"` and round-trips equal.
- [ ] **Step 2: Run it.** `cargo test review_mode_and_bases` → FAIL (compile error).
- [ ] **Step 3: Implement** the enum and fields.
- [ ] **Step 4: Run it.** `cargo test review_mode_and_bases` → PASS.

### Task 4: Open in Browse for every category

**Files:**
- Modify: `src/browse/document.rs:12-16,82-92` (`GitRev::Base`, label `(base)`), `src/browse/mod.rs:1450-1454` (header text `merge base`), `src/review/view.rs:520-588`

**Interfaces:**
- Consumes: the categories (Task 1).
- Produces: `GitRev::Base`; `fn browse_target(worktree: &Path, change: &Change, side: DiffSide) -> Option<DocUri>` in `view.rs`, used by `open_in_browse`.

| Category | New side (`Modified`) | Old side (`Original`) |
| --- | --- | --- |
| Unstaged, Untracked, Conflicted | working file | Index snapshot of `old_blob` |
| Staged | Index snapshot of `new_blob` | HEAD snapshot of `old_blob` |
| BranchCommits | HEAD snapshot of `new_blob` | Base snapshot of `old_blob` |
| BranchAll | working file | Base snapshot of `old_blob` |

Old-side snapshots use `orig_path` when present. A `Deleted` row has no new side (`None`) in every category; a missing blob gives `None`.

- [ ] **Step 1: Write the failing test** `browse_target_maps_each_category_and_side`: one assertion per table cell (`DocUri::File(worktree.join(path))` or `DocUri::Git { rev, path, blob }`), plus the rename (old side uses `orig_path`), a `Deleted` new side → `None`, an `Added` old side → `None`. Add `DocUri::Git { rev: GitRev::Base, .. }.file_name() == "A.java (base)"` in `document.rs` tests.
- [ ] **Step 2: Run it.** `cargo test browse_target_maps` → FAIL.
- [ ] **Step 3: Implement** `GitRev::Base`, both labels and `browse_target`; `open_in_browse` keeps its notification when the target is `None`.
- [ ] **Step 4: Run it.** `cargo test browse_target_maps` and `cargo test` → PASS.

### Task 5: The switch, branch rows and Change base

**Files:**
- Modify: `src/review/view.rs`

**Interfaces:**
- Consumes: `BranchOutcome`, `BranchDiff`, `branch_diff`, `branch_patch`, `check_base` (Task 2); `ReviewMode`, `review_mode`, `review_base` (Task 3); `browse_target` (Task 4).
- Produces: `fn commits_since(n: usize, base: &str) -> String`; `WorktreeReview.branch: Load<BranchOutcome>`; `Row::Base { worktree: PathBuf, text: String, tone: Tone }`.

Behaviour:
- Header, before the worktree filter: buttons `Uncommitted`, `Branch commits`, `Branch + uncommitted`; the active one `primary`, the others `ghost`. A click saves `review_mode` (`mark_dirty`), clears the selection, sets every worktree's `branch` to `Loading` and refreshes all.
- `refresh` reads the mode and the worktree's base before it spawns. In a branch mode the background task runs `branch_diff` after `git status` and passes the status's untracked paths. Uncommitted mode runs no branch commands.
- Rows in a branch mode, per worktree, after the worktree and path rows: status failure as today; `Loading` → `Reading branch…`; `Failed` → danger note with Retry; `Note` → `Row::Base` (warning tone); `Ready` → `Row::Base` with `commits_since(..)`, then `No commits since <base>.` (Branch commits) or `No changes since <base>.` (Branch + uncommitted) when empty, else a `Category` row and the change rows with the `MAX_ROWS_PER_CATEGORY` cap and note.
- `Row::Base` shows its text and a `Change base…` button. The dialog: title `Base Branch`; one `Input` prefilled with the saved base (empty when none); a line `Empty uses main, then master. A branch, tag or commit works, for example origin/main.`; OK button `Use Base`. OK: trimmed empty removes the entry, other text is saved as typed (`branch_diff` reports invalid text); `mark_dirty`; refresh that worktree. Focus the field after `open_dialog`.
- `revalidate_selection` and `load_preview` find the selected row in the branch list for the two branch categories; `load_preview` calls `branch_patch` with that worktree's `merge_base` and `head`.

- [ ] **Step 1: Write the failing test** `commits_since_counts_and_pluralises`: `(0, "main")` → `0 commits since main`; `(1, "main")` → `1 commit since main`; `(3, "origin/main")` → `3 commits since origin/main`.
- [ ] **Step 2: Run it.** `cargo test commits_since` → FAIL.
- [ ] **Step 3: Implement** the behaviour above.
- [ ] **Step 4: Verify.** `cargo test` → all pass; `cargo clippy --workspace --all-targets --locked -- -D warnings` → clean; `cargo build --release` → builds.

### Task 6: Fixture workspace and docs

**Files:**
- Modify: `tests/fixtures/make-test-workspace.sh` (add `project("branch", f"{fx}/branch")` after `conflict`), `docs/manual-checks.md`, `docs/support-matrix.md`, `docs/progress.md`

- [ ] **Step 1:** `manual-checks.md`: checks #27–#30 with status "Not run yet": #27 the switch, persistence after reopen, and the selection clearing; #28 Branch commits and Branch + uncommitted on the `branch` fixture (no `keep.txt`, 2 commits, staged and untracked files only in the second) and a different base per linked worktree; #29 a commit in the Terminal while Branch commits is shown updates the list and the open diff; #30 Change base (`HEAD~1`, an invalid name, empty) and Open in Browse on base, HEAD and working sides.
- [ ] **Step 2:** `support-matrix.md`: Review rows for the two branch views (Verified headless; GUI unverified). `progress.md`: a "Review branch views" section with the tests, and an updated "Next".
- [ ] **Step 3: Verify.** `F=$(mktemp -d) && tests/fixtures/make-test-workspace.sh "$F" && git -C "$F/fx/branch" log --oneline --all | wc -l` → `4`; `cargo fmt --all -- --check` → clean; `cargo test` → all pass.
- [ ] **Step 4:** Ask the owner to approve one commit of the whole change.
