# Browse Tree Show Popup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An icon-only Show button at the left end of Browse's top row opens a popup where the owner chooses whether the file tree shows build folders, hidden files and compact rows; Apply saves the choice in `config.json` and every window's tree follows.

**Architecture:** One `TreeOptions` value (three flags) replaces the `compact_folders` setting everywhere: in `config.json` (three top-level keys), in the GPUI global that all windows observe, and in `FileTree`. The tree keeps full folder listings and skips hidden entries when it makes rows, follows compact chains and picks folders to read. The popup keeps a draft in `BrowseView` until Apply.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11 (`Popover`, `Checkbox`, `Button`), serde_json.

**Spec:** `docs/superpowers/specs/2026-12-08-browse-tree-show-design.md`

## Global Constraints

- No commit without the owner's approval ("Ask before committing to git."). Work on branch `browse-show`, uncommitted; then one commit, subject-only, imperative, no attribution lines.
- Lines at most 100 columns. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` give nothing; `cargo test` passes.
- Config keys: `compact_folders`, `show_build_folders`, `show_hidden_files`; all `true` by default. A wrong value gives the note `config.json <key> is not true or false; using true.`
- Build folders, exactly: `target`, `build`, `out`, `dist`, `node_modules`, `.gradle`, `.kotlin`; folders only, at any depth below the project folder. Hidden files: names that start with `.`. `.git` and `.DS_Store` are always hidden. The project folder itself is never hidden.
- Exact copy: tooltip `Show in the file tree`; checkboxes `Build folders`, `Hidden files`, `Compact folders`; button `Apply`; save error `Could not save the file tree settings: {e}`. Icon: `gpui_kit::assets::IconName::Funnel`.
- Go to File and Find in Project do not change (`src/browse/search.rs` stays).
- Docs in Simple Technical English. Manual checks are written, not run: the owner runs GUI checks. `site/` is not changed.

## Review Focus

1. Apply while other windows are open: every window's tree follows at once, and folders that were open stay open. (Manual check #223.)
2. A file inside a hidden folder, opened with Go to File: no stray rows, no endless "Loading…", no Locate buttons. (`a_hidden_file_has_no_row_and_the_tree_does_not_wait_for_it`, Task 2; #224.)
3. A project folder named like a build folder or under a dot folder (`~/prj/build`, `~/.config/x`): the tree still lists it. (`the_project_folder_itself_is_never_hidden`, Task 2.)
4. A click outside the popup, or Esc, after changing boxes: nothing changes, and the next open shows the saved values. (#223.)
5. A hand edit of `config.json` with a wrong value for one key: one note, `true` for that key, the other keys still apply. (`the_tree_settings_are_on_unless_the_file_says_false`, Task 1.)

---

### Task 1: The tree settings in config.json and in every window

**Files:**
- Modify: `src/config.rs` (`AppConfig`, `Notes`, `from_value`, the `CompactFolders` global, `update_compact_folders`; tests in its `tests` module)
- Modify: `src/main.rs:25`, `src/app/mod.rs` (`menus`; two new functions after `set_menus`), `src/app/window/mod.rs` (`compact_shown`, `toggle_compact_folders`, `use_compact_folders`, `compact_changed`, `reload_config`, the global observer in `new`), `src/browse/mod.rs` (`set_compact_folders`, `ensure_project`)
- Modify: `docs/setup.md` (the `config.json` example and its key table)

**Interfaces:**
- Produces:
  - `crate::config::TreeOptions { pub compact_folders: bool, pub show_build_folders: bool, pub show_hidden_files: bool }`, derives `Clone, Copy, Debug, PartialEq, Eq, Serialize`; `Default` gives all `true`; `impl gpui_kit::Global`.
  - `AppConfig.tree: TreeOptions` with `#[serde(flatten)]`, in place of `compact_folders`, so the three keys are top-level keys in that order where `compact_folders` was.
  - `Notes.tree: Vec<String>` in place of `compact_folders: Option<String>`; `Notes::all` includes it.
  - `pub fn tree_options(cx: &gpui_kit::App) -> TreeOptions`: the global, or the default before a config is read. Replaces `compact_folders(cx)`.
  - `pub fn update_tree_options(dir: &Path, options: &TreeOptions) -> io::Result<()>`: writes the three keys and keeps the rest of the file. Replaces `update_compact_folders`.
  - `crate::app::use_tree_options(options: TreeOptions, cx: &mut App)`: sets the global and the menus (the check mark of View → Compact Folders).
  - `crate::app::save_tree_options(dir: &Path, options: TreeOptions, window: &mut Window, cx: &mut App)`: `update_tree_options`; on an error, `window.push_notification(format!("Could not save the file tree settings: {e}"), cx)`; then `use_tree_options` in both cases.
  - `BrowseView::set_tree_options(&mut self, options: TreeOptions, cx: &mut Context<Self>)` in place of `set_compact_folders`.

