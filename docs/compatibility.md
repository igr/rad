# Compatibility decisions (M1)

Tested on: MacBook Pro, Apple M4 Max, macOS 27.2.1 (build 26B131), arm64. Date: 2026-11-26.

## Selected dependency family

| Part | Version | Source | Notes |
| --- | --- | --- | --- |
| Rust toolchain | 1.100.1 | `rust-toolchain.toml` | GPUI 0.3.0 does not build on 1.99 or older (`str::trim_prefix`). |
| GPUI | `gpui` 0.3.0 (zed@531fd5d) | crates.io, through GPUI Kit | Used only through the `gpui_kit::*` facade. One GPUI in the graph (`cargo tree -i gpui`). Up to RAD 36 it was `gpui-pre` 0.3.14, a snapshot of zed@f126950. |
| GPUI Kit | `gpui-kit` 1.1.0 (`gpui-component`, `gpui-base` 1.1.0) | crates.io | Features: `tree-sitter-java`, `tree-sitter-kotlin`, yaml, toml, markdown, bash, rust. Only for the tests: `test-support`. |
| Terminal | `gpui-libghostty` 0.4.1 (Ghostty 1.4.0, commit 83fb956) | The owner's fork, `github.com/igr/gpui-libghostty`, branch `rad/0.4.1` (`[patch.crates-io]` in `Cargo.toml`, pinned by commit); see "gpui-libghostty fork" | RAD does not use the crate's `bind_gpui!` adapter: `terminal::ghostty` is RAD's copy of it, with one change. The surface's view goes into a view of RAD's, which GPUI shows as a `NativeView` under its own drawing, so menus and dialogs draw over the live terminal. (`bind_gpui!` puts the view on top of GPUI's view, and RAD had to hide it under every menu.) The copy uses the crate's `__private` items (`spawn_surface`, `NativeSurface`), so a new version of the crate can need changes there. The fork adds two changes to the 0.4.1 tag: a ⌘-click opens links, and `TerminalOptions::extra_config` gives RAD its gap of 8 points (see "gpui-libghostty fork"). A Git build downloads Ghostty's pinned source archive (checksum checked). RAD also sets the scale of Ghostty's layer itself when a window moves to a display with another scale (`terminal::scale`). |
| Zig (terminal build only) | 0.17.0 | `scripts/bootstrap-zig.sh` → `.tools/zig/0.17.0` | SHA-256 checked. `.cargo/config.toml` sets `ZIG`. |
| Tree-sitter | `tree-sitter` 0.27, `tree-sitter-java` 0.23, `tree-sitter-kotlin-sg` 0.4 | crates.io | Same versions GPUI Kit uses, so one copy each. |
| LSP types | `lsp-types` 0.97 | crates.io | Same as GPUI Kit. |
| JDT LS | 1.63.0 | Homebrew `jdtls` | Needs Java 25 to run. Tested with Temurin 25.0.2. |
| Kotlin LSP | 271.2085.0 (Alpha, EAP build) | `scripts/bootstrap-kotlin-lsp.sh` → `.tools/kotlin-lsp/271.2085.0` | Bundled JBR 25. SHA-256 `2d22388f…16b4a`. |
| Git | 2.55.0 | system | |

`Cargo.lock` holds the exact crate graph.

## Terminal: candidates and result

| Candidate | Result |
| --- | --- |
| `gpui-libghostty` 0.4.1-rc.1 (behzade) | **Selected.** Built against `gpui-pre` 0.3.14 without patches through `bind_gpui!`. Real Ghostty terminal (PTY, VT, Metal renderer) in a native child view of the GPUI window. Verified in the RAD window: login shell, typing, ANSI colour, Unicode/emoji output, Ctrl-C to the foreground job (exit 130), resize propagation (98×35 → 62×27), and the session keeps running while the Terminal view is hidden. |
| `gpui-ghostty` (Xuanwo) | Not evaluated further. It pins Zed's GPUI from December 2025 (11 months older than GPUI Kit 0.11's snapshot), Zig 0.14.1 and Ghostty 1.2.3, and leaves the PTY to the host. It would need a port to `gpui-pre` 0.3.14. Kept as the fallback. |

