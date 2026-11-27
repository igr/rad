# Config folder, theme colors, Projects bar toggle and new name (design)

Date: 2026-11-26. Approved by the owner in conversation ("yes").

## Intent

The owner wants VCR's settings in one editable JSON file in `~/.config/vcr/`, colors they can tune, a Projects bar they can hide, a clearly visible active project, a striped file list, and the app's real name: **VCR (Vibe Control Review)**.

## What gets built

- **Name.** Short name **VCR**, long name **Vibe Control Review**. Menus "About VCR" and "Quit VCR"; the bundle is `dist/VCR.app` (`CFBundleName`/`CFBundleDisplayName` "VCR"). The bundle identifier stays `dev.vcr.VibeControlRoom`, so macOS keeps the app's permissions. Docs use the new name (the original `VCR_DEVELOPMENT_PLAN.md` stays as written).
- **Config folder** `~/.config/vcr/`:
  - `config.json`: `language_servers` (moved from `language-settings.json`) and `theme`.
  - `workspaces/<id>.json` and `app-state.json` (last workspace).
  - Logs and language-server caches stay in `~/Library/Application Support/VCR`.
  - First start: VCR copies workspaces and `app-state.json` from the old folder, and turns `language-settings.json` into `config.json`. The old files stay as a backup.
  - A missing `config.json` is written with defaults. VCR reads it again when its window becomes active.
  - `VCR_CONFIG_DIR` overrides the folder. `VCR_DATA_DIR` alone keeps everything in that folder, as before (test isolation).
- **Theme section:**

  ```json
  "theme": {
    "appearance": "system",
    "light": { "projects_background": "#f3f4f6", "projects_active": "#dbeafe", "file_list_stripe": "#0000000a" },
    "dark":  { "projects_background": "#18181b", "projects_active": "#1e3a5f", "file_list_stripe": "#ffffff0d" }
  }
  ```

  Colors are `#rrggbb` or `#rrggbbaa`. `appearance` is `system`, `light` or `dark`. `file_list_stripe: null` turns stripes off.
- **Projects bar toggle:** a title-bar button at the left, View → Toggle Projects, ⌃⌘S. Saved per workspace.
- **Active project:** its row uses `projects_active`; the bar uses `projects_background`.
- **Stripes:** every second row of the Browse file tree uses `file_list_stripe`.

## Non-goals

- No settings UI for the theme (the file is the UI).
- No other color keys in this change; no file watcher for the config folder.
- No change to logs or caches.

## Constraints

- Never overwrite a file VCR cannot read (invalid JSON, newer format): use defaults and show a note.
- An invalid color falls back to its default with a note; other values still apply.
- No new dependencies.

## Approaches

1. **One `config.json`, loaded at start and on window activation (chosen).** Simple, and edits apply without a restart.
2. Watch the config folder for changes. Rejected: a watcher for one file adds code for little gain over reload on activation.
3. Keep `language-settings.json` and add a separate `theme.json`. Rejected: the owner asked for the app config as one JSON file.

## Left to the builder

Default colors in detail, the toggle icon, how the palette reaches the views.