- [ ] **Step 1: Write the failing tests** in `config.rs`'s `tests`. Replace `compact_folders_is_on_unless_the_file_says_false` and `the_menu_writes_compact_folders_and_keeps_the_rest` with:

```rust
#[test]
fn the_tree_settings_are_on_unless_the_file_says_false() {
    let all = |on| TreeOptions {
        compact_folders: on,
        show_build_folders: on,
        show_hidden_files: on,
    };
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load(dir.path()).0.tree, all(true));
    let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
    for key in ["compact_folders", "show_build_folders", "show_hidden_files"] {
        assert_eq!(written[key], true, "{key}");
    }
    let off = r#"{"compact_folders": false, "show_build_folders": false,
        "show_hidden_files": false}"#;
    fs::write(config_path(dir.path()), off).unwrap();
    assert_eq!(load(dir.path()).0.tree, all(false));
    // A wrong value: a note and true for that key; the other keys still apply.
    let wrong = r#"{"compact_folders": false, "show_hidden_files": "no",
        "theme": "default-dark"}"#;
    fs::write(config_path(dir.path()), wrong).unwrap();
    let (config, notes) = load(dir.path());
    assert_eq!(
        config.tree,
        TreeOptions { compact_folders: false, ..all(true) }
    );
    assert_eq!(config.theme, "default-dark");
    assert_eq!(
        notes.tree,
        ["config.json show_hidden_files is not true or false; using true."]
    );
    assert!(notes.all().contains(&notes.tree[0]));
}

#[test]
fn saving_the_tree_settings_keeps_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = r#"{"theme": "default-dark", "shell_commands": []}"#;
    fs::write(config_path(dir.path()), file).unwrap();
    let options = TreeOptions {
        compact_folders: false,
        show_build_folders: false,
        show_hidden_files: true,
    };
    update_tree_options(dir.path(), &options).unwrap();
    let (config, _) = load(dir.path());
    assert_eq!(config.tree, options);
    assert_eq!(config.theme, "default-dark");
    assert!(config.shell_commands.is_empty());
}
```

  In the test that checks the order of the added keys, the list becomes `[..., "shell_commands", "compact_folders", "show_build_folders", "show_hidden_files", "agents"]`, and it also asserts `written["show_build_folders"] == true` and `written["show_hidden_files"] == true`. In `missing_keys_inside_a_setting_are_added_and_wrong_values_stay`, `notes.compact_folders.is_some()` becomes `!notes.tree.is_empty()`.

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test config::tests`
Expected: FAIL to compile: cannot find type `TreeOptions`, no field `tree`.

- [ ] **Step 3: Implement the settings in `src/config.rs`**

  `TreeOptions`, `tree_options` and `update_tree_options` as in Interfaces. `from_value` reads each key with one private helper, `fn flag(value: &Value, key: &str, notes: &mut Vec<String>) -> bool`: `true` for a missing key or `null`, the value for `true` or `false`, else the note and `true`. Remove `CompactFolders`, `compact_folders(cx)` and `update_compact_folders`.

- [ ] **Step 4: Use `TreeOptions` everywhere `compact_folders` was**

  - `main.rs`: `cx.set_global(config.tree)`.
  - `app/mod.rs`: `menus` reads `tree_options(cx).compact_folders`; add `use_tree_options` and `save_tree_options`.
  - `app/window/mod.rs`: `compact_shown: bool` becomes `tree_shown: TreeOptions` (starts as `tree_options(cx)`). `toggle_compact_folders` flips `compact_folders` of `tree_options(cx)` and calls `save_tree_options`. Remove `use_compact_folders`. `compact_changed` becomes `tree_changed`: when `tree_options(cx) != tree_shown`, it keeps the new value and calls `browse.set_tree_options`. The observer in `new` observes `TreeOptions`. `reload_config` calls `use_tree_options(config.tree, cx)` when `config.tree != tree_options(cx)`; it never writes the file.
  - `browse/mod.rs`: `set_tree_options` does what `set_compact_folders` did, with `options.compact_folders`; `ensure_project` reads `tree_options(cx).compact_folders`. (Task 2 changes both.)

- [ ] **Step 5: Run every check**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no output from fmt and clippy; all tests pass, the two new ones too.

- [ ] **Step 6: Document the keys in `docs/setup.md`**

  In the `config.json` example, add `"show_build_folders": true,` and `"show_hidden_files": true,` after `"compact_folders": true,`. In the key table, the `compact_folders` row ends with "View → Compact Folders and Browse's Show popup set it too. A value that is not `true` or `false` gives a note and uses `true`", and after it come:

  - `show_build_folders`: Browse's file tree shows the build folders: folders named `target`, `build`, `out`, `dist`, `node_modules`, `.gradle` or `.kotlin`, at any depth. `true` by default. Browse's Show popup sets it. A value that is not `true` or `false` gives a note and uses `true`.
  - `show_hidden_files`: Browse's file tree shows the files and folders whose names start with a dot. It never shows `.git` and `.DS_Store`. `true` by default. Browse's Show popup sets it. A value that is not `true` or `false` gives a note and uses `true`.

### Task 2: The tree hides build folders and hidden files

**Files:**
- Modify: `src/browse/tree.rs` (`FileTree`, its tests)
- Modify: `src/browse/mod.rs` (`ensure_project`, `set_tree_options`, `active_tree_file`, the `FileTree::new` call in its tests)

**Interfaces:**
- Consumes: `crate::config::TreeOptions` (Task 1).
- Produces, in `crate::browse::tree`:
  - `pub const BUILD_FOLDERS: [&str; 7]`, the list in Global Constraints.
  - `FileTree.options: TreeOptions` (pub), in place of `compact: bool`.
  - `FileTree::new(root: PathBuf, expanded: impl IntoIterator<Item = PathBuf>, options: TreeOptions) -> Self`.
  - `FileTree::set_options(&mut self, options: TreeOptions)` in place of `set_compact`: with compact rows on, it opens the rest of each open chain, as `set_compact(true)` did.
  - `FileTree::shows_file(&self, path: &Path) -> bool`: `path` is under the root, no folder between the root and `path` is hidden, and the file's own name is not hidden.
  - Private `fn hides(&self, name: &str, is_dir: bool) -> bool`: `.git` and `.DS_Store` always; a name that starts with `.` without `show_hidden_files`; a folder in `BUILD_FOLDERS` without `show_build_folders`.

- [ ] **Step 1: Write the failing tests** in `tree.rs`'s `tests`, with two helpers there:

```rust
/// Compact rows off; build folders and hidden files as given.
fn showing(build_folders: bool, hidden_files: bool) -> TreeOptions {
    TreeOptions {
        compact_folders: false,
        show_build_folders: build_folders,
        show_hidden_files: hidden_files,
    }
}

