# Move to Trash in Browse's file tree — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The file tree's right-click menu gets Move to Trash: it asks, moves the file or folder to the macOS Trash, and closes the tabs of its files.

**Architecture:** `platform::move_to_trash` in `src/platform/mod.rs` calls `-[NSFileManager trashItemAtURL:resultingItemURL:error:]` through `objc2`. A new action `MoveToTrash { path }` in `src/app/mod.rs` is the menu item's action. `BrowseView` in `src/browse/mod.rs` handles it: it asks with `crate::app::confirm`, calls the platform function, and closes the tabs that `tabs_under` names, or shows `Notification::error`.

**Tech Stack:** Rust, GPUI (gpui-kit 0.11), objc2 0.6.

**Spec:** `docs/superpowers/specs/2026-12-10-browse-move-to-trash-design.md`

## Global Constraints

- Work on branch `browse-move-to-trash` in this checkout. No commit steps: the owner commits at the end, after their OK.
- No GUI run without the owner's OK. The new manual check stays "Not run" in this plan.
- Tests never move a real file to the Trash.
- Copy, verbatim: menu item `Move to Trash`; dialog title `Move “{name}” to the Trash?`; text for a file `You can get it back from the Trash.`; text for a folder `The folder and everything in it go to the Trash. You can get them back from there.`; buttons `Move to Trash` and `Cancel`; popup `Could not move {name} to the Trash: {reason}`.
- Docs use Simple Technical English: short sentences, one idea in each.

## Review Focus

1. A tab in edit mode with typed text, of a file that goes to the Trash: the text is saved before the move (the save on blur), the tab closes, and no file comes back at the old path. Test: #242 (Task 2).
2. Tabs of other files stay: `src2/c.rs` when `src` goes, and a Git snapshot tab of a trashed file. Test: `only_the_tabs_of_the_trashed_path_close` (Task 1).
3. macOS refuses (a folder without write permission, a file that is gone): a popup with the red cross, and the file and its tabs stay. Test: `move_to_trash_reports_a_path_that_does_not_exist` (Task 1) and #242 (Task 2).
4. A symbolic link to a folder: only the link goes to the Trash. Test: #242 (Task 2).
5. Names with spaces and letters outside ASCII, such as `ž file.txt`: the dialog shows the name, and the move works. Test: `the_trash_question_names_the_file_or_folder` (Task 1) and #242 (Task 2).

---

### Task 1: Move to Trash in the tree's menu

**Files:**
- Modify: `src/platform/mod.rs` (`move_to_trash`, a test)
- Modify: `src/app/mod.rs` (the action `MoveToTrash`, after `OpenWithDefaultApp`)
- Modify: `src/browse/mod.rs` (`trash_question`, `tabs_under`, `BrowseView::ask_move_to_trash`, `BrowseView::move_to_trash`, the menu item in `render_tree`, the action handler, tests)

**Interfaces:**
- Produces: `pub fn move_to_trash(path: &Path) -> Result<(), String>` in `src/platform/mod.rs`; `rad::MoveToTrash { pub path: PathBuf }` (same derives as `OpenWithDefaultApp`); `fn trash_question(name: &str, is_dir: bool) -> (String, &'static str)` and `fn tabs_under(uris: &[&DocUri], path: &Path) -> Vec<usize>` in `src/browse/mod.rs`.

- [ ] **Step 1: Write the failing tests**

In `src/platform/mod.rs` tests:

```rust
#[test]
fn move_to_trash_reports_a_path_that_does_not_exist() {
    let missing = std::env::temp_dir().join("rad-no-such-folder/a.txt");
    let reason = move_to_trash(&missing).unwrap_err();
    assert!(!reason.trim().is_empty());
}
```

In `src/browse/mod.rs` tests:

```rust
#[test]
fn the_trash_question_names_the_file_or_folder() {
    assert_eq!(
        trash_question("ž file.txt", false),
        ("Move “ž file.txt” to the Trash?".to_string(), "You can get it back from the Trash.")
    );
    assert_eq!(
        trash_question("src", true),
        (
            "Move “src” to the Trash?".to_string(),
            "The folder and everything in it go to the Trash. You can get them back from there."
        )
    );
}

#[test]
fn only_the_tabs_of_the_trashed_path_close() {
    let file = |p: &str| DocUri::File(PathBuf::from(p));
    let (a, b, c, d) = (file("/p/src/a.rs"), file("/p/src/x/b.rs"), file("/p/src2/c.rs"), file("/p/d.rs"));
    let snapshot = DocUri::Git {
        worktree: PathBuf::from("/p"),
        rev: GitRev::Head,
        path: GitPath(b"src/a.rs".to_vec()),
        blob: "abc".into(),
    };
    let uris = [&a, &snapshot, &b, &c, &d];
    // From the last to the first, so that each close keeps the next index right.
    assert_eq!(tabs_under(&uris, Path::new("/p/src")), vec![2, 0]);
    assert_eq!(tabs_under(&uris, Path::new("/p/d.rs")), vec![4]);
    assert_eq!(tabs_under(&uris, Path::new("/p/sr")), Vec::<usize>::new());
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -- move_to_trash trash_question tabs_under`
Expected: FAIL to compile: cannot find `move_to_trash`, `trash_question` and `tabs_under`.

