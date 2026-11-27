# Projects and Groups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace workspaces with one list of projects and one-level groups, with open projects at the top of the Projects bar.

**Architecture:** A new `src/projects/` module holds the pure model (`ProjectStore`: projects, groups, open projects, UI state), the `projects.json` storage and the one-time move from workspace files. Tasks 1–3 add it next to the old `src/workspace/` module and test it. Task 4 switches the session and every view to it and deletes `src/workspace/`. Tasks 5–6 build the new Projects bar.

**Tech Stack:** Rust 2024, GPUI Kit 0.11 (`ContextMenuExt`, `DropdownMenu`, GPUI `on_drag` / `on_drop`), serde_json, tempfile (tests).

**Spec:** `docs/superpowers/specs/2026-11-27-projects-and-groups-design.md`

## Global Constraints

- Storage file: `projects.json` in the config folder (`RAD_CONFIG_DIR`, else `RAD_DATA_DIR`, else `~/.config/rad`). `schema_version` 1.
- Never change or delete `workspaces/*.json` or `app-state.json`. Never overwrite a `projects.json` that RAD cannot read.
- Groups are one level deep. A project is in one group or in none. Groups, and projects in each group, sort by name, case-insensitive. The open section keeps opening order.
- Group fold chevrons are the file tree's: `IconName::ChevronRight` folded, `IconName::ChevronDown` unfolded.
- UI texts: window title "<selected project> — RAD", or "RAD"; "Remove “<name>” from RAD?"; "Close the RAD window?"; Review choice "All open projects". No UI text says "workspace".
- File menu: Add Project Folder… (⌘⇧O), New Group…, Close Project, Remove Selected Project…, Close Window.
- No new dependencies. Tests use temporary folders, never the owner's `~/.config/rad`.
- No GUI runs while the owner is present. No commit per task: the executor batches commits and asks the owner first.
- Docs use Simple Technical English.
- Already done on the branch: screen order Browse, Review, Terminal (⌘1, ⌘2, ⌘3).

## Review Focus

1. A project folder that is in two workspaces: the move must keep every saved command, pick one build root and show a note when build roots differ. Pinned by `a_folder_in_two_workspaces_becomes_one_project` (Task 3).
2. A `projects.json` that is invalid JSON or from a newer RAD must stay byte-identical, even when the UI changes and asks to save. Pinned by `unreadable_projects_file_is_never_overwritten` (Task 2) and the `save_blocked` flag (Task 4 Step 4).
3. Closing or removing the selected project: the selection moves to the next open project, else the previous one, else none; Browse and Terminal must not keep showing the closed project. Pinned by `closing_the_selected_project_selects_the_next_open_one` (Task 1).
4. Hand-edited or old files with stale ids (an open id or saved tab state for a removed project, a project in a deleted group, a selected project that is not open). Pinned by `sanitize_drops_stale_ids_and_fixes_the_selection` (Task 1) and `load_sanitizes_stale_ids` (Task 2).
5. Two open projects in the same Git worktree share language servers: closing one must not stop the servers of the other. Pinned by `a_server_stays_while_an_open_project_shares_its_worktree` (Task 4 Step 6) and manual check #46.

---

### Task 1: The project store model

**Files:**
- Create: `src/projects/mod.rs`, `src/projects/model.rs`
- Modify: `src/main.rs` (add `mod projects;`)
- Test: `src/projects/model.rs`

