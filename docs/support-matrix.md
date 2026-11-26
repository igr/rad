# Support matrix

Status words: **Verified** (checked on the test Mac with real tools), **Verified headless** (real tools through VCR's code, without the GUI), **Unverified** (implemented, not yet checked interactively), **Unsupported** (does not work, by design or because of a tool limit).

Test Mac: Apple M4 Max, macOS 27.2.1. Date: 2026-11-26.

## Platform

| Item | Status |
| --- | --- |
| macOS 27.2.1, Apple silicon | Verified |
| Other macOS versions, Intel Macs | Unverified |
| Linux, Windows | Unsupported (first release) |
| Light and dark appearance | Unverified (follows the system theme) |
| Launch from Finder (`.app`) | Unverified |

## Projects and builds

| Combination | Outline | Definition / References | Notes |
| --- | --- | --- | --- |
| Java, Maven reactor (multi-module, module dir with a space) | Verified headless | Verified headless | JDT LS 1.63.0 on Java 25 |
| Java, dependency sources (`jdt://`) | n/a | Verified headless | Needs the sources jar locally (download not verified) |
| Kotlin/JVM, Gradle (Kotlin DSL), multi-module | Verified headless | Verified headless | Kotlin LSP 271.2085.0 (Alpha) |
| Kotlin stdlib sources (`jar:` URIs) | n/a | Verified by Track B probe | Opening in VCR unverified |
| Mixed Java/Kotlin Gradle: Kotlin → Java | n/a | Verified headless | Kotlin LSP |
| Mixed Java/Kotlin Gradle: Java → Kotlin | n/a | **Unsupported** | JDT LS cannot resolve Kotlin. VCR says so instead of guessing. |
| Mixed: references to Kotlin symbols from a Java file | n/a | **Unsupported** | Ask from the Kotlin side; the Kotlin LSP lists Java call sites |
| Java, Gradle (single language) | Verified headless (outline) | Unverified | JDT imports Gradle; not in the fixture set |
| Kotlin, Maven | Unverified | Unverified | |
| Non-ASCII text, emoji before a symbol, CRLF files | Verified headless | Verified headless | UTF-16 conversion by VCR |
| Other languages | Highlighting only (Rust, TOML, YAML, Markdown, Bash) | Unsupported | |
| Folders without a Maven/Gradle build | Structural outline | Unsupported | Message explains why |

## Git review

| State | Status |
| --- | --- |
| Staged, unstaged, untracked (incl. files inside untracked dirs) | Verified (UI and tests) |
| File changed before and after staging | Verified (UI and tests) |
| Added, deleted, renamed with edits, mode-only, binary | Verified (tests); UI unverified |
| Unborn branch | Verified (tests and UI list) |
| Conflicts (unmerged) | Verified (tests and UI list); shown as an explanation, no merge editor |
| Submodule pointer change | Verified (tests and UI list) |
| Linked worktrees, project in a repository subdirectory, two projects on one worktree | Verified (UI list) |
| Diffs larger than 2 MB | Not shown; a message says so (no partial diff) |
| Git writes (stage, commit, …) | Unsupported by design |

## Terminal

| Item | Status |
| --- | --- |
| Login shell in the project folder, typing, colours, Unicode output | Verified |
| Ctrl-C to the foreground job, resize | Verified (spike) |
| Tab / Shift-Tab / Cmd-C reach the terminal | Verified by keymap test; interactive unverified |
| Paste (incl. multi-line), copy, scrollback | Unverified |
| AI CLI (`claude`) in a session | Unverified |
| Sessions survive view switches | Partly verified (process kept; streaming check pending) |
| Exit status of saved commands | Verified (wrapper test); shell sessions show "Exited" only |
| Reattaching processes after VCR quits | Unsupported by design |

## Known limitations

- The terminal is a native surface above the GUI. It is hidden while a dialog is open.
- Ghostty terminfo and shell integration are not bundled (`TERM=xterm-256color`).
- Quitting from the Dock or at logout cannot be cancelled; running sessions stop without a prompt.
- Both language servers create `<project>/.gradle/` when importing a never-built Gradle project.
- The Kotlin LSP is Alpha and the tested build is EAP. Re-run the live tests before upgrading.
