# Multiple Windows Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** RAD opens several windows; each window has its own open projects, and the project list, settings and language servers are shared.

**Architecture:** A new app-wide `Projects` entity owns `ProjectStore` (now with one `WindowState` per window), Git discovery, file watching, the login environment and saving. Each window keeps a `Session`, now a thin view onto its own entry in `Projects`, so Browse, Review and Terminal keep their `Entity<Session>` and `SessionEvent`s. One `LanguageManager` serves the app. A small registry of open `RadWindow`s handles New Window, Close Window, Quit and "show the window that has this project".

**Tech Stack:** Rust 2024 (toolchain 1.98.1), GPUI through GPUI Kit 0.11 (backend `gpui-pre` 0.3.14), gpui-libghostty, serde_json.

**Spec:** `docs/superpowers/specs/2026-12-01-multiple-windows-design.md`

## Global Constraints

- Checks: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked`. 268 tests pass before this work.
- Tests and GUI runs use test folders: `RAD_DATA_DIR` and `RAD_CONFIG_DIR` under the session scratchpad. Never read or write `~/.config/rad` or `~/Library/Application Support/RAD`.
- No commits: the owner approves commits after the work. Leave everything on branch `multiple-windows`.
- `projects.json`: `schema_version` 2. Format 1 files are migrated on read. A newer format is refused and never overwritten (today's rule).
- Shortcuts: ⌘N New Window, ⇧⌘W Close Window, ⌘M Minimize. ⌘W stays Close Tab. ⌘Q stays Quit.
- Menu texts: File → "New Window", "Close Window"; menu "Window" with "Minimize", "Zoom"; Dock menu "New Window"; project menu "Open", "Open in New Window", "Close", "Show Window"; group menu "Open Group", "Open Group in New Window", "Close Group".
- Alert texts stay as today: "Close the RAD window?" / "Quit RAD?", text "{N terminal session(s)} {is|are} still running. Their processes will be stopped.", buttons "Terminate and Close" / "Terminate and Quit".
- New window: size of the window in front, 28 px lower and 28 px to the right; else the middle of the display's visible area; with no window in front, 1280 × 820 in the middle of the main display. Minimum size 720 × 480 (today).
- Docs and UI text in Simple Technical English, like the existing docs.

## Review Focus

- GPUI panics when code reads or updates an entity during its own update. `Projects` methods must never call back into a `Session`, a view or `Projects` itself; a `Session` method may update `Projects` once and return. Check every new `update` call for nesting.
- A project open in window B that is removed, or whose window closes, from window A: B's Browse, Review and Terminal must drop it without stale reads (`ProjectClosed` reaches the right window). Covered by the model tests in Task 1 and #95.
- A saved place on a display that is gone or smaller now: the window must open on screen. Covered by `placement` tests in Task 2.
- A language server must keep running while any window's open project uses it, and must stop when none does. Covered by `all_open` tests in Task 1 and the document-viewer tests in Task 3.
- The last window closed with running terminals: one question, then quit, and that window comes back at the next start. Covered by #95.

---

### Task 1: Window states in `ProjectStore`, shared `Projects`, per-window `Session`

The model change breaks every caller, so this task ends only when the whole crate compiles and the app works as before with one window.

**Files:**
- Modify: `src/projects/model.rs` (types, window-scoped rules, tests)
- Modify: `src/projects/persistence.rs` (format 1 migration, tests)
- Create: `src/projects/shared.rs` (`Projects`, `ProjectsEvent`, `WindowKey`; takes the watcher, discovery, login environment and saving from `session.rs`)
- Modify: `src/projects/session.rs` (per-window facade; re-exports `Discovery`, `FsChange`, `ProjectRuntime` from `shared.rs`)
- Modify: `src/projects/mod.rs`
- Modify (call sites): `src/app/window/mod.rs`, `src/app/window/projects_bar.rs`, `src/app/settings.rs`, `src/browse/mod.rs`, `src/review/view.rs`, `src/terminal/panel.rs`, `src/language/mod.rs`, `src/app/mod.rs`, `src/main.rs`

**Interfaces:**
- Produces (model, `src/projects/model.rs`):
  - `pub const PROJECTS_SCHEMA_VERSION: u32 = 2;`
  - `UiState` keeps only the window fields (`active_view`, `selected_project`, `sidebar_width`, `sidebar_visible`, `outline_width`, `file_panel_width`, `review_list_width`, `review_split`, `review_mode`, `review_tree`, `review_tree_width`) and gets `pub const DEFAULT: UiState` (used for `Default` and for an unknown window).
  - `pub struct SavedBounds { pub display: Option<Uuid>, pub x: f32, pub y: f32, pub width: f32, pub height: f32 }` (`display` skipped when `None`).
  - `pub struct WindowState { pub open: Vec<ProjectId>, pub ui: UiState, pub bounds: Option<SavedBounds> }` (serde defaults; `bounds` skipped when `None`), `impl WindowState { pub fn new(layout: Option<&UiState>, open: Vec<ProjectId>) -> Self }`.
  - `pub enum Opened { Here, Elsewhere(usize), Unknown }`.
  - `ProjectStore { schema_version, projects, groups, windows: Vec<WindowState>, review_base: BTreeMap<PathBuf, String>, project_ui: BTreeMap<ProjectId, ProjectUi> }`. `windows` is back to front.
  - `ProjectStore` methods: `window_of(&self, id) -> Option<usize>`, `is_open_in(&self, w: usize, id) -> bool`, `open_projects(&self, w: usize) -> impl Iterator<Item = &Project>`, `all_open(&self) -> impl Iterator<Item = &Project>`, `open_project(&mut self, w, id) -> Opened`, `close_project(&mut self, w, id) -> bool`, `open_group(&mut self, w, group) -> Vec<ProjectId>`, `remove_project(&mut self, id) -> Option<Project>`, `add_window(&mut self, window: WindowState) -> usize`, `remove_window(&mut self, w) -> Option<WindowState>`, `sanitize(&mut self)`. Removed: the `open` and `ui` fields, `is_open(id)`, `open_projects()` without a window.
- Produces (`src/projects/shared.rs`):
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub struct WindowKey(u64);`
  - `pub enum ProjectsEvent { ProjectsChanged, SelectionChanged(WindowKey), ProjectClosed(WindowKey, ProjectId), DiscoveryChanged, FsChanged(Arc<FsChange>), RefreshRequested(WindowKey), Notice(String) }`
  - `pub struct Projects { pub store: ProjectStore, pub config_dir: PathBuf, pub runtime: HashMap<ProjectId, ProjectRuntime>, pub login_shell: PathBuf, pub login_env: Option<Arc<LoginEnvironment>>, … }` with: `load(cx) -> Self`, `window_keys(&self) -> Vec<WindowKey>` (back to front), `take_notices(&mut self) -> Vec<String>`, `add_window(&mut self, WindowState, cx) -> WindowKey`, `forget_window(&mut self, WindowKey, cx)`, `window(&self, key) -> Option<&WindowState>`, `ui(&self, key) -> &UiState`, `open(&self, key) -> &[ProjectId]`, `window_of(&self, id) -> Option<WindowKey>`, `update_window(&mut self, key, cx, f: impl FnOnce(&mut WindowState))`, `update_store(&mut self, cx, f: impl FnOnce(&mut ProjectStore))`, `select_project(key, id, cx)`, `set_active_view(key, view, cx)`, `open_project(key, id, cx) -> Option<WindowKey>` (the other window when the project is open there), `open_group(key, group, cx)`, `close_project(key, id, cx)`, `add_projects(key, roots, group, cx) -> Option<WindowKey>`, `remove_project(id, cx)`, `new_group`, `rename_group`, `delete_group`, `move_to_group`, `move_to_place_of`, `set_folded`, `set_build_root_override` (as today's `Session` ones), `worktree(&self, id) -> Option<&WorktreeInfo>`, `request_refresh(key, cx)`, `mark_dirty(cx)`, `save_now(&mut self)`, `order_windows(&mut self, front_to_back: &[WindowKey])`.
  - `pub struct AppProjects(pub Entity<Projects>); impl Global` set in `main`.
- Produces (`src/projects/session.rs`): `Session { pub projects: Entity<Projects>, pub key: WindowKey, pub config_dir: PathBuf, … }`, `Session::new(projects, key, cx)`, and the facade below. `SessionEvent` stays as it is.

| Old call | New call |
| --- | --- |
| `ws.store.project(id)`, `.projects`, groups | `ws.store(cx).…` |
| `ws.store.open` / `ws.store.is_open(id)` / `ws.store.open_projects()` | `ws.open(cx)` / `ws.is_open(id, cx)` / `ws.open_projects(cx)` |
| `ws.store.ui.X` | `ws.ui(cx).X` |
| `s.store.ui.X = v; s.mark_dirty(cx)` | `s.update_ui(cx, \|ui\| ui.X = v)` |
| `ws.store.ui.projects` / `ws.store.ui.review_base` | `ws.store(cx).project_ui` / `ws.store(cx).review_base` |
| writes to those | `s.update_store(cx, \|store\| …)` |
| `ws.selected_project()` | `ws.selected_project(cx)` |
| `ws.worktree(id)` / `ws.runtime.get(&id)` | `ws.worktree(id, cx)` / `ws.runtime(id, cx)` |
| `ws.login_shell` / `ws.login_env` | `ws.login_shell(cx)` / `ws.login_env(cx)` |
| `s.notices` (taken at window start) | `projects.take_notices()` |
| `s.save_now()` | `projects.update(cx, \|p, _\| p.save_now())` |

- [ ] **Step 1: Write the failing model tests** in `src/projects/model.rs`. Adapt the existing tests that use `s.open`, `s.ui` and `s.ui.projects` to window 0 (helper `fn with_window() -> ProjectStore` that adds one empty window). Add:

```rust
#[test]
fn a_project_open_in_another_window_stays_there() {
    // a open in window 0; open_project(1, a) == Opened::Elsewhere(0); windows unchanged
}
#[test]
fn open_group_skips_projects_open_elsewhere_and_selects_one_open_here() {
    // group {a, b}; b open in window 0; open_group(1, g) == vec![a]; windows[1].ui.selected_project == Some(a); b still only in window 0
}
#[test]
fn remove_project_closes_it_in_the_window_that_has_it() {
    // a, b open in window 1, b selected; remove_project(b) → windows[1].open == [a], selected Some(a), project_ui has no b
}
#[test]
fn sanitize_keeps_a_project_only_in_the_first_window_that_lists_it() {
    // windows[0].open = [a], windows[1].open = [a, b], windows[1] selects a → after sanitize windows[1].open == [b], selected Some(b)
}
#[test]
fn a_new_window_takes_the_layout_but_shows_browse_and_the_projects_bar() {
    // layout: Review view, sidebar hidden, widths 300/400, review_split true, review_tree true
    // WindowState::new(Some(&layout), vec![a]) → active_view Browse, sidebar_visible true, widths and Review options copied, selected Some(a), bounds None
}
#[test]
fn add_window_drops_projects_open_elsewhere_and_remove_window_closes_its_projects() {
    // a open in window 0; add_window(WindowState::new(None, vec![a, b])) → new window open == [b], selected Some(b)
    // remove_window(that index) → window_of(b) == None
}
#[test]
fn all_open_lists_the_open_projects_of_every_window() {}
```

Also `review_base` round trip moves to a `ProjectStore` test, and `UiState` tests keep `review_mode` (with the `branch_all` alias and the dropped `review_selected_project_only`).

- [ ] **Step 2: Write the failing persistence tests** in `src/projects/persistence.rs`:

```rust
#[test]
fn a_format_1_file_becomes_the_first_window() {
    // {"schema_version":1,"projects":[a,b],"open":[a,b],
    //  "ui":{"active_view":"review","selected_project":b,"sidebar_width":300.0,
    //        "review_base":{"/w":"develop"},"projects":{a:{"expanded_dirs":["src"]}}}}
    // load → schema_version 2, windows.len() == 1, windows[0].open == [a, b], ui.active_view == Review,
    // selected Some(b), sidebar_width 300.0, review_base["/w"] == "develop", project_ui[a].expanded_dirs == ["src"]
    // save, then the file text has "windows" and no top-level "open" or "ui"
}
```

Adapt `projects_round_trip` (two windows, the second with `SavedBounds { display: Some(uuid), x: 120.0, y: 80.0, width: 1280.0, height: 820.0 }`) and `load_sanitizes_stale_ids` (a format 1 file with a ghost id in `open` and `ui.selected_project`: one window, empty `open`, no selection).

- [ ] **Step 3: Implement the model** (`model.rs`). Rules: `open_project` returns `Unknown` for an unknown project or window, `Elsewhere(x)` when another window has it (no change), else opens it at the end of `windows[w].open` and selects it. `close_project` keeps today's selection rule inside the window. `open_group` opens the members that no window has open; it keeps the selection when it is in the group, else selects the first member open in this window. `add_window` keeps only known ids that no other window has open, without duplicates, and fixes the selection; `sanitize` does the same for every window in order, keeps today's group and order rules, and drops `project_ui` entries of unknown projects.

- [ ] **Step 4: Implement `fn migrate_v1(value: &mut serde_json::Value)`** in `persistence.rs`, called by `load_projects` for a file with `schema_version` 1 before deserializing: `ui.projects` → `project_ui`, `ui.review_base` → `review_base`, `{"open": open, "ui": rest of ui}` → `windows[0]`, `schema_version` → 2.

- [ ] **Step 5: Create `src/projects/shared.rs`.** Move from `session.rs`: `Discovery`, `ProjectRuntime`, `FsChange`, `absorb`, `forward_event`, the save sequence (`SAVE_SEQ`, `LAST_WRITTEN`, `write_snapshot`) and their tests, the watcher, discovery and login environment code. `Projects` keeps `keys: Vec<WindowKey>` beside `store.windows` (same index). After every change of an open list, one private `open_changed(cx)` discovers projects that are newly open in any window, drops the runtime of projects no window has open, and syncs the watches (it replaces today's per-call `discover` and `runtime.remove`). Events: `open_project`/`open_group`/`add_projects` emit `SelectionChanged(key)` and `ProjectsChanged`; `close_project` emits `ProjectClosed(key, id)`, `SelectionChanged(key)`, `ProjectsChanged`; `remove_project` emits those for the window that had it; `forget_window` emits `ProjectClosed(key, id)` for each of its projects. Pure helper with a test: `fn window_order(keys: &[WindowKey], front_to_back: &[WindowKey]) -> Vec<usize>` (indexes back to front; keys missing from `front_to_back` first, in their old order), used by `order_windows`.

- [ ] **Step 6: Rewrite `Session` as the per-window facade.** It observes `Projects` (notify) and subscribes to `ProjectsEvent`, re-emitting the window events only for its own `key` and the shared events always. The facade reads return data borrowed from `cx`, for example `pub fn ui<'a>(&self, cx: &'a App) -> &'a UiState`.

- [ ] **Step 7: Move the call sites** to the table above. `LanguageManager::new(projects: Entity<Projects>, cx)` replaces `Entity<Session>` (Browse still creates one per window in this task). `main` creates `Projects`, sets `AppProjects`, and `app::open_main_window` opens the front saved window (or `add_window(WindowState::new(None, vec![]))` when there is none). `RadWindow::new(key, notices, window, cx)` creates its `Session`.

- [ ] **Step 8: Run the checks.** Expected: all pass, about 280 tests.

- [ ] **Step 9: GUI smoke test** (test folders; a copy of the owner's format 1 file is not used: write a format 1 file by hand). Start RAD: the window shows the projects of the file, Browse, Review and Terminal work, and after quit `projects.json` is format 2 with one window.

### Task 2: Window places

**Files:**
- Create: `src/app/placement.rs`
- Modify: `src/app/mod.rs` (`pub mod placement;`)

**Interfaces:**
- Produces: `pub const STEP: f32 = 28.;`, `pub fn default_size() -> Size<Pixels>` (1280 × 820), `pub fn cascade(front: Bounds<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels>`, `pub fn centered(size: Size<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels>`, `pub fn fitted(saved: Bounds<Pixels>, display: Bounds<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels>`. All in one display's coordinates (origin at its top-left), as `Window::bounds` and `PlatformDisplay::visible_bounds` give them.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_new_window_steps_down_and_right_of_the_front_one() {
    // cascade((100,100,800,600), visible (0,25,1440,875)) == (128,128,800,600)
}
#[test]
fn a_new_window_that_would_leave_the_display_opens_in_the_middle() {
    // cascade((700,300,800,600), visible (0,25,1440,875)) == (320,162.5,800,600)
}
#[test]
fn a_size_larger_than_the_display_is_made_smaller() {
    // centered(size(3000,2000), visible (0,25,1440,875)) == (0,25,1440,875)
}
#[test]
fn a_saved_place_inside_its_display_is_kept_and_one_outside_is_moved_in() {
    // fitted((100,100,800,600), display (0,0,1440,900), visible (0,25,1440,875)) unchanged
    // fitted((2000,100,800,600), …) == (640,100,800,600)
    // fitted((0,0,3000,2000), …) == (0,25,1440,875)
}
```

- [ ] **Step 2: Run them; they fail to compile.** Run: `cargo test --locked placement`
- [ ] **Step 3: Implement.** `cascade`: `front` moved by `STEP`, kept when it lies inside `visible`, else `centered(front.size, visible)`. `centered`: size clamped to `visible`, then centered in it. `fitted`: `saved` when it lies inside `display`; else size clamped to `visible` and the origin clamped so the window lies inside `visible`.
- [ ] **Step 4: Run them; they pass.**

### Task 3: One `LanguageManager` for the app

**Files:**
- Modify: `src/language/mod.rs`, `src/browse/mod.rs`, `src/app/window/mod.rs`, `src/app/mod.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `Projects`, `ProjectsEvent`, `ProjectStore::all_open` (Task 1).
- Produces: `pub struct AppLanguage(pub Entity<LanguageManager>); impl Global` (set in `main` after `AppProjects`); `LanguageManager::document_changed(&mut self, uri, text, revision, viewer: EntityId, cx)`; `LanguageManager::document_closed(&mut self, uri, viewer: EntityId, cx)`; `LanguageManager::status_summary(&self, roots: &[PathBuf]) -> Option<String>`; `BrowseView::release(&mut self, cx)` (replaces `shutdown`).

- [ ] **Step 1: Write the failing test** for the viewer count, a private helper `struct Viewers(HashMap<DocUri, HashSet<EntityId>>)` with `fn show(&mut self, uri: &DocUri, viewer: EntityId)` and `fn hide(&mut self, uri: &DocUri, viewer: EntityId) -> bool` (true when no viewer is left):

```rust
#[test]
fn a_document_two_windows_show_stays_open_until_both_let_go() {
    // show(u, 1); show(u, 2); hide(u, 1) == false; hide(u, 1) == false; hide(u, 2) == true
}
```

(`EntityId` is built in tests with `EntityId::from(1u64)`.)

- [ ] **Step 2: Implement.** `document_closed` sends `didClose` and forgets the document only when `hide` returns true. `LanguageManager::new` subscribes to `ProjectsEvent::FsChanged` (calls `files_changed`) and `ProjectsEvent::ProjectClosed` (calls `project_closed`, which counts `store.all_open()` and their worktrees). Browse takes the manager from `AppLanguage`, passes `cx.entity_id()` as the viewer, and stops calling `files_changed` and `project_closed`. `status_summary` keeps only servers whose build root `serves_project` one of `roots`; the title bar passes the window's open project roots. The app quit handler in `main` calls `shutdown_all` once, then `kill_all_server_groups`.
- [ ] **Step 3: Run the checks.** Expected: all pass.

### Task 4: Several windows

**Files:**
- Create: `src/app/windows.rs` (registry and window glue)
- Modify: `src/app/mod.rs` (actions, keys, menus, Dock menu, global handlers), `src/app/window/mod.rs` (`RadWindow`), `src/main.rs`

**Interfaces:**
- Consumes: Task 1 (`Projects`, `WindowState::new`, `SavedBounds`), Task 2 (`placement`), Task 3 (`AppLanguage`).
- Produces:
  - Actions `NewWindow`, `Minimize`, `Zoom` in `actions!(rad, …)`.
  - `windows.rs`: `struct OpenWindows(Vec<OpenWindow>)` (Global), `pub struct OpenWindow { pub key: WindowKey, pub handle: AnyWindowHandle, pub view: WeakEntity<RadWindow> }`; `pub fn open_saved(cx: &mut App)`, `pub fn open_new(open: Vec<ProjectId>, cx: &mut App)`, `pub fn show(key: WindowKey, project: Option<ProjectId>, cx: &mut App)`, `pub fn find(key: WindowKey, cx: &App) -> Option<OpenWindow>`, `pub fn front(cx: &App) -> Option<OpenWindow>`, `pub fn count(cx: &App) -> usize`, `pub fn unregister(key: WindowKey, cx: &mut App)`, `pub fn quit(cx: &mut App)`, `pub fn on_app_quit(cx: &mut App)`.
  - `RadWindow`: `pub fn running_sessions(&self, cx: &App) -> usize`, `pub fn running_for_project(&self, id, cx: &App) -> usize`, `pub fn terminate_project(&mut self, id, cx)`, `pub fn confirm_quit(&mut self, running: usize, window, cx)`, `pub fn shutdown(&mut self, window: &mut Window, cx)` (once: saves the place into its `WindowState`, Browse state, stops terminals, `browse.release`).

- [ ] **Step 1: Write the failing key test** in `src/app/mod.rs` (extend `each_shortcut_reaches_its_action`): `cmd-n` reaches `NewWindow` in the editor, Review, the Terminal view and a focused terminal; `cmd-shift-w` reaches `CloseWindow` and `cmd-m` reaches `Minimize` in all four; `cmd-w` still reaches `CloseTab`.
- [ ] **Step 2: Run it; it fails.** Run: `cargo test --locked each_shortcut_reaches_its_action`
- [ ] **Step 3: Add the actions, bindings and menus.** `cmd-n` with no context (like `cmd-q`); `cmd-shift-w` and `cmd-m` in `WINDOW_CONTEXT`. File menu starts with "New Window" and a separator. New `Menu::new("Window")` with "Minimize" and "Zoom", after Language. `cx.set_dock_menu(vec![MenuItem::action("New Window", NewWindow)])`. `cx.on_action` handlers for `NewWindow` (`open_new(vec![])`) and `Quit` (`quit`); remove `RadWindow`'s own `Quit` handler and its `on_app_quit`.
- [ ] **Step 4: Run the key test; it passes.**
- [ ] **Step 5: Implement `windows.rs`.**
  - `open_saved`: for each `projects.window_keys()` (back to front) open a window; place: saved bounds on the display whose `uuid()` matches (`placement::fitted` with that display's `bounds()` and `visible_bounds()`, `display_id` set), else `placement::centered(saved size, primary visible)`, else `WindowBounds::centered(None, default_size)`. With no saved window, `add_window(WindowState::new(None, vec![]))` first. The load notes go to the last (front) window.
  - `open_new(open)`: the front window gives the layout (`WindowState::new(Some(front ui), open)`) and the place (`placement::cascade` with its display's `visible_bounds`, same `display_id`); without one, `default_size` centered on the main display.
  - `show(key, project)`: `window.activate_window()`; then `projects.select_project(key, id)`.
  - `front`: the active window when it is a RAD window, else the first RAD window in `cx.window_stack()`, else the last registered.
  - `quit`: sum `running_sessions` of all windows; zero → `cx.quit()`; else `confirm_quit` in the front window (OK → `cx.quit()`).
  - `on_app_quit` (registered once in `main`): `projects.order_windows(front-to-back keys from window_stack)`, `shutdown` every registered window, `projects.save_now()`, then the language steps of Task 3.
- [ ] **Step 6: Closing a window in `RadWindow`.** `should_close`: running sessions → today's question (OK → close); none → close. Close: `shutdown`; when `windows::count(cx) > 1` → `projects.forget_window(key)`, else `projects.save_now()` (the last window stays saved); `unregister`; the window goes. `main` keeps `on_window_closed` → quit when no window is left. `CloseWindow` (⇧⌘W) goes through `should_close`. `Minimize` and `Zoom` call `window.minimize_window()` and `window.zoom_window()`. The place is `window.window_bounds()` (any variant: its bounds) with `window.display(cx)?.uuid().ok()`.
- [ ] **Step 7: Run the checks.**
- [ ] **Step 8: GUI check** (test folders): ⌘N opens an empty window 28 px down and right; Dock → New Window; ⇧⌘W closes one window and the other stays; ⌘Q with sessions in two windows asks once; the next start restores both windows at their places.

### Task 5: One project, one window in the Projects bar

**Files:**
- Modify: `src/app/window/projects_bar.rs`, `src/app/window/mod.rs`

**Interfaces:**
- Consumes: `Session::open_project -> Option<WindowKey>`, `Session::add_projects -> Option<WindowKey>`, `Projects::window_of`, `windows::{show, open_new, find}`.

- [ ] **Step 1: Marks.** `render_list_row`: open in this window → today's dot; open in another window → a ring (7 px circle, 1 px border in `projects_open_mark`, no fill); closed → nothing.
- [ ] **Step 2: Clicks and menus.** A row click and "Open" call `open_project`; `Some(other)` → `windows::show(other, Some(id))`. Project menu: closed → "Open", "Open in New Window" (`windows::open_new(vec![id])`); open here → "Close"; open elsewhere → "Show Window". Group menu: "Open Group"; "Open Group in New Window" (the members no window has open, in group order; off when there are none); "Close Group" (the members open in this window; off when there are none). `add_projects_to`: `Some(other)` → `windows::show(other, None)`.
- [ ] **Step 3: Remove a project open in another window.** `request_remove_project` counts the running sessions in the window that has it (`windows::find(owner)` → `running_for_project`), and on OK stops them there (`terminate_project`) before `remove_project`.
- [ ] **Step 4: Run the checks.**
- [ ] **Step 5: GUI check:** the ring, the click that brings the other window forward, the menu items in the three states, Remove from the other window.

### Task 6: Settings in every window

**Files:**
- Modify: `src/app/window/mod.rs`

- [ ] **Step 1: Observe the shared settings.** In `RadWindow::new`: `cx.observe_global_in::<UiTheme>`, `::<CompactFolders>` and `::<ShowAgents>`. Each window keeps what it applied last (`terminal colors`, `compact`, `agents`) and applies a change to its own Browse or Terminal panel only when it differs, then `window.refresh()`. The menu and `reload_config` handlers only set the globals, `config.json` and the menus; they no longer update their own window's views directly. The code font: `reload_config` calls `cx.refresh_windows()` after `apply_code_font`.
- [ ] **Step 2: Run the checks.**
- [ ] **Step 3: GUI check:** a theme change, Compact Folders and Terminal → Codex in one window show at once in the other, also in a running terminal.

### Task 7: Docs and manual check #95

**Files:**
- Modify: `README.md`, `docs/setup.md`, `docs/progress.md`, `docs/manual-checks.md`

- [ ] **Step 1: README:** several windows, each with its own projects; `projects.json` also holds the windows.
- [ ] **Step 2: `docs/setup.md`:** the `projects.json` row (windows); format 2 and an older RAD; closing one window of several; ⌘N, ⇧⌘W, ⌘M; the Window and Dock menus.
- [ ] **Step 3: `docs/progress.md`:** a section "Multiple windows (2026-12-01)" with what changed, the tests and the manual check result.
- [ ] **Step 4: `docs/manual-checks.md`:** a section "Multiple windows (added 2026-12-01)" with #95 from the spec.
- [ ] **Step 5: Run #95** on `dist/RAD.app` rebuilt with `scripts/package-app.sh`, with the test folders, and record the result.
- [ ] **Step 6: Run the checks; then one final review by an Opus subagent of the whole branch diff against the spec.**
