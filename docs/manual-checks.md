# Interactive macOS checks

These checks need real clicks and keystrokes in VCR. Run them only when the owner is away from the Mac, and check that VCR is the frontmost app before every input. Use a test data directory (`VCR_DATA_DIR`) and the disposable fixtures, never real repositories.

Setup for a run:

```sh
F=$(mktemp -d) && tests/fixtures/make-git-fixture.sh "$F/fx"
# Workspace JSON with projects: fx/repo, fx/repo-linked, fx/unborn, fx/conflict, a non-Git folder,
# fx/repo/src (subdirectory), tests/fixtures/java-maven, tests/fixtures/kotlin-gradle, tests/fixtures/mixed-java-kotlin
VCR_DATA_DIR="$F/data" ./target/release/vcr
```

| # | Check | Expected | Status |
| --- | --- | --- | --- |
| 1 | Launch from `cargo run` and from Finder (`open dist/…app`) | Window opens; Finder launch finds `claude` and the language servers | Partly: `cargo run` passed; Finder-PATH resolution verified headless |
| 2 | Review shows all fixture states | Staged/unstaged/untracked/conflicts, rename, mode, binary, submodule, linked worktree, unborn | Passed 2026-11-26 |
| 3 | Partially staged file | Staged = HEAD→Index only; Unstaged = Index→Working only | Passed 2026-11-26 |
| 4 | Select changes rapidly in Review | Diff never shows under the wrong file or worktree | Pending |
| 5 | Binary, mode-only, submodule, conflict rows | Metadata or binary notice; conflict shows explanation | Pending |
| 6 | Open in Browse from staged/HEAD side | Read-only snapshot opens at the picked line, not the working file | Pending |
| 7 | Terminal: start shell, type, colours, Unicode | Correct output | Passed 2026-11-26 |
| 8 | Ctrl-C to a foreground job; resize | Job stops (status 130); `$COLUMNS` changes | Passed in spike 2026-11-26 |
| 9 | Tab completion and Shift-Tab reach the terminal | Shell completes; Claude Code switches mode | Pending (keymap test passes) |
| 10 | Cmd-C copies a selection; Cmd-V pastes multi-line text | Text copied; paste inserts text without an extra Enter | Pending |
| 11 | Scrollback with mouse wheel after 300 lines | Earlier lines visible | Pending |
| 12 | Switch Browse/Terminal/Review while output streams | Same process (same PID), all lines arrive | Pending |
| 13 | Two sessions in two projects | Independent; selecting a project never moves a session | Pending |
| 14 | Run `claude` from a saved command, send one short prompt | CLI works; exit shows status | Pending |
| 15 | Terminate a session with a foreground child, and with a background job | Confirmation; no leftover processes (`ps -o pid,pgid,stat,command`) | Pending |
| 16 | Close window / Cmd-Q with running sessions | Confirmation with Cancel; Cancel keeps sessions | Pending |
| 17 | Remove a project with sessions | Cancel or Terminate and Remove; files untouched | Pending |
| 18 | Browse: open Java file, outline, F12, Shift-F12, Back/Forward | Correct targets; history restores selection and scroll | Pending (servers verified headless) |
| 19 | Definition into `jdt://` source | Read-only dependency source opens | Pending (verified headless) |
| 20 | Edit an open file outside VCR | Editor reloads, keeps position; outline and Review refresh | Pending |
| 21 | Kill the JDT LS process | Failed state with Restart; browsing still works; Restart recovers | Pending |
| 22 | Quit and reopen | Workspace, view, open files, panel sizes restored; no sessions restarted | Pending |
| 23 | Light and dark appearance | Readable in both | Pending |
| 24 | IME and dead keys in the terminal (e.g. `´` + `e`, Japanese input) | Composed text arrives | Pending |
| 25 | Long diff: scroll, then let the CLI touch other files | Diff keeps its position | Pending |
| 26 | Cmd-3 from the terminal, then Cmd-1/Cmd-Q | Shortcuts and menus keep working | Pending |
