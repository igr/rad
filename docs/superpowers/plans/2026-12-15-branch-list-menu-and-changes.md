# Branch List Menu, Delete Branch and Branch Changes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Review's branch list, a click shows the branch's changes since the base on the left and keeps the list open, and a right-click menu offers Checkout, Show in Tree, Use as Base, Copy Branch Name, Open on GitHub and Delete Branch….

**Architecture:** A new row category, `Category::Branch`, holds a branch's files against the merge base with Review's base; `branch::branch_changes` reads them for any ref without a checkout. The view keeps them in `ShownBranch`, next to `ShownCommit`: both replace the mode's list, and `leave_shown` goes back. The menu's items come from the pure `branch_items`; Delete counts the branch's own commits (`push::own_commits`), asks, and runs `push::delete_branch` as a `RemoteAction`.

**Tech Stack:** Rust, GPUI, gpui-component 0.11.0 (`gpui_kit`), Git.

**Spec:** `docs/superpowers/specs/2026-12-15-branch-list-menu-and-changes-design.md`

## Global Constraints

- Menu labels, exactly and in this order: "Checkout <name>" (`checkout_label`), "Show in Tree", "Use as Base", "Copy Branch Name", "Open on GitHub" (origin's rows on GitHub only), a separator, "Delete Branch…" (local rows only). The first row has no menu.
- Checkout and Delete Branch… are off for the checked-out branch and while a Git action runs.
- The dialog: title "Delete Branch <name>?", buttons "Cancel" and "Delete Branch". Its text, exactly: "No commit is lost: all commits of <name> are also on another branch or under a tag." / "1 commit is only on <name>. Deleting the branch loses it." / "<n> commits are only on <name>. Deleting the branch loses them."
- The popup, exactly: "Deleted <name> (was <short id>)."
- The new group of rows: label "Branch", sides "Base" → "Branch". Notes: "The branch is gone.", "<title> and \"<base>\" have no common commit.", and the existing notes of a comparison ("No commits since <base>." …).
- A click or Enter in the branch list never leaves the list. Esc and Tree show the graph, as before.
- Delete runs in the worktree of the row, not in the worktree that shows when the dialog closes.
- No GPUI view tests: pure functions get unit tests, GUI behavior goes to `docs/manual-checks.md`.
- The owner commits; ask first. So no task commits: the changes stay in the working tree of the branch `review-branch-list-menu`.

## Review Focus

- Delete while another project is selected before the dialog closes: the branch of the row's worktree goes, no other. GPUI only: manual check #260.
- A branch that another worktree has checked out: Git refuses, and its message shows. Test for this worktree's own checked-out branch: Task 1; another worktree: #260.
- The shown branch is deleted, or a fetch prunes it: the mode's list comes back, and the Tree shows HEAD and the local branches. GPUI only: #258, #260.
- A name with a slash (`feature/x`): `--exclude` in `own_commits`, `git branch -D`, the GitHub page. Tests: Task 1.
- No base (neither main nor master) while a branch shows: the note names Choose base…, and the base button is in the top row to click. Test for the note's row: Task 3 (`a_comparison_says_why_it_has_no_rows`); GPUI part: #258.

---

### Task 1: Git: delete a branch, count its own commits, its GitHub page

**Files:**
- Modify: `src/review/push.rs` (after `new_branch`; `branch_url` after `commit_url`; tests at the end of the tests module)

**Interfaces:**
- Produces: `pub fn own_commits(worktree: &Path, name: &str) -> Result<usize>`; `pub fn delete_branch(worktree: &Path, name: &str) -> Result<String>`; `pub fn branch_url(web: &str, name: &str) -> String`. `name` is a local branch's name without `refs/heads/`.

- [ ] **Step 1: Write the failing tests**

```rust
/// A new branch `name` at HEAD with `n` commits of its own; HEAD goes back to its branch.
fn branch_with_commits(root: &Path, name: &str, n: usize) {
    let back = branch(root);
    git_ok(root, &["switch", "-qc", name]);
    for i in 0..n {
        let file = format!("{}-{i}.txt", name.replace('/', "-"));
        std::fs::write(root.join(&file), "x\n").unwrap();
        git_ok(root, &["add", &file]);
        git_ok(root, &["commit", "-qm", &format!("{name} {i}")]);
    }
    git_ok(root, &["switch", "-q", &back]);
}

#[test]
fn own_commits_are_the_ones_no_other_branch_or_tag_has() {
    let (_dir, root) = repo();
    branch_with_commits(&root, "feature/x", 2);
    assert_eq!(own_commits(&root, "feature/x").unwrap(), 2);
    git_ok(&root, &["branch", "keep", "feature/x~1"]);
    assert_eq!(own_commits(&root, "feature/x").unwrap(), 1);
    git_ok(&root, &["tag", "v1", "feature/x"]);
    assert_eq!(own_commits(&root, "feature/x").unwrap(), 0);
}

#[test]
fn commits_that_origin_has_are_not_a_branchs_own() {
    let (_dir, root) = repo();
    add_origin(&root);
    branch_with_commits(&root, "pushed", 1);
    assert_eq!(own_commits(&root, "pushed").unwrap(), 1);
    git_ok(&root, &["push", "-q", "origin", "pushed"]);
    assert_eq!(own_commits(&root, "pushed").unwrap(), 0);
}

#[test]
fn delete_branch_deletes_an_unmerged_branch_and_says_where_it_was() {
    let (_dir, root) = repo();
    branch_with_commits(&root, "feature/x", 1);
    let short = git_ok(&root, &["rev-parse", "--short", "feature/x"]);
    let text = delete_branch(&root, "feature/x").unwrap();
    assert_eq!(text, format!("Deleted feature/x (was {}).", short.trim()));
    assert!(git_fails(&root, &["rev-parse", "--verify", "-q", "refs/heads/feature/x"]));
}

#[test]
fn git_refuses_to_delete_the_checked_out_branch() {
    let (_dir, root) = repo();
    let b = branch(&root);
    let err = format!("{:#}", delete_branch(&root, &b).unwrap_err());
    assert!(err.contains(&b), "{err}");
    assert_eq!(branch(&root), b);
    let none = format!("{:#}", delete_branch(&root, "no-such").unwrap_err());
    assert_eq!(none, "There is no local branch named no-such.");
}

#[test]
fn a_branch_has_its_page_on_github() {
    assert_eq!(
        branch_url("https://github.com/o/r", "feature/x y"),
        "https://github.com/o/r/tree/feature/x%20y"
    );
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked review::push 2>&1 | tail -20`
Expected: does not compile: `own_commits`, `delete_branch`, `branch_url` not found.

- [ ] **Step 3: Implement the three functions**

- `own_commits`: `git rev-list --count refs/heads/<name> --not --exclude=<name> --branches --remotes --tags`, parsed as a number.
- `delete_branch`: `git rev-parse --verify --quiet --short refs/heads/<name>` first (not 0: "There is no local branch named <name>."), then `git branch -D -- <name>` with `.ok()?`, then the popup text.
- `branch_url`: `{web}/tree/{percent_encode(name)}`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --locked review::push 2>&1 | tail -8`
Expected: all pass.

---

### Task 2: Git: a branch's changes since the base

**Files:**
- Modify: `src/review/git.rs` (`Category`, `label`, `sides`, `patch`)
- Modify: `src/review/branch.rs` (`find_merge_base`, `branch_diff`; new `branch_changes`; tests)
- Modify: `src/review/view.rs` (`two_commits`, `browse_target`, and every `match` on `Category` that the compiler names; the test `browse_target_maps_each_category_and_side`)
- Modify: any other file with an exhaustive `match` on `Category` that the compiler names.

**Interfaces:**
- Produces: `Category::Branch` (label "Branch", sides ("Base", "Branch")); `pub fn branch_changes(worktree: &Path, base: Option<&str>, name: &str) -> Result<BranchOutcome>`, `name` a full ref name; its rows have `Category::Branch`, and `BranchDiff::head` is the branch's commit.
- `browse_target` for `Category::Branch`: the new side is `GitRev::Commit`, the old side `GitRev::Base`.

- [ ] **Step 1: Write the failing tests** (`src/review/branch.rs`)

```rust
#[test]
fn a_branch_is_compared_with_the_base_without_a_checkout() {
    let (_dir, fx) = make_fixture();
    let root = fx.join("branch");
    let head = ready(branch_diff(&root, None).unwrap());
    let d = ready(branch_changes(&root, None, "refs/heads/feature").unwrap());
    assert_eq!((d.base.as_str(), d.commits), ("main", 2));
    assert_eq!((&d.merge_base, &d.head), (&head.merge_base, &head.head));
    assert_eq!(rows(&d), rows(&head));
    assert!(d.changes.iter().all(|c| c.category == Category::Branch));
    assert!(patch_text(&root, &d, "change.txt").contains("+four committed"));
    // The base's own branch has nothing since the base.
    let main = ready(branch_changes(&root, None, "refs/heads/main").unwrap());
    assert_eq!(main.commits, 0);
    assert!(main.changes.is_empty());
    // Another branch than HEAD's: what main has since the two split.
    let other = ready(branch_changes(&root, Some("feature"), "refs/heads/main").unwrap());
    assert_eq!((other.base.as_str(), other.commits), ("feature", 1));
    assert_eq!(other.merge_base, head.merge_base);
    assert_eq!(rows(&other), [("keep.txt".to_string(), ChangeKind::Modified)]);
}

#[test]
fn a_branch_that_is_gone_or_unrelated_gives_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    git_isolated(&root, &["-c", "init.defaultBranch=master", "init", "-q"]);
    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    git_isolated(&root, &["add", "a.txt"]);
    git_isolated(&root, &["commit", "-qm", "a"]);
    git_isolated(&root, &["checkout", "-q", "--orphan", "other"]);
    git_isolated(&root, &["commit", "-qm", "other"]);
    git_isolated(&root, &["checkout", "-q", "master"]);
    let note_of = |name: &str| note(branch_changes(&root, None, name).unwrap());
    assert_eq!(note_of("refs/heads/gone"), "The branch is gone.");
    assert_eq!(note_of("refs/remotes/origin/x"), "The branch is gone.");
    assert_eq!(
        note_of("refs/heads/other"),
        "other and \"master\" have no common commit."
    );
}
```

In `src/review/view.rs`, add to `browse_target_maps_each_category_and_side` a `Category::Branch` change whose sides are `GitRev::Commit` (new) and `GitRev::Base` (old), in the style of that test's `Category::Commit` case.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked review::branch 2>&1 | tail -20`
Expected: does not compile: `branch_changes` and `Category::Branch` not found.

