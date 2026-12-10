# Setup

Tested on macOS 27.2.1, Apple M4 Max. Other macOS versions and Intel Macs are not verified.

## 1 Build tools

1. Install the Xcode command-line tools (Metal compiler and `xcrun` are needed): `xcode-select --install`.
2. Install `rustup`. The repository pins Rust 1.98.1 in `rust-toolchain.toml`; `cargo` downloads it on first use.
3. Install the pinned Zig for the terminal build:

   ```sh
   ./scripts/bootstrap-zig.sh
   ```

   This downloads Zig 0.17.0 into `.tools/zig/0.17.0` and checks its SHA-256. `.cargo/config.toml` points the build at it. Nothing is installed globally.

The first build compiles Ghostty and GPUI and takes several minutes.

## 2 Run

```sh
cargo run --release
```

Or build the app bundle:

```sh
./scripts/package-app.sh          # -> dist/RAD.app
open "dist/RAD.app"
```

The bundle is ad-hoc signed for this Mac. It is not notarized. The release workflow signs it with a Developer ID certificate and has Apple notarize it, once the Apple secrets are set (see Releases).

### Releases

The code is on GitHub: <https://github.com/igr/rad>. Releases are numbered 1, 2, 3…; About RAD shows the number and a link to the website, <https://igr.github.io/rad/>. Cargo needs three parts, so release N is `N.0.0` in `Cargo.toml`; a build before the first release shows Version 0.

To release, run the **Release** workflow: on GitHub, Actions → Release → Run workflow, or:

```sh
gh workflow run release
```

On an Apple Silicon runner it sets the next number (`scripts/bump-version.sh`), runs the tests, builds `RAD.app` with `scripts/package-app.sh`, commits "Release N" with the tag `vN` to `main`, and publishes the GitHub release "RAD vN" with `RAD-N.zip`. When a step fails, nothing is pushed. Afterwards run `git pull`: the workflow added a commit to `main`.

**Signing.** With the Apple secrets set, the workflow signs `RAD.app` with your Developer ID certificate, has Apple notarize it, and staples the ticket (`scripts/sign-and-notarize.sh`); a downloaded copy then opens without a warning. Without them the release is ad-hoc signed: the first time, macOS does not open it; then open System Settings → Privacy & Security and click Open Anyway (since macOS 15, right-click → Open no longer does this). Or run `xattr -dr com.apple.quarantine /Applications/RAD.app`.

To set up signing once (an Apple Developer Program membership is needed):

1. Create a **Developer ID Application** certificate, in Xcode (Settings → Accounts → your team → Manage Certificates → + → Developer ID Application) or online: in Keychain Access, Certificate Assistant → Request a Certificate From a Certificate Authority… → Saved to disk (this also makes the private key); on developer.apple.com, Certificates → + → Developer ID Application → G2 Sub-CA, upload the request and download the `.cer`; double-click it. Then, on the same Mac, export it from Keychain Access (login → My Certificates, with its private key) as a `.p12` file with a password.
2. Create an App Store Connect API key for notarization: App Store Connect → Users and Access → Integrations → App Store Connect API → Team Keys → +, with the Developer role. Download the `.p8` file (only once possible) and note its Key ID and the Issuer ID.
3. Add the secrets to the repository (each `gh secret set` without `--body` asks for the value):

```sh
base64 -i DeveloperID.p12 | gh secret set APPLE_CERTIFICATE_P12 --repo igr/rad
gh secret set APPLE_CERTIFICATE_PASSWORD --repo igr/rad
base64 -i AuthKey_XXXXXXXXXX.p8 | gh secret set APPLE_API_KEY_P8 --repo igr/rad
gh secret set APPLE_API_KEY_ID --repo igr/rad
gh secret set APPLE_API_ISSUER_ID --repo igr/rad
```

Then delete the local `.p12` and `.p8` copies, or keep them somewhere safe (the `.apple` folder of the repository is ignored by Git). When notarization fails, the workflow log shows Apple's report.

To try the build and the signing without releasing, start a dry run: `gh workflow run release -f dry_run=true` (add `--ref <branch>` for another branch). It first checks that `HOMEBREW_TAP_TOKEN` may push to the tap (a push with `--dry-run`), then stops after the zip and keeps it on the run's page under Artifacts; it commits, tags and publishes nothing.

**Homebrew.** The tap <https://github.com/igr/homebrew-tap> has the cask `Casks/rad.rb`: `brew install --cask igr/tap/rad` installs the newest release (Apple Silicon, macOS 13 or later); `brew uninstall --zap rad` also removes `~/.config/rad` and `~/Library/Application Support/RAD`. After a release, the workflow writes the new version and the SHA-256 of `RAD-N.zip` (GitHub keeps it for the release asset) into the cask and pushes it (`scripts/update-cask.sh`). It needs the secret `HOMEBREW_TAP_TOKEN`; without it the step only says so:

1. On GitHub: Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token. Repository access: Only select repositories → `igr/homebrew-tap`. Permissions: Contents → Read and write. Choose an expiration; when the token expires, the step fails and you make a new one.
2. Add it (the command asks for the value):

```sh
gh secret set HOMEBREW_TAP_TOKEN --repo igr/rad
```

When the step fails, the release is already out; point the cask at it by hand with your own GitHub login: `scripts/update-cask.sh N`.

## 3 Language servers (Java, Kotlin, TypeScript, Rust)

RAD uses the servers you install. It does not download or update them.

### Java: Eclipse JDT LS

```sh
brew install jdtls
```

JDT LS 1.63 needs **Java 25 or newer to run** (your projects can use any JDK). RAD finds the newest installed Java 25+ with `/usr/libexec/java_home`. If none is found, install one (for example Temurin 25) or set it in **Language → Language Settings…**.

### Kotlin: official Kotlin LSP (Alpha)

Either install it with Homebrew (`brew install JetBrains/utils/kotlin-lsp`, provides `kotlin-lsp`), or use the pinned build:

```sh
./scripts/bootstrap-kotlin-lsp.sh   # -> .tools/kotlin-lsp/271.2085.0, SHA-256 checked
```

