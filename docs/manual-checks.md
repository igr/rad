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

## Branch views (added 2026-11-26, not run yet)

Use the `branch` project of the test workspace. Its branch `feature` has 2 commits, and `main` moved on after the split. It also has an unstaged edit, a staged new file, an untracked file, and `delete-me.txt`, which a branch commit deleted and which is back on disk, not added.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 27 | Switch Uncommitted and Branch commits with a file selected; quit and reopen | Each switch clears the selection; the switch position is restored after reopen | **Passed** (2026-11-29) |
| 28 | Branch commits on `branch`; set the base of `branch` to `feature~1`; set the base of `repo-linked` to `feature` | "2 commits since main"; no `keep.txt`; no `staged.txt` or `untracked.txt` (not committed); then "1 commit since feature~1"; `repo-linked` shows "0 commits since feature" while `repo` keeps `main` | **Passed** (2026-11-29) |
| 29 | Commit in the Terminal while Branch commits shows a diff; then move the base: `git -C <fx>/branch branch -f main feature~1` | The count goes up and the list and the open diff update; after the move "1 commit since main" (plus the new commit) and the diff follows | **Passed** (2026-11-29) |
| 30 | Change base to `-x`, then `^main`, then empty; Open in Browse on the base and HEAD sides | A "Not a valid base" note, a "not found" note (each with Change base…), then `main` again; read-only base and HEAD snapshots | **Passed** (2026-11-29): the notes are cut off in the 320 px list |
| 31 | Narrow window (about 720 px wide) in Review | The header buttons stay readable and do not overlap | **Partly** (2026-11-30): at 720 px (window resized through accessibility) the title bar and the Review header (Uncommitted, Branch commits, Refresh) are readable and do not overlap, in Uncommitted with and without the Projects bar and in Branch commits ("Change base…" stays visible). Failed part: the list is at its 220 px minimum and the Commit button under the message box sticks out about 28 px into the diff. Not checked: the diff header (Open in Browse, Split), because clicks were blocked (see #68). Fixed on 2026-11-30; check it again |

## Config, theme and Projects bar (added 2026-11-26, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 32 | Hide and show the Projects bar with the title-bar button, View → Toggle Projects and ⌘P, in Browse (file tree scrolled down), Terminal (a shell running) and Review; quit and reopen while hidden | The bar hides and shows; the file tree keeps its scroll position; the terminal surface follows the new layout; the bar stays hidden after reopen; when shown again it has its old width | **Failed** (2026-11-29): after a restart with the bar hidden, ⌘P shows it at 243 px instead of the saved 300 px, and side panels change width on each toggle (the resizable side panels are not `fixed`). Button, menu, ⌘P, scroll and terminal reflow passed. Fixed on 2026-11-30; check it again |
| 33 | Select projects in the Projects bar, light and dark | The active project has a clear blue background; other rows highlight on hover only | **Passed** (2026-11-29) |
| 34 | Browse file tree with many rows, light and dark; select a file, then hover other rows, also to the right of a short name, and click there | No row has a stripe; the selected row (blue tint and border) and the hovered row are clear and fill the full width; a click to the right of a name opens the file or toggles the folder | **Passed** (2026-11-29): the dark selection is faint (the kit caps its tint; only the border marks the row) |
| 35 | Edit `config.json` while RAD runs (another `projects_active`, `appearance: dark`, an `args` entry for a language server), then click back into RAD; then open Language Settings and save | The theme changes apply without a restart; the language server restarts; the dialog shows the file's values and Save keeps the `args` entry | **Passed** (2026-11-29) (adapted to `theme`, `code_font` and a Kotlin `args` entry; only that server restarted) |
| 36 | Put an invalid color, then `"projects_active": false`, then invalid JSON into `config.json`, each time clicking back into RAD (also from the Terminal view with a shell running) | A bad color or a wrong type: a note names the key, all other values (including the language servers) still apply; invalid JSON: a note names the file and RAD uses the defaults; the file is never changed | **Failed** (2026-11-29): in Terminal with a running shell the config note is hidden under the terminal surface and does not come back. Elsewhere the notes were right, and RAD never changed the file. Fixed on 2026-11-30; check it again |
| 37 | Removed (2026-11-29): RAD no longer moves files from earlier versions | — | Removed |

## Browse tree chevrons (added 2026-11-27, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 38 | Browse file tree, light and dark: expand and collapse folders at three depths; select and hover folder rows | A closed folder shows `>` and an open folder shows `V`, both before the same folder icon; files have no chevron; at each depth the file and folder icons line up; the muted chevron is clear on hovered and selected rows | **Passed** (2026-11-29) |

## Home folder shown as ~ (added 2026-11-27, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 39 | With a project under the home folder: start a terminal session; open Review; hover a Browse tab; open Language Settings; use Language → Show Language Log | The terminal line, the Review worktree line, the tab tooltip, the "Found:" and "Automatic:" lines and the log notice show `~/…`, not `/Users/<name>/…`; input fields still show full paths; the log folder opens | **Partly** (2026-11-29): the tab tooltip and Language Settings show `~`; the terminal and log parts need a project under the home folder (the test data was under /private/tmp) |

## Outline button (added 2026-11-27, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 40 | In Browse, click the button at the right end of the title bar, then press ⌘O; select another project; switch to Terminal and Review | The outline hides and shows; the icon and the tooltip (Hide/Show Outline) follow the state, also after ⌘O; each project keeps its own state; Terminal and Review have no outline button | **Passed** (2026-11-29) |

## Projects and groups (added 2026-11-27, not run yet)

Use a data folder made by `tests/fixtures/make-test-workspace.sh`, plus a second hand-made workspace file that has one of the same project folders with another build root.

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 41 | The title-bar tabs, the View menu, ⌘1, ⌘2 and ⌘3 | The order is Browse, Review, Terminal; ⌘2 shows Review and ⌘3 shows Terminal | **Passed** (2026-11-29) |
| 42 | Removed (2026-11-29): RAD no longer moves files from earlier versions | — | Removed |
| 43 | Open a project from the full list; select it; close the selected project with ×, once with a running terminal and once without | A click opens and selects it, the ● appears; with a terminal RAD asks first ("Terminate and Close"); the selection moves to the next open project; the project stays in the full list; the window title shows the selected project, or "RAD" | **Passed** (2026-11-29) |
| 44 | + → New Group…, then Rename Group… and Delete Group from the right-click menu; fold a group, quit and reopen | The group appears sorted by name; rename changes it; delete keeps its projects (they move to the top level); the fold state is kept after the restart | **Passed** (2026-11-29) (check text outdated: the + Group button) |
| 45 | Right-click a project: Move to Group → another group, then No Group; drag a project onto a group row, then onto empty space in the full list | Each move changes the group at once; the submenu marks the current group; a drag onto a group row highlights it and moves the project into it; a drop outside the groups takes it out | **Failed** (2026-11-29): dropping on the empty bar below the list does not take a project out of its group (the drop area ends 16 px below the last row). Move to Group and drops on group rows passed. Fixed on 2026-11-30; check it again |
| 46 | Open two projects that are in the same Git worktree (both Java), open a file in each, then close one | The other project's language features keep working (its server was not stopped) | **Passed** (2026-11-29) (on copies in a scratch repository) |
| 47 | Right-click a group: Open Group, then Close Group (one of its projects has a running terminal); Add Project… from the group menu | Open Group opens all its projects and selects its first one, unless the selection was already in it; Close Group asks once and closes all; a project added from the group menu lands in that group | **Partly** (2026-11-29): Open Group and Close Group passed; Add Project… not run (the helper cannot drive the system folder panel) |
| 48 | Put invalid JSON in `projects.json`, start RAD, change something (open a project), quit; then Review | A note names the file; the file is byte-identical after quit; Review lists only the worktree of the selected project; with no open project Browse, Review and Terminal show "No open project. Open one in the Projects bar." | **Passed** (2026-11-29) (adapted: the change was File → New Group…) |
| 49 | Open a Java file in a project, close the project, change the file in another editor, reopen the project | The tab shows the new text, and the language service is active again without a Go to Definition first | **Passed** (2026-11-29) (on a copy of java-maven) |
| 50 | Click a project in a group while moving the mouse a little; drag a project onto another project row in the same group | The project stays in its group (a drag onto a row moves it into that row's group) | **Failed** (2026-11-29): a short drag released in the 2 px gap between rows takes the project out of its group. Click and drags onto rows passed. Fixed on 2026-11-30; check it again |
| 51 | With the Terminal view showing a running session, use the + menu, a right-click menu and its Move to Group submenu | Every menu and submenu is fully visible above the terminal surface | **Passed** (2026-11-29) (check text outdated: no + menu; the title-bar Project menu was used) |
| 52 | + → New Group… and Rename Group… with an empty name, then only spaces, then a real name | With a blank name the Create/Rename button is disabled, Enter does nothing and the note "The name cannot be empty." shows; with a real name both work | **Passed** (2026-11-29) (check text outdated: the + Group button) |
| 53 | Open two projects, light and dark; then set `projects_open_mark` in `config.json` and click back into RAD | The ● of open projects in the full list is green and clear on the bar; the new color applies without a restart | **Passed** (2026-11-29) (adapted: the color is in a theme file; it changes while RAD runs) |
| 54 | The bottom of the Projects bar: + Project, then + Group | + Project opens the folder picker; + Group opens the name dialog; the header has no + button any more; group rows show a box icon | **Passed** (2026-11-29) |
| 55 | In a group, drag a project onto another one above it, then onto one below it, then drag a project from another group onto a row; add a project to the group; quit and reopen | It takes the target's place (before it when moving up, after it when moving down); the project from another group joins at that place; the added project goes to the end; the order is the same after the restart | **Failed** (2026-11-29): a project added to a group later is sorted by name instead of going last (it is not added to the group's `order`). Drag order and restart passed. Fixed on 2026-11-30; check it again |
| 56 | Light and dark: hover the title-bar buttons and view tabs, the Browse header buttons (Back, Forward, Definition, References, Settings…), + Project and + Group, a right-click menu and dialog buttons | Every button and menu item gets a clear hover background, also on the Projects bar; it stays after switching the appearance | **Passed** (2026-11-29): every control has a hover; several are faint (about 1.1:1), mostly in dark |
| 57 | Open a GitHub workflow (YAML), `package.json`, `Cargo.toml`, `README.md`, a Rust file and a shell script; click outline items | Each outline shows the file's structure (YAML/JSON keys with values, TOML tables, Markdown headings by level, Rust items with members, shell functions); a click selects the item in the editor | **Passed** (2026-11-29) |
| 58 | In a Git project: edit a file, create a file, stage a new file, make a merge conflict, then commit | In the Browse tree a changed file is blue, a new file (untracked or staged) green, a conflicted file red; the colors follow each step within a second and go away after the commit; light and dark | **Passed** (2026-11-29) |
| 59 | View → Theme: default-light, default-dark; quit and reopen; open a Java file in default-dark | The checkmark follows the choice; default-dark is IntelliJ's Islands Dark (`#26282C` title bar, Projects bar and side panels around a darker `#191A1C` editor, diff and terminal; orange keywords, green strings, blue method names); a running terminal changes colors with the theme; `config.json` has the new `theme`; the choice survives the restart | **Passed** (2026-11-29): dark frames #26282C, editor, diff and terminal #191A1C; a running shell recolors |
| 60 | In Browse, look at the file tree header; press ⌘⇧F, then click × in the header; click the loupe | The header has only the loupe (no Files or Search buttons); ⌘⇧F (or Edit → Find in Project…) shows the text search with "Find in Project" and × in the header; × goes back to the tree; the loupe opens Go to File | **Passed** (2026-11-29) |
| 61 | In `config.json` set `theme.code_font` to `{"family": "Courier New", "size": 16}` and click back into RAD; then a font that is not installed; then `"size": 200` | The Browse editor, the Review diff and the Definition/References lines use Courier New at 16 px at once; a missing font or a bad size shows a note and uses Menlo or 13 px; nothing crashes; the terminal is unchanged | **Failed** (2026-11-29): reference result lines take the code font but keep their small size. Editor, diff, missing font and size limits passed (check text outdated: top-level `code_font`). Fixed on 2026-11-30; check it again |
| 62 | Review header; then quit, set `"review_mode": "branch_all"` in `projects.json` and start RAD | The switch has only Uncommitted and Branch commits; the old mode opens as Branch commits and the project list loads | **Passed** (2026-11-29) |
| 63 | Review with three open projects: two in one worktree, one in another, one not in Git; select a change, then select each project in the Projects bar | The header has only Uncommitted, Branch commits and the buttons on the right; Review lists only the worktree of the selected project; the open diff stays for a project in the same worktree and closes for the other one; the project not in Git shows "The selected project is not in a Git worktree." | **Passed** (2026-11-29) |
| 64 | Open three projects; click "Project: …" in the title bar in Browse, Review and Terminal (with a running session), pick another project; then close all projects | The menu lists only the open projects, in the order of the Projects bar, with a check on the selected one; it is fully visible over the terminal; a pick selects that project in all views and the window title; after the menu closes, typing goes to the view again; with no open project the title bar says "No project selected" and has no menu | **Passed** (2026-11-29) |
| 65 | Review, Uncommitted and Branch commits | The list starts with the worktree row (name, branch); no path and no "projects:" line under it | **Passed** (2026-11-29) |
| 66 | The title bar in Browse, light and dark; hover each icon button | The Projects, Refresh and Outline icons are clearly bigger than before (18 px), as tall as the view tabs, and centered; the title bar height is unchanged | **Passed** (2026-11-29) |
| 67 | Light and dark: an open project in the full list of the Projects bar, and a running and an exited session in Terminal | The open project and the running session have the same dot: same size, same green; an exited session's dot is gray | **Passed** (2026-11-29) |
| 68 | Review, Uncommitted, in a repository with a file that is staged and changed again, untracked files and a conflict; then Branch commits | A file listed twice has one state: a click on one box changes both rows; the category box checks all its files and shows a dash when only some are; conflicted rows have no box; a click on a box does not select the row; Branch commits has no boxes, no message box and no buttons | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click |
| 69 | Check a changed, an untracked and a deleted file; click Stage | The three files move to Staged and stay checked; "Staged 3 files." shows under the buttons | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click |
| 70 | Stage one more file but leave it unchecked; check two others; Commit with an empty message, then with a message; while a commit runs, select a project in another worktree | Commit is disabled while the message is blank; `git log -1 --stat` in the Terminal lists only the two checked files; the unchecked staged file stays staged; the message box clears; "Committed 2 files (<id>)."; the result shows on the first worktree when you go back to it | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click |
| 71 | Add a pre-commit hook that prints an error and exits 1, then Commit; a hook that prints 50 lines; then create `.git/index.lock` and Stage; then `git rm --cached` a tracked file that stays on disk, check its row and Commit | The hook's message shows in red under the buttons and the message stays; a long output shows its first 8 lines and "…" in a small scrolling area, and the buttons stay in place; the lock gives Git's own message; the untracked-but-on-disk file gives "… is still on disk, so Git would commit it as it is now, not its deletion. Commit this change in the Terminal." and nothing is committed | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click. Found from the code and a Git-only test: after `git rm --cached f` with f still on disk, f is listed as Staged (deleted) and as Untracked with one shared check. The Untracked row puts f in the add list, so the "is still on disk" refusal is skipped: Commit runs `git add f` and commits f as it is on disk, not its deletion. Fixed on 2026-11-30; check it again |
| 72 | Without `commit_message` in `config.json`, hover Generate; then set it to the absolute path of `scripts/commit-message-codex.sh`, click back into RAD, check two files and click Generate; then Commit | Without the command Generate is disabled and its tooltip names the key; with the command but no checked file its tooltip says "Check the files to describe first"; with it, Generate shows "Generating…", then the message box holds Codex's message (a short first line, a blank line, bullet points); Commit works with that message | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click |
| 73 | Set the command to a script that fails (`exit 1` with a message), one that prints nothing, one that sleeps 3 minutes, one that runs `sleep 300 &` and then prints a message, and one that runs `sleep 10` and then prints a message; type a message first each time; select another project while the last one runs; add `-m no-such-model` to the Codex script and Generate; after a Codex run, run `pgrep -fl codex` | Errors keep your message and show under the buttons; the sleeping one stops after 2 minutes; the `sleep 300 &` one returns at once and leaves no `sleep` running; a generated message replaces yours and ⌘Z brings yours back; the last one's message appears in the first project's box; the Codex error is readable (its last lines, not the banner); nothing of Codex is left running; a relative command path gives the "must be an absolute path" note | **Not run** (2026-11-30): a macOS banner ("App Running in Background: “RAD.app” is running in the background…") stayed on screen while nobody used the Mac. Its window covers the whole screen, so the helper refused every click |
| 74 | Press ⌘K, type a few letters, move with ↑/↓ and press Enter; with the Browse editor focused, press ⌘K, ⌘B, ⌘U, ⌘[ and ⌘], ⌘O and ⌘⇧F; then ⌘P in Browse, Review and Terminal; press ⌘K in a running shell; press ⌘W in Browse until no tab is left, then in Review, then in Terminal on a running and on an exited session | ↑/↓ move the selection (it scrolls into view) and Enter opens the selected file; Go to File, Go to Definition, Find References, Back and Forward, the outline and Find in Project open from the editor; ⌘P hides and shows the Projects bar in every view; in the shell ⌘K reaches Ghostty (it clears the screen); ⌘W closes the active editor tab and never the window; it does nothing in Review; in Terminal it asks before it stops a running session (Cancel keeps it) and closes an exited one at once; the View and Navigate menus show the same keys | **Failed** (2026-11-29): ⌘K and ⌘⇧F in a running shell also open Go to File / Find in Project (menu key equivalents of window-level actions). ↑/↓, ⌘B, ⌘U, ⌘[ ⌘], ⌘O and ⌘W passed. Fixed on 2026-11-30; check it again |
| 75 | In Terminal, click Rename… in the session header, type a name, press Rename; double-click another session in the list; right-click a third and choose Rename…; try an empty name; then ⌘W on the renamed running session | The list, the header and the Terminate prompt show the new name; double-click selects the session and opens the same dialog over a hidden terminal; an empty name cannot be confirmed; the terminal comes back after the dialog closes | **Passed** (2026-11-29). Since 2026-11-30 the session's right-click menu is a macOS menu: the terminal stays visible while it is open; check it again |
| 76 | Open three tabs in Browse and move the cursor in one; quit RAD from the Dock (right-click → Quit); reopen it | The same tabs open with the same active tab, cursor and scroll; the Projects bar and the panel widths are as before | **Failed** (2026-11-29): tabs, active tab, cursors and widths come back, the scroll position does not (the saved `scroll_y` is never applied at start). Fixed on 2026-11-30; check it again |
| 77 | Start RAD from Finder; in a repository with a pre-commit hook that runs a tool from your login `PATH` (for example `npx` or `cargo fmt --check`), check a file and click Commit | The hook finds the tool; when the hook rejects the commit, the staged files are as before | **Failed** (2026-11-29): the hook found `cargo` through the login PATH, and a rejected commit kept the tracked staging; checked new (untracked) files stay staged after the rejection. Fixed on 2026-11-30; check it again |

## Shell commands (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 78 | Terminal view without `shell_commands` in `config.json`: look at "New in <project>"; click Claude, type `/exit`; click Claude again and exit it with Ctrl-C twice; click Codex; then set `"shell_commands": []` and click back into RAD | Buttons Terminal, Claude (orange Claude icon) and Codex (the Codex app icon; its light version in a light theme); each session row and header has the same icon and the command's name as title; after Claude exits (both ways), a shell prompt shows in the same session; with `[]` only Terminal is left; Terminal → Launch Settings… is gone | Not run yet |
| 79 | Set a command that does not exist (`{"name": "X", "command": "nosuchcmd"}`) and one with a blank name; click back into RAD; start X; add `{"name": "Sleep", "command": "sleep 30"}`, start it and press Ctrl-C | A note names `shell_commands` (the blank entry is left out); X shows the shell's "command not found" and then a shell prompt; Sleep: in fish, zsh and bash 5 the session shows "Exited" (known limit, see docs/compatibility.md) | Not run yet |

## Copy reference (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 80 | In Browse, open a file in a subfolder of the project; click the button at the bottom right of the editor with no selection, with a selection inside one line, over lines 23 to 34, and over lines 23 to 34 up to the start of line 35; repeat with ⌥⌘C, Edit → Copy Reference and the editor's right-click menu; paste each into a Claude session in Terminal | The button and the three other ways show and copy `sub/Foo.md`, `sub/Foo.md:23`, `sub/Foo.md:23-34` and `sub/Foo.md:23-34`; its icon turns into a check after a copy; Claude reads that file and those lines; no button for a dependency source or a Git snapshot tab, and Copy Reference is off there; the right-click menu also has Go to Definition, Find References, Copy (off without a selection) and Select All | Not run yet |

## Branch in the Projects bar (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 81 | Look at the open projects of the test workspace; in a terminal of `repo` run `git switch -c try` and then `git checkout --detach`; open About RAD | Rows read `git · main` (repo), `in repo · main` (repo/src), `linked worktree · repo-linked · feature`, `git · feature` (branch); after the switch `repo` shows `git · try` within a second, after the detach a 7-character commit id, with no refresh; About says "Read · Ask · Decide" | Not run yet |

## Review Tree (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 82 | Select `branch`, open Review and click Tree; click `feature 1`; click its files; Open in Browse; right-click `feature 1` → Use as Base, then `main moves on` → Use as Base; right-click a commit → Copy Commit Id and paste it in a terminal; close the Tree while a commit is shown; quit and reopen; select `unborn` and `plain folder`; commit in a terminal while the tree is open; `git checkout --detach` in a terminal | The panel shows the text graph with the split; each commit on two lines (author, badges `HEAD` `feature` / `main`, date on the right; short id and subject), with "base" on `base`; `feature 1` lists change.txt, added.txt, renamed.txt and delete-me.txt with Parent → Commit diffs and no checkboxes or commit box, and no mode button is filled; Open in Browse opens the commit's file read-only; Use as Base on `feature 1` fills Branch commits with 1 commit since its short id and moves "base" to `feature 1`, on `main moves on` the mark goes back to `base` (the split point); closing the Tree goes back to the mode's list; ref names show only local branches and tags; a long row keeps part of its subject; the full id is pasted; the tree, its width and the base stay after the restart; `unborn` shows "No commits yet.", `plain folder` "The selected project is not in a Git worktree."; the new commit appears without Refresh; a detached HEAD shows `HEAD` without a branch | Not run yet |

## Push from the Tree (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 83 | In a terminal of `branch` run `git init --bare ../remote.git && git remote add origin ../remote.git`; open Review, press ⌘T twice, then open the Tree; click Push; commit in the terminal and click Push again; run `git commit --amend -m changed`, click Push, then Force Push and Cancel, then Force Push and Force Push; in a second clone of `remote.git` push a commit to `feature`, then click Force Push and confirm; run `git checkout --detach` and click Push; press ⌘T in Browse and in Terminal | ⌘T closes and opens the Tree; the first push shows "Pushed feature to origin/feature." and `git status -sb` shows `origin/feature` as upstream; the second push sends the new commit; after the amend Push shows Git's "rejected" text in red, Cancel pushes nothing, Force Push shows "Force pushed feature to origin/feature."; while a push runs both buttons are off and the clicked one says "Pushing…" or "Force Pushing…"; the lease refuses the last Force Push with Git's "stale info" text; the detached HEAD shows "HEAD is detached: check out a branch to push it."; ⌘T opens a new shell in Browse and Terminal | Not run yet |

## Select a session with ⌥1–⌥9 (added 2026-11-30, not run yet)

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 84 | Open `repo` and `branch`; start a Terminal in `branch`, then a Terminal and Claude in `repo`; in the Terminal view press ⌥1, ⌥2, ⌥3 and ⌥4; press ⌥1 in Browse's editor and in Review's commit message; press ⌘T in the Terminal view and in Review | ⌥1, ⌥2 and ⌥3 select the first, second and third row of the Sessions list (grouped by project, in the list's order); the selected session shows and gets the focus, and no character reaches the terminal; ⌥4 does nothing; ⌥1 does nothing in Browse and types its character in the commit message; ⌘T starts a new Terminal in the selected project in the Terminal view and opens or closes the Tree in Review | Not run yet |

## End-to-end walkthrough (M6)

On a disposable Git copy of the Java fixture (`java-demo`):

1. Browse: Go to Definition on `new Greeter(…)` opened `Greeter.java` at the constructor.
2. Terminal: the saved "Claude" command started Claude Code; one prompt added `farewell()` to `Greeter.java` and a call in `App.java`. Views were switched while it worked.
3. Review: the two files appeared as unstaged changes without a refresh; the diff showed the new method.
4. Open in Browse from the picked line opened `Greeter.java` at line 20; the editor and outline already showed the new method.
5. Go to Definition on the new `farewell` call in `App.java` resolved to the new method (the language server saw the external edit).
6. Terminal: the same Claude process was still running with its output; `/exit` showed "Exited with status 0".

Screenshots: `docs/screenshots/`.

## Not verified

- Typing with a non-US keyboard layout (for example Serbian Latin č ć š ž đ). Synthetic events cannot stand in for a real layout. Expected to work: these letters arrive as text, not as key codes.
- Japanese or other IME input (see #24).