Known limits of the selected terminal (see also `docs/support-matrix.md`):

- The surface is a native view under GPUI's drawing (a `NativeView`), so dialogs, sheets and menus draw over it. It is hidden while another view is shown. GPUI gives the mouse input over it to AppKit unless something in front blocks it, so RAD's layer for the mouse blocks it (`occlude`).
- Ghostty cannot report exit codes on macOS (its `login(1)` wrapper). On macOS it runs the embedder's command as `login -flp <user> /bin/bash --noprofile --norc -c "exec -l <command>"`; the `shell:`/`direct:` prefixes of Ghostty's config file are not parsed there. RAD therefore passes one program invocation: the login shell, or for a shell command `<shell> -i -c '<command>` + new line + `exec <shell> -l'`; `exec -l` makes it a login shell. Sessions show "Exited" without a code. The unit test runs the command through the same `bash -c "exec -l …"` form with bash, zsh and fish.
- A program that a shell command starts and that dies of Ctrl-C (SIGINT), such as `npm run dev`, ends the session in fish, zsh and bash 5: these shells then cancel the rest of the `-c` script, so the login shell after it does not start. Programs that read Ctrl-C as a key do not die of it.
- Keys reach Ghostty from GPUI key events without an input method handler. Option acts as Alt, so Option-composed characters (`™`, `€`) and dead keys (Option-e, e → é) do not work, and there is no IME composition. Letters that a keyboard layout produces directly (for example Serbian Latin č ć š ž đ) arrive as text. A fix needs IME support in `gpui-libghostty` (an input handler for marked text and committed text).
- Multi-line paste into a program without bracketed paste would be refused by Ghostty's paste protection with no prompt. RAD approves user-initiated pastes and denies OSC 52 clipboard reads.
- `ghostty` terminfo is not bundled; Ghostty uses `TERM=xterm-256color`. Shell integration is off.
- ⌘-click on a path: Ghostty opens a link while it handles the mouse release, and the fork's shim opens it with `-[NSWorkspace openURL:]`. During that call RAD keeps a file link and opens it itself (`terminal::ghostty` replaces `openURL:` once and gives every other link to AppKit). A shim that opens links another way needs a change there. A relative path counts from the session's project folder. Ghostty makes it absolute only when the shell reports its folder (fish does, with OSC 7; zsh and bash do not, because shell integration is off) and the path exists as written, which a path with `:line` does not. So after a `cd` the folder can be wrong. Ghostty's link also keeps what follows a path: the marks that end a sentence (`src/a.rs:12.`) and the text after the line in `grep -n` output (`src/a.rs:12:fn`). And `git diff` writes `a/` or `b/` before a path. RAD looks for the path again without these.

## gpui-libghostty fork

RAD's changes to gpui-libghostty are in the owner's fork, `github.com/igr/gpui-libghostty`. Each upstream version gets its own branch: the upstream tag plus RAD's commits, in the same order. `Cargo.toml` pins the top commit of one branch in `[patch.crates-io]`. Never delete, rebase, rename or force-push a branch that a RAD commit pins: the releases that pin it would stop building.

| Branch | Upstream tag | Top commit | Pinned by |
| --- | --- | --- | --- |
| `rad-open-url` | `gpui-libghostty-v0.4.1-rc.1` | `12df025` (`53ba76d` before it) | v5 to v16 (`53ba76d`), v17 to v20 (`12df025`) |
| `rad/0.4.1` | `gpui-libghostty-v0.4.1` | `dd64d51` (`121f67d` before it) | v21 to v30 (`121f67d`), `main` after v30 (`dd64d51`) |

