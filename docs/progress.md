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
| `cargo test --locked` | 63 passed, 3 ignored (live) (2026-11-26, after review fixes) |
| `./scripts/package-app.sh` | `dist/Vibe Control Room.app`, ad-hoc signed, `codesign --verify --strict` passes |
| `cargo test --bin vcr live_ -- --ignored --test-threads=1` | 3 passed (JDT, Kotlin, mixed) |
| `tests/fixtures/make-git-fixture.sh <dir>` | creates all review states |
| `env -i HOME=$HOME PATH=/usr/bin:/bin:/usr/sbin:/sbin <test-binary> live_finder_environment --ignored` | With Finder's minimal PATH, the login shell (fish) resolves `claude`, `jdtls`, `git` |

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

## Fresh code review (2026-11-26) and fix pass

Reviewer: independent read-only agent over the whole tree. 2 Critical, 8 Important, 13 Minor findings. All Critical and Important fixed, plus the minors that change what a user gets:

| Finding | Fix | Evidence |
| --- | --- | --- |
| Late Go to Definition reply switched project and stole focus | Reply navigates only if the same project is selected, Browse is visible and nothing navigated since; else results panel | `late_navigation_replies_never_take_over_another_context` |
| Review diff jumped to top on every refresh | Same patch → keep the view; new selection → clear old diff at once | `refresh_keeps_the_view_only_for_the_identical_patch` |
| Focus left on an undrawn view (menus disabled) | Focus the current view on every switch and on focus loss | manual check |
| Cache lock never released; Reimport deleted a live server's folder | `StateLock` held by the server, released after its group exits; next launch waits; wipe after lock | `lock_is_released_on_drop_and_waits_briefly` |
| Process-group kill could hit a reused PID; quit kill never ran | Leader reaped only after the final group kill; sync stop at quit; registry only holds unreaped leaders | `terminate_stops_the_whole_group_even_when_term_is_ignored`, `crashed_leader_is_peeked_without_reaping` |
| Final UI state lost at quit; restore overwrote cursors | Save UI before the synchronous save; no saves during restore; unloaded tabs keep their offset | manual check |
| HEAD/index snapshots never reloaded | Snapshot identity is the Git blob id | fixture test (blob ids per side) |
| Process run inside render (settings) | Probes on edit/background only | — |
| Review list not virtualized | `uniform_list`, 2000 rows per category with a visible note | manual check |
| ⌘⇧F opened replace in the editor | Binding in `VcrBrowse > Input` | `project_search_works_while_the_editor_has_focus` (RED→GREEN) |
| Late LSP request after server exit hung | `closed` flag under the pending lock | `requests_after_the_server_exited_fail_at_once` (RED→GREEN) |
| Multi-line env value could inject PATH | Only the first env item may carry startup noise | `multi_line_values_cannot_inject_variables` (RED→GREEN) |
| Newer `app-state.json` overwritten | Refuse to overwrite newer schema | `newer_app_state_is_never_overwritten` (RED→GREEN) |
| JDT metadata guard depended on the wrapper | Also `JDK_JAVA_OPTIONS` | launch test (RED→GREEN) |
| Event queue overflow lost | Overflow flag; event kinds kept; LSP gets Created/Deleted | `absorb_keeps_kinds_and_flags_overflow`, `a_full_queue_is_reported_as_overflow` |
| Tree flashed "Loading…" on refresh | Stale folders reload behind old entries | tree test |
| Old diff under new header | Cleared on selection change | — |
| Patch parse / Quick Open ranking on UI thread | Background with generations | — |
| No timeouts on server start wait / virtual documents | `REQUEST_TIMEOUT` | — |
| Save errors after start invisible | `SessionEvent::Notice` → notification | — |
| Discovery results without generation | Per-project generation | — |
| Build-root override had no UI | Language → Set/Clear Build Root | — |
| Same log for both servers of a root | `<backend>-<root>.log` | — |

Deferred minors: notifications can sit under the native terminal surface while Terminal is shown; `exists()` per changed path and `pom.xml` reads on the UI thread (small).

Rulings on "declined to judge": Ghostty's own kill and job-control behaviour, IME/dead keys, and dialog animations over the terminal surface are verified in the interactive checks (`docs/manual-checks.md` #15, #24, #16).

## Next

1. Interactive checks in `docs/manual-checks.md` when the owner is away.
2. M6 walkthrough with the AI CLI; Finder launch; screenshots.