/// The names of the root's rows with `options`.
fn names(root: &Path, options: TreeOptions) -> Vec<String> {
    let mut tree = FileTree::new(root.to_path_buf(), [], options);
    load_all(&mut tree);
    tree.rows().into_iter().map(|r| r.entry.name).collect()
}

#[test]
fn build_folders_and_hidden_files_can_be_hidden() {
    let (_dir, root) = folder(&[
        ".env", ".github/ci.yml", ".gradle/x", "node_modules/y", "src/main.rs",
        "target/z", "README.md",
    ]);
    assert_eq!(
        names(&root, showing(true, true)),
        [".github", ".gradle", "node_modules", "src", "target", ".env", "README.md"]
    );
    assert_eq!(names(&root, showing(false, true)), [".github", "src", ".env", "README.md"]);
    assert_eq!(names(&root, showing(true, false)), ["node_modules", "src", "target", "README.md"]);
    assert_eq!(names(&root, showing(false, false)), ["src", "README.md"]);
}

#[test]
fn a_build_folder_is_hidden_at_any_depth_but_a_file_with_its_name_is_not() {
    let (_dir, root) = folder(&["app/build/out.txt", "app/src/x.kt", "build"]);
    let mut tree = FileTree::new(root.clone(), [PathBuf::from("app")], showing(false, true));
    load_all(&mut tree);
    assert_eq!(
        shown(&tree),
        [row("app", 0, true), row("src", 1, false), row("build", 0, false)]
    );
}

#[test]
fn entries_the_tree_hides_do_not_break_a_chain() {
    let (_dir, root) = folder(&["src/.idea/x", "src/target/y", "src/main/x.txt"]);
    let options = TreeOptions { compact_folders: true, ..showing(false, false) };
    let mut tree = FileTree::new(root.clone(), [], options);
    load_all(&mut tree);
    tree.toggle(&root.join("src"));
    load_all(&mut tree);
    assert_eq!(shown(&tree), [row("src/main", 0, true), row("x.txt", 1, false)]);
}