**Interfaces:**
- Produces (in `crate::projects::model`):
  - Re-exports, until Task 4 moves their definitions here: `pub use crate::workspace::model::{LaunchConfig, LaunchConfigId, ProjectId, ProjectUi, ReviewMode, SavedDocument, ViewKind, WorkspaceUi as UiState};`
  - `pub const PROJECTS_SCHEMA_VERSION: u32 = 1;`
  - `GroupId` (a copy of the `id_type!` macro from `src/workspace/model.rs`).
  - `pub struct Group { pub id: GroupId, pub name: String, #[serde(default)] pub folded: bool }`
  - `pub struct Project { pub id: ProjectId, pub name: String, pub root: PathBuf, #[serde(default)] pub build_root_override: Option<PathBuf>, #[serde(default)] pub launch_configs: Vec<LaunchConfig>, #[serde(default)] pub group: Option<GroupId> }` and `Project::new(name, root) -> Project`.
  - `pub struct ProjectStore { pub schema_version: u32, #[serde(default)] pub projects: Vec<Project>, #[serde(default)] pub groups: Vec<Group>, #[serde(default)] pub open: Vec<ProjectId>, #[serde(default)] pub ui: UiState }` with `Default` (schema 1, empty) and `Clone, Debug, PartialEq, Serialize, Deserialize`.
  - Methods on `ProjectStore`: `project(&self, ProjectId) -> Option<&Project>`, `project_mut(&mut self, ProjectId) -> Option<&mut Project>`, `group(&self, GroupId) -> Option<&Group>`, `is_open(&self, ProjectId) -> bool`, `open_projects(&self) -> impl Iterator<Item = &Project>` (open order), `sorted_groups(&self) -> Vec<&Group>`, `projects_in(&self, Option<GroupId>) -> Vec<&Project>` (`None` = no group), `add_project(&mut self, root: PathBuf, group: Option<GroupId>) -> ProjectId`, `remove_project(&mut self, ProjectId) -> Option<Project>`, `open_project(&mut self, ProjectId) -> bool`, `close_project(&mut self, ProjectId) -> bool`, `open_group(&mut self, GroupId) -> Vec<ProjectId>`, `new_group(&mut self, name: &str) -> Option<GroupId>`, `rename_group(&mut self, GroupId, name: &str) -> bool`, `delete_group(&mut self, GroupId) -> bool`, `move_to_group(&mut self, ProjectId, Option<GroupId>) -> bool`, `set_folded(&mut self, GroupId, bool)`, `sanitize(&mut self)`.

Rules the tests pin: `add_project` dedupes by exact root (the existing project keeps its group), names the project after the folder, and does not open it. `open_project` appends to `open` when not open and selects the project; it returns false for an unknown id. `close_project` removes from `open`; when the project was selected, the selection moves to the project after it in `open`, else the one before it, else `None`; it returns false when the project was not open. `remove_project` closes, then drops the record and its `ui.projects` entry. `open_group` opens the group's closed projects in name order, returns them, and selects the group's first project by name unless the selected project is already in the group. Group names are trimmed; empty names are refused; duplicates are allowed. `delete_group` sets `group = None` on its projects. `move_to_group` refuses an unknown project or group. `sanitize` drops open ids and `ui.projects` keys that name no project, duplicate open ids, and `group` values that name no group; then a selection that is not open becomes the first open project, else `None`.

- [ ] **Step 1: Create the module.** `src/projects/mod.rs` has `pub mod model;` and, at the top, `#![allow(dead_code)] // Task 4 removes this when the app uses the module.` Add `mod projects;` to `src/main.rs`.

- [ ] **Step 2: Write the failing tests** in `src/projects/model.rs` (`#[cfg(test)] mod tests`). Helper: `fn ids(v: Vec<&Project>) -> Vec<ProjectId>`.

