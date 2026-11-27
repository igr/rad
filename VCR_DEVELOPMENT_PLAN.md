# VCR Development Plan

**Project:** Vibe Control Room  
**Short name:** VCR  
**Purpose:** Implementation handoff for a coding agent  
**Target:** Native macOS application, Apple silicon first  
**Preferred stack:** Rust, GPUI, and GPUI Kit  
**Plan date:** 26 November 2026

Build VCR as a workspace for understanding code, working with an existing AI command-line tool, and reviewing its effects on local projects. One window contains a group of projects and three views: **Browse**, **Terminal**, and **Review**. These views share persistent workspace state.

This document specifies the first usable release, its implementation sequence, and the evidence needed to call it complete. The dependencies below are candidates to validate, not a claim that their combination has already been built or tested. Resolve the two main technical risks first: a compatible native terminal and useful Java/Kotlin semantic navigation.

## 1 Instructions for the implementation agent

Read this document and the repository's existing instructions before changing code. Inspect existing work and preserve unrelated changes. Implement the milestones in order of dependency, continuing through routine implementation decisions without asking for repeated confirmation. A successful technical spike is the start of implementation, not the final deliverable.

Use Rust and a native GPUI interface as the initial architecture. Routine compatible version changes, small adapter fixes, and replacing one native terminal component with another are allowed. Record material choices. Do not silently replace the architecture with Tauri, Electron, SwiftUI, a browser terminal, or an external terminal window. If the native route requires a substantial new renderer or cannot meet the essential criteria, present the concrete blocker and a working partial prototype before proposing an architecture change.

Build actual functionality: real filesystem access, real terminal processes, real Git data, and real language-server results. Mock data is allowed in fixtures and development previews; it does not satisfy product acceptance. Make unavailable, unsupported, failed, and still-loading states explicit.

Use the development environment available to you. macOS UI, Metal rendering, Finder launches, and terminal interaction must ultimately be verified on a Mac. Linux-only checks do not establish that the macOS application works. If a Mac or an authenticated AI CLI is unavailable, continue useful independent work and report the specific verification that remains blocked.

Keep a concise progress record in `docs/progress.md`: milestone status, meaningful decisions, commands run, results, and the next task. Maintain a short dependency decision record containing the exact versions or commits that actually work. Do not spend the project creating a large planning framework.

## 2 Product scope

### 2.1 First release

The first release supports one active workspace window with multiple explicitly added project directories. Each project has independent browsing context and associated terminal sessions. Review can show one project or aggregate the workspace, grouped by Git worktree.

| Area | Required behavior |
| --- | --- |
| Workspace | Create, name, save, reopen, add/remove projects, and select a project |
| Browse | File tree, filename search, text search, read-only code display, Java/Kotlin highlighting, class/function outline, Go to Definition, Find References, and Back/Forward history |
| Terminal | Embedded interactive terminal, user shell, existing AI CLI, multiple sessions, correct project context, resize, clipboard, scrollback, and persistent running sessions when views change |
| Review | Staged, unstaged, and untracked changes, grouped by worktree, readable diffs, metadata changes, navigation into source, and Stage and Commit of the files the owner checks |
| Integration | External edits refresh code, language services, and review without restarting VCR |
| Delivery | Reproducible macOS build, local `.app` packaging, setup instructions, and verified acceptance evidence |

Start with standard Java Maven projects, Kotlin/JVM Gradle projects, and a mixed Java/Kotlin fixture. Verify additional Maven/Gradle combinations before listing them as supported. Successful structural browsing alone does not complete Java/Kotlin semantic navigation.

### 2.2 Scope reserved for later

Do not include these in the initial implementation unless needed to fix a concrete acceptance failure:

- Editing source, refactoring, formatting, completion, debugging, or a build/run dashboard.
- Git writes such as unstage, discard, checkout, merge, or push. (Stage and Commit of checked files were added on 2026-11-27.)
- Pull-request hosting integrations, review comments, or Git history exploration.
- A custom AI chat interface, model API integration, or parsing terminal output into assistant messages.
- Automatic worktree creation, agent orchestration, or claims that a diff belongs exclusively to one AI task.
- Reattaching terminal processes after VCR quits, background daemons, or a required multiplexer.
- Cross-platform releases, multiple simultaneous workspace windows, plugin systems, automatic updaters, or a theme marketplace.
- Guaranteed semantic relationships between unrelated repositories merely because they are in the same workspace.