#[test]
fn hidden_folders_are_not_read_and_come_back_open() {
    let (_dir, root) = folder(&[".github/workflows/ci.yml", "src/a.rs"]);
    let open = [PathBuf::from(".github"), PathBuf::from(".github/workflows")];
    let mut tree = FileTree::new(root.clone(), open, showing(true, false));
    load_all(&mut tree);
    assert!(!tree.dirs.contains_key(&root.join(".github")), "a hidden folder is not read");
    assert_eq!(shown(&tree), [row("src", 0, false)]);
    tree.set_options(showing(true, true));
    load_all(&mut tree);
    assert_eq!(
        shown(&tree),
        [
            row(".github", 0, true),
            row("workflows", 1, true),
            row("ci.yml", 2, false),
            row("src", 0, false)
        ]
    );
}

#[test]
fn a_hidden_file_has_no_row_and_the_tree_does_not_wait_for_it() {
    let (_dir, root) = folder(&["target/debug/app.d", "src/a.rs"]);
    let mut tree = FileTree::new(root.clone(), [], showing(false, true));
    load_all(&mut tree);
    let file = root.join("target/debug/app.d");
    assert!(!tree.shows_file(&file));
    tree.locate(&file);
    load_all(&mut tree);
    assert_eq!(tree.located_row(), None);
    assert_eq!(shown(&tree), [row("src", 0, false)]);
    assert!(!tree.dirs.contains_key(&root.join("target")));
}

#[test]
fn shows_file_follows_the_options() {
    let root = Path::new("/p");
    let none = FileTree::new(root.to_path_buf(), [], showing(false, false));
    assert!(none.shows_file(&root.join("src/build.rs")));
    assert!(none.shows_file(&root.join("build")), "a file named build");
    assert!(!none.shows_file(&root.join("app/build/gen.rs")));
    assert!(!none.shows_file(&root.join(".github/ci.yml")));
    assert!(!none.shows_file(&root.join("src/.env")));
    assert!(!none.shows_file(Path::new("/other/a.rs")));
    let all = FileTree::new(root.to_path_buf(), [], showing(true, true));
    assert!(all.shows_file(&root.join(".github/ci.yml")));
    assert!(all.shows_file(&root.join("app/build/gen.rs")));
    assert!(!all.shows_file(&root.join(".git/config")));
}

#[test]
fn the_project_folder_itself_is_never_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(".config/build");
    write(&root, "src/a.rs");
    assert_eq!(names(&root, showing(false, false)), ["src"]);
    let tree = FileTree::new(root.clone(), [], showing(false, false));
    assert!(tree.shows_file(&root.join("src/a.rs")));
}
```

  The existing tests take the new signature: `lists_lazily_and_flattens_expanded_dirs` uses `showing(true, true)`; `tree_of(root, compact)` uses `TreeOptions { compact_folders: compact, ..TreeOptions::default() }`; `set_compact(on)` becomes `set_options` with that value.

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test browse::tree`
Expected: FAIL to compile: `FileTree::new` takes 2 arguments; no method `set_options`, `shows_file`.

- [ ] **Step 3: Implement in `src/browse/tree.rs`**

  `rows` and `only_folder` skip the entries that `hides` names, so a hidden entry neither shows nor breaks a chain. `is_visible_dir` is also false when a folder between the root and `dir`, or `dir` itself, is hidden, so `dirs_to_load` does not read hidden folders and `located_row` stops waiting for a hidden file. Only the parts of a path below the root are checked. `list_dir` does not change.

- [ ] **Step 4: Use the options in `src/browse/mod.rs`**

  - `ensure_project`: `FileTree::new(root, expanded, crate::config::tree_options(cx))`.
  - `set_tree_options`: each project's tree gets `set_options(options)` and `invalidate(&[], true)`; then `load_tree_dirs` and `notify`. So Apply reads the open folders again.
  - `tree_file` takes the tree and returns `None` for a file that `shows_file` rejects. `active_tree_file` and both Locate buttons use it, so that file has no Locate buttons and Navigate → Locate in Project Tree is grey, as for a file outside the project. (Corrected after the final review: the buttons do not use `active_tree_file`.)
  - The test that builds `FileTree::new(PathBuf::from("/p"), Vec::new())` passes `TreeOptions::default()`.