```rust
#[test]
fn add_project_dedupes_by_root_and_keeps_the_group() {
    let mut s = ProjectStore::default();
    let g = s.new_group("Work").unwrap();
    let a = s.add_project("/p/rad".into(), Some(g));
    assert_eq!(s.add_project("/p/rad".into(), None), a);
    assert_eq!(s.projects.len(), 1);
    assert_eq!(s.project(a).unwrap().group, Some(g));
    assert_eq!(s.project(a).unwrap().name, "rad");
    assert!(!s.is_open(a));
}

#[test]
fn closing_the_selected_project_selects_the_next_open_one() {
    let mut s = ProjectStore::default();
    let [a, b, c] = ["a", "b", "c"].map(|n| s.add_project(format!("/p/{n}").into(), None));
    for id in [a, b, c] { assert!(s.open_project(id)); }
    assert_eq!(s.ui.selected_project, Some(c));
    s.ui.selected_project = Some(b);
    assert!(s.close_project(b));
    assert_eq!(s.ui.selected_project, Some(c));
    assert!(s.close_project(a));
    assert_eq!(s.ui.selected_project, Some(c), "closing another project keeps the selection");
    assert!(s.close_project(c));
    assert_eq!(s.ui.selected_project, None);
    assert!(!s.close_project(c));
    assert_eq!(s.projects.len(), 3);
}

#[test]
fn open_group_opens_by_name_and_selects_the_first_unless_the_selection_is_inside() {
    let mut s = ProjectStore::default();
    let g = s.new_group("Work").unwrap();
    let x = s.add_project("/p/x".into(), None);
    let z = s.add_project("/p/zeta".into(), Some(g));
    let a = s.add_project("/p/Alpha".into(), Some(g));
    s.open_project(x);
    assert_eq!(s.open_group(g), vec![a, z]);
    assert_eq!(s.open, vec![x, a, z]);
    assert_eq!(s.ui.selected_project, Some(a));
    s.ui.selected_project = Some(z);
    s.close_project(a);
    assert_eq!(s.open_group(g), vec![a]);
    assert_eq!(s.ui.selected_project, Some(z));
}

#[test]
fn remove_project_closes_it_and_drops_its_saved_state() {
    let mut s = ProjectStore::default();
    let a = s.add_project("/p/a".into(), None);
    let b = s.add_project("/p/b".into(), None);
    s.open_project(a);
    s.open_project(b);
    s.ui.projects.insert(b, ProjectUi::default());
    assert!(s.remove_project(b).is_some());
    assert_eq!(s.open, vec![a]);
    assert_eq!(s.ui.selected_project, Some(a));
    assert!(s.project(b).is_none() && !s.ui.projects.contains_key(&b));
}

#[test]
fn groups_sort_by_name_and_deleting_one_keeps_its_projects() {
    let mut s = ProjectStore::default();
    let w = s.new_group("work").unwrap();
    let e = s.new_group("Experiments").unwrap();
    assert!(s.new_group("   ").is_none());
    assert_eq!(s.sorted_groups().iter().map(|g| g.id).collect::<Vec<_>>(), vec![e, w]);
    let b = s.add_project("/p/beta".into(), Some(w));
    let a = s.add_project("/p/Alpha".into(), Some(w));
    let n = s.add_project("/p/notes".into(), None);
    assert_eq!(ids(s.projects_in(Some(w))), vec![a, b]);
    assert!(s.rename_group(w, "  Job ") && s.group(w).unwrap().name == "Job");
    assert!(s.delete_group(w) && s.group(w).is_none());
    assert_eq!(ids(s.projects_in(None)), vec![a, b, n]);
}

#[test]
fn move_to_group_changes_the_group_and_refuses_unknown_ids() {
    let mut s = ProjectStore::default();
    let g = s.new_group("G").unwrap();
    let p = s.add_project("/p/p".into(), None);
    assert!(s.move_to_group(p, Some(g)) && s.project(p).unwrap().group == Some(g));
    assert!(s.move_to_group(p, None) && s.project(p).unwrap().group.is_none());
    assert!(!s.move_to_group(p, Some(GroupId::new())));
    assert!(!s.move_to_group(ProjectId::new(), None));
}

#[test]
fn sanitize_drops_stale_ids_and_fixes_the_selection() {
    let mut s = ProjectStore::default();
    let a = s.add_project("/p/a".into(), None);
    let b = s.add_project("/p/b".into(), None);
    let ghost = ProjectId::new();
    s.project_mut(b).unwrap().group = Some(GroupId::new());
    s.open = vec![ghost, a, a];
    s.ui.selected_project = Some(b);
    s.ui.projects.insert(ghost, ProjectUi::default());
    s.sanitize();
    assert_eq!(s.open, vec![a]);
    assert_eq!(s.project(b).unwrap().group, None);
    assert_eq!(s.ui.selected_project, Some(a));
    assert!(!s.ui.projects.contains_key(&ghost));
}
```

- [ ] **Step 3: Run the tests and see them fail.** Run: `cargo test --locked --bin rad projects::model` — Expected: compile errors for the missing items. Add the types and empty method bodies (`todo!()` is not allowed; return defaults such as `false`, `None`, `vec![]`) until the tests compile and fail on assertions.

