# Trim edited lines Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When Browse saves a file in edit mode, it removes the spaces and tabs at the end of the lines that are new or changed since the tab loaded the file.

**Architecture:** A pure function in `src/browse/document.rs` diffs the loaded text and the editor's text line by line (`similar`) and gives the byte ranges to cut. `save_tab` applies them with the editor's `replace_all` (one undo step), restores the selection and the scroll position, and writes the file as today. The tab keeps the text it loaded in a new field that only `show_text` sets. A `config.json` flag turns the trim off.

**Tech Stack:** Rust, GPUI (gpui-pre 0.3.14), gpui-component 0.11.0 (`gpui_kit`), `similar` 2.7.

**Spec:** `docs/superpowers/specs/2026-12-14-trim-edited-lines-design.md`

## Global Constraints

- Only `' '` and `'\t'` are cut. The `\r` of a CRLF line end stays.
- Edited lines are the lines that differ from `Tab::loaded`. Only `show_text` sets it; RAD's own saves never change it.
- Language `"markdown"`: a run of two or more spaces (no tab) after other text on the line stays. Language `"diff"`: nothing is cut.
- The diff has 100 ms. When it takes longer, nothing is cut.
- The cursor's line stays only when the save lets editing go on: ⌘S, the editor's Blur, and ▶ of a justfile recipe.
- `config.json` key `trim_edited_lines`, `true` by default. A wrong value gives the note "config.json trim_edited_lines is not true or false; using true." (the existing `flag` helper).
- The owner's rules: prefer editing existing files (the function goes into `document.rs`), no needless comments, no commits without the owner's OK.

## Review Focus

- A line that the user did not touch keeps its end spaces, also between edited lines and after earlier saves. Test: `only_new_and_changed_lines_lose_their_end_spaces` (Task 1).
- The caret and the selection stay on the same text when lines above them lose spaces. Test: `offsets_move_back_by_the_cut_bytes_before_them` (Task 1); manual check #250.
- CRLF files, text that is not ASCII before the spaces, and a last line without a line end. Test: `crlf_line_ends_and_text_before_the_spaces_stay` (Task 1).
- A file that an agent changes on disk while its tab is in edit mode without unsaved changes: the next save cuts nothing on the agent's lines. GPUI only: manual check #250.
- A space typed at the end of a line, then a switch to the Terminal: the space stays while the caret is on that line. GPUI only: manual check #250.

---

### Task 1: The trim rules

**Files:**
- Modify: `Cargo.toml` (`similar = "2.7"` between `serde_json` and `smol`), `Cargo.lock`
- Modify: `src/browse/document.rs` (new functions after `save_file`, tests in its `mod tests`)