- [ ] **Step 3: Implement**

- `Category::Branch` after `Commit`, documented "One branch against its merge base with the base (the branch list)."; `git::patch` bails for it as for the other two-commit categories.
- In `branch.rs`, split `find_merge_base` so that the tip is a parameter: the HEAD form keeps its signature and its notes ("No commits yet.", "HEAD and …"); the branch form resolves `name` ("The branch is gone." when it does not) and names the branch by its short title (`refs/heads/` or `refs/remotes/` taken off) in the no-common-commit note. `branch_diff` and `branch_changes` share the count and the diff; `branch_changes` sets `Category::Branch` on its rows.
- `two_commits` includes `Category::Branch`; `browse_target` as the Interfaces say.

- [ ] **Step 4: Run the tests**

Run: `cargo test --locked review:: 2>&1 | tail -8`
Expected: all pass.

---

### Task 3: View: a click shows the branch on the left

**Files:**
- Modify: `src/review/view.rs`

**Interfaces:**
- Consumes: `branch::branch_changes`, `Category::Branch` (Task 2).
- Produces (used by Task 4): `ReviewView::leave_shown(&mut self, cx)` (the old `leave_commit`, for a commit or a branch); `ReviewView::show_branch(&mut self, worktree: PathBuf, name: String, cx)`; `ReviewView::shown_branch: Option<ShownBranch>`; `ReviewView::pick_branch(&mut self, pick: TreePick, cx)`.

