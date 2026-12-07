# Terminal Tabs and the New Session Page Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Terminal view loses its left bar. Each project gets a row of session tabs in Browse's style, and a New Session tab whose page holds today's start buttons and Claude/Codex folders.

**Architecture:** `src/terminal/panel.rs` keeps the window's one `Vec<TerminalSession>` in start order and adds a pure tab model: `Tab`, `ProjectTabs` (per project: the selected tab and whether a New Session tab is open) and the functions `row`, `numbered_tab`, `neighbor_tab`, tested without GPUI. The panel draws the selected project's row, then the shown tab: a session (header, terminal and bottom bar, as today) or the New Session page (today's start rows and past rows). ⌘T becomes the action `NewSession`, which opens the page.

**Tech Stack:** Rust 2024, GPUI through gpui-kit 0.11 (gpui-component 0.11: `Button`, `Label`, `Icon`, `ContextMenuExt`).

**Spec:** `docs/superpowers/specs/2026-12-07-terminal-tabs-design.md`

## Global Constraints

- No commit without the owner's approval ("Ask before committing to git."). Work on branch `terminal-tabs`, uncommitted, until the owner says so; then one commit, subject-only, imperative.
- Lines at most 100 columns. `cargo fmt --check` and `cargo clippy --all-targets` give nothing.
- Exact copy: a session tab's label `"{title} #{id}"` (as the list has it today); "New Session" (tab and menu item); the + tooltip "New Session (⌘T)"; the Rename button's tooltip "Or double-click the session's tab". The Terminate dialog stays as it is.
- Icons: `IconName::Plus` for the New Session tab and +; `IconName::Close` for ×, as in Browse.
- The row looks like Browse's `render_tabs` (`src/browse/mod.rs`): the bar `overflow_x_scroll`, `border_b_1`, `theme.border`, `theme.tab_bar`; each tab `pl_3 pr_1 py_1 gap_1`, `border_r_1`, `theme.tab_active` when it shows, label `text_sm`, `muted_foreground` when it does not show; × an xsmall ghost button that calls `cx.stop_propagation()` first.
- The page: a column about 420 px wide, centered left to right, near the top, that scrolls; no title line.
- Docs in Simple Technical English. Manual checks are written but not run.
- `site/` is not changed. Its text stays true; its Terminal screenshots will show the old bar (the owner decides about new ones).

## Review Focus

1. Switching projects while a terminal shows: only the selected project's shown session is visible and has the focus; no terminal of another project shows through or takes keys. (Manual check #200.)
2. A project closes while its tabs show: its sessions stop, its `ProjectTabs` goes, and nothing shows a gone session. (`shown` falls back to the row's first tab: test in Task 1. Manual check #200.)
3. A start that fails (the project folder is missing), from the page or from Start Again: the red message shows; the New Session tab, or the ended session's tab, stays. (Manual check #202.)
4. Keys while the New Session page shows: ⌘T, ⌘W, ⌥1–⌥9 and ⇧⌘[ ⇧⌘] work, because the panel has the focus. (Manual check #201.)
5. A session of a project that is not selected ends: nothing else changes, and its dot is red when its project shows. (Manual check #200.)

---

### Task 1: The tab model

**Files:**
- Modify: `src/terminal/panel.rs` (new items after `impl TerminalSession`; tests in its `tests` module)

**Interfaces:**
- Produces, private in `crate::terminal::panel`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] enum Tab { Session(TerminalSessionId), New }`
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] struct ProjectTabs { selected: Option<Tab>, new_open: bool }`: `selected` is `None` until a tab is selected; `new_open` means a New Session tab is open next to sessions. A project without sessions always has the lone one, whatever `new_open` says.
  - `fn row(sessions: &[(TerminalSessionId, ProjectId)], project: ProjectId, new_open: bool) -> Vec<Tab>`: the project's sessions in the order of `sessions`, then `Tab::New` when `new_open` or when the project has no session.
  - `impl ProjectTabs`:
    - `fn shown(&self, row: &[Tab]) -> Tab`: `selected` when `row` has it, else `row[0]` (a row is never empty).
    - `fn open_new(&mut self, has_sessions: bool)`: selects `Tab::New`; sets `new_open` only when `has_sessions`.
    - `fn started(&mut self, id: TerminalSessionId, from_page: bool)`: selects `Tab::Session(id)`; `from_page` sets `new_open = false`.
    - `fn closed(&mut self, row: &[Tab], closing: Tab, sessions_left: bool)`: `row` is the row before the close. When `closing` is the shown tab, select the tab at its index in `row` without it, else the one before, else `None`. Otherwise select the tab that showed. `closing == Tab::New` or `!sessions_left` sets `new_open = false`.
  - `fn numbered_tab(row: &[Tab], number: usize) -> Option<Tab>`: counted from 1.
  - `fn neighbor_tab(row: &[Tab], current: Tab, forward: bool) -> Option<Tab>`: through `crate::app::step_index`.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `panel.rs` (import `ProjectTabs, Tab, TerminalSessionId, neighbor_tab, numbered_tab, row`):

```rust
#[test]
fn a_project_row_has_its_sessions_then_the_new_session_tab() {
    let (a, b, c) = (ProjectId::new(), ProjectId::new(), ProjectId::new());
    let s = |n| Tab::Session(TerminalSessionId(n));
    let sessions = [(TerminalSessionId(1), a), (TerminalSessionId(2), b), (TerminalSessionId(3), a)];
    assert_eq!(row(&sessions, a, false), [s(1), s(3)]);
    assert_eq!(row(&sessions, a, true), [s(1), s(3), Tab::New]);
    assert_eq!(row(&sessions, b, false), [s(2)]);
    // Without sessions the row is the New Session tab, once.
    assert_eq!(row(&sessions, c, false), [Tab::New]);
    assert_eq!(row(&sessions, c, true), [Tab::New]);
}

#[test]
fn without_sessions_the_lone_new_session_tab_shows_until_a_start_at_once() {
    let a = ProjectId::new();
    let mut tabs = ProjectTabs::default();
    assert_eq!(tabs.shown(&row(&[], a, tabs.new_open)), Tab::New);
    // ⌘T selects the lone tab and opens no second one.
    tabs.open_new(false);
    assert_eq!(tabs, ProjectTabs { selected: Some(Tab::New), new_open: false });
    // New Shell in the Projects bar, or a justfile ▶.
    tabs.started(TerminalSessionId(4), false);
    let after = row(&[(TerminalSessionId(4), a)], a, tabs.new_open);
    assert_eq!(after, [Tab::Session(TerminalSessionId(4))]);
    assert_eq!(tabs.shown(&after), Tab::Session(TerminalSessionId(4)));
}

#[test]
fn a_start_from_the_page_closes_the_new_session_tab_and_a_start_at_once_keeps_it() {
    let s = |n| Tab::Session(TerminalSessionId(n));
    let mut tabs = ProjectTabs { selected: Some(s(1)), new_open: false };
    tabs.open_new(true);
    tabs.open_new(true);
    assert_eq!(tabs, ProjectTabs { selected: Some(Tab::New), new_open: true });
    tabs.started(TerminalSessionId(2), false);
    assert_eq!(tabs, ProjectTabs { selected: Some(s(2)), new_open: true });
    tabs.open_new(true);
    tabs.started(TerminalSessionId(3), true);
    assert_eq!(tabs, ProjectTabs { selected: Some(s(3)), new_open: false });
}

#[test]
fn after_a_close_the_tab_at_its_place_shows_or_the_one_before_for_the_last() {
    let s = |n| Tab::Session(TerminalSessionId(n));
    let close = |row: &[Tab], shown: Tab, closing: Tab, sessions_left: bool| {
        let mut tabs = ProjectTabs { selected: Some(shown), new_open: row.contains(&Tab::New) };
        tabs.closed(row, closing, sessions_left);
        tabs
    };
    assert_eq!(close(&[s(1), s(2), s(3)], s(2), s(2), true).selected, Some(s(3)));
    assert_eq!(close(&[s(1), s(2), s(3)], s(3), s(3), true).selected, Some(s(2)));
    // A tab that does not show closes: the shown one stays.
    assert_eq!(close(&[s(1), s(2), s(3)], s(1), s(3), true).selected, Some(s(1)));
    let new_closed = close(&[s(1), Tab::New], Tab::New, Tab::New, true);
    assert_eq!(new_closed, ProjectTabs { selected: Some(s(1)), new_open: false });
    // The last session closes: the lone New Session tab shows.
    let last = close(&[s(1), Tab::New], s(1), s(1), false);
    assert!(!last.new_open);
    assert_eq!(last.shown(&[Tab::New]), Tab::New);
    assert_eq!(close(&[s(1)], s(1), s(1), false).shown(&[Tab::New]), Tab::New);
    // A selected session that is gone (its project closed): the row's first tab shows.
    let gone = ProjectTabs { selected: Some(s(9)), new_open: false };
    assert_eq!(gone.shown(&[s(1), Tab::New]), s(1));
}

#[test]
fn alt_numbers_and_steps_go_through_the_row_and_round_at_its_ends() {
    let s = |n| Tab::Session(TerminalSessionId(n));
    let r = [s(1), s(2), Tab::New];
    let numbers = [1, 3, 4, 0].map(|n| numbered_tab(&r, n));
    assert_eq!(numbers, [Some(s(1)), Some(Tab::New), None, None]);
    assert_eq!(neighbor_tab(&r, s(1), true), Some(s(2)));
    assert_eq!(neighbor_tab(&r, Tab::New, true), Some(s(1)));
    assert_eq!(neighbor_tab(&r, s(1), false), Some(Tab::New));
    assert_eq!(neighbor_tab(&[Tab::New], Tab::New, true), Some(Tab::New));
}
```

- [ ] **Step 2: Run them**

Run: `cargo test --bin rad -- a_project_row without_sessions_the_lone a_start_from_the_page after_a_close alt_numbers_and_steps`
Expected: FAIL to compile: `Tab`, `ProjectTabs`, `row`, `numbered_tab`, `neighbor_tab` are not found.

- [ ] **Step 3: Implement the items of the Interfaces block** after `impl TerminalSession`.

- [ ] **Step 4: Run them again**

Run: the command of Step 2.
Expected: 5 passed. Dead-code warnings for the new items are expected until Task 2.

---

### Task 2: The Terminal view with tabs

**Files:**
- Modify: `src/terminal/panel.rs` (fields, selection, start, restart, close, render)
- Modify: `src/app/mod.rs` (`NewShell` → `NewSession`, ⌘T, the Terminal menu, two tests, doc comments)
- Modify: `src/app/window/mod.rs` (the ⌘T handler; doc comments of `rename_session` and `close_tab`)
- Modify: `src/projects/model.rs` (remove `terminal_list_width`)

**Interfaces:**
- Consumes: Task 1's `Tab`, `ProjectTabs`, `row`, `numbered_tab`, `neighbor_tab`.
- Produces: `pub fn open_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>)` on `TerminalPanel` (⌘T, + and Terminal → New Session). `pub fn start(project, command, window, cx)` keeps its signature and is a start at once (Projects bar New Shell, `RunInTerminal`). `select` and `new_shell_for_selected` go. Action `crate::app::NewSession` replaces `NewShell`.

- [ ] **Step 1: Draw tabs and the New Session page** in `src/terminal/panel.rs` (GPUI glue: no unit test, as the earlier plans ruled; the manual checks of Task 3 cover it):
  - Fields: remove `active` and `panels`; add `tabs: HashMap<ProjectId, ProjectTabs>` ("Each open project's tabs, while RAD runs.").
  - Helpers: `selected_project(&self, cx: &App) -> Option<ProjectId>`; `project_row(&self, project) -> Vec<Tab>` (`row` over `(s.id, s.project_id)` of `self.sessions` and the project's `new_open`); `shown_tab(&self, project) -> Tab`; `shown_session(&self, cx: &App) -> Option<&TerminalSession>`.
  - `sync_visibility`: a terminal is visible when the view shows and its session is `shown_session`. `focus_active`: the shown session's terminal, else `self.focus`, so the page has the view's keys.
  - `select_tab(&mut self, project, tab: Tab, window, cx)` replaces `select`: sets `selected`, syncs, focuses; for `Tab::New` it also calls `load_past`. `select_number` and `step_session` use `numbered_tab` and `neighbor_tab` over `project_row(selected)`, with `shown_tab` as the current tab.
  - `open_new_session`: for the selected project, `open_new(has_sessions)`, then as `select_tab`.
  - `spawn_session` returns `Result<TerminalSession, String>` and no longer pushes. `start` and the page's rows (`start_row`, `past_rows`) call `start_in(&mut self, project, command, from_page: bool, window, cx)`: on `Ok` it pushes the session, calls `started(id, from_page)`, clears the error, syncs and focuses; on `Err` it sets the error and changes nothing else.
  - `restart`: spawn first. On `Ok`, put the new session at the old one's index (the old one drops) and call `started(new_id, false)`. On `Err`, set the error and keep the ended session.
  - `remove_session`: take the project's row before the removal, then `closed(&row, Tab::Session(id), sessions_left)`. `terminate_project` also removes the project's `ProjectTabs`.
  - `close_active` (⌘W): for a shown session, `request_close`; for `Tab::New`, `closed(&row, Tab::New, true)` only when the project has sessions.
  - `start_rename`: when the session's tab does not show, `select_tab(s.project_id, Tab::Session(id))` first.
  - The `SelectionChanged` subscription: `sync_visibility`, `load_past`, `cx.notify()`.
  - Render: the root is a `v_flex().size_full()` with today's key context, focus and three actions. With a selected project: `render_tabs`, the red message, then the shown session (header, terminal and bottom bar, as today) or `render_new_session_page`. Without one: the red message and "No open project. Open one in the Projects bar." centered, no row.
  - `fn render_tabs(&self, project: ProjectId, row: &[Tab], shown: Tab, dark: bool, cx: &Context<Self>) -> impl IntoElement`, in the look of Global Constraints:
    - A session tab has id `("terminal-tab", id.0)` and holds `command_icon`, the label, a 7 px `state_color` dot and × `("close-terminal-tab", id.0)` → `request_close`. A click selects it; a double click also dispatches `RenameSession { id }`. Its right-click menu has "Rename".
    - The New Session tab has id `"terminal-new-tab"` and holds `Icon::new(IconName::Plus).xsmall()` and "New Session". It has × `"close-new-tab"` only when the row has sessions.
    - After the last tab: `Button::new("new-session").xsmall().ghost().icon(IconName::Plus).tooltip("New Session (⌘T)")` → `open_new_session`.
  - `fn render_new_session_page(&self, project: ProjectId, dark: bool, cx: &Context<Self>) -> impl IntoElement`: `id("new-session-page")`, full size, `overflow_y_scroll`, with a column `w(px(420.))`, `max_w_full()`, centered, `pt_8`, `gap_1`, holding the rows that `render_session_list` has today, in its order.
  - The Rename button's tooltip: "Or double-click the session's tab".
  - Remove `select`, `select_first_for_selected_project`, `new_shell_for_selected`, `render_session_list`, the page "No terminal session selected" with "Start a Shell in the Selected Project", the `h_resizable` layout with its width and imports, and `by_open_project`, `numbered`, `neighbor` with their two tests.
  - `src/app/window/mod.rs`: the ⌘T handler calls `open_new_session` instead of `new_shell_for_selected`. `rename_session`'s comment says it asks for the new name in the Rename Session dialog. `close_tab`'s comment says ⌘W closes the selected tab in Terminal.

- [ ] **Step 2: Build and run the suite**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: all tests pass (Task 1's five included; the two list tests are gone); no warnings.

- [ ] **Step 3: Write the failing tests for New Session** in `src/app/mod.rs`:
  - `the_terminal_menu_opens_agent_settings`: the first item is `"New Session (rad::NewSession)"`.
  - `each_shortcut_reaches_its_action`: `does("cmd-t", …, &NewSession)` for `editor`, `terminal` and `terminal_view`; Review keeps `ToggleTree`.

- [ ] **Step 4: Run them**

Run: `cargo test --bin rad -- the_terminal_menu each_shortcut_reaches`
Expected: FAIL to compile: `NewSession` is not found.

- [ ] **Step 5: Rename the action `NewShell` to `NewSession`** in the actions list, the `cmd-t` binding, `terminal_menu` ("New Session") and the window's handler. Doc comments: `SelectSession` selects "tab `number` of the selected project's row"; the comment over the Terminal `cmd-{` `cmd-}` bindings names "the tab before and after in the Terminal view's row".

- [ ] **Step 6: Run them again**

Run: the command of Step 4. Expected: 2 passed.

- [ ] **Step 7: Write the failing test** in `src/projects/model.rs`, and delete `the_terminal_list_width_is_saved`:

```rust
#[test]
fn a_saved_terminal_list_width_still_loads() {
    // The Terminal view had a list of sessions, with its width, until 2026-12-07.
    let ui: UiState =
        serde_json::from_str(r#"{"active_view":"terminal","terminal_list_width":320.0}"#).unwrap();
    assert_eq!(ui.active_view, ViewKind::Terminal);
    let json = serde_json::to_string(&ui).unwrap();
    assert!(!json.contains("terminal_list_width"), "{json}");
}
```

- [ ] **Step 8: Run it**

Run: `cargo test --bin rad a_saved_terminal_list_width`
Expected: FAIL: the JSON still has `terminal_list_width`.

- [ ] **Step 9: Remove `terminal_list_width`** from `UiState`, `UiState::DEFAULT`, `default_terminal_list_width` and the test fixture that sets it (`terminal_list_width: 310.`).

- [ ] **Step 10: Run the whole suite**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: all pass; no warnings.

---

### Task 3: Docs and manual checks

**Files:**
- Modify: `docs/setup.md`, `docs/manual-checks.md`, `docs/progress.md`

**Interfaces:**
- Consumes: the behavior of Tasks 1–2 and the spec.

- [ ] **Step 1: `docs/setup.md`**
  - `shell_commands` row: "More commands for the Terminal view's New Session page". `agents.<name>.enabled` row: "Whether the New Session page shows the agent's button".
  - `panel_background` row: remove "the Terminal sessions". Narrow window: remove "and the list of sessions in the Terminal view".
  - Terminal notes: a new first-level bullet before the start buttons' bullet. It says that the row has one tab per session of the selected project, with icon, name, number and dot; that each project has its own row and keeps its selected tab while RAD runs, and sessions of other projects keep running; that ⌘T, Terminal → New Session and + open the New Session tab at the end of the row; that a project without a session shows only that tab; that × and ⌘W close a tab and RAD asks first for a running session; and the ⌥1–⌥9 and ⇧⌘[ ⇧⌘] sentences moved here, about tabs.
  - The start buttons' bullet: "The New Session page starts …", the session's tab takes the place of the New Session tab, and New Shell in a project's menu and a justfile ▶ start at once.
  - The bottom bar's bullet: "double-click the session's tab"; Start Again keeps the tab's place.

- [ ] **Step 2: `docs/manual-checks.md`**: a section "Terminal tabs and the New Session page (added 2026-12-07)" before "End-to-end walkthrough (M6)". First, one note line as the Back and Forward section has: the Terminal view no longer has the list on the left, and the steps of the earlier checks that use it no longer apply. Find those checks by reading each Terminal check; candidates are #78, #84, #92, #93, #97, #116, #122, #160, #171, #173, #178 and #180. Then four checks, all "Not run":
  - #199 New Session page and tabs: a sandbox project with no session shows only "New Session" (no ×) and the buttons at the top of a centered column, with no list on the left; Claude's folder opens; Terminal gives one tab "<shell> #1" with a green dot, and the terminal uses the whole width; + and ⌘T give one New Session tab with × at the end; Codex takes its place; New Shell from the Projects bar adds a tab before it, and the New Session tab stays.
  - #200 Per project: two projects with sessions; select A, B, A: each shows only its own tabs and its last selected tab, and no terminal of the other project shows; `exit` in B's session while A shows gives a red dot in B; closing B (Terminate and Close) leaves A's tabs as they were.
  - #201 Keys and closing: ⌥1, ⌥3, ⌥4, ⇧⌘] and ⇧⌘[ over three sessions and the New Session tab, going round; the same keys and ⌘T work while the page shows; × on a middle tab shows the tab at its place; ⌘W on the last running tab asks "Terminate “…”?" and then shows the one before; × closes the New Session tab; with no session left the page shows, and ⌘W there does nothing.
  - #202 Rename, Start Again and more: double-click and right-click → Rename open the Rename Session dialog; `exit` then Start Again keeps the tab's place with a new number; the Terminal menu has New Session ⌘T, Previous Session, Next Session, Agent Settings…; ⌘T in Review opens and closes the Tree; a justfile ▶ in a project without sessions gives a row with only that session's tab; with the project folder moved away (`mv` in a shell), Terminal on the page shows the red message and the New Session tab stays; a window saved before this change opens; a narrow window scrolls the row.

- [ ] **Step 3: `docs/progress.md`**: a section "Terminal tabs and the New Session page (2026-12-07)" before "## Next", as the sections before it: what the owner asked for, what changed, and "Manual checks #199–#202 are not run yet."

- [ ] **Step 4: Final checks**

Run: `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`
Expected: no output from fmt, no warnings, all tests pass. Then ask the owner whether to commit.