Then open **Language → Language Settings…** and choose `.tools/kotlin-lsp/271.2085.0/bin/intellij-server` as the Kotlin LSP executable. The tested version is 271.2085.0.

### TypeScript and JavaScript: TypeScript 7

TypeScript 7.0 (July 2026) has its own language server. RAD starts it as `tsc --lsp --stdio` for `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs` and `.cjs` files.

```sh
npm install -g typescript   # 7.0 or newer; check with: tsc --version
```

A `tsc` of TypeScript 6 or older has no language server; the bar under the editor then says that it needs TypeScript 7. One server runs for the outermost folder in the project with `package.json`, `tsconfig.json` or `jsconfig.json`, so a monorepo gets one server. Without such a file, the server runs for the project folder. The tested version is 7.0.2.

A file that Definition opens outside the project, such as the Rust standard library or `lib.dom.d.ts` of the TypeScript install, stays with the server that found it, so Definition and References work there too.

### Rust: rust-analyzer

```sh
rustup component add rust-analyzer
```

rustup installs it per toolchain. A project with `rust-toolchain.toml` uses the rust-analyzer of that toolchain, so run the command in the project folder; for projects on stable, add `--toolchain stable`. Without the component, rustup's `rust-analyzer` stops at once; the bar under the editor then says "rust-analyzer failed", and its tooltip says how to install it. One server runs for the Cargo workspace, as Cargo finds it: the nearest `Cargo.toml` with a `[workspace]` table, else the nearest `Cargo.toml`. Language → Set Build Root… is for Java and Kotlin only.

### What the servers write

- JDT LS state, Kotlin LSP state and its index go to RAD's cache directory, not into your projects.
- rust-analyzer builds a project's build scripts and proc macros into RAD's cache directory, not into the project's `target/`. It does not run `cargo check` on save.
- RAD starts JDT LS so it does not create `.project`, `.classpath` or `.settings/` in your projects, and does not rebuild `target/classes`.
- Both servers create `<project>/.gradle/` when they import a Gradle project that was never built. This is a Gradle effect and cannot be turned off.

## 4 Data locations

| What | Where |
| --- | --- |
| App config (language servers, theme, code font) | `~/.config/rad/config.json` |
| Your own themes | `~/.config/rad/themes/*.json` |
| Projects, groups, windows (open projects, layout, place) | `~/.config/rad/projects.json` |
| Language server state and indexes | `~/Library/Application Support/RAD/cache/` (safe to delete; rebuilt) |
| Logs | `~/Library/Application Support/RAD/logs/` (`rad.log`, one file per language server) |

Set `RAD_CONFIG_DIR=/some/dir` to use another config folder. Set `RAD_DATA_DIR=/some/dir` to keep everything (config, project list, logs, caches) in one other folder (useful for tests).

A missing `projects.json` starts with an empty project list, and a missing `config.json` is written with the defaults. RAD no longer reads files from earlier versions (`workspaces/`, `app-state.json`, `language-settings.json`); you can delete them.

`projects.json` is versioned JSON written atomically. A file that RAD cannot read (invalid JSON, newer format) is never overwritten: RAD shows a note, starts with an empty list and saves nothing in that run. Format 2 keeps one entry per window (its open projects, view, layout and place). RAD reads a format 1 file of an earlier RAD as one window and writes it as format 2; an earlier RAD cannot read format 2, so it shows its note and saves nothing.

### config.json

RAD writes the file with defaults when it is missing. When the file lacks a setting, for example one that a newer RAD added, RAD adds it at the end with the value it uses; a key missing inside a setting (such as `code_font.size`) is added too. Your values, also wrong ones, and the key order stay; `commit_message` is not added, since it has no default. A read-only file is left as it is; a link to the file (for example from a dotfiles folder) stays a link, and the file keeps its permissions. RAD reads the file again each time one of its windows becomes active, so an edit applies without a restart: the theme changes at once in every window, and changed language servers restart. A file RAD cannot read (invalid JSON, newer format) is never overwritten: RAD uses the defaults and shows a note. A wrong value in one section (for example a number where a font name belongs) only affects that value: the rest of the file still applies.

```json
{
  "schema_version": 1,
  "language_servers": {
    "java": { "command": "jdtls", "args": [] },
    "kotlin": { "command": "kotlin-lsp", "args": [] },
    "typescript": { "command": "tsc", "args": [] },
    "rust": { "command": "rust-analyzer", "args": [] }
  },
  "theme": "default-light",
  "code_font": { "family": "Menlo", "size": 13 },
  "commit_message": { "command": "~/prj/igr/rad/scripts/commit-message-codex.sh", "args": [] },
  "shell_commands": [
    { "name": "Tests", "command": "cargo test" }
  ],
  "compact_folders": true,
  "show_build_folders": true,
  "show_hidden_files": true,
  "agents": {
    "claude": { "enabled": true, "command": "claude" },
    "codex": { "enabled": true, "command": "codex" },
    "opencode": { "enabled": true, "command": "opencode" },
    "antigravity": { "enabled": true, "command": "agy" }
  }
}
```

