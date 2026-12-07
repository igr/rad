# Edit/View Button Under the Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The bar under Browse's editor gets a button left of Copy Path that reads "Edit" for a read-only file and "View" in edit mode, and does what ⌘E does.

**Architecture:** A pure `edit_button_label` in `document.rs` decides the label, or no button, from the tab's edit mode and `edit_refusal`. `render_bottom_bar` draws the button and calls `toggle_edit`, the ⌘E handler.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11.

**Spec:** `docs/superpowers/specs/2026-12-07-browse-edit-button-design.md`

## Global Constraints

- Labels, exactly: `Edit` and `View`. Tooltips, exactly: `Edit this file (⌘E)` and `Save the changes and make this file read-only (⌘E)`.
- The click calls `toggle_edit`; there is no second way into or out of edit mode.
- Look: `Button` `.small().ghost()` with an icon, as Copy Path (a small ghost button with an icon). Icons: `IconName::Pencil` for Edit, `IconName::BookOpen` for View (the eye already means Markdown Preview).
- Do not commit. The owner approves commits.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` (one name filter per `cargo test` run).

## Review Focus

- A click on View while the editor has the focus: the editor's blur save and `toggle_edit`'s save must not lose text or write twice, and a failed save keeps edit mode, with View still shown. (Manual check #189.)
- A tab in edit mode whose file is gone or no longer text still shows View, so the mouse can leave edit mode. (`the_edit_button_shows_for_files_that_can_be_edited`.)
- ⌘E and the Edit menu change the label at once, with no click on the button. (Manual check #189.)
- Edit on a preview tab keeps the tab: the name turns bold, not italic. (Manual check #189.)
- A file that is still loading has no button, and the button comes once the text is there. (`the_edit_button_shows_for_files_that_can_be_edited`; manual check #189.)

---

### Task 1: The Edit/View button

**Files:**
- Modify: `src/browse/document.rs` (new function after `edit_refusal`; test in `mod tests`)
- Modify: `src/browse/mod.rs` (`render_bottom_bar`, near line 2799)
- Modify: `docs/setup.md` (line 259), `README.md` (line 13), `docs/progress.md` (new section before `## Next`), `docs/manual-checks.md` (row #189 after #188)

**Interfaces:**
- Produces: `pub fn edit_button_label(editing: bool, uri: &DocUri, content: Option<&Content>) -> Option<&'static str>` in `document.rs`.

- [ ] **Step 1: Write the failing test** in `document.rs` tests:

```rust
#[test]
fn the_edit_button_shows_for_files_that_can_be_edited() {
    let file = DocUri::File("/p/a.rs".into());
    let text = Content::Text("a".into());
    assert_eq!(edit_button_label(false, &file, Some(&text)), Some("Edit"));
    assert_eq!(edit_button_label(true, &file, Some(&text)), Some("View"));
    assert_eq!(edit_button_label(true, &file, Some(&Content::Missing)), Some("View"));
    assert_eq!(edit_button_label(false, &file, Some(&Content::Binary { size: 3 })), None);
    assert_eq!(edit_button_label(false, &file, Some(&Content::Loading)), None);
    assert_eq!(edit_button_label(false, &file, None), None);
    let library = DocUri::Virtual("jdt://contents/a.class".into());
    assert_eq!(edit_button_label(false, &library, Some(&text)), None);
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --locked the_edit_button_shows_for_files_that_can_be_edited`
Expected: FAIL to compile, `cannot find function edit_button_label`.

- [ ] **Step 3: Implement `edit_button_label`**: `Some("View")` in edit mode; otherwise `Some("Edit")` when there is content and `edit_refusal(uri, content)` is `None`; otherwise `None`.

- [ ] **Step 4: Run it to see it pass** (same command). Expected: PASS.

- [ ] **Step 5: Draw the button.** In `render_bottom_bar`, take the label from `edit_button_label(tab.editing, &tab.uri, self.docs.get(&tab.uri).map(|e| &e.content))`. When it is `Some`, add before the Copy Path child, in a `div().flex_none()`: `Button::new("toggle-edit").small().ghost()` with the icon and tooltip of the Global Constraints, the label, and `.on_click(cx.listener(|this, _, window, cx| this.toggle_edit(window, cx)))`.

- [ ] **Step 6: Build and run the Browse tests**

Run: `cargo clippy --all-targets --locked -- -D warnings`, then `cargo test --locked browse::`
Expected: no warnings; all `browse::` tests pass.

- [ ] **Step 7: Docs.**
  - `docs/setup.md` line 259, after "and you can change the text.": "The Edit button in the bar under the editor, left of Copy Path, does the same; in edit mode it reads View."
  - `README.md` line 13: "⌘E makes one editable" becomes "⌘E or the Edit button under the editor makes one editable".
  - `docs/progress.md`: a section `## Edit/View button under the editor (2026-12-07)`: what the owner asked, the behavior, the test by name, manual check #189 not run.
  - `docs/manual-checks.md` row #189: in both themes, open a text file; click Edit, type, click View; click a file in the tree and click Edit on its preview tab; press ⌘E twice; open a Git version (Review → Open in Browse of a staged file), a library source, a picture and a binary file. Expected: Edit, left of Copy Path, makes the name bold, puts the caret in the text and turns into View; View saves (check with `cat`), the name turns normal and the button reads Edit; Edit on the preview tab makes its name bold, not italic; ⌘E changes the label each time; the other four files have no button. Status `Not run`.

- [ ] **Step 8: Full checks**

Run: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`
Expected: clean; all tests pass (422 before this plan, plus 1).