**Interfaces:**
- Produces: `pub fn spaces_to_trim(loaded: &str, text: &str, keep: Option<usize>, language: &str) -> Vec<Range<usize>>` (ascending, disjoint byte ranges of `text`; `keep` is a byte offset of `text` whose line is not cut), `pub fn cut_ranges(text: &str, cuts: &[Range<usize>]) -> String`, `pub fn offset_after_cuts(offset: usize, cuts: &[Range<usize>]) -> usize` (an offset inside a cut goes to the cut's start).

- [ ] **Step 1: Write the failing tests** in `document.rs`'s `mod tests`

```rust
#[test]
fn only_new_and_changed_lines_lose_their_end_spaces() {
    let (loaded, text) = ("a  \nb\nc\n", "a  \nb x \n\t\nc\n");
    assert_eq!(cut_ranges(text, &spaces_to_trim(loaded, text, None, "rust")), "a  \nb x\n\nc\n");
    assert!(spaces_to_trim(text, text, None, "rust").is_empty());
}

#[test]
fn the_line_of_keep_is_not_cut() {
    let text = "x \ny \n";
    assert_eq!(cut_ranges(text, &spaces_to_trim("", text, Some(4), "rust")), "x\ny \n");
    assert_eq!(cut_ranges(text, &spaces_to_trim("", text, Some(2), "rust")), "x \ny\n");
}

#[test]
fn crlf_line_ends_and_text_before_the_spaces_stay() {
    let text = "a\r\nž \t\r\nlast  ";
    assert_eq!(cut_ranges(text, &spaces_to_trim("a\r\n", text, None, "rust")), "a\r\nž\r\nlast");
}

#[test]
fn markdown_keeps_two_or_more_spaces_after_text() {
    let text = "one  \ntwo   \nthree \nfour \t\n   \n";
    assert_eq!(
        cut_ranges(text, &spaces_to_trim("", text, None, "markdown")),
        "one  \ntwo   \nthree\nfour\n\n"
    );
}

#[test]
fn diff_files_are_not_cut() {
    assert!(spaces_to_trim("", "+a \n \n", None, "diff").is_empty());
}

#[test]
fn offsets_move_back_by_the_cut_bytes_before_them() {
    let cuts = [2..4, 7..8];
    assert_eq!(offset_after_cuts(1, &cuts), 1);
    assert_eq!(offset_after_cuts(3, &cuts), 2);
    assert_eq!(offset_after_cuts(4, &cuts), 2);
    assert_eq!(offset_after_cuts(9, &cuts), 6);
}
```

- [ ] **Step 2: Run** `cargo test --locked browse::document::tests`. Expected: does not compile (`spaces_to_trim`, `cut_ranges`, `offset_after_cuts` not found).

- [ ] **Step 3: Add the dependency.** `similar = "2.7"` in `Cargo.toml`; run `cargo check --offline` once (without `--locked`) so `Cargo.lock` lists `similar` for `rad`. Expected: `git diff Cargo.lock` adds only that line.

- [ ] **Step 4: Implement** the three functions. Split both texts into lines with `split_inclusive('\n')`; a line's content has no `\n` and no `\r` before it. Diff the contents with `similar::capture_diff_slices_deadline(Algorithm::Myers, ..)` and a deadline of `Instant::now() + DIFF_TIME` (`const DIFF_TIME: Duration = Duration::from_millis(100)`); when the call took `DIFF_TIME` or more, return no cuts. The edited lines are the `new_range()` of the `Insert` and `Replace` ops. The line of `keep` is the number of `\n` bytes before it. Return early for language `"diff"` and when `loaded == text`.

- [ ] **Step 5: Run** `cargo test --locked browse::document::tests`. Expected: PASS.

### Task 2: The config switch

**Files:**
- Modify: `src/config.rs` (`AppConfig`, its `Default`, `from_value`, `Notes` and `Notes::all`, a global and its reader, tests), `src/main.rs` (startup globals), `src/app/window/mod.rs` (`reload_config`)

**Interfaces:**
- Produces: `AppConfig::trim_edited_lines: bool` (after `tree`, so the key follows `show_hidden_files`), `pub struct TrimEditedLines(pub bool)` with `impl gpui_kit::Global`, `pub fn trim_edited_lines(cx: &gpui_kit::App) -> bool` (`true` when the global is not set), `Notes::editor: Vec<String>`.

- [ ] **Step 1: Write the failing test** in `config.rs`'s tests, and put `"trim_edited_lines"` after `"show_hidden_files"` in the key list of `missing_settings_are_added_with_the_values_in_use`

```rust
#[test]
fn trim_edited_lines_is_on_unless_the_file_says_false() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load(dir.path()).0.trim_edited_lines);
    let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
    assert_eq!(written["trim_edited_lines"], true);
    fs::write(config_path(dir.path()), r#"{"trim_edited_lines": false}"#).unwrap();
    assert!(!load(dir.path()).0.trim_edited_lines);
    fs::write(config_path(dir.path()), r#"{"trim_edited_lines": "no"}"#).unwrap();
    let (config, notes) = load(dir.path());
    assert!(config.trim_edited_lines);
    assert_eq!(notes.editor, ["config.json trim_edited_lines is not true or false; using true."]);
    assert!(notes.all().contains(&notes.editor[0]));
}
```

- [ ] **Step 2: Run** `cargo test --locked config::`. Expected: does not compile (`trim_edited_lines`, `editor` not found).

- [ ] **Step 3: Implement.** `from_value` reads the key with `flag(value, "trim_edited_lines", &mut notes.editor)`. `main.rs` and `reload_config` set `TrimEditedLines(config.trim_edited_lines)` next to `ShellCommands`.

- [ ] **Step 4: Run** `cargo test --locked config::`. Expected: PASS.

### Task 3: Trim on save in Browse

**Files:**
- Modify: `src/browse/mod.rs` (`Tab`, `new_tab`, `sync_tabs`, `show_text`, `save_active`, `toggle_edit`, `save_tab`, `save_all`, `request_close_tab`, the Blur handler in `new_tab`, the ▶ strip's click)

**Interfaces:**
- Consumes: Task 1's three functions; Task 2's `crate::config::trim_edited_lines(cx)`.
- Produces: `Tab::loaded: Option<Arc<str>>`; `fn show_text(tab: &mut Tab, text: Option<&Arc<str>>, revision: u64, window: &mut Window, cx: &mut App)`; `fn save_tab(&mut self, editor: &Entity<EditorState>, editing_goes_on: bool, window: &mut Window, cx: &mut Context<Self>) -> bool`; `fn trim_editor(editor: &mut EditorState, loaded: &str, editing_goes_on: bool, language: &str, window: &mut Window, cx: &mut Context<EditorState>)`.

- [ ] **Step 1: Ruling, no new unit test.** RAD has no GPUI view tests; the rules are tested in Task 1, and manual check #250 (Task 4) covers the editor part.

- [ ] **Step 2: Implement.**
  - `show_text` sets `tab.loaded = text.cloned()` and shows `text` or `""`; `sync_tabs` passes `text.as_ref()`. `new_tab` starts with `loaded: None`.
  - `save_tab` returns `true` at once for a tab that is not in edit mode (in place of the `!tab.dirty` check). When `trim_edited_lines(cx)` holds and `tab.loaded` is set, it calls the helper. Then it returns `true` when the editor's text equals the document's text; otherwise it writes as today.
  - `trim_editor`: `keep = editing_goes_on.then(|| editor.cursor())`; with cuts, it keeps `selected_range()` and `scroll_offset()`, calls `replace_all(cut_ranges(..))`, then `set_selected_range` with both ends through `offset_after_cuts`, and `set_scroll_offset`.
  - `save_active`, the Blur handler and the ▶ strip pass `true`; `toggle_edit`, `request_close_tab` and `save_all` pass `false`. `save_all` takes every tab in edit mode (`t.editing`), not only `t.dirty`.

- [ ] **Step 3: Run** `cargo test --locked browse::`. Expected: PASS.

### Task 4: Docs

**Files:**
- Modify: `docs/setup.md` (the `config.json` example and key table, the edit-mode passage), `docs/manual-checks.md` (new section with #250), `docs/progress.md` (a section before `## Next`, #250 in Next item 1)

- [ ] **Step 1:** setup.md: `"trim_edited_lines": true` after `"show_hidden_files": true` in the example; a table row after `show_hidden_files` (what it does, `true` by default, the note on a wrong value); in the edit-mode passage, what each save trims, the caret's line until editing ends, Markdown and diff files, one ⌘Z, and that several cursors become one after a save that trims.
- [ ] **Step 2:** manual-checks.md: "## Trim edited lines (added 2026-12-14)" with #250 covering the Review Focus lines, ⌘Z, ⌘E, Markdown, a CRLF file and `"trim_edited_lines": false`, in a sandbox; status "Not run".
- [ ] **Step 3:** progress.md: "## Trim the spaces at the end of edited lines (2026-12-14)" with the request, the links to the design and the plan, how it works, the tests that failed first, and #250 not run; add #250 to the "Not run yet" list.

### Final

- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`. Expected: clean, all tests pass.
- [ ] Final review of the whole change; then ask the owner to commit.
