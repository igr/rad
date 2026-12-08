# Split Terminals Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Terminal tab can show two sessions, side by side (Split Right, ⌘D) or one above the other (Split Down, ⇧⌘D); one tab holds both halves.

**Architecture:** `src/terminal/panel.rs` keeps its one `Vec<TerminalSession>` and adds `splits: Vec<Split>`. A `Split` names the tab's session (`first`), the session next to it (`second`), the direction and the focused half. Pure functions on `&[Split]`, tested without GPUI, carry the rules; the panel wires them into its tab row, visibility, focus, close, Start Again and render. The terminal tells the panel when it gets the focus (`TerminalEvent::Focused`).

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11, gpui-fast `NativeView`, gpui-libghostty.

**Spec:** `docs/superpowers/specs/2026-12-08-terminal-split-design.md`

## Global Constraints

- No commit without the owner's approval ("Ask before committing to git."). Work on branch `terminal-split`, uncommitted; then one commit, subject-only, imperative, no attribution lines.
- Lines at most 100 columns. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` give nothing; `cargo test` passes.
- Exact copy: menu items "Split Right", "Split Down", "Switch Half". The question before a stop: `Terminate “<name>”?` for one running session, `Terminate “<a>” and “<b>”?` for two. Its text for one: "The running process and its children in this session will be stopped. Its output will be lost." (as today); for two: "The running processes and their children in these sessions will be stopped. Their output will be lost."
- Keys, all in `TERMINAL_VIEW_CONTEXT`: `cmd-d` → `SplitRight`, `cmd-shift-d` → `SplitDown`, `cmd-[` and `cmd-]` → `SwitchHalf`.
- The new half runs the login shell in the project folder: `spawn_session(project, None, window, cx)`.
- The halves are equal (`flex_1` each, `min_w_0`, `min_h_0`); the line between them is `border_r_1` (Right) or `border_b_1` (Down) in `theme.border`. No divider to drag.
- Docs in Simple Technical English. Manual checks are written, not run: the owner runs GUI checks. `site/` is not changed.

## Review Focus

1. Two terminals in one window: each half has its own size, clicks, keys and cursor; both follow the window size; both hide when another tab, project or view shows, and come back with the focus in the half that had it. (Manual check #218.)
2. The first half closes while the second runs: the second keeps running and fills the tab at the same place in the row. (`when_a_half_closes_the_other_half_fills_the_tab`, `the_selected_tab_follows_its_session_to_the_other_half`, Task 1; #220.)
3. Start Again in the second half: it stays the second half of the same tab, which stays selected, and gets the focus. (`start_again_keeps_the_half_in_its_place_and_gives_it_the_focus`, Task 1; #220.)
4. × on a split tab with one or two running halves: one question names them; Cancel keeps both; Terminate closes the tab. (`the_terminate_question_names_the_running_sessions`, Task 1; #221.)
5. ⌘D or ⇧⌘D on a split tab or on the New Session tab: nothing starts. (`only_a_tab_with_one_session_splits`, Task 1; #219.)

---

### Task 1: The split model

**Files:**
- Modify: `src/terminal/panel.rs` (new items after `ProjectTabs`; tests in its `tests` module)

**Interfaces:**
- Produces, private in `crate::terminal::panel`:
  - `enum SplitDirection { Right, Down }` (`Clone, Copy, Debug, PartialEq, Eq`)
  - `struct Split { first: TerminalSessionId, second: TerminalSessionId, direction: SplitDirection, second_focused: bool }` (same derives); `fn focused(&self) -> TerminalSessionId`
  - `fn split_target(shown: Tab, splits: &[Split]) -> Option<TerminalSessionId>`: the shown tab's session when that tab is not split; `None` for `Tab::New` and a split tab.
  - `fn is_second(splits: &[Split], id: TerminalSessionId) -> bool`
  - `fn tab_session(splits: &[Split], id: TerminalSessionId) -> TerminalSessionId`: the first half for a second half, else `id`.
  - `fn half_focused(splits: &mut [Split], id: TerminalSessionId)`: the split that has `id` gets `second_focused = id == second`; other splits do not change.
  - `fn split_closed(splits: &mut Vec<Split>, id: TerminalSessionId) -> Option<TerminalSessionId>`: removes the split that has `id`, returns its other half.
  - `fn split_restarted(splits: &mut [Split], old: TerminalSessionId, new: TerminalSessionId)`: `new` takes the place of `old` in its split, and that half gets the focus.
  - `fn terminate_question(running: &[&str]) -> String`
  - `impl ProjectTabs { fn replaced(&mut self, old: TerminalSessionId, new: TerminalSessionId) }`: a selected `Tab::Session(old)` becomes `Tab::Session(new)`; anything else stays.

- [ ] **Step 1: Write the failing tests** (in `mod tests`, with two helpers there: `fn s(n: u64) -> TerminalSessionId`, and `fn split() -> Split`, which gives `Split { first: s(1), second: s(2), direction: SplitDirection::Right, second_focused: true }`)

```rust
#[test]
fn only_a_tab_with_one_session_splits() {
    assert_eq!(split_target(Tab::Session(s(3)), &[split()]), Some(s(3)));
    assert_eq!(split_target(Tab::Session(s(1)), &[split()]), None);
    assert_eq!(split_target(Tab::New, &[]), None);
}

