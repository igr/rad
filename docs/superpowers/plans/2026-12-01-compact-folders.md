# Compact Folders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Browse's file tree, a chain of folders that each hold only one folder shows as one row (`src/main/java`) and opens with one click; `config.json` and View → Compact Folders turn it on and off.

**Architecture:** The lazy tree model (`src/browse/tree.rs`) gets a `compact` flag. Rows join a folder with its only folder while the listings are read (approach A). Opening is kept in the existing `expanded` set: a click opens or closes the whole known chain, and a read of an open folder whose only entry is a folder opens that folder too. `AppConfig` gets `compact_folders`, a global carries it to Browse, and a window action writes it back.

**Tech Stack:** Rust 2024, gpui-kit 0.11 (GPUI), serde_json, tempfile (tests).

**Spec:** `docs/superpowers/specs/2026-12-01-compact-folders-design.md`

## Global Constraints

- No new dependencies.
- Config key `compact_folders`, default `true`. A value that is not a boolean gives the note `config.json compact_folders is not true or false; using true.` and uses `true`.
- Menu item: View → `Compact Folders`, checked while on. It writes `config.json` and keeps the file's other keys (like `update_theme`).
- `.git` and `.DS_Store` are not entries (`list_dir` hides them), so they never break a chain.
- A row joins at most 16 folders (`MAX_CHAIN = 16`).
- The project root has no row: its only folder is never opened by itself.
- Docs in Simple Technical English. Ask the owner before any commit.

## Review Focus

1. A file appears in a folder of a shown chain: the row must split after the reload, and the folders below stay open (test `a_chain_splits_when_a_file_appears`, Task 1).
2. The option changes while folders are open: on opens the rest of each read chain, off keeps them open as normal rows (tests `turning_compact_on_opens_the_rest_of_an_open_chain`, `turning_compact_off_keeps_the_chain_open`, Task 1).
3. A folder of a chain cannot be read: the chain ends there with the error row, no further reads (test `a_failed_folder_ends_the_chain`, Task 1).
4. A folder whose only entry is a link to itself: reading stops after 16 folders (test `a_folder_loop_stops_after_sixteen_folders`, Task 1).
5. A hand-edited `compact_folders` with a wrong type: note and `true`, the rest of the file still applies (test `compact_folders_is_on_unless_the_file_says_false`, Task 2).

---

### Task 1: Compact rows in the tree model

**Files:**
- Modify: `src/browse/tree.rs` (struct `FileTree`, `new`, `finish_loading`, `toggle`, `push_rows`; new helpers; tests)

**Interfaces:**
- Produces: `pub compact: bool` field on `FileTree` (false after `new`); `pub fn set_compact(&mut self, on: bool)`; `pub const MAX_CHAIN: usize = 16`. `rows()`, `dirs_to_load()`, `toggle()`, `reveal()`, `expanded_relative()` keep their signatures. A compact row's `entry.name` is the joined name (`"src/main/java"`), `entry.path` is the head folder (`<root>/src`), `expanded` is whether the head is in `expanded`.

- [ ] **Step 1: Write the failing tests** in the tests module of `src/browse/tree.rs`. Helpers: `fn load_all(tree: &mut FileTree)` reads every `dirs_to_load()` with `list_dir` through `finish_loading` until none is left, and panics after 100 rounds; `fn shown(tree: &FileTree) -> Vec<(String, usize, bool)>` maps rows to `(name or note, depth, expanded)`. Fixture F (a tempdir): `README.md`, `src/main/java/Main.java`, `src/main/java/com/acme/App.java`. Unless a test says otherwise, `tree.compact = true` right after `FileTree::new(root, [])`, then `load_all`.