- [ ] **Step 4: Implement the types and methods** in `src/projects/model.rs` with the rules above. Sorting: `to_lowercase()` of the name, then the name.

- [ ] **Step 5: Run the tests.** Run: `cargo test --locked --bin rad projects::model` — Expected: 7 passed. Then the full check: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` — Expected: clean, `99 passed; 0 failed; 4 ignored`.

---

### Task 2: `projects.json` storage

**Files:**
- Create: `src/projects/persistence.rs`
- Modify: `src/projects/mod.rs` (`pub mod persistence;`)
- Test: `src/projects/persistence.rs`

**Interfaces:**
- Consumes: `ProjectStore`, `PROJECTS_SCHEMA_VERSION`, `ProjectStore::sanitize` (Task 1); `crate::workspace::persistence::{write_atomic, LoadError}` (moved here in Task 4).
- Produces: `pub fn projects_path(base: &Path) -> PathBuf` (`base/projects.json`); `pub fn load_projects(base: &Path) -> Result<ProjectStore, LoadError>` (`Missing`, `Io`, `Corrupt`, `Unsupported`; the result is sanitized); `pub fn save_projects(base: &Path, store: &ProjectStore) -> io::Result<()>` (refuses, with an `Err`, when an existing file is not valid JSON or has a `schema_version` above 1; the file stays as it is).

- [ ] **Step 1: Write the failing tests.**

```rust
#[test]
fn projects_round_trip() // a store with one group, two projects (one with a LaunchConfig and a group), open = [first], ui.sidebar_width = 300.0 and a ProjectUi entry: save_projects, then load_projects == the store.

#[test]
fn unreadable_projects_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [&b"{ not json"[..], br#"{"schema_version": 99, "projects": []}"#] {
        fs::write(projects_path(dir.path()), bad).unwrap();
        assert!(matches!(load_projects(dir.path()), Err(LoadError::Corrupt(_) | LoadError::Unsupported { .. })));
        assert!(save_projects(dir.path(), &ProjectStore::default()).is_err());
        assert_eq!(fs::read(projects_path(dir.path())).unwrap(), bad);
    }
}

#[test]
fn load_sanitizes_stale_ids() // a file whose "open" names an unknown id: load_projects gives open == [] and selected_project == None; a missing file gives Err(LoadError::Missing).
```

- [ ] **Step 2: Run them and see them fail.** Run: `cargo test --locked --bin rad projects::persistence` — Expected: compile errors, then assertion failures after stubs.

- [ ] **Step 3: Implement** `projects_path`, `load_projects` (read, parse `serde_json::Value`, check `schema_version`, deserialize, `sanitize`) and `save_projects` (guard on the existing file, then `serde_json::to_vec_pretty` and `write_atomic`).

- [ ] **Step 4: Run the tests and the full check.** Expected: 3 passed; full suite clean, `102 passed`.

---

### Task 3: One-time move from workspace files

**Files:**
- Create: `src/projects/legacy.rs`
- Modify: `src/projects/mod.rs` (`pub mod legacy;`)
- Test: `src/projects/legacy.rs`

**Interfaces:**
- Consumes: Task 1 types; `crate::workspace::persistence::{list_workspaces, load_workspace, load_app_state, workspaces_dir}` and `crate::workspace::model::Workspace` (Task 4 moves what is still needed into this file).
- Produces: `pub fn migrate_workspaces(base: &Path) -> Option<(ProjectStore, Vec<String>)>`. `None` when `workspaces/` has no `.json` files. The `Vec<String>` holds notes for the user.

Rules (from the spec): each readable workspace becomes a group with its name; its projects keep id, name, root, build root, launch configs, and their `ui.projects` entry. The last open workspace (`app-state.json`) gives the open projects (its order), the selected project and the rest of `ui`; with no last workspace, nothing is open and `ui` is the default. `review_base` merges over all workspaces in group-name order, then the last workspace wins. A root that is in several workspaces becomes one project: the main copy is the one in the last workspace, else the one in the workspace whose name sorts first; it keeps its id, name, group and tabs; the other copies add launch configs that the project does not have (same id, or same `name`, `executable` and `args`); the build root is the main copy's, else the first other copy's (group-name order); when two copies have different `Some` build roots, a note names the project. An unreadable workspace file gives a note ("Could not read <tilde path>: <error>. It was left unchanged.") and is skipped.

- [ ] **Step 1: Write the failing tests.** Fixtures are raw JSON written with `fs::write` (not the old `save_workspace`, which Task 4 deletes). Helper: `fn write_ws(base: &Path, id: &str, name: &str, projects: serde_json::Value, ui: serde_json::Value)` and `fn write_last(base: &Path, id: &str)`.

```rust
#[test]
fn each_workspace_becomes_a_group_and_the_last_one_is_open()
// "Work" (last): /p/rad with launch config "Claude" and ui.projects tabs, /p/pet; ui: selected = pet, active_view = "review", sidebar_width = 300.
// "Experiments": /p/notes.
// Assert: groups named "Work" and "Experiments"; rad and pet in Work, notes in Experiments; ids kept;
// open == [rad, pet]; selected == pet; active_view == Review; sidebar_width == 300.0; rad's launch config and tabs kept; notes empty.

