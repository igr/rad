# gpui-libghostty Fork Branches Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Put RAD's two gpui-libghostty changes on upstream 0.4.1 as fork branch `rad/0.4.1`, move RAD to it, and document the branches, the changes and the steps for the next version.

**Architecture:** The fork `github.com/igr/gpui-libghostty` gets one branch per upstream version: the upstream tag plus RAD's commits, cherry-picked in order. RAD pins the branch's top commit in `[patch.crates-io]`. A new section in `docs/compatibility.md` is the record of the branches and the changes.

**Tech Stack:** git, Cargo `[patch.crates-io]`, gpui-libghostty 0.4.1 (Ghostty 1.4.0), RAD's checks, a RAD Test copy for the GUI check.

**Spec:** `docs/superpowers/specs/2026-12-09-gpui-libghostty-fork-branches-design.md`

## Global Constraints

- Never delete, rebase, rename or force-push a fork branch that a RAD commit pins (`rad-open-url`, `rad/*`).
- Each push to the fork waits for the owner's OK.
- Branch names are `rad/<upstream version>`. `rad-open-url` keeps its name: it is the 0.4.1-rc.1 branch.
- The docs section goes in `docs/compatibility.md`. No new doc file, no patch files in RAD, no change to what the two commits do.
- Ask the owner before each commit (CLAUDE.md). Commit message: one long imperative subject line, no body, no attribution.
- GUI only in a RAD Test copy, after the owner's yes. Never touch `~/.config/rad`, `~/Library/Application Support/RAD`, `dist/RAD.app` while it runs, or `/Applications/RAD.app`. Run `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'` before packaging; package only if it prints nothing.

## Review Focus

- Old releases must still build: v5 to v16 pin `53ba76d` and v17 to v20 pin `12df025`, both on `rad-open-url`. After the push, `rad-open-url` must still point at `12df025` (Task 2, step 3).
- `Cargo.lock` must change only the `gpui-libghostty` entry, with no other crate updates (Task 3, step 3).
- 0.4.1's only code change is `toolchain()` in `build.rs`: it uses the Xcode toolchain when it exists, as before. This Mac (`xcode-select -p` is Xcode) and the release workflow take that path, so the local build covers it (Task 3, step 5).
- RAD's `terminal::ghostty` uses the crate's `__private` items (`spawn_surface`, `NativeSurface`). A change there breaks the build (Task 3, step 5).
- The ⌘-click change has no test in the fork, and the padding after a theme switch has no test in RAD (Task 4, check #230).

---

### Task 1: Branch `rad/0.4.1` in a clone of the fork

**Files:** none in RAD. Fork clone: `F=/private/tmp/claude-501/s/730170463354/scratchpad/fork-study/fork`.

**Interfaces:**
- Produces: local branch `rad/0.4.1` in `$F`; its top commit, full SHA, is `RAD_041` for Tasks 2, 3 and 5.

- [ ] **Step 1: Clone the fork and fetch upstream's tags**

```bash
git clone -q https://igr@github.com/igr/gpui-libghostty "$F"
git -C "$F" remote add upstream https://github.com/behzade/gpui-libghostty
git -C "$F" fetch -q upstream --tags
git -C "$F" rev-parse --short 'gpui-libghostty-v0.4.1^{commit}' 'gpui-libghostty-v0.4.1-rc.1^{commit}' origin/rad-open-url
```
Expected: `abb9b93`, `5afeb51`, `12df025`.

- [ ] **Step 2: Make the branch**

```bash
git -C "$F" switch -c rad/0.4.1 gpui-libghostty-v0.4.1
git -C "$F" cherry-pick gpui-libghostty-v0.4.1-rc.1..origin/rad-open-url
git -C "$F" log --oneline gpui-libghostty-v0.4.1..rad/0.4.1
```
Expected: no conflict. Two commits; `git log` lists "feat(gpui-ghostty): add Ghostty config lines after the colors with extra_config" first and "fix(gpui-ghostty): open clicked links on macOS" second.

- [ ] **Step 3: Check that the changes are the same as on rc.1**

```bash
diff <(git -C "$F" diff gpui-libghostty-v0.4.1 rad/0.4.1) <(git -C "$F" diff gpui-libghostty-v0.4.1-rc.1 origin/rad-open-url) && echo same
```
Expected: `same`.

- [ ] **Step 4: Run the fork's tests** (in the background; it builds Ghostty)

Run: `(cd "$F" && cargo test -p gpui-libghostty) > "$F-test.log" 2>&1; tail -5 "$F-test.log"`
Expected: every `test result:` line says `ok`, and `grep -c 'extra_config.* ok$' "$F-test.log"` prints `3` (`extra_config_follows_the_theme`, `theme_updates_keep_the_extra_config`, `terminal_options_have_no_extra_config_by_default`).

### Task 2: Push `rad/0.4.1`

- [ ] **Step 1: STOP and ask the owner:** "Push `rad/0.4.1` to igr/gpui-libghostty, then move RAD to it and run GUI check #230?" Go on only after a yes. The yes covers this push and the GUI run of Task 4.
- [ ] **Step 2: Push:** `git -C "$F" push origin rad/0.4.1`
- [ ] **Step 3: Check the fork's branches**

Run: `git ls-remote --heads https://github.com/igr/gpui-libghostty`
Expected: `refs/heads/rad/0.4.1` is `RAD_041`; `refs/heads/rad-open-url` is still `12df025bf58d8e382a0232b1b9fa372d4eeb840d`; `refs/heads/main` is still `749de031a2c8e4828ca2880f07632d990f3fd80d`.