#[test]
fn a_second_half_has_no_tab_and_belongs_to_the_tab_of_its_first_half() {
    assert!(is_second(&[split()], s(2)));
    assert!(!is_second(&[split()], s(1)) && !is_second(&[split()], s(3)));
    assert_eq!(tab_session(&[split()], s(2)), s(1));
    assert_eq!(tab_session(&[split()], s(1)), s(1));
    assert_eq!(tab_session(&[split()], s(3)), s(3));
}

#[test]
fn the_half_that_gets_the_focus_is_the_focused_half() {
    let mut splits = [split()];
    half_focused(&mut splits, s(1));
    assert_eq!(splits[0].focused(), s(1));
    half_focused(&mut splits, s(3));
    assert_eq!(splits[0].focused(), s(1));
    half_focused(&mut splits, s(2));
    assert_eq!(splits[0].focused(), s(2));
}

#[test]
fn when_a_half_closes_the_other_half_fills_the_tab() {
    let mut splits = vec![split()];
    assert_eq!(split_closed(&mut splits, s(1)), Some(s(2)));
    assert!(splits.is_empty());
    let mut splits = vec![split()];
    assert_eq!(split_closed(&mut splits, s(2)), Some(s(1)));
    assert!(splits.is_empty());
    let mut splits = vec![split()];
    assert_eq!(split_closed(&mut splits, s(3)), None);
    assert_eq!(splits, [split()]);
}

#[test]
fn the_selected_tab_follows_its_session_to_the_other_half() {
    let mut tabs = ProjectTabs { selected: Some(Tab::Session(s(1))), new_open: false };
    tabs.replaced(s(1), s(2));
    assert_eq!(tabs.selected, Some(Tab::Session(s(2))));
    let mut other = ProjectTabs { selected: Some(Tab::Session(s(3))), new_open: true };
    other.replaced(s(1), s(2));
    assert_eq!(other, ProjectTabs { selected: Some(Tab::Session(s(3))), new_open: true });
}

#[test]
fn start_again_keeps_the_half_in_its_place_and_gives_it_the_focus() {
    let mut splits = [split()];
    split_restarted(&mut splits, s(1), s(5));
    assert_eq!(splits[0], Split { first: s(5), second_focused: false, ..split() });
    split_restarted(&mut splits, s(2), s(6));
    assert_eq!(splits[0], Split { first: s(5), second: s(6), ..split() });
}

