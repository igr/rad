# Stepping through files in Browse with ⌃⌘↑ and ⌃⌘↓ — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ⌃⌘↓ and ⌃⌘↑ show the next and the previous file of Browse's file tree, in the preview tab.

**Architecture:** A pure function `step_file` in `src/browse/tree.rs` picks the file from the tree's rows. Two actions, `NextFile` and `PreviousFile`, get the keys in `BROWSE_CONTEXT` and two Navigate items in `src/app/mod.rs`. `BrowseView::step_file` in `src/browse/mod.rs` takes the active tab's file, calls the function, opens the file with `open_preview` (as a single click does), and asks the tree to scroll to it with `FileTree::locate`.

**Tech Stack:** Rust, GPUI (gpui-kit 0.11).

**Spec:** `docs/superpowers/specs/2026-12-10-browse-file-stepping-design.md`

## Global Constraints

- Work on branch `browse-file-stepping` in this checkout. No commit steps: the owner commits at the end, after their OK. The working tree also holds the uncommitted #240 status edits in `docs/manual-checks.md` and `docs/progress.md`. Leave them as they are.
- No GUI run without the owner's OK. The new manual check stays "Not run" in this plan.
- Keys: `ctrl-cmd-down` → `NextFile` and `ctrl-cmd-up` → `PreviousFile`, both in `BROWSE_CONTEXT`. Menu text: "Previous File" and "Next File".
- A step opens the file as a single click on its row does (`open_preview`). It does not change what the left side shows.
- Docs use Simple Technical English: short sentences, one idea in each.

## Review Focus

1. A step away from a tab in edit mode with unsaved changes: the tab stays, with its changes (edit mode makes a tab a kept tab). Test: #241 (Task 2).
2. A step while Find in Project shows on the left: the results stay, and the tree selects the file when it shows again. Test: #241 (Task 2).
3. A step past the visible part of a long tree: the tree scrolls so that the row of the new file shows. Test: #241 (Task 2).
4. A step onto a picture, or onto a file that RAD cannot show as text: the same view as after a click. Test: #241 (Task 2).
5. Compact folder rows and the Show Hidden Files and Show Build Folders settings: a step uses only the rows that the tree shows. Test: `stepping_skips_folders_and_placeholder_rows` (Task 1) and #241 (Task 2).

---

### Task 1: The keys step through the tree's files

**Files:**
- Modify: `src/browse/tree.rs` (a new function `step_file`, tests)
- Modify: `src/app/mod.rs` (actions, key bindings, Navigate menu, tests)
- Modify: `src/browse/mod.rs` (imports, `BrowseView::step_file`, the action handlers next to those of `PreviousTab` and `NextTab`)

**Interfaces:**
- Produces: `pub fn step_file(rows: &[Row], current: Option<&Path>, forward: bool) -> Option<PathBuf>` in `src/browse/tree.rs`, and the actions `rad::PreviousFile` and `rad::NextFile`.

- [ ] **Step 1: Write the failing tests**

In the `tests` module of `src/browse/tree.rs` (it already has a helper named `row`):