VCR's Browse feature is read-only. Review only writes to Git when the owner clicks Stage or Commit for the files they checked. Programs that the user runs in Terminal retain their normal ability to modify the selected project's files.

## 3 Technology choices and dependency gate

### 3.1 Initial choices

| Responsibility | Initial choice | Validation required |
| --- | --- | --- |
| Native UI | GPUI with GPUI Kit | One compatible dependency family; real macOS rendering and input |
| Source display | GPUI Kit Editor in read-only mode | Highlighting, selection, copy, search, line navigation, and state retention |
| Structural parsing | Tree-sitter grammars for Java and Kotlin | Correct outline extraction on representative files |
| Diff display | GPUI Kit Diff | Git patch parsing, unified/split display, and source coordinate mapping |
| Native terminal | Evaluate `gpui-ghostty`; compare `gpui-libghostty` if compatibility is better | Real AI CLI behavior, reliable input/output, and compatibility with the chosen GPUI family |
| PTY transport | Component-owned transport, or `portable-pty` if VCR must own it | Correct shell/job control, resize, shutdown, and output handling |
| Java intelligence | Eclipse JDT Language Server | Runtime selection, Maven import, definitions, references, and dependency sources |
| Kotlin intelligence | Official Kotlin Language Server | Gradle import, definitions, references, and observed mixed-language behavior |
| Git | Installed Git executable through structured process arguments | Correct worktree discovery, status parsing, diff modes, and path handling |
| Local persistence | Versioned JSON metadata with atomic replacement | Reopen, missing directories, migrations, and interrupted writes |
| Async and filesystem work | GPUI-compatible background execution; a dedicated runtime only where needed | No blocking imports, scans, process waits, or Git work on the UI thread |

GPUI renders its own UI and is still pre-1.0. GPUI Kit supplies editor and diff components, but they do not provide VCR's project model, process management, or complete Java/Kotlin backend. Use the pinned version's actual APIs rather than assuming examples from different releases compose. [S1–S4]

GPUI Kit leaves terminal integration to its ecosystem. `gpui-ghostty` pins a particular Ghostty/Zig/GPUI combination; `gpui-libghostty` describes itself as alpha. Neither should be treated as a proven drop-in dependency until the compatibility gate passes. A terminal core alone is not a complete native terminal view. [S5–S7]

JDT LS and the official Kotlin LSP provide the language backends. The Kotlin server is currently labeled Alpha. Discover each selected server's runtime requirements separately from the JDK used by the user's project, and record the tested project matrix. [S9–S10]

### 3.2 Version and compatibility rules

1. Inspect current official documentation and package manifests before choosing versions. Pin the tested Rust toolchain, GPUI family, Kit, terminal integration, and any Zig/Ghostty build requirements. Commit `Cargo.lock`.
2. Prefer GPUI types re-exported by the selected Kit when supported. Avoid accidentally importing incompatible GPUI types from multiple crate sources. Review the dependency graph, including Git revisions and aliases.
3. Compile Editor, Diff, and Terminal into the same native window. Separate demos that build against incompatible dependency sets do not pass.
4. Allow an older compatible release if it still meets the required features. Keep local compatibility patches small, documented, and isolated.
5. Record distribution requirements and preserve license notices for bundled components. Do not infer the license of Zed application code from the license of GPUI.
6. Prefer user-configured language-server installations for the first release. Provide executable/runtime settings and diagnostics. Automatic installation and updating can follow later.

Timebox the initial compatibility investigation to roughly two focused developer days before reassessing. This is an investigation budget, not a promise that every issue can be fixed within it. If a candidate fails, record the failing behavior and evaluate the other native candidate. Escalate only when the next step materially changes the architecture or becomes a substantial terminal implementation project.

## 4 User experience

### 4.1 Window layout

Use a compact macOS window with a project sidebar, a primary view switcher, and a main content area. Show the workspace name, active project, and relevant background status without exposing implementation jargon in ordinary workflows.

- **Browse:** project files and search results, source tabs, and an optional outline panel.
- **Terminal:** project/session selector and the active terminal, clearly labeled with its owning project.
- **Review:** worktree groups, staged/unstaged/untracked sections, changed files, and the selected diff.

Use resizable panels and preserve their sizes. Support light and dark system appearance, readable monospaced text, keyboard focus, selection, and standard copy behavior. Save file positions and view selection when switching context.

