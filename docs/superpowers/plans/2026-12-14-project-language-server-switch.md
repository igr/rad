# Language Server Switch per Project Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Language Server switch per project, kept in `projects.json`, flipped from the project's right-click menu and from the Language menu; off stops the project's language servers and starts none.

**Architecture:** The switch is a field of `Project`, saved like `build_root_override`. `LanguageManager` refuses a server key for a project with the switch off, remembers that per document, and reports `LanguageStatus::Off`; `reconfigure_project` applies a flip in both directions. The menu bar is shared by all windows, so the front window puts its selected project's switch into a global that `menus` reads.

**Tech Stack:** Rust, GPUI, gpui-component 0.11.0 (`gpui_kit`), serde.

**Spec:** `docs/superpowers/specs/2026-12-14-project-language-server-switch-design.md`

## Global Constraints

- `projects.json`: `"language_server": false` in the project's entry, written only while off; an entry without it reads as on. No schema version change.
- Labels, exactly: "Language Server" in both menus, checked while on. In the Language menu it comes right after the separator under "Language Settings…", before "Restart Language Server".
- Bottom bar: "<server> off", for example "rust-analyzer off", in the muted color.
- The note, exactly: "The language server is off for this project. Language → Language Server turns it on." It is the bottom bar's tooltip and the note of Go to Definition and Find References.
- The Language menu item shows the front window's selected project; without one it has no check and does nothing.
- No GPUI view tests (Cargo.toml has no gpui test-support): pure functions get unit tests, GUI behavior goes to `docs/manual-checks.md`.
- The owner commits; ask first. One long imperative subject line, no body.

## Review Focus

- Off while a server is still starting or importing: the process stops, and no server of the project runs afterwards. GPUI only: manual check #254.
- Two windows: a flip in one window for a project that another window has selected; the check is right when the other window comes to the front. GPUI only: #255.
- A library file or a `jdt://` class opened from the project's server, then the switch off: no server starts again through the remembered owner (`target_owner`). GPUI only: #254.
- A file outside every project, a Git snapshot, a Markdown file: the bar is unchanged; "off" shows only for a file of a project with the switch off. Test: `the_bar_says_when_the_language_server_is_off` (Task 2) for the text; GPUI part: #254.
- Restart RAD with the switch off: it stays off, and `projects.json` of a project with the switch on is unchanged. Tests: Task 1; GPUI part: #254.

---

### Task 1: The switch in projects.json

**Files:**
- Modify: `src/projects/model.rs` (`Project`, `Project::new`; tests at the end of the tests module)
- Modify: `src/projects/shared.rs` (after `set_build_root_override`)
- Modify: `src/projects/session.rs` (after `set_build_root_override`)

**Interfaces:**
- Produces: `Project::language_server: bool`; `Projects::set_language_server(&mut self, id: ProjectId, on: bool, cx: &mut Context<Self>)`; `Session::set_language_server(&mut self, id: ProjectId, on: bool, cx: &mut Context<Self>)`

- [ ] **Step 1: Write the failing tests** (`src/projects/model.rs`)

```rust
#[test]
fn a_project_with_the_language_server_off_keeps_it() {
    let mut project = Project::new("gart", PathBuf::from("/p/gart"));
    project.language_server = false;
    let json = serde_json::to_string(&project).unwrap();
    assert!(json.contains("\"language_server\":false"), "{json}");
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
}

#[test]
fn a_project_with_the_language_server_on_is_saved_without_the_switch() {
    let project = Project::new("gart", PathBuf::from("/p/gart"));
    assert!(project.language_server);
    let json = serde_json::to_string(&project).unwrap();
    assert!(!json.contains("language_server"), "{json}");
    assert!(serde_json::from_str::<Project>(&json).unwrap().language_server);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked language_server_o`
Expected: compile error: no field `language_server` on `Project`.

- [ ] **Step 3: Add the field**

