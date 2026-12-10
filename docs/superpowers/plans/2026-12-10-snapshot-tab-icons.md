# Side icons in brackets on snapshot tabs — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every Git snapshot tab in Browse shows its side as a Lucide icon in square brackets after the file name, and its tooltip spells out the side in brackets.

**Architecture:** `tab_title` in `src/browse/mod.rs` maps each `GitRev` to an icon, the tab bar draws that icon between two bracket labels, and `tab_tooltip` maps each `GitRev` to its full name. The new icons join `ExtraIcons` in `src/app/assets.rs`.

**Tech Stack:** Rust, GPUI, gpui-kit 0.11.0 (`gpui_kit::assets::IconName`, the Lucide set).

**Spec:** `docs/superpowers/specs/2026-12-10-snapshot-tab-icons-design.md`

## Global Constraints

- Icons: HEAD → `MapPin`, Index → `Package`, base → `GitFork`, parent → `UndoDot`, commit → `GitCommitHorizontal`.
- Tooltip: `{path} [{side}] in {worktree with ~}`, with the sides "HEAD, the last commit", "Index, the staged file", "base, where the branch started", "commit" and "parent commit".
- The brackets and the icon have the color of the tab's name: muted when the tab is not active. The brackets are not italic or bold.
- The line above the editor and `DocUri::file_name` keep their words. File and library-source tabs do not change.
- Name each icon in the source as `IconName::<Name>`: `every_kit_icon_that_rad_names_loads` finds icons only in that form.
- Ask the owner before any commit.

## Review Focus

- An icon that is not in `ExtraIcons` draws nothing: `every_kit_icon_that_rad_names_loads` must fail before the icons are added.
- In a light and a dark theme, the brackets and the icon must match the name's color, on the active tab and on the others (manual check #244).
- The brackets must sit close around the icon, with no wide gaps (manual check #244).
- A file tab and a library-source tab must keep their title and tooltip (test).
- The tooltip's side names must match the spec word for word (test).

---

### Task 1: Side icons in brackets and full names in the tooltip

**Files:**
- Modify: `src/browse/mod.rs` (`tab_title`, `tab_tooltip`, the tab bar's icon child, the test module)
- Modify: `src/app/assets.rs` (`ExtraIcons`)
- Modify: `src/browse/document.rs` (the doc comment of `GitRev::label`)
- Modify: `docs/setup.md` (the Open in Browse passage), `docs/manual-checks.md` (#244, a note on #243), `docs/progress.md`

**Interfaces:**
- Produces: `fn tab_title(uri: &DocUri) -> (String, Option<gpui_kit::assets::IconName>)` and `fn tab_tooltip(uri: &DocUri) -> String`, same signatures as now.

- [ ] **Step 1: Replace `a_commit_snapshot_tab_shows_the_commit_icon_for_the_word` with the failing test**

```rust
#[test]
fn each_snapshot_tab_shows_its_side_as_an_icon_and_spells_it_out_in_the_tooltip() {
    use super::document::GitRev;
    let snapshot = |rev| DocUri::Git {
        worktree: PathBuf::from("/p"),
        rev,
        path: crate::review::status::GitPath(b"src/a.rs".to_vec()),
        blob: "abc".into(),
    };
    for (rev, icon, side) in [
        (GitRev::Head, MapPin, "HEAD, the last commit"),
        (GitRev::Index, Package, "Index, the staged file"),
        (GitRev::Base, GitFork, "base, where the branch started"),
        (GitRev::Commit, GitCommitHorizontal, "commit"),
        (GitRev::Parent, UndoDot, "parent commit"),
    ] {
        assert_eq!(tab_title(&snapshot(rev)), ("a.rs".to_string(), Some(icon)), "{rev:?}");
        assert_eq!(tab_tooltip(&snapshot(rev)), format!("src/a.rs [{side}] in /p"));
    }
    let file = DocUri::File(PathBuf::from("/p/src/a.rs"));
    assert_eq!(tab_title(&file), ("a.rs".to_string(), None));
    assert_eq!(tab_tooltip(&file), "/p/src/a.rs");
}
```

Add `MapPin`, `Package`, `GitFork` and `UndoDot` to the test module's `use gpui_kit::assets::IconName::{…}`.

- [ ] **Step 2: Run it**

Run: `cargo test each_snapshot_tab_shows_its_side`
Expected: FAIL: the HEAD tab is `("a.rs (HEAD)", None)`, not `("a.rs", Some(MapPin))`.

- [ ] **Step 3: Implement**

`tab_title`: every `DocUri::Git` gives `(path.file_name(), Some(icon))` with the icons of Global Constraints. `tab_tooltip`: `format!("{} [{side}] in {}", path.display(), tilde(worktree))` with the sides of Global Constraints. The tab bar: in place of the bare icon, an `h_flex()` of `ui::tab_label("[", active, cx)`, the `Icon` (xsmall, muted when not active, as now) and `ui::tab_label("]", active, cx)`. Update the doc comments of `tab_title`, `tab_tooltip` and `GitRev::label` (the word now shows only where `DocUri::file_name` is used).

- [ ] **Step 4: Run the tests**

Run: `cargo test each_snapshot_tab_shows_its_side every_kit_icon_that_rad_names_loads`
Expected: the first passes; `every_kit_icon_that_rad_names_loads` FAILS with "add to ExtraIcons: [GitFork, MapPin, UndoDot]" (`Package` is in already).

- [ ] **Step 5: Add `MapPin`, `GitFork` and `UndoDot` to `ExtraIcons` and run the tests again**

Run: `cargo test each_snapshot_tab_shows_its_side every_kit_icon_that_rad_names_loads`
Expected: both pass.

- [ ] **Step 6: Docs**

- `docs/setup.md`, Open in Browse: a snapshot's tab shows the icon of its side in brackets after the file name (a pin for HEAD, a package for the index, a fork for the base, an arrow back to a dot for the parent, a dot on a line for a commit of the Tree), and the tooltip spells out the side, such as “docs/a.rs [parent commit] in ~/prj/x”.
- `docs/manual-checks.md`: a section "Side icons on snapshot tabs (added 2026-12-10)" with check #244, "Not run": open each side (a commit and its parent from the Tree, both sides of a staged file, the left side of an unstaged file, the left side in Branch commits), hover each tab, make each active and not active, in a light and a dark theme. Add "(check text outdated: since 2026-12-10 every snapshot tab shows its side as an icon in brackets, and the tooltip spells the side out in brackets; see #244)" to #243's status.
- `docs/progress.md`: a section "Side icons on snapshot tabs (2026-12-10)", and #244 in item 1 of Next.

- [ ] **Step 7: Whole suite**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no fmt changes, no warnings, all tests pass.

- [ ] **Step 8: Ask the owner before committing**