Suggested shortcuts: `Cmd+1/2/3` for the three views, `Cmd+P` for files, `Cmd+F` for the current file, `Cmd+Shift+F` for project text search, and `Cmd+[/]` for navigation history. Validate conflicts with the terminal: shortcuts owned by the active CLI must reach it. Provide menu actions so discoverability does not depend on memorizing shortcuts.

### 4.2 Context behavior

Selecting another project changes the visible project context. It never sends an implicit `cd` command to an existing terminal or reassigns a running AI process. A terminal's owning project, initial directory, and current shell directory are distinct concepts.

Review should default to all local changes in the workspace, grouped by worktree, with a filter for the selected project's repository. For a project that is a repository subdirectory, this filter shows its entire backing worktree, not just the subtree; label the filter accordingly. Deduplicate projects that refer to the same worktree while preserving linked worktrees as distinct review scopes. Show root-relative paths and worktree names wherever filenames could be ambiguous.

### 4.3 Explicit product states

Provide useful empty, loading, failed, and unavailable states. Examples include no workspace, missing project directory, no changes, non-Git folder, missing executable, language-server import in progress, failed import, unsupported source URI, and a terminal whose process has exited.

Recovery actions should be local and specific: retry refresh, choose an executable, reimport a project, restart a language service, or start a new terminal session. A failed language server must not disable ordinary file browsing, Terminal, or Review.

## 5 Architecture and ownership

### 5.1 Domain model

Use stable IDs and distinguish these objects explicitly:

| Object | Meaning and essential data |
| --- | --- |
| Workspace | User's named collection of projects, active context, and saved UI preferences |
| Project | User-visible directory entry, display name, root path, and configuration |
| Worktree | Git checkout root, resolved Git directory, common Git directory, and review state |
| BuildRoot | Maven/Gradle import boundary, language configuration, and cache identity |
| Document | Source URI, content snapshot, revision, ownership, and view positions |
| TerminalSession | Stable ID, owning project, launch settings, live process/terminal handles, and lifecycle state |
| LanguageSession | Backend/configuration identity, build roots, process, capabilities, and import state |
| ReviewSelection | Worktree, comparison category, original/modified path identity, and selected source location |

One project may be a subdirectory of a worktree. Several modules may belong to one build root. Several project entries can share a worktree. Avoid assuming a one-to-one relationship between these objects.

### 5.2 Runtime ownership

A window-owned `WorkspaceSession` keeps long-lived state and services alive. Browse, Terminal, and Review render that state. Mounting or hiding a view must not create or destroy language servers, terminal processes, watchers, or Git services.

Keep filesystem reads, recursive searches, language imports, PTY I/O, and Git calls off the UI thread. Apply asynchronous results through narrowly defined state updates. Every request that can become stale carries the relevant workspace, worktree/build root, document revision, selection, and generation IDs. Cancelling a task is helpful; rejecting obsolete results is mandatory.

Use bounded buffers. Terminal bytes must preserve order and must not be silently dropped; apply backpressure and coalesce redraws. Git and search results can be paged or bounded with a visible limit. Avoid reloading full repositories or rebuilding editor state on every frame.

### 5.3 Suggested repository layout

Start with one Rust application package and testable modules. Split into crates only when real coupling or build needs justify it.

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Application entry and startup |
| `src/app/` | Window, actions, view routing, shared ownership |
| `src/workspace/` | Domain IDs, project discovery, persistence, session state |
| `src/browse/` | File tree, search, document views, outline, navigation history |
| `src/language/` | LSP transport, lifecycle, Java/Kotlin adapters, content providers |
| `src/terminal/` | Selected terminal adapter, session manager, launch and shutdown behavior |
| `src/review/` | Git discovery, status model, diff acquisition, UI and source mapping |
| `src/platform/` | macOS paths, executable discovery, application menus and packaging integration |
| `tests/fixtures/` | Small Git and Java/Kotlin fixtures plus setup scripts |
| `docs/` | Setup, compatibility decisions, support matrix, progress and validation evidence |

These are responsibility boundaries, not prescribed public APIs. Implement the smallest interfaces that keep UI state and background service work understandable.

## 6 Browse implementation

### 6.1 Files and documents

Implement a lazy file tree, filename search, and cancellable project text search. Respect ignore rules and avoid recursively scanning build output by default. Search exclusions must not suppress build-file events or source notifications needed by language servers.

