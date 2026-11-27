# Rename VCR to RAD Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app, its bundle, its files and folders, and the repo folder are named RAD instead of VCR.

**Architecture:** A rename with no new features. One pure helper, `data_dir_from`, mirrors `config_dir_from` so that the default data folder is testable. The owner's data folder and the repo folder are renamed by hand after the merge.

**Tech Stack:** Rust (GPUI Kit), shell, Swift and Python build scripts, `just`.

**Spec:** `docs/superpowers/specs/2026-11-27-rename-to-rad-design.md`

## Global Constraints

- Name: "RAD", with no long form.
- Bundle identifier and GPUI `app_id`: `dev.oblac.rad`.
- Cargo package and binary: `rad`. Bundle `dist/RAD.app`, `CFBundleExecutable` `rad`.
- Folders: `~/.config/rad` and `~/Library/Application Support/RAD`. Environment variables: `RAD_CONFIG_DIR`, `RAD_DATA_DIR`, `RAD_KOTLIN_LSP`. Files: `rad.log`, `.rad-lock`. Temporary names start with `rad-`.
- No fallback to the old environment variables or folders.
- Dated records keep the old name: `VCR_DEVELOPMENT_PLAN.md`, the specs and plans in `docs/superpowers/`, the dated sections of `docs/progress.md`, the dated results in `docs/manual-checks.md`, `docs/lsp-track-b.md`, `docs/screenshots/`.
- No commit per task: one commit at the end, after the owner approves. No GUI runs while the owner is present. Do not read or change the owner's real config or data, except the approved folder rename after the merge.

## Review Focus

1. A name the code reads at run time is missed (`RAD_CONFIG_DIR`, `RAD_DATA_DIR`, `RAD_KOTLIN_LSP`). A stale name makes a test run use the owner's real `~/.config/rad`. Pinned by the grep in Task 1 Step 6 and Task 2 Step 6.
2. A doc or script comment tells a person to set an old variable or open an old path (setup, manual checks, fixture scripts). A GUI check would then run against the owner's real data. Pinned by the greps in Task 2 Step 6 and Task 3 Step 5.
3. `CFBundleExecutable` must name the file in `Contents/MacOS`, or the app does not start from Finder. Pinned by Task 2 Step 5.
4. After the folder rename, the first start copies the workspaces and the app state from `~/Library/Application Support/RAD` into `~/.config/rad` and converts `language-settings.json`. `legacy_files_are_copied_once` and `legacy_language_settings_become_config` pin the copy; `main.rs` and `session.rs` must still pass `data_dir()` as the old folder.
5. The binding context string `"RadBrowse > Input"` must match `BROWSE_CONTEXT`. Pinned by `project_search_works_while_the_editor_has_focus`.

---

### Task 1: Rename in the Rust code

**Files:**
- Modify: `Cargo.toml` (`Cargo.lock` follows on build), `src/main.rs`, `src/logging.rs`, `src/app/{mod,window,settings,assets}.rs`, `src/config.rs`, `src/language/{launch,live_tests,mod,process,settings}.rs`, `src/platform/mod.rs`, `src/review/{branch,git,view}.rs`, `src/terminal/{launch,panel}.rs`, `src/workspace/{model,persistence,session}.rs`
- Test: `src/workspace/persistence.rs`, `src/logging.rs`, `src/language/process.rs`

**Interfaces:**
- Produces: binary `target/release/rad` (Task 2 packages it). New private `fn data_dir_from(data: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf` in `persistence.rs`; `pub fn data_dir() -> PathBuf` keeps its signature.

- [ ] **Step 1: Change two assertions and add the log filter test**

