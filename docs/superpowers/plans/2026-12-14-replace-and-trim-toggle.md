# Replace in File and the Trim Menu Option Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Edit → Replace in File (⌥⌘F) opens the editor's find bar with its Replace row, and Edit → Trim Trailing Spaces on Save turns the trim of edited lines on and off.

**Architecture:** Replace uses the engine's own Replace (`open_search(true)`); RAD only adds the action, the key, the menu item and a Browse handler that enters edit mode first. The trim option is a checked menu item that writes `trim_edited_lines` into `config.json` and sets the `TrimEditedLines` global, the way View → Show Hidden Files writes the tree options.

**Tech Stack:** Rust, GPUI, gpui-component 0.11.0 (`gpui_kit`), editor engine gpui-base 0.11.0.

**Spec:** `docs/superpowers/specs/2026-12-14-replace-and-trim-toggle-design.md`

## Global Constraints

- Key: ⌥⌘F in Browse: `KeyBinding::new("alt-cmd-f", ReplaceInFile, Some(BROWSE_CONTEXT))`. No other key changes.
- Labels, exactly: "Replace in File" (after "Find in File"), "Trim Trailing Spaces on Save" (after "Toggle Edit Mode", checked while on).
- `config.json` key `trim_edited_lines`, default `true`; writing it keeps every other key.
- What the trim does does not change.
- The owner commits; ask first. One long imperative subject line, no body.

## Review Focus

- ⌥⌘F on a tab in view mode: edit mode turns on and the find bar shows its Replace row at once. GPUI only: manual check #252.
- ⌥⌘F on a tab already in edit mode, with unsaved changes: it stays in edit mode; nothing is saved. GPUI only: #252.
- ⌥⌘F on a file that cannot be edited (outside the project and its checkout, binary, too large, still loading): ⌘E's note shows, the find bar opens without the Replace row, and the tab stays in view mode. GPUI only: #252.
- The check follows the value in every window and in the command palette: at once after a click, and after a hand edit of `config.json` when a window becomes active. Test: `the_trim_option_is_checked_only_while_it_is_on` (Task 2); GPUI part: #253.
- `config.json` cannot be written: a note says so, and the new value applies anyway. GPUI only: #253.

---

### Task 1: Write the trim setting

**Files:**
- Modify: `src/config.rs` (after `update_tree_options`; test after `saving_the_tree_settings_keeps_the_rest_of_the_file`)

**Interfaces:**
- Produces: `pub fn update_trim_edited_lines(dir: &Path, on: bool) -> io::Result<()>`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn saving_the_trim_setting_keeps_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = r#"{"theme": "default-dark", "show_hidden_files": false}"#;
    fs::write(config_path(dir.path()), file).unwrap();
    update_trim_edited_lines(dir.path(), false).unwrap();
    let (config, _) = load(dir.path());
    assert!(!config.trim_edited_lines);
    assert_eq!(config.theme, "default-dark");
    assert!(!config.tree.show_hidden_files);
    update_trim_edited_lines(dir.path(), true).unwrap();
    assert!(load(dir.path()).0.trim_edited_lines);
}
```

- [ ] **Step 2: Run it.** `cargo test --locked config::` — Expected: compile error, `update_trim_edited_lines` not found.
- [ ] **Step 3: Implement `update_trim_edited_lines`** as `update_tree_options` does: `current_value`, set `value["trim_edited_lines"]`, `to_vec_pretty`, `write_atomic`.
- [ ] **Step 4: Run it.** `cargo test --locked config::` — Expected: PASS.

### Task 2: Edit menu, actions, key and handlers

**Files:**
- Modify: `src/app/mod.rs` (actions, key list, `menus`, new `edit_menu`, `use_trim_edited_lines`, `save_trim_edited_lines`, tests next to the View menu tests)
- Modify: `src/app/window/mod.rs` (the `ToggleTrimEditedLines` handler next to `ToggleCompactFolders`; `reload_config`)
- Modify: `src/browse/mod.rs` (the `ReplaceInFile` handler next to `FindInFile`; `replace_in_file`)

**Interfaces:**
- Consumes: `config::update_trim_edited_lines` (Task 1), `config::trim_edited_lines(cx)`, `config::TrimEditedLines`.
- Produces: actions `ReplaceInFile` (after `FindInFile`) and `ToggleTrimEditedLines` (after `ToggleCompactFolders`); `fn edit_menu(trim: bool) -> Menu`; `pub fn use_trim_edited_lines(on: bool, cx: &mut App)` (sets the global, then `set_menus`); `pub fn save_trim_edited_lines(dir: &Path, on: bool, window: &mut Window, cx: &mut App)` (writes; on error the note "Could not save the trim setting: {e}"; then `use_trim_edited_lines`).

- [ ] **Step 1: Write the failing tests** (they use the module's `menu_text`)

```rust
#[test]
fn the_edit_menu_has_replace_after_find_and_the_trim_option_last() {
    let items: Vec<String> = edit_menu(true).items.iter().map(menu_text).collect();
    let find = items.iter().position(|t| t == "Find in File (rad::FindInFile)").unwrap();
    assert_eq!(
        items[find..],
        [
            "Find in File (rad::FindInFile)",
            "Replace in File (rad::ReplaceInFile)",
            "Find Next (rad::FindNext)",
            "Find Previous (rad::FindPrevious)",
            "Find in Project… (rad::FindInProject)",
            "-",
            "Toggle Edit Mode (rad::ToggleEditMode)",
            "✓ Trim Trailing Spaces on Save (rad::ToggleTrimEditedLines)",
        ]
    );
}

