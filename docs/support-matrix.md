# Support matrix

Status words: **Verified** (checked on the test Mac with real tools), **Verified headless** (real tools through RAD's code, without the GUI), **Unverified** (implemented, not yet checked interactively), **Unsupported** (does not work, by design or because of a tool limit).

Test Mac: Apple M4 Max, macOS 27.2.1. Date: 2026-11-26.

## Platform

| Item | Status |
| --- | --- |
| macOS 27.2.1, Apple silicon | Verified |
| Other macOS versions, Intel Macs | Unverified |
| Linux, Windows | Unsupported (first release) |
| Themes (`default-light`, `default-dark`, own files) | Unit-tested; View → Theme: GUI unverified |
| Git colors in the Browse file tree | Verified headless (status mapping); GUI unverified |
| Only the changed files in the Browse file tree | Verified (UI and tests) |
| Move to Trash for a file or folder in the Browse file tree | Verified headless in part (`move_to_trash_gives_the_reason_of_macos`, `only_the_tabs_of_the_trashed_path_close`, `a_compact_row_stands_for_its_last_folder`); UI: see #242 |
| Hex colors, such as `#FFAE34`, on their own color in the Browse editor and the Review diff | Verified headless in part (`a_hash_or_0x_with_six_digits_is_a_color`, `eight_digits_have_the_transparency_first_after_0x_and_last_after_a_hash`, `a_diff_has_the_colors_of_its_lines_on_their_sides`, `a_number_in_the_selected_text_of_a_diff_is_plain`); UI: see #282 |
| Code font (`theme.code_font`) for the Browse editor and the Review diff | Verified headless (reading the keys, fallback for a missing font); GUI unverified |
| `config.json` theme (appearance, Projects bar colors), reload on window activation | Verified headless (file handling and color parsing); GUI unverified |
| Projects bar toggle (button, menu, ⌘P) | GUI unverified |
| Projects bar: open projects, groups, right-click menus, drag and drop, Open Group and Close Group | GUI unverified |
| The view (Browse, Review or Terminal) of each project in its window | Verified headless (`each_project_keeps_its_view_in_a_window`, `a_closed_project_opens_again_in_its_view`); UI: see #280 |
| Review's open file of each project, with its place in the diff, and the shown commit or branch | Verified headless in part (`the_open_file_of_a_commit_is_one_of_its_rows`, `a_worktree_shows_its_commit_again_while_the_tree_is_open`); UI: see #281 |
| `projects.json` and the move from workspace files on the first start | Verified headless (tests); GUI unverified |
| Config folder `~/.config/rad/` and the first-start copy from the old folder | Verified headless |
| Launch from Finder (`.app`) | Verified (launchd's minimal PATH; tools found through the login shell) |

## Projects and builds

| Combination | Outline | Definition / References | Notes |
| --- | --- | --- | --- |
| Java, Maven reactor (multi-module, module dir with a space) | Verified | Verified | JDT LS 1.63.0 on Java 25 |
| Java, dependency sources (`jdt://`) | n/a | Verified | Needs the sources jar locally (download not verified) |
| Kotlin/JVM, Gradle (Kotlin DSL), multi-module | Verified | Verified | Kotlin LSP 271.2085.0 (Alpha) |
| Kotlin stdlib sources (`jar:` URIs) | n/a | Verified by Track B probe | Opening in RAD unverified |
| Mixed Java/Kotlin Gradle: Kotlin → Java | n/a | Verified headless | Kotlin LSP |
| Mixed Java/Kotlin Gradle: Java → Kotlin | n/a | **Unsupported** | JDT LS cannot resolve Kotlin. RAD says so instead of guessing. |
| Mixed: references to Kotlin symbols from a Java file | n/a | **Unsupported** | Ask from the Kotlin side; the Kotlin LSP lists Java call sites |
| Java, Gradle (single language) | Verified headless (outline) | Unverified | JDT imports Gradle; not in the fixture set |
| Kotlin, Maven | Unverified | Unverified | |
| Non-ASCII text, emoji before a symbol, CRLF files | Verified headless | Verified headless | UTF-16 conversion by RAD |
| Rust, YAML, JSON, TOML, Markdown, shell | Verified headless (structural outline from Tree-sitter) | Unsupported | Highlighting and outline; no language server |
| Folders without a Maven/Gradle build | Structural outline | Unsupported | Message explains why |

## Git review

| State | Status |
| --- | --- |
| Changed (staged or not) and untracked files (incl. files inside untracked dirs) | Verified (tests); UI: see #274 |
| File changed before and after `git add` | Verified (tests): one row, with both edits in its diff; UI: see #274 |
| Added, deleted, renamed with edits, mode-only, binary | Verified (UI and tests) |
| Unborn branch | Verified (UI and tests) |
| Conflicts (unmerged) | Verified (UI and tests); shown as an explanation; ⌘E opens the file with its conflict markers; no merge editor |
| Submodule pointer change | Verified (UI and tests) |
| Linked worktrees, project in a repository subdirectory, two projects on one worktree | Verified (UI) |
| Open in Browse from the HEAD side at the picked line | Verified (pick a line by clicking its number) |
| ⌘E in Review opens the file on disk in Browse, in edit mode | Verified (UI and tests) |
| Edit in Browse in the right-click menu of a file in Review's list | Verified (UI and tests) |
| External changes while a diff is open | Verified (list refreshes; diff keeps its scroll position) |
| Diffs larger than 2 MB | Not shown; a message says so (no partial diff) |
| Branch commits (merge base with the base branch → HEAD), base per worktree | Verified headless (fixture tests); GUI unverified |
| Commit of checked files (Uncommitted mode) | Verified headless (temporary repositories: new, changed, deleted and renamed files, a rejecting hook, a locked index, a first commit); GUI unverified |
| Generate the commit message with a command (`commit_message`) | Verified headless (the diff of the checked files, the command's input and output, errors, the time limit with child processes); GUI and the Codex script unverified |
| Add to Git for untracked files | Verified headless (temporary repositories); UI: see #278 |
| Staging parts of a change, merges and solving conflicts | Unsupported by design; use the Terminal |

## Terminal

| Item | Status |
| --- | --- |
| Login shell in the project folder, typing, colours, Unicode output | Verified |
| Ctrl-C to the foreground job, resize | Verified |
| Tab / Shift-Tab / Cmd-C reach the terminal | Verified (fish completion; Claude Code mode switch) |
| Paste (incl. multi-line, no extra Enter), copy, scrollback | Verified |
| Full-screen programs (vim, less) | Verified |
| Option key as Alt (Meta) | Verified; Option never types special characters (`™`, `€`) |
| Dead keys (Option-e, e → é) and IME composition | **Unsupported** by `gpui-libghostty` 0.4.1 (keys go to Ghostty without an input method handler) |
| Non-US keyboard layouts (for example Serbian Latin letters) | Unverified (expected to work: letters arrive as text) |
| Rename a session in a dialog (Rename in the top row, double-click or right-click on the session's tab), ⌘W closes the shown session | Rename by the top row verified (manual check #231), by double-click verified (GUI check S24), by right-click on the tab verified (manual check #202); ⌘W verified (manual check #222) |
| AI CLI (`claude`) in a session | Verified (Claude Code 2.1.332: trust prompt, mode switch, one prompt editing two files, `/exit`) |
| Sessions survive view switches and project selection | Verified (same PID; no lost output while streaming) |
| Two sessions in two projects | Verified |
| Terminate with a foreground child or background jobs | Verified (no leftover processes) |
| Quit, window close, project removal with running sessions | Verified (Cancel keeps them; confirm stops them and the language servers) |
| Exit status | Sessions show "Exited" only (saved commands, which showed the status, were replaced by shell commands on 2026-11-30) |
| Shell command stopped with Ctrl-C | The session ends in fish, zsh and bash 5 (the shell cancels the login shell that should follow); not in bash 3.2. Programs that read Ctrl-C as a key are not affected |
| Reattaching processes after RAD quits | Unsupported by design |

## Known limitations

- The terminal is a native surface above the GUI. It is hidden while a dialog is open.
- Ghostty terminfo and shell integration are not bundled (`TERM=xterm-256color`).
- Quitting from the Dock or at logout cannot be cancelled; running sessions stop without a prompt.
- Both language servers create `<project>/.gradle/` when importing a never-built Gradle project.
- Claude Code's own Java LSP plugin (if enabled) runs a second JDT LS that writes `.project`, `.classpath` and `.settings/` into the project. RAD's JDT LS keeps this metadata out of the project.
- Option acts as Alt in the terminal; dead keys and IME input are not supported (see Terminal).
- The Kotlin LSP is Alpha and the tested build is EAP. Re-run the live tests before upgrading.
