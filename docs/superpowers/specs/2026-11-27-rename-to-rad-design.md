# Rename VCR to RAD — design

Status: approved by the owner on 2026-11-27 ("bundle ID is dev.oblac.rad, everything else is ok"). A small change; short design.

## Intent

The app is now called RAD. Everything that names the current app, its files or its folders says RAD. There is no long form.

## Goals

- Visible name "RAD": the app menu (RAD, About RAD, Quit RAD), the window title (`<workspace> — RAD`), the About text, dialogs, notes, the log line and the LSP `clientInfo`.
- Cargo package and binary `rad`. Bundle `dist/RAD.app` with `CFBundleName` and `CFBundleDisplayName` "RAD", `CFBundleExecutable` `rad`. Bundle identifier and GPUI `app_id`: `dev.oblac.rad`.
- The app icon shows the letters "RAD" (`assets/AppIcon.icns` rendered again).
- Config folder `~/.config/rad`. Data folder `~/Library/Application Support/RAD`. Environment variables `RAD_CONFIG_DIR`, `RAD_DATA_DIR` and, for the live tests, `RAD_KOTLIN_LSP`. Log file `rad.log`. Lock file `.rad-lock`. Temporary names start with `rad-`.
- Internal names follow: `RadWindow`, key contexts `RadWorkspace` and `RadBrowse`, action namespace `rad`, element ids.
- Scripts, the `justfile`, test fixtures and the current docs (README, setup, manual checks, support matrix, compatibility, the current-state parts of progress) say RAD. `THIRD_PARTY_NOTICES.md` is generated again.
- The owner's data: `~/Library/Application Support/VCR` is renamed once to `~/Library/Application Support/RAD`. On the first start, RAD copies the workspaces and the app state from there into `~/.config/rad` and turns `language-settings.json` into `config.json`. The code for this exists already. Nothing moves while VCR or RAD runs. If `~/.config/vcr` exists (a build of b64080a ran), it holds the newest data, and the owner decides first.
- The repo folder `~/prj/igr/vcr` becomes `~/prj/igr/rad`.

## Non-goals

- No fallback in code to the old environment variables or the old folders. There is one user, and the data folder is renamed once by hand.
- Dated records keep the old name: `VCR_DEVELOPMENT_PLAN.md` (also its file name), the specs and plans in `docs/superpowers/`, the dated sections of `docs/progress.md`, the dated results in `docs/manual-checks.md`, `docs/lsp-track-b.md` and the screenshots.

## Approaches (the owner's data in `~/Library/Application Support/VCR`)

1. **Rename the folder once (picked by the owner).** No new code. The existing first-start copy (data folder to config folder) does the rest.
2. RAD copies from the VCR folder on its first start. New code that knows the old name and must not run in test runs. The old folder stays as a backup.
3. Start fresh. The owner adds the projects and the language settings again.

## Constraints

- Ask the owner before each commit. No GUI runs while the owner is present.
- Do not read or change the owner's real config or data, except the approved folder rename.
- The repo folder rename is the last action of the session, because the session runs in that folder. The Claude Code project memory is copied to the new folder's slot before it.
- The cargo build cache moves with the folder, so the first build there can take some minutes.

## Left to the builder

- Exact wording. A README line says that RAD was called VCR until 2026-11-27.
- Which parts of mixed files (manual checks, progress) are dated and keep the old name.
- The log filter keys on the crate name, so it must follow the rename.
