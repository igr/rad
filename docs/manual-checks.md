# Interactive macOS checks

These checks need real clicks and keystrokes in RAD. Run them only when the owner is away from the Mac, and check that RAD is the frontmost app before every input. Use a test data directory (`RAD_DATA_DIR`) and the disposable fixtures, never real repositories.

Setup for a run:

```sh
F=$(mktemp -d) && tests/fixtures/make-test-workspace.sh "$F"
# Finder-like launch: LaunchServices, launchd's minimal environment
env -i HOME="$HOME" USER="$USER" LOGNAME="$USER" SHELL="$SHELL" TMPDIR="$TMPDIR" \
  PATH=/usr/bin:/bin:/usr/sbin:/sbin \
  open --env RAD_DATA_DIR="$F/data" "dist/RAD.app"
```

`open` passes its own environment to the app, so a plain `open` from a terminal is not a Finder launch. The `env -i` form gives the same environment that Finder gives.

## Run of 2026-11-29

Driver: a guarded helper that sends keys only to RAD's process, presses menu items through accessibility, and sends a click only while RAD is frontmost and a RAD window is under the pointer. RAD ran as `dist/RAD.app` with the Finder-like launch above and scratch data; Git writes happened only in scratch repositories, and Java/Kotlin checks used copies of the fixtures. 43 checks ran: 30 passed, 10 failed, 2 partly, 1 not run. A macOS Automation prompt stopped the run. Each result below is marked "(2026-11-29)".

On 2026-11-30 the run went on. #31 ran in part: the helper resized the window through accessibility, not System Events. #68–#73 did not run: about one minute after RAD started, macOS showed the banner "App Running in Background: “RAD.app” is running in the background. You can manage background apps in the Dock and in System Settings." No RAD child process was left running. While nobody uses the Mac, macOS keeps the banner on screen, and its window covers the whole screen. The helper sends a click only when a RAD window is under the pointer, so it refused every click. The same banner stopped clicks for about 20 minutes on 2026-11-29. These results are marked "(2026-11-30)".

## Run of 2026-11-30 (evening)

Driver: the same guarded helper, the Finder-like launch above, scratch data and the test workspace. Git writes and pushes happened only in scratch repositories. 24 checks ran: #68–#84, and #31, #32, #36, #45, #50, #55 and #61 again after their fixes. 20 passed, 3 partly, 1 failed. These results are marked "(2026-11-30 evening)".

The "App Running in Background" banner did not come back. At each start the two Kotlin projects were closed, so no Gradle daemon ran; java-maven stayed open only for the checks that need it. The cause of the banner is not proven. Two times a macOS notification window was under the pointer for a short time: the helper refused that one input, and the input worked 60 seconds later.

Changes to the checks, by the run's rules: Codex never ran (stand-in scripts in #72 and #73); Claude got no prompt and no folder trust (#78, #80); a copied text was compared with `pbpaste`, not pasted into Claude (#80); #84 used three Terminal sessions.