| Key | Meaning |
| --- | --- |
| `theme` | The file name of the theme, without `.json`: `default-light` (the default), `default-dark`, or a file of your own in `~/.config/rad/themes/`. View → Theme sets it too |
| `code_font.family` | Font of the Browse editor and the Review diff, for example `JetBrains Mono`; other code text (result lines, change letters) uses it too |
| `code_font.size` | Its size in pixels, from 6 to 72. ⌘= and ⌘- (View → Increase Font Size, Decrease Font Size) make it bigger and smaller until RAD quits; ⌘0 gives back this size |
| `commit_message.command` | The command behind Review's Generate button: an absolute path (`~/` allowed) or a name on your login shell's `PATH`. A relative path is refused, because it would run a file of the repository you review. Missing by default: Generate is then off. Generate also stays off until a file is checked in Review; its tooltip says why |
| `commit_message.args` | Arguments for that command |
| `shell_commands` | More commands for the Terminal view's New Session page, after the built-in Terminal, Claude, Codex, OpenCode and Antigravity. Each has a `name`, the `command` your shell runs (in its own syntax, arguments allowed: `npm run dev`), and an optional `icon`: the name of an icon RAD ships (`claude`, `codex`, `opencode`, `agy`; a light theme uses its light version when there is one); without one, the terminal icon. Missing or `[]`: none. An entry without a name or a command is left out with a note. An entry whose command is just the command of an agent that is on (`agents.<name>.command`, by default `claude`, `codex`, `opencode` or `agy`) is not shown: the agent's own button runs it. When the agent is off, the entry shows |
| `agents.<name>.enabled` | `<name>` is `claude`, `codex`, `opencode` or `antigravity`. Whether the New Session page shows the agent's button (Claude and Codex with their folders). Terminal → Agent Settings… sets the `agents` settings. Default `true` |
| `agents.<name>.command` | What your login shell runs to start the agent, in its own syntax: a name (such as `clauded`), a path or a name with arguments. A resume adds its arguments after it, such as `clauded --resume <id>`. Empty: `claude`, `codex`, `opencode` or `agy` |
| `show_claude`, `show_codex`, `show_opencode`, and `hooks` in an agent's settings | Settings of older versions. RAD ignores them and does not remove them; you can remove them. Save in Agent Settings writes the agents without `hooks` |
| `compact_folders` | Browse's file tree joins a chain of folders that each hold only one folder on one row, such as `src/main/java`; one click opens or closes the chain. `true` by default. View → Compact Folders and Browse's Show popup set it too. A value that is not `true` or `false` gives a note and uses `true` |
| `show_build_folders` | Browse's file tree shows the build folders: folders named `target`, `build`, `out`, `dist`, `node_modules`, `.gradle` or `.kotlin`, at any depth. `true` by default. View → Show Build Folders and Browse's Show popup set it. A value that is not `true` or `false` gives a note and uses `true` |
| `show_hidden_files` | Browse's file tree shows the files and folders whose names start with a dot. It never shows `.git` and `.DS_Store`. `true` by default. View → Show Hidden Files and Browse's Show popup set it. A value that is not `true` or `false` gives a note and uses `true` |

The code font must be installed on the Mac. A font that is not installed shows a note and RAD uses Menlo: GPUI cannot draw text in a missing font. RAD reads the list of fonts once, so restart RAD after you install a font. The terminal does not use the code font: it draws its text with its own engine.

An older `config.json` with a `theme` object (`appearance` and colors) still works: `"appearance": "dark"` uses `default-dark`, anything else `default-light`, and its `code_font` applies. RAD ignores its colors. View → Theme writes the new form and moves `code_font` out of the old object.

#### Theme files

A theme is a JSON file in the UI kit's theme format (`name`, `mode`, `colors`, `highlight`), with RAD's own colors in a `rad` object. RAD ships two: `default-light` (the kit's light theme, with visible hover colors) and `default-dark` (JetBrains' Islands Dark, the default dark theme of current IntelliJ IDEA, with its editor colors), in `assets/themes/`. A file `~/.config/rad/themes/<name>.json` adds a theme, or replaces the built-in one with the same name. View → Theme lists them all, and the theme's `mode` (`light` or `dark`) sets the light or dark look. Start a new theme from a copy of a built-in file.

| `rad` key | Meaning |
| --- | --- |
| `projects_background` | Background of the Projects bar |
| `projects_active` | Background of the active project in the Projects bar, and of what is current: the project chooser in the title bar and the checked-out branch in Review's top row. Their text uses the kit's `foreground` |
| `projects_open_mark` | The dot that marks an open project in the full list of the Projects bar (a ring when another window has it open), and a running session in Terminal |
| `panel_background` | Background of the side panels: Browse files and outline, and the Review list. The center (editor, diff, terminal) uses the kit's `background` and `highlight.editor.background` |
| `git_new` | Browse file tree: a new file (untracked, or added to the index) |
| `git_modified` | Browse file tree: a changed or renamed file |
| `git_conflict` | Browse file tree: a file with a merge conflict |
| `branch_badge`, `branch_badge_foreground` | Review Tree: the badge of a branch name, and its text; `branch_badge` also outlines a branch of origin. The branch picker marks the checked-out branch with both |
| `head_badge`, `head_badge_foreground` | Review Tree: the HEAD badge, and its text |
| `base_badge`, `base_badge_foreground` | Review: the base button after Branch commits (it shows the base, such as `base: main`, and a click opens Change base) and the Tree's "base" badge on the commit that Branch commits compares against, and their text |
| `tag_badge`, `tag_badge_foreground` | Review Tree: the badge of a tag, and its text. It must show on a selected row too, which has the kit's `accent` color |
| `terminal` | The terminal colors: `background`, `foreground`, and a `palette` of the 16 ANSI colors, each `#rrggbb`. Without it the terminal uses Ghostty's own colors (as `default-light` does). A theme change recolors running terminals |

In `default-dark` the title bar, the Projects bar and the side panels use Islands' main-window color (`#26282C`), and the center uses the darker island color (`#191A1C`). Its terminal uses IntelliJ's console colors. The kit shows a text selection at 30% opacity at most, so `default-dark` selects in Islands' blue (`#3871E1`), not in IntelliJ's selection color (`#214283`), which would be too faint.

Colors are `#rrggbb` or `#rrggbbaa` (the last two digits are the opacity). A missing `rad` key, or `null`, uses the color of the built-in theme with the same mode. An invalid color does the same and shows a note; invalid `terminal` colors give a note and Ghostty's colors. A theme that is missing or cannot be read uses `default-light` and shows a note. The light Git colors are GitHub's; the dark ones are IntelliJ's.

**Line counts.** Each file in Review's list shows the lines it adds and deletes, for example +12 −3, as `git diff --numstat` counts them; a count of 0 does not show. Untracked, conflicted and binary files show none. In a row too narrow for them, the counts do not show.

**Diff header.** The line above the diff shows the worktree, the path of the file and the sides that the diff compares. The diff has no header line of its own. Only a type change, such as a file that became a symlink, has a diff in two parts: Git deletes the file and adds the link. Then each part has a header line with its path, "Deleted file" or "Added file", and a button that collapses the part.

