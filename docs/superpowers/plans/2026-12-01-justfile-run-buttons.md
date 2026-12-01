# Justfile run buttons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Browse, a ▶ before each recipe of a justfile; a click runs the recipe in a new Terminal session.

**Architecture:** `browse/justfile.rs` (new) holds pure functions: which files are justfiles, where their recipes are, and the command that runs one. `browse/mod.rs` keeps each justfile tab's recipes, draws a 14 px strip at the editor's left edge with one ▶ per visible recipe line, and dispatches the action `RunInTerminal`. `app/window/mod.rs` shows the Terminal view and starts the session.

**Tech Stack:** Rust 2024, GPUI (gpui-fast 0.1.19), gpui-kit 0.11.

**Spec:** `docs/superpowers/specs/2026-12-01-justfile-run-buttons-design.md`

## Global Constraints

- No new dependency.
- A justfile: the file name, lowercased, is `justfile` or `.justfile`.
- Command: `just --justfile <path> <recipe>`; `<path>` is relative to the project folder when the file is inside it, quoted with `terminal::launch::shell_quote`. No command (so no ▶) when that path contains `'` or `\`.
- Session name `just <recipe>`, no icon (the Terminal view's default icon).
- Strip: 14 px, only for justfile tabs. Button tooltip: `Run just <recipe>`.
- The owner commits: no commits during the tasks; ask at the end.

## Review Focus

- A recipe line scrolled half out of view at the top or bottom: its ▶ is clipped by the strip, not drawn over the tab bar.
- Scrolling, then stopping: the ▶ end on their lines (at most one frame late), not one scroll step behind.
- A justfile that changes on disk while open (a recipe added at the top): the ▶ move to the new lines.
- Switching between a justfile tab and another tab, or to another project: no ▶ from the other tab remains.
- A window resize that changes the editor's height: the ▶ stay on their lines.

The panel is UI and has no unit tests here; these go into manual check #94 (Task 2).

---

### Task 1: Recipe scanner and run command

**Files:**
- Create: `src/browse/justfile.rs` (with its tests)
- Modify: `src/browse/mod.rs:1-7` (add `pub mod justfile;`)

**Interfaces:**
- Produces:
  - `pub fn is_justfile(path: &Path) -> bool`
  - `#[derive(Clone, Debug, PartialEq)] pub struct Recipe { pub name: String, pub line: usize, pub range: Range<usize> }`: `line` from 0; `range` is the name's byte range in the text, without `@`.
  - `pub fn recipes(text: &str) -> Vec<Recipe>`
  - `pub fn run_command(root: &Path, justfile: &Path, recipe: &str) -> Option<crate::config::ShellCommand>`

- [ ] **Step 1: Write the tests** in `src/browse/justfile.rs` (`#[cfg(test)] mod tests`, `use super::*;`):

```rust
#[test]
fn justfiles_are_named_justfile_in_any_case_or_dot_justfile() {
    for name in ["justfile", "Justfile", "JUSTFILE", ".justfile", "/p/sub/justfile"] {
        assert!(is_justfile(Path::new(name)), "{name}");
    }
    for name in ["justfile.bak", "build.just", "my-justfile", "/p/justfile/x"] {
        assert!(!is_justfile(Path::new(name)), "{name}");
    }
}

/// The recipes as "name@line".
fn found(text: &str) -> Vec<String> {
    recipes(text).iter().map(|r| format!("{}@{}", r.name, r.line)).collect()
}

#[test]
fn recipe_lines_with_parameters_dependencies_and_marks() {
    let text = "\
#!/usr/bin/env just --justfile
# Build it
build target=\"debug\": clean
    cargo build {{target}}

@quiet:
    echo hi

[private]
_helper $arg *rest: (build \"x:y\") && after
    echo {{arg}}

release v=(env(\"V\") + \":x\") tag='a:b' t=`date +%H:%M`:
    echo {{v}}
dash-name:
";
    assert_eq!(found(text), ["build@2", "quiet@5", "_helper@9", "release@12", "dash-name@14"]);
    for r in recipes(text) {
        assert_eq!(&text[r.range.clone()], r.name);
    }
}

#[test]
fn assignments_settings_and_other_lines_are_not_recipes() {
    let text = "\
x := \"a\"
y:=\"b:c\"
export Z := \"c\"
alias b := build
set dotenv-load
set shell := [\"zsh\", \"-c\"]
import 'other.just'
mod tools
unexport W
# note: not a recipe
[group('x')]
os := if os() == \"macos\" {
  \"mac\"
} else {
  \"other\"
}
";
    assert_eq!(recipes(text), []);
}

#[test]
fn bodies_and_multi_line_strings_are_skipped() {
    let text = "doc := '''\nnot: a recipe\n'''\ncmd := ```\n  also: not\n```\nbuild:\n    echo \"x: y\"\n\ttabbed: no\n\nafter: build\r\n";
    assert_eq!(found(text), ["build@6", "after@10"]);
}

#[test]
fn the_command_names_the_justfile_from_the_project_folder() {
    let root = Path::new("/p");
    let c = run_command(root, Path::new("/p/justfile"), "build").unwrap();
    assert_eq!(c.command, "just --justfile justfile build");
    assert_eq!(c.name, "just build");
    assert_eq!(c.icon, None);
    let c = run_command(root, Path::new("/p/sub dir/justfile"), "test").unwrap();
    assert_eq!(c.command, "just --justfile 'sub dir/justfile' test");
    let c = run_command(root, Path::new("/other/justfile"), "x").unwrap();
    assert_eq!(c.command, "just --justfile /other/justfile x");
    assert_eq!(run_command(root, Path::new("/p/it's/justfile"), "x"), None);
    assert_eq!(run_command(root, Path::new("/p/a\\b/justfile"), "x"), None);
}
```