Findings to fix: the diff header and the Tree do not fit a 720 px window (#31); a short drag into the left padding of the Projects list takes a project out of its group (#50); the last line of a long Generate error needs scrolling (#73); Edit → Copy Reference stays on for dependency source and Git snapshot tabs (#80). All four were fixed on 2026-11-30.

Re-check the same evening (batches F1 and F2, RAD built from the fixes, the same driver and rules): #31, #50, #73 and #80 passed, and #32, #45 and #71 passed again. These results are marked "(2026-11-30, re-check)". Seen in a narrow window: a list row with a mode change loses its file name at 160 px, and Tree rows end at the window edge without "…". Both were fixed on 2026-12-01.

Check of the narrow rows on 2026-12-01 (batches F3, F4 and F5, the same driver and rules): at 160 px the run.sh row shows "run.sh" and "10…", and the category hints and the worktree row end in "…" inside the list. F3 found that the Tree's last row ("Showing the newest 500 commits.") still ran past the window edge, and that the Tree cut its badges and its date at the same time. After the fix, F4 saw the Tree cut in a strict order at every width from 360 to 160 px: the author first, then the date, then the badges; "base" stays whole, and the last row ends in "…". Limit: at 160 px a commit with four refs has badges narrower than "…", so they show only dots. After F4, the gap between the last badge and the date went back to 8 pt (F4 saw 4 pt); F5 saw the badges at F3's positions at 1280 and the same order of cutting. In F4 a macOS notification window blocked input once; nothing was clicked.

## Run of 2026-12-05

Driver: the same guarded helper, `dist/RAD.app` with sandbox folders (`HOME`, `RAD_DATA_DIR`, `RAD_CONFIG_DIR`) and scratch repositories. The `origin` of the GitHub project was a GitHub URL that Git rewrote to a local bare repository (`url.<path>.insteadOf`), so nothing went to the network. Batch S5 ran #153–#160. The helper did not click the items that open a browser, Finder or Preview (Pull Request, Open on GitHub, Reveal in Finder, Open with Default App): for these, the checks looked only at the items. Copied text was pasted into Review's commit message box, not into a terminal. These results are marked "(2026-12-05, batch S5)".

Findings: with the Tree open in a 1280 px window, the diff column is 440 px wide, and the bottom row was cut at the Tree's edge (in the GitHub project, Force Push and Push could not be seen). Right after RAD started, and after a click on a project row, ⌘T in Review started a shell instead of opening the Tree. In a 160 px list, a row's line counts were cut at the list's edge ("+2" without its "−1"). All three were fixed the same day.

Re-check (batches S6 and S7, RAD built from the fixes): #161–#163 passed. Seen, not changed: RAD does not ask before it quits from the Dock (or from another app's quit request) while shells run; only ⌘Q asks. The notes after Pull and Push cover Refresh, Branches and Tree for a few seconds.

## Run of 2026-12-07 (evening)

Driver: the same guarded helper, a copy of RAD built from main at `6fefd9e`, with sandbox folders (`HOME`, `RAD_DATA_DIR`, `RAD_CONFIG_DIR`) and scratch repositories. Each new shell first started fish again with the sandbox `HOME`. Claude, Codex, OpenCode and Antigravity were stand-in scripts. The helper did not use the clipboard, so the copy and paste steps did not run. Where a check switches to another app and back, a second RAD window stood in. Batches S33–S36 ran #115–#121, #124, #137, #140, #152 and #190–#206. These results are marked "(2026-12-07, batch S33)" to "(2026-12-07, batch S36)".

19 checks passed, 5 failed and 4 ran in part. S34 stopped when the ⌘-click on `./README.md` opened Marked. S36 stopped during #198 because someone used the Mac. Not run yet: #138, #139, #141–#151, and the steps of #137, #196 and #198 that the stops cut off.

Findings (#201, #117, #137 and #195 fixed on 2026-12-07; the night run checked them again and they passed; for #205 the padding is no longer a setting):

- #201: a click on the empty part of the terminal tab row takes the focus from the terminal. The Terminal view's root element tracks the focus, so a mouse down there focuses the view and not the shown terminal. Fix: a press that nothing under the mouse takes gives the focus to the shown terminal.
- #205: a new `terminal_padding` reaches only new shells. Ghostty applies `window-padding-x` and `window-padding-y` only to new terminals. Fix: `terminal_padding` is gone; the gap is always 8 pt.
- #117: ⌘= and ⌘0 in a terminal change that terminal's font and also the code font. The keymap gives these keys no action in a terminal, but the View menu's key equivalents still send RAD's font actions. Fix: the terminal marks these keys as used, so macOS does not send them to the menu too.
- #137: ⌘-click on `./README.md` opened the file in its macOS app (Marked), not in Browse. The terminal gives RAD the path through `stringByStandardizingPath`, which changes `/private/tmp/…` to `/tmp/…`. So the path does not start with the project's folder, and RAD hands it to macOS. Only projects under `/private` (such as `/tmp`) are affected. Fix: RAD compares the real paths, through links.
- #195: a zoomed picture does not scroll sideways, in Browse and in Review. In `picture_element` the box around the zoomed picture is as wide as the scroll area, so there is nothing to scroll sideways, and the picture sticks out on both sides. Fix: the box is as big as the zoomed picture, and at least as big as the area.

Seen, not asked by the checks:

- When a missing project folder came back, its row kept "missing folder" until ⌘R (#202). Fixed on 2026-12-07; passed in the night run.
- Right after the window got narrower, the shown terminal tab was out of view until a key selected a tab (#202). Fixed on 2026-12-07; passed in the night run, for Browse's tabs too.
- Each closed second window wrote "window not found" to `rad.log` (#203, #205). Fixed on 2026-12-07 (RAD leaves this harmless GPUI error out of the log); passed in the night run.
- In Review, a file that became a symlink shows two parts, and the fold button of either part folds both (#194). Not fixed: gpui-component's diff view keeps one fold state for each path.
- A crate's source file opened with ⌘B shows Edit and Copy Path in its bar (#191). Fixed on 2026-12-07 (a file outside the project and its checkout is read-only); passed in the night run.
- While a 4000 × 3000 picture shows, RAD uses 250–370 MB more. Most of it is freed when the tab closes (#198).

## Run of 2026-12-07 (night)

Driver: the same guarded helper and sandboxes as in the evening run, with a copy of RAD built from the working tree with the fixes of 2026-12-07 (at 23:01, and again at 23:46 after the Copy Path fix below). rust-analyzer used the owner's `CARGO_HOME`, so cargo wrote its last-use record `~/.cargo/.global-cache`; nothing else there changed. From 23:07 to 01:06, batch S39 checked the fixes again, S38 and S40 checked #191 again and ran the rest of #137, S36b checked #195 again and ran the rest of #196 and #198, and S37 ran #138 and #141–#151. Each result is marked with the date and the batch.

All the fixes of 2026-12-07 passed. Of the checks not run before, 10 passed (#138, #141, #142, #145, #146, #148–#151 and #198), #147 failed, and #137, #143 and #144 ran in part. S37 stopped before #139 because someone used the Mac. Not run yet: the clipboard steps of #137, #143 and #144, the Claude part of #137, and the step of #196 that selects a picture while another loads.

Findings:

- #191: Edit → Copy Path was on for a crate's source, though its bar had no Copy Path. `has_reference`, which turns the menu item on, did not check that the file is in the project. Fixed the same night; S40 passed.
- #147: with the Tree closed, a click on Branches opens the list, but the search field does not get the focus, so typed letters go nowhere. When the graph shows, Branches gives the field the focus. Probable cause, from the code: opening from closed starts a new read of the branches, and the first frame shows "Reading the branches…", so the list that `show_branches` focuses is not on screen yet. Fixed on 2026-12-08 and passed in batch S41 (below): the list and its search field show at once, with the note in place of the rows. The fix also puts the cursor on the pick when the rows come in; on the first open after RAD started it went nowhere (found in the code, not in the run).

Seen, not asked by the checks:

- A ⌘-click on a path at the point of the previous click, with no pointer move between them, does nothing. After a move, the same ⌘-click opens the path (#137).
- After ⌘3 back from Browse, the path under the still pointer is underlined although ⌘ is not held. The underline goes away at the next click (#137).
- In Browse, a tab's path tooltip stayed on screen after the window got narrower, with no mouse move (#202).
- Right after Go to File opened a file, Edit → Select All was off until a click in the text (#191).
- ↓ and ↑ do not move the selection in Review's list of changes; only ⌘↓ (Open in Browse) is bound there (#196).
- In default-light, a tag badge has the selection color (229, 229, 229) as its fill. So on a selected Tree row, a tag shows as text without its pill (#141).
- The Tree's ages do not change while it shows. A new commit said "1 second ago" for 9 minutes, until the history was read again (#141).
- In default-dark, selected text in a commit's details is hard to see: the selection color (43, 53, 73) is close to the block's (45, 47, 51) (#143).
- This Mac's default browser is a browser chooser (Choosy), so the web link of #137 stopped at its picker.

Batch S41 (2026-12-08, 07:57–08:07, RAD built with the fix of #147) checked #147 again and ran #139. #147 passed: on the first open after a start and after a restart, typed letters went into the search field and the cursor was on HEAD and local branches; after a new branch moved feat/one's row, the cursor was on feat/one, the pick. The rest of #147, the list step of #148 and #139 passed too.

## Results (run of 2026-11-26)

Driver: a guarded helper that sends keys only to VCR's process and refuses any click unless VCR is frontmost and the window under the pointer belongs to VCR. A Gradle test worker of another project took focus once during the run; the guard refused the input and nothing reached another app.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 1 | Launch from `cargo run` and from Finder | Window opens; Finder launch finds `claude` and the language servers | **Passed.** Finder-like launch (`PATH=/usr/bin:/bin:/usr/sbin:/sbin`): the terminal found `claude`, `jdtls`, `git`, `java`; JDT LS and the Kotlin LSP started |
| 2 | Review shows all fixture states | Staged/unstaged/untracked/conflicts, rename, mode, binary, submodule, linked worktree, unborn | **Passed** |
| 3 | Partially staged file | Staged = HEAD→Index only; Unstaged = Index→Working only | **Passed** |
| 4 | Select changes rapidly in Review | Diff never shows under the wrong file or worktree | **Passed.** 18 clicks with no wait, ending on the same path in the linked worktree: the linked worktree's diff is shown |
| 5 | Binary, mode-only, submodule, conflict rows | Metadata or binary notice; conflict shows explanation | **Passed** |
| 6 | Open in Browse from staged/HEAD side | Read-only snapshot opens at the picked line, not the working file | **Passed after fix.** The index snapshot opened, but always at line 1: pressing the button cleared the line picked in the diff. Fixed; a line is picked by clicking its number |
| 7 | Terminal: start shell, type, colours, Unicode | Correct output | **Passed** (ANSI, truecolor, CJK, emoji with ZWJ and flags, combining marks, box drawing) |
| 8 | Ctrl-C to a foreground job; resize | Job stops (status 130); `$COLUMNS` changes | **Passed** (resize 119 → 105 columns, `stty size` follows) |
| 9 | Tab completion and Shift-Tab reach the terminal | Shell completes; Claude Code switches mode | **Passed** (fish completion and pager; Claude Code cycles auto → manual → accept edits → plan) |
| 10 | Cmd-C copies a selection; Cmd-V pastes multi-line text | Text copied; paste inserts text without an extra Enter | **Passed** |
| 11 | Scrollback with mouse wheel after 300 lines | Earlier lines visible | **Passed** (400 lines) |
| 12 | Switch Browse/Terminal/Review while output streams | Same process (same PID), all lines arrive | **Passed** (8 switches and a window resize during 80 streamed lines) |
| 13 | Two sessions in two projects | Independent; selecting a project never moves a session | **Passed** |
| 14 | Run `claude` from a saved command, send one short prompt | CLI works; exit shows status | **Passed after fix.** Every saved command failed at once (`shell:` prefix reached bash). Fixed; Claude Code ran one prompt that edited two files; `/exit` showed "Exited with status 0". Check text outdated (2026-11-30): saved commands were replaced by shell commands (#78) |
| 15 | Terminate a session with a foreground child, and with a background job | Confirmation; no leftover processes | **Passed** (foreground `sleep`; two background jobs in their own process groups) |
| 16 | Close window / Cmd-Q with running sessions | Confirmation with Cancel; Cancel keeps sessions | **Passed** (Cancel keeps both shells; Terminate and Quit leaves no shells or language servers) |
| 17 | Remove a project with sessions | Cancel or Terminate and Remove; files untouched | **Passed** (its language server stops too) |
| 18 | Browse: open Java file, outline, F12, Shift-F12, Back/Forward | Correct targets; history restores selection and scroll | **Passed** (cross-module target in a folder with a space). Back/Forward restored the file and caret; scroll restore was not exercised (short files) |
| 19 | Definition into `jdt://` source | Read-only dependency source opens | **Passed** (`StringUtils.leftPad`, line 5091) |
| 20 | Edit an open file outside VCR | Editor reloads, keeps position; outline and Review refresh | **Passed** (edits by Claude Code and by a shell) |
| 21 | Kill the JDT LS process | Failed state with Restart; browsing still works; Restart recovers | **Passed after fix.** Restart also restarted the Kotlin server of another project in the same Git worktree. Fixed: Restart and Reimport now reach only the project's own servers |
| 22 | Quit and reopen | Workspace, view, open files, panel sizes restored; no sessions restarted | **Passed** (window size comes from the window manager) |
| 23 | Light and dark appearance | Readable in both | **Passed after fix.** VCR read the appearance only at launch. Now it follows a change while running |
| 24 | IME and dead keys in the terminal | Composed text arrives | **Failed (component limit).** Option acts as Alt: Option-e reaches the shell as Alt-e, Option-2 types nothing. No IME composition. Japanese input not tested (no input method installed) |
| 25 | Long diff: scroll, then let the CLI touch other files | Diff keeps its position | **Passed** |
| 26 | Cmd-3 from the terminal, then Cmd-1/Cmd-Q | Shortcuts and menus keep working | **Passed** (Browse-only menu items are disabled outside Browse, as intended) |

## Branch views (added 2026-11-26)

Use the `branch` project of the test workspace. Its branch `feature` has 2 commits, and `main` moved on after the split. It also has an unstaged edit, a staged new file, an untracked file, and `delete-me.txt`, which a branch commit deleted and which is back on disk, not added.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 27 | Switch Uncommitted and Branch commits with a file selected; quit and reopen | Each switch clears the selection; the switch position is restored after reopen | **Passed** (2026-11-29) |
| 28 | Branch commits on `branch`; set the base of `branch` to `feature~1`; set the base of `repo-linked` to `feature` | "2 commits since main"; no `keep.txt`; no `staged.txt` or `untracked.txt` (not committed); then "1 commit since feature~1"; `repo-linked` shows "0 commits since feature" while `repo` keeps `main` | **Passed** (2026-11-29) |
| 29 | Commit in the Terminal while Branch commits shows a diff; then move the base: `git -C <fx>/branch branch -f main feature~1` | The count goes up and the list and the open diff update; after the move "1 commit since main" (plus the new commit) and the diff follows | **Passed** (2026-11-29) |
| 30 | Change base to `-x`, then `^main`, then empty; Open in Browse on the base and HEAD sides | A "Not a valid base" note, a "not found" note (each with Change base…), then `main` again; read-only base and HEAD snapshots | **Passed** (2026-11-29): the notes are cut off in the 320 px list |
| 31 | Narrow window (about 720 px wide) in Review | The header buttons stay readable and do not overlap | **Passed after fix** (2026-11-30, re-check). At 720 px with the Projects bar: the bar is 160 px; Review with the Tree: list 160, diff 240, Tree 160; Browse: files 166, editor 240, outline 154; the diff header cuts its labels, and Open in Browse, Split, Force Push and Push (on a second line) are whole. With the bar hidden and at 1000 px the widths follow the same rule; back at 1280 px the saved widths come back, also after a restart; after a drag in a narrow window nothing jumps. Seen: in a 160 px list a row with a mode change shows "100644→100755" but not its file name, and narrow Tree rows end at the window edge without "…" (fixed and checked in the GUI on 2026-12-01, batches F3 to F5). Before the fix (2026-11-30 evening): at 720 px the diff header lost Split and part of Open in Browse, and the Tree ran past the window edge, so Push and Force Push were not visible |

## Config, theme and Projects bar (added 2026-11-26)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 32 | Hide and show the Projects bar with the title-bar button, View → Toggle Projects and ⌘P, in Browse (file tree scrolled down), Terminal (a shell running) and Review; quit and reopen while hidden | The bar hides and shows; the file tree keeps its scroll position; the terminal surface follows the new layout; the bar stays hidden after reopen; when shown again it has its old width | **Passed after fix** (2026-11-30 evening): the button, the menu item and ⌘P work in all three views; the side panels keep their width on every toggle; the window is pixel-identical after hide and show; after a restart with the bar hidden, ⌘P shows it at the saved 300 px. Failed on 2026-11-29: the bar came back at 243 px |
| 33 | Select projects in the Projects bar, light and dark | The active project has a clear blue background; other rows highlight on hover only | **Passed** (2026-11-29) |
| 34 | Browse file tree with many rows, light and dark; select a file, then hover other rows, also to the right of a short name, and click there | No row has a stripe; the selected row (blue tint and border) and the hovered row are clear and fill the full width; a click to the right of a name opens the file or toggles the folder | **Passed** (2026-11-29): the dark selection is faint (the kit caps its tint; only the border marks the row) |
| 35 | Edit `config.json` while RAD runs (another `projects_active`, `appearance: dark`, an `args` entry for a language server), then click back into RAD; then open Language Settings and save | The theme changes apply without a restart; the language server restarts; the dialog shows the file's values and Save keeps the `args` entry | **Passed** (2026-11-29) (adapted to `theme`, `code_font` and a Kotlin `args` entry; only that server restarted) |
| 36 | Put an invalid color, then `"projects_active": false`, then invalid JSON into `config.json`, each time clicking back into RAD (also from the Terminal view with a shell running) | A bad color or a wrong type: a note names the key, all other values (including the language servers) still apply; invalid JSON: a note names the file and RAD uses the defaults; the file is never changed | **Passed after fix** (2026-11-30 evening): in Terminal with a running shell, the terminal hides while the note shows and comes back after about 6 s with the same session; a bad color, `false` and invalid JSON give the right notes; the language server keeps running; the files never change (check text outdated: colors are in theme files). Failed on 2026-11-29: the note stayed hidden under the terminal |
| 37 | Removed (2026-11-29): RAD no longer moves files from earlier versions | — | Removed |

## Browse tree chevrons (added 2026-11-27)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 38 | Browse file tree, light and dark: expand and collapse folders at three depths; select and hover folder rows | A closed folder shows `>` and an open folder shows `V`, both before the same folder icon; files have no chevron; at each depth the file and folder icons line up; the muted chevron is clear on hovered and selected rows | **Passed** (2026-11-29) |

## Home folder shown as ~ (added 2026-11-27)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 39 | With a project under the home folder: start a terminal session; open Review; hover a Browse tab; open Language Settings; use Language → Show Language Log | The terminal line, the Review worktree line, the tab tooltip, the "Found:" and "Automatic:" lines and the log notice show `~/…`, not `/Users/<name>/…`; input fields still show full paths; the log folder opens | **Partly** (2026-11-29): the tab tooltip and Language Settings show `~`; the terminal and log parts need a project under the home folder (the test data was under /private/tmp) |

## Outline button (added 2026-11-27)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 40 | In Browse, click the button at the right end of the title bar, then press ⌘O; select another project; switch to Terminal and Review | The outline hides and shows; the icon and the tooltip (Hide/Show Outline) follow the state, also after ⌘O; each project keeps its own state; Terminal and Review have no outline button | **Passed** (2026-11-29). On 2026-12-01 the title bar button was replaced by the Outline button in Browse's top row (#86) |

## Projects and groups (added 2026-11-27)

Use a data folder made by `tests/fixtures/make-test-workspace.sh`, plus a second hand-made workspace file that has one of the same project folders with another build root.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 41 | The title-bar tabs, the View menu, ⌘1, ⌘2 and ⌘3 | The order is Browse, Review, Terminal; ⌘2 shows Review and ⌘3 shows Terminal | **Passed** (2026-11-29) |
| 42 | Removed (2026-11-29): RAD no longer moves files from earlier versions | — | Removed |
| 43 | Open a project from the full list; select it; close the selected project with ×, once with a running terminal and once without | A click opens and selects it, the ● appears; with a terminal RAD asks first ("Terminate and Close"); the selection moves to the next open project; the project stays in the full list; the window title shows the selected project, or "RAD" | **Passed** (2026-11-29) |
| 44 | + → New Group…, then Rename Group… and Delete Group from the right-click menu; fold a group, quit and reopen | The group appears sorted by name; rename changes it; delete keeps its projects (they move to the top level); the fold state is kept after the restart | **Passed** (2026-11-29) (check text outdated: the + Group button) |
| 45 | Right-click a project: Move to Group → another group, then No Group; drag a project onto a group row, then onto empty space in the full list | Each move changes the group at once; the submenu marks the current group; a drag onto a group row highlights it and moves the project into it; a drop outside the groups takes it out | **Passed after fix** (2026-11-30 evening): a drop anywhere on the empty bar below the last row takes the project out of its group (6 of 6, also after a restart). Failed on 2026-11-29: the drop area ended 16 px below the last row |
| 46 | Open two projects that are in the same Git worktree (both Java), open a file in each, then close one | The other project's language features keep working (its server was not stopped) | **Passed** (2026-11-29) (on copies in a scratch repository) |
| 47 | Right-click a group: Open Group, then Close Group (one of its projects has a running terminal); Add Project… from the group menu | Open Group opens all its projects and selects its first one, unless the selection was already in it; Close Group asks once and closes all; a project added from the group menu lands in that group | **Passed** (2026-11-29 and 2026-12-03): Open Group and Close Group passed in the GUI run of 2026-11-29; Add Project… passed on 2026-12-03 (`dist/RAD.app`, the owner) |
| 48 | Put invalid JSON in `projects.json`, start RAD, change something (open a project), quit; then Review | A note names the file; the file is byte-identical after quit; Review lists only the worktree of the selected project; with no open project Browse, Review and Terminal show "No open project. Open one in the Projects bar." | **Passed** (2026-11-29) (adapted: the change was File → New Group…) |
| 49 | Open a Java file in a project, close the project, change the file in another editor, reopen the project | The tab shows the new text, and the language service is active again without a Go to Definition first | **Passed** (2026-11-29) (on a copy of java-maven) |
| 50 | Click a project in a group while moving the mouse a little; drag a project onto another project row in the same group | The project stays in its group (a drag onto a row moves it into that row's group) | **Passed after fix** (2026-11-30, re-check): drags into the left and right padding of the list change nothing (10 and 6 drags), 66 short drags across row borders never take a project out of its group, and a click with a 1–2 px move opens the project. Before the fix (2026-11-30 evening): a short drag into the 4 px left padding took the project out of its group |
| 51 | With the Terminal view showing a running session, use the + menu, a right-click menu and its Move to Group submenu | Every menu and submenu is fully visible above the terminal surface | **Passed** (2026-11-29) (check text outdated: no + menu; the title-bar Project menu was used) |
| 52 | + → New Group… and Rename Group… with an empty name, then only spaces, then a real name | With a blank name the Create/Rename button is disabled, Enter does nothing and the note "The name cannot be empty." shows; with a real name both work | **Passed** (2026-11-29) (check text outdated: the + Group button) |
| 53 | Open two projects, light and dark; then set `projects_open_mark` in `config.json` and click back into RAD | The ● of open projects in the full list is green and clear on the bar; the new color applies without a restart | **Passed** (2026-11-29) (adapted: the color is in a theme file; it changes while RAD runs) |
| 54 | The bottom of the Projects bar: + Project, then + Group | + Project opens the folder picker; + Group opens the name dialog; the header has no + button any more; group rows show a box icon | **Passed** (2026-11-29) |
| 55 | In a group, drag a project onto another one above it, then onto one below it, then drag a project from another group onto a row; add a project to the group; quit and reopen | It takes the target's place (before it when moving up, after it when moving down); the project from another group joins at that place; the added project goes to the end; the order is the same after the restart | **Passed after fix** (2026-11-30 evening): projects that join a reordered group go to the end in the order they joined, and the order is the same after a restart. Not run: Add Project… from the group menu (the helper cannot drive the system folder panel). Failed on 2026-11-29: a project added later was sorted by name |
| 56 | Light and dark: hover the title-bar buttons and view tabs, the Browse header buttons (Back, Forward, Definition, References, Settings…), + Project and + Group, a right-click menu and dialog buttons | Every button and menu item gets a clear hover background, also on the Projects bar; it stays after switching the appearance | **Passed** (2026-11-29): every control has a hover; several are faint (about 1.1:1), mostly in dark |
| 57 | Open a GitHub workflow (YAML), `package.json`, `Cargo.toml`, `README.md`, a Rust file and a shell script; click outline items | Each outline shows the file's structure (YAML/JSON keys with values, TOML tables, Markdown headings by level, Rust items with members, shell functions); a click selects the item in the editor | **Passed** (2026-11-29) |
| 58 | In a Git project: edit a file, create a file, stage a new file, make a merge conflict, then commit | In the Browse tree a changed file is blue, a new file (untracked or staged) green, a conflicted file red; the colors follow each step within a second and go away after the commit; light and dark | **Passed** (2026-11-29) |
| 59 | View → Theme: default-light, default-dark; quit and reopen; open a Java file in default-dark | The checkmark follows the choice; default-dark is IntelliJ's Islands Dark (`#26282C` title bar, Projects bar and side panels around a darker `#191A1C` editor, diff and terminal; orange keywords, green strings, blue method names); a running terminal changes colors with the theme; `config.json` has the new `theme`; the choice survives the restart | **Passed** (2026-11-29): dark frames #26282C, editor, diff and terminal #191A1C; a running shell recolors |
| 60 | In Browse, look at the file tree header; press ⌘⇧F, then click × in the header; click the loupe | The header has only the loupe (no Files or Search buttons); ⌘⇧F (or Edit → Find in Project…) shows the text search with "Find in Project" and × in the header; × goes back to the tree; the loupe opens Go to File | **Passed** (2026-11-29). On 2026-12-01 the loupe moved to Browse's top row as Go to File…, and the file tree has a header only while Find in Project shows (#86) |
| 61 | In `config.json` set `theme.code_font` to `{"family": "Courier New", "size": 16}` and click back into RAD; then a font that is not installed; then `"size": 200` | The Browse editor, the Review diff and the Definition/References lines use Courier New at 16 px at once; a missing font or a bad size shows a note and uses Menlo or 13 px; nothing crashes; the terminal is unchanged | **Passed after fix** (2026-11-30 evening): the References lines use the family and size of the code font (Courier New 16: the same line is 370 px wide in the editor and 369 px in the results); a missing font and `"size": 200` give notes; the terminal is unchanged (check text outdated: top-level `code_font`). Failed on 2026-11-29: the result lines kept their small size |
| 62 | Review header; then quit, set `"review_mode": "branch_all"` in `projects.json` and start RAD | The switch has only Uncommitted and Branch commits; the old mode opens as Branch commits and the project list loads | **Passed** (2026-11-29) |
| 63 | Review with three open projects: two in one worktree, one in another, one not in Git; select a change, then select each project in the Projects bar | The header has only Uncommitted, Branch commits and the buttons on the right; Review lists only the worktree of the selected project; the open diff stays for a project in the same worktree and closes for the other one; the project not in Git shows "The selected project is not in a Git worktree." | **Passed** (2026-11-29) |
| 64 | Open three projects; click "Project: …" in the title bar in Browse, Review and Terminal (with a running session), pick another project; then close all projects | The menu lists only the open projects, in the order of the Projects bar, with a check on the selected one; it is fully visible over the terminal; a pick selects that project in all views and the window title; after the menu closes, typing goes to the view again; with no open project the title bar says "No project selected" and has no menu | **Passed** (2026-11-29) |
| 65 | Review, Uncommitted and Branch commits | The list starts with the worktree row (name, branch); no path and no "projects:" line under it | **Passed** (2026-11-29) |
| 66 | The title bar in Browse, light and dark; hover each icon button | The Projects, Refresh and Outline icons are clearly bigger than before (18 px), as tall as the view tabs, and centered; the title bar height is unchanged | **Passed** (2026-11-29) |
| 67 | Light and dark: an open project in the full list of the Projects bar, and a running and an exited session in Terminal | The open project and the running session have the same dot: same size, same green; an exited session's dot is gray (since 2026-12-02 red, at the end of the row: #97) | **Passed** (2026-11-29) |
| 68 | Review, Uncommitted, in a repository with a file that is staged and changed again, untracked files and a conflict; then Branch commits | A file listed twice has one state: a click on one box changes both rows; the category box checks all its files and shows a dash when only some are; conflicted rows have no box; a click on a box does not select the row; Branch commits has no boxes, no message box and no buttons | **Passed** (2026-11-30 evening) |
| 69 | Check a changed, an untracked and a deleted file; click Stage | The three files move to Staged and stay checked; "Staged 3 files." shows under the buttons | **Passed** (2026-11-30 evening) |
| 70 | Stage one more file but leave it unchecked; check two others; Commit with an empty message, then with a message; while a commit runs, select a project in another worktree | Commit is disabled while the message is blank; `git log -1 --stat` in the Terminal lists only the two checked files; the unchecked staged file stays staged; the message box clears; "Committed 2 files (<id>)."; the result shows on the first worktree when you go back to it | **Passed** (2026-11-30 evening): a 6 s pre-commit hook kept the commit running while another worktree was selected |
| 71 | Add a pre-commit hook that prints an error and exits 1, then Commit; a hook that prints 50 lines; then create `.git/index.lock` and Stage; then `git rm --cached` a tracked file that stays on disk, check its row and Commit | The hook's message shows in red under the buttons and the message stays; a long output shows its first 8 lines and "…" in a small scrolling area, and the buttons stay in place; the lock gives Git's own message; the untracked-but-on-disk file gives "… is still on disk, so Git would commit it as it is now, not its deletion. Commit this change in the Terminal." and nothing is committed | **Passed after fix** (2026-11-30 evening): a 50-line hook output shows its first lines in a 64 px scrolling area that ends with line 8 and "…"; the buttons stay visible, but they sit 44 px higher than with a one-line result; the lock gives Git's message; after `git rm --cached` the "is still on disk" refusal shows and nothing is committed (the bug found from the code is fixed) |
| 72 | Without `commit_message` in `config.json`, hover Generate; then set it to the absolute path of `scripts/commit-message-codex.sh`, click back into RAD, check two files and click Generate; then Commit | Without the command Generate is disabled and its tooltip names the key; with the command but no checked file its tooltip says "Check the files to describe first"; with it, Generate shows "Generating…", then the message box holds Codex's message (a short first line, a blank line, bullet points); Commit works with that message | **Passed** (2026-11-30 evening), adapted: a stand-in script replaced the Codex script (the run's rules do not allow Codex). The tooltips, "Generating…", the 4-line message and Commit with that message worked |
| 73 | Set the command to a script that fails (`exit 1` with a message), one that prints nothing, one that sleeps 3 minutes, one that runs `sleep 300 &` and then prints a message, and one that runs `sleep 10` and then prints a message; type a message first each time; select another project while the last one runs; add `-m no-such-model` to the Codex script and Generate; after a Codex run, run `pgrep -fl codex` | Errors keep your message and show under the buttons; the sleeping one stops after 2 minutes; the `sleep 300 &` one returns at once and leaves no `sleep` running; a generated message replaces yours and ⌘Z brings yours back; the last one's message appears in the first project's box; the Codex error is readable (its last lines, not the banner); nothing of Codex is left running; a relative command path gives the "must be an absolute path" note | **Passed after fix** (2026-11-30, re-check), with stand-in scripts: an 8-line error shows lines 6–8, with the real error on the last line, without scrolling; a 30-line error starts with "…" and line 23 and shows line 30 without scrolling; the typed message stays; a Commit hook error right after it still shows its first lines from the top. The rest passed on 2026-11-30 evening (failing, empty, slow and `sleep 300 &` commands, ⌘Z, another project, a relative path). Not run: the Codex parts (`-m no-such-model`, `pgrep -fl codex`). Before the fix: an 8-line error showed only lines 1–3 |
| 74 | Press ⌘K, type a few letters, move with ↑/↓ and press Enter; with the Browse editor focused, press ⌘K, ⌘B, ⌘U, ⌘[ and ⌘], ⌘O and ⌘⇧F; then ⌘P in Browse, Review and Terminal; press ⌘K in a running shell; press ⌘W in Browse until no tab is left, then in Review, then in Terminal on a running and on an exited session | ↑/↓ move the selection (it scrolls into view) and Enter opens the selected file; Go to File, Go to Definition, Find References, Back and Forward, the outline and Find in Project open from the editor; ⌘P hides and shows the Projects bar in every view; in the shell ⌘K reaches Ghostty (it clears the screen); ⌘W closes the active editor tab and never the window; it does nothing in Review; in Terminal it asks before it stops a running session (Cancel keeps it) and closes an exited one at once; the View and Navigate menus show the same keys | **Passed after fix** (2026-11-30 evening): in a running shell ⌘K clears the screen and ⌘⇧F does nothing; RAD stays in Terminal. Failed on 2026-11-29: both opened Go to File or Find in Project |
| 75 | In Terminal, click Rename… in the session header, type a name, press Rename; double-click another session in the list; right-click a third and choose Rename…; try an empty name; then ⌘W on the renamed running session | The list, the header and the Terminate prompt show the new name; double-click selects the session and opens the same dialog over a hidden terminal; an empty name cannot be confirmed; the terminal comes back after the dialog closes | **Passed** (2026-11-30 evening): the right-click menu is a macOS menu; the terminal stays visible while it is open, also when the menu is over the terminal |
| 76 | Open three tabs in Browse and move the cursor in one; quit RAD from the Dock (right-click → Quit); reopen it | The same tabs open with the same active tab, cursor and scroll; the Projects bar and the panel widths are as before | **Passed after fix** (2026-11-30 evening), quit with a quit Apple event (what Dock → Quit sends): after the restart the window is pixel-identical, and each tab has its scroll position and cursor. Back/Forward history is empty after a restart (not saved). Failed on 2026-11-29: the scroll position did not come back |
| 77 | Start RAD from Finder; in a repository with a pre-commit hook that runs a tool from your login `PATH` (for example `npx` or `cargo fmt --check`), check a file and click Commit | The hook finds the tool; when the hook rejects the commit, the staged files are as before | **Passed after fix** (2026-11-30 evening): with the Finder-like launch the hook found `cargo` through the login PATH; after the rejection the staging is as before, and the two new files are untracked again. Failed on 2026-11-29: new files stayed staged |

## Shell commands (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 78 | Terminal view without `shell_commands` in `config.json`: look at "New in <project>"; click Claude, type `/exit`; click Claude again and exit it with Ctrl-C twice; click Codex; then set `"shell_commands": []` and click back into RAD | Buttons Terminal, Claude (orange Claude icon) and Codex (the Codex app icon; its light version in a light theme); each session row and header has the same icon and the command's name as title; after Claude exits (both ways), a shell prompt shows in the same session; with `[]` only Terminal is left; Terminal → Launch Settings… is gone | **Passed** (2026-11-30 evening), adapted: Codex was not started (its button and icons checked only); Claude #1 was stopped by answering No at its folder-trust question instead of `/exit`. After both exits a fish prompt shows in the same session, which keeps the Claude icon and title; with `[]` only Terminal is left; no menu has Launch Settings… |
| 79 | Set a command that does not exist (`{"name": "X", "command": "nosuchcmd"}`) and one with a blank name; click back into RAD; start X; add `{"name": "Sleep", "command": "sleep 30"}`, start it and press Ctrl-C | A note names `shell_commands` (the blank entry is left out); X shows the shell's "command not found" and then a shell prompt; Sleep: in fish, zsh and bash 5 the session shows "Exited" (known limit, see docs/compatibility.md) | **Passed** (2026-11-30 evening): the note names `shell_commands` and the blank entry is left out; X shows fish's "Unknown command" and then a prompt; Sleep shows "Exited" after Ctrl-C (the known fish limit). A note shows again only when the notes change |

## Copy reference (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 80 | In Browse, open a file in a subfolder of the project; click the button at the bottom right of the editor with no selection, with a selection inside one line, over lines 23 to 34, and over lines 23 to 34 up to the start of line 35; repeat with ⌥⌘C, Edit → Copy Reference and the editor's right-click menu; paste each into a Claude session in Terminal | The button and the three other ways show and copy `sub/Foo.md`, `sub/Foo.md:23`, `sub/Foo.md:23-34` and `sub/Foo.md:23-34`; its icon turns into a check after a copy; Claude reads that file and those lines; no button for a dependency source or a Git snapshot tab, and Copy Reference is off there; the right-click menu also has Go to Definition, Find References, Copy (off without a selection) and Select All | **Passed after fix** (2026-11-30, re-check): Edit → Copy Reference is off on a dependency source (the JDK's String.java) and on a Git snapshot ("partial.txt (Index)"), and on in a file tab, where it copies the path; it follows the active tab; ⌥⌘C copies nothing on the snapshot tabs. The rest passed on 2026-11-30 evening (the button, ⌥⌘C, both menus, the four texts). Not run: Claude reading the copied reference. Seen: the button's icon turns into a check only after a click on the button. Before the fix: Edit → Copy Reference stayed on, and did nothing, on the snapshot tabs |

## Branch in the Projects bar (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 81 | Look at the open projects of the test workspace; in a terminal of `repo` run `git switch -c try` and then `git checkout --detach`; open About RAD | Rows read `git · main` (repo), `in repo · main` (repo/src), `linked worktree · repo-linked · feature`, `git · feature` (branch); after the switch `repo` shows `git · try` within a second, after the detach a 7-character commit id, with no refresh; About says "Read · Ask · Decide" | **Passed** (2026-11-30 evening): the rows read as expected in a 330 px bar (at the default 220 px the repo-linked row ends in "…"); after the switch and after the detach, `repo` and `repo/src` change within 0.33 s with no Refresh; About shows "Read · Ask · Decide" |

## Review Tree (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 82 | Select `branch`, open Review and click Tree; click `feature 1`; click its files; Open in Browse; right-click `feature 1` → Use as Base, then `main moves on` → Use as Base; right-click a commit → Copy Commit Id and paste it in a terminal; close the Tree while a commit is shown; quit and reopen; select `unborn` and `plain folder`; commit in a terminal while the tree is open; `git checkout --detach` in a terminal | The panel shows the text graph with the split; each commit on two lines (author, badges `HEAD` `feature` / `main`, date on the right; short id and subject), with "base" on `base`; `feature 1` lists change.txt, added.txt, renamed.txt and delete-me.txt with Parent → Commit diffs and no checkboxes or commit box, and no mode button is filled; Open in Browse opens the commit's file read-only; Use as Base on `feature 1` fills Branch commits with 1 commit since its short id and moves "base" to `feature 1`, on `main moves on` the mark goes back to `base` (the split point); closing the Tree goes back to the mode's list; ref names show only local branches and tags; a long row keeps part of its subject; the full id is pasted; the tree, its width and the base stay after the restart; `unborn` shows "No commits yet.", `plain folder` "The selected project is not in a Git worktree."; the new commit appears without Refresh; a detached HEAD shows `HEAD` without a branch | **Passed** (2026-11-30 evening). Right after `git checkout --detach` the Tree looks the same as before, because HEAD and its branch are two badges; `HEAD` alone shows when no branch points at that commit (checked with `--detach HEAD~1`) |

## Push from the Tree (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 83 | In a terminal of `branch` run `git init --bare ../remote.git && git remote add origin ../remote.git`; open Review, press ⌘T twice, then open the Tree; click Push; commit in the terminal and click Push again; run `git commit --amend -m changed`, click Push, then Force Push and Cancel, then Force Push and Force Push; in a second clone of `remote.git` push a commit to `feature`, then click Force Push and confirm; run `git checkout --detach` and click Push; press ⌘T in Browse and in Terminal | ⌘T closes and opens the Tree; the first push shows "Pushed feature to origin/feature." and `git status -sb` shows `origin/feature` as upstream; the second push sends the new commit; after the amend Push shows Git's "rejected" text in red, Cancel pushes nothing, Force Push shows "Force pushed feature to origin/feature."; while a push runs both buttons are off and the clicked one says "Pushing…" or "Force Pushing…"; the lease refuses the last Force Push with Git's "stale info" text; the detached HEAD shows "HEAD is detached: check out a branch to push it."; ⌘T opens a new shell in Browse and Terminal | **Passed** (2026-11-30 evening), with a bare repository in the scratch folder and a `sleep 5` pre-push hook to see "Pushing…". The result text is under the buttons, so a 3-line error moves both buttons up about 68 px |

## Select a session with ⌥1–⌥9 (added 2026-11-30)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 84 | Open `repo` and `branch`; start a Terminal in `branch`, then a Terminal and Claude in `repo`; in the Terminal view press ⌥1, ⌥2, ⌥3 and ⌥4; press ⌥1 in Browse's editor and in Review's commit message; press ⌘T in the Terminal view and in Review | ⌥1, ⌥2 and ⌥3 select the first, second and third row of the Sessions list (grouped by project, in the list's order); the selected session shows and gets the focus, and no character reaches the terminal; ⌥4 does nothing; ⌥1 does nothing in Browse and types its character in the commit message; ⌘T starts a new Terminal in the selected project in the Terminal view and opens or closes the Tree in Review | **Passed** (2026-11-30 evening), adapted: three Terminal sessions instead of a Terminal and Claude. ⌥1–⌥3 select rows 1–3 and give that session the focus, with no character in the shell; ⌥4 does nothing; ⌥1 does nothing in Browse and types "¡" in the commit message; ⌘T works in both views. ⌥N changes only the session, not the selected project |

## Branch badges in the Tree (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 85 | Open the Tree of `repo` and of `branch`, in `default-light` and in `default-dark` | Branch names (`main`, `feature`) have a deep green badge with white text; HEAD is red with white text; "base" is a filled yellow badge with dark text; a tag and the "…" marker are grey | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Top rows of Browse and Review (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 86 | Open Browse and Review on `repo`, switching between them; in Browse click Go to File…, then Find in Project… and × in the file tree's header, then Outline, press ⌘O, then select another project; press ⌘⇧F and click ×; look at the title bar | Browse has a top row under the title bar, as high as Review's, with Go to File… (loupe) and Find in Project… (text lines with a loupe) at its left end and Outline (list-tree icon) at its right end; Go to File… opens Go to File; Find in Project… opens the text search, as ⌘⇧F does; the file tree has no header row, except "Find in Project" with × while the text search shows; Outline is highlighted while the outline shows; the click and ⌘O hide and show the outline; each project keeps its own state; the title bar has no outline icon; Review's top row ends with Refresh, then Tree | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Compact folders (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 87 | Browse on java-maven (Compact Folders on): open `app`, click `src` under it, click it again; open a Java file of `core` with ⌘K; turn View → Compact Folders off and on; set `"compact_folders": false` in `config.json` by hand and click back into RAD | `src` under `app` opens as one row `src/main/java/com/example/app` with one click and closes with one click, and keeps its name when closed; the opened file shows inside the compact rows; with the option off the folders show as normal rows and stay open, and the menu item has no check mark; `config.json` follows the menu; the hand edit applies when RAD becomes active | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Commit details (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 88 | Review on `branch`, Tree open: click `feature 2` (HEAD), then `feature 1`; give a scratch commit a long message (30 lines) and click it; narrow the list to 160 px | Above the files: Author, Author Date, Committer, Committer Date, Refs (HEAD red, `feature` green; no Refs line for `feature 1`), Commit Hash (the full id), a line, then the whole message, wrapped; dates in local time such as "30 November 2026 at 10:45:48 CET"; no branch icon and no title row; the long message stops at half of the panel and scrolls; at 160 px the labels stay whole and the values end in "…" | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Base button (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 89 | Review on `branch`: Uncommitted, then Branch commits; hover the base button; click it and choose `main`; right-click a commit in the Tree → Use as Base; set a base that does not exist; look at the list | In Uncommitted no base button; in Branch commits a yellow `base: main` after the mode buttons, with a tooltip like "2 commits since main. Click to change the base."; a click opens Change base; after Use as Base it shows the short id; a missing base shows "Choose base…" in the warning color and the list says why; the list has no base row; the Tree still shows its "base" badge | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Pull and the bottom row (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 90 | In a terminal of `branch` run `git init --bare ../remote.git && git remote add origin ../remote.git`, then click Push in Review; in a second clone of `remote.git` push a commit to `feature`; click Pull; in the second clone push one more commit, commit a change to another file in `branch`, and click Pull; let both clones change the same line, then click Pull; change a file without a commit and click Pull; run `git checkout --detach` and click Pull; look at the bottom row in Uncommitted and Branch commits, with and without the Tree, at 1280 and 720 px | One row at the bottom of Review, as high as the Projects bar's bottom row: Pull on the left, Force Push and Push on the right, also at 720 px; the first Pull shows the note "branch: Pulled 1 commit into feature from origin/feature." and the Tree shows the new commit; the second puts the local commit on top, with no merge commit; the conflict opens a "Pull failed in branch" popup that names the file and says RAD aborted the rebase, and `git status` shows no rebase; the uncommitted change gives "feature has uncommitted changes. Commit or stash them, then pull." and stays; the detached HEAD gives "HEAD is detached: check out a branch to pull into it."; while a Pull runs all three buttons are off and Pull says "Pulling…", and after a switch to `repo` its buttons are off but say Pull and Push; a pre-push hook that prints 200 lines and fails gives a popup whose text scrolls to Git's last line; Push and Force Push work as in #83, with a note or a popup instead of the text under the Tree | **Partly** (2026-12-03, `dist/RAD.app`): the bottom row at 1280 and 720 px, Push, the Pull notes, the rebase without a merge commit, the conflict popup (no rebase left), the uncommitted and detached notes, the grey buttons during a slow Pull and in `repo`, and Force Push (its question, the stale-info popup) were as expected. **Failed:** a pre-push hook that prints 200 lines with `echo` and fails gives a popup with only "error: failed to push some refs to '../remote.git'". Git 2.55 sends that hook's output to its stdout, and RAD shows only stderr. With the hook printing to stderr the popup has all 201 lines, but it opens at line 1, not at Git's last line. Check text outdated: the Update button between Pull and Force Push is newer; it was not tested. The hook output and the scroll were fixed the same day; the owner checked it in the app: the popup opens at Git's last line, after the hook's 200 lines |

## Missing settings (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 91 | Quit RAD; write `{"schema_version": 1, "theme": "default-dark"}` as the test folder's `config.json`; start RAD; open `config.json`; then remove `shell_commands` from it and switch back to RAD | After the start the file keeps `schema_version` and `theme` first, then has `language_servers`, `code_font`, `shell_commands` (Claude and Codex) and `compact_folders`, with 2-space indents; the dark theme and the Claude and Codex buttons show as before; after the switch back `shell_commands` is in the file again | **Passed** (2026-12-03, `dist/RAD.app`), check text outdated: after the start the file had `schema_version` and `theme` first, then `language_servers`, `code_font`, `shell_commands`, `compact_folders`, `show_claude` and `show_codex`, with 2-space indents. `shell_commands` is now `[]`: the Claude and Codex buttons come from `show_claude` and `show_codex`. The dark theme and the buttons showed as before. RAD was already in front, so the switch back was a second window (⌘N) and its close; each time `shell_commands` was in the file again |

## Rename and Terminate (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 92 | In Terminal, with a shell that prints (`while true; do date; sleep 1; done`): click Rename, type a name, press Enter; click Rename, type, press Escape; double-click another session in the list, type, click the terminal; right-click a third, choose Rename, clear the name, press Enter; click Terminate, then Cancel; click Terminate, then Terminate | The buttons show a pencil, a stop icon and no "…"; the terminal keeps printing the whole time; Rename shows the name as a selected text field in the header; Enter and the click elsewhere keep the new name in the header and the list, Escape and the blank name keep the old one; the double-click and the right-click show that session first; Terminate opens a macOS alert sheet over the window, Cancel keeps the session, Terminate ends it | **Passed** (2026-12-03, `dist/RAD.app`, fish with `while true; date; sleep 1; end`): a pencil and a stop icon, no "…"; Enter and the click in the terminal kept the new name, Escape and the blank name kept the old one; the double-click and the right-click menu showed that session first; Terminate opened an alert sheet, Cancel kept the session, Terminate ended it; the dates kept coming |

## Claude and Codex folders (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 93 | Terminal view on a project where Claude and Codex were used: look at "New in"; open the Claude arrow, then the Codex arrow; click …more; click a past session; select another project; uncheck Terminal → Agent → Codex, then check it again; put `{"name": "Claude", "command": "claude"}` in `shell_commands` and switch back to RAD | Terminal, Claude, Codex, then the commands of `config.json`, the icons in one column; an arrow before Claude and Codex; the arrow highlights under the pointer; an open folder shows "Reading…" briefly, then up to 7 sessions with their titles (as in `claude --resume` and `codex resume`) and ages, newest first, or "No sessions in this folder"; "…more" under them only while there are more, and a click on it adds up to 7 older ones; a long list scrolls; a Claude session started with the button and then ended appears in the open folder; a click starts a session named after it that continues the conversation; another project lists its own sessions; unchecking Codex hides its button and folder and the menu loses its check mark, `config.json` has `"show_codex": false`; no second Claude button | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |
| 94 | Browse a project with a justfile that has recipes with and without parameters, `@quiet:`, `[private]`, an assignment, `alias`, `set` and a multi-line string; scroll it with the trackpad and stop; hover a ▶; click ▶ on a recipe; go back to Browse and click ▶ on a recipe that needs an argument; add a recipe at the top of the file in another editor and save; open a non-justfile tab, then the justfile again; select another project, then this one; make the window shorter | A 14 px strip before the line numbers only in the justfile; one ▶ on each recipe line and none on assignments, `alias`, `set`, attribute lines, bodies or string lines; the ▶ follow their lines while scrolling (one frame behind) and end on them when it stops, and a half-visible line's ▶ is cut at the editor's edge; the tooltip reads "Run just <recipe>"; a click shows the Terminal view with a new session "just <recipe>" that runs it in the justfile's folder; the recipe that needs an argument prints just's usage; after the save, the ▶ are on the new recipe lines; the other tab and the other project show no ▶ from this file; after the resize the ▶ are still on their lines | **Passed** (2026-12-03, `dist/RAD.app`), with a mouse wheel instead of a trackpad, so "one frame behind" could not be seen: ▶ only on the recipe lines, also none on `build:` in the multi-line string; on their lines after each stop; the tooltip "Run just test"; ▶ build started "just build #1" in the justfile's folder; needs-arg printed just's usage; after a rewrite from the shell the ▶ moved at once; no ▶ in another tab or project; at 1280×568 a half-visible line's ▶ was cut at the edge |

## Multiple windows (added 2026-12-01)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 95 | With projects A and B (B a Java project) in the test folders: open A in the first window; press ⌘N; in the new window click A, then B; open a Java file of B and run `while true; do date; sleep 1; done` in a shell of B; look at the first window's Projects bar; right-click B there, then a closed project, then B's group; pick another theme in View → Theme; count the jdtls processes in Activity Monitor; press ⇧⌘W in the second window, click Cancel, press ⇧⌘W again and click Terminate and Close; right-click B → Open in New Window; open the Window menu and press ⌘`; right-click RAD's Dock icon → New Window; move and resize the windows; run a shell in two windows; press ⌘Q and click Terminate and Quit; start RAD again | The new window is empty, its title is "RAD" and the Projects bar shows; the click on A brings the first window to the front with A selected; B opens in the second window, whose title is "B — RAD"; the first window shows B with a ring and A with a dot; B's menu reads Show Window, Move to Group, Remove…; the closed project's reads Open, Open in New Window, Move to Group, Remove…; the group's has Open Group in New Window; the theme changes in both windows at once, the running terminal too; one jdtls process for B; the close asks about 1 terminal session, Cancel keeps the window and the shell, then the window closes and the first window shows B with no mark; Open in New Window opens B in a new window, 28 px lower and to the right when it fits; the Window menu lists the windows, and Window → Next Window and ⌘` bring the next window to the front, one after the other; the Dock menu has New Window, which opens an empty window; ⌘Q asks once about 2 terminal sessions; after the start every window comes back at its place and size with its projects, view and selection, and the front window is in front | **Passed** (2026-12-01, `dist/RAD.app`, test folders). The fish loop was typed by the test helper as text and did not run; the plain shell counted. ⌘` was sent to RAD; a real ⌘` key press on the owner's keyboard also brought the next window to the front (2026-12-02) |

## Terminal on a display with another scale (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 96 | With a Retina display and a 1x display: in the Terminal view on the Retina display run `ls -la` in a shell; drag the window to the 1x display and type in the shell; drag it back; start a shell in a window on the 1x display and drag that window to the Retina display | On both displays the terminal text keeps its size, stays sharp and fills the terminal area; while the window crosses, the text does not grow or shrink for a moment (on the Retina display it can look soft for a moment) | **Passed** (2026-12-02, `dist/RAD.app`, the owner, between the Retina display and a 1x DELL U3417W): the size stays right and the flash is gone |

## Session state dots (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 97 | Light and dark: in Terminal, a running session and an exited one (type `exit` in a shell); look at the session list, the header of each, and an open project's dot in the Projects bar | Each session row ends with a 7 px dot and has no "running" or "exited" text; the running session's dot has the green of the open project's dot, the exited one's is red; the header's "Running" has that green and "Exited" that red | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## One bottom bar height; Browse's bar (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 98 | Open a Java file of a Java project in Browse while JDT LS starts, then when it is ready; hover the language text; select lines and click Copy Reference; open a Markdown file; switch to Review, then look at the Projects bar | Browse's bottom bar, Review's and the Projects bar's have the same height; Browse's shows "Java (JDT LS) starting…" or "importing…", then "Java (JDT LS) ready" on the left, with the whole message on hover, and Copy Reference on the right, which copies the path and the lines; the row above the editor has no language text; the Markdown file shows no language text | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## Links in the terminal (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 99 | In a shell run `echo https://github.com/igr/rad`; hold ⌘ and point at the link, then ⌘-click it; ⌘-click a link in Claude's or Codex's output | Holding ⌘ underlines the link; the click opens it in the default browser; a plain click does not open it | **Passed** (2026-12-02, `dist/RAD.app`, the owner: the ⌘-click opened the link) |

## Language messages in Browse's bottom bar (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 100 | Start RAD with a Java project whose JDT LS is not running; open a Java file in Browse and watch JDT LS start; then switch to Review | While JDT LS starts, the title bar shows no language text; Browse's bottom bar shows "Java (JDT LS) starting…", then its import messages (such as "Java (JDT LS) importing: …"), then "Java (JDT LS) ready"; a long message ends in "…" and Copy Reference stays in place | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## ⌘-click goes to the definition (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 101 | With JDT LS ready, ⌘-click a type name in a Java file; press ⌘[; ⌘-click a method call; ⌘-drag over some text; click a name without ⌘; ⌘-click a word in a Markdown file | The first ⌘-click opens the type's definition (several definitions: the list under the editor); ⌘[ goes back; the method call opens its method; the ⌘-drag only selects; a plain click only moves the text cursor; the Markdown ⌘-click only moves the text cursor | **Passed** (2026-12-02, `dist/RAD.app`, the owner: the ⌘-click went to the definition) |

## A failed project import (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 102 | Open a Java file of a Gradle project whose build cannot run in RAD's environment (for example one that needs repository credentials RAD does not have); wait for JDT LS; hover the bar's text; fix the build and click Restart | Browse's bottom bar shows "Java (JDT LS) failed: project import failed: <the build's error>", with Settings… and Restart, not "ready"; the hover shows the whole message; after the fix and Restart the bar ends at "ready" | **Passed** (2026-12-02 and 2026-12-03, `dist/RAD.app`, the owner's Gradle project): the bar shows the failed import without the repository credentials (2026-12-02); after the fix, Restart ends at "ready" (2026-12-03) |

## Details… and the bar's place (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 103 | In the Gradle project of #102 (import failed), click Details…, then Copy, then click outside the popup; open a Java file of a project that imports, press ⌘U on a name | The bar reads "Java (JDT LS) failed" with Details…, Settings… and Restart; Details… opens a popup above the bar with the whole Gradle error ("Project import failed:" and the chain), and Copy copies it; a click outside closes it; with ⌘U the References panel opens above the bar, and the bar stays at the bottom | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## The last commit's message (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 104 | In Review (Uncommitted) of a project with commits, type a few words in the message box, hover the clock button before Generate, click it, then press ⌘Z | The tooltip reads "Use the last commit's message"; the box shows the last commit's whole message, summary and body; ⌘Z brings the typed words back | **Passed** (2026-12-02, `dist/RAD.app`, the owner) |

## Update in Review (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 105 | In a scratch repository with a remote: on a feature branch, push a new commit to the base branch from another clone; in Review click Update; then make both change the same line and click Update; then click Update on the base branch | The first Update says "Pulled 1 commit into <base> from origin/<base>. Rebased feature onto <base>." and the Branch list shows only the feature's commits; on the conflict a dialog names the file and says RAD aborted the rebase, and the branch is as before; on the base branch Update says to use Pull | **Passed** in part (2026-12-02, `dist/RAD.app`, the owner ran Update on one of their branches; the conflict and base-branch cases are covered by the tests only) |

## Paths cut on the left (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 106 | In Review, make the change list narrow and select a file with a long path | The row and the header above the diff end with the file name; the "…" is at the start | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## Review's change tree (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 107 | In Review, Uncommitted, with changes in several folders of a Java project; click a folder row, then click it again; check a folder's checkbox; uncheck one file under it; turn View → Compact Folders off | Changes show under folder rows, folders first; a chain of single folders is one row; files show their letter and name; the click collapses the folder, the second expands it; the folder's checkbox checks all its files, and after one is unchecked it shows partly checked; without Compact Folders each folder has its own row | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## The branch in Review's top row (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 108 | In Review, look at the top row in Uncommitted, then in Branch commits; make the window narrow; hover the branch chip | After Branch commits a chip shows the checked-out branch in the Tree's branch color; in Branch commits the yellow base chip follows it; in a narrow window the branch name ends in "…"; the tooltip shows the whole name | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## Pictures in Browse (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 109 | In Browse, click a PNG, a JPEG and an animated GIF in the file tree; click an SVG icon, then Source and Image in the editor header; open an SVG from a Find in Project match; replace an open picture file on disk; use Copy Reference on a picture | Each picture shows centered, made smaller when it does not fit and never larger; its transparent parts show a light checkerboard in both themes; the GIF moves; the header shows the size (`1280 × 820 · 245 KB`) and no Definition or References; an SVG shows as a picture and Source shows its text, Image the picture again; the search match opens the SVG as text at the match; the replaced picture shows its new content; Copy Reference copies the file's path | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## Closing a Browse tab with its × (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 110 | In Browse, open three files; with the last tab active, click its ×; then make the last tab active and click the × of the first tab | The first click shows the tab before it, not "No file open"; the second closes the first tab and the active tab stays the same | **Passed** (2026-12-02, `dist/RAD.app`, looked at by the owner) |

## Tab keys in Browse (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 111 | In Browse, open four files, the first a picture; press ⌥1, ⌥3 and ⌥9 with the editor focused; show the picture tab and press ⌥2; click the file tree and press ⌥4; open Find in Project and press ⌥1 in its field | ⌥1 and ⌥3 show the first and third tab, ⌥9 does nothing; ⌥2 leaves the picture tab; ⌥4 works from the file tree; in the search field ⌥1 types its character (¡ on a US keyboard) and the tab stays | **Passed** for the tabs (2026-12-02, `dist/RAD.app`, looked at by the owner); the search field not checked |

## Edit mode in Browse (added 2026-12-02)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 112 | In Browse, open a text file and type; press ⌘E and type; press ⌘S; press ⌘E. Open a second file and press ⌘E there too, then show the first tab. Try ⌘E on a picture, a Git snapshot (Review → Open in Browse of HEAD) and a library source. Check both themes | The file is read-only until ⌘E: typing does nothing. After ⌘E the tab is green with white text and typing changes the text; a dot shows after the name. ⌘S writes the file (check with `cat`) and the dot goes; the tab stays green. ⌘E makes the tab normal and the text read-only. A green tab that is not shown is a paler green. The picture, the snapshot and the library source stay read-only, with a note | **Passed** (2026-12-03, `dist/RAD.app`, both themes): typing before ⌘E did nothing; after ⌘E the tab was green with white text and a dot; ⌘S wrote the file (`od -c`) and the dot went, the tab stayed green; ⌘Z after the save brought the dot back, ⌘⇧Z took it away; a hidden green tab was paler; saving `run.sh` kept mode `rwxr-xr-x`. The picture and an index snapshot stayed read-only with "Only a text file can be edited." and "A Git snapshot is read-only." The library source was not tried (it needs a language server); a unit test covers it |
| 113 | In edit mode, change a file, then do one of these; repeat for each: click the file tree; show another tab; press ⌘2 and ⌘1; open a new window (⌘N); press ⌘E; press ⌘W; close the project; press ⌘Q (Cancel if it asks about sessions). With unsaved changes press ⌘B, ⌘U and ⌘[, and click a row of the Outline. Change the file on disk (`echo x >> file`) while the tab has unsaved changes, then click the file tree. In a justfile, add a recipe and click its ▶ without saving. Make a file read-only (`chmod a-w`), change it in edit mode, click the file tree, then press ⌘W | Each action saves the file without a question: the dot goes, and `cat` shows the text. ⌘E leaves edit mode, ⌘W and closing the project close. The keys do not jump; a note says "Save “<name>” first (⌘S): RAD does not jump in unsaved text." The click in the Outline takes the focus, so it saves first and then jumps. The change on disk does not replace the unsaved text, and the header says "The file on disk changed. Saving replaces it."; the click saves the editor's text over it. The ▶ saves first, and the new recipe runs. The read-only file shows "Could not save <name>: …", keeps its dot, and ⌘W keeps the tab | **Passed** (2026-12-03, `dist/RAD.app`, dark theme): the tree click, another tab, ⌘2, ⌘N, ⌘E, ⌘W, closing the project and ⌘Q each saved without a question about the file (`cat`); ⌘E left edit mode; ⌘W closed the tab. ⌘B, ⌘U and ⌘[ showed the note and did not jump. The Outline click saved and jumped; after a change to a heading the Outline rows changed under the pointer, and that click did nothing. The change on disk kept the unsaved text with the warning, and the tree click saved over it. ▶ on the unsaved recipe saved the justfile first, and "just added" printed "added". The read-only file showed "Could not save locked.txt: Permission denied (os error 13)", kept its dot, and ⌘W kept the tab; after `chmod u+w`, ⌘W saved and closed it. Closing the project saved first, then asked only about its running terminal session. The first version, with Discard Changes questions, passed the same day |

## Origin branches in Review (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 114 | Removed (2026-12-04): the Origin panel is gone; #147–#149 check the Tree's Branches list and the fetch, #142 Checkout from the Tree | — | Removed |

## The Agent menu and OpenCode (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 115 | Open the Terminal menu. In the Terminal view, look at the start buttons in both themes. Click OpenCode. In Terminal → Agent Settings…, turn OpenCode off and Save, then turn it on and Save. Put `{"name": "OpenCode", "command": "opencode"}` in `shell_commands` and switch back to RAD | The Terminal menu has New Shell in Selected Project and Agent Settings…, and no Claude, Codex, OpenCode or Antigravity item of its own. The start buttons are Terminal, Claude, Codex, OpenCode, Antigravity, then the commands of `config.json`, the icons in one column. OpenCode has no arrow. Its icon is a light gray frame with a blue-gray block in its lower half; in the light theme the two colors change places. The click starts a session "OpenCode" that runs `opencode` in the project folder; the session row and the header show the same icon. Turning it off hides the OpenCode button, and `config.json` has `"enabled": false` under `agents.opencode`. Turning it on shows the button again. No second OpenCode button | **Passed** in part (2026-12-07, batch S34). The New Session page's buttons center each icon with its name, so the icons are not in one column (check text outdated: Terminal → New Session, no session row). Fixed on 2026-12-07; **passed** (2026-12-07, batch S39): the icons stand in one column in both themes |

## Tab and session keys (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 116 | In Browse, open three files; press ⌘⌥→ three times, then ⌘⌥← once, with the editor focused; click the file tree and press ⌘⌥→; put the caret in a line and press ⌘← and ⌘→. Open Find in Project and press ⌘⌥← in its field. In the Terminal view, start three sessions; with a terminal focused press ⌘⌥→ three times and ⌘⌥← once; click the Sessions list and press ⌘⌥→. Put a file in edit mode, change it, and press ⌘⌥→ | ⌘⌥→ shows the next tab and goes from the last to the first; ⌘⌥← the tab before; the keys work from the file tree and the search field too. ⌘← and ⌘→ still go to the start and the end of the line. ⌘⌥→ and ⌘⌥← select the session below and above, from the last to the first, with the terminal or the list focused, and nothing reaches the shell. The changed file is saved when its tab is left (the dot goes) | **Passed** (2026-12-07, batch S34) (check text outdated: RAD no longer takes ⌘⌥← and ⌘⌥→; tabs and sessions switch with ⇧⌘[ and ⇧⌘]) |

## More keys (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 117 | With three tabs in Browse and three sessions in the Terminal view, press ⇧⌘] three times and ⇧⌘[ once in each. In Browse press ⌘L, type `12:5` and Enter, then ⌘[; press ⌘L in a shell. In Review, check a file, type a message and press ⌘Enter; then press ⌘Enter with a blank message. In a terminal with output, press ⌘K. In Browse press ⌘= twice, look at Review, switch to another app and back, then press ⌘0. In a terminal press ⌘= and ⌘0 | ⇧⌘] and ⇧⌘[ show the next and the previous tab or session, round at the ends. ⌘L opens Go to Line; Enter puts the caret on line 12, column 5, and ⌘[ goes back; in the shell ⌘L does not open it. ⌘Enter commits as the Commit button does; with a blank message nothing happens. ⌘K clears the terminal. ⌘= makes the code font bigger in Browse and Review, and it stays so after the switch; ⌘0 gives back its size. In a terminal, ⌘= and ⌘0 change only that session's font | **Failed** in one part (2026-12-07, batch S34). ⌘= and ⌘0 in a terminal change that session's font, but also Browse's code font. The rest passed (check text outdated: ⌘[ does nothing, Back is gone; a second window stood in for the switch to another app). Fixed on 2026-12-07; **passed** (2026-12-07, batch S39): ⌘= and ⌘0 in a terminal leave the code font and `config.json` as they were |

## Recent files, ⌘B on a declaration, ⌘↓ in Review (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 118 | In Browse show A.java, then B.java, then C.java. Press ⌘K, then Enter. Press ⌘K and type a name. Put the caret on the name of a method declaration and press ⌘B; then ⌘-click the same name. In Review select a changed file, click a line number in the diff and press ⌘↓. Select another file and press ⌘↓ with no picked line. Type in the commit message and press ⌘↓ | ⌘K lists B.java, then A.java, and not C.java; Enter shows B.java. With a name, the list is the usual search. ⌘B and ⌘-click on the declaration list the method's references. ⌘↓ opens the file in Browse at the picked line, then opens the other file. In the commit message, ⌘↓ moves the caret to the end of the text | **Passed** (2026-12-07, batch S35) |
| 119 | In Browse copy a reference with Copy Reference (⌥⌘C) from a selection of lines. Show another file, press ⌘K, paste and press Enter, then ⌘[. Then press ⌘K, type a file name with `:12:5` and press Enter. Press ⌘K, paste an absolute path of a project file with `:3` and press Enter | The pasted reference opens its file with the caret on the first copied line; ⌘[ goes back. `:12:5` puts the caret on line 12, column 5. The absolute path opens the file at line 3 | **Passed** in part (2026-12-07, batch S35). Go to File with `file:line:column` and with an absolute path; the Copy Reference and paste steps were not run (no clipboard in these runs) (check text outdated: ⌘[) |

## Esc in Find in Project; Find in Project, Definition and References as toggles (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 120 | In Browse press ⌘⇧F, type a query and press Enter, then Esc. Press ⌘⇧F, click Aa, press Esc. Press ⌘⇧F and click the X. After each, press ↓. Click Find in Project… twice, then press ⌘⇧F twice | Esc closes Find in Project and shows the file tree, as the X does; the next ⌘⇧F shows the query and its results again. After the Aa click, Esc closes it too. After Esc and after the X, ↓ moves the editor's caret. Find in Project… is filled while the panel shows, as Outline is; the second click closes the panel. ⌘⇧F twice keeps the panel open with the caret in its field | **Passed** (2026-12-07, batch S35) |
| 121 | In a Java file put the caret on a method name. Click References, then References again. Click References and click it again while it says "working…"; wait. Put the caret in a comment and click Definition, then click References. Press ⌘U twice. Look at the buttons in the dark theme | The button of the open list is filled, as Outline is; the second click closes the list, and a list that was still working does not come back. With Definition's list ("No results."), Definition is filled; the References click fills References, and Definition is plain again. ⌘U twice keeps the list open | **Passed** (2026-12-07, batch S35) (check text outdated: the Definition button hides instead of turning plain) |

## Resizable list in the Terminal view (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 122 | Removed (2026-12-07): the Terminal view has no list of sessions any more; #199–#204 check its tab row | — | Removed |

## Command palette on Shift twice (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 123 | In Browse with the editor focused, tap Shift twice quickly. Type "tab" and press Enter. Open the palette in Review and in the Terminal view, there also with the terminal focused. In a terminal type `AB` fast with Shift for each letter, then `Hello World`. In the palette type text, press Esc, then Esc again | The palette opens with the Browse commands under their menus (File, Edit, View, Navigate, …), each with its key, for example Go to Line… ⌘L. Compact Folders and the current theme have a check mark. "tab" leaves Close Tab, Previous Tab and Next Tab; Enter runs the selected one in the editor. Review lists Toggle Tree ⌘T and Toggle Origin but not Go to Line…; the Terminal view lists Previous Session and Next Session but not Toggle Tree. The terminal hides while the palette is open, and the chosen command runs after the palette closes. Typing capitals does not open the palette. The first Esc clears the text, the second closes the palette, and the focus goes back to where it was | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |
| 124 | In Browse with two tabs use Navigate → Next Tab and Previous Tab. In the Terminal view with two sessions use Terminal → Next Session and Previous Session. Open these menus in the other views | The tab and session items select the next and the previous tab or session, as ⌘⌥→ and ⌘⌥← do. The items are dimmed in the views where they do nothing | **Passed** (2026-12-07, batch S34) (check text outdated: "as ⇧⌘] and ⇧⌘[ do") |

## A picture of the terminal under menus and dialogs (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 125 | In the Terminal view run `ls -la` in a session. Open the Project menu in the title bar, then close it with Esc. Right-click a project in the Projects bar. Tap Shift twice (the palette), then close it. Run `sleep 2; echo done`, open the Project menu at once and keep it open 3 s, then close it. Start a new session and open the Project menu before it shows its prompt | While each menu or dialog is open, the terminal's area shows the terminal as it was, at the same size and sharpness, with the menu over it; there is no empty area, flicker or flash of another size (the part of a menu or dialog over the terminal may come one frame after the rest). After closing, the live terminal is back with the caret. "done" shows only after the menu closes. With no frame yet, the area is empty, as before | **Failed** (2026-12-03, `dist/RAD.app`, the owner): the swap still flickers sometimes, less often than before `c6b798c`. Replaced by #127: RAD no longer hides the terminal |

## Review's bottom bar under the diff (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 126 | Open Review, then Browse, with the Projects bar shown. In Review open the Tree, then Origin, then close it. Drag the edge between the list and the diff | Review's bottom bar starts at the list's right edge, as Browse's starts at the file tree's. The list and its commit box reach the window's bottom. With the Tree or Origin open, the bar ends at that panel, as Browse's ends at the outline. The bar keeps its height and buttons, and follows the edge during the drag | **Passed** (2026-12-03, `dist/RAD.app`, looked at by the owner) |

## Menus and dialogs over the live terminal (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 127 | In the Terminal view open the Project menu, right-click a project in the Projects bar and tap Shift twice. Run `sleep 2; echo done` and open a menu at once. In a terminal type, select text with the mouse, scroll, ⌘-click a link and right-click. Resize the window, drag the edge of the session list, switch sessions and views, and start and close sessions. Switch between the light and the dark theme | Each menu and dialog draws over the terminal, with no flicker; "done" shows under the open menu. Typing, selection, scrolling, links and right-click work as before. The terminal follows every resize and switch, without black edges | **Passed** (2026-12-03, `dist/RAD.app`, the owner) |

## Terminate in RAD's dialog (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 128 | In the Terminal view run `sleep 100` in a session. Click Terminate in the header, then Cancel. Press ⌘W, then click Terminate. Right-click a session in the Sessions list and choose Rename | Terminate and ⌘W ask in RAD's dialog, not in a macOS alert, and the terminal stays visible under it. Cancel keeps the session; Terminate stops it and shows another session. The right-click menu is RAD's menu, and Rename turns the name in the header into a text field | **Passed** (2026-12-03, `dist/RAD.app`, the owner) |

## Origin's branches newest first (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 129 | Removed (2026-12-04): the Origin panel is gone; #147 checks the order in the Tree's branch picker | — | Removed |

## No branch name in Review's sidebar (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 130 | Open Review for a project, and for a project with a linked worktree | The folder rows in the left sidebar show the folder icon, the name and, for a linked worktree, "linked worktree", but no branch name. The branch chip in the top row still shows the checked-out branch | **Passed** (2026-12-03, `dist/RAD.app`, the owner) |

## Cleanup after the review (added 2026-12-03)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 131 | In the Terminal view scroll a long output, resize the window and switch sessions. Tap Shift twice and run a command from the palette. With a Retina and a 1x display, move the window between them | Scrolling, resizing and switching work as before. The palette runs the command in the view that had focus. The terminal keeps its size on both displays | **Passed** (2026-12-03, `dist/RAD.app`, the owner) |

## Markdown Preview and Copy Path (added 2026-12-04)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 132 | In Browse open `README.md` and a file named like `Readme.MD`, with a picture from the same folder, one from a subfolder (`img/a b.png` written as `img/a%20b.png`) and one from the web. Click Preview, scroll, select text, then click Preview again. Click Preview, then press ⌘F; click Preview, then click an outline item; click Preview, then press ⌘E. Switch between the light and the dark theme. Open a Java file, a Rust file, a `.txt` file and a picture, and right-click in each editor; press ⌘O on the `.txt` file and look at View. Close all tabs. Look at the bar under the editor and the Edit menu | Preview is in the top row before Outline, only for a Markdown file. It shows headings, lists, tables, code blocks and links formatted, in place of the text, with both pictures from disk; the web picture does not show. It scrolls, and its text can be selected. Preview again, ⌘F, the outline item and ⌘E show the text. The preview follows the theme. The Outline button and the outline show for the Java, Rust and Markdown files, not for the `.txt` file, the picture or no open file; there ⌘O does nothing and View → Toggle Outline is off. A Markdown file has no Definition and References buttons, and its right-click menu has no Go to Definition and Find References; a Java file and a Rust file have both. The bar's button, Edit and the right-click menu say Copy Path | **Passed** (2026-12-04, `dist/RAD.app`, the owner; pictures show small, in the line) |

## Shift+Enter in the terminal (added 2026-12-04)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 133 | Start Claude in the Terminal view. Type a word, press Shift+Enter, type a second word, press Enter. In a Terminal session (shell) press Tab after `cd ` and Enter after `ls`; in Claude press Shift+Tab, Esc and Backspace | Shift+Enter starts a new line in Claude's prompt, as in Ghostty; Enter sends both lines. Tab completes in the shell, Enter runs `ls`, Shift+Tab changes Claude's mode, Esc and Backspace work as before | **Passed** (2026-12-04, `dist/RAD.app`, the owner) |

## TypeScript and Rust servers, Language Settings per language, more colors (added 2026-12-04)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 134 | Install TypeScript 7 (`npm install -g typescript`) and rust-analyzer (`rustup component add rust-analyzer`). Open Language → Language Settings…. In Browse open RAD's own `src/language/mod.rs`, ⌘-click a function call, then click References. ⌘-click `Vec::new`, then a name in the standard library file. In edit mode (⌘E) type `fn x(` in a Rust file, wait two seconds, then undo it. In a TypeScript project, ⌘-click an imported function in a `.ts`, a `.tsx` and a `.js` file. ⌘-click `console.log`, then a name in `lib.dom.d.ts`. Let Claude add a function to a `.ts` file that is not open, and a call to it in an open one; ⌘-click the call. Open a `.py`, `.go`, `.swift`, `.c`, `.cpp`, `.html`, `.css`, `.sql`, `.diff` and `.astro` file and a `Makefile`. Set the TypeScript executable to a missing path, then open a Rust project on a toolchain without the rust-analyzer component | The dialog shows the groups Java, Kotlin, TypeScript and Rust, each with its fields and notes. The bar under the editor shows "rust-analyzer · rad (Cargo)" and "TypeScript 7 · <folder> (Node)" when they are ready. Definition, References and ⌘-click go to the right places, also to the function that Claude added. In the standard library and in `lib.dom.d.ts`, ⌘-click goes on, and the bar shows the project's server. The Rust error in edit mode keeps the bar on ready. The files of the other languages have syntax colors. The missing path shows "was not found"; the toolchain without the component shows the hint `rustup component add rust-analyzer` | **Passed** (2026-12-04, `dist/RAD.app`, the owner) |
| 135 | In Browse open a Markdown file, press ⇧⌘V, then ⇧⌘V again. Open an SVG file and press ⇧⌘V twice. Open a Rust file, look at View → Toggle Preview and press ⇧⌘V. Hover over the Preview button. With the Markdown file open, tap Shift twice | ⇧⌘V switches the Markdown file between its preview and its text, and the SVG file between its picture and its source. For the Rust file, View → Toggle Preview is off and ⇧⌘V does nothing. The tooltips of Preview, Image and Source name ⇧⌘V. The command palette lists Toggle Preview | **Passed** (2026-12-04, `dist/RAD.app`, the owner) |
| 136 | In Browse open a Rust file, press ⌘F, type a word that occurs several times and press Enter, ⇧Enter, ⌘G and ⇧⌘G. Click in the text and press ⌘G and ⇧⌘G. Press Esc in the find field, then ⌘G. Select another word in the text and press ⌘G. Open a Markdown file, click Preview and press ⌘G. Look at the Edit menu and tap Shift twice | Enter and ⌘G go to the next match, ⇧Enter and ⇧⌘G to the one before; after the last match comes the first. ⌘G and ⇧⌘G also work while the text has the focus. After Esc, ⌘G opens the find bar with the same word and goes to the next match. With a selected word, ⌘G searches for that word. In the preview, ⌘G shows the text. Edit lists Find Next (⌘G) and Find Previous (⇧⌘G) after Find in File, and the command palette lists both | **Passed** (2026-12-04, `dist/RAD.app`, the owner) |
| 137 | In the Terminal view start a Terminal session for RAD's own project and run `printf '%s\n' src/app/mod.rs:705 src/terminal/panel.rs:3:5 ./README.md ~/Downloads src/nope.rs:3 https://example.com`. Hold ⌘ and move the mouse over the lines, then ⌘-click each line; go back to the Terminal view after each. Click a line without ⌘. Run `cd src` and ⌘-click `src/app/mod.rs:705` again. In a Claude session, ask where `fn open_clicked_path` is, and ⌘-click the path in the answer | While ⌘ is held, the path under the mouse is underlined. `src/app/mod.rs:705` opens in Browse at line 705, `src/terminal/panel.rs:3:5` at line 3, column 5, and `./README.md` at its top. `~/Downloads` opens in Finder. `src/nope.rs:3` shows the note "src/nope.rs:3 was not found." The web link opens in the browser. A click without ⌘ selects text as before. After `cd src` the path still opens. Claude's path opens in Browse at its line | **Failed** (2026-12-07, batch S34). While ⌘ was held the path under the mouse was underlined. `src/app/mod.rs:705` and `src/terminal/panel.rs:3:5` opened in Browse at their places. `./README.md` opened in Marked, not in Browse (see the run of 2026-12-07). The batch stopped there, so the other steps were not run. Fixed on 2026-12-07; **passed** in part (2026-12-07, batch S38). `./README.md` opened in Browse at its top. `src/nope.rs:3` gave its note, and a click without ⌘ opened nothing. After `cd src` the path still opened, but only after the pointer moved (see the night run). `~/Downloads` opened in Finder. The web link went to the default browser, here a browser chooser that waited for a choice. The selection by drag and the Claude part were not run |
| 138 | In Review, with a test project that has `origin`, change a tracked file and do not commit it. Click New Branch… in the bottom row and click Create Branch with an empty name. Type `two words` and press Enter. Click New Branch… again and type the name of a branch that exists. Click New Branch… again, type `try/new-branch` and press Enter. Click Push. Delete the branch afterwards in the Terminal | With an empty name the dialog stays open. `two words` shows "New Branch failed in …" with "\"two words\" is not a valid branch name.", and an existing name shows "A branch named … already exists." With `try/new-branch`, the button says Creating… while Git runs, then a note says "…: Created try/new-branch and switched to it." Review shows try/new-branch, and the changed file is still changed. Push sends it to `origin/try/new-branch` | **Passed** (2026-12-08, batch S37) |
| 139 | Choose RAD → About RAD. Move the mouse over igr.github.io/rad under the version, then click it | The link is underlined in the link color and changes color under the mouse. The click opens <https://igr.github.io/rad/> in the default browser | **Passed** (2026-12-08, batch S41). The click handed the link to the default browser, here a browser chooser (Choosy) that waited for a choice, so no page opened |
| 140 | Look at the project chooser in the title bar in Browse, Review and Terminal, and hover over it. Open three projects. In Browse click in the editor and press ⇧⌘P, press ↓ and Enter. Press ⇧⌘P in Review, then Esc. In the Terminal view, in a running shell, press ⇧⌘P and pick a project with the mouse. Press ⇧⌘P twice. Click the chooser, then click it again. Look at the View menu and tap Shift twice. Close all projects and press ⇧⌘P | The chooser shows a folder icon (the one the Projects bar shows before each project), the project's name and a caret, without the word "Project:". Its tooltip says Select Project (⇧⌘P). ⇧⌘P opens the same menu as a click, under the chooser, in all three views and also while the terminal has focus; ↓ and Enter pick a project; Esc closes the menu; after the menu closes, typing goes to the view again. A second ⇧⌘P leaves the menu open. A second click closes it. View lists Select Project… (⇧⌘P) after Toggle Projects, and the command palette lists it. With no project, ⇧⌘P does nothing | **Passed** (2026-12-07, batch S35) |
| 141 | In Review open the Tree (⌘T) for a project with `origin`, after a fetch. Look at the newest commits, in the light and the dark theme. Make a local commit and look again. Click a commit that has an origin name and look at Refs above its files. Look for a branch that only origin has, such as a pull request branch, in the Tree | Origin's branches, such as `origin/main`, show as outlined badges on their commits, after the local branches and before the tags, as high as the other badges and readable in both themes. After the local commit, `main` moves up and `origin/main` stays on the older commit. Refs lists the origin names too. A branch that only origin has gets no commits in the Tree's first view (HEAD and local branches). `origin/HEAD` does not show | **Passed** (2026-12-08, batch S37) |
| 142 | In Review, for a project with `origin`, make a tag on an older commit in the Terminal (`git tag try-tag HEAD~2`) and open the Tree (⌘T). Right-click the commit of the checked-out branch, a commit with `main` and `origin/main`, the tagged commit, and a commit without names. Click the tagged commit and look under Refs. Right-click it and choose Checkout Tag try-tag. Right-click the commit of the branch you were on and choose its Checkout. Change a tracked file, right-click a commit with another branch and choose its Checkout. Undo the change and delete the tag afterwards | Each menu starts with "Checkout <branch>" per branch and "Checkout Tag <tag>" per tag, then a line, then Use as Base and Copy Commit Id. The checked-out branch has no Checkout item, `main` with `origin/main` gives one "Checkout main", and a commit without names shows only Use as Base and Copy Commit Id. Under Refs the names are badges one after another, with no Checkout buttons. While the tag's Checkout runs, the menu's Checkout items are off. Then a note says "…: Checked out tag try-tag. HEAD is detached." and HEAD moves to that commit. Checkout of the branch says "Switched to …". With the changed file, a popup "Checkout failed in …" says the branch (or HEAD) has uncommitted changes, and nothing is checked out | **Passed** (2026-12-08, batch S37). Check text outdated: each menu also has Copy Message |
| 143 | In Review open the Tree (⌘T) and click a commit whose message has several lines. Drag over part of the message, from the middle of one line into the next. Press ⌘C and paste in the Terminal view. Type a letter while the text is selected. Click the commit message box in Uncommitted mode first, go back to the commit, select a word of its message and press ⌘C again. Look at it in the light and the dark theme, then click another commit | The drag marks the text in the selection color, and the paste is exactly the marked text. Typing changes nothing. ⌘C also copies the marked text after the commit message box had focus. The message has the normal text color and size in both themes. Another commit shows its own message, with nothing marked | **Passed** in part (2026-12-08, batch S37). ⌘C and the paste were not run (no clipboard) |
| 144 | In a test project make commits whose messages have 3, 7 and 30 lines (`git commit --allow-empty -F <file>`). In Review open the Tree (⌘T) and click each. On the 30-line one click "Show 24 more lines", scroll the block, then click Show less. Select text of the folded and of the whole message and press ⌘C. Click another long commit. Look at the block in the light and the dark theme, also on a commit with a tag | A light tint and a thick line under the block set it apart from the files in both themes; tag badges stay readable on it. The 3- and 7-line messages show whole, without a button. The 30-line message shows its first 6 lines and "Show 24 more lines" with a down arrow; a click shows all of it and "Show less" with an up arrow, which stays at the bottom of the block while the block scrolls. Show less folds it again. ⌘C copies the selected text in both states. Another commit starts folded | **Passed** in part (2026-12-08, batch S37). ⌘C was not run (no clipboard) |
| 145 | In Review open the Tree (⌘T) and click a commit with a branch and a tag. Look at the order of the fields. Hover over × in the top right corner of the block and click it. Click the same commit in the Tree, click × again, then click another commit. On a commit with a long author name and a message of 30 lines, click "Show 24 more lines" and scroll the block. Look in the light and the dark theme | Commit Hash comes after Committer Date and before Refs. × (tooltip "Close the commit's details") closes the whole block, and the files get the room. A click on the same commit opens the block again; another commit opens with its block. While the block scrolls, × stays in the corner and no text runs under it. × shows in both themes | **Passed** (2026-12-08, batch S37) |
| 146 | In Review open the Tree (⌘T) and look at its top. Click the first commit. Scroll the Tree down and up | A small gap (6 px) is above the first commit, also around its selection color. The gap scrolls away with the list and comes back at the top | **Passed** (2026-12-08, batch S37) |

## Branch picker in the Tree (added 2026-12-04)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 147 | In Review, for a project with `origin` and several branches, close the Tree and click Branches in the top row. Type part of a branch name, then clear it. Pick a local branch with a click. Click Branches and pick a branch that only origin has (such as a pull request branch) with ↓ and Enter. Click Branches and press Esc. Click Branches, then Tree, then press ⌘T. Click Branches twice. Click Branches and pick HEAD and local branches | Branches (branch icon), then Tree (graph icon), are side by side. Branches is on, Tree is off, and the panel opens on the list in place of the graph, under a line that shows HEAD and local branches, with the cursor on what the Tree shows: that row first, with only HEAD in a pill of the HEAD badge's colors, with the age and subject of HEAD's commit, then the Local and Origin groups, each newest first, their names on a tint; the rows fill the width, with the age at the right, and what the Tree shows has a check; a row has the name, the age and the subject, all rows have the same height and none overlap, and the checked-out branch has the branch badge's colors. Typing goes into the search field, which keeps only the matching names. Each pick goes back to the graph (Tree on, Branches off), which shows only that branch's commits, from the top, and the line shows `main` or `origin/<name>`. Esc goes back to the graph without a change. Tree switches from the list to the graph, and ⌘T then closes the panel; the second click on Branches closes it too. HEAD and local branches brings back the first view | **Failed** (2026-12-08, batch S37). With the Tree closed, Branches opens the list, but the search field does not get the focus, so typed letters go nowhere; after a click in the field the search works. When the graph shows, Branches gives the field the focus. The rest passed. Fixed on 2026-12-08: **passed** (2026-12-08, batch S41), also on the first open after a start and after a restart, and with the cursor on the pick after a new branch moved its row |
| 148 | Open the Tree (⌘T) and watch the line. Press ⌘R. In a test project set a wrong origin URL (`git remote set-url origin /nowhere`) and press ⌘R. Click Branches, type a few letters, and press ⌘R while the list shows | "Fetching…" shows on the line while each fetch runs. The failed fetch shows its reason on the line, and the whole text in a tooltip; the lists and the graph stay. In the list the typed letters stay, and the rows keep matching them | **Passed** (2026-12-08, batch S37). A test fetch takes less than a second, so a wrapper made origin's upload-pack wait 4 s. The list step **passed** again after the fix of #147 (2026-12-08, batch S41) |
| 149 | Pick a branch that only origin has. Delete it on origin from another clone (`git push origin --delete <branch>`). Press ⌘R in RAD | After the fetch the line says HEAD and local branches again and the Tree shows HEAD and the local branches. No error stays on the line or in the Tree | **Passed** (2026-12-08, batch S37) |
| 150 | Pick a branch in project A, select project B, then A again. Quit RAD and open it again. Look at Review's top row and the View menu. Open the Tree in a project without `origin` | Each project keeps its own pick while RAD runs; after the restart the Tree shows HEAD and the local branches. The top row has no Origin button and View has no Toggle Origin. Without `origin` the branch list has no Origin group and the line shows no fetch error | **Passed** (2026-12-08, batch S37) |
| 151 | In the Tree click a commit that has a branch badge. Then pick an origin branch that does not have that commit | The commit's details still show its ref names | **Passed** (2026-12-08, batch S37) |
| 152 | In the Projects bar unfold a group that has projects, with a project outside any group too | Each project of the group starts where the group's name starts, right of the group's icon. A project outside any group starts at the left edge, as before | **Passed** (2026-12-07, batch S35) |

## GitHub links, ahead and behind counts, Reveal in Finder (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 153 | In Review, on a branch that tracks `origin/<branch>`, make 2 commits. Then push a commit to that branch from another clone and press ⌘R (the Tree fetches) | Push reads "Push ↑2" and Pull reads "Pull ↓1". After Pull and Push both read "Pull" and "Push" again. While one runs, its button says "Pulling…" or "Pushing…" | **Passed** (2026-12-05, batch S5): "Pull ↓1" and "Push ↑2", "Pulling…" and "Pushing…" while they ran, then "Pull" and "Push". The setup fetched, not ⌘R |
| 154 | In a project whose `origin` is on GitHub, check out a new branch, push it, and look at the bottom row. Click Pull Request. Then check out `main`, and open a project whose `origin` is not on GitHub | Pull Request shows before Force Push once the branch has its upstream on `origin`, and opens GitHub's "Open a pull request" page for that branch. On `main`, on a branch without an upstream, and in the other project it does not show | **Partly** (2026-12-05, batch S5): Pull Request shows before Force Push on the pushed branch, with its tooltip; it does not show on `main` or in a project whose `origin` is not on GitHub. Not done: the click (it opens the browser) and the push of a new branch (the setup made it) |
| 155 | In the Tree right-click a pushed commit, then click Open on GitHub. Do the same in a project whose `origin` is not on GitHub | The browser opens the commit's page on GitHub. In the other project the menu has no Open on GitHub | **Partly** (2026-12-05, batch S5): the commit menu ends with Open on GitHub in the GitHub project and has none in the other. Not done: the click |
| 156 | Right-click a file and a folder in Browse's file tree, a changed file and a deleted file in Review's list, and a project in the Projects bar. Click Reveal in Finder, then Copy Path and paste each into a terminal | Each menu has Reveal in Finder and Copy Path. Finder opens with the file, folder or project folder selected. Copy Path pastes `src/app/mod.rs` (Browse and Review, from the project and repository folders) and the full folder path (a project). For the deleted file, Reveal in Finder is off | **Partly** (2026-12-05, batch S5): each menu has Reveal in Finder and Copy Path, and Reveal in Finder is off for the deleted file. Copy Path pasted `src/a.txt`, `docs/manual.pdf` and the project's full path. Not done: the Reveal in Finder clicks, and Copy Path of a folder and of the deleted file |

## Line counts, Copy Message, Open with Default App, New Shell (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 157 | In Review, change a file (add 3 lines, delete 1), stage another changed file, add an untracked file and a PNG. Switch to Branch commits, then click a commit in the Tree | Each changed file shows "+3 −1" style counts at the right of its row, green then red; a count of 0 does not show. The untracked file and the PNG show none. Branch commits and a commit's files show their counts too | **Passed** (2026-12-05, batch S5): the counts in Uncommitted, Branch commits and a commit's files. The narrow list: see #163 |
| 158 | In the Tree right-click a commit with a message of several lines, click Copy Message and paste into a terminal | The whole message pastes, subject and body | **Passed** (2026-12-05, batch S5): the subject, an empty line and both body lines |
| 159 | In Browse's file tree right-click a PDF, an image and a folder | The PDF and the image have Open with Default App, which opens them in Preview (or their default app). A folder has no Open with Default App | **Partly** (2026-12-05, batch S5): the PDF and the PNG have Open with Default App, a line, Reveal in Finder and Copy Path; the folder has no Open with Default App. Not done: the click |
| 160 | In the Projects bar right-click a project open in this window, then a closed project, then (with two windows) a project open in the other window. Click New Shell in the first two | New Shell starts a shell in the Terminal view in that project; the closed project opens and is selected first. The project of the other window has Show Window and no New Shell | **Partly** (2026-12-05, batch S5): New Shell started a shell in the Terminal view, in an open project and in a closed one, which opened and was selected first. Not done: the part with two windows |

## Fixes from the run of 2026-12-05 (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 161 | In a project whose `origin` is on GitHub, with commits to pull and to push, open the Tree in a 1280 px window, then in a 720 px window, and look at Review's bottom row. Hover a button that shows only its icon | No button is cut. Buttons that do not fit show only their icon: New Branch… first, then Update, Pull Request, Force Push, Pull and Push. Pull and Push keep "↓1" and "↑2". The tooltips show | **Passed** (2026-12-05, batch S6): at 1280 px New Branch, Update and Pull Request showed only their icons (in the other project only New Branch); at 720 px all, with "↓1" and "↑2" |
| 162 | Quit RAD in Review and start it again. Press ⌘T. Click a project row in the Projects bar and press ⌘T | ⌘T opens or closes the Tree each time; no shell starts | **Passed** (2026-12-05, batches S6 and S7) |
| 163 | In a 720 px window with the Tree open (Review's list is 160 px), look at the line counts in the list | A row shows its counts whole or not at all, never "+2" without its "−1" | **Passed** (2026-12-05, batch S7): b.txt and a.txt show none, gone.txt shows "−1" |

## Review menu (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 164 | Open the Review menu in Browse, then in Review (Uncommitted, no file checked), after you check a file and type a message, and while a Pull runs. Choose Branch Commits, Uncommitted, Toggle Tree, Toggle Split Diff, Commit, Pull and New Branch… | In Browse all items are grey. In Review the modes, Toggle Tree and Toggle Split Diff are on, and Open in Browse while a file is selected; Commit is on only with a checked file and a message; the Git commands are grey while one runs; Create Pull Request on GitHub shows on only when the Pull Request button shows. Each item does what its button does. View has no Toggle Tree or Toggle Split Diff | **Passed** (2026-12-05, batches S8 and S9): every state as expected, read with the menu open; a Pull ran 15 s, and the Git items were off meanwhile |

## Right-click menu order and button icons (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 165 | Right-click a file, then a folder, in Browse's file tree. In Review, right-click the selected file, another file and a deleted file in the list; choose Open in Browse for the other file. Look at the buttons over the diff, then click Split | Browse: Copy Path, a separator, Reveal in Finder, Open with Default App; the folder has no Open with Default App. Review: Copy Path, a separator, Open in Browse, which is off for the deleted file. Open in Browse selects the file and shows it in Browse. Open in Browse has a file icon; Split has a two-column icon, and after the click Unified has a two-row icon | **Passed** (2026-12-05, batch S10): both menus in that order, Open in Browse grey for gone.txt, new.txt opened in Browse and was selected in Review; the icons as expected |
| 166 | In the Projects bar right-click an open project, then a closed one. In Browse right-click a file and a folder in the file tree | The project menu starts with Copy Path, a separator, Reveal in Finder and a separator; then Close (open project) or Open and Open in New Window (closed project), New Shell, Move to Group ▸, a separator, Remove…. Browse's menus are as in #165 | **Passed** (2026-12-05, batch S11): both project menus and both Browse menus in that order |

## Definition button (added 2026-12-05)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 167 | In a Rust file with a ready server, put the caret on a keyword, on a function's declaration, on a call of it, on a call of a function in another file, and on an empty line; wait a second each time. Click Definition on the call into the other file | Definition shows only on the two calls; References always shows. Definition opens the other file at the declaration, and there the button is gone | **Passed** (2026-12-05, batch S13): Definition showed on the calls of `helper` and `double`, not on `mod`, on `helper`'s declaration or on the empty line; References always showed. Definition opened util.rs with `double` selected and no Definition button; Back returned to main.rs, with the button |

## Bottom bars under the side panels (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 168 | In Browse, open a file that has an outline (a YAML file, say) with the outline shown, then hide and show the outline. In Review, open and close the Tree. Drag the edges of the file tree, the outline, the list and the Tree | The outline and the Tree end above the bottom bar, which runs to the right edge of the window. Opening the Tree does not change Review's bottom row. The drags resize the panels as before, and the bottom bar follows the left panel's edge | **Passed** (2026-12-06, batch S14): the outline and the Tree end at the bar's top border, which runs to the window's right edge; Review's bottom row is the same, pixel for pixel, with the Tree open and closed; after the drags the saved widths match the panels |

## One-pixel lines (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 169 | In Browse (also with Find in Project open) and in Review (with and without the Tree), look at the lines between the panels, under the diff and its header, and at the window's right edge | Every line is 1 px. Review's diff has no line at the window's right edge | **Passed** (2026-12-06, batch S15): one line pixel at each divider and each bottom line, none at the right edge; the corners meet cleanly |
| 172 | In the Terminal view, look at the line between the session list and the terminal, with no session and with a running shell | The line is 1 px, as at Review's list | **Passed** (2026-12-06, batch S18): one line pixel at x 450 from top to bottom, with and without a session; batch S17 had two (x 449 and 450) |

## The first diff (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 170 | Start RAD, show Review and click a changed file; then do not move the pointer. Open the Tree, close it, drag the list's edge, and make the window narrower and wider | Each time, the colored rows of the changed lines reach the diff's right edge at once, without other input | **Passed** (2026-12-06, batch S16): the rows ended at x 1279 (no Tree), 919 (Tree open), 1279 (Tree closed) and 1099 (window 1100 wide); on the old build the first diff's rows ended at x 640 |

## Commands in the bottom bars (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 171 | In Review, look at the top row and the bottom row; click Refresh; make the window narrow. In the Terminal view, start a shell, rename it, then terminate it; start one more that ends, and use Start Again and Close | Review's top row has no Refresh. The bottom row starts with Refresh, then Pull, Update and New Branch…; Refresh reloads and fetches, and gives up its label first. The Terminal view's bottom bar has Rename and Terminate for a running session, and Start Again, Rename and Close for an ended one; Terminate asks first; the header has no buttons | **Passed** (2026-12-06, batch S17): Review's top row has no Refresh; the bottom row reads Refresh, Pull, Update, New Branch… and Force Push, Push; Refresh's fetch wrote FETCH_HEAD a second after the click; narrower windows dropped the labels of Refresh (1000 px), New Branch… (950), Update (850) and Force Push (800). The Terminal bar showed Rename and Terminate, then Start Again, Rename and Close after the session ended; Terminate asked first; Close did not |

## The Terminal view's list (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 173 | Show the Terminal view with a project selected | The list starts with the start buttons (Terminal, Claude, Codex, OpenCode); no "New in <project>" line is above them; Sessions follows | **Passed** (2026-12-06, check S19): the Terminal button is at the top of the list, then Claude, Codex, OpenCode, Sessions and "No sessions yet" |

## The commit box (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 174 | Show Review in Uncommitted mode, with the list at its usual width and at its narrowest (160 px) | The clock button and Generate are above the message box; Stage and Commit are under it, at the right, on one line (in the narrowest list Commit may go to a second line) | **Passed** (2026-12-06, check S20): at 260 px the clock button and Generate are above the box and Stage and Commit share one line under it; at 160 px Commit is on a second line |

## Shorter headers (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 175 | In the Terminal view, start a shell and a command session, and look at the line above the terminal | It shows the icon, the project and session name ("work — fish"), the folder ("~/work") and Running or Exited; no shell path (such as `/opt/homebrew/bin/fish`) and no command | **Passed** (2026-12-06, check S22): "work — fish ~/work Running" for the shell and "work — Ends in 4 s ~/work Exited" for a command session that ended |
| 176 | In Browse, open a file that has an outline | The outline's header shows only OUTLINE, without the word "structure" | **Passed** (2026-12-06, check S22): `app.yaml`'s outline has OUTLINE alone in its header |

## Details… popup and the rename dialog (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 177 | In Browse, open a file whose language server fails (for example a TypeScript file whose TypeScript command does not exist). Click Details…, then Restart; open it again and click Settings… | The bar shows the server and "failed" and only Details…, with an alert icon. The popup has the whole error, then Copy, Settings… and Restart, each with an icon. Restart closes the popup and starts the server again; Settings… closes the popup and opens Language Settings | **Passed** (2026-12-06, checks S23 and S24): the bar read "TypeScript 7 failed" and Details…; the popup showed the error and the three buttons with icons; Restart closed it and the bar read "TypeScript 7 starting…", then failed again after 4 s; Settings… closed it and opened Language Settings; Escape closed that |
| 178 | In the Terminal view, click Rename for an ended command session and for a running shell; double-click a session in the list | A "Rename Session" dialog opens with the session's name selected, and no field opens in the header. A new name and Return renames the session in the header and the list; Cancel keeps the name and gives the terminal its focus back | **Passed** (2026-12-06, check S24): "Ends in 4 s" became "Build log" in the header and the list; the double-click opened the same dialog; for the running shell the dialog showed "fish" selected, and after Cancel the shell's cursor was solid and the name unchanged |

## The message box and the Terminal bar (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 179 | Show Review in Uncommitted mode for a worktree with changes and no file checked; check one file, then uncheck it | With no file checked, the clock button, the message box, Stage and Commit are off; checking a file turns the clock button and the box on, and Stage and Commit as before. A blank message keeps the box on | **Passed** (2026-12-06, check S25): with nothing checked all four were gray; checking `app.yaml` turned on the clock button, the box and Stage, while Commit stayed off for the blank message; unchecking it turned them off again |
| 180 | In the Terminal view, start a command session that ends; use Start Again, then Close | While it runs, the bar has Rename at the left and Terminate at the right; once it ended, Rename at the left and Start Again, then Close, at the right | **Passed** (2026-12-06, check S25): "Rename … Terminate" while running, "Rename … Start Again, Close" after the end; Start Again at its new place ran the command again, and Close removed the session |

## Definition and References in Browse's top row (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 181 | In Browse, open a Rust file once its server is ready. Put the caret on a call, click References twice, then click Definition | The line above the editor has the path, Back and Forward only. The top row ends with Definition (only on the call), References and Outline, each with an icon. References opens the list under the editor and closes it again; Definition jumps to the declaration, and its button goes away there | **Passed** (2026-12-06, check S26): with the caret on `helper()` in `main.rs` the top row read Definition, References, Outline; References opened "References: 1 in 1 files" under the editor and closed it; Definition selected `helper` in `fn helper()` and its button went away |

## One color for the current state (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 182 | Show Review for a Git project on a branch with a long name, then on `main`, in the light and the dark theme | The project chooser in the title bar and the branch chip in Review's top row have the background of the selected project in the Projects bar. The chip has a branch icon before the name; a long name ends in "…" and the row keeps its buttons | **Passed** (2026-12-06, check S27): light blue in the light theme and navy in the dark theme, the same as the selected `work` row in the Projects bar; the chip read "⑂ feature/RAD-1234-show-the-current-state-color-…-with-an-el…" with Branches and Tree still at the right, then "⑂ main" after `git switch main`. The dark theme came from the sandbox config at start: a Notification Center overlay held the menu input |

## Agent Settings (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 183 | Two windows, each on its own project, in the Terminal view, and a `config.json` with the old `show_*` keys. In the first window: Terminal → Agent Settings…; turn Codex off, set Claude's command to a script that prints its arguments, turn on Pass hook information for Claude; make `config.json` invalid JSON and click Save; put the file back and click Save; start Claude; click a past session in Claude's folder; open Agent Settings… again | The dialog shows Claude, Codex and OpenCode, each with a checkbox and a Command field, and Pass hook information under Claude and Codex only. Save on the invalid file keeps the dialog open with "Could not save config.json: …", and the file does not change. After the second Save the dialog closes and Codex's button is gone in both windows. Claude runs the script with no arguments; the past session runs it with `--resume <id>`. `config.json` has the `agents` values and still its `show_*` keys. The dialog shows the saved values | **Passed** (2026-12-06, check S28): the dialog listed Claude, Codex and OpenCode, each with a checkbox and a Command field, and Pass hook information under Claude and Codex only. Save on a file holding `{ not json` kept the dialog open with "Could not save config.json: … is not valid JSON (key must be a string at line 1 column 3); it was not changed", and the file stayed the same. With the file back, Save closed the dialog, and Codex's button went away in both windows at once. Claude printed "FAKE CLAUDE ran with: []"; the past session printed "[--resume 0f1e2d3c-…]". At the start RAD added `agents` at the end of `config.json` and kept `show_claude`, `show_codex` and `show_opencode`; after Save the file held the script path and `"hooks": true` for Claude and `"enabled": false` for Codex. Agent Settings… showed the saved values again, and Cancel left the file unchanged |

## Antigravity agent (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 184 | Start with a `config.json` whose `agents` has `"hooks": false` under Claude and Codex and no `antigravity`. Look at the Terminal view in the light and the dark theme. Open Terminal → Agent Settings…, set Antigravity's command to a script that prints its arguments, and click Save. Click Antigravity | At the start RAD adds `"antigravity": {"enabled": true, "command": "agy"}` at the end of `agents` and keeps the `hooks` keys. The Terminal view lists Antigravity after OpenCode, with the Gemini star and no folder arrow, in both themes. The dialog has four blocks (Claude, Codex, OpenCode, Antigravity), each with a checkbox and a Command field, and no Pass hook information. After Save `config.json` has all four agents, the script as Antigravity's command, and no `hooks` keys. The click starts a session "Antigravity" with the star, and the script runs with no arguments | **Passed** (2026-12-06, check S29): at the start RAD added `"antigravity": {"enabled": true, "command": "agy"}` as the last key of `agents` and kept `"hooks": false` under Claude and Codex. The Terminal view listed Antigravity after OpenCode, with the blue Gemini star and no arrow, in the light and the dark theme. Agent Settings… showed four blocks (Claude, Codex, OpenCode, Antigravity), each with a checkbox and a Command field, and no Pass hook information; the dialog fit the window. Save closed the dialog, and `config.json` had all four agents, the script path as Antigravity's command, and no `hooks` keys. The click started the session "Antigravity #1" (header "work — Antigravity") with the star, and the script printed "FAKE AGY ran with: []". Its process ended when RAD quit |

## Git's housekeeping no longer refreshes Review (added 2026-12-06)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 185 | A Git project with some history is open in Review. In the Terminal view, in that project, run `git gc --aggressive` and watch the project's row in Review. Then make a commit in the Terminal | During `git gc` "refreshing…" shows at most twice, not for the whole run. After the commit Review shows the new state of the branch, as before | **Passed** (2026-12-07, check S31), with `git gc --aggressive` and the commit run in a shell next to RAD, not in its Terminal (the same file writes): with the row captured every 0.2 s, "refreshing…" showed once, in one capture, while `git gc` ran (0.8 s, 2 packs into 1); each ⌘R showed it the same way, so a refresh is caught. After a change to README.md Review listed it under Unstaged; after the commit it showed "No local changes.", and Branches showed HEAD and main at the new commit |

## Preview tabs and Open with Default App (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 186 | In Browse, in a project with no tabs: click file A in the tree, then file B; double click file C; click D; press ⌘E on D; click E; double click E's tab, then close it; click F; quit RAD and start it again. Also click a file that has a tab, and use Go to File and Go to Definition | A opens in one tab with its name in italic; B replaces A in that tab. The double click puts C in that tab with its name not in italic, and there is one tab of C. D opens in a new italic tab at the end; ⌘E makes its name bold, not italic. E opens in a new italic tab; the double click on its tab makes the name normal. F opens in a new italic tab at the end, and it is still italic after the start. A click on a file that has a tab only shows that tab. Go to File and Go to Definition open tabs with normal names | **Passed** (2026-12-07, check S31): all as expected. Go to File opened `main.rs`, and Go to Definition on `double` opened `util.rs`, each in a new tab at the end with a normal name. After the start the tabs were c, d, f (italic), main.rs and util.rs |
| 187 | In Browse, open a binary file (for example a `.zip`) and a text file over 8 MB from the tree, and click the button under the message. Then stage a changed binary file, select it under Staged in Review, and click Open in Browse | Under the message is a button "Open with Default App"; its click opens the file in its default app, the same as the tree's right-click item. The staged version from Review (a Git snapshot) shows the message and no button | **Passed** (2026-12-07, check S31): a `.zip` and a 1 KB binary file showed "Binary file (… bytes) — not shown as text." and a 9 MB `.log` "File is too large to show (9.0 MB; limit 8 MB).", each with the button. The click on the `.zip` opened Archive Utility, which put the file from the archive next to it and showed it in a Finder window; the tree showed the new file. The `.log` button was not clicked (Console would stay open). The staged binary file opened as "data.bin (Index)" with the message and no button |

## Edit mode shows a bold name (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 188 | In Browse, in the light and the dark theme: click a file in the tree, press ⌘E and type, then show another tab, then press ⌘E on the first tab again | After ⌘E the tab's name is bold and no longer italic, on the usual tab background (no green); a dot after the name shows the unsaved changes. The tab that is not shown keeps the bold name in the muted color. ⌘E again makes the name normal | **Passed** (2026-12-07, check S31), in both themes. The dot goes away when another tab is shown, because RAD saves the file when the editor loses focus |

## Edit/View button under the editor (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 189 | In Browse, in the light and the dark theme: open a text file; click Edit, type, click View. Make the file read-only (`chmod a-w`), click Edit, type, click View; then `chmod u+w` and click View again. Click a file in the tree and click Edit on its preview tab; press ⌘E twice; use Edit → Toggle Edit Mode once. Then open a Git version (stage a file, select it under Staged in Review, click Open in Browse), a Java library class (Go to Definition on `String` in a Java file), a PNG and a binary file | Edit is left of Copy Path. It makes the name bold, puts the caret in the text and turns into View; View saves the file (check with `cat`), the name turns normal and the button reads Edit again. On the read-only file a note says "Could not save <name>: …", the name stays bold and the button still reads View; after `chmod u+w`, View saves. Edit on the preview tab makes its name bold, not italic. Each ⌘E and the menu item change the label at once. The Git version, the Java class, the PNG and the binary file have no button | **Passed** (2026-12-07, check S31), in both themes, except the Java class, which was not run (no Java project in the test folder). The note read "Could not save d.txt: Permission denied (os error 13)". The staged text file and the staged binary file (both "(Index)"), the PNG, the `.zip`, the binary file and the 9 MB `.log` had no Edit button |

## Locate in the project tree (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 190 | In Browse, in a project with many files: close all folders in the tree. With Go to File (⌘K), open a file deep in the project. Then scroll the tree away from the file, close its top folder, and click the Locate button (a crosshair) left of the path in the line above the editor. Click Locate again while the file's row is in view. Open Find in Project (⌘⇧F) and click Locate. Repeat the Locate steps with Locate in the bar under the editor and with Navigate → Locate in Project Tree. Do this with Compact Folders on and off | Go to File opens the file; the tree opens the folders above it, selects its row and scrolls the row into the middle of the tree. Each Locate button and the menu item do the same for the open file. When the row is in view, Locate does not move the tree. With Find in Project open, Locate brings back the file tree with the file's row selected | **Passed** (2026-12-07, batch S35) |
| 191 | In Browse, in the light and the dark theme, open a Git version (stage a file, select it under Staged in Review, click Open in Browse), a Rust crate's source (Go to Definition on a type of a crate) or a Java library class (Go to Definition on `String`), and a Rust file and a `.txt` file of the project | The Git version, the crate's source and the Java class have no Locate buttons, and Navigate → Locate in Project Tree is grey for them. The project's file has the crosshair left of its path, and Locate (crosshair and label) at the left end of the bar under the editor. In the Rust file a thin vertical line comes after Locate, then the language server's state; the `.txt` file has no line | **Passed** (2026-12-07, batch S35). Since the fix of 2026-12-07 a crate's source is read-only: no Edit and no Copy Path in its bar, Edit → Copy Path off, and ⌘E shows a note. **Passed** (2026-12-07, batches S38 and S40, after one more fix of the menu item) |

## A line between Review's Update and New Branch (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 192 | In Review, in the light and the dark theme, look at the bottom row. Then make the window narrower, step by step, until all buttons show only their icons | A thin vertical line is between Update and New Branch…, the same line as after Locate in Browse's bar. In a narrower window the buttons give up their labels in the usual order (Refresh first, Push last), and no button is cut off or pushed out of the row | **Passed** (2026-12-07, batch S36). Push keeps its label even at the narrowest bar (window at its 720 px minimum, list at its widest), so "all buttons show only icons" cannot be reached; no button was cut off |

## Back and Forward removed (added 2026-12-07)

Browse no longer has Back and Forward. Their steps in #18, #56, #74, #76, #101, #113, #117, #119, #167 and #181 no longer apply.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 193 | In Browse, open a file and use Go to Definition to open another file. Look at the line above the editor and open the Navigate menu. In the read-only file press ⌘[ and ⌘]. Then press ⌘E, select two lines, and press ⌘] and ⌘[ | The line above the editor has no ← and → arrows. Navigate has no Back and Forward. In the read-only file ⌘[ and ⌘] do nothing: no other file opens. In edit mode ⌘] indents the two lines and ⌘[ outdents them | **Passed** (2026-12-07, batch S35) |

## No file header in Review's diff (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 194 | In Review, in the light and the dark theme, select a changed file, an added file and a renamed file, each in Split and in Unified. Then, in a scratch repository, replace a committed file with a symlink and select it under Unstaged | Under the line with Open in Browse the diff starts at once: no row with a ⌄ button, the path and the line counts. The renamed file's old name shows in its row in the list. The symlink's diff has two parts, each under a header row with ⌄, the path and "Deleted file" or "Added file" | **Passed** (2026-12-07, batch S36). Seen: a file that became a symlink shows two parts (Deleted file, Added file), and the fold button of either part folds both; at the default list width a renamed file's old name is cut on the left |

## Pictures in Review and zoom (added 2026-12-07)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 195 | In Browse, open a PNG larger than the editor area, a small PNG and an SVG. On each, click + until it stops, then − until it stops, then the middle button twice. Zoom the large PNG in and scroll it. Click on a picture and press ⌘=, ⌘+, ⌘- and ⌘0. Open a text file and press ⌘= and then ⌘0. Open two pictures in two tabs, zoom one, and switch between the tabs | At first each picture fits the area, and the small PNG keeps its own size. The middle button shows "Fit", then the zoom in percent. + stops at 1600% and goes grey; − stops at 10% and goes grey. The middle button switches between Fit and 100%. The large PNG scrolls in both directions. After the click, ⌘= and ⌘+ zoom in, ⌘- zooms out and ⌘0 goes back to Fit. In the text file ⌘= makes the font bigger and ⌘0 gives back its size. Each tab keeps its own zoom | **Failed** (2026-12-07, batch S36). A zoomed picture does not scroll sideways: the horizontal wheel does nothing and the picture stays centered, so its left and right parts cannot be seen (the same in Review). The rest passed. Fixed on 2026-12-07; **passed** (2026-12-08, batch S36b): a zoomed picture scrolls sideways in Browse and in Review, and each of Review's two pictures scrolls on its own |
| 196 | In a scratch repository, change a committed PNG, add a PNG, delete a PNG and rename a PNG (`git mv`). Look at each under Unstaged, stage them and look under Staged, then commit and look at the commit in the Tree. Use Split and Unified. Select another picture while one loads. Zoom a picture in, then select another change | Pictures show in place of a diff. A changed and a renamed PNG show the old and the new picture, an added PNG only the new one, and a deleted PNG only the old one. Over each picture a line names its side and its size, for example "Index · 64 × 64". Split shows them next to each other, Unified one above the other, old first. The pictures of the change selected last show. Another change starts at Fit | **Passed** in part (2026-12-07, batch S36). "Select another picture while one loads" was not run: the pictures loaded faster than the helper could select another one. A second try with 4000 × 3000 pictures (2026-12-08, batch S36b) did not run it either: ↓ does not move the selection in Review's list |
| 197 | Select a changed PNG in Review. Click + and −. Click on the pictures and press ⌘=, ⌘- and ⌘0. Zoom in and press ⌘R. In the scratch repository, add a text file named `broken.png`, and a file `big.png` larger than 32 MB (any bytes). Then change an SVG | + and − change both pictures. The keys work after the click. ⌘R keeps the zoom. `broken.png` shows "This picture cannot be shown." `big.png` shows "This picture is larger than 32 MB and is not shown." The SVG shows its diff, not pictures | **Passed** (2026-12-07, batch S36) |
| 198 | Open Activity Monitor and note RAD's memory. In Browse, open a PNG of at least 4000 × 3000 pixels and close its tab; do this with 15 such PNGs. In Review, select 15 changed PNGs of that size one after the other, then a text file. In Browse, open a large PNG and copy another PNG over its file five times | RAD's memory goes up while a large picture shows and comes back down after its tab closes or another change shows: it does not grow by about 48 MB for each picture. After each copy, Browse shows the new picture | **Passed** (2026-12-08, batch S36b). RAD's footprint in Browse: 199 MB with no tab; 492 MB with each of the 15 pictures open and 251 MB after its tab closed, the same each time. In Review: 472–478 MB for each of the 15 changes; 264 MB 30 s after the text file. Each of the five copies showed in Browse within 0.5 s, with no click; 306 MB after the fifth. The first run (2026-12-07, batch S36) stopped after 4 pictures |

## Terminal tabs and the New Session page (added 2026-12-07)

The Terminal view no longer has the list on the left: no start buttons, folders or session rows there, and no edge to drag. ⌘T opens the New Session tab and starts no shell. The steps of #75, #78, #84, #92, #93, #97, #115, #122, #127, #128, #172, #173 and #178 that use the list, or ⌘T's shell, no longer apply. #199–#204 check the tabs and the New Session page.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 199 | In a sandbox, select project A, which has no session, and show the Terminal view. Open Claude's folder with its arrow. Click Terminal. Click + after the tab, then press ⌘T. Click Codex. Click + again, then right-click A in the Projects bar and choose New Shell | There is no list on the left. At first the row has only "New Session", with no ×, and the page shows the start buttons at the top of a column in the middle, with Claude's past sessions under its button. After the click on Terminal, the row has one tab with the terminal icon, "<shell> #1" and a green dot, and the terminal uses the whole width. + opens "New Session", with ×, at the end of the row; ⌘T selects it and opens no second one. Codex's tab takes its place. After New Shell, the shell's tab comes before "New Session", which stays open | **Passed** (2026-12-07, batch S33) |
| 200 | Start a shell in project A and one in project B. In the Projects bar select A, then B, then A, and type in the shown terminal each time. In B's shell run `sleep 3; exit` and select A at once; after 5 s select B. Then close B (Terminate and Close) | Each project shows only its own tabs, with the tab that was selected last; the terminal of the other project never shows, and what you type goes to the terminal that shows. B's ended session has a red dot. After B closes, A's tabs are as they were | **Passed** (2026-12-07, batch S33) |
| 201 | In project A start three shells, then press ⌘T: the row is three sessions and "New Session". Press ⇧⌘] once and ⇧⌘[ once. Show the first session, click the empty part of the tab row after +, and type a few letters. Click × on that tab, click Cancel, and type again. Show the second session, close it with × and click Terminate. Press ⌘W on the third session and click Terminate. Close "New Session" with ×. Press ⌘W on the first session and click Terminate. Press ⌘W again | From "New Session", while its page shows, ⇧⌘] goes round to the first session and ⇧⌘[ back. After the click on the row and after Cancel, the letters go into the first session's shell without another click, and Cancel keeps the session. × and ⌘W on a running session ask "Terminate “<shell>”?". After the second session closes, the third shows; after the third closes, "New Session" shows. After its ×, the first session shows. With no session left, only "New Session" is in the row and the page shows; ⌘W there does nothing | **Failed** (2026-12-07, batch S33). A click on the empty part of the tab row takes the focus from the terminal, so the letters typed next are lost. The rest passed; Cancel in the Terminate dialog gives the focus back. Fixed on 2026-12-07; **passed** (2026-12-07, batch S39): letters typed after a click on the tab row, the header or the bottom bar go to the shell |
| 202 | Double-click a session's tab; right-click a tab, choose Rename and give the session a new name. In that shell type `exit` and click Start Again. Open the Terminal menu. In Review press ⌘T twice. In Browse, in a project without a session, click ▶ before a justfile recipe. In a shell outside RAD, move the folder of the renamed shell's project away (`mv`). In RAD press ⌘T in that project, click Terminal, and select another project and back. Type `exit` in the renamed shell and click Start Again. Then move the folder back and click Start Again once more. Quit RAD in the Terminal view and start it again. Open many tabs and make the window narrow | Both open the Rename Session dialog. Start Again keeps the tab in its place, with the new name and a new number. The Terminal menu has New Session (⌘T), Previous Session, Next Session and Agent Settings…. In Review ⌘T opens and closes the Tree. The justfile session's tab is the only tab of its row. The red message says that the folder is missing and shows only under that project's tabs, and "New Session" stays. Start Again with the folder away gives the same message and keeps the ended session in its tab; with the folder back it starts the session in that tab, with its name. After the restart the window shows the Terminal view with the New Session page. In the narrow window the row scrolls, and the terminal uses the whole width | **Passed** (2026-12-07, batch S33) |
| 203 | In the first window start a shell in project A, then select project C, which has no session, so its New Session page shows. Press ⌘N, click A in the new window's Projects bar, and type a few letters without a click | The first window comes to the front with A's shell, and the letters show in A's shell | **Passed** (2026-12-07, batch S33) |
| 204 | Make the window narrow. In Browse open files until the tab row does not fit, then open one more file from the tree; scroll the row back to its start by hand and wait 5 s. In the Terminal view start shells in one project until the row does not fit; press ⌘T, then ⇧⌘], then ⇧⌘[ | Browse's row shows the new file's tab at its right end, and after the scroll by hand it stays where you scrolled it. In the Terminal view + stays at the row's right end. Each key brings its tab into view: "New Session", the first session, then "New Session" again | **Passed** (2026-12-07, batch S34) |
| 205 | Removed (2026-12-07): `terminal_padding` is no longer in `config.json`; a terminal's gap is always 8 pt | — | Removed |

## No ⌥1–⌥9 shortcuts (added 2026-12-07)

⌥1–⌥9 no longer select tabs, in Terminal or in Browse. #84 and #111 no longer apply.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 206 | Open three files in Browse. In the editor, in Edit mode, press ⌥1 and ⌥9. In the Terminal view start two shells and press ⌥1 in the second | In the editor the keys type what the keyboard layout gives (on a US layout ¡ and ª), and the tab stays. In the Terminal view the second session stays shown: the key goes to the shell | **Passed** (2026-12-07, batch S34) |

## End-to-end walkthrough (M6)

On a disposable Git copy of the Java fixture (`java-demo`):

1. Browse: Go to Definition on `new Greeter(…)` opened `Greeter.java` at the constructor.
2. Terminal: the saved "Claude" command started Claude Code; one prompt added `farewell()` to `Greeter.java` and a call in `App.java`. Views were switched while it worked.
3. Review: the two files appeared as unstaged changes without a refresh; the diff showed the new method.
4. Open in Browse from the picked line opened `Greeter.java` at line 20; the editor and outline already showed the new method.
5. Go to Definition on the new `farewell` call in `App.java` resolved to the new method (the language server saw the external edit).
6. Terminal: the same Claude process was still running with its output; `/exit` showed "Exited with status 0".


## Not verified

- Typing with a non-US keyboard layout (for example Serbian Latin č ć š ž đ). Synthetic events cannot stand in for a real layout. Expected to work: these letters arrive as text, not as key codes.
- Japanese or other IME input (see #24).
