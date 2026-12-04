# TypeScript and Rust Servers, Grouped Language Settings, More Colors — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Definition, References and ⌘-click in TypeScript, JavaScript and Rust files through TypeScript 7's own server and rust-analyzer; Language Settings grouped per language; syntax colors for 15 more languages.

**Architecture:** Two new `Backend` variants reuse the existing server manager (`src/language/mod.rs`): launch, roots and file events become per backend. The settings gain two `ServerCommand` entries. Colors are gpui-kit features plus file-name rules in `language_for_name`.

**Tech Stack:** Rust 2024, GPUI (gpui-kit 0.11), LSP over stdio, serde.

**Spec:** `docs/superpowers/specs/2026-12-04-language-servers-design.md`

## Global Constraints

- TypeScript server: command `tsc`, RAD adds `--lsp --stdio` before the `args` of config.json. Display name "TypeScript 7", slug `typescript`.
- Rust server: command `rust-analyzer`, no arguments of RAD's. Display name "rust-analyzer", slug `rust-analyzer`.
- rust-analyzer settings: `{"cargo": {"targetDir": "<state dir>/target"}, "checkOnSave": false}`.
- config.json entries: `"typescript": {"command": "tsc", "args": []}`, `"rust": {"command": "rust-analyzer", "args": []}`; `java_home` is written only when it has a value.
- No commit until the owner approves; then one commit for the whole feature. Docs follow the project's pattern (progress.md section, manual-checks row #134, setup.md).
- Simple Technical English in docs and user-facing text.

## Review Focus

1. rustup's `rust-analyzer` proxy without the component (this Mac): Language Settings says "Found", the server exits at once. The bar must say how to install it (`rustup component add rust-analyzer`). Pinned by `diagnose_exit` test in Task 3.
2. A `tsc` of TypeScript 6 or older on PATH: no `--lsp`, the server exits at once. The bar must say it needs TypeScript 7 (`npm install -g typescript`). Pinned by the same test.
3. A TypeScript or JavaScript file with no `package.json`, `tsconfig.json` or `jsconfig.json` (a script in a Java repo): it still gets a server, at the project folder. Pinned in Task 4.
4. A Cargo workspace with member crates: one rust-analyzer for the workspace, not one per crate. Pinned in Task 4.
5. Files that Claude changes on disk (not open in RAD): each server hears about its own kinds only. Pinned in Task 3; end to end in manual check #134.

---

### Task 1: Syntax colors for 15 more languages

**Files:**
- Modify: `Cargo.toml` (gpui-kit features)
- Modify: `src/browse/document.rs` (`language_for_name`, tests)

**Interfaces:**
- Produces: `language_for_name` returns `"typescript" "tsx" "javascript" "python" "go" "swift" "c" "cpp" "html" "css" "sql" "make" "diff" "astro"` for the new file names. Task 3 relies on `"typescript" "tsx" "javascript"`.

- [ ] **Step 1: Write the failing test** in `document.rs` tests

```rust
#[test]
fn more_languages_have_colors() {
    use gpui_kit::component::highlighter::Language;
    for (file, language) in [
        ("a.ts", "typescript"), ("a.mts", "typescript"), ("a.cts", "typescript"),
        ("a.tsx", "tsx"),
        ("a.js", "javascript"), ("a.mjs", "javascript"), ("a.cjs", "javascript"), ("a.jsx", "javascript"),
        ("a.py", "python"), ("a.pyi", "python"), ("a.go", "go"), ("a.swift", "swift"),
        ("a.c", "c"), ("a.h", "c"),
        ("a.cpp", "cpp"), ("a.cc", "cpp"), ("a.cxx", "cpp"), ("a.hpp", "cpp"), ("a.hh", "cpp"), ("a.hxx", "cpp"),
        ("a.html", "html"), ("a.htm", "html"), ("a.css", "css"), ("a.scss", "css"),
        ("a.sql", "sql"), ("Makefile", "make"), ("makefile", "make"), ("a.mk", "make"),
        ("a.diff", "diff"), ("a.patch", "diff"), ("a.astro", "astro"),
    ] {
        assert_eq!(language_for_name(file), language, "{file}");
        assert_eq!(Language::from_str(language).name(), language, "no colors for {language}");
    }
}
```