```rust
#[test] fn a_chain_of_single_folders_is_one_row() {
    // F: before the first click "src" is not read, so it shows its own name.
    assert_eq!(shown(&tree), [("src".into(), 0, false), ("README.md".into(), 0, false)]);
    tree.toggle(&root.join("src")); load_all(&mut tree);
    assert_eq!(shown(&tree), [("src/main/java".into(), 0, true), ("com".into(), 1, false),
        ("Main.java".into(), 1, false), ("README.md".into(), 0, false)]);
    assert_eq!(tree.rows()[0].entry.path, root.join("src"));
}
#[test] fn one_click_closes_a_chain_and_keeps_its_name() {
    // F, src opened and loaded; then:
    tree.toggle(&root.join("src"));
    assert_eq!(shown(&tree), [("src/main/java".into(), 0, false), ("README.md".into(), 0, false)]);
    assert!(tree.expanded_relative().is_empty());
    tree.toggle(&root.join("src"));
    assert!(tree.dirs_to_load().is_empty(), "the chain is known, nothing to read");
    assert_eq!(shown(&tree)[0], ("src/main/java".into(), 0, true));
    assert_eq!(tree.expanded_relative(), [PathBuf::from("src"), PathBuf::from("src/main"), PathBuf::from("src/main/java")]);
}
#[test] fn a_chain_stops_at_a_folder_with_a_file_or_two_folders() {
    // a/b/c/x.txt, a/b/d/y.txt, e/f.txt, e/g/h.txt; open a and e.
    assert_eq!(shown(&tree), [("a/b".into(), 0, true), ("c".into(), 1, false), ("d".into(), 1, false),
        ("e".into(), 0, true), ("g".into(), 1, false), ("f.txt".into(), 1, false)]);
}
#[test] fn hidden_names_do_not_break_a_chain() {
    // src/.DS_Store, src/main/x.txt; open src.
    assert_eq!(shown(&tree), [("src/main".into(), 0, true), ("x.txt".into(), 1, false)]);
}
#[test] fn without_compact_the_tree_is_as_before() {
    // F with compact = false; open src.
    assert_eq!(shown(&tree), [("src".into(), 0, true), ("main".into(), 1, false), ("README.md".into(), 0, false)]);
}
#[test] fn the_roots_only_folder_stays_closed() {
    // src/main/x.txt and an empty .git folder only.
    assert_eq!(shown(&tree), [("src".into(), 0, false)]);
    assert!(tree.dirs_to_load().is_empty());
}
#[test] fn revealing_a_file_in_a_chain_shows_it() {
    let file = root.join("src/main/java/com/acme/App.java");
    tree.reveal(&file); load_all(&mut tree);
    assert_eq!(shown(&tree), [("src/main/java".into(), 0, true), ("com/acme".into(), 1, true),
        ("App.java".into(), 2, false), ("Main.java".into(), 1, false), ("README.md".into(), 0, false)]);
    assert_eq!(tree.selected, Some(file));
}
#[test] fn a_chain_splits_when_a_file_appears() {
    // F, src opened and loaded; then write src/main/notes.txt:
    assert!(tree.invalidate(&[root.join("src/main/notes.txt")], false)); load_all(&mut tree);
    assert_eq!(shown(&tree), [("src/main".into(), 0, true), ("java".into(), 1, true), ("com".into(), 2, false),
        ("Main.java".into(), 2, false), ("notes.txt".into(), 1, false), ("README.md".into(), 0, false)]);
}
#[test] fn turning_compact_on_opens_the_rest_of_an_open_chain() {
    // F with compact = false; open src; load_all; then:
    tree.set_compact(true); load_all(&mut tree);
    assert_eq!(shown(&tree)[0], ("src/main/java".into(), 0, true));
}
#[test] fn turning_compact_off_keeps_the_chain_open() {
    // F, src opened and loaded; then:
    tree.set_compact(false);
    assert_eq!(shown(&tree), [("src".into(), 0, true), ("main".into(), 1, true), ("java".into(), 2, true),
        ("com".into(), 3, false), ("Main.java".into(), 3, false), ("README.md".into(), 0, false)]);
}
#[test] fn a_failed_folder_ends_the_chain() {
    // F; open src; finish_loading(src, Ok(list_dir(src))); finish_loading(src/main, Err("denied")).
    assert_eq!(shown(&tree), [("src/main".into(), 0, true), ("Cannot list folder: denied".into(), 1, false),
        ("README.md".into(), 0, false)]);
    assert!(tree.dirs_to_load().is_empty());
}
#[test] fn a_folder_loop_stops_after_sixteen_folders() {
    // src/loop is a symlink to src; open src; load_all must end.
    let rows = shown(&tree);
    let name = std::iter::once("src").chain(std::iter::repeat_n("loop", MAX_CHAIN - 1)).collect::<Vec<_>>().join("/");
    assert_eq!(rows[0], (name, 0, true));
    assert_eq!(rows[1], ("loop".into(), 1, false));
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -q browse::tree`
Expected: compile errors for `compact`, `set_compact`, `MAX_CHAIN` (the feature is missing), and no other error.

- [ ] **Step 3: Implement in `src/browse/tree.rs`**
- `fn only_folder(&self, dir: &Path) -> Option<&Entry>`: the single entry of a `Loaded` listing when it is a folder.
- `fn chain(&self, head: &Path) -> Vec<PathBuf>`: `[head]`, and while `compact` and the list is shorter than `MAX_CHAIN`, append `only_folder(last)`.
- `fn chain_depth(&self, dir: &Path) -> usize`: how many folders of a chain end at `dir` (1 for a head): walk up while the parent is not the root and `only_folder(parent)` is `dir`.
- `finish_loading`: after storing the listing, when `compact`, `dir != root`, `dir` is in `expanded`, and `chain_depth(dir) < MAX_CHAIN`, insert `only_folder(dir)` into `expanded`.
- `toggle(dir)`: with `compact`, open or close every folder of `chain(dir)`; without it, as now.
- `set_compact(on)`: set the flag; when on, repeat until nothing changes: every listed folder in `expanded` (not the root) whose `only_folder` exists and whose `chain_depth < MAX_CHAIN` puts that folder in `expanded`.
- `push_rows`: a folder entry becomes one row for `chain(&e.path)`: the name is the folder names joined with `/`, the path is the head, `expanded` is `self.expanded.contains(head)`, and an open row's children come from `push_rows(last folder, depth + 1)`.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test -q browse::tree`
Expected: all tree tests pass, also `lists_lazily_and_flattens_expanded_dirs` (it keeps `compact` false).