- [ ] **Step 1: Write the failing tests** (pure functions)

```rust
fn diff_of(changes: Vec<Change>, commits: usize) -> Load<BranchOutcome> {
    Load::Ready(BranchOutcome::Ready(branch::BranchDiff {
        base: "main".into(),
        merge_base: "a".repeat(40),
        head: "b".repeat(40),
        commits,
        changes: changes.into(),
    }))
}

#[test]
fn a_comparison_says_why_it_has_no_rows() {
    let note = |b: &Load<BranchOutcome>| comparison_note(b).map(|(text, tone)| (text, tone));
    assert_eq!(note(&Load::Loading), Some(("Reading branch…".into(), Tone::Muted)));
    assert_eq!(
        note(&Load::Failed("boom".into())),
        Some(("Branch comparison failed: boom".into(), Tone::Danger))
    );
    assert_eq!(
        note(&Load::Ready(BranchOutcome::Note("The branch is gone.".into()))),
        Some(("The branch is gone.".into(), Tone::Warning))
    );
    assert_eq!(note(&diff_of(Vec::new(), 0)), Some(("No commits since main.".into(), Tone::Muted)));
    assert_eq!(note(&diff_of(Vec::new(), 2)), Some(("No changes since main.".into(), Tone::Muted)));
    let change = picture_change(Category::Branch, ChangeKind::Modified);
    assert_eq!(note(&diff_of(vec![change], 1)), None);
}

#[test]
fn a_loaded_comparison_gives_its_rows_and_its_two_commits() {
    let change = picture_change(Category::Branch, ChangeKind::Modified);
    let ready = diff_of(vec![change], 1);
    assert_eq!(ready.rows().map(<[Change]>::len), Some(1));
    assert_eq!(ready.range(), Some(("a".repeat(40), "b".repeat(40))));
    let loading: Load<BranchOutcome> = Load::Loading;
    assert_eq!(loading.rows().map(<[Change]>::len), None);
    assert_eq!(loading.range(), None);
    let gone = Load::Ready(BranchOutcome::Note("The branch is gone.".into()));
    assert_eq!(gone.rows().map(<[Change]>::len), Some(0));
    assert_eq!(gone.range(), None);
}

#[test]
fn a_shown_branch_has_the_badge_of_its_kind() {
    assert_eq!(branch_badge("refs/heads/feature/x"), ("feature/x".to_string(), RefKind::Branch));
    assert_eq!(
        branch_badge("refs/remotes/origin/pr-1"),
        ("origin/pr-1".to_string(), RefKind::Remote)
    );
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked review::view 2>&1 | tail -20`
Expected: does not compile: `comparison_note`, `Load::rows`, `Load::range`, `branch_badge` not found.