### Task 3: Move RAD to `rad/0.4.1`

**Files:** Modify `Cargo.toml:39`, `Cargo.toml:80-83`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md` (written by `scripts/notices.py`).

**Interfaces:**
- Consumes: `RAD_041` from Task 1.

- [ ] **Step 1: Branch:** `git switch -c gpui-libghostty-0.4.1` (RAD is on `main`).
- [ ] **Step 2: Edit `Cargo.toml`:** line 39 `gpui-libghostty = "=0.4.1"`; the comment on line 80 names 0.4.1 and branch `rad/0.4.1`; line 83 `rev = "RAD_041"` (full SHA).
- [ ] **Step 3: Build and check the lock file**

Run: `cargo build && git diff Cargo.lock`
Expected: only the `gpui-libghostty` entry changes: `version = "0.4.1"` and `source = "git+https://github.com/igr/gpui-libghostty?rev=RAD_041#RAD_041"`.

- [ ] **Step 4: Notices:** change the `gpui-libghostty` row of `THIRD_PARTY_NOTICES.md` by hand (`scripts/notices.py` would drop the file's hand-written rows), then `git diff THIRD_PARTY_NOTICES.md`
Expected: one row changes: `| gpui-libghostty | 0.4.1 | MIT | https://github.com/behzade/gpui-libghostty |`.

- [ ] **Step 5: Full checks**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Expected: no warnings; `test result: ok. 484 passed; 0 failed; 6 ignored`.

### Task 4: GUI check #230 in a RAD Test copy

- [ ] **Step 1:** `pgrep -fl 'dist/RAD.app/Contents/MacOS/rad'` prints nothing; then `scripts/package-app.sh`.
- [ ] **Step 2: Make and start `RAD Test.app`** with the data and git project of check #229 (`G=/private/tmp/claude-501/s/730170463354/scratchpad/gui229`; its `src/terminal/panel.rs` has `fn clicked_path` on line 1482):

```bash
ditto dist/RAD.app "$G/RAD Test.app"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier dev.oblac.rad.test" -c "Set :CFBundleName RAD Test" "$G/RAD Test.app/Contents/Info.plist"
codesign --force --deep --sign - "$G/RAD Test.app"
open -n -g "$G/RAD Test.app" --env RAD_DATA_DIR="$G/data" --env HOME="$G/home" --env RUSTUP_HOME="$HOME/.rustup" --env CARGO_HOME="$HOME/.cargo"
```
- [ ] **Step 3: Run check #230**

| Check | Expected |
| --- | --- |
| In the Terminal view start a shell, run `grep -rn '^fn clicked_path' src`, and ⌘-click the path in its output. Back in the Terminal view, look at the gap between the left edge of the terminal and its text. Switch the theme (View → Theme) and look again | The path opens `panel.rs` in Browse at line 1482. The gap is 8 pt in both themes, not 0 |

