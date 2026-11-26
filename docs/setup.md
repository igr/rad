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
./scripts/package-app.sh          # -> dist/Vibe Control Room.app
open "dist/Vibe Control Room.app"
```

The bundle is ad-hoc signed for this Mac. It is not notarized. To distribute it, sign it with a Developer ID certificate and notarize it (`codesign --options runtime`, `xcrun notarytool submit`); this was not done.

## 3 Language servers (Java and Kotlin)

VCR uses the servers you install. It does not download or update them.

### Java: Eclipse JDT LS

```sh
brew install jdtls
```

JDT LS 1.63 needs **Java 25 or newer to run** (your projects can use any JDK). VCR finds the newest installed Java 25+ with `/usr/libexec/java_home`. If none is found, install one (for example Temurin 25) or set it in **Language → Language Settings…**.

### Kotlin: official Kotlin LSP (Alpha)

Either install it with Homebrew (`brew install JetBrains/utils/kotlin-lsp`, provides `kotlin-lsp`), or use the pinned build:

```sh
./scripts/bootstrap-kotlin-lsp.sh   # -> .tools/kotlin-lsp/271.2085.0, SHA-256 checked
```

Then open **Language → Language Settings…** and choose `.tools/kotlin-lsp/271.2085.0/bin/intellij-server` as the Kotlin LSP executable. The tested version is 271.2085.0.

### What the servers write

- JDT LS state, Kotlin LSP state and its index go to VCR's cache directory, not into your projects.
- VCR starts JDT LS so it does not create `.project`, `.classpath` or `.settings/` in your projects, and does not rebuild `target/classes`.
- Both servers create `<project>/.gradle/` when they import a Gradle project that was never built. This is a Gradle effect and cannot be turned off.

## 4 Data locations

| What | Where |
| --- | --- |
| Workspaces | `~/Library/Application Support/VCR/workspaces/<id>.json` |
| Last open workspace | `~/Library/Application Support/VCR/app-state.json` |
| Language settings | `~/Library/Application Support/VCR/language-settings.json` |
| Language server state and indexes | `~/Library/Application Support/VCR/cache/` (safe to delete; rebuilt) |
| Logs | `~/Library/Application Support/VCR/logs/` (`vcr.log`, one file per language server) |

Set `VCR_DATA_DIR=/some/dir` to use another location (useful for tests).

Workspace files are versioned JSON written atomically. A file from a newer VCR version is never overwritten.

## 5 Terminal notes

- New shells start your login shell from the user database (`/opt/homebrew/bin/fish` on the test Mac) in the project folder.
- Saved commands (**Terminal → Launch Settings…**) store an executable, arguments, a start folder and non-secret environment overrides. VCR finds the executable with your login shell's `PATH`, so a Finder launch finds `claude` too.
- VCR does not change your shell files, `PATH` or terminal preferences.
- Quitting VCR or closing its window asks before it stops running sessions. Quitting from the Dock or at logout cannot be cancelled by VCR; sessions are then stopped without a prompt.