### Task 2: The `compact_folders` setting

**Files:**
- Modify: `src/config.rs` (`AppConfig`, `Default`, `Notes` and `Notes::all`, `from_value`, new global and writer, tests)

**Interfaces:**
- Produces: `AppConfig.compact_folders: bool`; `pub struct CompactFolders(pub bool)` with `impl gpui_kit::Global`; `pub fn update_compact_folders(dir: &Path, on: bool) -> io::Result<()>`; `Notes.compact_folders: Option<String>`, included in `Notes::all()`.

- [ ] **Step 1: Write the failing tests** in `src/config.rs` tests:

```rust
#[test] fn compact_folders_is_on_unless_the_file_says_false() {
    // No file: the default, and the written file has the key.
    let (config, _) = load(dir.path());
    assert!(config.compact_folders);
    assert_eq!(read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap()["compact_folders"], true);
    // false is read.
    fs::write(config_path(dir.path()), r#"{"compact_folders": false}"#).unwrap();
    assert!(!load(dir.path()).0.compact_folders);
    // A wrong type: a note, true, and the other keys still apply.
    fs::write(config_path(dir.path()), r#"{"compact_folders": "no", "theme": "default-dark"}"#).unwrap();
    let (config, notes) = load(dir.path());
    assert!(config.compact_folders);
    assert_eq!(config.theme, "default-dark");
    assert_eq!(notes.compact_folders.as_deref(), Some("config.json compact_folders is not true or false; using true."));
}
#[test] fn the_menu_writes_compact_folders_and_keeps_the_rest() {
    fs::write(config_path(dir.path()), r#"{"theme": "default-dark", "shell_commands": []}"#).unwrap();
    update_compact_folders(dir.path(), false).unwrap();
    let (config, _) = load(dir.path());
    assert!(!config.compact_folders);
    assert_eq!(config.theme, "default-dark");
    assert!(config.shell_commands.is_empty());
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -q compact_folders`
Expected: compile errors for `compact_folders` and `update_compact_folders`.

- [ ] **Step 3: Implement**: the field (default `true`), its reading in `from_value` with the note of the Global Constraints, the note in `Notes::all()`, the global, and `update_compact_folders` written like `update_theme` (read the raw JSON, set the key, `write_atomic`).

- [ ] **Step 4: Run all tests**

Run: `cargo test -q`
Expected: all pass (the existing `missing_config_is_written_with_defaults` also, since the default config now has the key).

### Task 3: Browse, the window and View → Compact Folders

**Files:**
- Modify: `src/main.rs` (set the global at start), `src/app/mod.rs` (action `ToggleCompactFolders` in `actions!`, the View menu item), `src/app/window/mod.rs` (the action handler, `reload_config`), `src/browse/mod.rs` (new trees get the flag; `set_compact_folders`)
- Docs: `docs/setup.md`, `docs/progress.md`, `docs/manual-checks.md`

**Interfaces:**
- Consumes: `FileTree::compact`, `FileTree::set_compact` (Task 1); `CompactFolders`, `update_compact_folders`, `AppConfig.compact_folders` (Task 2).
- Produces: `BrowseView::set_compact_folders(&mut self, on: bool, cx: &mut Context<Self>)`: `set_compact(on)` on every project's tree, then `load_tree_dirs` and `notify`.

- [ ] **Step 1: Wire it**
- `main.rs`: `cx.set_global(config::CompactFolders(config.compact_folders))` beside `ShellCommands`.
- `app/mod.rs`: add `ToggleCompactFolders` to `actions!`; in `set_menus`, after `Toggle Outline`: `MenuItem::action("Compact Folders", ToggleCompactFolders).checked(on)`, with `on` from `cx.try_global::<CompactFolders>()` (default `true`).
- `browse/mod.rs`: where a `ProjectBrowse` is made, set `tree.compact` from the global; add `set_compact_folders`.
- `window/mod.rs`: the handler writes the new value with `update_compact_folders` (a failure is a notification, as for the theme), sets the global, calls `browse.set_compact_folders`, and `set_menus`. `reload_config` does the same three when the file's value differs from the global.

- [ ] **Step 2: Build and run all tests**

Run: `cargo clippy --all-targets && cargo test -q`
Expected: no warnings; all tests pass.

- [ ] **Step 3: Docs**
- `docs/setup.md`: add `"compact_folders": true` to the config example and a table row: joins a chain of folders that each hold only one folder into one row (`src/main/java`) in Browse's file tree; `true` by default; View → Compact Folders sets it too.
- `docs/progress.md`: a section "Compact folders (2026-12-01)" with what changed and the test table.
- `docs/manual-checks.md`: check #87: open java-maven's `src` in Browse (compact on): one row `src/main/java`, one click opens and closes it; View → Compact Folders turns it off (check mark goes, normal rows stay open) and on again; `config.json` follows; a hand edit to `false` applies when RAD becomes active.

- [ ] **Step 4: Ask the owner to commit** (the owner's rule: ask before every commit).
