# RAD

Install it with Homebrew (Apple Silicon, macOS 13 or later):

```sh
brew install --cask igr/tap/rad
```

Or download a build from [Releases](https://github.com/igr/rad/releases) (see [docs/setup.md](docs/setup.md#releases)).

A native macOS app for three jobs on your local projects:

- **Browse** code: file tree, with a button that leaves only the changed files in it, Go to File (⌘K; the files whose name matches come first, and it also finds files that Git ignores; it takes `file:line`, and with an empty field it lists the recent files), text search, an editor with Java/Kotlin highlighting (files open read-only; ⌘E or the Edit button under the editor makes one editable, ⌘S saves it), hex colors such as `#FFAE34` and `0xFFAE34` on their own color (also in Review's diffs; View → Show Hex Colors turns this off), View → Soft Wrap for long lines, pictures, outline, Go to Definition (⌘B or ⌘-click; on a declaration it lists the references), Find References, Back/Forward, a preview tab for single clicks in the tree (a double click, ⌘E or the Edit button keeps it), Go to Line (⌘L), ⇧⌘[ ⇧⌘] for the tabs, a drag or ⌥⇧⌘[ ⌥⇧⌘] to move a tab, ⌃⌘↑ ⌃⌘↓ for the previous and next file of the file tree, ⌘= ⌘- ⌘0 for the font size, a drag of a file or folder from the file tree out of RAD (Finder copies it, a terminal pastes its path), New File…, New Folder…, Open in Terminal and Move to Trash in the file tree's right-click menu, Close Other Tabs and Close All Tabs in a tab's right-click menu, and a ▶ before each recipe of a justfile that runs it in the Terminal.
- **Review**: Git changes in the worktree of the selected project, as a tree of folders (↓ and ↑ go from file to file), with diffs and navigation into the source (Open in Browse, ⌘↓; ⌘E opens the file there in edit mode): uncommitted changes, or the commits of the branch. In Uncommitted mode, check files and click Commit (a commit message is required; ⌘Enter in it commits); there is no step to stage them; Generate writes the message with a command you choose, for example Codex, and a clock button puts in the last commit's message. With Amend checked, Commit changes the last commit instead: it adds the checked files, or changes only the message. The bottom row has Pull (with rebase), Update (rebases the branch onto its freshly pulled base branch), New/Checkout… (checks out a branch from a list, or creates one at the checked-out commit), Push and Force Push.
- **Terminal**: real interactive terminal sessions (your shell, Claude, Codex, OpenCode, Antigravity or your own commands) per project. Sessions are tabs, and ⌘D or ⇧⌘D splits a tab in two halves that you can resize. The dot of a Claude or Codex tab changes its color when the agent is finished or needs you. A drag or ⌥⇧⌘[ ⌥⇧⌘] moves a tab. A file dropped on a terminal pastes its path, and Claude takes a dropped picture into the prompt. A program in a terminal can use the microphone: the first time, macOS asks you to allow it for RAD. Claude and Codex list their 7 newest sessions of the project (…more lists older ones), so one click resumes one. Terminal → Agent Settings… turns the Claude, Codex, OpenCode and Antigravity buttons on or off and sets the command each one runs. Sessions keep running when you switch views.

The Projects bar lists the open projects at the top, and all projects and groups below. The project chooser in the title bar (⇧⌘P, View → Select Project…) opens a menu of the open projects. RAD can show several windows (File → New Window, ⌘N), each with its own open projects, as in IntelliJ; a project is open in one window at a time. Each project keeps its view: select it again, and RAD shows Browse, Review or Terminal as you left it. Shift tapped twice opens a command palette with the menu commands of the view you are in. Settings and the project list are in `~/.config/rad/`: `config.json` holds the language servers, the theme name and the code font; `themes/` holds your own themes (see [docs/setup.md](docs/setup.md#configjson)), and `projects.json` holds the projects, the groups and the windows with their open projects.

Built with Rust, [GPUI](https://github.com/zed-industries/zed) through [GPUI Kit](https://github.com/longbridge/gpui-kit), and an embedded [Ghostty](https://ghostty.org) terminal (`gpui-libghostty`).

## Quick start

Requirements: Apple silicon Mac, Xcode command-line tools, `rustup`, Git. Details: [docs/setup.md](docs/setup.md).

```sh
./scripts/bootstrap-zig.sh          # project-local Zig 0.17.0 for the terminal build
cargo run --release                 # development run
./scripts/package-app.sh            # builds dist/RAD.app (ad-hoc signed)
open "dist/RAD.app"
```

With [just](https://github.com/casey/just): `just build` (the app bundle), `just run` (build, then open), `just clean` (remove `target/` and `dist/`).

For Java and Kotlin navigation, install the language servers (see setup). Without them, browsing, Terminal and Review still work.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --bin rad live_ -- --ignored --test-threads=1   # real JDT LS and Kotlin LSP
cargo build --release --locked
```

## Documentation

| Document | Content |
| --- | --- |
| [docs/setup.md](docs/setup.md) | Install, build, language servers, data locations, `config.json` |
| [docs/support-matrix.md](docs/support-matrix.md) | What is verified, unsupported, or not yet verified |
| [docs/compatibility.md](docs/compatibility.md) | Dependency versions and technical decisions |
| [docs/lsp-track-b.md](docs/lsp-track-b.md) | Language server evidence |
| [docs/manual-checks.md](docs/manual-checks.md) | Interactive macOS checks and the end-to-end walkthrough |
| [docs/progress.md](docs/progress.md) | Milestones and next steps |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Licenses of bundled components |