```rust
fn file_row(path: &str) -> Row {
    Row {
        depth: 0,
        entry: Entry { name: path.into(), path: PathBuf::from(path), is_dir: false },
        expanded: false,
        note: None,
    }
}

fn dir_row(path: &str) -> Row {
    let mut r = file_row(path);
    r.entry.is_dir = true;
    r
}

fn note_row(path: &str) -> Row {
    Row { note: Some("Loading…".into()), ..file_row(path) }
}

#[test]
fn a_step_shows_the_file_row_below_or_above() {
    let rows = [dir_row("/p/a"), file_row("/p/a/x"), file_row("/p/a/y"), file_row("/p/z")];
    let at = |p: &str| Some(Path::new(p).to_path_buf());
    assert_eq!(step_file(&rows, Some(Path::new("/p/a/x")), true), at("/p/a/y"));
    assert_eq!(step_file(&rows, Some(Path::new("/p/a/y")), true), at("/p/z"));
    assert_eq!(step_file(&rows, Some(Path::new("/p/a/y")), false), at("/p/a/x"));
}

#[test]
fn stepping_skips_folders_and_placeholder_rows() {
    let rows = [file_row("/p/a"), dir_row("/p/b"), note_row("/p/b/\u{0}loading"), file_row("/p/c")];
    assert_eq!(step_file(&rows, Some(Path::new("/p/a")), true), Some(PathBuf::from("/p/c")));
    assert_eq!(step_file(&rows, Some(Path::new("/p/c")), false), Some(PathBuf::from("/p/a")));
}

#[test]
fn stepping_stops_at_the_first_and_the_last_file() {
    let rows = [file_row("/p/a"), file_row("/p/b")];
    assert_eq!(step_file(&rows, Some(Path::new("/p/b")), true), None);
    assert_eq!(step_file(&rows, Some(Path::new("/p/a")), false), None);
}

#[test]
fn without_the_current_file_in_the_rows_a_step_starts_at_an_end() {
    let rows = [dir_row("/p/a"), file_row("/p/b"), file_row("/p/c")];
    for current in [None, Some(Path::new("/p/a/closed.rs"))] {
        assert_eq!(step_file(&rows, current, true), Some(PathBuf::from("/p/b")));
        assert_eq!(step_file(&rows, current, false), Some(PathBuf::from("/p/c")));
    }
    assert_eq!(step_file(&[dir_row("/p/a")], None, true), None);
}
```

In `src/app/mod.rs`, test `the_navigate_menu_locates_the_open_file_in_the_project_tree`: after `"Next Tab (rad::NextTab)"` the expected items go on with `"Previous File (rad::PreviousFile)"` and `"Next File (rad::NextFile)"`. In test `each_shortcut_reaches_its_action`, after the loop that checks `cmd-{` and `cmd-}` in Browse:

```rust
// ⌃⌘↑ ⌃⌘↓: the file before and after in Browse's file tree. Review and Terminal do not take them.
for names in [&editor[..], &browse_view[..], &search_field[..]] {
    assert!(does("ctrl-cmd-up", names, &PreviousFile), "in {names:?}");
    assert!(does("ctrl-cmd-down", names, &NextFile), "in {names:?}");
}
for names in [&terminal[..], &terminal_view[..], &review[..]] {
    for key in ["ctrl-cmd-up", "ctrl-cmd-down"] {
        assert!(found(key, names).is_none(), "{key} in {names:?}");
    }
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -- step navigate_menu each_shortcut`
Expected: FAIL to compile: `step_file`, `PreviousFile` and `NextFile` are not found.

- [ ] **Step 3: Implement**