In `config_dir_prefers_overrides` expect `PathBuf::from("/h/.config/rad")`. In `lock_is_released_on_drop_and_waits_briefly` expect `".rad-lock"`. In `src/logging.rs` add:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    fn debug(target: &str) -> log::Metadata<'_> {
        log::Metadata::builder().level(log::Level::Debug).target(target).build()
    }

    #[test]
    fn only_rads_own_debug_logs_pass() {
        let logger = Logger { file: None };
        assert!(logger.enabled(&debug("rad")));
        assert!(logger.enabled(&debug("rad::language")));
        assert!(!logger.enabled(&debug("radix")));
        assert!(!logger.enabled(&debug("gpui::window")));
    }
}
```

- [ ] **Step 2: Run them**

Run: `cargo test -- config_dir_prefers_overrides lock_is_released_on_drop only_rads_own_debug_logs_pass`
Expected: 3 FAIL (`.config/vcr`, `.vcr-lock`, `rad` not enabled).

- [ ] **Step 3: Add the data folder test**

```rust
#[test]
fn data_dir_prefers_the_override() {
    let p = |s: &str| Some(PathBuf::from(s));
    assert_eq!(data_dir_from(p("/d"), p("/h")), PathBuf::from("/d"));
    assert_eq!(
        data_dir_from(None, p("/h")),
        PathBuf::from("/h/Library/Application Support/RAD")
    );
}
```

Run: `cargo test -- data_dir_prefers_the_override`
Expected: compile error, `cannot find function data_dir_from`.

- [ ] **Step 4: Rename**

| Where | Old | New |
| --- | --- | --- |
| `Cargo.toml` | package and bin `vcr`; description `VCR (Vibe Control Review): …` | `rad`; `RAD: browse code, run an AI CLI, and review its changes` |
| `src/app/mod.rs` | `actions!(vcr, …)`, `VcrWindow`, `VcrWorkspace`, `VcrBrowse`, `"VcrBrowse > Input"`, menus `VCR`, `About VCR`, `Quit VCR`, `app_id` `dev.vcr.VibeControlRoom` | `rad`, `RadWindow`, `RadWorkspace`, `RadBrowse`, `"RadBrowse > Input"`, `RAD`, `About RAD`, `Quit RAD`, `dev.oblac.rad` |
| `src/app/window.rs` | `VcrWindow`; title `{name} — VCR`; `Quit VCR?`; `h_resizable("vcr-main")`; About `VCR (Vibe Control Review) {} — native GPUI workspace…` | `RadWindow`; `{name} — RAD`; `Quit RAD?`; `"rad-main"`; `RAD {} — native GPUI workspace…` |
| `src/main.rs` | `VCR (Vibe Control Review) {} starting` | `RAD {} starting` |
| `src/logging.rs` | filter `starts_with("vcr")`; `vcr.log` | target is `rad` or starts with `rad::`; `rad.log` |
| `src/workspace/persistence.rs` | `VCR_CONFIG_DIR`, `VCR_DATA_DIR`, `.config/vcr`, `Library/Application Support/VCR` | `RAD_CONFIG_DIR`, `RAD_DATA_DIR`, `.config/rad`, `Library/Application Support/RAD`; `data_dir()` returns `data_dir_from(env RAD_DATA_DIR, env HOME)`, `/tmp` when `HOME` is unset |
| `src/language/process.rs` | `.vcr-lock`; `…other VCR instances` | `.rad-lock`; `…other RAD instances` |
| `src/language/launch.rs` | `clientInfo` name `VCR` | `RAD` |
| `src/language/live_tests.rs` | `--bin vcr`, `VCR_KOTLIN_LSP` | `--bin rad`, `RAD_KOTLIN_LSP` |
| `src/review/git.rs`, `src/terminal/panel.rs` | `vcr-index-…`, `vcr-{pid}` | `rad-index-…`, `rad-{pid}` |
| `src/review/branch.rs`, `src/terminal/launch.rs` (tests) | `VCR Test`, `VCR_TEST` | `RAD Test`, `RAD_TEST` |
| Every other text and comment in `src/` | VCR | RAD |

- [ ] **Step 5: Run the suite**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no warnings; `89 passed; 0 failed; 4 ignored`.

- [ ] **Step 6: Check that no old name is left**

Run: `git grep -n -i vcr -- src Cargo.toml`
Expected: no output.

### Task 2: Bundle, icon, scripts and fixtures

**Files:**
- Modify: `scripts/package-app.sh`, `justfile`, `scripts/make-icon.swift`, `assets/AppIcon.icns`, `scripts/notices.py`, `THIRD_PARTY_NOTICES.md`, `scripts/lsp_probe.py`, `tests/fixtures/make-git-fixture.sh`, `tests/fixtures/make-test-workspace.sh`, `tests/fixtures/java-maven/{pom.xml,app/pom.xml,core/pom.xml,util lib/pom.xml}`

**Interfaces:**
- Consumes: `target/release/rad` from Task 1.

- [ ] **Step 1: Bundle and justfile**

`package-app.sh`: `dist/RAD.app`; copy `target/release/rad` to `Contents/MacOS/rad`; `CFBundleName` and `CFBundleDisplayName` `RAD`; `CFBundleIdentifier` `dev.oblac.rad`; `CFBundleExecutable` `rad`. `justfile`: header ``# RAD on this Mac. `just` lists the recipes.``, `app := "dist/RAD.app"`, `pgrep -qf "{{app}}/Contents/MacOS/rad"`, message `RAD is already running. Quit it (Cmd-Q) to load the new build.`

- [ ] **Step 2: Icon**

`make-icon.swift` draws `RAD`. Run: `swift scripts/make-icon.swift <workspace>/AppIcon.iconset && iconutil -c icns <workspace>/AppIcon.iconset -o assets/AppIcon.icns`
Expected: no error. Look at the largest PNG in the iconset: it shows "RAD" in the same style as before.

- [ ] **Step 3: Notices**

`notices.py` says RAD (and "the rad binary"). Run: `python3 scripts/notices.py && git diff --stat THIRD_PARTY_NOTICES.md`
Expected: only the lines with the name change.

- [ ] **Step 4: Probe and fixtures**

`lsp_probe.py` client name `rad-lsp-probe`. `make-git-fixture.sh`: `RAD Fixture`. `make-test-workspace.sh` comments: `RAD_DATA_DIR=<empty-dir>/data ./target/release/rad`. Maven fixtures: `groupId` `com.example.rad`.

- [ ] **Step 5: Build and check the bundle**

Run: `just build && plutil -p dist/RAD.app/Contents/Info.plist && ls dist/RAD.app/Contents/MacOS && codesign --verify --strict dist/RAD.app && echo signed`
Expected: path `…/dist/RAD.app`; `CFBundleIdentifier => "dev.oblac.rad"`, `CFBundleExecutable => "rad"`, both names `RAD`; `rad`; `signed`. Then remove the old build output `dist/VCR.app`.

- [ ] **Step 6: Suite and grep**

Run: `cargo test && git grep -n -i vcr -- scripts tests justfile`
Expected: `89 passed; 0 failed; 4 ignored`; no grep output.

### Task 3: Docs

**Files:**
- Modify: `README.md`, `docs/setup.md`, `docs/manual-checks.md`, `docs/support-matrix.md`, `docs/compatibility.md`, `docs/progress.md`

- [ ] **Step 1: README**

Title `# RAD`, then the line `Called VCR (Vibe Control Review) until 2026-11-27.` Paths and commands use the new names.