- [ ] **Step 4:** Quit RAD Test (app menu "Quit RAD", then "Terminate and Quit"), `app_release`, `release_full_control`.

### Task 5: Docs

**Files:** Modify `docs/compatibility.md` (new section after "## Terminal: candidates and result", and the Terminal row on line 12), `docs/support-matrix.md:70`, `docs/manual-checks.md` (new section before "## End-to-end walkthrough (M6)"), `docs/progress.md` (new section before "## Next").

- [ ] **Step 1: New section "## gpui-libghostty fork" in `docs/compatibility.md`.** It holds:
  - The rule: one branch per upstream version, the upstream tag plus RAD's commits in the same order; `Cargo.toml` pins the top commit; never rebase, rename or force-push a pinned branch.
  - A table `| Branch | Upstream tag | Top commit | Pinned by |`: `rad-open-url`, `gpui-libghostty-v0.4.1-rc.1`, `12df025` (`53ba76d` before it), v5 to v16 (`53ba76d`) and v17 to v20 (`12df025`); `rad/0.4.1`, `gpui-libghostty-v0.4.1`, short `RAD_041`, main from 2026-12-09.
  - The changes, named by commit subject (each branch has its own SHAs). For each: what it does, why RAD needs it, its files, its tests.
    - "open clicked links on macOS": `crates/gpui-ghostty/shim/ghostty_surface.m`, `runtime_action` answers `GHOSTTY_ACTION_OPEN_URL` with `-[NSWorkspace openURL:]`, as Ghostty's app does. Upstream's shim answers only render actions, and Ghostty's fallback refuses clicked links on macOS. RAD's `terminal::ghostty` keeps file links during that call. No test in the fork; RAD's manual checks #228 to #230.
    - "extra_config": `crates/gpui-ghostty/src/terminal.rs` and `README.md`, `TerminalOptions::extra_config` and `TerminalThemeState::set_extra_config`: Ghostty lines after the colors, kept by theme updates. RAD gives its 8-pt gap (`PADDING_CONFIG` in `src/terminal/panel.rs`). Fork tests `extra_config_follows_the_theme`, `theme_updates_keep_the_extra_config`, `terminal_options_have_no_extra_config_by_default`; RAD's manual check #230.
  - The steps to move from `<old>` to `<new>`, as commands: Task 1's clone and fetch; `git switch -c rad/<new> gpui-libghostty-v<new>`; `git cherry-pick gpui-libghostty-v<old>..origin/rad/<old>` (from 0.4.1-rc.1: `..origin/rad-open-url`), leaving out a change that upstream now has; `cargo test -p gpui-libghostty`; push the new branch with the owner's OK; Task 3's steps in RAD, plus a fix in `terminal::ghostty` if the `__private` items changed; check #230; a new row in the table, the Terminal row and `docs/support-matrix.md`.
- [ ] **Step 2: Terminal row (line 12):** version 0.4.1, branch `rad/0.4.1`, "see gpui-libghostty fork"; the two changes are named in one short sentence there, and described only in the new section.
- [ ] **Step 3:** `docs/support-matrix.md:70` says 0.4.1.
- [ ] **Step 4:** `docs/manual-checks.md`: section "## gpui-libghostty 0.4.1 (added 2026-12-09)" with #230 from Task 4 and its result.
- [ ] **Step 5:** `docs/progress.md`: section "## gpui-libghostty 0.4.1 on a fork branch per version (2026-12-09)": upstream 0.4.1 (build fix for standalone Command Line Tools); `rad/0.4.1` with the same diff and no conflicts; the fork's tests; `Cargo.toml`, `Cargo.lock` and notices; the new docs section; #230's result.

### Task 6: Finish

- [ ] **Step 1:** `git status --short` shows only `Cargo.toml`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md`, `docs/compatibility.md`, `docs/support-matrix.md`, `docs/manual-checks.md`, `docs/progress.md`, and the new spec and plan.
- [ ] **Step 2: STOP and ask the owner** to commit on `gpui-libghostty-0.4.1`, and whether to merge (fast-forward `main`, delete the branch). No commit or push of RAD before a yes.