Open text files read-only with line numbers, selection, copying, find, and language-aware highlighting. Display clear states for binary, oversized, missing, or unsupported-encoding files. Preserve original line endings in the content snapshot used for navigation. Do not rewrite a file simply by opening it.

Use a shared document store so a file opened from the tree, a definition, a reference, or Review has consistent content and navigation history. Keep file paths and URIs intact; display strings are not filesystem identities.

### 6.2 Structural navigation

Extract classes, constructors, methods/functions, and relevant properties from Java/Kotlin syntax trees. Preserve nesting in the outline. Selecting an item reveals the correct declaration. Structural outline remains available when semantic indexing is unavailable; label semantic-service status separately.

### 6.3 Semantic navigation

Implement Go to Definition, Find References, and Back/Forward using real language-server responses. One target opens directly; multiple targets use a picker. References are grouped by file, include source snippets when available, and identify their build-root scope. History restores document identity, selection, and scroll position.

Discover Maven reactor and Gradle settings roots, with a user override. Keep modules inside their actual build/import boundary. Launch services lazily, allocate separate compatible cache directories, and prevent concurrent sessions from corrupting the same server workspace. Select one authoritative provider for a given document/request; do not concatenate Java and Kotlin results indiscriminately.

For the initial LSP client, support framed JSON-RPC, initialization/capabilities, document synchronization, symbol/definition/reference requests, required configuration messages, progress, cancellation, and graceful shutdown. Handle both supported symbol result shapes and definition location shapes. Centralize URI handling and position conversion; negotiate only encodings actually implemented and correctly support the UTF-16 default. Never use a protocol character offset directly as a Rust byte offset. [S11]

The read-only client must not advertise edit capabilities it does not implement. Return an explicit unsupported result for requests that would apply source edits. Keep server stdout reserved for protocol traffic and stderr/logging separate. Expose import state, failure, Reimport, and Restart commands.

### 6.4 External changes and virtual sources

When an open file changes externally, reload it, advance its revision, synchronize the snapshot with the language service, and invalidate stale outline/navigation results. Preserve selection where practical; clamp positions when content shrinks. Deletions should produce an explicit missing-file state. Use the backend's supported reimport behavior when build files change.

Support ordinary source files and a narrow backend-specific path for dependency sources. Do not assume all definition targets are `file://` paths. For JDT virtual documents, select the supported content request from the pinned server's capabilities/version; current JDT provides a standard content-request route as well as legacy compatibility. Preserve virtual URIs as document identities. An unresolvable dependency source must show a useful message, not a guessed local path or blank editor. [S12]

### 6.5 Language acceptance fixtures

Use small deterministic fixtures and then one representative real project when available:

1. Java Maven, two modules, a cross-module call, and a dependency with source available.
2. Kotlin/JVM Gradle, two modules, an extension function, and overloaded functions.
3. Mixed Java/Kotlin, with a call in each direction.

Verify outline, definition, and references on the separate Java and Kotlin fixtures; these are required baseline capabilities. Mixed-language cross-navigation is a capability probe for this release: record Java-to-Kotlin and Kotlin-to-Java results separately, investigate failures, and retain failing fixtures. Do not silently substitute text search or claim full mixed-language support. If the owner's representative project depends on an unsupported direction, report that concrete usability limitation before describing VCR as ready for that project.

Also verify non-ASCII text, an emoji before a symbol, CRLF content, and a path containing spaces. Check one dependency-source path, external edits of an open file, failed import, server crash/restart, and stale responses after rapid navigation.

## 7 Terminal implementation

### 7.1 Terminal contract

Embed the actual interactive terminal UI and run the user's existing shell/AI CLI. VCR does not need to implement an AI protocol, account system, or model API. A shell opened in the selected project is sufficient for the first usable version; saved CLI launch configurations are a small follow-up within this milestone.

Use the selected component's PTY/lifecycle implementation where it already supplies one. Do not add a duplicate transport beneath it. If VCR owns transport, a PTY abstraction such as `portable-pty` can provide shell spawning and byte I/O. [S8]

Represent saved launch configuration as executable, argument vector, initial directory, and explicit non-secret overrides. Start the configured user shell with an appropriate supported interactive/login mode. Test a Finder launch as well as `cargo run`, because the inherited environment can differ. Diagnose missing commands and allow executable overrides. Do not modify global PATH, shell startup files, or the user's other terminal preferences.