The changes, by commit subject (each branch has its own commit IDs):

1. **fix(gpui-ghostty): open clicked links on macOS.** File: `crates/gpui-ghostty/shim/ghostty_surface.m`. `runtime_action` answers `GHOSTTY_ACTION_OPEN_URL`: it opens the link with `-[NSWorkspace openURL:]`, and a path without a scheme as a file URL, as Ghostty's app does. Why: upstream's shim answers only render actions, and Ghostty's fallback refuses clicked links on macOS. RAD's `terminal::ghostty` keeps a file link during that call and opens it in Browse. Tests: none in the fork; RAD's manual checks #228 to #230.
2. **feat(gpui-ghostty): add Ghostty config lines after the colors with extra_config.** Files: `crates/gpui-ghostty/src/terminal.rs`, `README.md`. `TerminalOptions::extra_config` and `TerminalThemeState::set_extra_config` add Ghostty configuration lines after the colors, and theme updates keep them. Why: RAD gives its gap of 8 points this way (`PADDING_CONFIG` in `src/terminal/panel.rs`). Tests in the fork: `extra_config_follows_the_theme`, `theme_updates_keep_the_extra_config` and `terminal_options_have_no_extra_config_by_default`; RAD's manual check #230.
3. **feat(gpui-ghostty): give the host the terminal title with take_title on macOS.** Files: `crates/gpui-ghostty/shim/ghostty_surface.m`, `crates/gpui-ghostty/src/native.rs`, `README.md`. `runtime_action` answers `GHOSTTY_ACTION_SET_TITLE`: the surface keeps the last title, and `NativeSurface::take_title` gives it once. Why: RAD names a Claude session's tab with Claude's title; upstream's shim drops titles. Tests: the fork's `frame_counting_and_theme_updates_guard_a_missing_surface` covers only a missing surface; RAD's manual check #267.

To move to a new upstream version `<new>` from `<old>`:

1. Clone the fork and get upstream's tags:
   ```bash
   git clone https://github.com/igr/gpui-libghostty && cd gpui-libghostty
   git remote add upstream https://github.com/behzade/gpui-libghostty
   git fetch upstream --tags
   ```
2. Make the branch and put RAD's commits on it:
   ```bash
   git switch -c rad/<new> gpui-libghostty-v<new>
   git cherry-pick gpui-libghostty-v<old>..origin/rad/<old>
   ```
   From 0.4.1-rc.1 the range is `gpui-libghostty-v0.4.1-rc.1..origin/rad-open-url`. Leave out a change that upstream now has (`git cherry-pick --skip` when git stops on it as empty), and take it out of the list of changes above. On a conflict, keep what the change does, as the list above says.
3. Run the fork's tests with RAD's Zig, because the fork has no `.cargo/config.toml` that sets `ZIG`: `ZIG=<RAD>/.tools/zig/0.17.0/zig cargo test -p gpui-libghostty`. If upstream needs another Zig, first change it in `scripts/bootstrap-zig.sh`, `.cargo/config.toml`, the Zig row above and the Zig row of `THIRD_PARTY_NOTICES.md`.
4. Push the new branch, `git push origin rad/<new>`, with the owner's OK. Never push over an old branch.
5. In RAD, set `gpui-libghostty = "=<new>"` and the new top commit as `rev` in `[patch.crates-io]`, change the version and branch in the comment above `[patch.crates-io]`, then run `cargo build`. `Cargo.lock` must show no unrelated crate updates: only `gpui-libghostty` and the crates its new version asks for. If the crate's `__private` items (`spawn_surface`, `NativeSurface`) changed, fix `terminal::ghostty`. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`, then manual check #230 in a RAD Test copy.
6. Add the branch to the table above, and in the old branch's row change "Pinned by" from `main` to the releases that pin it. Change the version in the Terminal row, and in `docs/support-matrix.md`. Where upstream moved to another Ghostty, change the Ghostty version in the Terminal row and in `scripts/notices.py`. Then run `python3 scripts/notices.py`, which writes `THIRD_PARTY_NOTICES.md`.