- [ ] **Step 2: Add stubs so the tests compile** (`is_justfile` → `false`, `recipes` → `Vec::new()`, `run_command` → `None`) and the `pub mod justfile;` line. Run: `cargo test --locked browse::justfile`. Expected: 5 tests FAIL on their assertions.

- [ ] **Step 3: Implement.** `is_justfile`: the lowercased file name. `recipes`: walk the lines with their byte offsets (`split_inclusive('\n')`, trailing `\r` ignored). While a multi-line string is open, skip lines until one holds its delimiter. Otherwise skip empty and indented lines; a top-level line with an odd count of `'''`, `"""` or ```` ``` ```` opens that string. A recipe line: optional `@`, a name (`[A-Za-z_][A-Za-z0-9_-]*`), then the first `:` outside quotes (`'`, `"`, `` ` ``) and outside `()` and `[]`, before any `#` outside quotes, not followed by `=`. `run_command`: the path after `strip_prefix(root)` (else the full path), as UTF-8; `None` on `'` or `\`.

- [ ] **Step 4: Run** `cargo test --locked browse::justfile`. Expected: 5 passed.

### Task 2: The ▶ strip, the action, docs

**Files:**
- Modify: `src/app/mod.rs` (action), `src/app/window/mod.rs` (handler, next to `NewShell`), `src/browse/mod.rs` (`Tab`, `open_document` near line 543, `sync_tabs` near line 676, the editor element near line 1743)
- Docs: `README.md` (Browse line), `docs/setup.md` (§5 Terminal notes), `docs/progress.md` (new section), `docs/manual-checks.md` (#94)

**Interfaces:**
- Consumes: Task 1's `is_justfile`, `recipes`, `Recipe`, `run_command`.
- Produces: `crate::app::RunInTerminal { pub command: crate::config::ShellCommand }`.

- [ ] **Step 1: The action.** In `src/app/mod.rs`, like `RenameSession`: `/// Starts command in a new Terminal session of the selected project and shows the Terminal view.` `#[derive(Clone, PartialEq, Action)] #[action(namespace = rad, no_json)] pub struct RunInTerminal { pub command: crate::config::ShellCommand }`. The window handles it like `NewShell`: return without a selected project; else `apply_view(ViewKind::Terminal, …)`, then `terminal.start(project, Some(command), window, cx)`.

- [ ] **Step 2: The recipes of a tab.** `Tab` gains `recipes: Vec<justfile::Recipe>`, `run_marks: Rc<RefCell<Vec<Option<(Pixels, Pixels)>>>>` (per recipe: the top relative to the strip and the height; `None` while not laid out) and `_observe: Option<Subscription>`. For a justfile tab, `open_document` sets `_observe` to `cx.observe(&editor, |_, _, cx| cx.notify())`, so Browse draws again when the editor scrolls. `sync_tabs` sets `tab.recipes` from `new_text` when it sets the text (empty for other files).

- [ ] **Step 3: The strip.** For a justfile tab (`DocUri::File(path)` with `is_justfile(path)`), the editor's container gets `.relative().pl(RUN_STRIP)` (`const RUN_STRIP: Pixels = px(14.)`) and, after the editor, a strip: `div().absolute().top_0().left_0().bottom_0().w(RUN_STRIP).overflow_hidden()`. Children: for recipe `i` with `Some((top, height))` in `run_marks` and `Some(command)` from `run_command(root, path, &name)`, a button `div().id(("run-recipe", i)).absolute().top(top).left_0().w(RUN_STRIP).h(height)`, centered `Icon::new(IconName::Play).xsmall()` in `muted_foreground`, hover background `accent.opacity(0.6)`, pointer cursor, tooltip `Run just <name>`, `on_click` → `window.dispatch_action(Box::new(RunInTerminal { command }), cx)`. Last child: a canvas that reads the editor's fresh layout (it comes after the editor, so the editor's prepaint has run):

```rust
canvas(
    move |bounds, window, cx| {
        let editor = editor.read(cx);
        let fresh: Vec<_> = ranges
            .iter()
            .map(|r| editor.range_to_bounds(r).map(|b| (b.origin.y - bounds.origin.y, b.size.height)))
            .collect();
        if *marks.borrow() != fresh {
            *marks.borrow_mut() = fresh;
            window.request_animation_frame();
        }
    },
    |_, _, _, _| {},
)
.absolute()
.size_full()
```

(`window.refresh()` does nothing while a frame is drawn; `request_animation_frame` notifies Browse for the next frame.)

- [ ] **Step 4: Docs.** README Browse line: "…Back/Forward, and a ▶ before each recipe of a justfile that runs it in the Terminal." `docs/setup.md` §5: a bullet with the file names, the command, the working folder (just runs the recipe in the justfile's folder), arguments (a recipe that needs them prints just's usage) and the no-▶ rule for `'` and `\`. `docs/progress.md`: a section "Run buttons for justfile recipes (2026-12-01)" with the tests table and "Not checked in the GUI: manual check #94". `docs/manual-checks.md` #94: steps and expected results from the spec and the Review Focus above; "Not run yet".

- [ ] **Step 5: Run** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked`. Expected: clean; all tests pass (5 more than before).