**Pictures.** For a changed PNG, JPEG, GIF, WebP, BMP, ICO or TIFF file, Review shows the old and the new picture in place of the diff. While it reads them, it shows "Loading…". A side without content does not show: an added file has only the new picture, and a deleted file only the old one. A line over each picture names its side, as the line above names the sides, and gives its size in pixels, for example "Index · 64 × 64". In Split the pictures are next to each other, and in Unified one above the other. The old picture comes first. The two pictures have one zoom: −, the middle button and + are in the line above the pictures, before Open in Browse, and they work as in Browse. After a click on the pictures, ⌘=, ⌘+, ⌘- and ⌘0 zoom them. Another change starts at Fit; a refresh (⌘R) keeps the zoom. Review reads a side up to 32 MB. A larger side shows "This picture is larger than 32 MB and is not shown." A side that RAD cannot decode shows "This picture cannot be shown." An SVG is text too, so it keeps its diff.

**Tree.** The Tree button in Review's top row (or ⌘T while Review shows, Review → Toggle Tree) opens a panel on the right with Git's text graph (`git log --graph`, at most 500 commits) of what the line at its top shows: HEAD and the local branches, or one picked branch (see Branches below). Each commit takes two lines: the author, the ref names as badges and the date; then the short id and the subject. A click on a commit shows its files against its first parent in the list, and their diffs. Above the files, a block with a tint and a thick line under it shows the commit's author and committer with their dates (local time), its full id, its ref names as badges, one after another, and its message (read-only: drag over it to select, ⌘C copies). A message of more than 7 lines shows its first 6 lines and "Show N more lines"; Show less folds it again, and each commit starts folded. × in its top right corner closes the block; a click on the commit in the Tree opens it again. The block grows up to half of the panel, then scrolls, and Show more stays in view under it; the Uncommitted and Branch commits buttons go back. Right-click a commit for a Checkout item for each branch and tag that it can check out, Use as Base (Branch commits then compares HEAD with that commit, or with the point where its branch splits off from HEAD), Copy Commit Id, Copy Message (the commit's whole message), or Open on GitHub. Open on GitHub is there when `origin` is a GitHub repository; it opens the commit's page in the browser (a commit that is not on GitHub yet gets GitHub's "not found" page). Checkout of a branch switches to the local branch of that name (`git switch <name>`); without one, it creates a local branch that tracks `origin/<name>` (`git switch --track`). A branch of origin and the local branch of its name on the same commit have one Checkout (the local one's), the checked-out branch has none, and with HEAD detached at the commit its tags have none. Checkout Tag detaches HEAD at the tag's commit (`git switch --detach`); New Branch… then starts a branch there. Both refuse uncommitted changes and a rebase in progress, as Pull does; other refusals of Git show in a popup. The tree marks that point ("base") and reads Git again after a commit, a checkout or a fetch. Its badges are HEAD, local branches, origin's branches and tags. A branch of origin is an outlined badge, and it shows only on a commit that the graph already has: a branch that only origin has, such as a new pull request branch, adds no commits to HEAD and the local branches (pick it in Branches to see its commits). Other remotes and `origin/HEAD` do not show. Closing the Tree goes back to the mode's list.

**Branches.** The Branches button is in Review's top row, just before Tree. Tree opens the right panel on the graph, and Branches opens it on the branch list. With the panel open, the other button switches the view, and the button of the view that shows closes the panel (⌘T acts as Tree). The line at the top of the panel names what the Tree shows. The branch list has the search field ready to type in and the cursor on what the Tree shows. The first row, HEAD and local branches, is the default: HEAD is a pill in the HEAD badge's colors and, when HEAD is on a branch, the row has the age and the subject of HEAD's commit. Then the Local group lists the local branches and the Origin group lists origin's branches, each newest first; a group's name is on a tint. A row has the branch name, its last commit's age and subject; the checked-out branch has the branch badge's colors, and what the Tree shows has a check. Type to search the names; ↑ and ↓ move, Enter or a click picks. A pick goes back to the graph, which shows the picked branch alone (`git log --graph <branch>`), and the line shows its name: `main` for a local branch, `origin/main` for origin's. Esc or Tree goes back to the graph without a change. A fetch's new branches come into the list at once and keep matching what was typed. Each project keeps its pick until RAD quits. When a fetch removes the picked branch, the Tree goes back to HEAD and the local branches. RAD runs `git fetch --prune origin` in the background when the Tree opens, when you select another project while it is open, and on Refresh (the Refresh button at the left of Review's bottom row, ⌘R, or the title bar's button). It does not fetch when the window comes to the front. The line shows "Fetching…" while a fetch runs; a failed fetch keeps the lists and shows why on the line. A project without a remote named `origin` has no Origin group and does not fetch. The list has no Checkout: right-click a commit in the Tree.

**Pull and Update.** Pull rebases the current branch onto its upstream's new commits (`git pull --rebase`). Update brings Review's base branch up to date (the one in Choose base…, else `main`, then `master`) and rebases the current branch onto it: a local base with an upstream is fetched and fast-forwarded, never merged; a remote base such as `origin/main` is fetched; a local base without an upstream is used as it is. Both refuse a detached HEAD, uncommitted changes and a rebase in progress. Update also refuses the base branch itself (use Pull there) and a base with its own commits while its remote moved on. When a rebase stops on a conflict, RAD aborts it, so the branch and its files stay as they were, and names the files. Pull's button counts the upstream's commits that the branch does not have yet, for example "Pull ↓2", as Git knew them at the last fetch.

**Push and Force Push.** The buttons under the Tree push the current branch. Push sends it to its upstream; a branch without an upstream goes to `origin` under the same name and gets `origin` as its upstream. Force Push asks first and uses `--force-with-lease`: Git refuses it when the remote branch changed after your last fetch. Git runs without a terminal, so a remote that asks for a password fails; use an SSH key in an agent or a credential helper. Git's error text shows under the buttons. A detached HEAD, or a branch without an upstream in a repository without `origin`, is refused with a note. Push's button counts the branch's commits that its upstream does not have, for example "Push ↑3".

**Pull Request.** When `origin` is a GitHub repository and the branch's upstream is a branch of `origin` other than the base (`main`, `master`, or the one in Choose base…), a Pull Request button shows before Force Push. It opens GitHub's page that creates a pull request for that branch, in the browser.

**A narrow bottom row.** The bottom row runs under the diff and the Tree: the Tree ends above it, so opening the Tree does not narrow it. When the bottom row is too narrow for all its labels (a narrow window), buttons show only their icon, in this order: Refresh, New Branch…, Update, Pull Request, Force Push, Pull, Push. Pull and Push keep their counts, for example ↓1. Each button's tooltip still says what it does.

**Review menu.** The Review menu has the modes (Uncommitted, Branch Commits), Toggle Tree, Toggle Split Diff, Open in Browse, Commit, and the commands of the bottom row: Pull, Update, Push, Force Push…, New Branch… and Create Pull Request on GitHub. Its items are on only while Review has the keyboard focus. Commit also needs a checked file and a message, Open in Browse a selected file, and Create Pull Request on GitHub the Pull Request button. The Git commands are off while one of them runs.

**New Branch.** New Branch… in Review's bottom row asks for a name, then creates the branch at the checked-out commit and switches to it (`git switch -c`). Enter in the name field also creates it. Uncommitted changes stay in the files. The new branch gets no upstream, also when Git's `branch.autoSetupMerge` would give it one, so Push sends it to `origin` under its own name. A name that Git does not allow, a name that a local branch already has, and a rebase in progress are refused, and a popup says why.

**Open in Browse.** The Open in Browse button over the diff (or ⌘↓, Open in Browse in the Navigate or Review menu) opens the selected file in Browse, at the line picked in the diff if there is one. HEAD and index sides open read-only snapshots. A snapshot's tab shows the icon of its side in brackets after the file name: a pin for HEAD, a package for the index (staged), a fork for the base of a branch, an arrow back to a dot for the parent, and a dot on a line for a commit of the Tree. The tab's tooltip spells out the side, such as “docs/a.md [parent commit] in ~/prj/x”. Open in Browse in a file's right-click menu in the list selects that file first. In the commit message, ⌘↓ goes to the end of the text.

**Windows.** File → New Window (⌘N), or New Window in the menu of RAD's Dock icon, opens an empty window. Each window has its own open projects, selected project, view, terminal sessions and layout. All windows share the project list, the groups, the settings of `config.json` (a change shows in every window) and the language servers. A project is open in one window at a time: in the other windows its row in the Projects bar has a ring instead of a dot, and a click on it (or Show Window in its right-click menu) brings its window to the front. Right-click a closed project for Open in New Window, or a group for Open Group in New Window (its projects that no window has open). File → Close Window (⇧⌘W) or the red button closes a window: RAD asks first when terminal sessions run in it, and its projects close. Closing the last window quits RAD. The Window menu lists the windows; ⌘M minimizes the window, and Next Window (⌘`) brings the next RAD window to the front. At the next start, RAD opens every window that was open at quit, with its projects, view, size and place; a window on a display that is gone opens in the middle of the main display.

**Command palette.** Tap Shift two times quickly: both taps in half a second, with no other key between them. The command palette opens. It lists the menu commands that work in the view you are in, under the names of their menus, with their keys in that view. So Browse, Review and the Terminal view each show their own commands. Type to filter the list, select with ↑ and ↓, and press Enter (or click) to run the command. Esc clears the text; the next Esc closes the palette. Shift tapped twice works also while a terminal has focus. Shift held for a capital letter does not count.

**Narrow window.** Side panels keep the width you give them with a drag of their edge: the file tree and the outline in Browse, and the list and the Tree in Review. In a window too narrow for that, they get narrower, so the editor, the diff and the terminal keep at least 240 px; the Projects bar gets narrower below a window width of about 780 px. No side panel gets narrower than 160 px (the outline 140 px). Your widths are kept, and the panels get them back in a wider window. A drag in a narrow window saves the widths you then see. In a narrow list or Tree, rows cut their text with "…": a file name keeps its start, and in the Tree the author gives up its width first, then the date, then the badges.

**Stage and Commit.** Stage adds the checked files as they are on disk. Commit commits exactly the checked files (`git commit --only`): it adds the checked new files first, other staged files stay staged, and a rejected commit (for example by a hook) leaves the index as it was: the checked new files are taken out again. Commit refuses a staged deletion whose file is still on disk (for example after `git rm --cached`), because Git would commit the file as it is on disk; commit that change in the Terminal. Git runs with your login shell's `PATH`, so hooks find tools such as `npx` or `gpg` after a Finder launch. Any number of files fits: RAD gives Git the paths in a file. ⌘Enter in the message commits, as the Commit button does; while the button is off, ⌘Enter does nothing.

**Generate (commit message).** Review's Generate button runs `commit_message.command` in the worktree folder, with your login shell's environment. Its input (stdin) is the diff of the checked files as Commit would commit them (each file as it is on disk against HEAD), cut at 200 KB. It also gets `RAD_WORKTREE` (the folder) and `RAD_FILES` (the checked files, one per line). What it prints (stdout) becomes the commit message. An exit code other than 0, no output, or more than 2 minutes keeps your message and shows the error. A long error shows its last 8 lines, scrolled to the end, because a command such as Codex prints its error last. When the command ends, RAD stops the helpers it left running in its process group; after 2 minutes it stops the whole group. RAD writes nothing to Git while it generates (not even to `.git/objects`). The new text replaces the message, and ⌘Z brings your text back. Generate works on at most 2000 checked files. The example `scripts/commit-message-codex.sh` asks Codex (`codex exec`, read-only, nothing saved) for a summary line of at most 72 characters and short bullet points.

**Last commit's message.** The icon button with a clock, before Generate above the message box, puts the whole message of the last commit (HEAD) in the message box. It replaces the text, and ⌘Z brings your text back. On a branch with no commit yet it shows Git's error. The clock button and the message box are off, as Stage and Commit are, while no file is checked or while Stage or Commit runs.

Language Settings (Language menu) shows the servers per language: Java, Kotlin, TypeScript and Rust. It changes only the commands and JDK homes in `language_servers`; `args` and the rest of the file stay. `java_home` (Java and Kotlin) is written only when it has a value.

## 5 Terminal notes

- New shells start your login shell from the user database (`/opt/homebrew/bin/fish` on the test Mac) in the project folder.
- In the Terminal view, the top row has buttons, as Browse and Review have their buttons in their top rows. At its left end are Terminal and one button for each agent that is on in Agent Settings. At its right end are Rename, Split Right and Split Down. Terminal and the agent buttons show ▶ before their names, as Start Again does, and start that session in a new tab, as the New Session page does; when the New Session tab shows, the new tab takes its place. Their tooltips say what they start, for example "Start new Claude session". Rename (or a double-click on the session's tab) renames the session; a dialog asks for the new name. In a split tab it renames the half that has the focus. On the New Session tab Rename is grey. The line above the terminal shows the session's icon, the command that the session started with, and its folder. The command is what RAD runs in the login shell, such as `claude` or `claude --resume <id>`. A Terminal session shows the name of the shell, such as `fish`. A command of more than one line shows on one line. The session's name is on its tab only, so Rename changes the tab. An ended session also has Start Again at the right end of that line. Start Again keeps the session's tab in its place, and its name if you renamed it; the number is new. × on the session's tab, or ⌘W, ends the session and closes it; RAD asks first when it runs.
- The Terminal view has a row of tabs for the selected project: one tab for each of its sessions, with the command's icon, the session's name and number, and a dot that is green while the session runs and red when it ended. Each project has its own row and keeps its selected tab while RAD runs; the sessions of the other projects keep running. ⌘T, Terminal → New Session and the + after the last tab open the New Session tab at the end of the row, or select it. A project without a session shows only the New Session tab. × on a tab and ⌘W close it; for a running session RAD asks first. ⇧⌘[ and ⇧⌘] (Terminal → Previous Session and Next Session) select the tab before and after the selected one; after the last comes the first. They do not go to the terminal program. ⌥⇧⌘[ and ⌥⇧⌘] (Terminal → Move Session Left and Move Session Right) move the selected tab one place to the left or the right, and stop at the ends. They also do not go to the terminal program. A drag of a tab onto another tab moves it, as in Browse. A split tab moves with its two halves. The New Session tab stays at the end of the row: the keys and a drag do not move it, and a drop on it moves the dragged tab to the end. The new order stays while RAD runs. ⌥ and a digit are not shortcuts in RAD: they go to the terminal program. When the tabs do not fit, the row scrolls sideways and + stays at its right end. In Terminal and in Browse, the row scrolls to a tab when it becomes the selected one, and otherwise stays where you scrolled it.
- Terminal → Split Right (⌘D) and Split Down (⇧⌘D), or the buttons with these names in the top row, split the shown session's tab in two halves. The new half is on the right, or below, and runs a shell in the project folder. Each half has its own line above its terminal; Start Again on a line acts on its half. ⌘[ and ⌘] (Terminal → Switch Half) give the focus to the other half; a click in a half also gives it the focus. The command on the line of the other half is grey. The tab shows the icon, name, number and dot of the half that has the focus, and ⌘W, Rename and a double-click on the tab act on that half. When a half closes, the other half fills the tab. × on the tab closes both halves; when a half runs, RAD asks first. A tab has two halves at most: ⌘D and ⇧⌘D do nothing on a split tab and on the New Session tab, and the split buttons are grey there.
- The New Session page starts **Terminal** (your login shell), **Claude**, **Codex**, **OpenCode** (`opencode`), **Antigravity** (`agy`) or a command of `shell_commands` in the project folder, and the session's tab takes the place of the New Session tab. New Shell in a project's menu in the Projects bar and a justfile ▶ start their session at once, without the page. Claude and Codex open like folders: the arrow before them lists the 7 newest sessions started in the project folder (exactly that folder) that the agent's own resume list shows (not `claude -p` or `codex exec` runs, subagents or side chains), with their titles and ages (…more under them lists 7 more), and a click resumes one in a new session (`claude --resume <id>`, `codex resume <id>`). RAD reads them from `~/.claude/projects/` and `~/.codex/sessions/` (titles from `~/.codex/session_index.jsonl`), when a folder opens, when the selected project changes, and when the Terminal view or the New Session page shows. OpenCode and Antigravity have no folder: they keep their sessions in their own databases, and RAD does not read them. Terminal → Agent Settings… turns each agent's button on or off and sets the command that starts the agent; a resume uses that command too. A command runs as `<shell> -i -c` with your shell's prompt hooks (fish, zsh and bash), your command and `exec <shell> -l`, each on its own line. The prompt hooks are what the shell runs before a prompt: fish's `fish_prompt` event, zsh's `precmd`, bash's `PROMPT_COMMAND`. So direnv loads the project's `.envrc` before the command starts, and its lines show above the command; fish's greeting shows there too, unless you turned it off with `set -U fish_greeting`. Your shell runs the command with your `PATH` and aliases, so a Finder launch finds `claude` too, and when the program ends a new login shell takes over in the same session. In fish, zsh and bash that shell starts without direnv's `DIRENV_WATCHES`, so direnv loads `.envrc` again after the login profile, and the project's `PATH` entries come first there too. The command is not added to the shell's history. Limit: a program that Ctrl-C stops by its signal (for example `npm run dev`) ends the session in fish, zsh and bash 5; start such programs from the Terminal button. Each button and each session's tab shows the command's icon. Codex has no icon of its own and shows the plain terminal icon, as a command of `shell_commands` does. In a terminal, ⌘K clears it, and ⌘= ⌘- ⌘0 make its font bigger, smaller or as at the start. These are Ghostty's own keys, and each session keeps its own size. Shift+Enter goes to the program as Shift+Enter, as in Ghostty: in Claude it starts a new line.
- In the Terminal view, ⌘-click a path to open it. A file of the session's project opens in Browse, at the line after the path: `src/app/mod.rs:705`, `src/app/mod.rs:705:12` or `docs/a.md:23-34`, as Claude, compilers and stack traces write it. A relative path counts from the project folder, also after `cd`. Another file, or a folder, opens in its macOS app; a web link opens in the browser. Ghostty finds a path when it starts with `/`, `./`, `../` or `~/`, or when it has a dot, as `src/main.rs` has.
- In Browse, a justfile (named `justfile` in any letter case, or `.justfile`; not `*.just` modules) has a ▶ before each recipe line. A click starts a Terminal session named "just <recipe>" that runs `just --justfile <path> <recipe>` (the path from the project folder) and shows the Terminal view; just runs the recipe in the justfile's folder. A recipe that needs arguments runs anyway, and just prints its usage. RAD finds the recipe lines itself: a line at column 0 like `name args: deps` or `@name:` (not `x := …`, `alias`, `set`, comments, attributes, recipe bodies or multi-line strings). A justfile whose path contains `'` or `\` has no ▶, because no quoting of such a path is safe in every shell.
- In Browse, the bar under the editor and the outline shows, on the left, the language server of a Java, Kotlin, TypeScript, JavaScript or Rust file and its state, for example "Java (JDT LS) ready". While the server starts, it shows the server's messages, such as an import's progress. When the server failed, or the project did not import (for example a Gradle build that needs credentials RAD's environment lacks), it says "failed", with Details… next to it. Details… opens a popup with the whole error and Copy, Settings… and Restart. Without the import, Go to Definition and Find References find nothing. Hover the text for the whole message. This bar is the only place for these messages, and it stays at the bottom when the list of definitions or references opens above it.
- In Browse, Copy Path at the right of the bar under the editor (or ⌥⌘C, Edit → Copy Path, or Copy Path in the editor's right-click menu) copies a reference to the open file for a terminal or an AI prompt: its path from the project folder (where terminals start) with the selected lines, for example `docs/Foo.md:23-34` (one line: `docs/Foo.md:23`; no selection: the path only). A file outside the project folder but in its Git checkout gets its absolute path. A file outside both, such as a Rust crate's source that Go to Definition opened, a library class or a Git snapshot has no reference: the button is not there, and Copy Path is off.
- In Browse, the Definition and References buttons are in the top row, before Outline, because they belong to the file in the editor as the outline does. They open and close the list of definitions or references under the editor. The Definition button shows only where Go to Definition leads to a definition. A moment after the caret stops, RAD asks the file's language server. The button does not show on a declaration (there ⌘B lists its references), where nothing is declared, while the server is not ready, or while the text has unsaved changes. The References button always shows.
- In Browse, the Show button (a funnel) at the left end of the top row opens a popup with three checkboxes. Build folders shows the folders named `target`, `build`, `out`, `dist`, `node_modules`, `.gradle` or `.kotlin`, at any depth. Hidden files shows the files and folders whose names start with a dot. Compact folders joins a chain of single folders on one row. The boxes change nothing until you click Apply. Apply saves them in `config.json`, the file tree of every window follows, and the open folders stay open. A click outside the popup closes it without changes. The View menu has the same three options: Show Build Folders, Show Hidden Files and Compact Folders. Each has a check mark while it is on. A choice in the menu applies at once and is saved. The tree never shows `.git` and `.DS_Store`. A file that the tree hides has no row; Go to File still opens it.
- Right-click a file or folder in Browse's file tree for Copy Path, Reveal in Finder (a Finder window with it selected; off when it is gone) and, for a file, Open with Default App, which opens it in the app that macOS opens it with (`open`), for example a PDF in Preview. When Browse cannot show a file as text (a binary file, or a file larger than 8 MB), an Open with Default App button under its message does the same. Right-click a file in Review's list for Copy Path and Open in Browse (off for a deleted file). A project's right-click menu in the Projects bar starts with Copy Path and Reveal in Finder. Copy Path copies Browse's path from the project folder, Review's path as its list shows it (from the repository folder), and a project's full folder path. A project's menu also has New Shell: it opens the project in this window when it is closed, selects it, and starts a shell in the Terminal view; a project open in another window has Show Window instead.
- In Browse, a Markdown file (`.md` or `.markdown`, in any letter case) has a Preview button in the top row, before Outline. Preview shows the file formatted, in place of its text; unsaved changes show too. It shows the pictures of files on disk (a path from the Markdown file's folder) and `data:` pictures, but not pictures from the web. A click on Preview again shows the text. ⇧⌘V (View → Toggle Preview) does the same; for an SVG file it switches between the picture and the source. Find in File (⌘F), edit mode (⌘E), an outline item and a search match also show the text. Browse shows a button only for a file that it works for. The Outline button and the outline are only there for a Java, Kotlin, Rust, YAML, JSON, TOML, Markdown or shell file; for other files ⌘O and View → Toggle Outline are off, and the outline comes back with the next file that has one. The Definition and References buttons, Go to Definition and Find References in the editor's right-click menu, and ⌘-click are only there for a file that has a language server (Java, Kotlin, TypeScript, JavaScript and Rust).
- In Browse, a PNG, JPEG, GIF, WebP, BMP, ICO, TIFF or SVG file shows as a picture. Transparent parts show on a white and grey checkerboard. At first the picture fits the editor area (Fit). A small picture keeps its own size: Fit does not make it bigger. The bar under the editor has three buttons before Copy Path: − (zoom out), a middle button that shows "Fit" or the zoom in percent, and + (zoom in). − and + go through 10%, 25%, 50%, 75%, 100%, 150%, 200%, 300%, 400%, 600%, 800%, 1200% and 1600%. From Fit they go to the next step above or below the size that Fit shows. At 10% the − button is grey, and at 1600% the + button. The middle button switches between Fit and 100%. At 100% one pixel of the picture takes one point of the screen; an SVG shows at its own size. A picture larger than the area scrolls. After a click on the picture, ⌘= or ⌘+ zooms in, ⌘- zooms out and ⌘0 goes back to Fit. In other places these keys change the font size. Each tab has its own zoom. A new tab starts at Fit, and RAD does not save the zoom when it quits.
- The editor colors the syntax of Java, Kotlin, Rust, TypeScript, TSX, JavaScript (with JSDoc), Python, Go, Swift, C, C++, HTML, CSS and SCSS, SQL, Makefiles, diffs and patches, Astro, YAML, TOML, JSON, Markdown and shell files.
- In Browse, a click on a file in the tree shows it in the preview tab, whose name is in italic. A click on another file shows that file in the same tab, so a look through many files adds no tabs. A double click on the file or on its tab, edit mode (⌘E or the Edit button) or a move of the tab keeps the tab: its name is no longer in italic, and the next click opens a new preview tab at the end. A click on a file that has a tab already shows that tab. Go to File, Find in Project, Go to Definition and Find References open tabs that stay. Each project has at most one preview tab; after RAD starts again, it is still the preview tab. The preview tab is not the Preview button, which shows a Markdown file formatted.
- In Browse, the line above the editor shows the path of the open file from the project folder. The Locate button (a crosshair) left of the path shows the file in the file tree: the folders above it open, its row is selected, and the tree scrolls to it. Locate at the left end of the bar under the editor, left of the language server's state, and Navigate → Locate in Project Tree do the same. When Find in Project is open, the file tree comes back. Go to File (⌘K) also locates the file it opens. Only a file in the project folder that the file tree shows has the buttons: a Git snapshot, a Java or Kotlin library class, a file outside the project, such as a Rust crate's source, and a file that the tree hides have none.
- In Browse, ⇧⌘[ and ⇧⌘] (Navigate → Previous Tab and Next Tab) show the tab before and after the active one; after the last tab comes the first. ⌥⇧⌘[ and ⌥⇧⌘] (Navigate → Move Tab Left and Move Tab Right) move the active tab one place to the left or the right. They stop at the first and at the last tab. A drag of a tab onto another tab puts it in the place of that tab: after it when it moves right, and before it when it moves left. While you drag, the tab under the mouse gets a colored background and a line on that side. A drop on the empty part of the bar moves the tab to the end. The dropped tab shows. When the moved tab goes out of view, the bar scrolls to it. After RAD starts again, the tabs have the new order. ⌃⌘↓ and ⌃⌘↑ (Navigate → Next File and Previous File) show the next and the previous file of the file tree in the preview tab, as a click on the file does. The order is the order of the tree's rows, from top to bottom. They skip folders and the files in closed folders, and they stop at the last and at the first file. A step starts at the file of the active tab. When the tree has no row for that file, ⌃⌘↓ shows the first file and ⌃⌘↑ shows the last. The tree selects the file and scrolls only when its row is out of view. Find in Project stays open. ⌥ and a digit are not shortcuts: in the editor and in a search field they type what the keyboard layout gives, such as [ ] { } or | on some layouts. In the editor, ⌘← and ⌘→ still go to the start and the end of the line. ⌘L (Navigate → Go to Line…) asks for a line, or line:column, and shows it in the active tab. Go to File (⌘K) lists the recent files while its field is empty: the files shown in a tab since RAD started, newest first, without the active one. So ⌘K and Enter show the file before. When you type, the files whose name is the text (also without its extension, in any case) come first, then the files whose name starts with it, then the files whose name has its letters in order, and last the files that match only by their path. Go to File also lists the files that Git ignores, after the other files of the same kind of match. It does not list the build folders (`target`, `build`, `out`, `node_modules`, `.gradle`, `.idea`, `.kotlin`, `bin`) or `.DS_Store`, and Find in Project skips what Git ignores. Go to File also takes a line after the file: `file:12`, `file:12:5` or `file:23-34`, as Copy Path, compilers and stack traces write them. Paste one and press Enter to see that line; a path may also start with the project folder. ⌘B (or ⌘-click) on a declaration lists its references, as in IntelliJ. Esc in Find in Project (⌘⇧F) closes it and brings back the file tree, as its X does. The Find in Project… button, and the Definition and References buttons in the top row, show what is open, as Outline does: a click on the button of the open panel or list closes it. ⌘⇧F always shows the panel with the caret in its field, and ⌘B and ⌘U always ask again.
- In Browse, Find in File (⌘F) opens the find bar of the active tab. In its field, Enter goes to the next match and ⇧Enter to the one before. ⌘G and ⇧⌘G (Edit → Find Next and Find Previous) do the same, also while the text has the focus. When the find bar is closed, they open it with the selected text or the last search.
- In Browse, a file opens read-only. ⌘E (Edit → Toggle Edit Mode), or the Edit button in the bar under the editor (left of Copy Path), puts the file of the active tab in edit mode: the tab's name turns bold, the button reads View, and you can change the text. ⌘E again, or View, saves the changes and makes the file read-only. Each tab has its own edit mode. A dot in the tab shows unsaved changes. ⌘S (File → Save) saves them. RAD also saves them when the editor loses focus: when you click outside the text, show another tab, view or project, or go to another window or app. RAD saves them before it leaves edit mode, closes the tab, the project or the window, quits, or runs a justfile recipe (▶). When RAD cannot write the file, a note says why, and the tab, project or window stays open. Go to Definition, Find References and the Outline do not jump while the text has unsaved changes; save first. In edit mode, ⌘] and ⌘[ indent and outdent the line of the caret, or the lines of the selection. While a tab has unsaved changes, a change of the file on disk does not replace them; the editor header shows a warning, and the save replaces the file on disk. Git snapshots, Java and Kotlin library classes, files outside the project folder and its Git checkout (such as a Rust crate's source that Go to Definition opened), pictures and files that are not valid UTF-8 stay read-only and have no Edit button; for an SVG, edit mode shows its source. A dependency's source in the project folder, such as a file in `node_modules`, is a normal file: edit mode can change it.
- RAD does not change your shell files, `PATH` or terminal preferences.
- Menus, dialogs and notes draw over the terminal. The terminal keeps running under them and shows new output.
- Each note has one of two icons. A green check shows that an action worked, for example Push in Review. A red cross shows that something failed or cannot be done. The dialog that shows a failed Git action in Review also has the red cross.
- Quitting RAD asks once before it stops the running sessions of all windows; closing a window asks about the sessions of that window. Quitting from the Dock or at logout cannot be cancelled by RAD; sessions are then stopped without a prompt, and RAD still saves its windows, its tab state and the unsaved changes in Browse.
