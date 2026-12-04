# Tree Branch Picker Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Review's Tree gets a line with a branch picker: the Tree shows HEAD and the local branches (today's view) or one picked branch, local or origin's. The Origin panel goes, and its fetch moves to the Tree.

**Architecture:** `history::load_history` takes a `TreePick` (what the Tree shows). `push` lists local and origin's branches as `BranchTip`s. In the view, `BranchesState` replaces `OriginState`: the picker's lists and the fetch, alive while the Tree is open. One pick per worktree is kept in memory. The kit's searchable `Select` draws the picker; its rows are synced in `render`, because `set_items` needs the window.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11 (`gpui_kit::component::select`), the Git CLI.

**Spec:** `docs/superpowers/specs/2026-12-04-tree-branch-picker-design.md`

## Global Constraints

- Work on the branch `tree-branch-picker`, made from `tree-origin-labels` (it needs that branch's unmerged commits).
- Do not commit. The owner approves each commit. A task ends with its test run.
- Tests: `cargo test <filter>` (RAD is a binary crate, so `--lib` fails). All: `cargo test`. Lint: `cargo clippy --all-targets --locked -- -D warnings` must be clean.
- Never read or change `~/.config/rad` or `~/Library/Application Support/RAD`. No GUI automation: the owner runs the manual checks.
- Fixed copy: the first row "HEAD and local branches", the groups "Local" and "Origin", the line's text `main` for a local branch and `origin/main` for origin's, "Fetching…" while a fetch runs, "The branch is gone." for a picked branch that no longer resolves.
- A branch row shows the name, the last commit's age and its subject. Only the checked-out local branch has the branch badge's colors (`colors.branch_badge`, `colors.branch_badge_foreground`). The search matches the row's title.
- Fetch: `git fetch --prune origin` in the background when the Tree opens, when another project is selected while the Tree is open, and on Refresh (the button, ⌘R, the title bar's button). Without a remote named `origin`: no fetch, no Origin group, no error.
- Docs in Simple Technical English. Comments only where the why is not plain.

## Review Focus

1. A picked branch with the name of a tag (`main` is also a tag): the Tree shows the branch. Pinned in Task 1 (full ref names, a tag named `main`).
2. A fetch removes the picked origin branch while the Tree shows it: the Tree goes back to the first row, and no error stays. Pinned in Task 1 ("The branch is gone." instead of Git's error) and Task 3 (`listed`).
3. A fetch ends while the picker is open with text in its search field: the rows change, the search text and the selection stay. Task 3 calls `set_selected_value` (which clears the search) only when the selection is not the pick. Manual check 148.
4. Another project is selected while a branch is picked: each worktree keeps its own pick. Task 3 keys `picks` by worktree. Manual check 150.
5. A project without `origin`: no fetch error on the line, no Origin group. Pinned in Task 2 (`fetch_origin` is Ok, the list is empty) and Task 3 (`picker_groups` without origin's branches).

---

### Task 1: The Tree shows HEAD and the local branches, or one picked branch

**Files:**
- Modify: `src/review/history.rs` (module doc, `TreePick`, `load_history`, tests)
- Modify: `src/review/view.rs` (the call in `load_tree` passes `&TreePick::HeadAndLocal`; Task 3 passes the pick)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, Default, PartialEq, Eq)]
  pub enum TreePick {
      /// HEAD and the local branches: the picker's first row.
      #[default]
      HeadAndLocal,
      /// One branch, by its full ref name: `refs/heads/main`, `refs/remotes/origin/main`.
      Branch(String),
  }
  impl TreePick {
      pub fn local(name: &str) -> Self;  // Branch("refs/heads/{name}")
      pub fn origin(name: &str) -> Self; // Branch("refs/remotes/origin/{name}")
  }
  pub fn load_history(worktree: &Path, pick: &TreePick, base: Option<&str>, limit: usize)
      -> Result<HistoryOutcome>;
  ```

- [ ] **Step 1: Write the failing tests** in `history.rs` tests, beside `the_history_of_the_branch_fixture_shows_the_split` (the `branch` fixture: `main` is base → "main moves on"; `feature` is base → "feature 1" → "feature 2"; HEAD is `feature`). Change the two existing `load_history(…, None, 500)` calls to pass `&TreePick::HeadAndLocal`.

  ```rust
  #[test]
  fn a_picked_branch_shows_alone() {
      let (_dir, fx) = make_fixture();
      let dir = fx.join("branch");
      let git = |args: &[&str]| git_env(&dir, args, &[]);
      let pr = git(&["commit-tree", "main^{tree}", "-p", "main", "-m", "pull request"]);
      git(&["update-ref", "refs/remotes/origin/pr-1", &pr]);
      // A tag with the branch's name does not change what the Tree shows.
      git(&["tag", "main", "main~1"]);
      let subjects = |pick: &TreePick| -> Vec<String> {
          let HistoryOutcome::Ready(h) = load_history(&dir, pick, None, 500).unwrap() else {
              panic!("no history");
          };
          h.lines.iter().filter_map(|l| l.commit.as_ref().map(|c| c.subject.clone())).collect()
      };
      assert_eq!(subjects(&TreePick::local("main")), ["main moves on", "base"]);
      assert_eq!(subjects(&TreePick::origin("pr-1")), ["pull request", "main moves on", "base"]);
      let mut all = subjects(&TreePick::HeadAndLocal);
      all.sort();
      assert_eq!(all, ["base", "feature 1", "feature 2", "main moves on"]);
  }

  #[test]
  fn a_picked_branch_that_is_gone_says_so() {
      let (_dir, fx) = make_fixture();
      assert!(matches!(
          load_history(&fx.join("branch"), &TreePick::origin("gone"), None, 500).unwrap(),
          HistoryOutcome::Note(n) if n == "The branch is gone."
      ));
  }
  ```

- [ ] **Step 2: Run** `cargo test history`. Expected: FAIL to compile (`TreePick` is not defined).

- [ ] **Step 3: Implement `TreePick` and the new `load_history`.** `HeadAndLocal`: as today (`HEAD --branches`, "No commits yet." when HEAD does not resolve). `Branch(r)`: the one revision `r`; when `branch::resolve(worktree, r)` gives `None`, return `HistoryOutcome::Note("The branch is gone.")`. The decorations, the limit, the format and the base mark do not change. Update the module doc and the `load_history` doc: the graph of HEAD and the local branches, or of one picked branch.

- [ ] **Step 4: Run** `cargo test history`. Expected: PASS. Then `cargo test`. Expected: PASS.

### Task 2: Local and origin's branches for the picker

**Files:**
- Modify: `src/review/push.rs` (module doc, `BranchTip`, `local_branches`, `BranchLists`, `branch_lists`, `fetch_origin` and `origin_branches` without origin, tests)
- Modify: `src/review/view.rs` (`OriginBranch` → `BranchTip` until Task 3 removes `OriginState`)

**Interfaces:**
- Consumes: nothing from Task 1.
- Produces:
  ```rust
  /// A branch and its last commit. `name` has no `refs/heads/` and no `origin/`.
  #[derive(Clone, Debug, PartialEq)]
  pub struct BranchTip { pub name: String, pub subject: String, pub when: String } // was OriginBranch
  /// The picker's branches of one worktree, each list newest first.
  #[derive(Clone, Debug, Default, PartialEq)]
  pub struct BranchLists { pub local: Vec<BranchTip>, pub origin: Vec<BranchTip> }
  pub fn local_branches(worktree: &Path) -> Result<Vec<BranchTip>>;  // refs/heads/*
  pub fn origin_branches(worktree: &Path) -> Result<Vec<BranchTip>>; // empty without origin
  pub fn branch_lists(worktree: &Path) -> Result<BranchLists>;
  pub fn fetch_origin(worktree: &Path) -> Result<()>;                // Ok, no fetch, without origin
  ```

- [ ] **Step 1: Write the failing tests** in `push.rs` tests. Replace `without_origin_there_is_nothing_to_fetch_or_list`:

  ```rust
  #[test]
  fn local_branches_are_newest_first_with_subject_and_age() {
      let (_dir, root) = repo();
      let b = branch(&root);
      for (name, date) in [("a-2019", "2019-01-01T12:00:00+00:00"), ("z-2020", "2020-01-01T12:00:00+00:00")] {
          git_ok(&root, &["switch", "-qc", name]);
          git_env(&root, &["commit", "-q", "--allow-empty", "-m", name], &[("GIT_COMMITTER_DATE", date)]);
      }
      let local = local_branches(&root).unwrap();
      let names: Vec<&str> = local.iter().map(|t| t.name.as_str()).collect();
      assert_eq!(names, [b.as_str(), "z-2020", "a-2019"]);
      assert_eq!(local[1].subject, "z-2020");
      assert!(local[1].when.ends_with(" ago"), "{}", local[1].when);
  }

  #[test]
  fn branch_lists_hold_the_local_and_origins_branches() {
      let (dir, root) = repo();
      let b = branch(&root);
      origin_with_feature(dir.path(), &root);
      fetch_origin(&root).unwrap();
      let lists = branch_lists(&root).unwrap();
      assert_eq!(lists.local.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), [b.as_str()]);
      assert!(lists.origin.iter().any(|t| t.name == "feature/x"));
  }

  #[test]
  fn without_origin_nothing_is_fetched_or_listed() {
      let (_dir, root) = repo();
      fetch_origin(&root).unwrap();
      assert!(origin_branches(&root).unwrap().is_empty());
      assert_eq!(branch_lists(&root).unwrap().local.len(), 1);
  }
  ```

- [ ] **Step 2: Run** `cargo test push`. Expected: FAIL to compile (`local_branches`, `branch_lists` are not defined).

- [ ] **Step 3: Implement.** Rename `OriginBranch` to `BranchTip`. One private `fn branch_tips(worktree: &Path, refs: &str, lstrip: u8) -> Result<Vec<BranchTip>>` runs today's `for-each-ref` (sorted `-committerdate`, the symref field drops `origin/HEAD`) for `refs/heads/` (`lstrip=2`) and `refs/remotes/origin/` (`lstrip=3`). `origin_branches` and `fetch_origin` check `has_origin` first and return an empty list or `Ok(())`. Update the module doc: origin's and the local branches for the Tree's picker, not the Origin panel.

- [ ] **Step 4: Run** `cargo test push`. Expected: PASS. Then `cargo test`. Expected: PASS.

### Task 3: The picker line replaces the Origin panel

**Files:**
- Modify: `src/review/view.rs`
- Modify: `src/projects/model.rs` (`UiState`)
- Modify: `src/app/mod.rs` (`ToggleOrigin`)
- Modify: `docs/setup.md`, `docs/manual-checks.md`, `docs/progress.md`

**Interfaces:**
- Consumes: Task 1 `TreePick` (`HeadAndLocal`, `Branch`, `local`, `origin`) and `load_history(worktree, &TreePick, base, limit)`. Task 2 `BranchTip`, `BranchLists`, `branch_lists`, `fetch_origin`.
- Produces (private to `view.rs`):
  ```rust
  /// A row of the Tree's branch picker.
  #[derive(Clone)]
  struct PickRow {
      pick: TreePick,
      /// The line's text and what the search matches: `main`, `origin/main`, or the first row's text.
      title: SharedString,
      /// The name the row shows: without `origin/`.
      name: SharedString,
      subject: SharedString,
      when: SharedString,
      checked_out: bool,
  }
  impl SelectItem for PickRow { type Value = TreePick; /* title, value, render */ }
  type Picker = SelectState<SearchableVec<SelectGroup<PickRow>>>;
  fn picker_groups(local: &[BranchTip], origin: &[BranchTip], checked_out: Option<&str>)
      -> Vec<SelectGroup<PickRow>>;
  fn listed(pick: &TreePick, lists: &BranchLists) -> bool;
  ```
  Imports: `gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectGroup, SelectItem, SelectState}`.

- [ ] **Step 1: Write the failing tests.** In `view.rs` tests:

  ```rust
  fn tip(name: &str) -> BranchTip {
      BranchTip { name: name.into(), subject: format!("{name} subject"), when: "2 days ago".into() }
  }

  #[test]
  fn the_picker_lists_head_and_the_local_branches_then_origins() {
      let groups = picker_groups(&[tip("main"), tip("feature")], &[tip("main"), tip("pr-1")], Some("feature"));
      let titles = |g: &SelectGroup<PickRow>| g.items.iter().map(|r| r.title.to_string()).collect::<Vec<_>>();
      assert_eq!(groups.iter().map(|g| g.title.to_string()).collect::<Vec<_>>(), ["Local", "Origin"]);
      assert_eq!(titles(&groups[0]), ["HEAD and local branches", "main", "feature"]);
      assert_eq!(titles(&groups[1]), ["origin/main", "origin/pr-1"]);
      assert_eq!(groups[0].items[0].pick, TreePick::HeadAndLocal);
      assert_eq!(groups[0].items[2].pick, TreePick::local("feature"));
      assert_eq!(groups[1].items[1].pick, TreePick::origin("pr-1"));
      assert_eq!(groups[1].items[1].name.as_ref(), "pr-1");
      let marked: Vec<bool> = groups.iter().flat_map(|g| g.items.iter().map(|r| r.checked_out)).collect();
      assert_eq!(marked, [false, false, true, false, false]);
  }

  #[test]
  fn without_origins_branches_there_is_no_origin_group() {
      assert_eq!(picker_groups(&[tip("main")], &[], None).len(), 1);
  }

  #[test]
  fn a_pick_stays_only_while_its_branch_is_listed() {
      let lists = BranchLists { local: vec![tip("main")], origin: vec![tip("pr-1")] };
      assert!(listed(&TreePick::HeadAndLocal, &BranchLists::default()));
      assert!(listed(&TreePick::local("main"), &lists));
      assert!(listed(&TreePick::origin("pr-1"), &lists));
      assert!(!listed(&TreePick::origin("gone"), &lists));
      assert!(!listed(&TreePick::local("pr-1"), &lists), "origin's pr-1 keeps no local pick");
  }
  ```

  In `model.rs` tests, replace `the_tree_and_origin_panels_close_each_other`:

  ```rust
  #[test]
  fn a_saved_origin_panel_still_loads() {
      let mut ui: UiState =
          serde_json::from_str(r#"{"active_view":"review","review_tree":false,"review_origin":true}"#).unwrap();
      assert!(!ui.review_tree);
      ui.toggle_review_tree();
      assert!(ui.review_tree);
      let json = serde_json::to_string(&ui).unwrap();
      assert!(!json.contains("review_origin"), "{json}");
  }
  ```

- [ ] **Step 2: Run** `cargo test picker` and `cargo test saved_origin`. Expected: FAIL (`picker_groups` and `listed` are not defined; `review_origin` is still saved).

- [ ] **Step 3: Implement `PickRow`, `picker_groups` and `listed`.** The Local group: the first row (`HeadAndLocal`, empty subject and age), then the local branches. The first row is in the Local group because the kit draws a header for every group, also for one without a title. The Origin group only when origin's list is not empty. `PickRow::render` draws two lines like today's Origin rows (name and age; the subject below, muted, truncated); the first row has one line. `listed`: `HeadAndLocal` always; a branch when `TreePick::local`/`TreePick::origin` of a listed name equals it.

- [ ] **Step 4: Run** `cargo test picker`. Expected: PASS.

- [ ] **Step 5: Remove the Origin panel.**
  - `model.rs`: remove `review_origin` (field, `DEFAULT`, the struct literals in the tests) and `toggle_review_origin`; `toggle_review_tree` only flips `review_tree`.
  - `app/mod.rs`: remove `ToggleOrigin` from the actions and the menu item "Toggle Origin".
  - `view.rs`: `OriginState` becomes `BranchesState { worktree, lists: Load<Arc<BranchLists>>, fetching, fetch_error, _read, _fetch }`, and the field `origin` becomes `branches` ("the Tree's branches, while the Tree is open"). `load_origin` → `load_branches` (reads `push::branch_lists`, open when `review_tree` is on), `sync_origin` → `sync_branches`; `fetch_origin` stays and works on `branches`. Every caller follows: `panel_toggled` (so opening the Tree fetches), `FsChanged`, `refresh_all`, `RefreshRequested`, `SelectionChanged`, `sync_worktrees`, the Refresh button. Remove `toggle_origin`, `render_origin`, the Origin button, the `ToggleOrigin` listener and `origin_open` (the right panel is the Tree only). Fix the docs of `CheckoutRef` and `RemoteAction`, which name the Origin panel.

- [ ] **Step 6: The Tree shows the pick.**
  - New field `picks: HashMap<PathBuf, TreePick>`, in memory only, and `fn tree_pick(&self, worktree: &Path) -> TreePick` (the entry, or `HeadAndLocal`).
  - `TreeState` gets `pick: TreePick`. `load_tree` passes the worktree's pick to `load_history`. It keeps the old history on screen and uses the `reading`/`again` shortcut only for the same worktree and the same pick; a new pick starts from `Load::Loading` with `tree_list.reset(0)`, so the new graph starts at its top.
  - `fn pick_tree(&mut self, pick: TreePick, cx: &mut Context<Self>)`: for the Tree's worktree, `HeadAndLocal` removes the entry and a branch sets it; then `load_tree`.
  - When `load_branches` gets the lists and the worktree's pick is not `listed`, remove the pick and call `load_tree`.

- [ ] **Step 7: Draw the picker line.**
  - New fields: `picker: Entity<Picker>`, made in `new` with `SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)`, and `picker_built: Option<(Arc<BranchLists>, Option<String>)>` (the lists and the checked-out branch the rows came from).
  - In `new`, subscribe: `SelectEvent::Confirm(Some(pick))` calls `pick_tree`.
  - `render_tree` becomes `fn render_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement`. When the lists are ready and `picker_built` is not the same `Arc` (`Arc::ptr_eq`) with the same checked-out branch, it calls `set_items(SearchableVec::new(picker_groups(…)), window, cx)` and stores `picker_built`. Then, only when the `Select`'s `selected_value()` is not the pick and `listed(&pick, &lists)`, it calls `set_selected_value(&pick, window, cx)`. This keeps the search text when a fetch ends with the popup open: `set_items` keeps the selection by value.
  - The Tree panel becomes a column: the line, then the graph or its note. The line shows while the Tree has a worktree, also while the history loads or failed. It does not scroll with the graph. On the line: `Select::new(&self.picker)` with `.appearance(false)`, `.xsmall()`, `.placeholder("HEAD and local branches")`, taking the free width; on the right, "Fetching…" (muted) while a fetch runs, or the failed fetch's reason (warning color, truncated, the whole text in a tooltip). A thin border under the line.

- [ ] **Step 8: Run** `cargo test` and `cargo clippy --all-targets --locked -- -D warnings`. Expected: all PASS, no warnings.

- [ ] **Step 9: Update the docs.**
  - `docs/setup.md`: the Tree paragraph describes the line and the picker (the first row, the Local and Origin groups, the search, a picked branch alone, the pick per worktree until RAD quits, the return to the first row when a fetch removes the branch) and takes the fetch text and the Checkout rules from the Origin paragraph. "works as in the Origin panel (below)" and "(the Origin panel lists it)" change to match. Delete the Origin paragraph.
  - `docs/manual-checks.md`: #124 loses Toggle Origin. #129 becomes "Removed (2026-12-04): the Origin panel is gone; #147 checks the order in the Tree's picker | — | Removed". #141's Expected drops the Origin panel. A new section "## Branch picker in the Tree (added 2026-12-04)" with these rows, "Not run yet":
    - 147: the line, the popup's rows and their order, the search, a local and an origin-only branch picked, the first row back.
    - 148: "Fetching…" on the line after ⌘T and ⌘R; a failing fetch (a test project whose origin URL is wrong) shows its reason; with text in the search field, a fetch that ends keeps the text.
    - 149: a picked origin branch deleted from another clone, then ⌘R: the line and the Tree go back to "HEAD and local branches", and no error stays.
    - 150: picks in two projects stay apart; no Origin button and no View → Toggle Origin; a project without `origin` has no Origin group and no fetch error.
  - `docs/progress.md`: a section "## Branch picker in the Tree (2026-12-04)" with what changed: `TreePick` and `load_history`, `BranchTip`/`local_branches`/`branch_lists`, the fetch moved to the Tree, the removed Origin panel, button, menu item and `review_origin`, and the new manual checks.

- [ ] **Step 10: Run** `cargo test`. Expected: PASS.