#[test]
fn a_folder_in_two_workspaces_becomes_one_project()
// "Work" (last): /p/rad id R1, launch "Claude" (claude, []), no build root, tabs T1.
// "Alpha": /p/rad id R2, launch "Claude" (claude, []) with another id, launch "Shell" (zsh), build root /p/rad/a, tabs T2.
// "Beta": /p/rad id R3, build root /p/rad/b.
// Assert: one project at /p/rad with id R1 in group "Work"; launch configs are Claude (R1's) and Shell;
// build root == /p/rad/a; ui.projects has R1 with T1 and no R2 or R3; one note that contains "rad".

#[test]
fn unreadable_workspace_files_are_skipped_with_a_note()
// good.json, bad.json ("{ x"), future.json (schema_version 99): good is moved, two notes, bad.json bytes unchanged.

#[test]
fn nothing_to_move_without_workspace_files() // empty folder: migrate_workspaces returns None.
```

- [ ] **Step 2: Run them and see them fail.** Run: `cargo test --locked --bin rad projects::legacy`.

- [ ] **Step 3: Implement `migrate_workspaces`** with the rules above. Read each file with `load_workspace` so the old schema checks apply; read `app-state.json` with `load_app_state`.

- [ ] **Step 4: Run the tests and the full check.** Expected: 4 passed; full suite clean, `106 passed`.

---

### Task 4: Switch the app to the project store

**Files:**
- Move: `src/workspace/session.rs` → `src/projects/session.rs`. Delete: `src/workspace/` (`mod.rs`, `model.rs`, `persistence.rs`).
- Modify: `src/main.rs`, `src/projects/{mod,model,persistence,legacy}.rs`, `src/config.rs`, `src/logging.rs`, `src/app/{mod,window,settings}.rs`, `src/browse/{mod,quick_open}.rs`, `src/review/view.rs`, `src/terminal/panel.rs`, `src/language/mod.rs`
- Test: the existing suite; the tests of the deleted module move with their code.

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces:
  - `crate::projects::session::Session` (was `WorkspaceSession`) with `pub store: ProjectStore` (was `workspace`), `config_dir`, `notices`, `runtime`, `login_shell`, `login_env`, and a private `save_blocked: bool`.
  - `Session::load(cx: &mut Context<Self>) -> Self` (was `load_or_create`).
  - Session methods (each marks dirty, emits events and notifies): `open_project(&mut self, ProjectId, cx)`, `close_project(&mut self, ProjectId, cx)`, `open_group(&mut self, GroupId, cx) -> Vec<ProjectId>`, `add_projects(&mut self, roots: Vec<PathBuf>, group: Option<GroupId>, cx)`, `remove_project(&mut self, ProjectId, cx)`, `new_group(&mut self, name: String, cx) -> Option<GroupId>`, `rename_group(&mut self, GroupId, String, cx)`, `delete_group(&mut self, GroupId, cx)`, `move_to_group(&mut self, ProjectId, Option<GroupId>, cx)`, `set_folded(&mut self, GroupId, bool, cx)`; kept: `select_project`, `selected_project`, `set_active_view`, `set_build_root_override`, `request_refresh`, `worktree`, `discover`, `mark_dirty`, `save_now`.
  - `SessionEvent`: `ProjectRemoved(ProjectId)` becomes `ProjectClosed(ProjectId)` (sent when an open project closes, also by `remove_project`); `WorkspaceRenamed` is deleted; the others stay.
  - `LanguageManager::project_closed(&mut self, ProjectId, cx)` (was `project_removed`).
  - `crate::app::WINDOW_CONTEXT = "RadWindow"` (was `WORKSPACE_CONTEXT = "RadWorkspace"`).

- [ ] **Step 1: Move the definitions.** Move `id_type!`, `ProjectId`, `LaunchConfigId`, `ViewKind`, `LaunchConfig`, `ReviewMode`, `ProjectUi`, `SavedDocument`, the default-width functions and `WorkspaceUi` (renamed `UiState`) from `src/workspace/model.rs` into `src/projects/model.rs`, replacing the re-exports. Move `config_dir`, `data_dir`, their `_from` helpers, `copy_legacy`, `LoadError`, `write_atomic` and their tests into `src/projects/persistence.rs`. `LoadError` texts: "file is not valid project data: {e}", "format version {found} is newer than this RAD supports ({supported})". Move `Workspace` (as `LegacyWorkspace`, with `projects: Vec<Project>` and `ui: UiState`), `WorkspaceId`, `AppState`, `load_app_state`, `load_workspace`, `list_workspaces`, `workspaces_dir`, `app_state_path` and their tests into `src/projects/legacy.rs` (read-only: `save_workspace` and `save_app_state` go away). `legacy.rs` uses `id_type!` through `pub(crate) use id_type;` in `model.rs`. Delete `src/workspace/` and `mod workspace;`, and remove the `allow(dead_code)` line from `src/projects/mod.rs`.

- [ ] **Step 2: Rename across the code.** `crate::workspace::` → `crate::projects::`; `WorkspaceSession` → `Session`; `.workspace.` → `.store.`; `WORKSPACE_CONTEXT` → `WINDOW_CONTEXT` and `"RadWorkspace"` → `"RadWindow"`.

- [ ] **Step 3: Give the views the open projects.** Wherever a loop means "the active projects", use `store.open_projects()`: `review/view.rs` `sync_worktrees`; `terminal/panel.rs` session list; `language/mod.rs` the file-owner lookup and `project_closed`; the session's `new`, `apply_fs_change`, `sync_watches` and `request_refresh`. `app/settings.rs` uses `store.project_mut`. Browse, Review and Language handle `ProjectClosed(id)` the way they handle `ProjectRemoved` today. Review's "All worktrees" button label becomes "All open projects".

- [ ] **Step 4: Session start and saving.** `Session::load`: run `copy_legacy(&data_dir(), &config_dir)`; then `load_projects`: `Ok` → use it; `Err(Missing)` → `migrate_workspaces` (its notes go to `notices`), else `ProjectStore::default()`, then save; any other `Err(e)` → an empty store, `save_blocked = true`, and the note "<tilde path>: <e>. RAD did not change it; changes in this run are not saved." `write_snapshot` writes only `projects.json` with `save_projects`. `mark_dirty` and `save_now` do nothing while `save_blocked`. Notices say "Saving the project list failed: <e>".

- [ ] **Step 5: Session operations.** Implement the methods listed above on top of the `ProjectStore` methods. Opening runs `discover` and `sync_watches`; closing removes the project's `runtime` entry and calls `sync_watches`. `add_projects` canonicalizes each root, adds it with the given group, opens it, and selects the last one. Events: `ProjectsChanged` for every list or group change, `SelectionChanged` when the selection changes, `ProjectClosed(id)` for each closed project.

- [ ] **Step 6: The window.**
  - Delete the actions `NewWorkspace`, `OpenWorkspace`, `RenameWorkspace` with their handlers, menu items, dialogs, `switch_workspace` and the title-bar workspace name. Add the actions `NewGroup` and `CloseProject` (used in Task 5).
  - `update_title`: "<selected project name> — RAD", or "RAD"; call it on `SelectionChanged`.
  - Texts: "Close the RAD window?", "Remove “<name>” from RAD?".
  - Until Task 5, `render_sidebar` lists `store.open_projects()` with today's rows.
  - `request_remove_project` calls `session.remove_project`.
  - `LanguageManager::project_closed` keeps today's "unused server" rule; only its project list changes to the open projects. Extract the rule as `fn server_in_use(build_root: &Path, roots: &[PathBuf], worktrees: &[PathBuf]) -> bool` in `src/language/mod.rs` and pin it with a characterization test (it passes before and after the extraction):

```rust
#[test]
fn a_server_stays_while_an_open_project_shares_its_worktree() {
    let roots = vec![PathBuf::from("/w/b")];
    let worktrees = vec![PathBuf::from("/w")];
    assert!(server_in_use(Path::new("/w/a"), &roots, &worktrees));
    assert!(!server_in_use(Path::new("/x/a"), &roots, &worktrees));
    assert!(server_in_use(Path::new("/w/b/sub"), &roots, &[]));
}
```

- [ ] **Step 7: Check that "workspace" is gone.** Run: `grep -rn -i workspace src | grep -v src/projects/legacy.rs` — Expected: only lines that name the old files in `persistence.rs`/`session.rs` (`copy_legacy`, `migrate_workspaces`) and no UI text.

- [ ] **Step 8: Full check.** Run: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` — Expected: clean, `103 passed; 0 failed; 4 ignored`. Deleted with the old code: `add_project_deduplicates_by_root_and_selects_first`, `remove_project_moves_selection_and_drops_ui_state`, `workspace_round_trips`, `newer_app_state_is_never_overwritten`. Rewritten: `failed_atomic_write_keeps_previous_content` (for `projects.json`), `app_state_defaults_when_missing_or_unsupported` (writes the file with `write_atomic`), and `sidebar_visible_defaults_to_true` and `review_mode_and_bases_default_and_round_trip` (parse `UiState` JSON in `projects/model.rs`). Added: `a_server_stays_while_an_open_project_shares_its_worktree`.