## Language servers

Details, timings and raw evidence: `docs/lsp-track-b.md`. Decisions RAD implements (`src/language/launch.rs`):

- JDT LS runs with `JAVA_HOME` set to Java 25 or newer (auto-detected with `/usr/libexec/java_home`, then checked against the JDK's `release` file, because `java_home` falls back silently).
- `--jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false` is always passed. Without it JDT writes `.project`, `.classpath` and `.settings/` into the user's project.
- `java.autobuild.enabled=false`, so JDT does not rewrite `target/classes`.
- `extendedClientCapabilities.classFileContentsSupport=true`, so library definitions return `jdt://` documents. Content comes from `workspace/textDocumentContent` when the server declares it, else `java/classFileContents`.
- `-configuration` and `-data` live in RAD's cache, one directory per build root, guarded by RAD's own `flock` lock (JDT does not lock).
- Kotlin LSP gets `--stdio`, `--system-path=<cache>/system` and `indexDir` (keeps ~310 MB per project out of `~/Library/Caches`).
- Known unavoidable side effect: both servers create `<root>/.gradle/` when they import a Gradle project that was never built.
- References from Java are shown only when a definition resolves at the same position (JDT returns the enclosing method for unresolved names).

### Live results through RAD's client code

`cargo test --bin rad live_ -- --ignored --test-threads=1` (2026-11-26, all pass):

| Fixture | Check | Result |
| --- | --- | --- |
| java-maven | Cross-module definition after `"héllo 世界"` | Pass |
| java-maven | Definition after 1 and 8 emoji (UTF-16) | Pass |
| java-maven | References from a declaration after an emoji | Pass |
| java-maven | Definition into a CRLF file | Pass |
| java-maven | Definition into module dir `util lib` (space) | Pass |
| java-maven | Dependency source (`jdt://` commons-lang3) | Pass |
| java-maven | No `.project` / `.classpath` written | Pass |
| kotlin-gradle | Extension function across modules, after 8 emoji | Pass |
| kotlin-gradle | Each of 3 overloads resolves to its own declaration | Pass |
| kotlin-gradle | References to the extension function | Pass |
| mixed | Kotlin → Java definition (Kotlin LSP) | Pass |
| mixed | Java → Java definition (JDT) | Pass |
| mixed | Java → Kotlin definition (JDT) | **Not supported by the server** (empty). RAD shows an explanation. |

## Git writes

- Review reads Git with a private copy of the index, so reading never writes `.git/index`. Commit, Discard Changes and the branch commands use the real index.
- Commit runs `git add -- <files>` for the new files, then `git commit --only -m <message> -- <files>`: only the checked files go into the commit, each as it is on disk, and other staged files stay staged. A deleted file or the old name of a renamed one can be on disk again, for example after `git rm --cached` or a new file with the old name. Git would then commit the file as it is now instead of the deletion, so RAD refuses that commit before Git runs and says to use the Terminal. The source of a copy never joins the commit.
- Discard Changes runs `git restore --source=<last commit> --staged --worktree -- <files>`. A file that is on disk although Git shows it as deleted goes back only in the index. Undo writes the files back and runs `git add --intent-to-add`, so that an added file is listed as added again.
- Git runs without input and with `GIT_TERMINAL_PROMPT=0`, so it cannot wait for an editor or a password. The owner's Git config applies: user name, hooks and signing. A hook that fails shows its own message.

## Licenses

GPUI and GPUI Kit: Apache-2.0. `gpui-libghostty` and Ghostty: MIT. Lucide icons: ISC. Material Icon Theme (file icons): MIT. Tree-sitter and the grammars: MIT. The license of Zed application code is not inferred from GPUI's. See `THIRD_PARTY_NOTICES.md`.