- [ ] **Step 3: Implement `move_to_trash(path: &Path) -> Result<(), String>` in `src/platform/mod.rs`**

Inside `objc2::rc::autoreleasepool`: make the URL with `+[NSURL fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:]` from the path's bytes (`OsStrExt::as_bytes`, a `CString`), with `isDirectory` from `symlink_metadata` (a link is not a folder, so the link itself moves) and `relativeToURL` nil. Call `trashItemAtURL:resultingItemURL:error:` on `+[NSFileManager defaultManager]` with a null `resultingItemURL`. On NO, return the error's `localizedDescription` as a `String`. Raw `*mut AnyObject` pointers with `msg_send!`, as in `src/terminal/ghostty.rs`.

- [ ] **Step 4: Implement the rest**

- `trash_question`: the copy of the Global Constraints.
- `tabs_under`: the indexes of the `DocUri::File` entries whose path is `path` or inside it (`Path::starts_with`), from the last to the first.
- `MoveToTrash` in `src/app/mod.rs`, after `OpenWithDefaultApp`, with a one-line doc comment.
- The menu in `render_tree`: after the items of now, a separator and `Move to Trash` with `MoveToTrash { path }`, for files and folders.
- `BrowseView::ask_move_to_trash(&mut self, path: PathBuf, window, cx)`: the name is the path's file name; `is_dir` from `symlink_metadata`; `crate::app::confirm(title, text, "Move to Trash", …)` whose OK calls `move_to_trash`.
- `BrowseView::move_to_trash(&mut self, path: &Path, window, cx)`: on `Err(reason)`, `window.push_notification(Notification::error(format!("Could not move {name} to the Trash: {reason}")), cx)` and return. On `Ok`, for each project, close the tabs that `tabs_under` names, with `close_tab`.
- The handler: `.on_action(cx.listener(|this, a: &MoveToTrash, window, cx| this.ask_move_to_trash(a.path.clone(), window, cx)))`, next to the handlers of `PreviousFile` and `NextFile`.

- [ ] **Step 5: Run the tests to see them pass**

Run: `cargo test -- move_to_trash trash_question tabs_under`
Expected: PASS, 3 tests.

Task test command: `bash -c 'cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test'`

### Task 2: Docs

**Files:**
- Modify: `docs/setup.md` (the right-click menu bullet, line 266)
- Modify: `docs/manual-checks.md` (a new section with check #242)
- Modify: `docs/progress.md` (a new section and Next item 1)

- [ ] **Step 1: `docs/setup.md`**

In the bullet that starts "Right-click a file or folder in Browse's file tree", after "for example a PDF in Preview.", add: "The menu ends with Move to Trash. It asks first. Then it moves the file or the folder to the macOS Trash, and the tabs of its files close. If macOS cannot move it, a popup with the red cross says why, and nothing changes. Finder may not offer Put Back for it: drag it out of the Trash to get it back."

- [ ] **Step 2: `docs/manual-checks.md`**

Before "## End-to-end walkthrough (M6)", add the section "## Moving files to the Trash in Browse (added 2026-12-10)" with the table header of the other sections and check #242, status "Not run". The check covers: Cancel; a file with a kept tab; a folder with a tab in edit mode that has a typed letter, and a tab of `src2/c.rs`; a file in a folder without write permission; a symbolic link to a folder; `ž file.txt`; getting a file back from the Trash; a light and a dark theme. The expected results come from the spec's Behavior.

- [ ] **Step 3: `docs/progress.md`**

Before "## Next", add "## Move to Trash in Browse (2026-12-10)": the owner's request, the behavior, the approach and its cost (no Put Back), the three new tests (they failed first; the platform test uses a missing path), and "Manual check #242 is not run yet". In Next item 1, replace "and stepping through files in Browse (#241)." with "stepping through files in Browse (#241), and Move to Trash in Browse (#242)."

- [ ] **Step 4: Check the docs**

Run: `grep -n "^| 242 |" docs/manual-checks.md | cut -c1-60 && grep -c "Move to Trash" docs/setup.md && grep -c "#242" docs/progress.md && git diff --check`
Expected: the #242 row, a count of 1 or more, a count of 2, and no whitespace errors.
