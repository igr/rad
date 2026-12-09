# Terminal Top Row Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the Terminal view the same top row as Browse and Review, with Rename at the left end and Split Right and Split Down at the right end, and take Rename off the line above each terminal.

**Architecture:** `TerminalPanel::render` puts `ui::top_row` above the tab bar of the sessions, as Browse and Review build their own top rows. A new free function, `rename_target`, finds the session that Rename renames. The existing `split_target` tells if the shown tab can split. The two set which buttons are grey.

**Tech Stack:** Rust, GPUI through gpui_kit 0.11.

**Spec:** `docs/superpowers/specs/2026-12-09-terminal-top-row-design.md`

## Global Constraints

- The shared parts come only from `src/app/ui.rs`: `top_row` and `line_button`.
- Rename dispatches `RenameSession`. Split Right and Split Down call `split`, as the `SplitRight` and `SplitDown` actions do.
- The top row: `[✎ Rename] … [▥ Split Right] [▤ Split Down]`. Icons: `IconName::Pencil`, `IconName::Columns2`, `IconName::Rows2` (`gpui_kit::assets::IconName`, already imported in `panel.rs`; Columns2 and Rows2 are already in `ExtraIcons`).
- Tooltips: Rename "Or double-click the session's tab". "Split Right (⌘D)". "Split Down (⇧⌘D)".
- Grey (disabled): Split Right and Split Down where `split_target` is `None`. Rename where `rename_target` is `None` (the New Session tab).
- The line above a terminal: the command's icon, the name, the folder, and Start Again only for an ended session.
- No change to the tab bar, Browse, Review, the menus, the shortcuts or `site/`.
- Work on the branch `terminal-top-row` in this checkout. Commit, fast-forward `main` and push only with the owner's OK. The commit message is one long imperative subject line, with no body.

## Review Focus

1. Keyboard focus after a top-row click: after Split Right or Split Down the new half has the focus and gets typed keys. After the Rename dialog closes, typed keys go to the terminal. A press on the empty part of the top row leaves the focus in the terminal, as #201 asks for the tab row. Task 2, steps 4, 5 and 6.
2. A grey button does nothing: grey Split Right or Split Down starts no shell, and grey Rename opens no dialog. Task 2, steps 2 and 5.
3. In a split tab, Rename renames the half that has the focus, also after Switch Half moves the focus. Task 1's unit test; Task 2, step 6.
4. An ended half keeps Start Again on its own line, and Start Again starts a shell in that half. Task 2, step 7.
5. The buttons follow the selected project's shown tab when you select another project. Task 2, step 8.

---

### Task 1: The top row in the Terminal view

**Files:**
- Modify: `src/terminal/panel.rs`: `rename_target` after `split_target` (line 189); a new method `render_top_row`; `render` (line 1430) puts it above `render_tabs`; `render_session` (line 1253) loses its Rename button; a test after `only_a_tab_with_one_session_splits` (line 1826).
- Modify: `src/app/ui.rs:44` (the comment on `top_row`).
- Modify: `docs/setup.md` (lines 256 and 258), `docs/support-matrix.md:72`, `docs/progress.md` (a section before `## Next`), `docs/manual-checks.md` (a section before `## End-to-end walkthrough (M6)`).

**Interfaces:**
- Produces: `fn rename_target(shown: Tab, splits: &[Split]) -> Option<TerminalSessionId>`. For `Tab::Session(id)`: the half that has the focus in the split whose `first` is `id`, or `id` when the tab is not split. For `Tab::New`: `None`.
- Produces: manual check #231, with the status "Not run yet". Task 2 runs it.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn rename_renames_the_half_of_the_shown_tab_that_has_the_focus() {
    assert_eq!(rename_target(Tab::Session(s(3)), &[split()]), Some(s(3)));
    assert_eq!(rename_target(Tab::Session(s(1)), &[split()]), Some(s(2)));
    let first_focused = Split { second_focused: false, ..split() };
    assert_eq!(rename_target(Tab::Session(s(1)), &[first_focused]), Some(s(1)));
    assert_eq!(rename_target(Tab::New, &[split()]), None);
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test rename_renames_the_half 2>&1 | tail -5`
Expected: a compile error: cannot find function `rename_target`.

- [ ] **Step 3: Implement `rename_target`** after `split_target`, with a one-line doc comment.

- [ ] **Step 4: Run it to see it pass**

Run: `cargo test rename_renames_the_half 2>&1 | grep "test result"`
Expected: `test result: ok. 1 passed` for the binary that has it.

- [ ] **Step 5: Add `fn render_top_row(&self, shown: Tab, cx: &Context<Self>) -> impl IntoElement`**, and in `render` add `.child(self.render_top_row(shown, cx))` before `.child(self.render_tabs(…))`. It is `ui::top_row(cx)` with these children:
  - Rename: `ui::line_button("terminal-rename")`, Pencil, label "Rename", its tooltip, `.disabled(rename_target(shown, &self.splits).is_none())`. On click it dispatches `RenameSession { id }`, as the old header button did.
  - `div().flex_1()`.
  - Split Right: `"terminal-split-right"`, Columns2, its tooltip, `.disabled(split_target(shown, &self.splits).is_none())`. On click: `cx.listener(|this, _, window, cx| this.split(SplitDirection::Right, window, cx))`.
  - Split Down: `"terminal-split-down"`, Rows2, the same with `SplitDirection::Down`.

- [ ] **Step 6: Take Rename off the line above a terminal.** Delete the `rename-session` button in `render_session`. Its doc comment says "the line with its name, folder and Start Again".

- [ ] **Step 7: Update the docs**
  - `src/app/ui.rs:44`: "The row of buttons at the top of Browse, Review and Terminal."
  - `docs/setup.md:256`: the top row has Rename at its left end, and Split Right and Split Down at its right end. Rename (or a double-click on the session's tab) renames the session; in a split tab it renames the half that has the focus. The line above the terminal shows the session's name and its folder. An ended session has Start Again at the right end of that line. Keep the rest of the paragraph.
  - `docs/setup.md:258`: the top row has Split Right and Split Down too. "the buttons on a line act on their half" becomes "Start Again on a line acts on its half". The split buttons are grey on a split tab and on the New Session tab.
  - `docs/support-matrix.md:72`: "Rename in the bar" becomes "Rename in the top row".
  - `docs/progress.md`: a section `## Terminal top row (2026-12-09)` before `## Next`: the owner asked for a top row in Terminal like Browse's and Review's, so each view is the same; Rename moved off the line above the terminal (the owner's choice); Split Right and Split Down; which buttons are grey; the unit test; check #231.
  - `docs/manual-checks.md`: a section `## Terminal top row (added 2026-12-09)` before `## End-to-end walkthrough (M6)`, with check #231: Task 2's steps 2 to 9 as the check and their results as the expected text, and the status "Not run yet".