### 7.2 Session lifecycle

| Event | Required behavior |
| --- | --- |
| Switch among the three views | Same process, buffer, and session remain alive |
| Select another project | Existing sessions retain their original project association |
| Hide or minimize the window | Continue processing output while reducing unnecessary rendering |
| Process exits | Preserve final output and display the exit state; restart is explicit |
| Close a running session | Offer a cancellable termination action before stopping that owned session and releasing resources |
| Remove a project | With live sessions, offer Cancel or Terminate sessions and remove project; remove VCR metadata only, never project files |
| Close workspace or quit | Before stopping live sessions, allow cancellation; this also applies to the macOS window close button. On confirmed termination, clean up owned processes and PTYs |
| Reopen VCR | Restore workspace/UI metadata, not a fictional running terminal process |

Store session metadata separately from runtime handles. Do not leave live sessions owned by a removed project record. Keep shared worktree/build services alive while another project still uses them. Do not automatically rerun saved commands on relaunch. Do not persist full terminal transcripts or credentials by default. A CLI's own resume command remains available to the user and is distinct from reattaching a surviving process.

### 7.3 Terminal input and output

Preserve raw byte order between PTY and terminal emulator. Do not process output line-by-line, strip escape sequences, or decode separate partial UTF-8 chunks as independent strings. Keep blocking reads and waits off the UI thread, bound queues and scrollback, and drain final output before presenting a definitive exit result.

Propagate rows/columns on resize. Send normal terminal key input to the foreground job through the terminal path. Ensure Ctrl-C reaches the intended foreground program while shell job control remains functional. On explicit termination, use only the session/process group created for that terminal; never kill by executable name or signal VCR's own process group.

Validate ANSI color, cursor positioning, alternate screen, arrows, control keys, Unicode, selection, copy, bracketed/multiline paste, and scrollback. Paste should not add an unexpected Enter beyond the pasted data. Test resize and view switching while output is arriving, two concurrent sessions, and a foreground child process during shutdown.

Do not derive agent states such as thinking, needs approval, or task complete from terminal text matching. Show reliable process/session state. Any future structured agent integration should use a documented API or hooks.

## 8 Git Review implementation

### 8.1 Comparison semantics

For this release, all changes means these three local comparisons:

| Category | Left side | Right side |
| --- | --- | --- |
| Staged | HEAD | Index |
| Unstaged | Index | Working file |
| Untracked | Empty content | Working file |

A file changed both before and after staging appears in both categories with the correct comparison. A single HEAD-to-working-tree diff does not replace this model. Treat an unborn branch specially rather than assuming HEAD exists. Git status and diff documentation define the underlying states and comparisons. [S13–S14]

Use Git to discover the worktree, Git directory, and common Git directory. A linked worktree can have a `.git` file rather than a directory. Distinct linked worktrees remain distinct even when they share objects and refs. Projects outside Git still support Browse and Terminal. [S15]

### 8.2 Status and preview acquisition

Use machine-readable, NUL-delimited status output such as `status --porcelain=v2 -z --untracked-files=all`, so new files inside untracked directories are enumerated. Parse and preserve paths correctly, including rename records and unusual filenames. Use structured process arguments, literal pathspec handling, and a `--` separator for file arguments. Disable pagers, color, external diff programs, and text-conversion filters for VCR-generated previews. Disable optional Git locks for background read-only operations where supported.

Keep the raw path representation separate from its display label. A selection key includes worktree, comparison category, and relative path identity, not just the filename. The same basename in two repositories must never share a cache entry.

Acquire staged and unstaged patches separately. Acquire untracked content explicitly and present it as a new file; ordinary tracked-file diff output does not cover it. Run expensive status/diff work in the background with cancellation and bounded output. A size limit must be visible; never label a truncated result as the complete diff.

### 8.3 Required change types

| Change | Required presentation |
| --- | --- |
| Modified text | Readable changed lines and context |
| Added or deleted text | Corresponding new/old content, subject to a visible size limit |
| Rename | Original and new paths plus any content change reported by Git |
| Binary | Explicit binary-change information without attempting source decoding |
| Mode-only | Visible old/new mode information even with no text hunks |
| Untracked | New-file content and its untracked category |
| Conflict | Visible unmerged status and explanation; no merge editor required |
| Submodule | Changed submodule entry and available commit/status metadata; no recursive review required |