- [ ] **Step 2: Setup, support matrix, compatibility**

Every VCR becomes RAD: folders, variables, `rad.log`, `dist/RAD.app`, `--bin rad`.

- [ ] **Step 3: Manual checks**

The intro, the setup block (`RAD_DATA_DIR`, `dist/RAD.app`) and checks #27–#37 say RAD. The "Results (run of 2026-11-26)" driver line and rows #1–#26 stay.

- [ ] **Step 4: Progress**

The current-state parts (milestone M7 evidence, "Rule for GUI testing", "Decisions", "Commands run (latest results)" with this run's results) say RAD. Dated sections stay. Add `## Rename to RAD (2026-11-27)` with the test table (RED→GREEN) and the after-merge steps. "Next": run the manual checks #27–#37.

- [ ] **Step 5: Check**

Run: `git grep -n -i vcr -- README.md docs/setup.md docs/support-matrix.md docs/compatibility.md docs/manual-checks.md docs/progress.md`
Expected: README line 3 only, plus lines in dated parts of `manual-checks.md` and `progress.md` and the `VCR_DEVELOPMENT_PLAN.md` reference.

## After the merge

The owner approves the commit first. These are not tasks (no tests). Run them in this order. Each runs only if its checks pass; otherwise stop and ask the owner.

1. Owner's data. Checks: `pgrep -f 'Contents/MacOS/(vcr|rad)'` finds nothing (a running app would write into a recreated old folder); `~/.config/rad` and `~/Library/Application Support/RAD` do not exist; `~/.config/vcr` does not exist (if it does, a b64080a build ran and that folder holds the newest data). Then run `mv "$HOME/Library/Application Support/VCR" "$HOME/Library/Application Support/RAD"`.
2. Saved paths into the repo: count `/prj/igr/vcr/` in `language-settings.json`, `app-state.json` and `workspaces/*.json` of the renamed folder (counts only, no content). If a count is above 0, tell the owner what to pick again after the move (for example the Kotlin LSP command, or a project inside the repo).
3. Memory: write the project memory (new name, bundle id, folders) to `~/.claude/projects/-Users-igorspasic-prj-igr-rad/memory/` as `rad-project-context.md`, with the GUI rule file and an index; fix the `[[…]]` links.
4. Repo folder. Checks: `pgrep -f 'Contents/MacOS/(vcr|rad)'` finds nothing; `~/prj/igr/rad` does not exist. Then run `mv ~/prj/igr/vcr ~/prj/igr/rad` as the last command of the session. The owner then starts Claude Code in `~/prj/igr/rad`. The first `just build` there can take some minutes.
