# Reordering tabs in Browse and Terminal — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A drag and the keys ⌥⇧⌘[ ⌥⇧⌘] move Browse's file tabs and the Terminal view's session tabs to a new place in their bar.

**Architecture:** Browse: a pure function `move_tab` moves a tab in `ProjectBrowse::tabs`, keeps `active` on its tab and keeps a moved preview tab. Terminal: a pure function `moved_sessions` gives the new order of `TerminalPanel::sessions`, with a second half right after its first. Each view gets two actions with keys and menu items, a drag value with a drag preview, a mark on the tab under the mouse (`ui::drop_mark`), and a drop area after the last tab. GPUI's `on_drag`, `drag_over` and `on_drop` do the drag, as in the Projects bar.

**Tech Stack:** Rust, GPUI (gpui-kit 0.11, gpui-pre 0.3.14).

**Spec:** `docs/superpowers/specs/2026-12-10-tab-reordering-design.md`

## Global Constraints

- Work on branch `wrk/frosty-leakey-691c04` in this worktree. No commit steps: the owner commits at the end, after their OK (one long imperative subject line, no body, no attribution lines).
- Before the first `cargo` build or test, run `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'`; build only if it prints nothing. No GUI run without the owner's OK. Manual check #245 stays "Not run".
- Keys: `alt-cmd-{` → `MoveTabLeft` and `alt-cmd-}` → `MoveTabRight` in `BROWSE_CONTEXT`; `alt-cmd-{` → `MoveSessionLeft` and `alt-cmd-}` → `MoveSessionRight` in `TERMINAL_VIEW_CONTEXT`. Menu text: "Move Tab Left" and "Move Tab Right" in Navigate, after "Next Tab"; "Move Session Left" and "Move Session Right" in Terminal, after "Next Session".
- A drop on a tab puts the dragged tab in that tab's place: after it when it moves right, before it when it moves left. A drop on the empty part of the bar moves it to the end. A drop that moves a tab makes it the shown tab. A drop on the dragged tab itself, or outside the bar, changes nothing.
- The mark: `cx.theme().drop_target` as the background and a 2 px line in `cx.theme().drag_border` on the side where the tab lands. No mark where a drop changes nothing.
- A key move stops at the ends. After any move, the bar scrolls only when the moved tab is out of view (`scrolled_to = None`, then `scroll_to_item`).
- Browse: a moved preview tab becomes a kept tab; other tabs keep their flag. `save_ui` saves the order.
- Terminal: a split tab moves with both halves. The New Session tab does not drag and stays last; a drop on it moves the session to the end.
- A helper in `src/app/ui.rs` that returns a `Label` must be `#[track_caller]` (test `every_label_helper_gives_the_label_the_id_of_its_caller`).
- Docs use Simple Technical English: short sentences, one idea in each.

## Review Focus

