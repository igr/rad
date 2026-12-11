# Results as popups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stage and Commit results show as a green-check popup, failures of Stage, Commit, Generate and the last message open the red-cross dialog of the Git actions, and a failed Terminal start shows a red-cross popup.

**Architecture:** Review already shows a Git action's success as `Notification::success("{name}: {text}")` and its failure in an alert dialog with a red `CircleX`. Both move into helpers that Stage, Commit, Generate and the last message use too; the inline result under the buttons goes away. The Terminal panel pushes `Notification::error` in place of its stored start error.

**Tech Stack:** Rust, GPUI (gpui-pre 0.3.14), gpui-component 0.11.0 (`gpui_kit`).

**Spec:** `docs/superpowers/specs/2026-12-11-result-popups-design.md`

## Global Constraints

- Popup text on success: `"{name}: {text}"`, for example "rad: Committed 3 files (abc1234).".
- Dialog titles: `"{what} failed in {name}"` with `what` one of "Stage", "Commit", "Generate", "Reading the last commit's message", and the Git actions' labels as today.
- The dialog shows the whole output (no cut to 8 lines), at most half the window high, scrolled to its end.
- Every `push_notification` call uses `Notification::success` or `Notification::error` (test `every_popup_shows_a_green_check_or_a_red_cross`).
- No commits without the owner's OK (`~/.claude/CLAUDE.md`).

## Review Focus

RAD has no GPUI view tests, so these go to manual check #246:

- A Commit or Generate that ends while another worktree shows: the popup or dialog names the worktree where it ran.
- A hook that prints hundreds of lines: the dialog stays at most half the window high, scrolls, and opens at its end.
- Commit fails, then Generate fails: each failure opens its dialog; nothing shows under the buttons.
- A Terminal start fails (folder moved away): a red-cross popup with "Cannot start a terminal: … is missing."; no red line under the tabs.
- A Commit that works while a Generate runs: the message box clears and the Generate stops, as today.

---

### Task 1: Review results as popups and the failure dialog

**Files:**
- Modify: `src/review/view.rs` (fields `results`, `result_scroll`; `run_remote`; `write`; `use_last_message`; `generate_message`; the commit area's render; `first_lines`, `last_lines` and their tests)

**Interfaces:**
- Produces: `fn done_note(name: &str, text: &str) -> String`, `fn failure_title(what: &str, name: &str) -> String`, `fn show_failure(title: String, text: String, window: &mut Window, cx: &mut App)`, `ReviewView::worktree_name(&self, root: &Path) -> String`, `const LAST_MESSAGE: &str = "Reading the last commit's message"`.

- [ ] **Step 1: Write the failing test** in `src/review/view.rs`'s tests

```rust
#[test]
fn a_finished_action_names_its_worktree() {
    assert_eq!(
        done_note("rad", "Committed 3 files (abc1234)."),
        "rad: Committed 3 files (abc1234)."
    );
    assert_eq!(failure_title("Commit", "rad"), "Commit failed in rad");
    assert_eq!(
        failure_title(LAST_MESSAGE, "rad"),
        "Reading the last commit's message failed in rad"
    );
}
```

- [ ] **Step 2: Run it:** `cargo test --locked a_finished_action_names_its_worktree`. Expected: does not compile (`done_note`, `failure_title`, `LAST_MESSAGE` not found).

- [ ] **Step 3: Implement.** Add the helpers. `show_failure` is the dialog body of `run_remote`'s error branch, moved out unchanged. `worktree_name` is the name lookup at the top of `run_remote`. `run_remote` uses all three. `write` reads the name before it spawns; on `Ok` it pushes `Notification::success(done_note(..))`, on `Err` it calls `show_failure(failure_title(if commit { "Commit" } else { "Stage" }, &name), format!("{e:#}"), ..)`. `use_last_message` and `generate_message` call `show_failure` on `Err` with `LAST_MESSAGE` and "Generate". Remove `results`, `result_scroll`, the `write-result` element, `first_lines`, `last_lines`, and the tests `long_git_messages_are_cut_to_a_few_lines` and `a_long_generate_error_keeps_its_last_lines`.

- [ ] **Step 4: Run** `cargo test --locked review::`. Expected: PASS.

### Task 2: A failed Terminal start as a popup

**Files:**
- Modify: `src/terminal/panel.rs` (field `error`, the three `Err` branches of the starts, `render_error` and its call, `project_error` and its test, the `take_if` when a project closes)

- [ ] **Step 1: Ruling, no new unit test.** Nothing but GPUI can see a popup; the change removes state and adds one typed `push_notification` call, which `every_popup_shows_a_green_check_or_a_red_cross` checks. Manual check #246 covers the rest.

- [ ] **Step 2: Implement.** In each `Err(e)` branch: `window.push_notification(Notification::error(e), cx)`. Remove the `error` field, its `= None` lines, `render_error`, `project_error` and its test.

- [ ] **Step 3: Run** `cargo test --locked terminal:: every_popup`. Expected: PASS.

### Task 3: Docs

**Files:**
- Modify: `docs/setup.md` (the Stage and Commit passage, the Generate passage), `docs/manual-checks.md` (new #246; "check text outdated" notes on #69, #70, #71, #73, #202), `docs/progress.md` (a section and the Next list)

- [ ] **Step 1:** setup.md: Stage and Commit say where the result shows (popup, dialog); Generate's error opens the dialog at its end instead of "its last 8 lines".
- [ ] **Step 2:** manual-checks.md: #246 checks the five Review Focus lines and a working Stage, in light and dark; outdated notes on the older checks.
- [ ] **Step 3:** progress.md: a section for this change; #246 in "Not run yet".

### Final

- [ ] `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`. Expected: clean and all tests pass.
- [ ] Ask the owner to commit.