`#[serde(default = "default_true", skip_serializing_if = "is_true")] pub language_server: bool` after `build_root_override`, with the doc comment "Whether RAD starts language servers for the project's files." `Project::new` sets `true`. `fn is_true(on: &bool) -> bool` next to `default_true`.

- [ ] **Step 4: Add the setters**

`Projects::set_language_server`: as `set_build_root_override` (change the field, `mark_dirty`, `notify`). `Session::set_language_server`: delegates, as `Session::set_build_root_override` does.

- [ ] **Step 5: Run the tests**

Run: `cargo test --locked language_server_o`
Expected: 2 passed.

### Task 2: Off in the language manager and the bottom bar

**Files:**
- Modify: `src/language/mod.rs` (`LanguageStatus`, `DocInfo` and its three constructions, `attach_doc`, `build_key_for`, `status_for`)
- Modify: `src/browse/mod.rs` (`language_label`; test next to the existing `language_label` test)

**Interfaces:**
- Consumes: `Project::language_server` (Task 1)
- Produces: `pub const SERVER_OFF: &str` in `crate::language`; `LanguageStatus::Off`

- [ ] **Step 1: Write the failing test** (`src/browse/mod.rs`)

```rust
#[test]
fn the_bar_says_when_the_language_server_is_off() {
    assert_eq!(
        language_label(&LanguageStatus::Off, "rust-analyzer"),
        Some(("rust-analyzer off".to_string(), crate::language::SERVER_OFF.to_string()))
    );
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --locked the_bar_says_when_the_language_server_is_off`
Expected: compile error: no variant `Off`, no `SERVER_OFF`.

- [ ] **Step 3: Implement**

- `pub const SERVER_OFF: &str = "The language server is off for this project. Language → Language Server turns it on.";`
- `LanguageStatus::Off`; `language_label` maps it to `("off", SERVER_OFF)`. `render_language_status` keeps the muted color for it (its `_` arm).
- `build_key_for`: right after it finds the project, `Err(SERVER_OFF)` when `!project.language_server`. Every path that asks for a key (navigation included) then gets the note.
- `DocInfo` gets `off: bool`. `attach_doc` sets it from the key lookup: `off` when the error is `SERVER_OFF` (the const is the one source of the text). Other constructions set `false`.
- `status_for`: before the `env_pending` arm, a document with `off` and no running server returns `LanguageStatus::Off`.
- No new stop logic: `reconfigure_project` stops the project's servers, drops `target_owner` entries of stopped servers, and re-attaches the open documents, which now find no key.

- [ ] **Step 4: Run the tests**

Run: `cargo test --locked language_label` and `cargo test --locked the_bar_says_when_the_language_server_is_off`
Expected: all pass, the old `language_label` test included.

### Task 3: The two menu items

**Files:**
- Modify: `src/app/mod.rs` (action list; `LanguageServerMark`, `show_language_server`; `language_menu` taken out of `menus`; tests after `the_trim_option_is_checked_only_while_it_is_on`)
- Modify: `src/app/window/mod.rs` (handler next to `set_build_root`; the `SelectionChanged` subscription; `observe_window_activation`)
- Modify: `src/app/window/projects_bar.rs` (`project_menu`, after "Move to Group")

**Interfaces:**
- Consumes: `Session::set_language_server` (Task 1); `LanguageManager::reconfigure_project` (exists)
- Produces: action `ToggleLanguageServer`; `pub struct LanguageServerMark(pub Option<bool>)` (a `Global`); `pub fn show_language_server(on: Option<bool>, cx: &mut App)`; `fn language_menu(server: Option<bool>) -> Menu`; `RadWindow::set_language_server(&mut self, project: ProjectId, on: bool, window: &mut Window, cx: &mut Context<Self>)`

- [ ] **Step 1: Write the failing tests** (`src/app/mod.rs`)