- [ ] **Step 2: Run it.** `cargo test --bin rad more_languages_have_colors` — Expected: FAIL (`left: "text"`).
- [ ] **Step 3: Implement.** Add to the gpui-kit features: `tree-sitter-typescript`, `tree-sitter-tsx`, `tree-sitter-javascript`, `tree-sitter-jsdoc`, `tree-sitter-python`, `tree-sitter-go`, `tree-sitter-swift`, `tree-sitter-c`, `tree-sitter-cpp`, `tree-sitter-html`, `tree-sitter-css`, `tree-sitter-sql`, `tree-sitter-make`, `tree-sitter-diff`, `tree-sitter-astro`. Add the extensions above to `language_for_name` (`makefile` is the whole lowercased name, which the extension rule already yields).
- [ ] **Step 4: Run it again.** Expected: PASS.

### Task 2: TypeScript and Rust entries in the settings

**Files:**
- Modify: `src/language/settings.rs`
- Test: `src/config.rs` tests

**Interfaces:**
- Produces: `LanguageSettings { java, kotlin, typescript, rust }`, all `ServerCommand`. Defaults: `jdtls`, `kotlin-lsp`, `tsc`, `rust-analyzer`.

- [ ] **Step 1: Write the failing test** in `config.rs` tests (same file setup as `missing_keys_inside_a_setting_are_added_and_wrong_values_stay`):

```rust
#[test]
fn a_language_without_an_entry_gets_its_default_server() {
    // file: {"language_servers": {"java": {"command": "my-jdtls"}}}
    let (config, _) = load(dir.path());
    let written = read_value(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(config.language_servers.kotlin.command, "kotlin-lsp");
    assert_eq!(config.language_servers.typescript.command, "tsc");
    assert_eq!(config.language_servers.rust.command, "rust-analyzer");
    assert_eq!(written["language_servers"]["typescript"], json!({"command": "tsc", "args": []}));
    assert_eq!(written["language_servers"]["rust"], json!({"command": "rust-analyzer", "args": []}));
    assert_eq!(written["language_servers"]["java"], json!({"command": "my-jdtls", "args": []}));
}
```