Use GPUI Kit Diff for supported patches and a metadata/unsupported-state presentation where a patch shape cannot be rendered. The component displays supplied patches; VCR remains responsible for obtaining the correct versions and handling unsupported Git states. [S4]

### 8.4 Navigation and freshness

Keep original-side and modified-side source coordinates distinct. Opening a current working-file location should navigate into Browse. For staged/index or historical/deleted content, open the appropriate read-only snapshot or explicitly map to the current file; never treat an old-side line number as a current-file line number. A staged snapshot can differ from the working file even when the path is identical.

Tag requests with workspace, worktree, selection/category, and refresh generation. Discard late results if any of those have changed. A new external edit invalidates an older patch request. Retain the selected file and scroll position when the underlying identity still exists; show a clear update when the change disappears.

VCR-controlled Git operations remain read-only. Actions the user chooses to run inside Terminal are separate from the Review service.

## 9 Filesystem refresh and persistence

Use one coordinated filesystem-event path per workspace rather than independent full rescans in each view. Coalesce bursts from atomic saves and Git operations, then reread authoritative disk/Git state. Notify the document store, relevant language services, file tree, and review model.

Observe relevant worktree and Git metadata changes, including linked-worktree metadata. Combine notifications with refresh-on-focus and a manual Refresh action so missed/coalesced events can recover. Defer full scans and use targeted invalidation where practical. Build-file changes require language-import handling as well as visual refresh.

Save workspace configuration and UI metadata under a platform-appropriate application-support location. Use a schema version and atomic writes. Persist project paths, labels, selected view, open documents/positions, panel sizes, and non-secret launch preferences. Keep large indexes/caches separate and regenerable. Recover gracefully from moved directories and unsupported configuration versions without overwriting the last good state.

Do not save API tokens, environment dumps, source snapshots, or terminal transcripts into workspace metadata. VCR should not introduce its own network AI calls or telemetry as part of this release.

## 10 Implementation milestones

### M0 Repository and environment

Inspect repository instructions and existing code. Establish the Rust application package, formatting/lint commands, Mac development prerequisites, and a minimal native window. Identify the available Git, shell, JDK/runtime, language servers, and AI CLI. Record the target macOS version and architecture actually tested.

**Exit evidence:** reproducible startup on a Mac, documented prerequisites, and a concise list of missing external prerequisites. Do not claim unavailable integrations have passed.

### M1 Technical proof

Run two tracks in parallel when practical:

**Track A:** one native window containing the chosen Editor, a real Git diff, and a real terminal. Verify compatible dependencies, CLI interaction, resize, copy/paste, scrollback, and retained process state when views change.

**Track B:** run the selected Java/Kotlin servers on the small fixtures and demonstrate real outline/definition/reference responses. Record runtime/import configuration, dependency-source handling, and both mixed-language directions.

**Exit evidence:** `docs/compatibility.md` with exact versions/commits, actual pass/fail results, and the selected adapters. Successful compilation alone is insufficient. Fix an essential failure or expose the blocked gate before making a large investment in UI polish. Continue independent work where it remains useful.

### M2 Workspace foundation

Implement the shared domain/session model, project sidebar, three persistent views, project add/remove/select, save/reopen, background-task ownership, and useful empty states. Separate worktree discovery from build-root discovery. Preserve view state across project changes.

**Exit evidence:** two independent repositories plus a project subdirectory can coexist without context confusion; the workspace reopens correctly; switching views does not recreate existing services.

### M3 Code browsing

Implement the file tree, filename/text search, document store, read-only editor, structural outline, LSP integration, definitions, references, and navigation history. Add language-service status and recovery commands. Handle external changes and virtual source documents.

**Exit evidence:** fixture acceptance from section 6 plus observed behavior on one real project if available. Syntax highlighting or a symbol list alone does not pass this milestone.

### M4 Terminal sessions

Turn the proven terminal adapter into a workspace-owned session manager. Add session selection, initial project directory, shell/CLI launch settings, explicit process state, focus behavior, bounded output, and shutdown handling.

**Exit evidence:** two independent live sessions; real AI CLI interaction; correct copy/paste, resize, Ctrl-C, and scrollback; no session restart on view/project change; no leakage of owned foreground children in the shutdown fixture.

### M5 Git Review

Implement worktree discovery, the three comparison categories, patch acquisition, change-type presentation, unified/split display where supported, source navigation, and obsolete-result rejection. Support non-Git projects and linked worktrees.

