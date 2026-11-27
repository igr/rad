# Config Folder, Theme and Projects Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Config and workspaces in `~/.config/vcr/` (one `config.json` with language servers and theme colors), a Projects bar toggle, a visible active project, striped file tree rows, and the name VCR (Vibe Control Review).

**Architecture:** `persistence` gets `config_dir()` and a one-time copy from the old folder. A new `src/config.rs` owns `config.json` (load with defaults, never overwrite unreadable files, read-modify-write updates, color parsing). A GPUI global holds the parsed palettes; the window applies the appearance and reloads the file on activation.

**Tech Stack:** Rust, GPUI + GPUI Kit, serde_json.

**Spec:** `docs/superpowers/specs/2026-11-26-config-theme-projects-bar-design.md`

## Global Constraints

- Config folder: `$VCR_CONFIG_DIR`, else `$VCR_DATA_DIR` (old single-folder behaviour), else `$HOME/.config/vcr`. Data folder (logs, cache) unchanged: `$VCR_DATA_DIR`, else `~/Library/Application Support/VCR`.
- Never overwrite a file VCR cannot read; never delete the old files.
- No new dependencies. No commit per task; one commit after the owner approves. No GUI automation while the owner is at the Mac.
- Keep code simple; no unnecessary comments (CLAUDE.md).
- Copy: "About VCR", "Quit VCR", "Quit VCR?", "Toggle Projects", About text "VCR (Vibe Control Review) <version> — …".

## Review Focus

1. First start with a workspace in the old folder: it opens unchanged; old files stay. Test: Task 1 `legacy_files_are_copied_once`.
2. A typo in `config.json` (bad JSON, bad color): VCR runs with defaults, shows a note, the file stays byte-identical. Tests: Task 2.
3. A run with `VCR_DATA_DIR` must not read or write `~/.config/vcr`. Test: Task 1 `config_dir_prefers_overrides`.
4. Saving language settings keeps hand-edited theme values. Test: Task 2 `saving_language_servers_keeps_the_theme`.
5. Hidden Projects bar survives a restart; showing it again keeps its width. Test: Task 4 serde default; owner check.

---

### Task 1: Config folder and one-time copy

**Files:** `src/workspace/persistence.rs`, `src/workspace/session.rs`, `src/app/window.rs` (workspace list), `src/language/mod.rs` (logs and cache from `persistence::data_dir()`).

**Produces:** `pub fn config_dir() -> PathBuf`; `fn config_dir_from(config: Option<PathBuf>, data: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf`; `pub fn copy_legacy(old: &Path, new: &Path) -> Vec<String>` (notes for failures); `WorkspaceSession.config_dir` replaces `data_dir`.

- [ ] **Step 1: Failing tests** in `persistence.rs`: `config_dir_prefers_overrides` (config → it; only data → data; neither → `<home>/.config/vcr`); `legacy_files_are_copied_once` (old has `workspaces/a.json`, `app-state.json`; after the copy the new folder has both with the same bytes and the old files still exist; a second copy after editing the new `a.json` leaves the edit; `old == new` copies nothing).
- [ ] **Step 2:** `cargo test config_dir_prefers legacy_files` → FAIL.
- [ ] **Step 3: Implement.** The copy runs only when `new` has no `workspaces` folder (workspaces) or no `app-state.json` (state), and never when `old == new`. `load_or_create` copies from `persistence::data_dir()` to `config_dir()` first and shows the notes.
- [ ] **Step 4:** tests PASS; `cargo test` all pass.

### Task 2: `config.json`

**Files:** create `src/config.rs` (`mod config;` in `main.rs`); `src/language/settings.rs`, `src/language/mod.rs`, `src/app/settings.rs`.

**Produces:**
- `pub struct AppConfig { pub schema_version: u32, pub language_servers: LanguageSettings, pub theme: ThemeConfig }` (all `#[serde(default)]`; `LanguageSettings` loses its own `schema_version`).
- `pub struct ThemeConfig { pub appearance: Appearance, pub light: Palette, pub dark: Palette }`; `pub enum Appearance { System, Light, Dark }` (snake_case); `pub struct Palette { pub projects_background: Option<String>, pub projects_active: Option<String>, pub file_list_stripe: Option<String> }` with the spec's defaults (light and dark differ).
- `pub fn config_path(dir: &Path) -> PathBuf` (`config.json`); `pub fn load(dir: &Path, legacy: &Path) -> (AppConfig, Option<String>)`; `pub fn update(dir: &Path, f: impl FnOnce(&mut AppConfig)) -> io::Result<()>`; `pub fn parse_color(s: &str) -> Result<Hsla, String>`.
- `LanguageSettings::load(dir)` / `save(dir)` go through `config::load` / `config::update`.