```rust
#[test]
fn the_language_menu_has_the_switch_before_restart() {
    let items: Vec<String> = language_menu(Some(true)).items.iter().map(menu_text).collect();
    assert_eq!(
        items,
        [
            "Language Settings… (rad::OpenLanguageSettings)",
            "-",
            "✓ Language Server (rad::ToggleLanguageServer)",
            "Restart Language Server (rad::RestartLanguageServer)",
            "Reimport Project (rad::ReimportProject)",
            "Set Build Root… (rad::SetBuildRoot)",
            "Clear Build Root (rad::ClearBuildRoot)",
            "Show Language Server Log (rad::ShowLanguageLog)",
        ]
    );
}

#[test]
fn the_language_server_item_is_checked_only_while_the_server_is_on() {
    for server in [Some(false), None] {
        let items: Vec<String> = language_menu(server).items.iter().map(menu_text).collect();
        assert!(items.contains(&"Language Server (rad::ToggleLanguageServer)".to_string()));
        assert!(!items.iter().any(|t| t.starts_with("✓ ")), "{server:?}");
    }
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --locked language_menu` and `cargo test --locked the_language_server_item`
Expected: compile error: no `language_menu`, no `ToggleLanguageServer`.

- [ ] **Step 3: Menus** (`src/app/mod.rs`)

Add `ToggleLanguageServer` to the action list. `language_menu(server)` builds today's Language menu plus the item, checked when `server == Some(true)`; `menus` calls it with `cx.try_global::<LanguageServerMark>().and_then(|m| m.0)`. `show_language_server` sets the global and calls `set_menus` only when the value changed.

- [ ] **Step 4: Window and Projects bar**

- `RadWindow::set_language_server`: `session.set_language_server`, then the Browse view's `language.reconfigure_project(project)`, then `show_language_server(window, cx)`.
- A private `show_language_server(&self, window, cx)`: only while `window.is_window_active()`, it sends the selected project's switch (`None` without a selected project) to `crate::app::show_language_server`. Call it from the `SelectionChanged` handler and from `observe_window_activation` when the window is active.
- The `ToggleLanguageServer` handler, registered next to `set_build_root`: does nothing without a selected project, else calls `set_language_server` with the flipped value.
- `project_menu`: `PopupMenuItem::new("Language Server").checked(on)` after "Move to Group"; its click calls `set_language_server(id, !on, …)` through the window's weak handle. `on` comes from the store like `current` does (missing project: on).

- [ ] **Step 5: Run the tests**

Run: `cargo test --locked`
Expected: all pass (534 passed and 6 ignored before this plan, plus the 5 new tests).

### Task 4: Docs

**Files:**
- Modify: `docs/setup.md` (section 3, after the Rust passage; section 4 where `projects.json` is described)
- Modify: `docs/manual-checks.md` (#254, #255, "Not run")
- Modify: `docs/progress.md` (a section before "## Next"; the Next list names #254 and #255)

- [ ] **Step 1: setup.md**: what the switch does, its two menu items, that it stays on this Mac in `projects.json` as `"language_server": false`, and the bottom bar's "off".
- [ ] **Step 2: manual-checks.md**:
  - #254: with a sandbox Rust project and rust-analyzer running, right-click the project → Language Server: the server process stops (`pgrep -fl rust-analyzer`), the bar shows "rust-analyzer off" with the note as its tooltip, Go to Definition shows the note; also while the server still starts; a library file opened by Go to Definition starts nothing. Turn it on: the server starts and the bar reaches "ready". Quit and start RAD: the switch is as it was, and `projects.json` has `"language_server": false` only for that project.
  - #255: two windows with different projects selected: Language → Language Server's check follows the selected project and the front window; a flip from the right-click menu of a project selected in the other window shows when that window comes to the front; the command palette lists the item with its check; without a selected project the item has no check and does nothing.
- [ ] **Step 3: progress.md**: a short section, as for the earlier features.
- [ ] **Step 4**: `cargo test --locked` passes; final review of the whole change; then ask the owner to commit.