**Exit evidence:** the Git fixture matrix in section 11 passes; a partially staged file shows both correct comparisons; rapidly changing selections never displays a patch under the wrong file or repository.

### M6 Integrated workflow

Connect filesystem changes to Browse, LSP, and Review. Preserve user context on refresh. Exercise a real sequence: browse a symbol, run a tool in Terminal that modifies files, inspect the correct changes, navigate back into source, and revisit the still-running terminal.

**Exit evidence:** a recorded manual walkthrough, recovery from a language-server failure, Finder-launch validation, and no blocking imports/Git calls on the UI thread. Resolve race conditions before adding optional features.

### M7 Local release handoff

Package a local macOS `.app`, document build/run and server setup, include dependency notices, and run the required checks. Provide application screenshots and a concise support matrix with verified, unsupported, and unverified cases. Signing/notarization can be documented for later distribution if credentials are unavailable; do not publish or claim a signed release without completing that work.

**Exit evidence:** the delivered build can be launched using the documented steps, the final acceptance checklist is accurate, and known limitations are explicit. No placeholder or mocked core feature is described as complete.

### Parallel work after the foundation

Once domain IDs, ownership, and document/source-location contracts are stable, Browse/LSP, Terminal, and Review can be developed in parallel. Assign files/modules clearly. Integrate small vertical slices regularly so independently working components do not diverge in GPUI dependencies or state ownership.

## 11 Verification plan

Use targeted tests for failure-prone logic and real integration checks for external components. Avoid creating a large test framework for ordinary view wiring.

### 11.1 Deterministic checks

- Git status parsing with spaces, tabs/newlines where the filesystem permits them, rename records, staged-plus-unstaged files, and raw path preservation.
- Position conversion with UTF-16, multibyte UTF-8, emoji, CRLF, empty lines, and boundary positions.
- Navigation generation checks and rejection of stale language/Git results.
- Persistence round-trip, schema handling, and failed atomic-write recovery.
- Lifecycle ownership where deterministic: changing visible views must not dispose a live session.

### 11.2 Integration fixtures

Create a disposable Git fixture with staged and unstaged edits to one file, untracked files, add/delete, rename with content changes, binary changes, mode-only changes, an unborn branch, a linked worktree, and an unmerged state. Compare app results against Git's actual output. Never create these destructive test states inside the user's working repository.

Use the Java/Kotlin fixtures from section 6 with the real pinned servers. Keep a small fake transport only for protocol framing, out-of-order replies, failure, and cancellation cases that are difficult to reproduce deterministically with a live server.

For Terminal, test an actual shell, a full-screen terminal program, and the intended AI CLI. Check two simultaneous sessions and a controlled foreground-child shutdown, including a child in a different job-control process group from the shell. If authentication or a tool is unavailable, mark that case blocked rather than passing it with a fake UI.

### 11.3 Build and manual evidence