- [ ] **Step 5: Run every check**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no output from fmt and clippy; all tests pass, the seven new ones too.

### Task 3: The Show button and popup

**Files:**
- Modify: `src/browse/mod.rs` (`BrowseView`, its `render`'s `top_row`)
- Modify: `docs/setup.md` (Browse bullets), `docs/manual-checks.md` (new section, #223 and #224), `docs/progress.md` (new section before `## Next`)

**Interfaces:**
- Consumes: `crate::config::tree_options`, `crate::app::save_tree_options` (Task 1); `BrowseView::set_tree_options` runs through the global's observer (Tasks 1 and 2).
- Produces: `BrowseView.show_draft: Option<TreeOptions>`, the popup's boxes while it is open (`None` while it is closed); `fn render_show(&self, cx: &mut Context<Self>) -> impl IntoElement`; `fn apply_show(&mut self, window: &mut Window, cx: &mut Context<Self>)`.

- [ ] **Step 1: Add the button and the popup**

  `render_show` returns a controlled `Popover::new("browse-show")` (default anchor: below the button, left-aligned):
  - `trigger`: `Button::new("browse-show-button").xsmall().ghost()`, the funnel icon, tooltip `Show in the file tree`.
  - `open(self.show_draft.is_some())`; `on_open_change` sets `show_draft` to `Some(tree_options(cx))` when the popup opens and to `None` when it closes (a click outside, Esc), and notifies.
  - `content`: reads `show_draft` through a `WeakEntity<BrowseView>`, so it always shows the current draft. Three `Checkbox`es (`show-build-folders`, `show-hidden-files`, `show-compact-folders`) with the labels from Global Constraints; each click sets its flag in the draft and notifies. Under them, right-aligned, `Button::new("show-apply").small().primary()` labeled `Apply`, which calls `apply_show`.
  - `apply_show` takes the draft (nothing when it is `None`), calls `save_tree_options` with the session's `config_dir`, and notifies, so the popup closes.
  - `top_row`'s first child is `render_show`, before Go to File….

- [ ] **Step 2: Run every check**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no output from fmt and clippy; all tests pass.

- [ ] **Step 3: Document it**

  - `docs/setup.md`, a Browse bullet before the right-click bullet: the Show button (a funnel) at the left end of the top row opens a popup with Build folders (the list), Hidden files (names that start with a dot) and Compact folders. Apply saves them in `config.json`, the file tree of every window follows, and open folders stay open. A click outside the popup closes it without changes. A file the tree hides has no row; Go to File still opens it. In the Locate bullet, the list of files without Locate buttons adds "a file that the tree hides".
  - `docs/manual-checks.md`, a section `## Show in the file tree (added 2026-12-08)` with the usual table:
    - #223 — Check: in a project with a `target` or `build` folder and dot files, open some folders, and open a second window with another project. Click the funnel at the left end of Browse's top row. Uncheck Build folders and Hidden files, then click outside the popup. Open it again; uncheck both and click Apply. Then check both again and click Apply. Expected: the popup opens under the button with three checked boxes and Apply. The click outside changes nothing, and the popup opens again with all boxes checked. After the first Apply the popup closes; the build folders and dot files leave the tree in both windows, and the other open folders stay open. After the second Apply they come back, open as before. Status: Not run.
    - #224 — Check: with Hidden files unchecked, open `.gitignore` with Go to File (⌘K). Look at the line above the editor and at Navigate. Uncheck Compact folders in the popup and click Apply; look at View → Compact Folders. Choose View → Compact Folders, then open the popup. Write `"show_hidden_files": "no"` in `config.json` and switch to RAD. Expected: `.gitignore` opens; it has no Locate buttons, and Locate in Project Tree is grey. View → Compact Folders loses its check mark after Apply, and the popup shows Compact folders checked after the menu turned it on. Switching to RAD shows one note about `show_hidden_files`, and the tree shows dot files. Status: Not run.
  - `docs/progress.md`, `## Show in the file tree (2026-12-08)` before `## Next`: what the popup does and why (the owner asked for it); `TreeOptions` replaced the `compact_folders` setting in code; the tree filters when it makes rows, so no folder is read again for a change, and Apply still reads the open folders again; `bin` is not a build folder because a Rust project keeps code in `src/bin`; the new tests by name, all of which failed first; manual checks #223 and #224.

- [ ] **Step 4: Run every check again, then build the app for the owner**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`, then `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'` as its own command; only when it prints nothing, `./scripts/package-app.sh`.
Expected: the checks pass; the package script ends without an error. Then ask the owner whether to commit.
