# Browse Preview Tabs and Open with Default App Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A single click in Browse's tree shows a file in one preview tab (italic name) that the next click reuses; a double click, ⌘E or a double click on the tab keeps it; binary and too-large files get an "Open with Default App" button.

**Architecture:** `Tab` gets a `preview` flag. A pure `tab_place` decides whether a file shows its own tab, replaces the file of the preview tab, or gets a new tab. `open_tab` takes a `preview` argument; `open_location` keeps opening kept tabs, and a new `open_preview` serves the tree's single click. `SavedDocument` saves the flag. The button dispatches the tree menu's `OpenWithDefaultApp` action.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11, serde.

**Spec:** `docs/superpowers/specs/2026-12-07-browse-preview-tabs-design.md`

## Global Constraints

- Button label, exactly: `Open with Default App` (the tree's right-click menu item).
- Only the tree's single click opens a preview tab. Go to File, Find in Project, Definition, References, Back/Forward and the restore at start open kept tabs.
- Showing a file that already has a tab never changes that tab's mode. Only a double click in the tree, ⌘E, or a double click on the tab keeps a preview tab.
- At most one preview tab per project.
- `projects.json`: `preview` is written only when true; a missing `preview` reads as false.
- "Preview" already names the Markdown view (`Tab::source`, `document::has_preview`): code comments say "preview tab" for the new mode.
- Do not commit. The owner approves commits; one commit at the end.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` (one name filter per `cargo test` run).

## Review Focus

- A single click that replaces the preview tab's file must release the old document (the `docs` entry, `loading`, and `document_closed` to the language server) when no other tab shows it, exactly as `close_tab` does. (Inspection; manual check #186.)
- A double click in the tree must leave one tab for the file, kept: the second click keeps the tab the first click made. (`tab_place` test `a_file_with_a_tab_shows_that_tab`; manual check #186.)
- After the preview tab closes, the next single click adds a new preview tab at the end. (`a_single_click_without_a_preview_tab_adds_one`.)
- A hand-edited `projects.json` with two tabs marked `preview` restores both tabs and only the first as the preview tab. (Inspection of the restore loop.)
- ⌘E refused (binary file, still loading) leaves the preview tab as it was. (Inspection of `toggle_edit`.)

---

### Task 1: Open with Default App for binary and too-large files

**Files:**
- Modify: `src/browse/document.rs` (new function after `Content::describe`; tests in its `mod tests`)
- Modify: `src/browse/mod.rs` (`render_editor`, the `match message` branch near line 2560)
- Modify: `docs/manual-checks.md` (row #187 before `## End-to-end walkthrough (M6)`)

**Interfaces:**
- Produces: `pub fn default_app_path<'a>(uri: &'a DocUri, content: &Content) -> Option<&'a Path>` in `document.rs`.

- [ ] **Step 1: Write the failing test** in `document.rs` tests:

```rust
#[test]
fn binary_and_too_large_files_offer_their_default_app() {
    let file = DocUri::File("/p/app.bin".into());
    assert_eq!(default_app_path(&file, &Content::Binary { size: 3 }), Some(Path::new("/p/app.bin")));
    assert_eq!(default_app_path(&file, &Content::TooLarge { size: 9 }), Some(Path::new("/p/app.bin")));
    assert_eq!(default_app_path(&file, &Content::Text("a".into())), None);
    assert_eq!(default_app_path(&file, &Content::Missing), None);
    let not_a_file = DocUri::Virtual("jdt://contents/a.class".into());
    assert_eq!(default_app_path(&not_a_file, &Content::Binary { size: 3 }), None);
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --locked binary_and_too_large_files_offer_their_default_app`
Expected: FAIL to compile, `cannot find function default_app_path`.

- [ ] **Step 3: Implement `default_app_path`**: `Some(path)` only for `DocUri::File(path)` with `Content::Binary { .. }` or `Content::TooLarge { .. }`.

- [ ] **Step 4: Show the button.** In `render_editor`, the `Some(m)` branch keeps its `Label` and, when `default_app_path(&tab.uri, &entry.content)` is `Some(path)`, adds below it `Button::new("open-default-app").small().label("Open with Default App")` whose click runs `window.dispatch_action(Box::new(OpenWithDefaultApp { path: path.to_path_buf() }), cx)`. Give the column `.gap_2()` so the two lines do not touch.

- [ ] **Step 5: Run it to see it pass**

Run: `cargo test --locked binary_and_too_large_files_offer_their_default_app`
Expected: PASS.

- [ ] **Step 6: Add manual check #187** to `docs/manual-checks.md`: open a binary file (for example a `.zip`) and a text file over the size limit from the tree. Expected: under the message a button "Open with Default App"; a click opens the file in its default app (the same as the tree's right-click item). A Git version of a binary file in Review → Open in Browse has the message and no button. Status `Not run`.

### Task 2: Preview tabs

**Files:**
- Modify: `src/browse/mod.rs`: `Tab` (line 68), `open_location` and `open_tab` (587–692), `activate_tab` area, `toggle_edit` (881), `close_tab` (1023), `restore_entry` (1078), the restore loop (454), the tree row's `on_click` (2057), `render_tabs` (2255), helpers next to `numbered_tab` (1880), tests (`use super::{…}` at 3402).
- Modify: `docs/manual-checks.md` (row #186)

**Interfaces:**
- Produces:
  - `Tab::preview: bool`.
  - `#[derive(Debug, PartialEq, Eq)] enum TabPlace { Shown(usize), Preview(usize), New }` and `fn tab_place(tabs: &[(&DocUri, bool)], uri: &DocUri, preview: bool) -> TabPlace` (`tabs`: each tab's `(uri, preview)` in order).
  - `fn open_tab(&mut self, project: ProjectId, uri: DocUri, reveal: Option<Reveal>, preview: bool, window: &mut Window, cx: &mut Context<Self>)`.
  - `fn open_preview(&mut self, project: ProjectId, uri: DocUri, window: &mut Window, cx: &mut Context<Self>)`.
  - `fn keep_tab(&mut self, project: ProjectId, ix: usize, cx: &mut Context<Self>)` and `fn keep_file(&mut self, project: ProjectId, uri: DocUri, window: &mut Window, cx: &mut Context<Self>)`.

- [ ] **Step 1: Write the failing tests** in `mod.rs` tests (add `TabPlace` and `tab_place` to the `use super::{…}` list):

```rust
#[test]
fn a_file_with_a_tab_shows_that_tab() {
    let (a, b) = (DocUri::File("/p/a".into()), DocUri::File("/p/b".into()));
    let tabs = [(&a, false), (&b, true)];
    assert_eq!(tab_place(&tabs, &b, true), TabPlace::Shown(1));
    assert_eq!(tab_place(&tabs, &a, true), TabPlace::Shown(0));
    assert_eq!(tab_place(&tabs, &b, false), TabPlace::Shown(1));
}

#[test]
fn a_single_click_reuses_the_preview_tab() {
    let (a, b, c) = (DocUri::File("/p/a".into()), DocUri::File("/p/b".into()), DocUri::File("/p/c".into()));
    assert_eq!(tab_place(&[(&a, false), (&b, true)], &c, true), TabPlace::Preview(1));
}

#[test]
fn a_single_click_without_a_preview_tab_adds_one() {
    let (a, c) = (DocUri::File("/p/a".into()), DocUri::File("/p/c".into()));
    assert_eq!(tab_place(&[(&a, false)], &c, true), TabPlace::New);
    assert_eq!(tab_place(&[], &c, true), TabPlace::New);
}

#[test]
fn other_ways_to_open_never_take_the_preview_tab() {
    let (a, b, c) = (DocUri::File("/p/a".into()), DocUri::File("/p/b".into()), DocUri::File("/p/c".into()));
    assert_eq!(tab_place(&[(&a, false), (&b, true)], &c, false), TabPlace::New);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked preview_tab` (three tests) and `cargo test --locked a_file_with_a_tab_shows_that_tab`.
Expected: FAIL to compile, `cannot find function tab_place` / `TabPlace`.

- [ ] **Step 3: Implement `TabPlace` and `tab_place`** next to `numbered_tab`: a tab showing `uri` wins (`Shown`); else with `preview` the first tab whose flag is set (`Preview`); else `New`.

- [ ] **Step 4: Run them to see them pass** (same commands). Expected: PASS.

- [ ] **Step 5: Wire the tab mode.**
  - `Tab::preview` with a doc comment: the preview tab (italic name); a single click in the tree shows its file here and the next one replaces it; at most one per project.
  - Move the creation of a `Tab` in `open_tab` into `fn new_tab(uri: &DocUri, preview: bool, window: &mut Window, cx: &mut Context<BrowseView>) -> Tab` (no change to what it builds besides `preview`).
  - Move the tail of `close_tab` (from `still_open` to `document_closed`) into `fn release_doc(&mut self, uri: &DocUri, cx: &mut Context<Self>)`; `close_tab` calls it.
  - `open_tab` gets `preview: bool` and places the tab by `tab_place`: `Shown(ix)` shows it; `Preview(ix)` puts `new_tab(&uri, true, …)` at `ix` and then calls `release_doc` for the replaced tab's uri; `New` pushes `new_tab(&uri, preview, …)`. The rest of `open_tab` stays.
  - `open_location` becomes `open_location_as(…, preview: bool, …)` with the same body; `pub fn open_location(project, uri, reveal, window, cx)` calls it with `false`; `fn open_preview(project, uri, window, cx)` calls it with `None` and `true`.
  - `restore_entry` and the restore loop at start pass `false`.
  - `keep_tab`: clears the flag of tab `ix`, then `save_ui` and `cx.notify()`. `keep_file`: the tab showing `uri` gets `keep_tab`; with no such tab, `open_location(project, uri, None, …)`.
  - Tree row click (`on_click` near line 2057): files call `open_preview` when `ev.click_count() == 1` and `keep_file` when it is 2 or more (`ev: &ClickEvent`). Folders as before.
  - Tab click in `render_tabs`: `activate_tab` as before, then `keep_tab` when `ev.click_count() >= 2`.
  - `render_tabs`: the title `Label` gets `.italic()` when `tab.preview`.
  - `toggle_edit`: where it sets `tab.editing = true`, also clear `tab.preview`, and call `self.save_ui(cx)` before `cx.notify()`.

- [ ] **Step 6: Build and run the Browse tests**

Run: `cargo clippy --all-targets --locked -- -D warnings`, then `cargo test --locked browse::`
Expected: no warnings; all `browse::` tests pass.

- [ ] **Step 7: Add manual check #186** to `docs/manual-checks.md`: in a project with no tabs, click file A, then B in the tree; double click C; click D; ⌘E on D; click E; double click E's tab; close it and click F; quit and start RAD. Expected: A shows in one tab with an italic name; B replaces A in that tab; C gets its own tab, not italic, and no second tab of C; D goes into a new italic tab at the end; ⌘E makes D's name normal; E then opens in a new italic tab; the double click on E's tab makes it normal; F opens in a new italic tab at the end; after the start F's tab is still italic. A click on a file that has a tab only shows that tab. Go to File and Go to Definition open normal tabs. Status `Not run`.

### Task 3: Save and restore the preview tab

**Files:**
- Modify: `src/projects/model.rs` (`SavedDocument`, line 260; tests in `mod tests`, line 639)
- Modify: `src/browse/mod.rs` (`save_ui`, both `SavedDocument { … }` literals near 520 and 527; the restore loop near 454)
- Modify: `docs/progress.md` (new section before `## Next`), `README.md` (the Browse line, 13)

**Interfaces:**
- Consumes: `Tab::preview` (Task 2).
- Produces: `SavedDocument::preview: bool` with `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`.

- [ ] **Step 1: Write the failing tests** in `model.rs` tests:

```rust
#[test]
fn a_saved_preview_tab_keeps_its_flag() {
    let doc = SavedDocument { uri: "file:///p/a.rs".into(), cursor_offset: 0, scroll_y: 0.0, preview: true };
    let json = serde_json::to_string(&doc).unwrap();
    assert!(json.contains("\"preview\":true"), "{json}");
    assert_eq!(serde_json::from_str::<SavedDocument>(&json).unwrap(), doc);
}

#[test]
fn a_kept_tab_is_saved_without_the_flag() {
    let doc = SavedDocument { uri: "file:///p/a.rs".into(), cursor_offset: 0, scroll_y: 0.0, preview: false };
    assert!(!serde_json::to_string(&doc).unwrap().contains("preview"));
}

#[test]
fn an_old_saved_tab_reads_as_kept() {
    let doc: SavedDocument = serde_json::from_str(r#"{"uri":"file:///p/a.rs"}"#).unwrap();
    assert!(!doc.preview);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked saved_preview_tab` and `cargo test --locked an_old_saved_tab_reads_as_kept`
Expected: FAIL to compile, `no field preview`.

- [ ] **Step 3: Add the field**, then `preview: t.preview` in both literals of `save_ui`. In the restore loop, after `open_tab(…, false, …)` for a document with `doc.preview`, set the flag of the tab it opened only when no tab of that project has it yet.

- [ ] **Step 4: Run them to see them pass** (same commands). Expected: PASS.

- [ ] **Step 5: Docs.**
  - `docs/progress.md`: a section `## Preview tabs and Open with Default App (2026-12-07)` in the style of the sections above it: what the owner asked, the behavior and the calls from the spec, the tests by name, manual checks #186 and #187 not run.
  - `README.md` line 13: after "Back/Forward", add "a preview tab for single clicks in the tree (a double click or ⌘E keeps it)".

- [ ] **Step 6: Full checks**

Run: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`
Expected: clean; all tests pass (414 before this plan, plus 8).