- [ ] **Step 2: Run it.** Expected: FAIL to compile (no `typescript` field).
- [ ] **Step 3: Implement.** `#[serde(default)]` on the `LanguageSettings` struct (so a missing entry takes `LanguageSettings::default()`'s value) and no field-level `#[serde(default)]`; `java_home` gets `#[serde(default, skip_serializing_if = "Option::is_none")]`; add the two fields and their defaults. In `missing_keys_inside_a_setting_are_added_and_wrong_values_stay`, the expected java entry becomes `{"command": "my-jdtls", "args": []}`.
- [ ] **Step 4: Run the config and settings tests.** `cargo test --bin rad config` — Expected: PASS. Fix other expectations of `"java_home": null` only where an entry has no JDK.

### Task 3: The TypeScript and Rust backends

**Files:**
- Modify: `src/language/mod.rs` (`Backend`, `language_id`, file events, the `workspace/configuration` call, tests)
- Modify: `src/language/launch.rs` (`command_for`, `launch_plan`, `rust_analyzer_settings`, `configuration_reply`, `diagnose_exit`, tests)
- Modify: `src/language/live_tests.rs` (the `configuration_reply` call)

**Interfaces:**
- Consumes: Task 1's language names; Task 2's `settings.typescript`, `settings.rust`.
- Produces: `Backend::TypeScript`, `Backend::Rust`, `Backend::ALL: [Backend; 4]`, `Backend::watches(self, path: &Path) -> bool`, `fn language_id(uri: &DocUri) -> &'static str` (replaces `Backend::language_id`), `pub fn rust_analyzer_settings(state_dir: &Path) -> Value`, `pub fn configuration_reply(backend: Backend, state_dir: &Path, params: &Value) -> Value`.

- [ ] **Step 1: Write the failing tests.** In `mod.rs` tests (paths as `DocUri::File(PathBuf::from("/p/<name>"))`):
  - `typescript_javascript_and_rust_files_have_a_server`: `a.ts a.tsx a.jsx a.mjs` → `Some(TypeScript)`, `main.rs` → `Some(Rust)`, `a.py README.md` → `None`.
  - `each_file_kind_opens_with_its_language_id`: `A.java`→`java`, `a.kt`→`kotlin`, `a.ts a.mts`→`typescript`, `a.tsx`→`typescriptreact`, `a.js a.cjs`→`javascript`, `a.jsx`→`javascriptreact`, `main.rs`→`rust`.
  - `each_server_hears_about_its_own_files`: Java watches `A.java`, `pom.xml`; TypeScript watches `a.tsx`, `package.json`, `tsconfig.json`, `jsconfig.json`, not `A.java`; Rust watches `main.rs`, `Cargo.toml`, `Cargo.lock`, not `a.ts`; Java does not watch `main.rs`.
  - `a_changed_typescript_or_rust_command_restarts_only_that_server`: keys Java, TypeScript, Rust; a new `rust.command` → `[Rust]`; a new `typescript.command` → `[TypeScript]`.

  In `launch.rs` tests (fake executables as in `jdt_launch_keeps_state_outside_the_project_and_checks_java`):
  - `typescript_starts_as_a_language_server_over_stdio`: `args: ["--extra"]` → `plan.args == ["--lsp", "--stdio", "--extra"]`, `plan.init_options == json!({})`, `plan.cwd` the root.
  - `rust_analyzer_builds_into_rads_cache_and_does_not_check_on_save`: `plan.args` empty; `plan.init_options == json!({"cargo": {"targetDir": state.join("target")}, "checkOnSave": false})`; `configuration_reply(Backend::Rust, &state, &json!({"items": [{"section": "rust-analyzer"}, {"section": "java"}]})) == json!([plan.init_options, null])`.
  - `an_early_exit_says_how_to_install_the_server`: `diagnose_exit(TypeScript, dir) == Some("it needs TypeScript 7 or newer: npm install -g typescript")`, `diagnose_exit(Rust, dir) == Some("if it is rustup's proxy, install it: rustup component add rust-analyzer")`.
  - Update `configuration_reply_answers_java_sections_for_jdt_only` to the new signature.
- [ ] **Step 2: Run them.** `cargo test --bin rad language::` — Expected: FAIL to compile (no variants).
- [ ] **Step 3: Implement.**
  - `Backend::for_uri`: `"typescript" | "tsx" | "javascript"` → TypeScript, `"rust"` → Rust. `name`/`slug` from Global Constraints.
  - `language_id(uri)`: `uri.language()`, except `"tsx"` → `typescriptreact` and a `.jsx` file → `javascriptreact`. Use it in `didOpen`.
  - `watches`: Java and Kotlin keep today's rule (`is_build_file` or `java kt kts`); TypeScript: `ts tsx mts cts js jsx mjs cjs`, `package.json`, `tsconfig.json`, `jsconfig.json`; Rust: `rs`, `Cargo.toml`, `Cargo.lock`. `watched_file_events` keeps a path when any backend in `Backend::ALL` watches it; `files_changed` also filters by `server.key.backend.watches(p)`.
  - `command_for` and `launch_plan` arms; the Rust arm's `init_options` is `rust_analyzer_settings(state_dir)`.
  - `configuration_reply`: the `rust-analyzer` section answers `rust_analyzer_settings(state_dir)` for `Backend::Rust`; the Java rule stays. The call in `mod.rs` passes the server process's `lock.dir` (an empty path when there is no process); `live_tests.rs` passes `state.path()`.
  - `diagnose_exit` arms with the two texts above.
- [ ] **Step 4: Run them again.** Expected: PASS; then `cargo test` — Expected: all pass.

### Task 4: Server roots for TypeScript and Rust

**Files:**
- Modify: `src/language/build_root.rs` (`BuildKind`, `node_root`, `cargo_root`, tests)
- Modify: `src/language/mod.rs` (`key_for`, about line 463)
- Modify: `src/language/live_tests.rs` (`LiveServer::start` takes the root per backend)

**Interfaces:**
- Produces: `BuildKind::Node` (label `"Node"`), `BuildKind::Cargo` (label `"Cargo"`), `pub fn node_root(start: &Path, limit: &Path) -> BuildRoot`, `pub fn cargo_root(start: &Path, limit: &Path) -> Option<BuildRoot>`.

- [ ] **Step 1: Write the failing tests** in `build_root.rs` (temp folders, `touch` helper):
  - `typescript_uses_the_outermost_package_folder_or_the_project`: `p/package.json`, `p/web/package.json`, `p/web/tsconfig.json`, `p/web/src/a.ts` → `node_root(p/web/src, p) == BuildRoot{root: p, kind: Node}`; a folder `q` with only `q/src/a.ts` → `BuildRoot{root: q, kind: Plain}`; `q/jsconfig.json` alone also counts (`kind: Node`).
  - `rust_uses_the_cargo_workspace_or_the_nearest_crate`: `p/Cargo.toml` = `"[workspace]\nmembers = [\"crates/*\"]\n"`, `p/crates/a/Cargo.toml` = `"[package]\nname = \"a\"\n"` → `cargo_root(p/crates/a/src, p) == Some(BuildRoot{root: p, kind: Cargo})`; `[workspace.dependencies]` alone also marks a workspace; a crate without a workspace above → its own folder; no `Cargo.toml` → `None`.
- [ ] **Step 2: Run them.** `cargo test --bin rad build_root` — Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Both walk `ancestors_within(start, limit)`. A workspace is a `Cargo.toml` with a line that trims to `[workspace]` or starts with `[workspace.`. In `key_for`: Java and Kotlin keep `build_root_for` with the override and its message; TypeScript uses `node_root(dir, &limit)`; Rust uses `cargo_root(dir, &limit)`, else the error "No Cargo.toml was found for this file, so Definition and References are unavailable." `LiveServer::start` picks the root the same way (with `limit` = the test folder).
- [ ] **Step 4: Run them again.** Expected: PASS; `cargo test` — all pass.

### Task 5: Language Settings grouped per language

**Files:**
- Modify: `src/app/settings.rs`

**Interfaces:**
- Consumes: Task 2's settings fields.

- [ ] **Step 1: Implement.** Fields `typescript_cmd`, `rust_cmd` (placeholders `tsc`, `rust-analyzer`) with their "Found" notes, recomputed like the others. `read` and `save` carry the two commands (`args` stay as in the file). Render four groups, each a heading (the language name, semibold) over its rows: Java — "JDT LS executable", "Java runtime for JDT LS"; Kotlin — "Kotlin LSP executable", "JAVA_HOME for the Kotlin LSP (optional)"; TypeScript — "TypeScript 7 executable (tsc)"; Rust — "rust-analyzer executable". Row labels drop to regular weight under the heading. The note at the bottom stays.
- [ ] **Step 2: Verify.** `cargo clippy --all-targets` clean; the dialog is checked by hand in manual check #134 (GPUI views have no unit tests in RAD).

### Task 6: Live tests, docs, build

**Files:**
- Modify: `src/language/live_tests.rs`
- Modify: `docs/setup.md`, `docs/progress.md`, `docs/manual-checks.md`

- [ ] **Step 1: Install the servers for the live tests** (the owner approved both): `rustup component add rust-analyzer`; `npm install --prefix /private/tmp/claude-501/s/730170463354/scratchpad/ts7 typescript@7`. Check `tsc --version` says 7.x and that `tsc --lsp --stdio` answers `initialize`. If the flags differ, change Global Constraints, Task 3 and the spec.
- [ ] **Step 2: Add two ignored live tests**, run with `RAD_TSC` and `RAD_RUST_ANALYZER` set (defaults `tsc`, `rust-analyzer`):
  - `live_rust_analyzer_definition`: a temp crate (`Cargo.toml` with `[package] name = "demo" version = "0.1.0" edition = "2021"`, `src/lib.rs` = `pub fn greet() -> u32 { 1 }\npub fn call() -> u32 { greet() }\n`). Definition on `greet` in line 1 gives `lib.rs` line 0. Poll every second for 120 s: the server answers empty while it indexes.
  - `live_typescript_definition`: a temp folder with `package.json` `{}`, `a.ts` = `export function greet() { return 1; }\n`, `b.ts` = `import { greet } from "./a";\ngreet();\n`. Definition on `greet` in `b.ts` line 1 gives `a.ts` line 0.
  Run: `RAD_TSC=… RAD_RUST_ANALYZER=… cargo test --bin rad live_rust_analyzer live_typescript -- --ignored --test-threads=1` — Expected: PASS.
- [ ] **Step 3: Docs.** setup.md: "TypeScript and JavaScript: TypeScript 7" (`npm install -g typescript`, needs 7.0 or newer) and "Rust: rust-analyzer" (`rustup component add rust-analyzer`) under the language servers; the config example; Language Settings per language; rust-analyzer builds into RAD's cache; the new colors. progress.md: a section with the cause of each choice and the tests. manual-checks.md: row #134 (the dialog groups; Definition, References and ⌘-click in RAD's own Rust code and in a TypeScript project; a file that Claude changes on disk is found by Definition; colors of a few new languages; the two install hints).
- [ ] **Step 4: Verify and build.** `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`, `just build` — Expected: clean, all pass, `dist/RAD.app` built.
