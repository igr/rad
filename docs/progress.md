# Progress

Plan: `VCR_DEVELOPMENT_PLAN.md`. Machine: Apple M4 Max, macOS 27.2.1, arm64.

## Milestones

| Milestone | Status | Evidence |
| --- | --- | --- |
| M0 Repository and environment | Done | `cargo build` and launch on the Mac; prerequisites below |
| M1 Technical proof | Done | `docs/compatibility.md`, `docs/lsp-track-b.md`; terminal, Editor and Diff in one window |
| M2 Workspace foundation | Implemented; GUI checks partly done | Sidebar, three persistent views, add/remove/select, save/reopen, worktree vs build-root discovery |
| M3 Code browsing | Implemented; LSP verified headless; GUI checks pending | Live LSP tests pass; outline/search/tree/history unit tests |
| M4 Terminal sessions | Implemented; GUI checks pending | Session manager, launch configs, exit status, termination dialogs |
| M5 Git Review | Implemented; GUI checks partly done | Fixture matrix test against real Git; UI showed both comparisons of a partially staged file |
| M6 Integrated workflow | Not started (needs interactive session) | |
| M7 Local release handoff | Not started | |

## Rule for GUI testing

Interactive GUI checks (clicks, keystrokes) run only when the owner says they are away from the Mac. On 2026-11-26 a test keystroke went to another app. All other work uses headless tests.

## Decisions

- Terminal: `gpui-libghostty` 0.4.1-rc.1 over Xuanwo `gpui-ghostty` (GPUI compatibility without patches). See compatibility.md.
- Rust pinned to 1.98.1 (Zed's pin for the GPUI snapshot).
- Zig and the Kotlin LSP are installed project-locally under `.tools/` by checksum-verified scripts; nothing is installed globally.
- LSP positions: VCR converts all positions itself (UTF-16), because GPUI Kit's editor treats LSP `character` as Unicode scalar count.
- Editor gets byte offsets only; CRLF is kept in the editor text.
- Language servers are started lazily, one per (backend, build root), in their own process group; VCR kills only that group.
- JDT metadata kept out of projects with a JVM property; autobuild off; Java 25 runtime for JDT.
- Exit status for saved CLI launches comes from a `/bin/sh` wrapper (Ghostty cannot report it on macOS).
- Refresh-on-focus keeps the previous discovery result while re-checking (fixes Review selection being cleared).
- Workspace metadata: versioned JSON, atomic writes, unsupported versions are never overwritten. `VCR_DATA_DIR` overrides the location (used for tests).

## Commands run (latest results)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --all-targets --locked -- -D warnings` | clean |
| `cargo test --locked` | 53 passed, 3 ignored (live) (2026-11-26) |
| `./scripts/package-app.sh` | `dist/Vibe Control Room.app`, ad-hoc signed, `codesign --verify --strict` passes |
| `cargo test --bin vcr live_ -- --ignored --test-threads=1` | 3 passed (JDT, Kotlin, mixed) |
| `tests/fixtures/make-git-fixture.sh <dir>` | creates all review states |

## Prerequisites found

Present: Git 2.55.0, Homebrew, Xcode 27.2 (Metal), JDK 8/17/21/25, Maven 3.9.16, Gradle 9.7.1, `jdtls` 1.63.0, `claude`, `codex`, `gemini` CLIs, login shell fish.
Added locally: Rust 1.98.1 (rustup, per project), Zig 0.17.0 and Kotlin LSP 271.2085.0 under `.tools/`.

## Done since M1

- Clippy `-D warnings` and fmt clean; obsolete terminal spike removed.
- Language Settings and Launch Settings dialogs (choose executable / Java runtime / saved commands).
- Language servers killed on any quit path (process-group registry); server start waits for the login-shell PATH.
- Tab, Shift-Tab and Cmd-C reach the terminal (NoAction bindings; keymap test RED→GREEN).
- Find in File wired to the editor search; Back/Forward buttons.
- Review refreshes coalesce while `git status` runs.
- `.app` packaging, icon, notices, setup, support matrix, manual check list, test workspace script.

## Next

1. Fresh code review (running) and its fixes.
2. Interactive checks in `docs/manual-checks.md` when the owner is away.
3. M6 walkthrough with the AI CLI; Finder launch; screenshots.