- [ ] **Step 3: Implement the pure parts**

- `impl Load<BranchOutcome> { fn range(&self) -> Option<(String, String)>; fn rows(&self) -> Option<&[Change]> }` (`None` while loading; no rows for a note or a failure). `WorktreeReview::branch_range` and `list_for` use them.
- `fn comparison_note(branch: &Load<BranchOutcome>) -> Option<(String, Tone)>` with the texts of today's `push_branch`; `Tone` gets `Debug, PartialEq`.
- `fn branch_badge(name: &str) -> (String, RefKind)`: the title of `pick_title`, `RefKind::Branch` for `refs/heads/`, else `RefKind::Remote`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --locked review::view 2>&1 | tail -8`
Expected: all pass.

- [ ] **Step 5: Wire the view** (no unit test: GPUI; manual check #258)

- `struct ShownBranch { worktree: PathBuf, name: String, diff: Load<BranchOutcome>, _task: Option<Task<()>> }` and the field `shown_branch: Option<ShownBranch>`.
- `show_branch`: clears the shown commit; a new branch clears the selection and starts at `Load::Loading`, the same branch keeps its rows until the new ones are read; reads `branch::branch_changes` with the worktree's `review_base` in the background; on arrival revalidates a selected `Category::Branch` row.
- `reload_shown_branch`: from `refresh_all`, from `FsChanged` that touches the Git folders of its worktree, and from `base_changed` (which also clears a selected Branch row and starts at Loading).
- `leave_commit` becomes `leave_shown` (both kinds; clears a selected Commit or Branch row). `show_commit` drops the shown branch. `sync_tree` leaves a branch of another worktree. `load_branches` leaves a shown branch that the lists no longer have.
- `pick_branch`: `pick_tree`, then `show_branch` for a branch or `leave_shown` for the first row. The branch list's `Confirm` calls it and no longer calls `show_branches(false)`.
- `list_rows`: a shown branch's rows through `push_branch`, which now takes the worktree's root, the comparison and the category. `load_preview` takes the range of `Category::Branch` from the shown branch. `revalidate_selection` reads a Branch row's list from the shown branch; a status refresh does not revalidate a Branch row.
- `fn shows_snapshot(&self) -> bool`: a commit or a branch shows; the mode buttons, `can_commit_now` and `render_commit_box` use it.
- `render_branch_block`: above the list, as the commit details are: the badge of `branch_badge` and `commits_since` of a loaded comparison.
- The base button: from the shown branch's comparison while one shows (in either mode), else as today.

- [ ] **Step 6: Build and run the tests**

Run: `cargo test --locked review:: 2>&1 | tail -8`
Expected: all pass, no warnings.

---

### Task 4: View: the right-click menu and Delete Branch…

**Files:**
- Modify: `src/review/view.rs`

**Interfaces:**
- Consumes: `push::own_commits`, `push::delete_branch`, `push::branch_url` (Task 1); `leave_shown`, `pick_tree`, `show_branches` (Task 3 and before).

- [ ] **Step 1: Write the failing tests**

```rust
fn target(pick: TreePick) -> BranchTarget {
    branch_target(&pick).unwrap()
}

