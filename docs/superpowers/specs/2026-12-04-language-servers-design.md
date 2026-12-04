# TypeScript and Rust servers, Language Settings per language, more colors (design, 2026-12-04)

## Intent

The owner wants Definition, References and ⌘-click in TypeScript, JavaScript and Rust files, as in Java and Kotlin files, with the standard server of each language. Language Settings shows its fields per language. More languages get syntax colors.

## Approaches

- TypeScript:
  - **TypeScript 7's own server** (chosen by the owner): `tsc --lsp --stdio` of TypeScript 7.0 (July 2026), Microsoft's compiler written in Go. Official and fast. It needs TypeScript 7 (`npm install -g typescript`). A `tsc` of TypeScript 6 or older has no `--lsp`. Microsoft's pages do not give the command; the builder checks it with a real TypeScript 7.
  - `typescript-language-server --stdio`: the community server that most editors used before TypeScript 7. It works with any TypeScript version, but it is a second program around tsserver.
- Rust: rust-analyzer, the Rust project's own server. There is no other real choice.
- Grouping: `config.json` already has one entry per language under `language_servers`. Only the Language Settings dialog is a flat list, so the grouping goes there.

## Design

- **Language Settings**: one group per language, with the language name as a heading:
  - Java: JDT LS executable, Java runtime for JDT LS.
  - Kotlin: Kotlin LSP executable, JAVA_HOME for the Kotlin LSP (optional).
  - TypeScript: TypeScript 7 executable (`tsc`).
  - Rust: rust-analyzer executable.
  Each executable keeps Choose… and its "Found: …" note.
- **config.json**: `language_servers` gets `"typescript": {"command": "tsc", "args": []}` and `"rust": {"command": "rust-analyzer", "args": []}`. A file without them gets these defaults, not empty commands. `java_home` is written only when it has a value, so TypeScript and Rust have no `java_home`. (Builder's call.)
- **Files**: the TypeScript server takes `.ts .mts .cts` (`typescript`), `.tsx` (`typescriptreact`), `.js .mjs .cjs` (`javascript`) and `.jsx` (`javascriptreact`). The Rust server takes `.rs`.
- **Server root** (one server per root):
  - TypeScript: the outermost folder in the project with `package.json`, `tsconfig.json` or `jsconfig.json`; with none, the project folder. So a monorepo gets one server, not one per package. (Builder's call: the first proposal said "nearest".)
  - Rust: the nearest folder whose `Cargo.toml` has a `[workspace]` table, as Cargo finds it; else the nearest folder with `Cargo.toml`. (Changed after the final review: "outermost" gave a `fuzz/` crate with its own workspace to the outer workspace.) No `Cargo.toml`: no server, and the bar under the editor says why.
  - Language → Set Build Root… stays for Java and Kotlin only.
- **Launch**: RAD adds `--lsp --stdio` for TypeScript. rust-analyzer needs no arguments. The `args` from `config.json` come after. When the TypeScript server stops at once, the note says that it needs TypeScript 7 or newer (`npm install -g typescript`).
- **rust-analyzer settings** (initialization options, and the answer to `workspace/configuration`): `cargo.targetDir` in the server's state directory in RAD's cache, so its builds do not go into the project's `target/`; `checkOnSave` off, because RAD shows no diagnostics.
- **File changes**: RAD tells each server about changed files of its own kinds, as it does for Java and Kotlin: TypeScript and JavaScript files, `package.json`, `tsconfig.json` and `jsconfig.json` for TypeScript; `.rs`, `Cargo.toml` and `Cargo.lock` for Rust.
- **Bar under the editor**: as for Java and Kotlin, for example "TypeScript 7 · web (Node)" and "rust-analyzer · rad (Cargo)".
- Definition, References and ⌘-click then work in these files. The buttons show by the existing rule (`Backend::for_uri`).
- **Syntax colors** (gpui-kit features, plus RAD's file-name rules): TypeScript (`.ts .mts .cts`), TSX, JavaScript (`.js .mjs .cjs .jsx`) with JSDoc, Python (`.py .pyi`), Go, Swift, C (`.c .h`), C++ (`.cpp .cc .cxx .hpp .hh .hxx`), HTML (`.html .htm`), CSS (`.css .scss`), SQL, Make (`Makefile`, `.mk`), Diff (`.diff .patch`) and Astro. These get colors only.

## Not in this change

Outline for the new languages; servers for other languages; diagnostics.

## Tests

- `document.rs`: the language of each new file name.
- `language/mod.rs`: `Backend::for_uri`, the `languageId` of each file kind, restarts after a changed TypeScript or Rust command, file events per server.
- `build_root.rs`: the TypeScript root (outermost, fallback to the project folder) and the Rust root (nearest workspace, nearest `Cargo.toml`, none).
- `launch.rs`: the launch plans and the rust-analyzer settings.
- `config.rs`: the defaults for a file without the new entries; no `java_home` when it has no value.
- Live tests (ignored, like the ones for JDT LS and Kotlin LSP): rust-analyzer and TypeScript 7 each find a definition in a small project.
- Manual check: the dialog, Definition and References in RAD's own Rust code and in a TypeScript project, the colors.