- `step_file`: the file rows are the rows with `!entry.is_dir` and no `note`. When `current` is one of them, the next one (`forward`) or the one before it, else `None` at an end. When `current` is not one of them, the first file row (`forward`) or the last one.
- `src/app/mod.rs`: `PreviousFile` and `NextFile` in `actions!` after `NextTab`. `KeyBinding::new("ctrl-cmd-up", PreviousFile, Some(BROWSE_CONTEXT))` and `KeyBinding::new("ctrl-cmd-down", NextFile, Some(BROWSE_CONTEXT))` after the `cmd-{` and `cmd-}` bindings of Browse. `MenuItem::action("Previous File", PreviousFile)` and `MenuItem::action("Next File", NextFile)` after "Next Tab" in `navigate_menu`.
- `src/browse/mod.rs`: import the two actions. `fn step_file(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>)`, with the doc comment "⌃⌘↑ ⌃⌘↓: shows the file before or after the active tab's file in the file tree, as a click on its row does." It takes the path of the active tab when its `uri` is a `DocUri::File`, calls `tree::step_file(&p.tree.rows(), current, forward)`, then `self.open_preview(id, DocUri::File(path), window, cx)`, then `p.tree.locate(&path)` so that the tree scrolls to the row. Use `FileTree::locate`, not `BrowseView::locate`: that one closes Find in Project. Register the handlers with `on_action` next to those of `PreviousTab` and `NextTab`.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test -- step navigate_menu each_shortcut`
Expected: PASS, the 4 new tests among them.

- [ ] **Step 5: Run the checks of the whole repository**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no format diff, no clippy warning, `test result: ok` with 0 failed.

### Task 2: Docs

**Files:**
- Modify: `docs/setup.md` (the Browse line of ⇧⌘[ and ⇧⌘], near line 272)
- Modify: `docs/manual-checks.md` (a new section before "## End-to-end walkthrough (M6)")
- Modify: `docs/progress.md` (a new section before "## Next", and Next item 1)

**Interfaces:**
- Consumes: the behavior of Task 1, as the spec describes it.

- [ ] **Step 1: `docs/setup.md`.** After the sentence about ⇧⌘[ and ⇧⌘], add sentences that say: ⌃⌘↓ and ⌃⌘↑ (Navigate → Next File and Previous File) show the next and the previous file of the file tree in the preview tab, as a click does; the order is the order of the tree's rows from top to bottom; they skip folders and the files in closed folders, and they stop at the last and the first file; a step starts at the file of the active tab, and when the tree has no row for that file, ⌃⌘↓ shows the first file and ⌃⌘↑ the last; the tree selects the file and scrolls to it, and Find in Project stays open.

- [ ] **Step 2: `docs/manual-checks.md`.** Add the section "## Stepping through files in Browse (added 2026-12-10)" with the table header of the other sections and check #241:
  - Check: in a sandbox project with a folder of several files, a closed folder, a picture and more files than the tree can show at once: open a file in the middle. Press ⌃⌘↓ a few times, then ⌃⌘↑. Step to the last file and press ⌃⌘↓; step to the first file and press ⌃⌘↑. Close the folder of the active file, then press ⌃⌘↓, and again ⌃⌘↑. Keep a file's tab with a double click and step onto that file. Turn on edit mode (⌘E) in a tab, type a letter, and step away. Open Find in Project (⌘⇧F) and step. Press ⌃⌘↓ in Review and in Terminal. Use Navigate → Previous File and Next File. Do this in a light and in a dark theme.
  - Expected: each step shows the next or the previous file row in the preview tab (its name in italic), and no tab is added. Folders, and the files in closed folders, are skipped. The tree selects the file and scrolls to it. At the last and the first file nothing happens. With the folder of the active file closed, ⌃⌘↓ shows the first file and ⌃⌘↑ the last. A step onto the kept file shows its tab. The tab in edit mode stays, with its change. The picture shows as after a click. Find in Project stays open. In Review and in Terminal nothing happens. The menu items show ⌃⌘↑ and ⌃⌘↓ and do the same.
  - Status: Not run.

- [ ] **Step 3: `docs/progress.md`.** Add "## Stepping through files in Browse (2026-12-10)" before "## Next": the owner's ask, the keys and why they are free (the editor uses ⌘↑ ⌘↓ and ⌥⌘↑ ⌥⌘↓, macOS uses ⌃↑ ⌃↓), the behavior (preview tab, tree order, skips, ends, the start when the active file has no row, the tree scrolls, Find in Project stays), the new and changed tests (they failed first), and #241 not run yet. In Next item 1, add "stepping through files in Browse (#241)".

- [ ] **Step 4: Check the docs**

Run: `grep -n "^| 241 |" docs/manual-checks.md | cut -c1-60 && grep -c "⌃⌘↓" docs/setup.md && grep -n "#241" docs/progress.md | cut -c1-80 && git diff --check`
Expected: the #241 row, a count of at least 1, two progress.md lines, and no whitespace errors.