#[test]
fn a_branch_row_names_its_branch_for_the_menu() {
    assert_eq!(branch_target(&TreePick::HeadAndLocal), None);
    assert_eq!(
        target(TreePick::local("feature/x")),
        BranchTarget {
            full: "refs/heads/feature/x".into(),
            title: "feature/x".into(),
            name: "feature/x".into(),
            local: true,
        }
    );
    assert_eq!(
        target(TreePick::origin("pr-1")),
        BranchTarget {
            full: "refs/remotes/origin/pr-1".into(),
            title: "origin/pr-1".into(),
            name: "pr-1".into(),
            local: false,
        }
    );
    assert_eq!(branch_target(&TreePick::Branch("refs/tags/v1".into())), None);
}

#[test]
fn a_local_branch_can_be_deleted_unless_it_is_checked_out() {
    use BranchItem::*;
    let local = target(TreePick::local("feature"));
    assert_eq!(
        branch_items(&local, Some("main"), false, true),
        [Checkout { off: false }, ShowInTree, UseAsBase, CopyName, Separator, Delete { off: false }]
    );
    assert_eq!(
        branch_items(&local, Some("feature"), false, false),
        [Checkout { off: true }, ShowInTree, UseAsBase, CopyName, Separator, Delete { off: true }]
    );
    // A Git action runs: nothing that changes the repository.
    assert_eq!(
        branch_items(&local, None, true, false),
        [Checkout { off: true }, ShowInTree, UseAsBase, CopyName, Separator, Delete { off: true }]
    );
}

#[test]
fn origins_branch_has_its_github_page_and_no_delete() {
    use BranchItem::*;
    let origin = target(TreePick::origin("feature"));
    assert_eq!(
        branch_items(&origin, Some("main"), false, true),
        [Checkout { off: false }, ShowInTree, UseAsBase, CopyName, OpenOnGitHub]
    );
    assert_eq!(
        branch_items(&origin, Some("main"), false, false),
        [Checkout { off: false }, ShowInTree, UseAsBase, CopyName]
    );
    // Its local branch is checked out already.
    assert_eq!(
        branch_items(&origin, Some("feature"), false, false)[0],
        Checkout { off: true }
    );
}