#[test]
fn the_terminate_question_names_the_running_sessions() {
    assert_eq!(terminate_question(&["fish"]), "Terminate “fish”?");
    assert_eq!(terminate_question(&["fish", "claude"]), "Terminate “fish” and “claude”?");
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --bin rad terminal::panel 2>&1 | tail -20`
Expected: compile errors: `Split`, `split_target`, `is_second`, … not found.

- [ ] **Step 3: Implement the items of the Interfaces block in `src/terminal/panel.rs`**

`TerminalPanel` gets the field `splits: Vec<Split>` (empty in `new`). Do not add `#[allow(dead_code)]`: Task 3 uses every item. Until then the build warns about unused items, so run clippy after Task 3.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test --bin rad terminal::panel 2>&1 | tail -5`
Expected: all `terminal::panel` tests pass.

### Task 2: Actions, keys and the Terminal menu

**Files:**
- Modify: `src/app/mod.rs` (`actions!` list, `key_bindings`, `terminal_menu`, tests `the_terminal_menu_opens_agent_settings` and `each_shortcut_reaches_its_action`)

**Interfaces:**
- Produces: actions `crate::app::{SplitRight, SplitDown, SwitchHalf}` (unit actions in the `rad` namespace, next to `NewSession`).

- [ ] **Step 1: Write the failing tests**

In `the_terminal_menu_opens_agent_settings`, the expected items become:

```rust
[
    "New Session (rad::NewSession)",
    "-",
    "Split Right (rad::SplitRight)",
    "Split Down (rad::SplitDown)",
    "Switch Half (rad::SwitchHalf)",
    "-",
    "Previous Session (rad::PreviousSession)",
    "Next Session (rad::NextSession)",
    "-",
    "Agent Settings… (rad::OpenAgentSettings)",
]
```

In `each_shortcut_reaches_its_action`, after the ⇧⌘[ ⇧⌘] block:

```rust
// ⌘D ⇧⌘D split the shown session's tab; ⌘[ ⌘] give the focus to its other half.
for names in [&terminal[..], &terminal_view[..]] {
    assert!(does("cmd-d", names, &SplitRight), "in {names:?}");
    assert!(does("cmd-shift-d", names, &SplitDown), "in {names:?}");
    assert!(does("cmd-[", names, &SwitchHalf), "in {names:?}");
    assert!(does("cmd-]", names, &SwitchHalf), "in {names:?}");
}
for names in [&editor[..], &browse_view[..], &search_field[..], &review[..]] {
    assert!(found("cmd-d", names).is_none(), "cmd-d in {names:?}");
    assert!(found("cmd-shift-d", names).is_none(), "cmd-shift-d in {names:?}");
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --bin rad app:: 2>&1 | tail -20`
Expected: compile errors: `SplitRight`, `SplitDown`, `SwitchHalf` not found.

- [ ] **Step 3: Add the actions, the four bindings of Global Constraints, and the menu items in the order of the test**

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test --bin rad app:: 2>&1 | tail -5`
Expected: pass.

### Task 3: The panel shows and runs the halves

**Files:**
- Modify: `src/terminal/ghostty.rs` (`TerminalEvent`, the `on_focus` subscription in `Terminal::spawn`)
- Modify: `src/terminal/panel.rs` (`TerminalPanel`)

**Interfaces:**
- Consumes: Task 1's items; Task 2's actions.
- Produces: `TerminalEvent::Focused` ("The terminal got the keyboard focus"), emitted in the `cx.on_focus` callback after `sync_focus`.

The GPUI wiring has no unit tests: Task 1's tests carry its rules, and manual checks #218–#221 (Task 4) cover what shows. Each step names the rule it applies.

- [ ] **Step 1: `ghostty.rs`.** Add `TerminalEvent::Focused` and emit it. In `spawn_session`, the subscription matches both events: `OpenFile` as today; `Focused` → `half_focused(&mut this.splits, id)` and `cx.notify()` (the tab's label follows the focused half).

- [ ] **Step 2: The row, visibility and focus.**
  - `project_row` leaves out sessions for which `is_second` holds.
  - `sync_visibility`: the shown tab's session and, when it is split, its second half are visible.
  - New `fn split_of(&self, first: TerminalSessionId) -> Option<&Split>` (the split whose `first` is `first`) and `fn focused_half(&self, first: TerminalSessionId) -> TerminalSessionId` (`split.focused()`, else `first`).
  - `focus_active` focuses `focused_half` of the shown session.

- [ ] **Step 3: Split and Switch Half.**
  - `fn split(&mut self, direction: SplitDirection, window: &mut Window, cx: &mut Context<Self>)`: does nothing without a selected project or when `split_target(shown_tab, &self.splits)` is `None`. Else `spawn_session(project, None, window, cx)`; on `Ok`, insert the session right after the first half in `self.sessions` (so it takes the first half's place in the row when that closes), push `Split { first, second, direction, second_focused: true }`, clear `self.error`, `tab_changed`. On `Err(e)`, `self.error = Some((project, e))` and `cx.notify()`, as `start_in` does.
  - `fn switch_half(&mut self, window: &mut Window, cx: &mut Context<Self>)`: in the shown tab's split, `second_focused = !second_focused`; then `focus_active` and `cx.notify()`. Nothing for a tab that is not split.
  - In `render`, `on_action` for `SplitRight` → `split(SplitDirection::Right, …)`, `SplitDown` → `split(SplitDirection::Down, …)`, `SwitchHalf` → `switch_half`.

- [ ] **Step 4: Close, Start Again and Rename.**
  - `remove_session`: when `split_closed(&mut self.splits, id)` gives `Some(left)`, remove the session, call `replaced(id, left)` on the project's `ProjectTabs`, `cx.notify()` and return: the tab stays. Else as today.
  - `close_active` (⌘W): `Tab::Session(id)` closes `focused_half(id)` with `request_close`.
  - `request_close`: its title is `terminate_question(&[s.title.as_str()])`.
  - New `fn request_close_tab(&mut self, id: TerminalSessionId, window: &mut Window, cx: &mut Context<Self>)` for the tab's ×: closes `id` and its second half. With no running half, both go at once (`remove_session` each, then `tab_changed`). Else one `crate::app::confirm` with `terminate_question` of the running halves' titles and the text of Global Constraints (one or two), "Terminate", and an `on_ok` that removes both and calls `tab_changed`.
  - `restart`: after the session is replaced, `split_restarted(&mut self.splits, id, new_id)`, then `started(tab_session(&self.splits, new_id), false)`.
  - `start_rename`: selects `Tab::Session(tab_session(&self.splits, id))` when that tab does not show.

- [ ] **Step 5: Render.**
  - `render_tabs`: a session tab shows the icon, `"{title} #{id}"` and dot of `focused_half(id)`; its double-click and its Rename menu item rename that half; its × calls `request_close_tab(id)`. A click still selects `Tab::Session(id)`.
  - `render_session(&self, s, dark, focused: bool, cx)`: the root gets `.id(("session", s.id.0))`, so the two halves' buttons have their own ids; when `!focused`, the name on the line uses `muted_foreground`. A tab that is not split passes `true`.
  - New `fn render_split(&self, first: &TerminalSession, second: &TerminalSession, split: Split, dark: bool, cx: &Context<Self>) -> impl IntoElement`: `h_flex` for `Right`, `v_flex` for `Down`, `size_full`; each half a `div().flex_1().min_w_0().min_h_0()` with its `render_session`; the first half has the line of Global Constraints. `focused` is `split.focused() == s.id`.
  - In `render`, a split session tab renders `render_split`, else `render_session` as today.

- [ ] **Step 6: Build and run every check**

Run: `cargo fmt && cargo fmt --check && cargo clippy --all-targets -- -D warnings 2>&1 | tail -3 && cargo test 2>&1 | grep -E '^test result|FAILED|panicked'`
Expected: no fmt output, clippy `Finished` with no warning, `test result: ok`.

### Task 4: Docs, manual checks, and a build for the owner

**Files:**
- Modify: `docs/setup.md` (a new bullet after the Terminal tab row bullet), `README.md` (the **Terminal** line), `docs/manual-checks.md` (new section before "## End-to-end walkthrough (M6)"), `docs/progress.md` (new section before "## Next")

- [ ] **Step 1: `docs/setup.md`.** The new bullet says: Terminal → Split Right (⌘D) and Split Down (⇧⌘D) split the shown session's tab in two halves; the new half is on the right or below and runs a shell in the project folder; each half has its own line and bar, whose buttons act on that half; the other half's name is grey; ⌘[ and ⌘] (Terminal → Switch Half) and a click give the focus to a half; the tab shows the half with the focus; ⌘W and a double-click on the tab act on that half; when a half closes, the other fills the tab; × closes both halves and asks first when one runs; a tab has two halves at most, so ⌘D and ⇧⌘D do nothing on a split tab and on the New Session tab.

- [ ] **Step 2: `README.md`.** The **Terminal** line adds: sessions are tabs, and ⌘D or ⇧⌘D splits a tab in two halves.

- [ ] **Step 3: `docs/manual-checks.md`.** Section "## Split terminals (added 2026-12-08)", table `| # | Check | Expected | Status |`, status "Not run":
  - #218: start a shell; ⌘D; type in each half; resize the window; ⇧⌘] to another tab and back; ⌘1 and ⌘3 → a shell on the right, each half half of the tab, each takes its own clicks and keys, both follow the window, both hide and come back, the focus comes back to the half that had it.
  - #219: in a session, ⇧⌘D; ⌘] and ⌘[; click each half; double-click the tab; ⌘D on the split tab and on the New Session tab → a shell below; the focus moves; the tab's icon, name and dot follow the focused half; the other half's name is grey; the double-click renames the focused half; no third session starts.
  - #220: in a split tab with both running, ⌘W in the first half and Terminate; split again; `exit` in the new half, Start Again, ⌘W → RAD asks; the second half fills the tab at the same place in the row; Start Again keeps the half and its focus; after ⌘W the first half fills the tab.
  - #221: × on a split tab with both running: Cancel, then × and Terminate; ⌘-click a path in a second half; change the theme while a split shows; ⌘Q with a split running → one question names both halves; Cancel keeps both; Terminate closes the tab; the path opens in Browse; both halves change colors; the quit question counts both sessions.

- [ ] **Step 4: `docs/progress.md`.** Section "## Split terminals (2026-12-08)": what the owner asked, the calls of the spec, the tests of Task 1 and Task 2, manual checks #218–#221.

- [ ] **Step 5: Run every check again** (Task 3, Step 6), then build `dist/RAD.app` for the owner: first `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'` as its own command; build with `scripts/package-app.sh` only when it prints nothing. Then ask the owner whether to commit.