- [ ] **Step 8: Run the checks**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test 2>&1 | grep "test result"`
Expected: no output from fmt and clippy; `test result: ok. 485 passed; 0 failed; 6 ignored`.

### Task 2: Manual check #231 in a RAD Test copy

**Files:**
- Modify: `docs/manual-checks.md` (the status of #231).

**Interfaces:**
- Consumes: Task 1's build and the text of check #231.

Use the background `app_*` tools on `dev.oblac.rad.test` only. A raw click takes the focus, so do it only under full-screen control that the owner approved; otherwise record that part as not run.

- [ ] **Step 1: Build and start a RAD Test copy.** Run `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'` as its own command, and go on only if it prints nothing. Run `./scripts/package-app.sh`. Copy `dist/RAD.app` into the scratchpad as `RAD Test.app`, set `CFBundleIdentifier` to `dev.oblac.rad.test` and the name to "RAD Test", and sign it ad hoc. Make a sandbox with two scratch git repos as projects, a 1280×820 window, and the default-light theme. Start it with `open -n -g "<sandbox>/RAD Test.app" --env RAD_DATA_DIR=<sandbox>/data`.
Expected: RAD Test runs, with its window in the background.

- [ ] **Step 2: The New Session tab.** Show the Terminal view of a project without sessions. Look at the top row. Click Split Right and Rename.
Expected: Rename is at the left end, and Split Right and Split Down are at the right end. All three are grey. The clicks start no shell and open no dialog. The bottom edge of the top row is on the same pixel row in Browse, Review and Terminal.

- [ ] **Step 3: One session.** Start a shell from the New Session page.
Expected: The three buttons are not grey. The line above the terminal shows the icon, the name and the folder, and has no Rename.

- [ ] **Step 4: Rename.** Click Rename, type a new name and press Return. Then type letters.
Expected: The dialog opens. The tab and the line show the new name. The letters go to the terminal.

- [ ] **Step 5: Split.** Click Split Right and type letters. Then click Split Right and Split Down.
Expected: The tab splits. The right half runs a new shell and gets the letters. Split Right and Split Down are grey, and the clicks on them start no shell. Rename is not grey.

- [ ] **Step 6: Rename in a split tab.** Click Rename and rename the right half. Use Terminal → Switch Half, click Rename and rename the left half. Under full-screen control only: press on the empty part of the top row and type letters.
Expected: Each Rename renames the half that has the focus, and the tab shows that half's name. The letters go to the half that has the focus.

- [ ] **Step 7: An ended half.** In the left half type `exit` and press Return. Click Start Again on its line.
Expected: The left half's line shows Start Again at its right end, and no Rename. Start Again starts a new shell in the left half.

- [ ] **Step 8: Another project.** Select the other project, which shows its New Session tab, then select the first project again.
Expected: The buttons follow the shown tab: all grey for the New Session tab; Rename not grey and the split buttons grey for the split tab.

- [ ] **Step 9: The dark theme.** View → Theme → default-dark. Look at the top row in the three views.
Expected: The same height and style in the three views.

- [ ] **Step 10: Record the result and quit.** Set the status of #231 to **Passed** (2026-12-09, a sandbox run of a RAD Test copy) with what you saw, or to **Failed** with what was different. Quit RAD Test with `app_menu` ["RAD Test", "Quit RAD"], then "Terminate and Quit", then `app_release`.

### Finish

- The whole-branch review looks at the working-tree diff against `main`, because nothing is committed before the owner's OK. Then the fix pass. If a fix changes the top row, run the steps of #231 that it touches again.
- Ask the owner. On yes: commit everything on `terminal-top-row` (with the spec and this plan), fast-forward `main`, and delete the branch. Push only on a separate OK.