Run the project's applicable equivalents of:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked
```

Run macOS-specific checks on macOS. Record exact commands, meaningful outcomes, tool versions, and any justified exclusions. Capture the three functioning views and one end-to-end walkthrough. Test launch from Finder as well as the development terminal.

Measure responsiveness on the test Mac with at least two projects, two terminal sessions, and a representative repository. Opening the window must not wait for imports; input/view switching must remain responsive during imports and diff refresh. Document oversized-file/diff handling and resource growth during repeated view switching. Do not invent benchmark claims or optimize before identifying a concrete problem.

## 12 Definition of done

- [ ] A real native macOS app launches using the documented build or packaged `.app`.
- [ ] A named workspace with multiple projects saves and reopens.
- [ ] Browse, Terminal, and Review preserve context when switching views and projects.
- [ ] Java and Kotlin files have useful highlighting, outline, and correct source locations.
- [ ] Real Go to Definition and Find References pass the selected Java/Kotlin fixtures.
- [ ] Mixed-language navigation results and supported build combinations are documented accurately.
- [ ] Back/Forward restores the prior document, selection, and position.
- [ ] The embedded terminal runs a real shell with correct interactive behavior.
- [ ] The intended AI CLI has been exercised successfully in the terminal; if this check is blocked, leave it unchecked and report partial validation.
- [ ] Terminal resize, input, clipboard, Unicode, scrollback, and two-session isolation pass.
- [ ] Running sessions survive view switches; closing the application follows the documented termination policy.
- [ ] Review separates staged, unstaged, and untracked changes with correct content on each side.
- [ ] Deleted, renamed, binary, mode-only, conflict, and linked-worktree states are represented correctly.
- [ ] Review navigation does not confuse old/index snapshots with current-file line numbers.
- [ ] External changes refresh code, language services, and Review without an app restart.
- [ ] Stale background results cannot overwrite a newer project/file selection.
- [ ] Missing tools, failed imports, and exited processes have useful recovery paths.
- [ ] Relevant formatting, lint, deterministic tests, and real macOS integration checks have been run.
- [ ] The final report distinguishes completed, blocked, unsupported, and unverified behavior.

An unchecked essential integration item means a partial delivery, even if the rest of the application works. A documented optional limitation does not prevent delivery of the supported scope.

## 13 Implementation report to return

Finish with:

1. What was implemented and how to launch it.
2. Exact dependency/toolchain revisions and the reason for any compatibility patch.
3. Completed milestones and the current acceptance checklist.
4. Test commands and observed results, including macOS execution evidence.
5. Screenshots of the three functioning views and the end-to-end workflow.
6. Supported Java/Kotlin project combinations and known navigation limitations.
7. Remaining blockers, their impact, and the smallest concrete next step.

The report should make it possible for the owner to assess the working application without reading a long chronological log.

## 14 Planning estimate

For one developer working full-time with relevant Rust/macOS UI experience, allow approximately one to two weeks for a functioning technical prototype and six to twelve weeks for a useful first release with semantic navigation on selected projects. A broadly distributable, polished product may take several additional months.

These are planning ranges, not deadlines. Re-estimate after M1 using observed terminal compatibility and language-server behavior. Prefer a narrow, correctly functioning release over an expansive feature list with simulated or unreliable integrations.

## 15 Primary technical references

These references explain the dependency capabilities behind this plan. Recheck the exact versions selected during implementation. The milestones, scope, architecture, and acceptance criteria above are VCR design decisions.

- **S1 — GPUI:** [Framework README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md) and [native rendering model](https://gpui.rs/examples/).
- **S2 — GPUI Kit:** [Repository and component overview](https://github.com/longbridge/gpui-kit).
- **S3 — Source editor:** [GPUI Kit Editor](https://gpui-kit.com/component/editor/).
- **S4 — Diff viewer:** [GPUI Kit Diff](https://gpui-kit.com/component/diff/).
- **S5 — Terminal component boundary:** [Maintainer statement on terminal integration](https://github.com/longbridge/gpui-kit/issues/2978).
- **S6 — GPUI Ghostty candidate:** [Xuanwo gpui-ghostty](https://github.com/Xuanwo/gpui-ghostty).
- **S7 — Alternative native adapter:** [behzade gpui-libghostty](https://github.com/behzade/gpui-libghostty).
- **S8 — PTY transport:** [portable-pty documentation](https://docs.rs/portable-pty/latest/portable_pty/).
- **S9 — Java backend:** [Eclipse JDT Language Server](https://github.com/eclipse-jdtls/eclipse.jdt.ls).
- **S10 — Kotlin backend:** [Official Kotlin Language Server](https://github.com/Kotlin/kotlin-lsp).
- **S11 — Language Server Protocol:** [Official specification](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/); check newer negotiated capabilities where required by a selected backend.
- **S12 — JDT virtual sources:** [Standard content-request implementation](https://github.com/eclipse-jdtls/eclipse.jdt.ls/issues/3852).
- **S13 — Git status:** [Status and porcelain formats](https://git-scm.com/docs/git-status).
- **S14 — Git comparisons:** [Diff documentation](https://git-scm.com/docs/git-diff).
- **S15 — Git path discovery:** [Rev-parse documentation](https://git-scm.com/docs/git-rev-parse).

## 16 Kickoff instruction

> Implement Vibe Control Room according to `VCR_DEVELOPMENT_PLAN.md`. Start by inspecting the repository and its instructions, then establish the native macOS build and run M1's terminal/UI and Java/Kotlin navigation proofs. Keep a single compatible GPUI dependency family and record the tested versions. Continue through the remaining milestones once the essential gates pass. Build real functionality, preserve user work, and keep progress and acceptance evidence current. Resolve routine decisions autonomously. Report concrete blockers before proposing a material architecture change. Deliver the runnable macOS app, reproducible instructions, and an honest verification report.