#[test]
fn the_delete_dialog_says_how_many_commits_are_lost() {
    assert_eq!(
        delete_note("fix", 0),
        "No commit is lost: all commits of fix are also on another branch or under a tag."
    );
    assert_eq!(delete_note("fix", 1), "1 commit is only on fix. Deleting the branch loses it.");
    assert_eq!(delete_note("fix", 3), "3 commits are only on fix. Deleting the branch loses them.");
}
```

Add to `a_bottom_bar_button_says_when_its_kind_of_action_runs`: `RemoteAction::DeleteBranch("x".into()).label() == "Delete Branch"`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked review::view 2>&1 | tail -20`
Expected: does not compile: `BranchTarget`, `branch_target`, `BranchItem`, `branch_items`, `delete_note`, `RemoteAction::DeleteBranch` not found.

- [ ] **Step 3: Implement**

- `BranchTarget { full, title, name, local }`, `branch_target(pick: &TreePick) -> Option<BranchTarget>`; `enum BranchItem { Checkout { off: bool }, ShowInTree, UseAsBase, CopyName, OpenOnGitHub, Separator, Delete { off: bool } }`, `branch_items(target: &BranchTarget, current: Option<&str>, busy: bool, github: bool) -> Vec<BranchItem>`; `delete_note(name: &str, own: usize) -> String`.
- Actions (namespace `review`, `no_json`): `ShowInTree { name: String }` (the full ref name), `DeleteBranch { worktree: PathBuf, name: String }`; `CopyCommitId { id }` becomes `CopyText { text }`, used by Copy Commit Id and Copy Branch Name.
- `RemoteAction::DeleteBranch(String)`: label "Delete Branch", running "Deleting…", runs `push::delete_branch`. `run_remote` keeps its signature and calls the new `run_remote_in(root, action, window, cx)`.
- `BranchRows` gets `view: WeakEntity<ReviewView>` (`BranchRows::new(groups, view)`; tests pass `WeakEntity::new_invalid()`); `render_item` adds `on_mouse_down(MouseButton::Right, …)`, which stops the event and calls `ReviewView::show_branch_menu(&pick, ev.position, window, cx)`.
- `show_branch_menu`: builds the `NativeMenu` from `branch_items`, focuses the branch list (the items' actions go to the focused element, and the list is inside Review), shows it.
- `ask_delete_branch`: nothing while a Git action runs; `push::own_commits` in the background; a failure shows the failure dialog "Delete Branch failed in <worktree>"; else the alert dialog of the Global Constraints, whose OK calls `run_remote_in` with the action's worktree.
- Handlers on Review's root: `ShowInTree` (`pick_tree`, `show_branches(false)`, focus Review), `CopyText`, `DeleteBranch`.

- [ ] **Step 4: Run the tests**

Run: `cargo test --locked review:: 2>&1 | tail -8`
Expected: all pass, no warnings.

---

### Task 5: Docs

**Files:**
- Modify: `docs/setup.md` (the Tree and Branches paragraphs)
- Modify: `docs/manual-checks.md` (a new section before "End-to-end walkthrough (M6)")
- Modify: `docs/progress.md` (a new section, and the Next list)

- [ ] **Step 1:** `docs/setup.md`: Branches says what a click shows, how to go back, the menu's items and Delete Branch…; the sentences "A pick goes back to the graph" and "The list has no Checkout" go. Tree says that Branches shows a branch's changes.
- [ ] **Step 2:** `docs/manual-checks.md`: checks #258 (a click shows the branch's changes; base button; back; notes), #259 (the menu's items on local and origin's rows, Show in Tree, Use as Base, Copy, Open on GitHub, Checkout), #260 (Delete Branch…: both dialog texts, the popup, the checked-out branch, a branch of another worktree, the shown branch, another project selected meanwhile). All "Not run".
- [ ] **Step 3:** `docs/progress.md`: the section "Branch list: menu, Delete Branch and branch changes (2026-12-15)", and #258 to #260 in the Next list.
- [ ] **Step 4:** Run the whole suite, Clippy and the format check.

Run: `cargo test --locked 2>&1 | tail -6 && cargo clippy --locked --all-targets -- -D warnings 2>&1 | tail -4 && cargo fmt --check && echo FMT-OK`
Expected: all tests pass; Clippy prints no warning; `FMT-OK`.