1. A drag that starts on a tab's ×: the tab moves and does not close. GPUI clears the pending click of every element once a drag starts. Test: #245 (Task 3).
2. A click or a double click with a mouse move under 2 px: it still shows the tab, and a double click still keeps it (Browse) or renames it (Terminal). Test: #245 (Task 3).
3. A key move at the edge of a bar that scrolls: the bar scrolls so that the moved tab shows. Test: #245 (Task 3).
4. A drop of a tab that is in edit mode with unsaved text, or a drop that makes another tab show: the text stays, and it saves as after a click on another tab. Test: #245 (Task 3).
5. ⌥⇧⌘[ while a terminal program has the focus: the tab moves and the program gets no key. Test: `each_shortcut_reaches_its_action` (Task 2) and #245 (Task 3).

---

### Task 1: Moving Browse's tabs

**Files:**
- Modify: `src/browse/mod.rs` (`move_tab`, `BrowseView::move_tab_to`, `move_active_tab`, `drop_tab`, `DraggedTab`, `render_tabs`, the action handlers next to those of `PreviousTab` and `NextTab`, tests)
- Modify: `src/app/mod.rs` (actions, key bindings, Navigate menu, tests)
- Modify: `src/app/ui.rs` (`drag_preview`, `drop_mark`)
- Modify: `src/app/window/projects_bar.rs` (`DraggedProject` renders with `ui::drag_preview`)

**Interfaces:**
- Produces: `fn move_tab<T>(tabs: &mut Vec<T>, active: &mut Option<usize>, from: usize, to: usize, preview: impl FnOnce(&mut T) -> &mut bool) -> bool` in `src/browse/mod.rs`.
- Produces: `pub fn drag_preview(text: impl Into<SharedString>, cx: &App) -> Div` and `pub fn drop_mark(style: StyleRefinement, side: std::cmp::Ordering, cx: &App) -> StyleRefinement` in `src/app/ui.rs`. `Less`: line on the left side; `Greater`: on the right side; `Equal`: the style as it is.
- Produces: the actions `rad::MoveTabLeft` and `rad::MoveTabRight`.

- [ ] **Step 1: Write the failing tests**

In the `tests` module of `src/browse/mod.rs` (add `move_tab` to its `use super::{…}`):

```rust
fn flag(tab: &mut (char, bool)) -> &mut bool {
    &mut tab.1
}

fn names(tabs: &[(char, bool)]) -> String {
    tabs.iter().map(|(n, _)| *n).collect()
}

#[test]
fn the_active_tab_stays_on_its_tab_when_a_tab_moves() {
    let tabs = || vec![('a', false), ('b', false), ('c', false), ('d', false)];
    // To the right, a tab lands after the tab at `to`.
    for (active, after) in [(0, 2), (1, 0), (2, 1), (3, 3)] {
        let (mut t, mut a) = (tabs(), Some(active));
        assert!(move_tab(&mut t, &mut a, 0, 2, flag));
        assert_eq!(names(&t), "bcad");
        assert_eq!(a, Some(after), "active {active}");
    }
    // To the left, before it.
    for (active, after) in [(3, 1), (1, 2), (2, 3), (0, 0)] {
        let (mut t, mut a) = (tabs(), Some(active));
        assert!(move_tab(&mut t, &mut a, 3, 1, flag));
        assert_eq!(names(&t), "adbc");
        assert_eq!(a, Some(after), "active {active}");
    }
    let (mut t, mut a) = (tabs(), None);
    assert!(move_tab(&mut t, &mut a, 1, 2, flag));
    assert_eq!(a, None);
}

#[test]
fn a_move_out_of_range_or_onto_itself_changes_nothing() {
    let mut t = vec![('a', true), ('b', false)];
    let mut a = Some(1);
    for (from, to) in [(0, 0), (1, 1), (2, 0), (0, 2)] {
        assert!(!move_tab(&mut t, &mut a, from, to, flag), "{from} to {to}");
    }
    assert_eq!(t, [('a', true), ('b', false)]);
    assert_eq!(a, Some(1));
    assert!(!move_tab(&mut Vec::new(), &mut None, 0, 0, flag));
}

#[test]
fn a_moved_preview_tab_is_kept_and_the_other_tabs_keep_their_flag() {
    let mut t = vec![('a', false), ('b', true), ('c', false)];
    assert!(move_tab(&mut t, &mut None, 1, 2, flag));
    assert_eq!(t, [('a', false), ('c', false), ('b', false)]);
    let mut t = vec![('a', true), ('b', false), ('c', false)];
    assert!(move_tab(&mut t, &mut None, 2, 0, flag));
    assert_eq!(t, [('c', false), ('a', true), ('b', false)]);
}
```

In `src/app/mod.rs`, test `the_navigate_menu_locates_the_open_file_in_the_project_tree`: after `"Next Tab (rad::NextTab)"` the expected items go on with `"Move Tab Left (rad::MoveTabLeft)"` and `"Move Tab Right (rad::MoveTabRight)"`. In test `each_shortcut_reaches_its_action`, after the loop that checks `ctrl-cmd-up` and `ctrl-cmd-down` in Browse:

```rust
// ⌥⇧⌘[ ⌥⇧⌘]: move the editor tab one place. Review does not take them.
for names in [&editor[..], &browse_view[..], &search_field[..]] {
    assert!(does("alt-cmd-{", names, &MoveTabLeft), "in {names:?}");
    assert!(does("alt-cmd-}", names, &MoveTabRight), "in {names:?}");
}
for key in ["alt-cmd-{", "alt-cmd-}"] {
    assert!(found(key, &review).is_none(), "{key} in Review");
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -- tab_moves out_of_range moved_preview navigate_menu each_shortcut`
Expected: FAIL to compile: `move_tab`, `MoveTabLeft` and `MoveTabRight` are not found.

- [ ] **Step 3: Implement**

- `move_tab`: with `from` or `to` out of range, or `from == to`: false and no change. Else the tab at `from` goes to index `to` (remove, then insert), `active` points at the same tab as before, and `*preview(&mut tabs[to]) = false`. Doc comment: the tab takes the place of the tab at `to`, after it when it moves right and before it when it moves left; a moved preview tab is kept.
- `fn move_tab_to(&mut self, project: ProjectId, from: usize, to: usize, cx: &mut Context<Self>) -> bool`: calls `move_tab(&mut p.tabs, &mut p.active, from, to, |t| &mut t.preview)`; when it moved: `self.scrolled_to = None`, `self.save_ui(cx)`, `cx.notify()`.
- `fn move_active_tab(&mut self, right: bool, cx: &mut Context<Self>)`, doc "⌥⇧⌘[ ⌥⇧⌘]: moves the active tab one place to the left or the right. Nothing at an end.": the selected project's `active` to `active + 1` or `active - 1` (no underflow) through `move_tab_to`. Register the handlers of `MoveTabLeft` and `MoveTabRight` with `on_action` next to those of `PreviousTab` and `NextTab`.
- `#[derive(Clone)] struct DraggedTab { project: ProjectId, uri: DocUri, ix: usize, title: SharedString }` with `impl Render` that returns `ui::drag_preview(self.title.clone(), cx)`. `ix` is the tab's index when the drag starts, for the mark; the drop finds the tab by `uri`.
- `fn drop_tab(&mut self, project: ProjectId, dragged: &DraggedTab, to: Option<usize>, window: &mut Window, cx: &mut Context<Self>)`: nothing when `dragged.project != project` or no tab has `dragged.uri`. `to: None` is the end (the last index). When `move_tab_to` moved the tab: `self.activate_tab(project, to, window, cx)`.
- `render_tabs`: each tab gets `.on_drag(DraggedTab { … }, |d, _, _, cx| cx.new(|_| d.clone()))`, `.drag_over::<DraggedTab>(move |s, d, _, cx| ui::drop_mark(s, ix.cmp(&d.ix), cx))` and `.on_drop(cx.listener(move |this, d: &DraggedTab, window, cx| { cx.stop_propagation(); this.drop_tab(id, d, Some(ix), window, cx) }))`. After the last tab, a drop area `div().id("tabs-end").flex_grow().min_w(px(24.)).h_full()` with `drag_over` (background `cx.theme().drop_target` only when `d.ix + 1 < tab count`) and `on_drop` → `drop_tab(id, d, None, …)`.
- `src/app/ui.rs`: `drag_preview` is the body of `DraggedProject::render` today (rounded box, border, popover background, small text). `drop_mark`: `Less` → `border_l_2().border_r_0()`, `Greater` → `border_r_2()`, then `.bg(cx.theme().drop_target).border_color(cx.theme().drag_border)`; `Equal` → the style as it is. `DraggedProject::render` returns `ui::drag_preview(self.name.clone(), cx)`.
- `src/app/mod.rs`: `MoveTabLeft` and `MoveTabRight` in `actions!` after `NextTab`; the two bindings after the `cmd-{` and `cmd-}` bindings of Browse, with the comment "⌥⇧⌘[ ⌥⇧⌘]: move the editor tab one place."; `MenuItem::action("Move Tab Left", MoveTabLeft)` and `MenuItem::action("Move Tab Right", MoveTabRight)` after "Next Tab" in `navigate_menu`.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test -- tab_moves out_of_range moved_preview navigate_menu each_shortcut`
Expected: PASS, the 3 new tests among them.

- [ ] **Step 5: Run the checks of the whole repository**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no format diff, no clippy warning, `test result: ok` with 0 failed.

### Task 2: Moving the Terminal view's session tabs

**Files:**
- Modify: `src/terminal/panel.rs` (`moved_sessions`, `move_target`, `TerminalPanel::move_session`, `move_shown_session`, `drop_session`, `DraggedSession`, `render_tabs`, the action handlers next to those of `PreviousSession` and `NextSession`, tests)
- Modify: `src/app/mod.rs` (actions, key bindings, Terminal menu, tests)

**Interfaces:**
- Consumes: `ui::drag_preview` and `ui::drop_mark` (Task 1).
- Produces: `fn moved_sessions(sessions: &[TerminalSessionId], splits: &[Split], dragged: TerminalSessionId, target: TerminalSessionId) -> Option<Vec<TerminalSessionId>>` and `fn move_target(row: &[Tab], shown: Tab, right: bool) -> Option<TerminalSessionId>` in `src/terminal/panel.rs`; the actions `rad::MoveSessionLeft` and `rad::MoveSessionRight`.

- [ ] **Step 1: Write the failing tests**

In the `tests` module of `src/terminal/panel.rs` (add `moved_sessions` and `move_target` to its `use super::{…}`; `s(n)` and `split()`, where session 2 is the second half of session 1, are there already):

```rust
#[test]
fn a_session_tab_takes_the_place_of_the_tab_it_is_dropped_on() {
    let ids = [s(1), s(2), s(3), s(4)];
    // To the right, after the target; to the left, before it.
    assert_eq!(moved_sessions(&ids, &[], s(1), s(3)), Some(vec![s(2), s(3), s(1), s(4)]));
    assert_eq!(moved_sessions(&ids, &[], s(4), s(2)), Some(vec![s(1), s(4), s(2), s(3)]));
}

#[test]
fn a_split_tab_moves_with_its_second_half() {
    let ids = [s(1), s(2), s(3), s(4)];
    assert_eq!(moved_sessions(&ids, &[split()], s(1), s(3)), Some(vec![s(3), s(1), s(2), s(4)]));
    assert_eq!(moved_sessions(&ids, &[split()], s(4), s(1)), Some(vec![s(4), s(1), s(2), s(3)]));
    // A tab that moves right onto a split tab lands after its second half.
    let ids = [s(3), s(1), s(2), s(4)];
    assert_eq!(moved_sessions(&ids, &[split()], s(3), s(1)), Some(vec![s(1), s(2), s(3), s(4)]));
}

#[test]
fn the_sessions_of_other_projects_keep_their_order() {
    // 1, 2 and 3 are one project's sessions; 5 and 6 are another project's.
    let ids = [s(1), s(5), s(2), s(6), s(3)];
    assert_eq!(moved_sessions(&ids, &[], s(1), s(3)), Some(vec![s(5), s(2), s(6), s(3), s(1)]));
    assert_eq!(moved_sessions(&ids, &[], s(3), s(2)), Some(vec![s(1), s(5), s(3), s(2), s(6)]));
}

#[test]
fn no_move_onto_itself_a_second_half_or_a_missing_session() {
    let ids = [s(1), s(2), s(3)];
    for (dragged, target) in [(s(3), s(3)), (s(2), s(3)), (s(3), s(2)), (s(9), s(1)), (s(1), s(9))] {
        assert_eq!(moved_sessions(&ids, &[split()], dragged, target), None);
    }
}

#[test]
fn the_keys_move_a_session_tab_to_its_neighbor_but_not_past_the_ends() {
    let row = [Tab::Session(s(1)), Tab::Session(s(2)), Tab::New];
    assert_eq!(move_target(&row, Tab::Session(s(1)), true), Some(s(2)));
    assert_eq!(move_target(&row, Tab::Session(s(2)), false), Some(s(1)));
    assert_eq!(move_target(&row, Tab::Session(s(1)), false), None);
    // The New Session tab stays last and does not move.
    assert_eq!(move_target(&row, Tab::Session(s(2)), true), None);
    assert_eq!(move_target(&row, Tab::New, false), None);
    assert_eq!(move_target(&row, Tab::New, true), None);
}
```

In `src/app/mod.rs`, test `the_terminal_menu_opens_agent_settings`: after `"Next Session (rad::NextSession)"` the expected items go on with `"Move Session Left (rad::MoveSessionLeft)"` and `"Move Session Right (rad::MoveSessionRight)"`. In test `each_shortcut_reaches_its_action`, after the Browse lines of Task 1:

```rust
// The same keys move the session tab, also while a terminal has focus.
for names in [&terminal[..], &terminal_view[..]] {
    assert!(does("alt-cmd-{", names, &MoveSessionLeft), "in {names:?}");
    assert!(does("alt-cmd-}", names, &MoveSessionRight), "in {names:?}");
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -- session_tab split_tab other_projects second_half terminal_menu each_shortcut`
Expected: FAIL to compile: `moved_sessions`, `move_target`, `MoveSessionLeft` and `MoveSessionRight` are not found.

- [ ] **Step 3: Implement**

- `moved_sessions`: `None` when `dragged == target`, when either is missing or a second half (`is_second`). A tab's block is its session and, when split, its second half (`splits` where `first` is it). Take the dragged block out of the order; put it before the target when the dragged session came after the target in `sessions`, else after the target's block.
- `move_target`: when `shown` is a `Tab::Session(id)` in `row`, the `Tab::Session` right of it (`right`) or left of it; `None` at an end, next to `Tab::New`, and for `Tab::New`.
- `fn move_session(&mut self, dragged: TerminalSessionId, target: TerminalSessionId, cx: &mut Context<Self>) -> bool`: puts `self.sessions` in the order of `moved_sessions` (a stable sort by the index in the new order); when it moved: `self.scrolled_to = None`, `cx.notify()`.
- `fn move_shown_session(&mut self, right: bool, cx: &mut Context<Self>)`, doc "⌥⇧⌘[ ⌥⇧⌘]: moves the shown session tab one place to the left or the right. Nothing at an end, and nothing for the New Session tab.": the selected project's row and shown tab, `move_target`, `move_session`. Register the handlers of `MoveSessionLeft` and `MoveSessionRight` with `on_action` next to those of `PreviousSession` and `NextSession`.
- `#[derive(Clone)] struct DraggedSession { project: ProjectId, id: TerminalSessionId, ix: usize, title: SharedString }` with `impl Render` that returns `ui::drag_preview(self.title.clone(), cx)`. `id` is the tab's session (the first half), `ix` its index in the row, `title` the tab's label text.
- `fn drop_session(&mut self, project: ProjectId, dragged: &DraggedSession, target: Option<TerminalSessionId>, window: &mut Window, cx: &mut Context<Self>)`: nothing when `dragged.project != project`. `target: None` is the end: the last `Tab::Session` of `self.project_row(project)`. When `move_session` moved it: `self.select_tab(project, Tab::Session(dragged.id), window, cx)`.
- `render_tabs`: each session tab gets `on_drag`, `drag_over::<DraggedSession>` with `ui::drop_mark(s, ix.cmp(&d.ix), cx)`, and `on_drop` with `cx.stop_propagation()` and `drop_session(project, d, Some(id), …)`. The New Session tab gets no `on_drag`; its `drag_over` marks `Ordering::Less` when `d.ix + 1 < its index`, else `Equal`, and its `on_drop` calls `drop_session(project, d, None, …)`. After the + button, a drop area `div().id("terminal-tabs-end").flex_grow().min_w(px(24.)).h_full()` with a `drop_target` background when `d.ix + 1 <` the number of session tabs, and `on_drop` → `drop_session(project, d, None, …)`.
- `src/app/mod.rs`: `MoveSessionLeft` and `MoveSessionRight` in `actions!` after `NextSession`; the two bindings after the `cmd-{` and `cmd-}` bindings of the Terminal view; `MenuItem::action("Move Session Left", MoveSessionLeft)` and `MenuItem::action("Move Session Right", MoveSessionRight)` after "Next Session" in `terminal_menu`.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test -- session_tab split_tab other_projects second_half terminal_menu each_shortcut`
Expected: PASS, the 5 new tests among them.

- [ ] **Step 5: Run the checks of the whole repository**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no format diff, no clippy warning, `test result: ok` with 0 failed.

### Task 3: Docs

**Files:**
- Modify: `docs/setup.md` (the Terminal tabs line near line 257, the preview tab line near line 270, the Browse keys line near line 272)
- Modify: `README.md` (the Browse and the Terminal lines)
- Modify: `docs/manual-checks.md` (a new section before "## End-to-end walkthrough (M6)")
- Modify: `docs/progress.md` (a new section before "## Next", and Next item 1)

**Interfaces:**
- Consumes: the behavior of Tasks 1 and 2, as the spec describes it.

- [ ] **Step 1: `docs/setup.md`.** Browse keys line: after the sentence about ⇧⌘[ and ⇧⌘], say that ⌥⇧⌘[ and ⌥⇧⌘] (Navigate → Move Tab Left and Move Tab Right) move the active tab one place and stop at the ends; that a drag of a tab onto another tab puts it in that tab's place (after it when it moves right, before it when it moves left), with a background and a line on that side while you drag; that a drop on the empty part of the bar moves it to the end, and the dropped tab shows; and that the order is saved. Preview tab line: a move of the tab also keeps it. Terminal line: after the ⇧⌘[ ⇧⌘] sentences, the same keys (Terminal → Move Session Left and Move Session Right) and the same drag; a split tab moves with both halves; the New Session tab stays last, and a drop on it moves the session to the end; the order lasts while RAD runs.

- [ ] **Step 2: `README.md`.** Browse line: after "⇧⌘[ ⇧⌘] for the tabs", add "a drag or ⌥⇧⌘[ ⌥⇧⌘] to move a tab". Terminal line: after "splits a tab in two halves.", add "A drag or ⌥⇧⌘[ ⌥⇧⌘] moves a tab."

- [ ] **Step 3: `docs/manual-checks.md`.** Add the section "## Reordering tabs (added 2026-12-10)" with the table header of the other sections and check #245:
  - Check: in a sandbox project, open six files in Browse, so that the bar scrolls. Keep one in the preview tab and one in edit mode (⌘E) with an unsaved change. Drag a tab to the right onto another tab, and one to the left. Watch the tab under the mouse while you drag. Drop a tab onto itself, outside the bar, and on the empty part of the bar after the last tab. Drag the preview tab to a new place, then click another file in the tree. Drag the tab in edit mode, and drag another tab while it shows. Start a drag on a tab's ×. Click and double-click tabs. Press ⌥⇧⌘[ and ⌥⇧⌘] on the first, the last and a half-hidden tab, and use Navigate → Move Tab Left and Move Tab Right. Quit RAD and start it again. In the Terminal view, start three sessions, split one, and open the New Session tab. Do the same drags there, drop a session on the New Session tab, press the keys while a terminal has the focus, and use Terminal → Move Session Left and Move Session Right. Do this in a light and in a dark theme.
  - Expected: a dropped tab takes the place of the tab under the mouse: after it when it moved right, before it when it moved left. While you drag, that tab has a background and a 2 px line on that side. The dragged tab itself shows no mark. A drop on itself or outside the bar changes nothing; a drop on the empty part moves the tab to the end. The dropped tab shows. The moved preview tab is no longer in italic, and the click in the tree opens a new preview tab. The unsaved change stays. A drag from × does not close the tab. Clicks and double clicks work as before. The keys move the shown tab one place, stop at the ends, and the bar scrolls so that the tab shows. The menu items show the keys. After the restart, Browse has the new order. The split tab moves with both halves. The New Session tab stays last, and a drop on it moves the session to the end. The keys type nothing in the terminal.
  - Status: Not run.

- [ ] **Step 4: `docs/progress.md`.** Add "## Reordering tabs in Browse and Terminal (2026-12-10)" before "## Next": the owner's ask in their words, the drop rule and the mark (the owner's pick, as in Zed), the keys and why they are free, the preview rule (as in VS Code and Zed), the Terminal rules (split tab, New Session tab, order while RAD runs), the new and changed tests (they failed first), the design and plan files, and #245 not run yet. In Next item 1, add "reordering tabs (#245)".

- [ ] **Step 5: Check the docs**

Run: `grep -n "^| 245 |" docs/manual-checks.md | cut -c1-60 && grep -c "⌥⇧⌘\[" docs/setup.md README.md && grep -n "#245" docs/progress.md | cut -c1-80 && git diff --check`
Expected: the #245 row, a count of at least 2 in `docs/setup.md` and 2 in `README.md`, two progress.md lines, and no whitespace errors.