`load`: file present and valid → it; invalid JSON or `schema_version > 1` → defaults + note, file untouched; missing → `language_servers` from `language-settings.json` in `dir` or `legacy` when present, else defaults; then write `config.json`.

- [ ] **Step 1: Failing tests** in `config.rs`: `missing_config_is_written_with_defaults`; `legacy_language_settings_become_config`; `invalid_config_is_never_overwritten` (bad JSON: `load` → defaults + note, `update` → Err, bytes unchanged); `saving_language_servers_keeps_the_theme` (hand-edited `projects_active` survives `update`); `colors_parse_six_and_eight_digit_hex` (`#dbeafe`, `#0000000a`, upper case; reject `dbeafe`, `#abc`, `#gggggg`).
- [ ] **Step 2:** `cargo test config::` → FAIL.
- [ ] **Step 3: Implement**; move the language-settings tests that read or write files to the new API.
- [ ] **Step 4:** `cargo test` all pass.

### Task 3: Theme applied

**Files:** `src/config.rs` (palette resolution), `src/app/mod.rs` / `src/app/window.rs` (global, appearance, reload on activation, sidebar colors), `src/browse/mod.rs` (`render_tree` stripes), `src/main.rs`.

**Produces:** `pub struct Colors { pub projects_background: Hsla, pub projects_active: Hsla, pub file_list_stripe: Option<Hsla> }`; `pub fn resolve(p: &Palette, dark: bool) -> (Colors, Vec<String>)` (bad color → that key's default + note); a global `UiTheme { appearance: Appearance, light: Colors, dark: Colors }` with `fn colors(cx: &App) -> &Colors` by `cx.theme().is_dark()`.

- [ ] **Step 1: Failing test** `bad_colors_fall_back_per_key`: one bad key → its default and one note; `null` stripe → `None`; valid keys kept.
- [ ] **Step 2:** FAIL. **Step 3: Implement**: load at start (before the first window), apply `appearance` (system → `sync_system_appearance`, else `Theme::change`), keep following system changes only for `system`; reload on window activation, notify on notes; sidebar `bg(projects_background)`, active row `bg(projects_active)`; file tree odd rows `bg(stripe)` under selection and hover.
- [ ] **Step 4:** `cargo test` pass; clippy clean.

### Task 4: Projects bar toggle

**Files:** `src/workspace/model.rs` (`WorkspaceUi.sidebar_visible: bool`, serde default `true`), `src/app/mod.rs` (`ToggleProjects`, `ctrl-cmd-s` in `WORKSPACE_CONTEXT`, View menu "Toggle Projects"), `src/app/window.rs` (title-bar button first, icons `PanelLeftClose` / `PanelLeftOpen`, tooltip with ⌃⌘S; layout without the sidebar panel when hidden).

- [ ] **Step 1: Failing test** `sidebar_visible_defaults_to_true` (old JSON without the field → `true`; round trip of `false`).
- [ ] **Step 2:** FAIL. **Step 3: Implement.** **Step 4:** `cargo test`, clippy, `cargo build --release`.

### Task 5: Name, packaging, docs

**Files:** `src/main.rs`, `src/app/mod.rs`, `src/app/window.rs`, `src/language/launch.rs` (`clientInfo` "VCR"), `scripts/package-app.sh`, `scripts/notices.py` (if it names the app), `justfile`, `tests/fixtures/make-test-workspace.sh` (writes `config.json`), `README.md`, `docs/setup.md` (data locations, config format), `docs/manual-checks.md` (#32–#37, not run), `docs/progress.md`, `docs/support-matrix.md`.

- [ ] **Step 1:** Rename and document.
- [ ] **Step 2: Verify.** `grep -rn "Vibe Control Room" src scripts justfile README.md docs/setup.md docs/manual-checks.md docs/support-matrix.md` → nothing; `just build` → `dist/VCR.app`, `plutil -p` shows `CFBundleName => "VCR"`; `F=$(mktemp -d) && tests/fixtures/make-test-workspace.sh "$F" && test -f "$F/data/config.json"`; `cargo fmt --check`, clippy, `cargo test` clean.