#[test]
fn the_trim_option_is_checked_only_while_it_is_on() {
    let items: Vec<String> = edit_menu(false).items.iter().map(menu_text).collect();
    assert_eq!(items.last().unwrap(), "Trim Trailing Spaces on Save (rad::ToggleTrimEditedLines)");
    assert!(!items.iter().any(|t| t.starts_with("✓ ")));
}
```

- [ ] **Step 2: Run them.** `cargo test --locked app::tests::the_` — Expected: compile errors for `edit_menu`, `ReplaceInFile`, `ToggleTrimEditedLines`.
- [ ] **Step 3: Implement.**
  - The two actions, the key, `edit_menu` (the Edit menu moved out of `menus`, which calls `edit_menu(crate::config::trim_edited_lines(cx))`), `use_trim_edited_lines`, `save_trim_edited_lines`.
  - Window: on `ToggleTrimEditedLines`, `save_trim_edited_lines(config_dir, !trim_edited_lines(cx), …)`. `reload_config` calls `use_trim_edited_lines` only when the file's value differs from the global, in place of its `set_global`.
  - Browse `replace_in_file(&mut self, window, cx)`: no active tab → return. A tab not in edit mode → `toggle_edit` first (never on a tab in edit mode: that would leave it). Then as the `FindInFile` handler: `tab.source = true`, focus the editor, and `open_search(true, cx)`; before it, `set_readonly(false, cx)` on the editor when the tab is in edit mode, because the element applies `.readonly(!editing)` only at the next render.
- [ ] **Step 4: Run them.** `cargo test --locked app::` and `cargo build --locked` — Expected: PASS, no warnings.

The handlers have no unit test: RAD has no GPUI view tests. Manual checks #252 and #253 cover them.

### Task 3: Docs

**Files:**
- Modify: `docs/setup.md` (the Find in File passage; the `trim_edited_lines` row; the edit-mode passage), `docs/manual-checks.md` (a new section with #252 and #253), `docs/progress.md` (a section before `## Next`; #252 and #253 in Next item 1)

- [ ] **Step 1:** setup.md: after Find in File, Replace in File (⌥⌘F, Edit → Replace in File): the find bar with its Replace row; a tab in view mode goes to edit mode first; a file that cannot be edited gets Find only. The `trim_edited_lines` row and the edit-mode passage name Edit → Trim Trailing Spaces on Save.
- [ ] **Step 2:** manual-checks.md: "## Replace in File and the trim option (added 2026-12-14)": #252 for the three ⌥⌘F Review Focus lines, a Markdown preview, Replace All, ⌘Z and the trim at the next save; #253 for the check in two windows and in the palette, a hand edit of `config.json`, and a read-only `config.json`. Status "Not run".
- [ ] **Step 3:** progress.md: "## Replace in File and the trim option in the Edit menu (2026-12-14)": the request, the links to the design and the plan, how it works, the tests that failed first, #252 and #253 not run; add them to Next item 1.

### Final

- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`. Expected: clean, all pass.
- [ ] Final review of the whole change; then ask the owner to commit.