---

### Task 5: Projects bar: open section and full list

**Files:**
- Move: `src/app/window.rs` → `src/app/window/mod.rs`. Create: `src/app/window/projects_bar.rs` (a child module, so it can use `RadWindow`'s private fields).
- Modify: `src/app/mod.rs` (File menu), `src/app/window/mod.rs`

**Interfaces:**
- Consumes: Task 4 session methods and actions.
- Produces (on `RadWindow`, in `projects_bar.rs`): `fn render_sidebar(&self, cx) -> impl IntoElement` (moved here), `fn request_close_projects(&mut self, ids: Vec<ProjectId>, window, cx)`, `fn add_projects_to(&mut self, group: Option<GroupId>, cx)` (the folder picker; `add_project` calls it with `None`), `fn open_name_dialog(&mut self, title: &'static str, ok: &'static str, initial: String, on_ok: impl Fn(String, &mut RadWindow, &mut Context<RadWindow>) + 'static, window, cx)` (replaces today's `open_name_dialog` with its `create` flag).

- [ ] **Step 1: Header.** "PROJECTS" and a `+` button with `DropdownMenu::dropdown_menu`: "Add Project…" (`add_projects_to(None)`), "New Group…" (`NewGroup`). The `-` button goes away.
- [ ] **Step 2: Open section.** Rows for `store.open_projects()` with today's content (name, Git status, terminal count) and an `x` button (`IconName::Close`, xsmall, ghost) that calls `request_close_projects(vec![id])`. A click selects. The selected row keeps `projects_active`.
- [ ] **Step 3: Divider and full list.** A 1 px divider when both parts have rows. For each group in `sorted_groups()`: a row with the chevron (folded: `ChevronRight`, else `ChevronDown`), `IconName::Folder` and the name; a click calls `set_folded(id, !folded)`. When unfolded, its `projects_in(Some(id))` rows, indented one step. Then `projects_in(None)`. A project row shows the name and, when open, a small `●` (`muted_foreground`); a click opens the project when it is closed, then selects it, then calls `apply_view` with the current view. All rows are full width (`w_full`).
- [ ] **Step 4: Empty states.** With no projects at all, the bar keeps today's "No projects yet…" text and button. With no open project, Browse, Review and Terminal show "No open project. Open one in the Projects bar." in their usual empty-state style.
- [ ] **Step 5: Close with a question.** `request_close_projects`: count `terminal.running_for_project` over the ids; with 0, close now; else an alert "Close <name>?" (or "Close <n> projects?"), description "<n> terminal session(s) will be stopped.", buttons "Terminate and Close" / "Cancel". Closing: `browse.save_ui`, then `terminal.terminate_project(id)` and `session.close_project(id)` for each id, then `apply_view`.
- [ ] **Step 6: Actions and menu.** `NewGroup` opens the name dialog ("New Group", "Create", "New Group") → `session.new_group`. `CloseProject` closes the selected project through `request_close_projects`. File menu as in Global Constraints.
- [ ] **Step 7: Full check.** The same command as Task 4 Step 8 — Expected: clean, `103 passed`.

---

### Task 6: Right-click menus and drag and drop

**Files:**
- Modify: `src/app/window/projects_bar.rs`

**Interfaces:**
- Consumes: Task 5 helpers; Task 4 session methods.
- Produces: `struct DraggedProject { id: ProjectId, name: SharedString }` with `impl Render` (a small label pill), used as the drag value and its preview.

- [ ] **Step 1: Group menu** (`ContextMenuExt::context_menu` on the group row, items with `PopupMenuItem::new(..).on_click(..)`): "Open Group" (`session.open_group`, then `apply_view`), "Close Group" (`request_close_projects` with the group's open projects; disabled when none is open), separator, "Add Project…" (`add_projects_to(Some(group))`), "Rename Group…" (name dialog with the current name → `rename_group`), "Delete Group" (`delete_group`).
- [ ] **Step 2: Project menu** (rows in both sections): "Open" or "Close" (by `is_open`), "Move to Group" submenu (`PopupMenu::submenu`) with every group in sorted order (`checked` on the current one) and "No Group", separator, "Remove…" (`request_remove_project`).
- [ ] **Step 3: Drag and drop.** Full-list project rows: `.on_drag(DraggedProject { .. }, |d, _, _, cx| cx.new(|_| d.clone()))`. Group rows: `.drag_over::<DraggedProject>(|s, _, _, cx| s.bg(<projects_hover>))` and `.on_drop` → `move_to_group(id, Some(group))`, then `cx.stop_propagation()`. The full-list container: `.on_drop` → `move_to_group(id, None)`.
- [ ] **Step 4: Full check.** Same command — Expected: clean, `103 passed`.

---

### Task 7: Docs

**Files:**
- Modify: `README.md`, `docs/setup.md`, `docs/support-matrix.md`, `docs/manual-checks.md`, `docs/progress.md`

- [ ] **Step 1: README and setup.** README: "Settings and the project list are in `~/.config/rad/` (`config.json`, `projects.json`)"; the first line no longer calls RAD a workspace. `docs/setup.md`: describe `projects.json`, the move from `workspaces/` on first start, and that the old files stay. Run: `grep -rn -i workspace README.md docs/setup.md docs/support-matrix.md` — Expected: only the sentence about the move from old workspace files.
- [ ] **Step 2: Manual checks** (new section "Projects and groups (added 2026-11-27, not run yet)", #41–#48): screen order and ⌘1/⌘2/⌘3; first start with a test data folder that has two workspace files (one project in both) — groups, open projects, a build-root note, old files unchanged; open and close (selection moves, terminals ask first); group fold state after restart; `+` menu, New Group, Rename, Delete Group; right-click menus and Move to Group; drag a project onto a group and out of it; Open Group and Close Group; two open projects in one Git worktree, close one, the other keeps its language server (#46); an invalid `projects.json` (note, file unchanged after changes and quit); window title; Review "All open projects".
- [ ] **Step 3: Progress.** A section "Projects and groups (2026-11-27)" with the test table (Tasks 1–3 tests, RED→GREEN), the updated test count, and "Next: run the manual checks #27–#48". Support matrix: rows for the Projects bar groups and the move from workspaces (GUI unverified).
- [ ] **Step 4: Final check.** Same command as Task 4 Step 8 — Expected: clean, `103 passed`.
