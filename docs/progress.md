# Progress

Plan: `VCR_DEVELOPMENT_PLAN.md`. Machine: Apple M4 Max, macOS 27.2.1, arm64.

## Milestones

| Milestone | Status | Evidence |
| --- | --- | --- |
| M0 Repository and environment | Done | `cargo build` and launch on the Mac; prerequisites below |
| M1 Technical proof | Done | `docs/compatibility.md`, `docs/lsp-track-b.md`; terminal, Editor and Diff in one window |
| M2 Workspace foundation | Done | Sidebar, three persistent views, add/remove/select, save/reopen (GUI checks #13, #17, #22) |
| M3 Code browsing | Done | Live LSP tests; GUI checks #18–#21 (Java and Kotlin) |
| M4 Terminal sessions | Done, with a terminal input limit | GUI checks #7–#17; Option/dead keys/IME unsupported by the terminal component (#24) |
| M5 Git Review | Done | Fixture matrix test against real Git; GUI checks #2–#6, #25 |
| M6 Integrated workflow | Done | Walkthrough with Claude Code in `docs/manual-checks.md`; JDT LS crash and restart (#21); Finder-like launch (#1) |
| M7 Local release handoff | Done (ad-hoc signed, not notarized) | `dist/RAD.app`, setup docs, notices, support matrix, screenshots (removed on 2026-12-01: stale) |

## Rule for GUI testing

Interactive GUI checks (clicks, keystrokes) run only when the owner says they are away from the Mac. On 2026-11-26 a test keystroke went to another app. Since then a guarded helper sends keys only to RAD's process and refuses clicks unless RAD is frontmost and owns the window under the pointer (it waits out notification banners).

## Decisions

- Terminal: `gpui-libghostty` 0.4.1-rc.1 over Xuanwo `gpui-ghostty` (GPUI compatibility without patches). See compatibility.md.
- Rust pinned to 1.98.1 (Zed's pin for the GPUI snapshot).
- Zig and the Kotlin LSP are installed project-locally under `.tools/` by checksum-verified scripts; nothing is installed globally.
- LSP positions: RAD converts all positions itself (UTF-16), because GPUI Kit's editor treats LSP `character` as Unicode scalar count.
- Editor gets byte offsets only; CRLF is kept in the editor text.
- Language servers are started lazily, one per (backend, build root), in their own process group; RAD kills only that group.
- JDT metadata kept out of projects with a JVM property; autobuild off; Java 25 runtime for JDT.
- Exit status for saved CLI launches comes from a `/bin/sh` wrapper (Ghostty cannot report it on macOS).
- Refresh-on-focus keeps the previous discovery result while re-checking (fixes Review selection being cleared).
- Workspace metadata: versioned JSON, atomic writes, unsupported versions are never overwritten. `RAD_DATA_DIR` overrides the location (used for tests).
- Diffs against working files (Changes, Conflicts) and the line counts of Changes read a private copy of the index (`GIT_INDEX_FILE`). Porcelain `git diff` writes the index it reads when a file was touched but not changed, even with `GIT_OPTIONAL_LOCKS=0`; that write could make a concurrent `git add` or `git commit` fail on `index.lock`. The copy is no clone, because macOS reports a clone as a change of the index, and it keeps the time of the index.

## Commands run (latest results)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --all-targets --locked -- -D warnings` | clean |
| `cargo test --locked` | 172 passed, 4 ignored (3 live LSP, 1 live Finder environment) (2026-11-29, after the phase 3 clean-up) |
| `./scripts/package-app.sh` | `dist/RAD.app`, ad-hoc signed, `codesign --verify --strict` passes |
| `cargo test --bin rad live_ -- --ignored --test-threads=1` | 4 passed: JDT, Kotlin, mixed, and `live_finder_environment_finds_user_tools` (normal environment) (2026-11-27, after the rename to RAD) |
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

## GUI run (2026-11-26) and fix pass

All 26 checks in `docs/manual-checks.md` ran on the packaged app with a Finder-like launch. 25 passed (#6, #14, #21 and #23 after a fix below) and 1 failed because of the terminal component (#24). In #18, scroll restore was not exercised.

| Finding | Fix | Evidence |
| --- | --- | --- |
| Every saved command (for example Claude) failed at once: `shell:` reached bash | One program invocation through `/usr/bin/env … /bin/sh -c '…; printf status'` | `program_command_survives_ghosttys_macos_login_wrapper` (runs Ghostty's `bash -c "exec -l …"`; RED→GREEN); GUI #14 |
| Open in Browse ignored the picked line: pressing the button cleared the diff selection | Button row marked `keep_text_selection` | GUI #6 before/after |
| Go to File (Cmd-P) did not focus its field; New/Rename Workspace the same | Focus the field after the dialog opens (opening moves focus to the dialog) | GUI before/after for Go to File; name dialogs share the change, not re-checked in the GUI |
| Restart on one project also restarted servers of other projects in the same Git worktree | Match only servers whose build root contains or is inside the project | `restart_reaches_only_the_projects_own_servers` (RED→GREEN) |
| Light/dark change while running was ignored | Observe window appearance and resync the theme | GUI #23 before/after |

Found and documented, not changed:

- Option acts as Alt in the terminal; no dead keys or IME (`gpui-libghostty` limit).
- Claude Code's own Java LSP plugin writes Eclipse metadata into the project (its JDT LS, not VCR's).
- Pick a diff line by clicking its line number (the button tooltip says so).

## Review branch views (2026-11-26)

Review has a three-way switch: **Uncommitted** (as before), **Branch commits** (merge base with the base branch → HEAD) and **Branch + uncommitted** (merge base → working files, untracked files included). Change base… sets the base for each worktree; the default is `main`, then `master`. Design: `docs/superpowers/specs/2026-11-26-review-branch-views-design.md`. Plan: `docs/superpowers/plans/2026-11-26-review-branch-views.md`.

| Test | Proves |
| --- | --- |
| `parses_raw_records_with_renames_modes_submodules_and_odd_names` | `git diff --raw -z` records become rows: renames, mode-only, submodules, odd names |
| `branch_commits_use_the_merge_base_not_the_base_tip` | Commits on `main` after the split are not in the branch diff |
| `branch_all_compares_the_merge_base_with_working_files` | Staged, unstaged and untracked work joins the branch diff |
| `base_choice_and_notes` | Typed bases, invalid text, a missing base, unborn and on-base cases |
| `master_is_the_fallback_and_unrelated_history_is_a_note` | `master` as the default; no common commit; no default base |
| `every_branch_patch_in_the_fixtures_loads` | Every branch patch shape loads and parses |
| `browse_target_maps_each_category_and_side` | The Open in Browse target for every category and side |
| `review_mode_and_bases_default_and_round_trip` | Old workspaces load; the mode and the bases persist |
| `working_tree_diffs_never_write_the_index` | Working-file diffs never write `.git/index` (see Decisions) |

A fresh review found no critical issues and three important ones, all fixed with a failing test first:

| Finding | Fix | Test |
| --- | --- | --- |
| In Branch + uncommitted, a path deleted on the branch and back on disk gave two rows with one identity; the open diff could jump to the other row | Untracked rows keep the Untracked category | `branch_all_compares_the_merge_base_with_working_files` |
| A base such as `^main` passed `rev-parse --verify` and left the worktree in a failed state without Change base… | Only a bare commit id counts as resolved; the failure row has Change base… | `base_choice_and_notes` |
| Working-file diffs wrote `.git/index` (also before this change, for Unstaged patches) | Private index copy | `working_tree_diffs_never_write_the_index` |

The GUI checks #27–#31 in `docs/manual-checks.md` are not run yet (the owner was at the Mac).

## Config folder, theme and Projects bar (2026-11-26)

The app is now **VCR (Vibe Control Review)** (`dist/VCR.app`; the bundle identifier is unchanged). Config and workspaces live in `~/.config/vcr/`: `config.json` holds the language servers and a `theme` section (appearance, Projects bar colors, file-tree stripe), and VCR reads it again when its window becomes active. On the first start VCR copies the old workspaces and turns `language-settings.json` into `config.json`. The Projects bar can be hidden (title-bar button, View → Toggle Projects, ⌃⌘S); the active project has a clear background; every second file-tree row has a soft background. Design: `docs/superpowers/specs/2026-11-26-config-theme-projects-bar-design.md`. Plan: `docs/superpowers/plans/2026-11-26-config-theme-projects-bar.md`.

| Test | Proves |
| --- | --- |
| `config_dir_prefers_overrides` | `VCR_CONFIG_DIR`, then `VCR_DATA_DIR`, then `~/.config/vcr` |
| `legacy_files_are_copied_once` | Old workspaces and app state are copied once; old files stay; later edits are kept |
| `missing_config_is_written_with_defaults` | A first start writes a complete `config.json` |
| `legacy_language_settings_become_config` | Old language settings move into `config.json` |
| `invalid_config_is_never_overwritten` | Invalid JSON or a newer format: defaults and a note; the file stays byte-identical |
| `saving_language_servers_keeps_the_theme` | The Language Settings dialog keeps hand-edited theme values |
| `bad_colors_fall_back_per_key` | One bad color falls back alone, with a note; `null` turns stripes off |
| `colors_parse_six_and_eight_digit_hex` | `#rrggbb` and `#rrggbbaa` only |
| `sidebar_visible_defaults_to_true` | Old workspaces show the bar; the hidden state persists |

A fresh review found no critical issues and four important ones, all fixed:

| Finding | Fix | Test |
| --- | --- | --- |
| In light mode the selected file had the stripe's color; hover replaced the stripe; the Projects hover was invisible | Kit list selection (tint and border), a faint text-color hover over a striped wrapper, Projects hover from `projects_active` | `selection_and_hover_stay_visible_on_stripes_and_the_projects_bar` |
| A wrong type in `theme` rejected the whole file, so custom language servers fell back to the defaults | Each section and key is read on its own | `a_wrong_type_in_theme_keeps_the_language_servers` |
| Language Settings saved stale values (including `args` it cannot edit) over hand edits; reload ignored server changes | Save changes only the dialog's fields in the file's current section; the dialog opens with the file's values; reload applies changed servers | `saving_server_fields_keeps_args_and_the_rest_of_the_file` |
| Toggling the Projects bar reset the scroll position of the file tree and other lists | The layout keeps the same elements and only hides the bar's panel | Manual check #32 (no UI test seam) |

The GUI checks #32–#37 are not run yet.

## Rename to RAD (2026-11-27)

The app is now **RAD** (`dist/RAD.app`, bundle identifier `dev.oblac.rad`). It was called VCR (Vibe Control Review) until 2026-11-27. Config and workspaces live in `~/.config/rad/`; logs and caches live in `~/Library/Application Support/RAD/`. The overrides are `RAD_CONFIG_DIR` and `RAD_DATA_DIR`. The app icon shows "RAD". Dated records (the original plan, the specs and plans, the dated sections above) keep the old name. Design: `docs/superpowers/specs/2026-11-27-rename-to-rad-design.md`. Plan: `docs/superpowers/plans/2026-11-27-rename-to-rad.md`.

| Test | Proves |
| --- | --- |
| `config_dir_prefers_overrides` | `RAD_CONFIG_DIR`, then `RAD_DATA_DIR`, then `~/.config/rad` (RED→GREEN) |
| `data_dir_prefers_the_override` | `RAD_DATA_DIR`, then `~/Library/Application Support/RAD` (RED→GREEN) |
| `only_rads_own_debug_logs_pass` | Debug lines of the `rad` crate reach `rad.log`; other crates log from Info up (RED→GREEN) |
| `lock_is_released_on_drop_and_waits_briefly` | Language server state folders are locked with `.rad-lock` (RED→GREEN) |

After the merge, the owner's `~/Library/Application Support/VCR` is renamed to `~/Library/Application Support/RAD`. On the first start, RAD copies the workspaces, the last open workspace and the language settings from there into `~/.config/rad`. The repo folder becomes `~/prj/igr/rad`.

## Browse tree chevrons (2026-11-27)

A folder in the Browse file tree always has the same folder icon. A muted chevron before the icon shows the state: `>` when the folder is closed, `V` when it is open. Files and notes have an empty space where the chevron would be, so the icons line up. The unused `FolderOpen` icon is removed from the app assets.

| Test | Proves |
| --- | --- |
| `folders_show_their_state_with_a_chevron_and_keep_one_icon` | Closed and open folders get `ChevronRight` and `ChevronDown` with the same `Folder` icon; files and notes get no chevron (RED→GREEN) |

Manual check #38 is not run yet.

## No file-tree stripes (2026-11-27)

The Browse file tree has no stripes now. The `file_list_stripe` theme key is removed. RAD ignores it in an old `config.json` and gives no note.

| Test | Proves |
| --- | --- |
| `old_file_list_stripe_entries_are_ignored` | An old `file_list_stripe` entry gives no note, even with a wrong type (RED→GREEN) |
| `selection_and_hover_stay_visible_on_file_rows_and_the_projects_bar` | Renamed from `selection_and_hover_stay_visible_on_stripes_and_the_projects_bar`; it checks rows without stripes only |

Manual check #34 now expects no stripes.

## Full-width file tree rows (2026-11-27)

A list row is laid out as a root element, and a flex row without a width is only as wide as its content. The stripe wrapper used to stretch each file tree row, so removing it left the hover and the click only on the icon and the name. The row now has the full width (`w_full`), so hover, click and selection cover the whole line. There is no UI test seam: manual check #34.

## Home folder shown as ~ (2026-11-27)

The UI shows a path under the home folder with `~`, for example `~/prj/igr/rad`. This applies to the terminal session line, the Review worktree line, Browse tab tooltips and headers, the Language Settings status lines, notices and error messages. Input fields, saved settings, process arguments and `file://` URLs keep the full path. The helper is `platform::tilde`.

| Test | Proves |
| --- | --- |
| `home_folder_is_shown_as_tilde` | The home folder and the paths in it get `~`. A path that only starts with the same letters (`/Users/mel` for the home `/Users/me`) does not change. A home of `/` or an empty home changes nothing (RED→GREEN) |

Manual check #39 is not run yet.

## Outline button (2026-11-27)

In Browse, a button at the right end of the title bar hides and shows the outline, as the Projects button does at the left end. It does the same as ⌘⇧B and View → Toggle Outline. The icon and the tooltip show what a click does. The state is kept per project while RAD runs, as before. There is no UI test seam: manual check #40, not run yet.

## Projects and groups (2026-11-27)

Workspaces are gone. RAD keeps one list of projects in `~/.config/rad/projects.json`, with one-level groups. The Projects bar shows the open projects at the top (with Git status, running terminals and a close button) and all groups and projects below (fold a group with its chevron; a ● marks open projects). Right-click menus open, close, move and remove projects, and open, close, rename and delete groups; a project can be dragged onto a group. Only open projects have Git discovery, file watching, terminals, language servers and Review entries. On the first start RAD moves the old workspace files into `projects.json` (each workspace becomes a group) and leaves them unchanged. The screens are now Browse, Review, Terminal (⌘1, ⌘2, ⌘3). Design: `docs/superpowers/specs/2026-11-27-projects-and-groups-design.md`. Plan: `docs/superpowers/plans/2026-11-27-projects-and-groups.md`.

| Test | Proves |
| --- | --- |
| `add_project_dedupes_by_root_and_keeps_the_group` | A known folder keeps its project and group; adding does not open (RED→GREEN) |
| `closing_the_selected_project_selects_the_next_open_one` | Close moves the selection to the next open project, else the previous, else none (RED→GREEN) |
| `open_group_opens_by_name_and_selects_the_first_unless_the_selection_is_inside` | Open Group order and selection rule (RED→GREEN) |
| `remove_project_closes_it_and_drops_its_saved_state` | Remove closes the project and drops its saved tabs (RED→GREEN) |
| `groups_sort_by_name_and_deleting_one_keeps_its_projects` | Case-insensitive sorting; trimmed names; deleting a group keeps its projects (RED→GREEN) |
| `move_to_group_changes_the_group_and_refuses_unknown_ids` | Move to Group and No Group; unknown ids are refused (RED→GREEN) |
| `sanitize_drops_stale_ids_and_fixes_the_selection` | Hand-edited or old files with stale ids load cleanly (RED→GREEN) |
| `projects_round_trip`, `load_sanitizes_stale_ids` | `projects.json` saves and loads the whole store (RED→GREEN) |
| `unreadable_projects_file_is_never_overwritten` | Invalid JSON or a newer format stays byte-identical (RED→GREEN) |
| `each_workspace_becomes_a_group_and_the_last_one_is_open` | The move from workspace files: groups, open projects, UI state (RED→GREEN) |
| `a_folder_in_two_workspaces_becomes_one_project` | One project, all saved commands, one build root and a note (RED→GREEN) |
| `unreadable_workspace_files_are_skipped_with_a_note`, `nothing_to_move_without_workspace_files` | Bad old files are skipped and left unchanged; no old files, no move |
| `a_server_stays_while_an_open_project_shares_its_worktree` | The "unused language server" rule, now fed with the open projects (characterization) |

A fresh review found no critical issues and two important ones, both fixed; it also turned one set-aside case into a fix:

| Finding | Fix | Test |
| --- | --- | --- |
| Closing a project kept its documents in Browse's cache and open in the language servers: stale text and an idle language service after a reopen | Browse releases every document that no other open project shows | `closing_a_project_releases_the_documents_no_other_project_shows` (RED→GREEN) |
| A drop on a project row (also a click with slight mouse movement) took the project out of its group | A drop on a row moves the project into that row's group | `a_drop_on_a_project_row_moves_into_that_rows_group` (RED→GREEN) |
| The move from workspaces dropped a saved command that differs from another only in its folder or environment | Such commands are kept | `saved_commands_that_differ_in_folder_or_environment_are_both_kept` (RED→GREEN) |

Group names cannot be blank (owner request): one rule (`group_name`) trims the name and refuses an empty or white-space-only one, in the model and in the name dialog. In the dialog the Create/Rename button is disabled, Enter does nothing, and a note says "The name cannot be empty." Test: `blank_group_names_are_refused` (RED→GREEN).

The workspace tests that tested removed code are gone (`workspace_round_trips`, `newer_app_state_is_never_overwritten`, and the two `Workspace` model tests); the others moved to `src/projects/`. Manual checks #41–#52 are not run yet.

## Green open mark (2026-11-27)

The ● of an open project in the Projects bar is green. Its color is the theme key `projects_open_mark` in `config.json` (defaults: light `#16a34a`, dark `#22c55e`). Test: `open_projects_get_a_green_mark_that_the_theme_can_change` (RED→GREEN). Manual check #53 is not run yet.

## App icon (2026-11-27)

The app icon is the owner's artwork, `assets/rad-icon.png`. `scripts/make-icon.swift` builds the icon set from it: it keeps only the rounded square (the specks in the see-through margin go away), makes the square fully opaque, and scales it to 824 of 1024 px, the macOS app icon grid. `iconutil` turns the set into `assets/AppIcon.icns`; `./scripts/package-app.sh` copies it into the bundle (`codesign --verify --strict` passes).

## Projects bar polish (2026-11-27)

- The header + button is replaced by two buttons at the bottom of the bar: + Project and + Group.
- Group rows show a storage box icon (Lucide `archive`).
- Projects inside a group can be reordered with the mouse: a project dropped on another takes its place (before it when it moves up, after it when it moves down); a project from another group joins at that place. A group keeps its dragged order in `projects.json` (`order`); members the order does not list (for example a project added later) follow, by name, so a group that was never reordered stays sorted by name. Groups and projects in no group stay sorted by name. This changes the design's "manual ordering is a non-goal" for projects inside groups, at the owner's request.

| Test | Proves |
| --- | --- |
| `dragging_a_project_onto_another_in_its_group_takes_that_place` | Up: before the target; down: after it; onto itself: no change (RED→GREEN) |
| `a_project_dropped_on_a_row_of_another_group_joins_it_there` | Cross-group drop; a target in no group takes the project out (RED→GREEN) |
| `a_project_that_joins_a_reordered_group_goes_to_the_end_and_the_order_is_saved` | New members follow the dragged order; the order survives JSON (RED→GREEN) |
| `sanitize_drops_stale_ids_from_a_group_order` | Stale or duplicate ids leave the order on load (RED→GREEN) |

Manual checks #54 and #55 are not run yet.

### Button hover

In the kit's default theme a ghost button hovers in the accent color (`#f5f5f5` light, half of `#262626` dark), which is almost the Projects bar's background, and a default button hovers in its own color. At start, `config::tune_kit_theme` puts stronger hover colors into the kit's light and dark themes (accent `#e5e5e5` / `#404040`, button hover `#d4d4d4` / `#404040`), so every button and menu item shows a hover background, also after an appearance change. Test: `buttons_and_menus_get_a_visible_hover` (RED→GREEN: with the kit's colors the ghost hover is not visible on the Projects bar). Manual check #56 is not run yet.

## Outline for more formats (2026-11-27)

The outline now covers Rust, YAML, JSON, TOML, Markdown and shell files, from the same Tree-sitter grammars that color them (the grammar crates are now direct dependencies at the versions the build already had). YAML and JSON show keys as a tree with leaf values as the detail; YAML list items show their first `key: value`; JSON objects inside arrays show as `[i]`. TOML shows top-level keys and `[tables]` / `[[arrays of tables]]` with their keys. Markdown shows headings, each under the nearest lower-level heading. Rust shows modules, structs (fields), enums (variants), traits, `impl` blocks and functions with their signatures. Shell shows functions. Rows without a kind label (data keys) no longer leave a gap.

| Test | Proves |
| --- | --- |
| `yaml_outline_shows_keys_values_and_list_items` | Nested keys, values, list items, quoted keys (RED→GREEN) |
| `json_outline_shows_keys_and_object_items` | Keys, values, `[i]` for objects in arrays (RED→GREEN) |
| `toml_outline_shows_tables_and_their_keys` | Top-level keys, tables, arrays of tables (RED→GREEN) |
| `markdown_outline_nests_headings_by_level` | ATX and setext headings, closing `#`s dropped, nesting (RED→GREEN) |
| `rust_outline_shows_items_and_their_members` | All item kinds, members, signatures, impl names (RED→GREEN) |
| `bash_outline_lists_functions` | Both function forms (RED→GREEN) |

Manual check #57 is not run yet.

## Git colors and Darcula (2026-11-27)

- **Git colors in Browse:** file names in the tree show the Git state: new (untracked or added to the index) green, changed or renamed blue, conflicted red; deleted files are not in the tree. Browse runs `git status` in the background when a project is selected, when files or the Git folder change, and on Refresh. Theme keys `git_new`, `git_modified`, `git_conflict`; light defaults are GitHub Primer's, dark ones Darcula's.
- **Darcula dark mode:** the dark appearance is JetBrains' Darcula, shipped as `assets/themes/darcula.json` in the UI kit's theme format. UI colors are from JetBrains' `darcula.theme.json` (panel `#3C3F41`, content `#2B2B2B`, text `#BBBBBB`, separator `#515151`, selection `#2F65CA`, button `#4C5052`, default button `#365880`, link `#589DF6`); editor and syntax colors from the Darcula scheme (text `#A9B7C6`, keyword `#CC7832`, string `#6A8759`, number `#6897BB`, comment `#808080`, function `#FFC66D`, field `#9876AA`, annotation `#BBB529`). RAD's own dark defaults follow it (Projects bar `#3C3F41`, active `#4B6EAF`, open mark `#629755`).
- **View → Appearance:** System, Light, Dark, with a checkmark; the choice is saved as `theme.appearance` in `config.json` (only that key changes; a file RAD cannot read is not changed).

| Test | Proves |
| --- | --- |
| `git_states_mark_new_changed_and_conflicted_files` | Untracked/added → new, changed/renamed → modified, unmerged → conflict, deleted left out (RED→GREEN) |
| `git_colors_are_green_blue_and_red_and_the_theme_can_change` | Hues, visibility on the file list, override from `config.json` (RED→GREEN) |
| `darcula_is_the_dark_theme` | The theme file parses, has Darcula's colors, and its hover is visible (RED→GREEN) |
| `update_appearance_changes_only_the_appearance` | Only `theme.appearance` changes; an unreadable file stays as it is (RED→GREEN) |

Manual checks #58 and #59 are not run yet.

## Browse tree header (2026-11-27)

- The Files and Search buttons above the file tree are gone; the header has only the loupe (Go to File, ⌘P). Find in Project stays on ⌘⇧F and Edit → Find in Project…; while it shows, the header has "Find in Project" and × (back to the tree). UI only, no new test. Manual check #60 is not run yet.

## Code font (2026-11-27)

- `theme.code_font` in `config.json` (`family`, `size` in pixels; default Menlo, 13) sets the kit's monospace font, which the Browse editor and the Review diff use; the Definition/References lines and Review's change letters use the family too. It applies when the window becomes active, like the other keys. A family that is not installed uses Menlo and shows a note (GPUI cannot draw text in a missing font); the font list is read once per run. A bad size (not a number, or outside 6–72) uses 13. The terminal keeps its own font.

| Test | Proves |
| --- | --- |
| `the_code_font_comes_from_the_theme` | Default Menlo 13 (also in a new `config.json`); the family and size are read, the family trimmed (RED→GREEN) |
| `bad_code_font_values_fall_back_per_key` | An empty or non-text family, a bad size and a non-object section each use the default and give a note (RED→GREEN) |
| `a_code_font_that_is_not_installed_uses_menlo` | An installed family is used with its own spelling; a missing one gives Menlo and a note (RED→GREEN) |

Manual check #61 is not run yet.

## Review: two modes (2026-11-27)

- Branch + uncommitted is gone. Review has two modes: Uncommitted and Branch commits. A `projects.json` saved in the old mode (`branch_all`) loads as Branch commits. Branch diffs now always compare the merge base with HEAD, so they never read working files.
- The filter button "Only worktree of <project> (<worktree>, whole worktree)" is now "Only worktree of the project".

| Test | Proves |
| --- | --- |
| `the_removed_branch_and_uncommitted_mode_loads_as_branch_commits` | An old `projects.json` still loads (RED→GREEN) |

`branch_all_compares_the_merge_base_with_working_files` is removed with the mode; `working_tree_diffs_never_write_the_index` now covers the unstaged patch only. Manual check #62 is not run yet.

## Review: the selected project only (2026-11-27)

- The "All open projects" and "Only worktree of the project" buttons are gone. Review lists only the worktree of the selected project, as Browse and Terminal follow the selection. When the selection moves to a project in another worktree, an open diff closes. The "Not in Git" list of projects (shown only for all projects) is gone; a selected project that is not in Git shows a note. `review_selected_project_only` is no longer saved in `projects.json`; an old file with it still loads.

| Test | Proves |
| --- | --- |
| `the_removed_review_filter_is_dropped_from_old_files` | An old `projects.json` loads, and the setting is not written again (RED→GREEN) |

Manual check #63 is not run yet.

## Title bar project menu (2026-11-27)

- "Project: <name>" in the title bar opens a menu of the open projects (a check marks the selected one); a pick selects that project, the same as a click in the Projects bar. While the menu is open the native terminal surface is hidden (it sits above GPUI content, like under dialogs); when it closes, focus goes back to the current view. UI only, no new test. Manual check #64 is not run yet.

## Review list without the path line (2026-11-27)

- Review shows one project's worktree, so the line under the worktree row (`~/path · projects: …`) is gone. The worktree row keeps the name and the branch. UI only, no new test. Manual check #65 is not run yet.

## Bigger title bar icons (2026-11-27)

- The title bar icon buttons (Projects, Refresh, Outline) are 24 px, as tall as the view tabs, with 18 px icons (were 20 px with 12 px icons). UI only, no new test. Manual check #66 is not run yet.

## One green dot (2026-11-27)

- The open-project mark in the Projects bar and the running-session dot in Terminal are the same 7 px dot in the theme's `projects_open_mark` green (Terminal used the UI kit's success green, the Projects bar a ● character). UI only, no new test. Manual check #67 is not run yet.

## Stage and Commit in Review (2026-11-27)

- In Uncommitted mode every file under Staged, Unstaged and Untracked has a checkbox; a file listed twice has one state; a category row checks all its files. Conflicted files have no checkbox. Nothing is checked at first, and a check goes away when its file leaves the list.
- Under the list: a message box (one message per worktree, in memory only), then Stage and Commit. Stage adds the checked files as they are on disk. Commit adds them and commits exactly them (`git commit --only`); other staged files stay staged. Commit needs a message that is not blank. The result (or Git's own message) shows under the buttons; a successful commit clears the message.
- These are RAD's first Git writes; the development plan's read-only rule now names them. Design: `docs/superpowers/specs/2026-11-27-review-stage-commit-design.md`. Plan: `docs/superpowers/plans/2026-11-27-review-stage-commit.md`.

| Test | Proves |
| --- | --- |
| `stage_adds_the_checked_files_as_they_are_on_disk` | Changed, deleted and new files are staged, names with spaces and a leading `-` too; unchecked files stay (RED→GREEN) |
| `commit_takes_exactly_the_checked_files` | The commit has the checked files as on disk, a staged and an unstaged deletion; an unchecked staged file stays staged; the message is kept (RED→GREEN) |
| `blank_messages_and_empty_lists_are_refused_before_git_runs` | Nothing changes for a blank message or an empty list (RED→GREEN) |
| `a_rejecting_hook_shows_its_message_and_commits_nothing` | The hook's message is the error (RED→GREEN) |
| `a_locked_index_is_reported` | Git's `index.lock` message is the error (RED→GREEN) |
| `a_staged_rename_commits_both_paths` | The old name leaves and the new one arrives (RED→GREEN) |
| `the_first_commit_of_a_new_repository_works` | No HEAD yet (RED→GREEN) |
| `a_file_listed_twice_has_one_check` | One state for both rows, picked once (RED→GREEN) |
| `the_category_check_sets_all_and_shows_some` | All, some, none (RED→GREEN) |
| `checks_of_files_that_left_the_list_go_away` | Checks follow the list (RED→GREEN) |
| `a_staged_rename_brings_its_old_path` | The old name goes to the commit, not to `git add` (RED→GREEN) |
| `a_staged_deletion_is_committed_but_not_added` | A staged deletion is committed without `git add`; a deleted file that is back on disk is added (RED→GREEN) |
| `conflicted_files_are_never_picked` | No checkbox and never in Stage or Commit (RED→GREEN) |
| `a_staged_copy_does_not_bring_its_source` | Final review: the source of a copy stays out of the commit (RED→GREEN) |
| `a_staged_deletion_of_a_file_still_on_disk_is_refused` | Final review: after `git rm --cached` the file on disk is not committed back (RED→GREEN) |
| `a_rename_whose_old_name_is_back_on_disk_is_refused` | Final review: a new file with the old name is not committed with the rename (RED→GREEN) |
| `long_git_messages_are_cut_to_a_few_lines` | Final review: a long hook output keeps the buttons in reach (RED→GREEN) |

Manual checks #68–#71 are not run yet.

## Generate the commit message (2026-11-27)

- Review's Generate button (left of Stage and Commit) runs the `commit_message` command from `config.json` with the diff of the checked files on stdin, and puts its output into the message box. The command runs in the worktree folder with the login shell's environment plus `RAD_WORKTREE` and `RAD_FILES`; the diff is read with the private index copy and cut at 200 KB; after 2 minutes RAD stops the command's whole process group. An error keeps the typed message and shows under the buttons. `scripts/commit-message-codex.sh` is an example that uses `codex exec` (read-only sandbox, nothing saved). Design: `docs/superpowers/specs/2026-11-27-commit-message-command-design.md`. Plan: `docs/superpowers/plans/2026-11-27-commit-message-command.md`.

| Test | Proves |
| --- | --- |
| `the_commit_message_command_is_optional_and_read_from_config` | Missing by default and not written; read with args; a bad section gives a note and turns Generate off (RED→GREEN) |
| `the_diff_shows_the_checked_files_as_they_would_be_committed` | Changed, new, deleted and staged-deleted files; unchecked files left out; the real index and (final review) `.git/objects` unchanged (RED→GREEN) |
| `an_unborn_repository_diffs_against_the_empty_tree` | No HEAD yet (RED→GREEN) |
| `a_big_diff_is_cut_with_a_note` | The limit and the note (RED→GREEN) |
| `the_command_reads_the_diff_and_prints_the_message` | 1.2 MB on stdin, the worktree folder, `RAD_FILES`, the trimmed output (RED→GREEN) |
| `a_failing_or_silent_command_is_an_error` | stderr, the exit status, no output (RED→GREEN) |
| `a_command_that_runs_too_long_is_stopped` | The time limit stops the script and its child process (RED→GREEN) |
| `the_command_is_found_with_a_tilde_or_on_the_login_path` | `~/`, the login `PATH`, a missing command; final review: a relative path is refused (RED→GREEN) |
| `a_command_that_leaves_a_process_behind_returns_at_once` | Final review: a helper that outlives the command neither blocks Generate nor keeps running (RED→GREEN) |
| `the_codex_script_prints_the_message_or_a_short_error` | Final review: the example script with a stand-in `codex`: the message, or the last lines of the error without the banner (RED→GREEN) |

The Codex script was not run (it would send a diff to OpenAI); its flags were checked with `codex exec --help`. Manual checks #72–#73 are not run yet.

## Themes and Islands Dark (2026-11-29)

- `config.json` names a theme file (`"theme": "default-dark"`) instead of holding colors; the code font moved to `code_font`. A theme is a UI kit theme file with RAD's colors in a `rad` object. RAD ships `default-light` and `default-dark` and reads more from `~/.config/rad/themes/`. View → Theme replaced View → Appearance; RAD no longer follows the macOS light/dark switch. An old `theme` object picks the default theme of its appearance and keeps its code font.
- `default-dark` follows JetBrains' Islands Dark, IntelliJ IDEA's current default dark theme (colors from `intellij-community`: `ManyIslandsDark.theme.json`, `IslandSchemeDark.xml`, and the console colors of its Darcula parent scheme). The center (editor, diff, terminal) is `#191A1C`; the title bar, the Projects bar and the side panels are `#26282C`. Side panels use the new `rad.panel_background`; the terminal uses the new `rad.terminal` colors, or Ghostty's own when a theme has none (as in `default-light`).
- The built-in theme files hold only keys the kit reads: the keys that the kit's own light theme carries but ignores were removed (no visible change), and the doc-comment key is `comment_doc` (the kit ignored `comment.doc`).

| Test | Proves |
| --- | --- |
| `the_theme_is_a_file_name`, `an_old_theme_object_picks_the_default_theme_of_its_appearance`, `choosing_a_theme_changes_only_the_theme` | The `theme` key, the old format, and View → Theme saving |
| `theme_files_in_the_config_folder_are_listed_and_win`, `a_missing_or_broken_theme_uses_the_default_theme`, `bad_theme_colors_fall_back_per_key` | Own theme files, and fallbacks with notes |
| `the_dark_center_is_darker_than_the_panels_around_it` | Editor, diff and terminal are darker than the title bar, the Projects bar and the side panels |
| `default_dark_follows_intellij_islands_dark` | The Islands Dark UI and editor colors |
| `built_in_themes_use_only_keys_the_kit_knows` | No ignored key in the built-in theme files |
| `terminal_colors_come_from_the_theme` | Terminal colors read, missing (Ghostty's colors) and invalid (a note) |
| `selection_and_hover_stay_visible_on_side_panels_and_the_projects_bar` | Selection and hover with the kit colors of each built-in theme |

Not checked in the GUI yet: manual check #59.

## Simpler shortcuts (2026-11-29)

- One shortcut per action, each ⌘ plus one key, except ⌘⇧F (it pairs with ⌘F). Anywhere: ⌘1 Browse, ⌘2 Review, ⌘3 Terminal, ⌘P Projects bar on/off (was ⌃⌘S), ⌘R Refresh, ⌘T New shell, ⌘W Close tab (the active Browse editor tab, or the shown Terminal session, asking first when it runs; it never closes the window, which keeps File → Close Window and the window button), ⌘Q Quit. Browse: ⌘K Go to File (was ⌘P), ⌘F Find in File, ⌘⇧F Find in Project, ⌘[ / ⌘] Back / Forward, ⌘B Go to Definition, ⌘U Find References (was ⇧F12 and ⌥F7), ⌘O Outline on/off (was ⌘⇧B).
- Removed: Add Project Folder… (⌘⇧O, menu only now), F12, ⌃- and ⌃⇧-. ⌘[ and ⌘] now also work while the editor has focus (the UI kit binds them to Outdent and Indent there). Tooltips and the Browse hint name the new keys.

| Test | Proves |
| --- | --- |
| `each_shortcut_reaches_its_action` | Every shortcut from the editor, the terminal and Review (⌘W is Close Tab); Browse keys only in Browse (⌘K reaches a focused terminal); the old keys do nothing |

Not checked in the GUI yet: manual checks #32, #40 and #74.

## Rename terminal sessions (2026-11-29)

- Terminal: Rename… in the session header, or a double-click on a session in the list, opens the name dialog that Rename Group uses (a blank name cannot be confirmed). The new name shows in the list, the header and the Terminate prompt, and lasts while the session runs (sessions are not saved). Since the phase 1 fixes a right-click on a session row has Rename… too.
- UI only, no new test. Manual check #75 is not run yet.

## Phase 1 fixes from the code review (2026-11-29)

A review of the whole codebase found 44 items; this phase fixes the bugs.

- Review: Git runs with the login shell's `PATH` (hooks, `gpg`, `git-lfs` after a Finder launch). Commit adds only the checked new files, then commits with `git commit --only`, so an added-then-deleted or renamed-then-deleted file commits and a rejected commit leaves the index as it was. Stage and Commit give Git the paths in a file (`--pathspec-from-file`), so any number fits; Generate refuses more than 2000 files. A commit cancels a Generate of the same worktree; "Committing…" shows only there. A preview load can no longer overwrite a newer note; a read error reaps its child; an empty rename score no longer panics.
- Browse: the outline shows "No outline" instead of "Parsing…" forever (binary, deleted, too large) and no longer flashes on outside edits. "working…" clears when its reply is dropped. The saved active tab skips Git snapshot tabs. A tab closed while loading stays closed. The editor places the cursor itself (lone-`\r` files land on the right line), and restored background tabs no longer take focus. A malformed saved URI no longer panics at start.
- Language servers: dropping a `ServerProcess` kills its group before it frees the lock, so a launch stopped mid-way leaves no JVM. Each document keeps the key of its server (nested build roots). Progress keeps its percentage; a failed import shows as failed; `initialize` times out after 90 s. Changing the build root no longer starts a server for the old root. Commented-out Maven modules are ignored.
- App: every quit (also Dock, logout, restart) runs the shutdown save once. The login-shell check runs in its own process group and can no longer hang (`platform` now holds the shared reader, group wait and `peek_exit`). Right-click menus in the Projects bar and the session list hide the terminal while open. A leading `~/` works in Launch Settings.
- Tests: the two process-group tests wait briefly for zombies and for the lock, which another test's fork-and-exec child can hold for a moment.

| Test | Proves |
| --- | --- |
| `an_added_then_deleted_file_does_not_stop_the_commit`, `a_renamed_then_deleted_file_commits_the_deletion`, `a_rejected_commit_leaves_the_index_as_it_was`, `more_paths_than_a_command_line_holds_are_committed` | Commit (each failed on the old code) |
| `more_files_than_the_limit_are_refused` | Generate's file limit |
| `snapshot_tabs_do_not_shift_the_saved_active_tab`, `percent_decoding_keeps_invalid_escapes_as_text` | Browse state and URIs |
| `progress_follows_begin_report_and_end`, `server_status_shows_failed_imports_and_unready_jdt`, `dropping_a_server_process_stops_it_and_frees_the_lock` | Language servers |
| `a_background_child_that_keeps_stdout_open_does_not_block`, `a_leading_tilde_is_the_home_folder`, `an_older_snapshot_never_replaces_a_newer_one` | Login shell, `~/`, save order |

Not checked in the GUI yet: manual checks #51, #75, #76 and #77.

## Phase 2 speed fixes from the code review (2026-11-29)

- Browse: the outline is flattened once, in its background task, into shared rows (`Arc<Vec<OutlineRow>>`), and search results are shared too, so a redraw copies neither; render reads only the two panel widths. One `git status` run per project at a time, with one pending re-run (as in Review); `git_seq` is gone.
- Review: status and branch lists are shared (`Arc<[Change]>`) and a row is the list plus an index; a category's files are collected when its checkbox is clicked; the buttons ask `any_picked` instead of building the full pick on every redraw. After a refresh only that worktree's selection is re-diffed. The unused `shown`/`stale`/`on_shown` are gone (the first switch to Review no longer runs an extra refresh).
- Language servers: a file batch is classified once (`watched_file_events`, a set of created paths, one disk check per path) before the server loop; `FsChange.removed` is gone. A settings change restarts only the servers whose command changed, plus servers that had failed.

| Test | Proves |
| --- | --- |
| `watched_file_events_follow_the_disk` | Created, changed, created-then-deleted and skipped files |
| `a_settings_change_restarts_only_the_servers_of_that_backend` | Restart selection |
| `the_buttons_get_what_picked_gives` | The cheap button check agrees with the full pick |

Not checked in the GUI.

## Phase 3 clean-up from the code review (2026-11-29)

- Removed the migration from earlier versions: `projects/legacy.rs` (workspaces to groups), copying the old data folder, and reading `language-settings.json` (about 550 lines with their tests). A missing `projects.json` is an empty list. The old `theme` object in `config.json` is still read until View → Theme saves the file.
- App: dialog helpers (`confirm`, `open_dialog`, `ok_cancel_footer`, `plural`) that always hide the terminal; Launch Settings parsing is a tested pure function (`parse_args_and_env`) sharing `is_env_name`; small dead code gone.
- Browse: Go to File has ↑/↓ (the selected row scrolls into view; Enter opens it). Dead state gone (`_unused`, the kept picker, counters); one navigation path (`NavKind`, one history step); one load path (`read_blob`); one binary check shared with search; no restore flags.
- Review: `GitOutput::ok`/`text` replace seven exit checks; `refresh` takes the worktree root; one `mode_change` rule; one parse arm for ordinary and renamed records; dead fields and counters gone.
- Language servers: one stop and one restart path; `configuration_reply` (also used by the live tests, which now start servers like RAD does); `Backend::slug`; unused parameters and duplicated state gone. The cache-folder names are unchanged.
- The unused `url` dependency is gone; clippy's redundant clones and identical match arms are fixed.
- About 760 fewer lines of source in all (1562 removed, 798 added).

| Test | Proves |
| --- | --- |
| `configuration_reply_answers_java_sections_for_jdt_only` | The settings reply |
| `arrow_keys_move_the_selection_and_stop_at_both_ends` | Go to File selection |
| `launch_settings_text_reads_back_and_bad_entries_are_named` | Launch Settings parsing |
| `counts_read_as_words` | `plural` |

The 10 migration tests were removed with the code. Not checked in the GUI: Go to File ↑/↓ (add it to manual check #74).

## Fixes from the manual checks (2026-11-30)

- Review: Commit refuses a checked staged deletion whose file is still on disk, also when Review lists the file as untracked too (after `git rm --cached`). Before, it added the file again and committed it as it was on disk (#71). A rejected commit takes the checked new files out of the index again, so they stay untracked (#77). In a narrow list, Stage and Commit go to a second line (#31).
- Projects bar: a project that joins a reordered group (Move to Group, a drop on the group row, Add Project… from the group menu) goes to the end of the group's order. A group that was never reordered stays in name order (#55). The drop area that takes a project out of its group fills the bar below the rows, and the rows have no gaps between them (#45, #50).
- Side panels keep their width (the kit's `fixed` panels): the Projects bar, the Browse files and outline panels, and the Review list. The Projects bar comes back at its saved width, and showing or hiding it no longer changes the other panels. A narrower window takes the width from the editor, the diff or the terminal (#32).
- Browse: a restored tab gets its saved scroll position, not only its cursor (#76). Result lines of Find References and Go to Definition use the size of the code font, and their rows grow with it (#61).
- Go to File and Find in Project are off in the Terminal view, so ⌘K and ⌘⇧F go only to the shell. From Review they still switch to Browse (#74).
- Terminal: the terminal surface hides while a note shows, so a note (for example a `config.json` error) is visible in the Terminal view (#36).

| Test | Proves |
| --- | --- |
| `a_staged_deletion_of_a_file_still_on_disk_is_refused` (now with the lists that Review sends) | #71 (failed on the old code) |
| `a_rejected_commit_leaves_checked_new_files_untracked` | #77 (failed on the old code) |
| `a_project_that_joins_a_reordered_group_goes_to_the_end_and_the_order_is_saved`, `a_group_that_was_never_reordered_stays_in_name_order` | #55 (the first failed on the old code) |
| `go_to_file_and_find_in_project_leave_the_terminal_its_keys` | #74 |
| `result_rows_grow_with_the_code_font` | #61 |

Not checked in the GUI yet: the fixes for #31, #32, #36, #45, #50, #55, #61, #71, #74, #76 and #77. #32, #36, #45, #50 and #76 have no automated test (layout and native views).

## File icons in the file tree (2026-11-30)

- The Browse file tree shows the icons of Material Icon Theme 5.40.0 (MIT) for 80 common file types, in their own colors: the languages (Rust, Java, Kotlin, JavaScript, TypeScript, Python, Go, C and C++, Swift and more), shell scripts, web and config formats (HTML, CSS, JSON, YAML, TOML, XML, properties), Markdown, images, archives, fonts, audio, video and others. Each icon takes the theme's own extensions (655 in all); the longest known extension wins (`a.compose.yaml` is Docker, `ci.yaml` is YAML), and case does not matter. A light theme uses the TOML icon's light variant. Folders and other files keep the Lucide icons; file names without an extension (`Makefile`, `.gitignore`) are not mapped yet.
- `assets/icons` is embedded with `rust-embed` (already a dependency of the UI kit) and loads as `rad/icons/<file>`. The table is in `src/browse/file_icons.rs`: to add an icon, copy its SVG from the theme's `icons` folder and add a row.

| Test | Proves |
| --- | --- |
| `files_get_the_icon_of_their_extension`, `files_show_the_icon_of_their_extension` | Extension lookup (longest first, any case, hidden files and names without an extension) and the tree rows |
| `a_light_theme_uses_the_light_variant_where_there_is_one` | `toml_light.svg` in light themes |
| `every_icon_in_the_table_is_shipped_and_each_extension_has_one_icon` | The table and `assets/icons` agree |
| `rad_icons_load_from_the_app_assets` | The icon files are served and listed |

Not checked in the GUI.

## About dialog (2026-11-30)

- RAD → About RAD opens a dialog with the app icon and "Read Ask Decide" (before: a note with the version and a description). The icon is a 192 px copy of `assets/rad-icon.png`, `assets/icons/app-icon.png` (43 KB, embedded).

| Test | Proves |
| --- | --- |
| `the_about_dialog_icon_is_a_small_png` | The icon file is served |

Not checked in the GUI.

## Shell commands replace saved commands (2026-11-30)

- The Terminal view starts **Terminal** (the login shell, ⌘T; the button was "Shell") or a command of `shell_commands` in `config.json`. Missing key: Claude and Codex; `[]`: none; an entry without a name or a command is left out with a note. A command runs as `<shell> -i -c` with the command, a new line and `exec <shell> -l`, so the user's shell runs it with their `PATH` and aliases, and a new login shell takes over when the program ends (a new line, not `;`, so a comment or a trailing `;` or `&` in the command does no harm). Known limit, from the final review: a program that dies of Ctrl-C (SIGINT) ends the session in fish, zsh and bash 5, because those shells cancel the rest of the script. The terminal component cannot send input to a session, so RAD cannot type the command into the shell (it would then be in the history).
- Buttons and sessions show the command's icon: Claude's from Material Icon Theme (`assets/icons/claude.svg`), and the Codex app icon from `ChatGPT.app` (`codex.png`, and `codex_light.png` for light themes, 64 px). An icon is `<name>.svg` or `<name>.png`; a light theme takes `<name>_light` when there is one.
- Removed: Launch Settings (dialog, menu item, "Edit Commands…"), `launch_configs` in `projects.json` (an old list is dropped on the next save), the status files of saved commands, and the argument and environment parsing that only the dialog used. Design: `docs/superpowers/specs/2026-11-30-shell-commands-design.md`.

| Test | Proves |
| --- | --- |
| `shell_commands_default_to_claude_and_codex`, `bad_shell_commands_are_left_out_with_a_note` | The config list, its defaults and notes |
| `a_shell_command_runs_in_the_login_shell`, `a_login_shell_follows_the_command_through_ghosttys_wrapper` | The command string, and through Ghostty's `bash -c "exec -l …"` with bash, zsh and fish a login shell after the command, also when it fails, ends with `;` or has a comment; quotes survive |
| `rad_icons_are_found_by_name` | Icons by name: SVG or PNG, the light version in a light theme; no paths or blanks |
| `an_old_projects_file_with_saved_commands_loads_and_drops_them` | Old `projects.json` files |

Not checked in the GUI yet: manual checks #78 and #79.

## Copy a reference in Browse (2026-11-30)

- A bar under the Browse editor has a copy button at the right. Its label and the copied text are the reference to the open file for a terminal or an AI prompt: the path from the project folder (where terminals start) and the selected lines, `docs/Foo.md:23-34` (one line `:23`; no selection, the path only; a selection that ends at the start of a line does not take that line). A file outside the project gets its absolute path. Only files on disk have the bar. The kit's `Clipboard` button shows a check after a copy.
- ⌥⌘C, Edit → Copy Reference and the editor's right-click menu copy the same text (`CopyReference`, Browse only). The right-click menu is RAD's own now: Copy Reference, Go to Definition, Find References (RAD's own navigation), Copy and Select All; the kit's Cut, Paste and Show Code Actions were always off in the read-only editor.

| Test | Proves |
| --- | --- |
| `a_copied_reference_has_the_path_from_the_project_and_the_selected_lines` | Path, one line, a range, a range that ends at a line start, backwards and past the end, a file outside the project |
| `each_shortcut_reaches_its_action` | ⌥⌘C reaches Copy Reference in the editor, and not in Review or a terminal |

Not checked in the GUI: manual check #80.

## Session menu keeps the terminal visible (2026-11-30)

- Right-clicking a session in the Terminal view hid the whole terminal: the menu was drawn by GPUI, and the native terminal surface sits above GPUI content, so RAD hid it while the menu was open. The session menu (Rename…) is now a macOS menu (`NativeMenu`), which opens above the terminal, so nothing hides. The menus of the Projects bar and the title bar still hide the terminal in the Terminal view. UI only, no new test.
- A disabled Generate says why in its tooltip: no `commit_message` in `config.json`, or no checked file ("Check the files to describe first"). Test: `a_disabled_generate_says_why`.

## Branch in the Projects bar (2026-11-30)

- An open project's status line shows the checked-out branch after a middle dot: `git · main`, `in repo · main`, `linked worktree · repo-linked · feature`; with no branch checked out, the first 7 characters of the commit id. RAD reads the branch from the worktree's `HEAD` file when it finds the project, and again after each batch of file changes (it watches the Git folders), so a checkout in a terminal shows at once.
- About RAD says "Read · Ask · Decide".

| Test | Proves |
| --- | --- |
| `the_branch_comes_from_the_worktrees_head` | Branch of the main and a linked worktree, an unborn branch, a branch with `/`, a detached HEAD, no HEAD |
| `the_branch_follows_the_git_status_after_a_middle_dot` | The status line for a project at the root, in a subfolder, in a linked worktree, and without a branch |

Not checked in the GUI: manual check #81.

## Review Tree (2026-11-30)

- A Tree button in Review's top row opens a third panel on the right: Git's text graph of HEAD and the local branches (`git log --graph --date-order`, at most 500 commits, then a note), in the code font. A commit takes two lines: the author, its ref names as badges (HEAD and branches blue, tags gray, at most three and "…") and the relative date on the right; then the short id and the subject. Git draws both lines of the graph (a two-line `--format`), and the panel is a variable-height `list`. The merge base that Branch commits compares against has a "base" mark. A click shows the commit's files against its first parent (`Category::Commit`, sides Parent → Commit, Open in Browse opens the commit's or the parent's blob); the mode buttons go back. Right-click (a macOS menu): Use as Base (saves the full id as the worktree's base and switches to Branch commits) and Copy Commit Id. The panel's state and width are saved (`review_tree`, `review_tree_width`). The tree reloads after Git folder changes, Refresh and a base change; reloads during a rebase or fetch are combined (one run at a time, one more after it).
- From the final review: tree rows keep room for the subject (ref names and author/date shrink and cut off); ref names are only HEAD, local branches and tags, short (`--decorate=short --decorate-refs=…`); a full commit id as the base reads as a 7-character id in Branch commits; closing the Tree leaves a shown commit.
- `branch::find_merge_base` is the merge-base lookup that Branch commits and the tree share. Design and plan: `docs/superpowers/specs/2026-11-30-review-tree-design.md`, `docs/superpowers/plans/2026-11-30-review-tree.md`.

| Test | Proves |
| --- | --- |
| `the_text_graph_splits_into_lines_and_commits`, `the_text_graph_stops_after_the_limit` | A commit's two lines and their graph text, graph-only lines, the 500 limit |
| `ref_names_become_badges` | `HEAD -> feature, main, tag: v1` as four badges |
| `the_history_of_the_branch_fixture_shows_the_split` | A real history: the split, `HEAD -> feature`, the base mark, "No commits yet." |
| `the_merge_base_is_found_for_a_saved_or_default_base` | Default base, another branch's tip, an ancestor of HEAD, a bad base |
| `a_commit_shows_its_files_against_its_parent` | A commit's added, modified, renamed and deleted files; a root commit against the empty tree |
| `browse_target_maps_each_category_and_side` (extended) | Open in Browse for commit rows |
| `the_tree_toggle_and_width_are_saved` | Saved panel state |

Not checked in the GUI: manual check #82.

## Push from the Tree (2026-11-30)

- ⌘T toggles the Tree while Review shows (key context `RadReview`; ⌘T stays New Shell elsewhere); View → Toggle Tree.
- Push and Force Push under the Tree (`review::push::push`): `git push [--force-with-lease] [--set-upstream] <remote> HEAD:<branch>`. The upstream comes from `branch.<name>.remote` and `branch.<name>.merge`; a branch without one goes to `origin` under its own name with `--set-upstream`. Force Push asks first. One push at a time, in the background; the result (or Git's error) shows under the buttons. Nothing in the tree changes after a push: it shows only local branches and tags.
- The "base" mark is an outlined badge in the text color (orange was hard to read on a light theme).

| Test | Proves |
| --- | --- |
| `push_publishes_the_branch_and_sets_its_upstream` | A first push creates the remote branch and the upstream; a second push sends new commits; nothing new: "is up to date" |
| `a_rewritten_branch_needs_force_push` | Push refuses a rewritten branch; Force Push replaces the remote branch |
| `force_push_keeps_commits_it_has_not_seen` | Force Push refuses when the remote branch got a commit after the last fetch (`--force-with-lease`) |
| `a_detached_head_or_a_missing_remote_is_refused` | Detached HEAD; no upstream and no `origin` |
| `each_shortcut_reaches_its_action` (extended) | ⌘T is Toggle Tree in Review and New Shell elsewhere |

Not checked in the GUI: manual check #83.

## Folder icon in the file tree (2026-11-30)

- Folders in the Browse file tree show `assets/icons/folder.svg`, open or closed (the chevron shows the state). The file is the owner's: the folder shape of Material Icon Theme, in blue. Without the file, the tree uses the kit's folder icon.

| Test | Proves |
| --- | --- |
| `folders_show_their_state_with_a_chevron_and_keep_one_icon` (changed) | Folders get `folder.svg` in dark and light themes, open and closed |

Not checked in the GUI.

## Smaller icon files (2026-11-30)

- `assets/icons` went from 102 KB to 89 KB, with no visible change. The PNG files keep their pixels (checked byte for byte) without their metadata (EXIF without an orientation, and a Display P3 profile that GPUI does not apply), recompressed with the best PNG filter and zlib settings. `folder.svg` lost its editor wrapper; `kotlin.svg`, `claude.svg` and `typescript.svg` lost an unused namespace or `xml:space`; the four render the same as before (0 differing pixels). The other SVG files came minified from Material Icon Theme.

## Select a session with ⌥1–⌥9 (2026-11-30)

- In the Terminal view, ⌥1 to ⌥9 select the sessions of the Sessions list from the top (`SelectSession`). The keys are bound to the Terminal view's own key context (`RadTerminal`), so they work while the terminal or the list has the focus, and not in Browse or Review. The list and the numbers use one order (`by_open_project`: the open projects in their order, each project's sessions in start order). The terminal program no longer gets ⌥1–⌥9.
- ⌘T stays as it was: Toggle Tree in Review, New Shell in the Terminal view and in Browse.

| Test | Proves |
| --- | --- |
| `the_list_groups_sessions_by_open_project_and_alt_numbers_count_its_rows` | The list order; sessions of closed projects are not listed; a number past the end, and 0, select nothing |
| `each_shortcut_reaches_its_action` (extended) | ⌥1–⌥9 in the Terminal view, with the terminal or the list focused, and not in Browse or Review; ⌘T in the Terminal view |

Not checked in the GUI: manual check #84.

## Fixes from the evening manual checks (2026-11-30)

- Narrow window: side panels keep the width the user gave them, but in a window too narrow for that they get narrower (not below 160 px; the outline 140 px), so the editor and the diff keep 240 px. The Projects bar gets narrower below a window width of about 780 px, so a view with two side panels still fits. The saved widths do not change. The kit keeps the width it first measures for a panel, so the layout state starts again when the fitted widths change. A drag saves the widths the panels have after it, also in a narrow window (saving only the dragged one would fit the others again and move them). New module `src/app/layout.rs` (#31).
- Review: the diff header cuts its labels, not its buttons. Push goes to a second line when the Tree is too narrow for both buttons (#31).
- Projects bar: only the empty bar below the rows takes a project out of its group. Before, a drop into the 4 px side padding of the list did too (#50).
- Review: a Generate error keeps its last 8 lines ("…" first), and its area scrolls to the end, where Codex prints the error. Stage and Commit results still show their first 8 lines from the top (#73).
- Browse: only a tab that has a reference handles Copy Reference, so Edit → Copy Reference is off on dependency sources and Git snapshots (#80).
- Review in a narrow list or Tree (2026-12-01): rows cut their text with "…" and stay inside their panel. A file name keeps at least 64 px, so a row with a mode change shows the start of the name and cuts the mode. The category hints and the worktree row's labels are cut too. In the Tree, the author gives up its width first, then the date, then the ref badges; "base" stays whole. The order is strict: the part of the line after the author, and the refs in it, do not shrink but are never wider than their container (shrink factors leaked part of a pixel into the badges, and GPUI then cut them). The last row of a cut history ("Showing the newest 500 commits.") has the Tree's width, so it is cut too (side notes of #31).

| Test | Proves |
| --- | --- |
| `side_panels_keep_their_widths_while_the_middle_panel_has_room`, `in_a_narrow_window_side_panels_give_up_width_for_the_middle_panel`, `no_side_panel_gets_narrower_than_its_minimum`, `the_projects_bar_leaves_room_for_two_side_panels_and_the_middle_panel` | #31 (failed with the old rule: saved widths always win) |
| `a_fit_narrows_the_range_of_the_panel` | #31 |
| `a_long_generate_error_keeps_its_last_lines` | #73 (failed on the old code) |

Checked in the GUI on 2026-11-30 (re-check): #31, #50, #73 and #80 pass, and #32, #45 and #71 still pass. The views, the drop area and the menu state have no automated test. The narrow rows were checked in the GUI on 2026-12-01 (batches F3 to F5) and pass, also the 8 pt gap before the date that was restored after F4. At 160 px a commit with four refs shows only dots in its badges.

## Badge colors in the Tree (2026-12-01)

- Each kind of badge has its own theme colors (a badge and its text). Before, branches and HEAD used the kit's primary color (black in light, blue in dark), and "base" was an outlined badge.

  | Badge | Theme keys | Light | Dark |
  | --- | --- | --- | --- |
  | A branch name (local or remote-tracking) | `branch_badge`, `branch_badge_foreground` | deep green `#166534`, white text | `#1E7A46`, white text |
  | HEAD | `head_badge`, `head_badge_foreground` | red `#B91C1C`, white text | `#C0392B`, white text |
  | base | `base_badge`, `base_badge_foreground` | yellow `#FACC15`, dark text `#1C1917` | `#E8C547`, dark text |

- "base" is filled yellow, so it is the easiest badge to find. Its text is dark: white text on yellow is not readable.
- Tags and the "…" marker stay grey. A ref is now a HEAD, a branch or a tag (`RefKind`).

| Test | Proves |
| --- | --- |
| `ref_names_become_badges` (changed) | HEAD (also a detached one), branches and tags are told apart (failed while HEAD counted as a branch) |
| `tree_badges_are_green_red_and_yellow_with_readable_text` | Both built-in themes: branch green, HEAD red, base yellow, text contrast of at least 4.5:1, each visible on the Tree (failed with the old black and blue branch badge, while the HEAD and base colors were missing, and with an orange base) |

Not checked in the GUI: manual check #85.

## Top rows in Browse and Review (2026-12-01)

- Browse has a top row under the title bar, like Review's. Its Outline button at the right end shows or hides the outline (as ⌘O and View → Toggle Outline do), and is highlighted while the outline shows, like Review's Tree button. The title bar has no outline icon any more.
- Go to File… (the loupe, ⌘K) and Find in Project… (text lines with a loupe, ⌘⇧F) are the first buttons of Browse's top row. The loupe left the file tree's header, which now shows only while Find in Project is open ("Find in Project" and ×). Outline uses the list-tree icon. Both icons are Lucide icons that RAD already embedded.
- Review's top row has Refresh before Tree, so the panel button is at the right end in both views.
- UI only, no new test. Not checked in the GUI: manual check #86.

## GitHub, version and releases (2026-12-01)

- The code is public on GitHub: <https://github.com/igr/rad> (remote `origin`; `main` tracks `origin/main`).
- Releases are numbered 1, 2, 3…; `Cargo.toml` keeps release N as `N.0.0` (now `0.0.0`, before the first release). About RAD shows "Version N" under "Read · Ask · Decide"; the bundle's Info.plist has N.
- `.github/workflows/release.yml` (run by hand): sets the next number with `scripts/bump-version.sh` (Cargo.toml and the rad entry of Cargo.lock), runs the tests, builds `RAD.app` with `scripts/package-app.sh` on a macOS 15 Apple Silicon runner, commits "Release N" with the tag `vN` to `main` (one atomic push), and publishes the release "RAD vN" with `RAD-N.zip` and generated notes.

| Test | Proves |
| --- | --- |
| `about_shows_the_release_number` | "Version N" for `N.0.0`, other versions as they are (failed first: the function was missing) |

`scripts/bump-version.sh` was checked on a copy (0 → 1 → 2) and with `cargo metadata --locked` (the lock file still matches). The workflow itself has not run yet.

- Signing (2026-12-01): `scripts/sign-and-notarize.sh` signs `RAD.app` with a Developer ID certificate (hardened runtime, secure timestamp) from a temporary keychain, notarizes it with an App Store Connect API key (`notarytool --wait`; on a rejection it prints Apple's log), staples the ticket and checks it with `spctl`. The release workflow runs it after the build; without the five `APPLE_*` secrets it does nothing and the release stays ad-hoc signed, with a note on how to open it. The note was wrong before: since macOS 15, right-click → Open no longer opens an app that is not notarized; it is System Settings → Privacy & Security → Open Anyway. Setup steps in docs/setup.md (Releases). Checked: the script's syntax, and that it does nothing without the secrets. A dry run on GitHub (2026-12-01, branch `apple-signing`, about 18 minutes from a cold cache) passed every step: Apple returned "Accepted", the ticket is stapled, and `spctl` says "accepted, source=Notarized Developer ID". The first try failed in the tests because Zig was installed only by the packaging script; the workflow now installs it first, and runs the tests in release mode so the tests and the app share one build.

## Homebrew (2026-12-01)

- RAD 1 is released (signed and notarized), and the public tap <https://github.com/igr/homebrew-tap> has the cask `Casks/rad.rb` for it: `brew install --cask igr/tap/rad` (Apple Silicon, macOS 13 or later; `brew style` passes). The README shows the command.
- `scripts/update-cask.sh N` points the cask at release N: it reads the SHA-256 of `RAD-N.zip` from GitHub (no download), clones the tap, sets the version and the checksum, and commits and pushes when they changed. The release workflow runs it after publishing, with the `HOMEBREW_TAP_TOKEN` secret (a fine-grained token for the tap; the owner makes it). Checked: run for release 1 it found nothing to change; its replacement on a copy changes exactly the version and checksum lines. Not run in the workflow yet.

## Base button in Review (2026-12-01)

- In Branch commits mode, Review's top row has a yellow base button after Branch commits: `base: main` (a commit as Use as Base set it: its short id). Its tooltip says how many commits HEAD has since the base; a click opens Change base. When there is no base or the comparison fails, it reads "Choose base…" in the warning color, and the list says why.
- The button is drawn by hand: the kit's custom button shows its color at 20%, so it was a faint tint, unreadable in the dark theme (found by the site's screenshot run).
- The list no longer has the base row with its Change base… button. The Tree keeps its "base" badge. The notes that pointed to Change base… now point to Choose base….

| Test | Proves |
| --- | --- |
| `the_base_button_names_the_base_and_says_how_far_head_is` | The label, the tooltip and the warning for a named base, a commit id, a missing base, a failed comparison and while it loads (failed first: the function was missing) |

Not checked in the GUI: manual check #89.

## Projects bar buttons (2026-12-01)

- The Project and Group buttons at the bottom of the Projects bar use Lucide's `circle-plus` icon instead of the thin `plus`. UI only, no new test.
- Review's bottom buttons look the same: small, without a background, with an icon. Generate (`sparkles`), Stage (`circle-plus`), Commit (`git-commit-horizontal`) under the list; Force Push (`arrow-big-up-dash`) and Push (`arrow-up-from-line`) under the Tree. Commit and Push are no longer filled primary buttons. UI only, no new test.

## Compact folders (2026-12-01)

- In Browse's file tree, a chain of folders that each hold only one folder is one row, such as `src/main/java`. One click opens or closes the whole chain. The tree still reads a folder only when it opens: a folder that was never opened shows its own name, and becomes a compact row after its first click. The chain's folders are saved as open, so turning the option off keeps them open as normal rows. A row joins at most 16 folders; a longer chain goes on in a new row (this also ends a loop of folder links). Design: `docs/superpowers/specs/2026-12-01-compact-folders-design.md`.
- `config.json` has `compact_folders` (`true` by default; a wrong value gives a note and uses `true`). View → Compact Folders turns it on and off, shows a check mark while it is on, and writes `config.json`. A hand edit applies when the window becomes active.

| Test | Proves |
| --- | --- |
| `a_chain_of_single_folders_is_one_row`, `one_click_closes_a_chain_and_keeps_its_name` | The joined row; one click opens and closes it; its folders are saved as open |
| `a_chain_stops_at_a_folder_with_a_file_or_two_folders`, `hidden_names_do_not_break_a_chain`, `the_roots_only_folder_stays_closed` | Where a chain starts and ends |
| `without_compact_the_tree_is_as_before`, `turning_compact_on_opens_the_rest_of_an_open_chain`, `turning_compact_off_keeps_the_chain_open` | The option, also while folders are open |
| `revealing_a_file_in_a_chain_shows_it`, `a_chain_splits_when_a_file_appears`, `a_failed_folder_ends_the_chain` | Opening a file, a changed folder, a folder that cannot be read |
| `a_chain_that_grows_after_a_change_opens_all_its_read_folders`, `folders_read_before_the_option_was_on_open_after_a_change`, `a_long_chain_that_splits_opens_the_folders_of_its_new_row` | A chain that gets longer opens all its folders that were read before (found by the final review: an open row showed "Loading…" forever) |
| `a_longer_chain_goes_on_in_a_new_row_that_opens_with_one_click`, `a_folder_loop_stops_after_sixteen_folders` | The 16-folder limit (the first failed with a count over the whole chain) |
| `compact_folders_is_on_unless_the_file_says_false`, `the_menu_writes_compact_folders_and_keeps_the_rest` | The setting and the menu's write |

All tests failed first (the feature was missing). Not checked in the GUI: manual check #87.

## Commit details (2026-12-01)

- A click on a commit in the Tree shows a block at the top of Review's left panel, above the commit's files: Author and Committer (`Name <email>`) with their dates in local time ("30 November 2026 at 10:45:48 CET"), Refs as the Tree's badges (left out when the commit has none; HEAD, local branches and tags, as in the Tree), Commit Hash, then the whole message. It replaces the title row with the branch icon. It grows up to half of the panel, then scrolls. Git formats the dates (`--date=format-local:…`). Design: `docs/superpowers/specs/2026-12-01-commit-details-design.md`.
- The Tree and the block share one badge function (`ref_badge`).

| Test | Proves |
| --- | --- |
| `commit_details_show_who_when_the_refs_and_the_whole_message` | Names with e-mails (also non-ASCII), the whole message, the ref names without a remote-tracking one, a commit with no names, dates in the long form without the padding space of a one-digit day (failed first: the function was missing) |
| `the_shown_ref_names_come_from_the_tree_as_it_is_now` | The Refs line follows a commit, a checkout or a tag: the names come from the reloaded Tree (found by the final review) |

Not checked in the GUI: manual check #88.

## Pull and Review's bottom row (2026-12-01)

- Review has a bottom row, as high as the Projects bar's bottom row: Pull on the left; Force Push and Push on the right, moved from under the Tree. The row never wraps. The buttons act on the selected project's worktree, in both modes, with or without the Tree. One action runs at a time: all three buttons are off, and the clicked one says "Pulling…", "Pushing…" or "Force Pushing…". Design: `docs/superpowers/specs/2026-12-01-pull-and-review-bar-design.md`.
- Pull (`review::push::pull`) runs `git pull --quiet --rebase --no-autostash` from the branch's upstream. Before it starts, it stops on a rebase in progress, a detached HEAD, a branch without upstream, and uncommitted changes, staged or not (untracked files do not count). When the rebase stops on a conflict, RAD aborts it (`git rebase --abort`), so the branch and its files are as before, and the popup names the files.
- Success shows a note that starts with the worktree's folder ("rad: Pulled 2 commits into main from origin/main.", "rad: main is up to date with origin/main.", "rad: Pushed main to origin/main."); an error opens a popup ("Pull failed in rad", "Push failed in rad", "Force Push failed in rad") whose text scrolls, so a long hook output stays readable. Another project may be selected by then: its buttons stay off, but only the worktree that runs the action says "Pulling…". Then Review reads Git again. The result text under the Tree is gone.
- Push and Pull read the branch name as `refs/heads/<name>` (`symbolic-ref` without `--short`): with a tag of the same name, `--short` gave `heads/main`, so Push created a remote branch `heads/main` and changed the upstream (found by the final review; Push had it before).

| Test | Proves |
| --- | --- |
| `pull_brings_in_new_commits` | New commits arrive; the note counts them; untracked files do not stop Pull |
| `pull_rebases_local_commits_onto_new_ones` | Local commits go on top of the new ones, without a merge commit |
| `a_conflict_aborts_the_rebase_and_names_the_file` | A conflict leaves the same HEAD, the same files, no rebase in progress, and an error that names the file |
| `uncommitted_changes_stop_pull` | Unstaged and staged changes stop Pull before it starts, and stay |
| `pull_without_upstream_or_on_a_detached_head_is_refused` | No upstream; detached HEAD |
| `pull_with_nothing_new_says_up_to_date` | Nothing new: "is up to date with origin/…" |
| `a_rebase_already_in_progress_is_left_alone` | Pull never aborts a rebase that it did not start |
| `a_tag_named_like_the_branch_changes_nothing` | A tag with the branch's name: Pull and Push use the branch and keep its upstream (failed first with "heads/master has no upstream") |

All failed first. Not checked in the GUI: manual check #90.

## Missing settings in config.json (2026-12-01)

- The owner did not find `shell_commands` in their `config.json`: the file was older than the setting, and RAD wrote the defaults only into a new file. Now, when RAD reads a valid `config.json` (at start and each time the window becomes active), it adds each missing setting at the end with the value it uses, also keys missing inside an object (`code_font.size`, `language_servers.kotlin`, a server's `args`). Lists are not merged; present values stay as written, also wrong ones (their notes stay); the key order stays. It writes only when it added something, and never into a file it cannot read. `commit_message` is not added (no default). An old `theme` object's font becomes `code_font`. A failed write gives a note. Design: `docs/superpowers/specs/2026-12-01-config-defaults-design.md`.
- Once written, a default is the owner's value: a later change of that default does not reach the file.
- A read-only `config.json` is left as it is. Every atomic write (`write_atomic`: `config.json`, `projects.json`) now writes the file a link points to, so a link from a dotfiles folder stays a link, and keeps the file's permissions (found by the final review: the rename replaced the link with a file and made a 0600 file 0644).

| Test | Proves |
| --- | --- |
| `missing_settings_are_added_with_the_values_in_use` | An old file gets every missing setting at the end, keeps its own keys, gets no `commit_message`, and RAD uses the same values as before |
| `a_file_with_every_setting_is_not_rewritten` | Nothing missing: the file is not written (a one-line file stays one line) |
| `missing_keys_inside_a_setting_are_added_and_wrong_values_stay` | Keys inside `language_servers` and `code_font` are added; a list stays as written although RAD drops one of its entries; wrong values stay, with their notes |
| `an_old_theme_objects_font_becomes_code_font` | The old font is the one written, not the default font |
| `a_failed_write_of_missing_settings_gives_a_note` | A folder RAD cannot write: a note, and the settings still apply |
| `a_read_only_config_is_left_alone` | A read-only file is not written, and gives no note (failed first: it was rewritten) |
| `write_atomic_writes_through_a_link_and_keeps_the_mode` | A link stays a link, its file gets the new content and keeps mode 0600 (failed first: the link became a file) |

All but `a_file_with_every_setting_is_not_rewritten` (a guard) failed first. Not checked in the GUI: manual check #91.

## Rename and Terminate keep the terminal visible (2026-12-01)

- The Rename and Terminate buttons of a Terminal session opened GPUI dialogs, and RAD hid the native terminal surface under them (as it did for the right-click menu before 2026-11-30).
- Rename has no dialog now: the session's name in the header becomes a text field with the name selected. Enter or a click elsewhere keeps the new name; Escape keeps the old one; a blank name changes nothing. The Rename button, a double-click in the list and the right-click menu all do this; for another session they show it first. Renaming another session first keeps the typed name of the one in progress.
- Terminate (and ⌘W on a running session) asks with a macOS alert (`window.prompt`), a sheet that opens above the terminal surface.
- The buttons have icons and no "…": Rename (`pencil`), Terminate (`circle-stop`), Close for an ended session (`x`). The right-click menu item is "Rename".
- Still hiding the terminal in the Terminal view: the menus of the Projects bar and the title bar, the Quit and Close Window prompts, and notes. The terminal component can capture a still frame for drawing under a GPUI popup (`snapshot`); not used yet.
- UI only, no new test. Not checked in the GUI: manual check #92.

## Claude and Codex built in, with their sessions (2026-12-01)

- Claude and Codex are built in, after Terminal, like it; the default `shell_commands` is empty. An entry of `config.json` whose command is just `claude` or `codex` is not shown (the previous build wrote both into `config.json`). Terminal → Claude and Terminal → Codex have a check mark while shown; a click hides or shows the button and its folder and saves `show_claude` / `show_codex` (default `true`; a wrong value gives a note). Design: `docs/superpowers/specs/2026-12-01-claude-codex-folders-design.md`; plan: `docs/superpowers/plans/2026-12-01-claude-codex-folders.md`.
- An arrow before Claude and Codex opens their folder: the 5 newest sessions started in the selected project's folder, with title and age; a click resumes one in a new session named after it (`claude --resume <id>`, `codex resume <id>`). The name still starts a new session. Open folders are remembered while RAD runs. The lists are read in the background when a folder opens, when the selected project changes and when the Terminal view shows (`terminal::history`).
  - Claude: `~/.claude/projects/<folder>/*.jsonl` (`<folder>`: the path with every character other than a letter or a digit as `-`; it matched all 39 folders on the owner's Mac), newest by change time; the title is the last `customTitle`, else `aiTitle`, else `lastPrompt`, from the last 256 KB of the file (files reach 70 MB).
  - Codex: the newest of at most 200 rollouts under `~/.codex/sessions/` whose `session_meta` has the project folder as `cwd`; the title from `~/.codex/session_index.jsonl` (the last line of an id), else the first typed message in the first 64 KB.
  - A one-off probe on the owner's folders (not kept): Claude found 2 and 5 titled sessions in two projects in about 5 ms, Codex 0 and 3.
- The folders list what the agents' own resume lists show: Claude leaves out sessions where nothing was said, side chains and SDK runs (`entrypoint` `sdk-…`, such as `claude -p`); Codex keeps `cli`, `vscode` or no `source`, not `exec`, MCP or subagent threads. On the owner's Mac: Claude `cli` 212 files, `claude-desktop` 20, `sdk-cli` 218, `sdk-ts` 2; Codex `vscode` 54, `exec` 9. A session id must be hex digits and `-` (a UUID) or the session is not listed: it goes into a shell command, and `shell_quote` quotes for POSIX shells, not fish (found by the final review). An ended session reloads the open folders; the arrow is a 24 px target with a hover and a tooltip.
- Not read: `CLAUDE_CONFIG_DIR` and `CODEX_HOME` (other folders than `~/.claude` and `~/.codex`). Deferred from the final review: a Codex first message cut inside a multi-byte character at 64 KB gives "Untitled"; Claude folder names over 200 characters (Claude cuts and hashes them); an empty `customTitle` keeps the old name; a past session that still runs in RAD can be resumed a second time.

| Test | Proves |
| --- | --- |
| `shell_commands_are_empty_by_default`, `show_claude_and_codex_are_on_unless_the_file_says_false`, `the_menu_writes_show_claude_and_keeps_the_rest` | The new defaults, keys, notes and the menu's write |
| `claude_folder_names_replace_every_other_character` | Claude's folder name, also for `.`, `_` and non-ASCII |
| `claude_titles_prefer_the_custom_name_then_the_ai_title_then_the_last_prompt`, `claude_reads_the_title_from_the_end_of_a_long_file` | The title order, the last of each, one line; a 400 KB file |
| `claude_lists_the_five_newest_sessions_of_the_folder` | Newest first, five, only that folder's `.jsonl` files |
| `codex_lists_the_newest_sessions_of_the_folder_only`, `codex_titles_come_from_the_index_then_the_first_message` | The `cwd` match (not a subfolder), a broken file, titles from the index or the first typed message |
| `missing_folders_give_no_sessions`, `ages_read_now_minutes_hours_days` | No `.claude` or `.codex`; the age text |
| `claude_and_codex_entries_of_config_are_not_shown_twice`, `a_resumed_session_runs_the_agent_with_its_id_and_title` | The filter of `config.json` entries; the resume commands, quoted |
| `sessions_with_other_ids_are_not_listed` | A file name or a Codex id that would break out of the quotes under fish is not listed (failed first: it was) |
| `claude_lists_only_sessions_that_its_own_list_shows`, `codex_lists_only_interactive_sessions` | SDK runs, side chains and empty Claude sessions; Codex `exec`, MCP and subagent sessions are not listed (failed first) |

All failed first (the functions were missing). Not checked in the GUI: manual check #93.

## Seven sessions and "…more" in the Claude and Codex folders (2026-12-01)

- An open folder lists the 7 newest sessions (it was 5). "…more" under them, shown while there are more, lists 7 more on each click; a folder opens with 7 again. The session list of the Terminal view scrolls when it is taller than the window.
- RAD reads one session more than the folder lists, to know when to show "…more". A longer list reads further back: 10 Claude files and 40 Codex rollouts for each session asked for (it was 50 and 200 in all), so sessions behind many `claude -p` or `codex exec` runs still appear. A read for a shorter list that ends after a longer one is dropped.

| Test | Proves |
| --- | --- |
| `claude_reads_further_back_for_a_longer_list`, `codex_reads_further_back_for_a_longer_list` | 60 newer `claude -p` runs or 250 newer `codex exec` runs hide 3 sessions from a read of 1 but not from a read of 8 (failed first: the fixed limits found none) |

Not checked in the GUI: manual check #93.

## Run buttons for justfile recipes (2026-12-01)

- In Browse, a justfile (`justfile` in any letter case, or `.justfile`) has a 14 px strip before the line numbers with a ▶ on each recipe line. A click dispatches `RunInTerminal`: the window shows the Terminal view and starts a session "just <recipe>" with `just --justfile <path> <recipe>` (the path from the project folder; just runs the recipe in the justfile's folder). A recipe that needs arguments runs anyway and just prints its usage (the owner's choice). Design: `docs/superpowers/specs/2026-12-01-justfile-run-buttons-design.md`; plan: `docs/superpowers/plans/2026-12-01-justfile-run-buttons.md`.
- RAD finds the recipes with its own line scanner (`browse::justfile`), not a grammar: `tree-sitter-just` 0.2.0 needs tree-sitter 0.25, which Cargo cannot link next to RAD's 0.26, and the UI kit's gutter has no icons or clicks and takes no new languages, so justfiles stay plain text.
- The strip is RAD's own element after the editor. Its canvas reads the editor's layout of the frame (`range_to_bounds`) and, when the lines moved, keeps their places and calls `request_animation_frame` (`window.refresh()` is dropped while a frame is drawn); the buttons are placed from those places, so they follow a scroll one frame late. A justfile tab observes its editor, so a scroll draws Browse again.
- A justfile whose path contains `'` or `\` gets no ▶: `shell_quote` quotes for POSIX shells, and fish reads `\` inside single quotes.
- The final review (checked against just 1.58 and fish 4.9) found one bug, fixed: a triple quote inside a normal string or a comment (`q := "'''"`) opened a multi-line string and hid every ▶ after it. Deferred from the review: a recipe header split over lines gets no ▶; a UTF-8 BOM hides a recipe on line 1; a relative path that starts with `-` or `=` breaks the command (`--justfile=<path>` would fix it); with ⌘F open, a ▶ can show beside the search panel; scrolling with the pointer over the strip does nothing; the strip stays empty for a path with `'` or `\`.

| Test | Proves |
| --- | --- |
| `justfiles_are_named_justfile_in_any_case_or_dot_justfile` | The file names, not `*.just` or a `justfile` folder |
| `recipe_lines_with_parameters_dependencies_and_marks`, `bodies_and_multi_line_strings_are_skipped` | Defaults with `:` in quotes, brackets and backticks, `@`, `$`, `*`, dependencies, attribute lines, CRLF; the name's byte range |
| `assignments_settings_and_other_lines_are_not_recipes` | `:=` with and without spaces, `alias`, `set`, `export`, `import`, `mod`, comments, multi-line `if` (passed against the empty stub too: it guards the scanner) |
| `the_command_names_the_justfile_from_the_project_folder` | The command, the name, the quoting, no command for `'` or `\` |
| `triple_quotes_inside_strings_and_comments_open_no_string` | `'''`, `"""` or ```` ``` ```` in a normal string, after `#`, or closed on the same line hides no later recipe (failed first: found the review's bug) |

The others failed first (stubs). Not checked in the GUI: manual check #94.

## Multiple windows (2026-12-01)

- RAD shows several windows, each with its own open projects, as in IntelliJ (the owner's choice). File → New Window (⌘N), the Dock menu and Open in New Window (project and group menus) open one. A project is open in one window at a time; the other windows mark it with a ring and bring its window to the front on a click. ⇧⌘W closes a window (its projects close); the last window quits RAD as before. ⌘Q asks once for the running sessions of all windows. The next start opens every window that was open at quit, at its place. Design: `docs/superpowers/specs/2026-12-01-multiple-windows-design.md`; plan: `docs/superpowers/plans/2026-12-01-multiple-windows.md`.
- `projects.json` format 2: `windows` (back to front: open projects, view, layout, place with the display's UUID), with `project_ui` and `review_base` shared at the top. A format 1 file becomes the first window; an older RAD refuses format 2 and saves nothing.
- Code: the app-wide `Projects` entity (`projects/shared.rs`) owns the store with every window's state, Git discovery, one file watcher, the login environment and saving. `Session` stays per window as a view onto its own entry and forwards the events of its window, so Browse, Review and Terminal kept their code. One `LanguageManager` serves the app: a document stays open in its server while any window shows it, file changes reach the servers once, and the title bar shows only the status of the window's own servers. `app/windows.rs` opens, finds and closes windows and runs Quit; a settings change reaches every window through observers of the shared settings.
- Found in the GUI and fixed: a global action (New Window, Quit) runs while the active window is busy, so reading that window failed; ⌘Q with running sessions then did nothing. Both now run after the window's update (`cx.defer`).
- BetterTouchTool on the test Mac re-tiles new windows within about 150 ms, so the 28 px step of a new window could not be watched; the step is unit-tested, and the new window takes the size of the window in front.

| Test | Proves |
| --- | --- |
| `a_project_open_in_another_window_stays_there`, `open_group_skips_projects_open_elsewhere_and_selects_one_open_here`, `remove_project_closes_it_in_the_window_that_has_it` | One project, one window; open, open group and remove reach the window that has the project |
| `sanitize_keeps_a_project_only_in_the_first_window_that_lists_it`, `add_window_drops_projects_open_elsewhere_and_remove_window_closes_its_projects`, `all_open_lists_the_open_projects_of_every_window` | A hand-edited or new window never shares a project; servers and watching see every window's projects |
| `a_new_window_takes_the_layout_but_shows_browse_and_the_projects_bar` | A new window's layout |
| `a_format_1_file_becomes_the_first_window`, `projects_round_trip` | The migration (open projects, view, layout, tabs, base branches) and a round trip with two windows and a place |
| `windows_are_saved_back_to_front_with_unknown_ones_first`, `a_window_gets_its_own_events_and_the_shared_ones` | The saved window order; one window's selection, closed projects and refresh never reach another window |
| `a_new_window_steps_down_and_right_of_the_front_one` and three more placement tests | The new window's place and a restored window on a smaller or missing display |
| `a_document_two_windows_show_stays_open_until_both_let_go`, `the_servers_see_a_new_revision_whenever_the_text_changes` | A language server keeps a document that another window still shows, and gets every text change from any window |
| `each_shortcut_reaches_its_action` | ⌘N, ⇧⌘W, ⌘M and ⌘` in Browse, Review, the Terminal view and a focused terminal |

The model, persistence, placement and viewer tests failed first. GUI: manual check #95 passed on `dist/RAD.app` with the test folders: one JDT LS for B while two windows ran; the close and quit questions counted the right sessions; three windows came back at their places. Found in that run and fixed: macOS's own ⌘` did not switch GPUI windows, so RAD binds ⌘` (Window → Next Window) itself; a real ⌘` key press on the owner's keyboard worked (2026-12-02). After the final review: the shared language server now gives each document text its own revision (two windows' counters could match for different text, so a change was not sent; `the_servers_see_a_new_revision_whenever_the_text_changes`), and ⌘Q with every window minimized brings the front window back with its question (before, the question opened in a minimized window). Also checked then: a window minimized or full screen at quit saves its normal place and comes back there as a normal window.
- Four small bugs from the review, fixed later the same night; each was first shown failing in the GUI where it could be: a base-branch change now reaches Review in every window at once (before: only when that window became active; `a_base_branch_change_reports_only_a_real_change`); a failed save shows its note once, in the front window (before: in every window; the window event test checks that notes no longer go to each window); Remove… of a project open in another window stops the terminal sessions of the window that has it when you click OK (before: of the window that had it when RAD asked, so a project moved in between kept its shell running); Add Project Folder… adds the chosen folders to the front window when its own window closed while the picker was open (before: they were dropped).

## Terminal size on a display with another scale (2026-12-02)

- Bug: a window moved from the Retina display (scale 2) to a 1x monitor showed its terminal at half size in the top-left corner. `gpui-libghostty`'s macOS shim gives Ghostty the new scale and size (`ghostty_surface_set_content_scale`, `ghostty_surface_set_size`) but leaves the `contentsScale` of Ghostty's Metal layer at the scale of the first display, and Ghostty sizes its frames from that layer. Ghostty's own app sets it in `viewDidChangeBackingProperties`; the shim has no such step, also in `gpui-libghostty` 0.4.1.
- Fix: before the terminals paint, `TerminalPanel::render` calls `terminal::scale::sync_layer_scale`. It gives the layer of each `GpuiGhosttyView` in the window the window's scale, without Core Animation actions, as Ghostty's app does. The owner checked it on the 1x monitor: the size is right after the move.
- The owner then saw a short flash while the window crossed: the text grew for a moment on the 1x monitor and shrank on the Retina display. Until Ghostty draws at the new scale, the layer shows its last frame, and Ghostty's top-left contents gravity shows it at double or half size. With the new scale RAD now also sets the gravity to resize, so the last frame keeps its size (on the Retina display it can look soft for a moment).
- Test: `only_the_layers_of_views_of_the_class_take_the_new_scale_and_stretch` (failed first for the scale, then for the gravity). It uses `NSButton` in place of the shim's view class, which a test binary does not link. GUI: the owner checked the flash fix on the DELL too; manual check #96 passed.

## Session state dots (2026-12-02)

- The owner's request: the Terminal view's session list shows a dot instead of the words "running" and "exited", like the dots elsewhere, in the colors of the header's state. Each row now ends with a 7 px dot, as an open project's row in the Projects bar does; the dot at the start of the row is gone. A running session's dot has the green of the Projects bar's open mark, and an exited session's dot is red (before: gray).
- The header keeps its words "Running" and "Exited" in the same two colors: `state_color` gives both. Before, "Running" had the theme's success green, a slightly different green.
- No unit test: the change only places and colors a dot. The owner looked at it in the app: manual check #97 passed.

## One bottom bar height; Browse's bar (2026-12-02)

- The owner's request: Browse's bottom bar was lower than the others. `app::layout::bottom_bar` now makes every bottom bar: 33 px high (a small button, 4 px above and below, the top border), small buttons, on the Projects bar, in Review and in Browse.
- Browse's bar always shows under an open file. On the right, Copy Reference: the button keeps its copy icon and says "Copy Reference" in place of the whole reference; the tooltip names the reference it copies. On the left, the language text moved there from the row above the editor and is short: the server and one word, for example "Java (JDT LS) ready", "starting…", "importing…", "failed" (`language_label`). The whole message (an import's progress, a failure) shows on hover. Settings… and Restart moved with it and show when the server failed.
- Tests: `the_language_text_is_the_server_and_one_word`, `the_language_tooltip_keeps_the_whole_message` (failed first). The owner looked at it in the app: manual check #98 passed.

## ⌘-click opens links in the terminal (2026-12-02)

- Bug: a ⌘-click on a link in a terminal did nothing. Ghostty asks the embedder to open a clicked link (`GHOSTTY_ACTION_OPEN_URL`); the shim of `gpui-libghostty` answers only render actions, and Ghostty's fallback opener (patched in `gpui-libghostty`) refuses clicked links, which have the kinds `unknown` and `osc8`, on macOS. The mouse events and the ⌘ modifier reach Ghostty correctly. No release has a fix (0.4.1 and upstream's main checked), and RAD cannot wrap it: the request never leaves the library's compiled shim, and its options have no hook for links.
- Fix: the owner's fork `github.com/igr/gpui-libghostty`, branch `rad-open-url` from the 0.4.1-rc.1 tag, commit `53ba76d`. Its shim opens the link through `NSWorkspace`, as Ghostty's macOS app does: a URL with a scheme as it is, anything else as a file path. `Cargo.toml` points `gpui-libghostty` at that commit with `[patch.crates-io]`; a Git build downloads Ghostty's pinned source archive itself.
- No unit test: the change is in the library's shim and opens the browser. The owner checked it in the app: manual check #99 passed.

## Group icon (2026-12-02)

- Group rows in the Projects bar show Lucide `layers` (stacked sheets) in place of `archive` (a storage box), the owner's pick from eight Lucide icons. `archive` left RAD's icon list; `layers` was already in it.
- Later the same day, the owner's pick for the bottom of the Projects bar: + Project shows Lucide `folder-plus` and + Group `layers-plus`, in place of `circle-plus`, so each matches what it adds (a folder for projects, layers for groups). Review's Stage keeps `circle-plus`.

## Language messages only in Browse's bottom bar (2026-12-02)

- The owner's request: while a language server starts, its messages show only in the bottom bar, where its state is. The title bar showed the message of any starting or failed server of the window's open projects (`status_summary`); that text and `status_summary` are gone.
- Browse's bottom bar shows the server and its message while it starts, for example "Java (JDT LS) importing: Maven 40%" (before: one word, "importing…"), and "failed: <error>" once it failed. A long message ends in "…"; Settings…, Restart and Copy Reference keep their width.
- Test: `the_language_text_is_the_server_and_its_messages` (failed first for the import message). The owner looked at it in the app: manual check #100 passed.

## ⌘-click goes to the definition (2026-12-02)

- The owner's request, as in IntelliJ: a ⌘-click on a name in Browse's editor goes to its definition, like ⌘B. On mouse down the editor puts the text cursor at the click; a capture-phase mouse-up listener around the editor then runs Go to Definition from there (`definition_click`). Only for Java and Kotlin files, only for one left click with ⌘ alone (`is_definition_click`: ⌥ and ⇧ clicks keep adding cursors and extending the selection), and not after a ⌘-drag that selected text.
- The UI kit's editor has its own ⌘-click through an LSP `DefinitionProvider`, with an underline on ⌘-hover; RAD's navigation does not go through that interface, so it is not used.
- Test: `only_one_command_click_goes_to_the_definition` (failed first). The owner checked it in the app: manual check #101 passed.

## A failed project import shows in the bottom bar (2026-12-02)

- Found with ⌘-click in the owner's Gradle project: every definition came back empty, while the bar said "Java (JDT LS) ready". JDT LS's workspace log showed the Gradle import failing: the build's `awls-repositories` plugin needs credentials (`PKG_USER`/`PKG_TOKEN`, or the Gradle properties `mvnPackageUser`/`mvnPackageToken`) that RAD's environment does not have. Without the import, JDT LS resolves nothing, not even a class in the same package.
- A throwaway probe (a live test, not kept) ran JDT LS 1.63 on a Gradle build that throws. JDT LS sends `language/status` `ProjectStatus` `WARNING` and an error diagnostic on the project folder whose message is the Gradle chain ending with the cause ("Gradle properties 'x' & 'y' are not set."). Then it still sends `Started` and `ServiceReady`, and a definition request answers `[]`.
- RAD now reads `textDocument/publishDiagnostics`: an error on a URI that is not a Java or Kotlin source (a project folder, `pom.xml`, a Gradle file) is an import error (`import_error`: the last line of its first error), kept per URI until that URI has no error. While a server has one, its state is "project import failed: <cause>" in place of "ready", so Browse's bar shows it with Settings… and Restart. Restart after fixing the build re-imports.
- Tests: `import_errors_come_from_errors_on_a_project_folder_or_build_file`, and `server_status_shows_failed_imports_and_unready_jdt` grew a failed Gradle import (both failed first). The owner saw the failed import in the bar for their Gradle project; the fix-and-Restart part of manual check #102 is not run.

## Details… for a failed server; the bar stays at the bottom (2026-12-02)

- The owner's requests. A failed or unavailable server shows only its state in the bar, "Java (JDT LS) failed", and Details…, left of Settings…, opens a popup above the bar with the whole error and Copy (`language_details`, the UI kit's `Popover`). An import error now keeps the whole Gradle or Maven chain (before: its last line), and its state reads "Project import failed:" with the chain below.
- The bar was the last row of the editor block, so the Definitions and References panel opened under it and pushed it up. It is now its own row of Browse's middle column, after that panel (`render_bottom_bar`), so it stays at the bottom.
- Tests: `the_language_text_is_the_server_and_its_messages`, `the_language_tooltip_keeps_the_whole_message`, `import_errors_come_from_errors_on_a_project_folder_or_build_file` and `server_status_shows_failed_imports_and_unready_jdt` changed (each failed first). The owner looked at it in the app: manual check #103 passed.

## The last commit's message in Review (2026-12-02)

- The owner's request: an icon-only button by Review's message box that fills it with the previous commit's message. The button is first in the row before Generate, with Lucide `rotate-ccw-clock` (the former `history` icon) and the tooltip "Use the last commit's message". A click reads `git log -1 --no-show-signature --format=%B` in the background (`commit::last_message`) and puts the text in with `replace_all`, so ⌘Z brings the typed text back, as with Generate. A branch with no commit shows Git's error in the row's result line. `--no-show-signature` keeps a `log.showSignature` config from printing the signature check into the message.
- Test: `the_last_message_is_the_whole_message_of_head` (failed first). The owner checked it in the app: manual check #104 passed.

## Update in Review (2026-12-02)

- The owner's request: an Update button next to Pull. It finds the branch this one came from, pulls it, and rebases the current branch onto it; a failed rebase is rolled back as with Pull.
- The base is Review's (`review_base` of the worktree, else `main`, then `master`), the same branch the Branch list compares against. `push::update`: a local base with an upstream is fetched into its remote-tracking ref, then fast-forwarded with `git fetch . <tracking>:<base>` (Git refuses a base that another worktree has checked out); a base with its own commits while the remote moved on is refused. A remote base (`origin/main`) is fetched; a local base without an upstream is used as it is. Then `git rebase --no-autostash <base>`; a stopped rebase is aborted by Pull's `abort_rebase`, which names the conflicting files. Refused like Pull: a detached HEAD, uncommitted changes, a rebase in progress; and the base branch itself ("use Pull").
- The text says what happened to both, for example "Pulled 1 commit into main from origin/main. Rebased feature onto main." Pull now shares `head` and `has_changes` with Update.
- Tests: `update_pulls_the_base_and_rebases_the_branch_onto_it`, `update_from_a_remote_base_fetches_it`, `update_from_a_local_base_without_upstream_rebases_onto_it`, `a_conflict_during_update_aborts_the_rebase`, `update_refuses_the_base_itself_uncommitted_changes_and_a_diverged_base` (all failed first). The owner ran Update on one of their branches: manual check #105 passed in part.

## Review's paths cut on the left (2026-12-02)

- The owner's request: a long path in Review lost its file name, because labels cut text at the end. The file rows of the change list and the header above the diff now cut on the left (`text_ellipsis_start`, which the GPUI build has), so the end of the path, the file name, stays in sight. No unit test: only the label's text overflow changed. The owner looked at it in the app: manual check #106 passed.

## Review's changes as a tree (2026-12-02)

- The owner's request: the change list as a tree, like Browse's, without file icons, with the status letters and colors it has. Each category (Staged, Unstaged, Untracked, Conflicted, the branch's and a commit's changes) lists its changes under folder rows: folders first, then files, each by name (`change_tree`, tested on paths). With Browse's Compact Folders setting, a chain of single folders shares one row (`main/java/com/x`). A file row shows the status letter and the file name; a renamed file shows its old path → its new name.
- A folder row has a chevron and, in a checkable category, a checkbox for all its files (checked, unchecked or partly, like the category's). A click on the row collapses or expands it; the collapsed folders live in memory per worktree and category. The folder and file names are cut on the left.
- Tests: `changes_show_as_a_tree_with_compact_folders`, `without_compact_folders_each_folder_has_its_row`, `a_collapsed_folder_hides_what_is_under_it` (failed first). The owner looked at it in the app: manual check #107 passed.

## The branch in Review's top row (2026-12-02)

- The owner's request: the branch name in Review's top row, next to Branch commits and its base. After the mode buttons, in both modes, a chip shows the checked-out branch (or "detached HEAD", or "<branch> (no commits yet)") in the Tree's branch badge colors; in Branch commits mode the yellow base chip follows it. A long name ends in "…"; the tooltip has the whole name. The text comes from the same `branch_text` as the worktree row of the list. No unit test: only the top row changed. The owner looked at it in the app: manual check #108 passed.

## Pictures in Browse (2026-12-02)

- The owner's request: preview common images in Browse when they are clicked. A PNG, JPEG, GIF, WebP, BMP, ICO or TIFF file opens as a picture (`Content::Image`, size and time only; GPUI reads and draws the file, so there is no 8 MB limit). An SVG is read as text and shows as a picture too; Source in the editor header shows its text, and a search match, a line or a definition opens it as text. Git snapshots of pictures stay "Binary file".
- The picture is centered and made smaller to fit, never larger (`ObjectFit::ScaleDown`), on a light checkerboard drawn only under the picture, so a black icon is seen in the dark theme. The header shows `width × height · size` instead of Definition and References. When the file changes on disk (new size or time), RAD drops GPUI's cached picture, so it is read again. Copy Reference copies the picture's path.
- Tests: `pictures_are_known_by_their_extension`, `a_picture_is_not_read_as_text_but_an_svg_is`, `a_file_on_disk_shows_as_a_picture_and_an_svg_also_as_its_source`, `a_picture_changed_only_when_its_size_or_time_changed`, `the_size_line_of_a_picture_has_its_pixels_and_bytes`, `the_checkerboard_has_every_other_square_cut_to_the_picture`, `only_a_target_in_the_text_opens_an_svg_as_its_source` (failed first). The owner looked at it in the app: manual check #109 passed.

## Closing a Browse tab with its × (2026-12-02)

- The owner's bug: after a click on a tab's ×, Browse showed "No file open" instead of the tab before it; ⌘W worked. The click on the × also reached the tab under it, whose click made the closed tab's index active again: past the end after the last tab closed, and the wrong tab after another tab closed. The × now stops the click, as the Projects bar's × does. No unit test: RAD has no GPUI event tests. The owner checked it in the app: manual check #110 passed.

## Tab keys in Browse (2026-12-02)

- The owner's request: ⌥1–⌥9 switch Browse's editor tabs, and ⌥[ and ⌥] go to the tab before and after. New action `SelectTab { number }` in Browse's key context, like the Terminal view's ⌥1–⌥9 for sessions; ⌥9 with fewer tabs does nothing. A click on a tab and the keys share `activate_tab`.
- ⌥[ and ⌥] (with Navigate → Previous Tab and Next Tab) did nothing on the owner's Mac, although the keymap test matched them; the owner dropped them, and they are removed.
- A tab that shows a picture or a message (a binary file, Loading…) does not draw the editor, so the focus that Browse gave the editor was outside the drawn view and Browse's keys did nothing there (the owner saw ⌥1–⌥9 fail). The picture and the message now take the editor's focus.
- ⌥1–⌥9 work in the code editor (key context `Input mode=editor`) and in the rest of Browse, but not in a search field (a plain `Input`): there a `NoAction` binding lets them type, because some keyboard layouts type [ ] { } | with ⌥ and a digit.
- Tests: `a_tab_key_picks_the_tab_of_its_number`, and `each_shortcut_reaches_its_action` checks ⌥1–⌥9 in the editor, the file tree, a search field, the Terminal view and Review (failed first). The owner checked ⌥1–⌥9 in the app (manual check #111).

## Edit mode in Browse (2026-12-02)

- The owner's request: files open read-only; ⌘E turns on edit mode for the open file only, ⌘S saves it, and ⌘E turns edit mode off. A tab in edit mode has another color: the green of the branch badge (`rad.branch_badge` of the theme, with `branch_badge_foreground` text), paler when the tab is not shown. A dot after the name shows unsaved changes. Edit → Toggle Edit Mode and File → Save have the keys.
- Each tab has `editing` and `dirty`. The editor element gets `readonly(!editing)`. After each change of the text, `dirty` says whether the text differs from the document's text. Only a file on disk with valid UTF-8 text can be edited (`edit_refusal`); else RAD shows a note. An SVG in edit mode shows its source.
- ⌘S writes the text in place (`save_file`, `fs::write`), so the file keeps its mode and a link stays a link. The saved text becomes the document's text at once: other tabs of the file show it, the language server and the outline get it, and the file watcher later reads the same text and changes nothing. The saving tab keeps its undo history.
- A change on disk does not replace unsaved changes: the tab keeps its text, and the header says "The file on disk changed. Saving replaces it." Without unsaved changes the tab shows the new text; when the file is gone, edit mode ends. Copy Reference uses the text the tab shows, so its lines fit the unsaved text.
- The owner's change (2026-12-03): unsaved text lasts only while the editor has focus, and RAD does not jump in unsaved text. A tab is saved when its editor loses focus (`InputEvent::Blur`). GPUI sends it also when the editor is no longer drawn (another tab, view or project) and when the window loses focus (another window or app). A tab is also saved before ⌘E ends edit mode, before a tab, project or window closes, before ⌘Q quits, and before ▶ runs a justfile recipe (just reads the file on disk). When a file cannot be written, a note says why and the tab, project or window stays open; ⌘Q stops and shows that window. Quitting from the Dock or at logout saves too, but cannot stop. The first version asked before it discarded unsaved changes (Discard Changes); those questions are gone, and `ask`, `closing_text` and `unsaved_note` with them.
- Go to Definition, Find References, the ⌘-click, Back and Forward show the note "Save “<name>” first (⌘S): RAD does not jump in unsaved text." while the active tab has unsaved changes. A click in the Outline takes the focus, so the tab is saved first and the jump runs.
- Tests: `only_a_text_file_on_disk_can_be_edited`, `saving_writes_into_the_file_and_keeps_its_mode_and_links`, and `each_shortcut_reaches_its_action` checks ⌘E and ⌘S in the editor and nowhere outside Browse (failed first). Saving on focus loss and the blocked jumps have no unit test (Browse has no GPUI test harness); manual check #113 covers them. In the app: #112 passed on 2026-12-03 with the first version (the library source was not tried; a unit test covers it), and #113 passed the same day with saving on focus loss.
- Not done: a CRLF file gets LF line ends where the user presses Return (the editor inserts `\n`).

## A pre-push hook's output in the Push popup (2026-12-03)

- Found in the run of 2026-12-03 (#90): a pre-push hook that printed 200 lines with `echo` and failed gave a popup with only Git's last line. Git 2.55 passes a pre-push hook's stdout on to its own stdout, and the error text had only stderr. Commit hooks are not affected: Git sends their stdout to stderr.
- Push and Force Push now fail with stdout, then stderr. The popup's text has its own scroll area, at most half the window high, with a scrollbar; it opens at its end (`ScrollHandle::scroll_to_bottom`), so Git's last line shows.
- Test: `a_rejecting_pre_push_hook_shows_its_output_before_gits_error` (failed first). The scroll has no unit test (Review has no GPUI test harness); the owner checked it in the app (#90).

## Origin branches in Review (2026-12-03)

- The owner wants to check out a branch of origin without the Terminal, and to see origin's branches first. Design: `docs/superpowers/specs/2026-12-03-review-origin-branches-design.md` (approach 1: fetch when the panel opens and on Refresh).
- Review's top row has Origin (cloud icon) before Tree. Both use the right panel and its width. `UiState::toggle_review_tree` and `toggle_review_origin` keep at most one open; `review_origin` is saved.
- `push::fetch_origin` runs `git fetch --quiet --prune origin`. `push::origin_branches` reads `refs/remotes/origin/` with `git for-each-ref` (name order, no `origin/HEAD`). `push::checkout` switches to the local branch of that name or creates one that tracks origin's, and refuses changes and a rebase in progress as Pull does. Checkout is a `RemoteAction`, so one remote action runs at a time; its row says "Checking out…".
- The window's refresh event now says whether the owner asked for it (`RefreshRequested { manual }`). ⌘R and the Refresh buttons fetch; a window that comes to the front does not, because a fetch can ask an SSH agent for approval each time.
- Tests: `origin_branches_are_the_fetched_ones_in_name_order_without_head`, `a_fetch_drops_branches_deleted_on_origin`, `without_origin_there_is_nothing_to_fetch_or_list`, `checkout_creates_a_tracking_branch_or_switches_to_the_local_one`, `checkout_refuses_uncommitted_changes`, `the_tree_and_origin_panels_close_each_other`, and the refresh event in `a_window_gets_its_own_events_and_the_shared_ones` (all failed first). The panel has no unit test (Review has no GPUI test harness); manual check #114 covers it.

## OpenCode and the Agent menu (2026-12-03)

- The owner's request: "Add menu option Agent that shows submenu: Claude, Codex (move them to submenu). And also, add new one "OpenCode". Use its icon for the button."
- The Terminal menu has the submenu Agent with Claude, Codex and OpenCode. Claude and Codex are no longer items of the Terminal menu itself. Each item has a check mark while the Terminal view shows that button. A click hides or shows the button and saves `show_claude`, `show_codex` or `show_opencode` in `config.json` (default `true`).
- OpenCode is a third built-in agent (`Agent::OpenCode`), after Codex. Its button runs `opencode` in the project folder, as the Claude and Codex buttons run their programs. The button and its sessions show the OpenCode icon of Material Icon Theme 5.40.0: `opencode.svg`, and `opencode_light.svg` for a light theme. Their license is MIT, as for the other icons of that theme. An entry of `shell_commands` whose command is just `opencode` is not shown.
- OpenCode has no folder of past sessions. OpenCode 2.4 keeps its sessions in a SQLite database (`~/.local/share/opencode/opencode.db`). RAD can read it only with a SQLite library, or with `opencode session list`. That command goes through OpenCode's background service, or through a private server (`--standalone`). Both are much more work than a folder read, so RAD does not list OpenCode's sessions.
- `ShowAgents` has `shows` and `set` for one agent, and `show_key` gives the key of an agent in `config.json`. `terminal_menu` builds the Terminal menu, so a test can read it.
- Tests: `opencode_is_built_in_without_a_list_of_sessions`, `an_opencode_entry_of_config_is_not_shown_twice`, `show_opencode_is_on_unless_the_file_says_false`, `each_agent_has_its_own_switch_and_key` and `the_terminal_menu_has_the_agents_in_its_agent_submenu`. `rad_icons_are_found_by_name`, `missing_settings_are_added_with_the_values_in_use` and `a_resumed_session_runs_the_agent_with_its_id_and_title` now cover OpenCode too. All failed first. The button has no unit test (the Terminal view has no GPUI test harness); manual check #115 covers it.
- Found on the way: Cargo does not build RAD again when a new file is put in `assets/icons`. The build embeds the new icon only after a source file changes, for example after `touch src/app/assets.rs`.

## Tab and session keys as in Zed (2026-12-03)

- The owner asked for ⌘← and ⌘→ to switch Browse's editor tabs, and ⌘↑ and ⌘↓ to switch the Terminal view's sessions. In the code editor ⌘← and ⌘→ go to the start and the end of the line, so the owner chose Zed's keys for the tabs: ⌘⌥← and ⌘⌥→ (`PreviousTab`, `NextTab` in Browse's key context). ⌘↑ and ⌘↓ (`PreviousSession`, `NextSession`) are bound to the Terminal view's key context, so they also work while a terminal has the focus; the terminal program does not get them.
- Both go round at the ends: after the last tab or session comes the first (`app::step_index`). The sessions follow the order of the Sessions list (`neighbor`, next to `numbered`). The tabs use `activate_tab`, as a click and ⌥1–⌥9 do, so a file in edit mode is saved when its tab is left.
- Tests: `a_step_goes_to_the_next_or_previous_item_and_round_at_the_ends`, `up_and_down_go_through_the_list_and_round_at_its_ends`, and `each_shortcut_reaches_its_action` checks the keys in the editor, a search field, the rest of Browse, the terminal and Review (all failed first). ⌥[ and ⌥] passed the keymap test and still did nothing in the app (#111), so manual check #116 checks these keys in the app.

## More keys after a comparison with Zed and VS Code (2026-12-03)

- The owner's list: the sessions use ⌘⌥← ⌘⌥→ like the tabs, and ⌘↑ ⌘↓ go to the terminal program again; ⇧⌘[ ⇧⌘] also go to the tab or session before and after; ⌘Enter in the commit message; ⌘K in the Terminal view; ⌃G for Go to Line; ⌘= ⌘- ⌘0 for the font size. ⌘P, ⌥1–⌥9 and ⌘O stay as they are.
- ⇧⌘[ ⇧⌘] are bound as `cmd-{` and `cmd-}`, as in Zed's keymap: for a shifted key that is not a letter, GPUI gives the shifted character without ⇧.
- ⌃G (`GoToLine`, in Browse only, so a terminal program still gets ⌃G) opens `LinePicker`, next to Quick Open. `line_and_column` reads `12` or `12:5`; `offset_of` finds the place and stays within the text. It opens through `open_location`, so ⌘[ goes back.
- ⌘= ⌘- ⌘0 (`IncreaseFontSize`, `DecreaseFontSize`, `ResetFontSize`, app-wide) set `config::FontSizeChange`. `apply_code_font` adds it to `code_font.size` and keeps the sum from 6 to 72, so a reload of config.json keeps the change. It lasts until RAD quits.
- In a focused terminal, ⌘K and ⌘= ⌘- ⌘0 are Ghostty's own keys: its macOS defaults (in the Ghostty source that RAD builds) clear the screen and change the font size of that session. RAD binds ⌘= ⌘- ⌘0 to `NoAction` in the terminal's key context, so they reach it, and binds nothing to ⌘K there.
- ⌘Enter: the message field sends `PressEnter { secondary: true }`, and `commit_from_message` commits when `commit::can_commit` allows it, the same rule as the Commit button.
- Tests: `each_shortcut_reaches_its_action` (the new keys in each context), `the_field_takes_a_line_or_a_line_and_column_from_1`, `a_line_and_column_give_an_offset_in_the_text`, `a_font_size_step_stays_from_6_to_72` and `commit_needs_checked_files_a_message_and_no_running_write`; all failed first. Manual check #117.

## Go to Line on ⌘L (2026-12-03)

- After a comparison with IntelliJ's macOS keymap (IntelliJ IDEA 2026.3) and Zed's, the owner chose ⌘L, IntelliJ's key, for Go to Line in place of ⌃G, Zed's key. In IntelliJ ⌃G selects the next occurrence. ⌘L is ⌘ plus one key, as the 2026-11-29 rule asks.
- Not taken from the same comparison: ⇧⌘O for Go to File, ⌥⇧⌘C for Copy Reference, ⇧⌘K for Push in Review, and ⌘, for Language Settings. The keys that mean other things in IntelliJ (⌘E, ⌘K, ⌘O, ⌘U, ⌘P, ⌘N, ⌥⌘C, ⌘T, ⌥⌘← ⌥⌘→, ⌘= ⌘- ⌘0) stay as they are.
- Test: `each_shortcut_reaches_its_action` checks ⌘L in Browse and that ⌃G is gone; it failed first. Manual check #117 now uses ⌘L.

## Recent files, ⌘B on a declaration and ⌘↓ in Review (2026-12-03)

- The owner picked three of four easy additions from the comparison with IntelliJ and Zed. The fourth, Go to File for `path:line`, came next (see the next section).
- Go to File (⌘K) with an empty field lists the recent files, as IntelliJ and Zed do. Before, it listed the first 50 paths in A–Z order. `ProjectBrowse::recent` keeps the files shown in a tab, newest first, as paths from the project folder, at most `RECENT_FILES` (50). `touch_recent` runs when a tab opens or becomes active. The list is in memory only. `search::go_to_file_list` leaves out files that are gone and the file of the active tab, so ⌘K and Enter show the file before. With a query, or without such files, the list is as before.
- ⌘B (and ⌘-click) on a declaration lists its references, as in IntelliJ. When Go to Definition finds one target in the same document and the target holds the caret (`caret_on_target`), RAD asks for the references and does not open the target.
- ⌘↓ (`OpenInBrowse`, in Review's key context; Navigate → Open in Browse) does what the Open in Browse button does, as IntelliJ's Jump to Source. A text field keeps its own ⌘↓, because the UI kit binds it in the deeper "Input" context.
- Two doc comments still named ⌃G for Go to Line; they now name ⌘L.
- Tests: `an_empty_field_lists_the_recent_files_that_still_exist`, `a_shown_file_goes_to_the_front_of_the_recent_files`, `a_definition_at_the_caret_means_the_caret_is_on_the_declaration`, and `each_shortcut_reaches_its_action` (⌘↓ in Review); all failed first. Manual check #118.

## Go to File takes file:line (2026-12-03)

- The owner asked for the fourth addition too. Go to File (⌘K) takes a line after the file: `file:12`, `file:12:5`, `file:12:5:` (compiler output) or `file:23-34` (Copy Reference's lines; the first one is shown). A path in the project folder may start with the folder (javac and Gradle print absolute paths). IntelliJ and Zed do the same.
- `file_and_place` splits the field at the first `:` and reads the place with Go to Line's `line_and_column`. The file part ranks the files as before. Enter or a click opens the file through `open_location` with `Reveal::Lsp` in UTF-32 (the column counts characters), so ⌘[ goes back. While only `file:` is typed, the list stays as for `file`. The field's placeholder says "File name, or file:line".
- Test: `the_file_field_takes_a_line_after_the_file`; it failed first. Manual check #119.

## Esc in Find in Project; Find in Project, Definition and References as toggles (2026-12-03)

- The owner asked that Esc in Find in Project close it and bring back the file tree, as its X does. Both now call `close_find_in_project`, which also gives the editor the keys. Esc is `CloseFindInProject` in a new key context, `RadFindInProject`, on the panel. In the field, the UI kit's Escape comes first (it collapses extra cursors and such); with nothing to do it passes Escape on, and GPUI then tries the next binding, `CloseFindInProject`. So Esc works in the field and on the Aa and .* buttons. The query and the results stay for the next ⌘⇧F, as with the X.
- The owner asked that Definition and References in the editor header be toggle buttons. The button of the open list is primary (black in the light theme), as Outline, Tree and Origin are. A click on it closes the list; a click on the other button asks the language server, as before. ⌘B and ⌘U always ask. `ResultsPanel` keeps the `NavKind` that opened it. `ProjectBrowse::close_results` also counts up `nav_generation`, so a reply still on its way does not open the list again. The list's X uses it too; before, a late reply opened the list again after the X.
- The owner then asked that the Find in Project… button be a toggle too. It is primary while the panel shows in place of the file tree, and a click then closes the panel as Esc and the X do (`toggle_find_in_project`). ⌘⇧F still shows the panel and puts the caret in its field. No unit test: the button only picks `close_find_in_project` or `find_in_project`; manual check #120 covers it.
- `ProjectBrowse::new` builds a project's state for `ensure_project` and the tests.
- Tests: `each_shortcut_reaches_its_action` (Esc in Find in Project, in its field after the field's own Escape, and not elsewhere in Browse) and `a_second_click_on_definition_or_references_closes_its_panel`; both failed first. Manual checks #120 and #121.

## Resizable list in the Terminal view (2026-12-03)

- The owner asked that the Terminal view's list of sessions take a drag of its edge, as the side panels of Browse and Review do. It was 230 px wide. It is now a `fixed` panel of `h_resizable` with `FittedLayout` and `fit_sides`, as Review's list: 160 to 600 px, and in a narrow window it gives up width so the terminal keeps `CENTER_MIN`. `UiState::terminal_list_width` keeps the width (default 230, the old width); a new window takes it from the current layout.
- The terminal is a native view above the window, so the half of the resize handle over the terminal does not get the mouse; the half over the list (4 px and the line) does. The drag should go on over the terminal, because AppKit sends a drag to the view that got the mouse-down. Not verified in the app yet (#122).
- Test: `the_terminal_list_width_is_saved`; it failed first. `a_new_window_takes_the_layout_but_shows_browse_and_the_projects_bar` now includes the new width. Manual check #122.

## Command palette on Shift twice (2026-12-03)

- The owner asked that Shift tapped twice open a command palette, with its own commands in Browse, Review and the Terminal view. The owner chose the commands from the menus. The palette lists the commands of each menu that the menu bar enables for the focused view (`App::is_action_available`), under the menu's name, in menu bar order. A submenu's items start with its name, for example "Theme › Dark". Each row shows its key in that view (`Kbd::binding_for_action_in`, with the focus the view had) and the menu's check mark.
- The palette is gpui-component's `Command` in a dialog. Its rows have no `action`: the palette would send the action from the dialog's focus, which is outside the views. On Enter or a click, `on_confirm` closes the dialog, which gives focus back to the view, and then sends the action there.
- An NSEvent local monitor (`watch_double_shift`) watches Shift, not GPUI's events. While a Ghostty terminal has focus, GPUI does not see the keys the terminal takes, so two capitals typed fast would look like two Shift taps. The monitor sees every key, mouse button and modifier change of the app. `ShiftTaps` counts a tap only when Shift goes down and up with no other key, button or modifier. Two taps count when the second release comes at most 500 ms after the first press. The monitor tells a GPUI task, which opens the palette in the active RAD window, unless a dialog is open there.
- `menus` now builds the menus for `set_menus` and for the palette. New menu items, so the palette lists them too: Navigate → Previous Tab and Next Tab, Terminal → Previous Session and Next Session, and View → Toggle Origin (a new action, `ToggleOrigin`, with no key). `windows::active` gives the active RAD window. New direct dependency: `block2` 0.6, already in Cargo.lock through GPUI.
- Tests: `two_quick_shift_taps_open_the_palette`, `slow_shift_taps_do_not_open_it`, `shift_with_a_key_does_not_count`, `shift_with_another_modifier_does_not_count`, `the_modifier_flags_of_macos_tell_what_is_held`, `the_palette_lists_the_menu_commands_the_view_takes`, and `the_terminal_menu_has_the_agents_in_its_agent_submenu` (now with the session items). The tests that expect an opened palette, the flags, the menu list and the session items failed first; the tests that expect no palette passed on the empty first version, as they must. Manual checks #123 and #124.

## A picture of the terminal under menus and dialogs (2026-12-03)

- The owner asked why the Project menu in the title bar hides the terminal, and asked for a picture of the terminal in its place. The terminal is a native view above GPUI's layer, so RAD hides it while a menu, a dialog, a sheet or a note is open; else it would cover them. Before, the terminal's area was then empty.
- `sync_visibility` now takes a picture of the active terminal before it hides it: `Terminal::snapshot` of `gpui-libghostty`, which copies the last frame of the Ghostty layer (an IOSurface) into a `RenderImage`. Its docs name this use: a modal over the terminal. The panel draws the picture over the terminal's area (`img`, `ObjectFit::Fill`, at the terminal's logical size) and frees it with `window.drop_image` when the overlay closes. `pictured` gives the session that a picture stands in for. When Ghostty has no frame, the area stays empty as before, and RAD does not try again until the next overlay. `set_menu_open` now also redraws the panel, because menus open outside its render.
- The picture is still: output that comes while the overlay is open shows when the terminal comes back. `set_hidden_rendering` could keep it live; not done.
- Test: `a_picture_stands_in_for_the_active_terminal_only_under_an_overlay`; it failed first. The snapshot itself needs a terminal on screen: manual check #125.

## No flicker when the picture takes the terminal's place (2026-12-03)

- The owner saw a flicker when the picture took the terminal's place. Cause: `sync_visibility` hid the terminal at once, but the GPUI frame with the picture reached the screen at least one frame later. gpui-fast presents its frames in the Core Animation transaction only while the window holds its own native views (`present_for_native_views`). The Ghostty view is not one of them, so AppKit hid it before GPUI's frame arrived, and for that frame the terminal's area was empty.
- Now the first frame draws the picture under the terminal, which still shows, and the next frame hides the terminal (`Snapshot::drawn`, `hides`, `request_animation_frame`). The part of a menu or dialog over the terminal can show one frame after the rest. Without a picture, the terminal hides at once, as before.
- Test: `the_terminal_hides_only_once_its_picture_is_on_screen`; it failed first, on the frame of the flicker. Manual check #125.

## Review's bottom bar under the diff (2026-12-03)

- The owner asked for Review's bottom bar to end at the side panel, as Browse's does. Review's bar spanned the whole view, under the list of changes and the Tree. Now the middle panel holds it, as Browse's editor column holds Browse's bar. So the list, the Tree and Origin reach the window's bottom. The bar's buttons are unchanged.
- Manual check #126.

## Menus and dialogs over the live terminal (2026-12-03)

- After `c6b798c` the owner still saw a flicker sometimes. They asked whether RAD could put the picture in first and open the menu after it. RAD cannot delay gpui-kit's menus and dialogs. The cause was the design: Ghostty's view was on top of GPUI's view, so RAD had to hide it under every menu, and GPUI's frames reach the screen later than AppKit hides a view. Zed draws its terminal with GPUI itself, so it never has this problem.
- Now the terminal is a gpui-fast `NativeView`. gpui-fast puts the view under GPUI's view and leaves a hole for it, so everything drawn after the terminal (menus, dialogs, notes) covers it. While native views show, gpui-fast presents GPUI's frames together with Core Animation's changes.
- `terminal::ghostty` replaces `bind_gpui!`. It is a copy of gpui-libghostty's adapter that makes the surface in a view of RAD's (`spawn_surface` with that view as the parent) and shows that view with `NativeView`. It gives the surface the view's size once gpui-fast has given the view the element's size (`fills`). It takes mouse input in an element over the view. The native view's background is the terminal's, for the moment the view lags behind its element.
- Removed: the picture (`Snapshot`), `set_menu_open`, `hide_under_menu`, `hide_terminal`, RAD's `open_dialog` (callers use `window.open_dialog`) and the `terminal` argument of `confirm`.
- `terminal::scale` now looks for Ghostty's views under the window's content view, where gpui-fast's containers are.
- Tests: `a_terminal_view_inside_other_views_takes_the_new_scale` (it failed first, without the search under other views) and `the_surface_takes_the_holders_size_only_once_the_holder_has_the_elements`. The two tests of the picture are gone. The owner checked it in `dist/RAD.app`: manual check #127.

## Terminate asks in RAD's dialog again (2026-12-03)

- Terminate (and ⌘W on a running session) asks in RAD's own dialog again, as before `388a558`. The macOS alert was there only because the terminal hid under RAD's dialogs; since `7c6a085` they draw over it.
- The right-click menu of a session in the Sessions list is RAD's menu again. It was a macOS menu since `81c7326`, for the same reason.
- No new tests: RAD has no tests that open a window. The owner checked it in `dist/RAD.app`: manual check #128.

## Origin's branches newest first (2026-12-03)

- Review's Origin panel lists origin's branches newest first, by the date of each branch's last commit (`git for-each-ref --sort=-committerdate`). That is the date whose age each row shows. Branches with the same date stay in name order.
- Test: `origin_branches_are_newest_first` (it failed first, in name order). The test of the fetched branches no longer depends on their order. The owner checked it in `dist/RAD.app`: manual check #129.

## No branch name in Review's sidebar (2026-12-03)

- Review's left sidebar no longer shows the checked-out branch after the folder name. The branch chip in Review's top row still shows it.
- No new tests: RAD has no tests that open a window. The owner checked it in `dist/RAD.app`: manual check #130.

## Cleanup after a review of the unpushed commits (2026-12-03)

- Scale fix: each terminal gives the layer of its own view the window's scale when it paints (`scale::sync_layer_scale(holder, scale)` in `update_frame`). RAD no longer searches the window's views, which now go through gpui-fast's containers.
- `terminal::ghostty` uses `TERMINAL_CONTEXT`, `request_animation_frame`, and the new names `ScrollEvent` and `on_scroll`, so it needs no `#![allow(deprecated)]`. The `.relative()` left from the terminal's picture is gone.
- The palette keeps the commands it shows for `on_confirm` instead of a second list of actions, and finds its window with `cx.active_window()` (`windows::active` is gone).
- Comments and `docs/compatibility.md` no longer say that dialogs hide the terminal. The palette's comment gives the real reason it watches NSEvents.
- Not changed: a GPUI `"shift shift"` binding (it would count Shift-clicks, allow a second between taps and replay a lone Shift to the terminal as a key press); `objc2-core-foundation`'s `CGRect` for `Rect` (one more dependency); a palette without its open animation; `cx.get_menus()`; fewer `sync_visibility` calls (the reviews disagreed, and a new terminal starts visible); Rename in a dialog again (the owner checked the inline field in #128); Review's macOS right-click menus (not in these commits).
- Tests: 342 pass; the test of the search through nested views is gone. The owner checked it in `dist/RAD.app`: manual check #131.

## Markdown Preview, Definition only with a language server, Copy Path (2026-12-04)

- Browse: a Markdown file (`document::has_preview`: Markdown, and its text is loaded) has a Preview button in Browse's top row, before Outline (the owner's choice, after a first try above the editor). Preview shows the file formatted in place of the editor, with unsaved changes. It uses `TextView::markdown` of gpui-component, which `gpui-kit` already brings (GitHub Flavored Markdown, parsed by the `markdown` crate).
- The tab's `source` flag now means "the tab shows the text". A tab starts with the text; an SVG file starts with its picture. Preview again, ⌘E, a jump into the text, ⌘F and an outline item set it. So ⌘F now also shows an SVG's text.
- The Definition and References buttons, and Go to Definition and Find References in the editor's right-click menu, show only for a file with a language server (`Backend::for_uri`: Java and Kotlin), as ⌘-click already did.
- The Outline button and the outline show only for a file whose language has an outline (`outline::supports`). For other files and with no file open, ⌘O and View → Toggle Outline are off, and the outline keeps the project's choice for the next file. The outline's notes "Outline is available for …" and "No file open" are gone.
- Copy Reference is now Copy Path in the bar under the editor, in Edit and in the right-click menu. The action keeps its name, `CopyReference`. The site still says Copy Reference: change it with the next site update.
- Pictures (the owner found them missing): `TextView` read a picture's path as a web address. For a file on disk, the preview now gets each picture from `image_source`: a path from the Markdown file's folder (without `?query` or `#fragment`), an absolute path or a `file://` URL (`document::local_picture`). A `data:` URL is decoded by RAD (`data_url_picture`, with the `data-url` crate that gpui-base already uses), because `image_source` replaces the preview's own decoding. A web picture (`https://…`) does not show: RAD's app has no HTTP client (GPUI's `NullHttpClient`).
- No key or menu item for Preview.
- Tests: `a_markdown_text_has_a_preview`, `a_markdown_picture_is_a_file_from_its_folder_unless_it_is_a_url`, `a_data_url_picture_is_decoded` (each failed first: the function was missing). Tests: 345 pass. Manual check #132.

## Shift+Enter in the terminal (2026-12-04)

- Shift+Enter now goes to the terminal program as Shift+Enter, as in Ghostty (the owner asked for it): in Claude Code it starts a new line. Before, the program got Enter.
- Cause: GPUI gives Enter the text "\n", and RAD gave that text to Ghostty with the key. A key with text has its Shift used up by the text, so Ghostty sent Enter. Ghostty's own macOS app never sends a control character as text. Ghostty then encodes the key with its modifiers: for example `ESC [13;2u` when the program turned on the Kitty keyboard protocol.
- Fix: `key_text` in `src/terminal/ghostty.rs` drops a key's text when it starts with a control character. Of GPUI's keys, only Enter ("\n") and Tab ("\t") have such a text. Ghostty encodes both from the key code, so Enter still sends `\r` and Tab `\t`.
- Tests: `enter_and_tab_reach_ghostty_as_keys_not_as_text` (it failed first: the function was missing). Tests: 346 pass. Manual check #133.

## TypeScript and Rust servers, Language Settings per language, more colors (2026-12-04)

- The owner asked to group the language server settings per language, and to add the standard servers for TypeScript and Rust. Design: `docs/superpowers/specs/2026-12-04-language-servers-design.md`; plan: `docs/superpowers/plans/2026-12-04-language-servers.md`.
- TypeScript: TypeScript 7's own server (the owner's choice), `tsc --lsp --stdio`. Microsoft's pages do not give the command; TypeScript 7.0.2 answered `initialize` with it. It takes `.ts .tsx .mts .cts .js .jsx .mjs .cjs` files, each with its `languageId` (`language_id`). The other choice was the community `typescript-language-server`.
- Rust: rust-analyzer. It builds into the server's state directory in RAD's cache (`cargo.targetDir`), and it does not run `cargo check` on save. RAD answers its `workspace/configuration` request with the same settings, because an empty answer would reset them.
- Roots: TypeScript uses the outermost folder in the project with `package.json`, `tsconfig.json` or `jsconfig.json` (else the project folder), so a monorepo gets one server. Rust uses the nearest `Cargo.toml` with a `[workspace]` table, as Cargo does, else the nearest `Cargo.toml`. Set Build Root… stays for Java and Kotlin.
- Each server hears only about changes of its own files (`Backend::watches`).
- When a server stops at once, the bar under the editor says how to install it: TypeScript 7 (`npm install -g typescript`) or the rust-analyzer component (`rustup component add rust-analyzer`). On the test Mac, rustup had the proxy but not the component; it is now installed for RAD's toolchain (1.98.1), not for stable.
- config.json: `language_servers` has `typescript` and `rust` entries. A file without an entry now gets the default server; before, a file without the `kotlin` entry got an empty command. `java_home` is written only when it has a value.
- Language Settings shows the servers per language. Each row has its label left of the field, as in the sketch the owner approved.
- Colors: gpui-kit features for TypeScript, TSX, JavaScript, JSDoc, Python, Go, Swift, C, C++, HTML, CSS, SQL, Make, Diff and Astro (the owner's choice), and their file names in `language_for_name`. `.h` files are C.
- Final review fixes: an error in a Rust or TypeScript file is an error in the code, not a failed project import (`import_error`). Makefiles get colors by their file name: `language_for_name` uses the file name, and a name without a dot has no extension. A file that Definition opens outside the project stays with the server that found it (`stays_with_server`, `target_owner`), and a TypeScript file outside the project no longer starts a second server for the project folder (`node_root`). Rust uses the nearest workspace, as Cargo does, so a `fuzz/` crate with its own workspace gets its own server. Java and Kotlin servers get their own `languageId` again, also for a class file.
- Tests: `more_languages_have_colors`, `a_language_without_an_entry_gets_its_default_server`, `typescript_javascript_and_rust_files_have_a_server`, `each_file_kind_opens_with_its_language_id`, `each_server_hears_about_its_own_files`, `a_changed_typescript_or_rust_command_restarts_only_that_server`, `typescript_starts_as_a_language_server_over_stdio`, `rust_analyzer_builds_into_rads_cache_and_does_not_check_on_save`, `an_early_exit_says_how_to_install_the_server`, `typescript_uses_the_outermost_package_folder_or_the_project` and `rust_uses_the_cargo_workspace_or_the_nearest_crate`, and after the review `errors_in_typescript_and_rust_files_are_not_import_errors`, `makefiles_have_colors_by_file_name`, `library_files_stay_with_the_server_that_found_them`, `a_typescript_file_outside_the_project_gets_no_root`, `a_crate_with_its_own_workspace_inside_another_workspace_is_its_own_root` and `a_class_from_the_kotlin_server_keeps_the_kotlin_language_id` (each failed first). The ignored live tests `live_typescript_definition` (TypeScript 7.0.2) and `live_rust_analyzer_definition` (rust-analyzer 1.98.1) pass. Tests: 363 pass. Manual check #134.

## Preview and find shortcuts (2026-12-04)

- The owner ran checks #132, #133 and #134: all passed. They asked for a key for Preview, such as ⌘V. ⌘V is Paste, so Preview got ⇧⌘V, the key of VS Code's Markdown preview. View → Toggle Preview has it too, and the command palette lists it.
- ⇧⌘V also switches an SVG file between its picture and its source. For other files View → Toggle Preview is off (`has_other_view`), as Toggle Outline is.
- The owner saw the pictures of a Markdown preview drawn small, in the line. gpui-component's Markdown view draws a picture at its own size once it has loaded; until then it holds a square of ¾ of the line height. Not fixed; the cause is not confirmed.
- Find in File had only Enter and ⇧Enter in its field. ⌘G and ⇧⌘G (Edit → Find Next and Find Previous) now do the same, also while the text has the focus. A closed find bar opens with the selected text or the last search (`find_again`).
- Tests: `toggle_preview_switches_a_markdown_or_svg_text_only`, and ⇧⌘V, ⌘G and ⇧⌘G in `each_shortcut_reaches_its_action` (the editor checks failed first). Manual checks #135 and #136.
- The owner ran checks #135 and #136: both passed.

## Clickable paths in the terminal (2026-12-04)

- The owner asked for clickable local paths in the terminal, without a change to the gpui-libghostty fork.
- Ghostty 1.4 already finds paths as links (`src/config/url.zig`): `/…`, `./…`, `../…`, `~/…`, and paths with a dot, such as `src/main.rs:12`. On a ⌘-click it opens the link while it handles the mouse release, and the fork's shim opens it with `-[NSWorkspace openURL:]`. Before, an absolute path opened in its macOS app, and a relative path or a path with `:line` did nothing.
- Now `terminal::ghostty` replaces `openURL:` once. While RAD hands a mouse release to Ghostty, the new method keeps a file link (its `relativePath`, so a relative path stays relative), and the terminal sends it to the panel (`TerminalEvent::OpenFile`). Other links, and calls at other times, go to AppKit's method.
- The panel reads the path with Go to File's `file_and_place` and counts it from the session's project folder (`clicked_path`). A file of the project opens in Browse at the line. Another file, or a folder, opens in its macOS app. A missing one gets a note.
- Tests: `a_file_link_that_ghostty_opens_during_a_click_comes_back_to_rad` and `a_clicked_path_counts_from_the_session_folder_and_keeps_its_line` (each failed first). Manual check #137.

## New branch in Review (2026-12-04)

- The owner asked for a way to create a branch in Review. RAD 10 was already released, so this goes into the next release.
- Review's bottom row has New Branch… after Update. It asks for a name, then creates the branch at the checked-out commit and switches to it (`push::new_branch`, `git switch --no-track -c`). Uncommitted changes stay in the files. Enter in the name field creates it; an empty name keeps the dialog open.
- Git checks the name (`git check-ref-format --branch`), so spaces, a leading `-`, `..` and `HEAD` are refused. A name that a local branch has and a rebase in progress are refused too.
- `--no-track`: with Git's `branch.autoSetupMerge=inherit`, a new branch takes the upstream of the checked-out branch, and Push then sends it to that branch, for example `origin/main`. Now a new branch has no upstream, so Push sends it to `origin` under its own name.
- The bottom row's buttons say "…" while an action of their kind runs (`RemoteAction::button_label`), so New Branch says Creating… whatever the name.
- Tests: `a_new_branch_starts_at_the_checked_out_commit_and_keeps_the_changes`, `a_new_branch_needs_a_free_valid_name`, `a_new_branch_has_no_upstream_so_push_publishes_it_under_its_own_name`, the rebase case in `a_rebase_already_in_progress_is_left_alone`, and `a_bottom_bar_button_says_when_its_kind_of_action_runs` (each failed first). Manual check #138.

## Website link in About (2026-12-04)

- About RAD has a link to the website under the version (gpui-component's `Link`, which opens it in the default browser). No unit test: the link is fixed text. Manual check #139.

## Project icon in the title bar (2026-12-04)

- The owner asked for the project icon instead of the word in the title bar's project chooser. It shows the folder icon of the Projects bar and the project's name; before, it said "Project: <name>".
- ⇧⌘P (View → Select Project…) opens the chooser's menu from anywhere, also while the terminal has focus. The UI kit's dropdown menu cannot be opened from code, so the chooser is now a `Popover` whose open state RAD holds (`project_menu`); a click and ⇧⌘P open the same menu (`open_project_menu`), and the menu gets the keyboard focus.
- Tests: ⇧⌘P in `each_shortcut_reaches_its_action` (failed first). Opening the menu is UI only. Manual check #140.

## Tab and session keys (2026-12-04)

- The owner asked to keep only ⇧⌘[ ⇧⌘] for the tab and the session before and after. ⌘⌥← ⌘⌥→ are no longer RAD's keys in Browse and the Terminal view; the editor and the terminal program get them.
- Tests: `each_shortcut_reaches_its_action` checks that RAD does not bind ⌘⌥← ⌘⌥→ (failed first).

## Origin's branches in the Tree (2026-12-04)

- The owner asked for origin's branch names in the Tree, as outline pills, but only on commits that the Tree already shows: a new pull request branch must not add commits.
- `load_history` and `commit_details` now also decorate with `refs/remotes/origin/` (not `origin/HEAD`). The graph still starts from HEAD and the local branches, so origin's names only label commits of that history.
- `RefKind::Remote`: a name that starts with `origin/`. The badges come in the order HEAD, local branches, origin's branches, tags (each kind in Git's order), so a tag no longer hides an origin name behind "…" on a tip with three names.
- Outline pill: a border in `branch_badge` and the theme's text color, no fill. Every badge now has a border (in its own fill color), so all badges are as high.
- Tests: `ref_names_become_badges`, `the_history_of_the_branch_fixture_shows_the_split` (origin names on history commits only; no pull request branch, other remote or `origin/HEAD`) and `commit_details_show_who_when_the_refs_and_the_whole_message` (each failed first). Manual check #141.

## Checkout in the Tree (2026-12-04)

- The owner asked for Checkout in the Tree's right-click menu and a Checkout button in the commit details (the block above a shown commit's files).
- `history::checkout_targets` lists what a commit offers: its local branches, origin's branches by name (once with the local branch of the same name), then its tags. Not the checked-out branch, and no tag when HEAD is detached at that commit.
- A branch uses the Origin panel's Checkout (`push::checkout`: switch to the local branch, or create one that tracks origin's). A tag uses the new `push::checkout_tag`: `git switch --detach refs/tags/<tag>`, with the same refusals (uncommitted changes, a rebase in progress).
- `RemoteAction::Checkout` and the menu action `CheckoutRef` now carry a `CheckoutTarget` (a branch or a tag), so the Origin panel, the Tree menu and the details buttons share one path. The menu items and the buttons are off while a Pull, Push or Checkout runs; the running button says "Checking out…".
- Tests: `checkout_offers_each_branch_and_tag_once_but_not_what_is_checked_out`, `checking_out_a_tag_detaches_head_at_its_commit` and `checkout_refuses_uncommitted_changes` (now also for a tag), each failed first. Manual check #142.

## Selectable commit message (2026-12-04)

- The owner asked for the commit message in the commit details to stay read-only but be selectable with the mouse.
- The message is now the UI kit's `SelectableText` (from `gpui_kit::base`) instead of a `Label`, with the same size and the theme's text color. Its id has the commit id, so another commit starts without a selection.
- ⌘C needs no code in RAD: the kit's root copies the window's text selection, and a focused input with nothing selected passes ⌘C on to it.
- No unit test: it is a change of the element only. Manual check #143.

## Commit details: a folded long message, a stronger line to the files (2026-12-04)

- The owner asked for a bolder separation between the commit details and the files, and for expand and collapse of huge messages.
- The block now has a tint (4% of the text color over the panel color, so it works in every theme) and a 2px line under it in the border color.
- `message_view`: a message of more than `MESSAGE_LINES + 1` (7) lines shows its first 6 lines and a "Show N more lines" button; expanded, it shows all of it and "Show less". A message of 7 lines shows whole: the button would take the line it saves. `ShownCommit.message_expanded` keeps the choice for the shown commit, so each commit starts folded.
- The button is outside the block's scrolling part, so it stays in view under a long message. The message's selection starts again after Show more or Show less (its element id has the state).
- Tests: `a_long_commit_message_collapses_to_its_first_lines` (failed first). Manual check #144.

## Commit details: the hash above the refs, a line per ref, a close button (2026-12-04)

- The owner asked for Commit Hash above Refs, each ref on its own line with a Checkout next to it where that makes sense, and × in the top right corner that closes the whole block. (Double arrows that fold the block to one line came first; the owner chose × instead.)
- `history::checkout_badges` pairs each badge with its Checkout target, or none: HEAD, the checked-out branch, a branch of origin whose local branch of the same name comes before it on the commit, and tags while HEAD is detached at the commit. `checkout_targets` (the Tree menu) is now the targets of `checkout_badges`. The buttons next to the refs say Checkout.
- `ShownCommit.details_closed`: × (fixed in the block's top right corner, outside the scrolling part) closes the block; a click on the same commit in the Tree opens it again, and another commit opens with its block. The content has right padding, so no text runs under ×.
- Tests: `each_ref_has_a_checkout_only_where_it_makes_sense` (failed first). Manual check #145; #142 now expects the Checkout next to each ref.

## A gap at the top of the Tree (2026-12-04)

- The owner asked for a small gap at the top of Review's Tree. The Tree's list has a top padding of 6 px (`pt_1p5`); GPUI's list counts it in its content, so the gap scrolls away with the commits. Manual check #146.

## Branch picker in the Tree (2026-12-04)

- The owner asked for the Tree to show any branch, local or origin's, without a checkout, from a line above the Tree, and for the Origin panel to go. Spec: `docs/superpowers/specs/2026-12-04-tree-branch-picker-design.md`; plan: `docs/superpowers/plans/2026-12-04-tree-branch-picker.md`.
- `history::TreePick` is what the Tree shows: `HeadAndLocal` (today's graph, the default) or `Branch` with a full ref name (`TreePick::local`, `TreePick::origin`), so a tag with the same name does not get in the way. `load_history` takes it; a picked branch that no longer resolves gives the note "The branch is gone.".
- `push::BranchTip` (was `OriginBranch`), `local_branches` and `branch_lists` (`BranchLists`: local and origin's, each newest first, from one `for-each-ref` helper). Without a remote named origin, `fetch_origin` does nothing and `origin_branches` is empty.
- Review's view: `BranchesState` replaces `OriginState` and lives while the Tree is open. Opening the Tree, selecting another project while it is open, and Refresh fetch, as the Origin panel did. `picks` keeps one pick per worktree until RAD quits; a pick that the new lists no longer have goes. The picker is the kit's searchable `Select` (first use in RAD) on a line above the graph, with "Fetching…" or the failed fetch's reason on its right. Its rows are set in `render` (`set_items` needs the window), only when the lists or the checked-out branch change, and the selection only when it differs from the pick. Nothing changes while the popup is open (the picker then gives its list's focus, not its own): `set_items` keeps the typed letters but shows every row, so the rows wait until it closes.
- Removed: the Origin panel, its button, View → Toggle Origin (`ToggleOrigin`) and `UiState.review_origin`. A saved state with `review_origin` still loads.
- The owner asked for the first row to be as tall as the others and in the HEAD pill's colors. `PickRow.pill` (a `RefKind`) replaces `checked_out`: a HEAD pill before the first row's other words (only HEAD is in the pill, as the owner asked next), the checked-out branch's name in a branch's colors. When HEAD is on a branch, the first row has the age and the subject of its tip, so it has two lines too. Tests: `the_picker_lists_head_and_the_local_branches_then_origins` (the pills, the first row's subject), `with_head_detached_the_first_row_has_no_age_or_subject`.
- The owner asked for rows across the popup's full width and a background for the group names. `PickRows` wraps the kit's `SearchableVec` as the Select's delegate and draws each row itself (`render_item`), because the kit's own drawing keeps a row as wide as its text; it also draws the check on the pick, and each group's name on a tint of the text color (`render_section_header`). Test: `the_picker_rows_find_a_pick_in_its_group`.
- From the final review: every picker row is two lines tall (`rems(2.5)`), because the kit's list gives all rows the height of the row it measures, and the first row has one line. `History.pick`: a commit outside a picked branch keeps the ref names its details read (`refs_of` gives `None`). The site's Review card names the picker instead of the Origin panel.
- Tests: `a_picked_branch_shows_alone`, `a_picked_branch_that_is_gone_says_so`, `local_branches_are_newest_first_with_subject_and_age`, `branch_lists_hold_the_local_and_origins_branches`, `without_origin_nothing_is_fetched_or_listed`, `the_picker_lists_head_and_the_local_branches_then_origins`, `without_origins_branches_there_is_no_origin_group`, `a_pick_stays_only_while_its_branch_is_listed`, `a_saved_origin_panel_still_loads`, and a picked branch in `the_shown_ref_names_come_from_the_tree_as_it_is_now` (each failed first). Manual checks #147–#151; #124, #129 and #141 changed.
- The owner did not like the popup. The Tree's line now has a Branches button (on with the list showing) and the name of what the Tree shows (`pick_title`). Branches shows the branch list in place of the graph: the kit's searchable `List` with `BranchRows`, a `ListDelegate` that keeps what was typed, so new rows from a fetch come in matching it (this replaces the wait while the popup was open). Enter or a click picks and goes back to the graph; Esc (`ListEvent::Cancel`) or Branches again goes back without a change; closing the Tree turns Branches off. While the lists are read, or when that failed, the list's place shows a note. Tests: `the_branch_rows_find_a_pick_in_its_group`, `a_pick_is_named_as_the_line_shows_it`.
- Branches moved from the Tree's line to Review's top row, just before Tree, so both are toggles of the right panel. Each opens the panel on its own view (Tree the graph, Branches the list), switches to it while the other view shows, and closes the panel when its own view shows (`panel_after`, used by `toggle_panel`; ⌘T and View → Toggle Tree act as Tree). Tree's icon is now the kit's `GitGraph` (added to `ExtraIcons`, which did not have it, so at first Tree showed no icon), Branches has `GitBranch`. Test: `every_kit_icon_that_rad_names_loads`, which fails for any `IconName::…` in `src` that the app's assets do not load. The line keeps the name of what the Tree shows and the fetch status. Branches has no menu item or key. Test: `the_tree_and_branches_buttons_switch_or_close_the_panel`.

## Commit details: ref names in a row (2026-12-04)

- The owner asked for the commit details' ref names as badges one after another, without the Checkout buttons. The details show `history::ref_badges` in one row that wraps; Checkout stays in the Tree's right-click menu. Manual checks #142, #144 and #151 changed.

## Projects in a group indented to the group's name (2026-12-04)

- In the Projects bar's full list, a project in a group starts where the group's name starts (40 px), past the group row's chevron and icon, not under the icon (24 px). `render_list_row` indents 32 px per level instead of 16. Manual check #152.

## GitHub links, ahead and behind counts, Reveal in Finder (2026-12-05)

- The owner picked three small additions. `status::BranchInfo` now has `upstream` and `ahead_behind`, from the `# branch.upstream` and `# branch.ab` lines that `git status --branch` already prints, so the counts need no new Git call. `RemoteAction::button_label` gives "Pull ↓N" and "Push ↑N" when N > 0.
- `push::origin_web_url` reads `remote.origin.url` and `github_web_url` turns any of Git's URL forms (scp, `ssh://`, `https://` with a user or token, `git://`) into `https://github.com/<owner>/<repo>`; other hosts and local paths give `None`. Each status refresh reads it into `WorktreeReview.github`. `pull_request_url` (the branch percent-encoded with `document::percent_encode`, factored out of `file_uri`) and `commit_url` build the pages. The Pull Request button shows when `pull_request_branch` finds an upstream `origin/<name>` that is not the base; the Tree's commit menu has Open on GitHub (`OpenOnGitHub`).
- `app::RevealInFinder` and `app::CopyPath` are app-wide actions, so the kit's menus (Browse's file tree and the Projects bar, through `app::path_items`) and Review's macOS menu (its list) share them. Reveal in Finder is off for a path that is gone.
- Tests: `parses_upstream_and_ahead_behind`, `status_counts_the_commits_ahead_of_and_behind_the_upstream`, `github_web_url_reads_every_remote_url_form`, `origin_web_url_comes_from_origins_url`, `pull_request_and_commit_urls`, `pull_and_push_count_the_commits_they_would_move`, `a_pull_request_comes_from_a_branch_on_origin_that_is_not_the_base`. The menus and buttons are UI only: manual checks #153–#156.

## Line counts, Copy Message, Open with Default App, New Shell (2026-12-05)

- The owner asked for four more. `Change.lines` holds the lines added and deleted. `git::count_lines` runs `git diff --numstat -z` (with `--cached` for the staged files) only for a category that has files, and a failed run leaves the counts out. Branch commits and a commit's files add `--numstat` to their `git diff --raw`, and `branch::parse_raw` reads the numstat records after the raw ones (`git::numstat_record`; a rename's new path comes in the second field after the record). Review's row shows "+N" and "−N" at its right when they are not 0.
- The Tree's commit menu has Copy Message (`CopyCommitMessage`): `history::commit_details` reads the message in the background, then RAD copies it.
- `app::OpenWithDefaultApp` (GPUI's `open_with_system`, which runs `open`) is in the menu of a file in Browse's tree. New Shell in a project's menu (`RadWindow::new_shell_in`) opens and selects the project, then starts a shell; not for a project of another window.
- Tests: `numstat_reads_counts_and_renames_and_skips_binary_files`, `count_lines_fills_in_the_staged_and_unstaged_changes`, `numstat_records_after_the_raw_ones_give_line_counts`, and counts in `branch_commits_use_the_merge_base_not_the_base_tip` and the commit files test. The menus and the row are UI only: manual checks #157–#160.

## Fixes from the GUI run (2026-12-05)

- The GUI run of #153–#160 (batch S5) found three problems; batches S6 and S7 checked the fixes (#161–#163).
- Review's bottom row was cut at the Tree's edge when the diff column was narrow. `layout::fit_labels` takes labels away, in a fixed order, until the buttons fit the column's width; `layout::small_button_width` measures a label with the window's text system and the kit's small-button sizes. `RemoteAction::short_label` keeps the count (or "…" while the action runs) of a button without its label.
- ⌘T in Review started a shell right after RAD started: the window's setup focused the view, then the window itself. It no longer focuses the window. A click on an open project's row gave the focus to the window too; now the row refocuses the view, as the project chooser does.
- In a narrow list, a row's line counts were cut at the list's edge. The counts are now in a wrapping box after an empty first child: when they do not fit, they wrap out of sight, so they show whole or not at all.
- Tests: `a_narrow_bar_drops_labels_in_order_until_its_buttons_fit`, `without_its_label_a_button_keeps_its_count_or_running_mark`. The focus and the wrapping box have no unit test; the GUI batches checked them.

## Review menu (2026-12-05)

- The menu bar is the same in every view; GPUI greys out an item whose action the focused view does not handle. Terminal had its own menu, and Browse's commands are in Edit, View, Navigate and Language, but Review's buttons had no menu items. The owner chose a Review menu (`app::review_menu`), before Terminal.
- It has Uncommitted and Branch Commits (`ShowUncommitted`, `ShowBranchCommits`), Toggle Tree and Toggle Split Diff (moved from View), Open in Browse (also in Navigate), Commit (`CommitChecked`), Pull, Update, Push, Force Push… (`PullBranch`, `UpdateBranch`, `PushBranch`, `ForcePushBranch`), New Branch… (`NewBranch`) and Create Pull Request on GitHub (`CreatePullRequest`).
- `ReviewView` handles the Git and Commit actions only while their buttons are on, as Browse does for Copy Path: `can_commit_now` (also used by ⌘Enter in the message box), `remote_ready` and `pull_request_url` decide both the buttons and the menu items.
- Open in Browse (and ⌘↓) is handled only while a file is selected, as its button over the diff shows only then.
- Test: `the_review_menu_has_the_modes_the_panels_and_the_git_commands`. Manual check #164 passed in GUI batches S8 and S9: they read each item's state through accessibility with the menu open, in Browse, in Review with and without a checked file and a message, and while a Pull ran.
- Side note of S8 and S9, not from this change: the first diff after the start draws its rows about 160 pt wide; the next redraw (a view switch or a toggle) fills the panel. Not fixed; the cause is not confirmed.

## Right-click menu order, two button icons (2026-12-05)

- The owner set the order of the right-click menus. Browse's file tree: Copy Path, a separator, Reveal in Finder, then Open with Default App (files only). Review's list: Copy Path, a separator, Open in Browse; Reveal in Finder is no longer there. A project in the Projects bar: Copy Path, a separator, Reveal in Finder, a separator, then the project's items (Close or Open, New Shell, Move to Group, Remove…). `app::path_items` gives Copy Path, the separator and Reveal in Finder to Browse's tree and the Projects bar.
- Open in Browse in Review's list sends `OpenRowInBrowse` with the row's worktree and `Change`. Review selects the row, unless it is selected already, and runs `open_in_browse`, so a picked line counts only for the selected row. The right-click focuses Review first, as in the Tree's commit menu, because the native menu sends its action to the focused element. The item is off when `browse_target` finds no file on the row's new side (a deleted file or a submodule).
- Over the diff, Open in Browse has the `FileCode` icon, and the split toggle has `Columns2` ("Split") or `Rows2` ("Unified"). Both were already in `ExtraIcons`.
- UI only. Manual checks #165 and #166 (the Projects bar) passed in GUI batches S10 and S11.

## The Definition button only where it leads to a definition (2026-12-05)

- The owner asked to hide the Definition button when it has nothing to show: on a declaration it opened the references. Browse's render calls `probe_definition`: 300 ms after the caret of the active tab rests, it asks `LanguageManager::probe_definition`, only while the file's server is ready and the text has no unsaved changes. `leads_to_definition` reads the answer: no target, or only the declaration that holds the caret, hides the button. Until a new answer comes, the button keeps the last answer for the same file; another file starts without it. While the Definitions panel is open, the button stays, so it can close the panel.
- The probe is keyed by the file, the caret and the text (`Arc::ptr_eq`), so a frame without a change asks nothing. A new question drops the waiting one.
- `navigation` got an `explain` flag: the probe skips the Kotlin note of an empty Java answer, which walks the build folder.
- ⌘B, ⌘-click and Go to Definition in the editor's menu still list the references on a declaration.
- Test: `definition_leads_somewhere_only_from_a_name_that_is_not_its_declaration`. Manual check #167 passed in GUI batch S13.

## Bottom bars under the side panels (2026-12-06)

- The owner asked that Browse's outline and Review's Tree end above the bottom bar, so the Tree does not narrow Review's bottom row. The bar now runs under the right panel too.
- Each view has two resizable groups: the left panel and the rest (`panels`), and in the rest the middle and the right panel (`outline_panels`, `tree_panels`), above the bottom bar. A drag in either group saves the widths both side panels then have, as one group did before.
- Review fits its bottom row's labels to the width of the diff and the Tree together.
- UI only. Manual check #168 passed in GUI batch S14.

## One-pixel lines between the panels (2026-12-06)

- The owner asked to fix the double line under Review's diff and to make the lines the same. Every line between two panels is now 1 px.
- The kit's resize handle draws the line between two panels. So the left panels (Browse's file tree and Find in Project, Review's list) no longer draw a right border, and Review's diff no longer draws a border of its own (`border_0`): its header, the bottom bar and the dividers draw its edges. This removed the 2 px lines at the left panels' edge, under the diff, under the diff's header and between the diff and the Tree, and the diff's line on the window's right edge.
- The Terminal view's session list no longer draws a right border either. Batch S17 showed that the native terminal does not cover the divider's line, so the list's border made that line 2 px. Manual check #172 passed in GUI batch S18: the line is 1 px, with and without a session.
- UI only. Manual check #169 passed in GUI batch S15.

## The narrow first diff (2026-12-06)

- The first diff after the start was drawn narrow until some input redrew the window (since #164), and a diff that got wider (the Tree closed, a narrower list or a wider window) kept its rows' old width.
- Cause: the kit's Diff learns its width in prepaint (`record_paint`) and calls `cx.notify()` there. gpui-fast's `invalidate_view` ignores a notify during a draw phase: it marks the view dirty but asks for no frame. So the rows kept the width of the frame before: the text's width for the first diff, whose width was not known yet.
- Fix: Review wraps the Diff in a `div` with `on_prepaint`. When the diff's size differs from the last frame (`diff_size`), it notifies the `DiffState` once the frame is drawn (`window.defer`), as the kit's resizable panels do.
- No unit test: RAD cannot render GPUI views in tests. Manual check #170 passed in GUI batch S16; the same measurement gives x 640 instead of 1279 on the old build's first diff.

## Commands in the bottom bars (2026-12-06)

- The owner set the rule: the top row turns views and panels on and off, and the bottom bar has the commands. Two places broke it.
- Review's Refresh moved from the top row to the left of the bottom row, before Pull. In a narrow row it gives up its label first. It still reloads the changes and the Tree and fetches from `origin`, as ⌘R does.
- The Terminal view has a bottom bar with the session's commands: Start Again (an ended session), Rename, and at the right Terminate (RAD asks first) or Close. Before, they were in the session's header, which now shows only the session's name, folder, command and state.
- UI only. Manual check #171 passed in GUI batch S17. The batch ran its own copy of the app, because the owner's `dist/RAD.app` was open.

## No "New in" line in the Terminal view (2026-12-06)

- The owner asked to remove the "New in <project>" line above the start buttons in the Terminal view's list. The buttons now start at the top of the list; they still start in the selected project.
- UI only. Manual check #173 passed in GUI check S19, which gave RAD no input: it started RAD in the Terminal view and took one shot.

## The clock button and Generate above the message box (2026-12-06)

- The owner asked to put the clock button (the last commit's message) and Generate above Review's commit message box. Stage and Commit stay under it, at the right, now on one line; in the narrowest list (160 px) Commit goes to a second line.
- UI only. Manual check #174 passed in GUI check S20, which gave RAD no input: it started RAD in Review with the list at 260 px and at 160 px and took one shot each.

## Shorter headers in the Terminal view and the outline (2026-12-06)

- The owner asked to remove the shell's full path (such as `/opt/homebrew/bin/fish`) from the Terminal session's header, and the word "structure" from the outline's header.
- The session header now shows the icon, the project and session name, the folder, and Running or Exited. A command session no longer shows its command there either: its name is in the title. The session's `command_label` is gone.
- The outline's header shows only OUTLINE.
- UI only. Manual checks #175 and #176 passed in GUI check S22 (RAD started in Browse with `app.yaml` open; then one shell and one command session, both closed with Terminate and Close).

## Details… popup and the rename dialog (2026-12-06)

- The owner asked that a failed language server show only Details… in Browse's bar, with Settings… and Restart moved into its popup next to Copy, and with icons. The bar now shows the server's state and Details… (an alert icon). The popup has the whole error, then Copy, Settings… (a gear) and Restart (a circular arrow). Settings… and Restart close the popup first, as a menu item does.
- The owner asked that Rename in the Terminal view use the common rename dialog instead of a field in the session's header. `name_dialog` in `src/app/mod.rs` is now shared by New Group…, Rename Group… and Rename Session: one field with the current name selected; a blank name cannot be confirmed. The panel's `renaming` field and `finish_rename` are gone.
- UI only. Manual checks #177 and #178 passed in GUI checks S23 and S24, which ran a copy of the app in a sandbox. The TypeScript command of the sandbox did not exist (S23) or exited after 4 s (S24), so Restart showed "starting…". Names were typed only into the dialog of an ended session.

## The message box off with Stage and Commit; Start Again at the right (2026-12-06)

- The owner asked that Review's message box and the clock button (the last commit's message) be off when Stage and Commit are. They are now off while no file is checked or while Stage or Commit runs. A blank message keeps the box on, because Commit waits for its text.
- The owner asked to put Start Again at the right of the Terminal view's bar, before Close. Rename stays at the left.
- UI only. Manual checks #179 and #180 passed in GUI check S25.

## Definition and References next to Outline (2026-12-06)

- The owner asked to put Definition and References next to Outline, because they belong to the file in the editor, and to give them icons. They moved from the line above the editor to the top row, before Outline: Definition with a crosshair (`LocateFixed`), References with connected points (`Waypoints`). The two icons joined `ExtraIcons`. They still open and close the list under the editor, which stays there: its rows show code and need the editor's width.
- The line above the editor keeps the path, Back and Forward.
- UI only. Manual check #181 passed in GUI check S26 (rust-analyzer on a small crate in the sandbox).

## One color for the current state (2026-12-06)

- The owner asked for one background color that marks the current state, on the project chooser in the title bar and on the checked-out branch in Review's top row, and for an icon on the branch. The branch stays in the top row: the bottom bar has no room for a long name.
- Both now use `projects_active`, the color of the selected project in the Projects bar, with the kit's `foreground` text. The branch chip has a branch icon (`GitBranch`) before the name; a long name still ends in "…". The project chooser keeps its folder icon and its hover color.
- The Tree's branch badges keep their green; only the top-row chip changed.
- Test: `current_state_shows_on_the_title_bar_and_review_with_readable_text` checks that `projects_active` shows on the title bar and on Review's background, and that the text on it has a contrast of 4.5 or more, in both built-in themes.
- Manual check #182 passed in GUI check S27 (light and dark theme).

## Agent Settings (2026-12-06)

- The owner asked to turn Terminal → Agent into a settings screen, with each agent's part in `config.json`: an enable checkbox, the command (for example `clauded` in place of `claude`), and a flag to pass hook information, which a later change will use. OpenCode has no hook setting (the owner's choice).
- Terminal → Agent Settings… opens a dialog like Language Settings. Per agent: a checkbox with its name and a Command field; Claude and Codex also have "Pass hook information". Save writes `agents` into `config.json` and applies it in every window; Cancel changes nothing.
- `config.json` `agents.claude`, `agents.codex` and `agents.opencode` hold `enabled`, `command` and, for Claude and Codex, `hooks`. A missing section or key gets the default and is added to the file, as for the other settings; a bad value gives a note and the default. An empty command is the agent's own program.
- Start and resume use the command (`clauded`, `clauded --resume <id>`); the button keeps the agent's icon. A `shell_commands` entry that only runs an agent's command is not listed twice. When the agent is off, such an entry shows (the owner's choice after the review).
- The old `show_claude`, `show_codex` and `show_opencode` are ignored: RAD does not read, write or remove them (the owner's choice).
- `ShowAgents` and the three toggle actions are gone; `Agents` is the global that every window observes.
- Tests: `agents_are_on_with_their_own_commands_and_no_hooks`, `agents_read_each_setting_and_note_bad_values`, `an_empty_command_is_the_agents_own`, `the_old_show_keys_are_ignored`, `update_agents_writes_the_section_and_keeps_the_rest`, `update_agents_refuses_a_file_it_cannot_read`, `a_custom_command_starts_and_resumes_the_agent`, `extra_commands_skip_only_the_agents_own_commands`, `the_terminal_menu_opens_agent_settings`, `an_agent_that_is_off_does_not_hide_an_entry_with_its_command`.
- Manual check #183 passed in GUI check S28: two windows, a Save on an invalid `config.json`, and a start and a resume with a custom command. Check #115 (not run yet) now uses Agent Settings… in place of the old submenu.

## Antigravity agent (2026-12-06)

- The owner asked to add the Antigravity CLI (`agy`) to the agents, and to remove the hook setting from all agents for now: the hook feature is parked, and it will bring its own setting.
- Antigravity is the fourth built-in agent, after OpenCode: its button "Antigravity" runs `agy` in the project folder. Its icon is the Gemini star of Material Icon Theme 5.40.0 (`gemini-ai.svg`, MIT), shipped as `assets/icons/agy.svg`, because an agent's icon has its program's name. The light theme uses the same file.
- No folder: agy keeps its conversations in a SQLite database (`~/.gemini/antigravity-cli/conversation_summaries.db`), and the owner chose not to let RAD read it. agy resumes inside itself (`agy -c`, `agy --conversation <id>`).
- `config.json` `agents.antigravity` holds `enabled` (default `true`) and `command` (default `agy`). A file without it gets it at the end of `agents`. Agent Settings… has a fourth block.
- "Pass hook information" and the `hooks` key are gone. RAD ignores an old `hooks` key: it does not read it or remove it. Save in Agent Settings writes the agents without it.
- Tests: `antigravity_is_built_in_without_a_list_of_sessions`, `antigravity_is_on_with_agy`, `an_agents_section_without_antigravity_gets_it_added`, `an_old_hooks_key_is_ignored`. `agents_are_on_with_their_own_commands` (was `agents_are_on_with_their_own_commands_and_no_hooks`), `missing_settings_are_added_with_the_values_in_use` and `rad_icons_are_found_by_name` check the new values.
- Manual check #184 passed in GUI check S29: an old `config.json` with `hooks`, the star in both themes, the dialog with four blocks, a Save without `hooks`, and a start with a custom command.

## Git's housekeeping no longer refreshes Review (2026-12-06)

- The owner saw "refreshing…" flash on a repository's row in Review for 40 to 50 seconds after a commit and a push.
- Cause: RAD watches each project folder, and `.git` is in it. A commit starts `git maintenance run --auto --detach`. When the repository has enough loose objects or packs, Git's housekeeping (`git gc`) then rewrites `.git/objects` in the background, for seconds or tens of seconds. RAD read Git again for each 250 ms batch of those writes, and each read showed "refreshing…". On a copy of this repository with 2,366 loose objects, the housekeeping took 5 seconds and made 6 batches, all in `.git/objects`; 4 of them had nothing else.
- Now RAD drops the file changes in the object store (`objects/`) and the reflogs (`logs/`) of each Git folder before Review, Browse and the language servers get them. A batch with nothing else is not a change. A new object or reflog entry comes with a change to a ref, the index or `HEAD`, which RAD still sees.
- Tests: `git_housekeeping_alone_is_no_change`, `refs_the_index_and_files_still_count_next_to_housekeeping`, `a_linked_worktree_drops_the_shared_objects_and_its_own_reflog`, `an_overflow_is_never_dropped`.
- Manual check #185 passed in GUI check S31, with `git gc --aggressive` and the commit run in a shell next to RAD: "refreshing…" showed once, for less than 0.3 s.

## Preview tabs and Open with Default App (2026-12-07)

- The owner asked for two changes in Browse. A binary file gets a button to open it in its default app, with the wording used before. A single click in the tree opens a file in one preview tab with an italic name, and the next single click uses the same tab. A double click, or editing, keeps the tab, and its name is then not italic.
- A binary file and a file too large to show have a button "Open with Default App" under the message, the name of the tree's right-click item. Only a file on disk has it: a Git version from Review and a library source do not.
- A single click on a file in the tree shows it in the project's preview tab. With no preview tab, the click adds one at the end; a preview tab that is used again keeps its place. A file that has a tab already only shows that tab.
- A double click on the file in the tree, a double click on its tab, and ⌘E keep the tab. A double click comes as a single click first, so the file goes into the preview tab and then stays there.
- Go to File, the search results, Go to Definition, Find References, Back and Forward, Open in Browse from Review and file links in the Terminal open tabs that stay.
- Each project has at most one preview tab. `projects.json` saves `"preview": true` on its document; the other documents do not have the key.
- Tests: `binary_and_too_large_files_offer_their_default_app`, `a_file_with_a_tab_shows_that_tab`, `a_single_click_reuses_the_preview_tab`, `a_single_click_without_a_preview_tab_adds_one`, `other_ways_to_open_never_take_the_preview_tab`, `a_saved_preview_tab_keeps_its_flag`, `a_kept_tab_is_saved_without_the_flag`, `an_old_saved_tab_reads_as_kept`.
- Manual checks #186 and #187 passed in GUI check S31 (a restart, Go to File and Go to Definition with rust-analyzer; the button on a `.zip` opened Archive Utility).

## Edit mode shows a bold name (2026-12-07)

- The owner asked to replace the green tab of edit mode (⌘E) with a bold name.
- A tab in edit mode now has its name in bold, on the tab's usual background. The dot for unsaved changes and the close button have their usual colors. A preview tab has an italic name; ⌘E keeps it, so a name is never bold and italic at once.
- No unit test: the change is only the look of the tab. Manual check #188 passed in GUI check S31 (light and dark theme).

## Edit/View button under the editor (2026-12-07)

- The owner asked for an edit button in the bar under the editor, left of Copy Path, that reads Edit and turns into View.
- The button does what ⌘E does. Edit makes the file editable and puts the caret in the text; View saves the changes and makes the file read-only. Its tooltip names ⌘E.
- Only a file that can be edited (a text file on disk) has the button, and a tab in edit mode always has it. Git versions, Java and Kotlin library classes, pictures other than SVG, binary files, files that are not valid UTF-8 and files still loading have none, as Browse hides other buttons that do not work for a file. An SVG and a dependency source that is a file on disk (a Rust crate, `node_modules`) have Edit, because ⌘E allows them too.
- Icons: a pencil for Edit and an open book for View, because the eye already means Markdown Preview.
- Test: `the_edit_button_shows_for_files_that_can_be_edited`. Manual check #189 passed in GUI check S31 (light and dark theme, a read-only file); its Java class step was not run.

## Locate in the project tree (2026-12-07)

- The owner asked for a Locate button, with an icon only, left of the file's path in the line above the editor, a Locate button in the bar under the editor, left of the language server's state, and for Go to File to locate the file it opens. Then they asked for a menu item: Navigate → Locate in Project Tree does what the buttons do.
- Opening a file already opened the folders above it and selected its row, but the tree did not scroll, so the row was often out of view. Locate opens those folders, selects the row, and scrolls the tree to it once the folders are read; a row in view does not move the tree. Find in Project gives way to the file tree. Go to File locates the file it opens.
- The buttons show only for a file in the project folder, and only then is the menu item on: Git versions, Java and Kotlin library classes, and files outside the project, such as a Rust crate's source, have none. Their icon is a crosshair, because the Definition button already has the locate icon. The bar's button also has the label Locate, as Edit and Copy Path have labels. In the bar, a thin line comes between Locate and the language server's state, so they do not read as one phrase. The state stays on the left, so Edit and Copy Path do not move when it shows or changes.
- Tests: `a_located_file_gets_its_row_once_the_folders_above_it_are_read`, `a_located_file_that_shows_gets_its_row_at_once`, `a_located_file_without_a_row_is_not_awaited_after_its_folders_are_read`, `only_a_file_in_the_project_folder_can_be_located_in_the_tree`, `the_navigate_menu_locates_the_open_file_in_the_project_tree`. The places of the buttons have no unit test. Manual checks #190 and #191 are not run yet.

## A line in Review's bottom row (2026-12-07)

- The owner asked for the line of Browse's bar (between Locate and the language server's state) also between Update and New Branch in Review's bottom row.
- Both bars draw it with `layout::bar_divider`. Review's row counts the line's width when it decides which buttons keep their labels in a narrow window.
- No unit test: the change is only the look of the row. Manual check #192 is not run yet.

## Back and Forward removed (2026-12-07)

- The owner found the ← and → buttons above the editor confusing: they opened earlier files in the current tab. They asked to remove the feature.
- Gone: the two arrows, ⌘[ and ⌘], Navigate → Back and Forward, and the navigation history (`src/browse/history.rs`).
- ⌘[ and ⌘] now reach the editor's own Outdent and Indent. In edit mode they change the indent of the caret's line or the selected lines; in a read-only file they do nothing.
- Tests: `each_shortcut_reaches_its_action` checks that Browse no longer takes ⌘[ and ⌘]; `the_navigate_menu_locates_the_open_file_in_the_project_tree` lists the menu without Back and Forward. Manual check #193 is not run yet.
- The website's Browse card still says "with Back and Forward"; update it with the next release.

## No file header in Review's diff (2026-12-07)

- The owner asked why Review's diff has a "V" button, when Review shows one file. The button came from the kit's Diff: it draws a header row for each file, with a ⌄ that collapses the file, the path, the line counts and the status. The line above the diff already names the file, and the file's row in the list has its counts and its letter.
- The diff now shows the kit's header rows only for a patch in more parts. A type change, such as a file that became a symlink, is two parts in Git (a deletion and an addition); their header rows keep them apart.
- Test: `only_a_diff_in_two_parts_shows_the_kits_file_headers` (failed first). Manual check #194 is not run yet.

## Pictures in Review and zoom (2026-12-07)

- The owner asked Review to show pictures as Browse does, and asked for − and + zoom on pictures in Browse and in Review. They asked for the old and the new picture if it is not too much work, and for the zoom buttons in the bars that are there.
- `src/app/picture.rs` has the code that Browse and Review share: the picture on its checkerboard, the zoom (Fit, or a step from 10% to 1600%) and the − / Fit-or-percent / + buttons.
- Browse: the buttons are in the bar under the editor, before Copy Path. Each tab has its own zoom; RAD does not save it.
- Review: a changed PNG, JPEG, GIF, WebP, BMP, ICO or TIFF shows its old and new picture in place of the diff. Review reads the sides in the background, from the working file or a Git blob, at most 32 MB each. A line over each picture gives its side and size. Split puts the pictures next to each other, Unified one above the other. One zoom is for both; its buttons are before Open in Browse. An SVG keeps its diff. The pictures of an earlier change leave GPUI's cache.
- Keys: ⌘=, ⌘+, ⌘- and ⌘0 zoom a picture after a click on it. In other places they still change the font size.
- Tests: `zoom_goes_from_fit_or_a_step_to_the_next_step`, `zoom_stops_at_10_and_1600_percent`, `the_middle_button_shows_fit_or_the_zoom_and_switches_between_fit_and_100_percent`, `fit_shrinks_a_picture_and_never_grows_it`, `an_svg_has_its_own_size_not_the_size_gpui_decodes`, `the_checkerboard_has_every_other_square_cut_to_the_picture` (moved from Browse), `every_picture_extension_has_a_format`, `each_shortcut_reaches_its_action` (now also in a focused picture), `a_picture_change_shows_the_sides_that_have_content`, `a_side_is_read_from_the_working_file_or_from_git`, `a_side_over_the_limit_is_not_read`, `a_side_label_has_the_side_and_the_size`, `pictures_no_longer_shown_leave_the_cache`, `a_side_is_decoded_as_the_format_of_its_own_path`, `a_picture_preview_lists_the_pictures_it_shows_old_first` and `a_picture_shows_as_pictures_but_an_svg_keeps_its_diff`.
- Manual checks #195–#198 are not run yet.
- A picture that no longer shows is freed: its copy on the GPU, in each window, and GPUI's decoded copy. Review frees the pictures of a change when another change shows. Browse frees a picture when its tab closes or its file changes. A picture tab that is open but not in front keeps its copies, so it shows again at once. Before, the GPU copy stayed until the window closed, also in Browse.
- The zoom keys run outside drawing, so they look up the picture with GPUI's `get_asset`; its `use_asset` panics there because no view is being drawn. No test can reach this or the freeing: RAD's tests have no GPUI window. Manual checks #195, #197 and #198 cover them.

## Terminal tabs and the New Session page (2026-12-07)

- The owner asked to remove the bar on the left of the Terminal view, to give each session a tab as Browse gives each file, and to move the start buttons to a New Session page. The page shows when a project has no session, and a new session always starts from it. The tabs are per project, as in Browse.
- The row shows the selected project's sessions: icon, name and number, state dot and ×. Then comes "New Session" when it is open, then +. ⌘T (now Terminal → New Session), + and the menu open the New Session tab, or select it. A start from the page puts the session's tab in its place. New Shell in the Projects bar and a justfile ▶ start at once. A project without a session has only the New Session tab, which does not close.
- ⌥1–⌥9, ⇧⌘[ ⇧⌘] and ⌘W work on the row's tabs. After a close, the tab at its place shows, or the one before. Start Again keeps the tab in its place. A double-click on a tab, or Rename in its right-click menu, renames the session.
- The red message of a failed start shows only under its project's tabs. When the selected project changes in the Terminal view, also from another window or by a close, typing goes to the tab that the project shows.
- Gone: the list with its "Sessions" rows, the drag of its edge and its saved width (`terminal_list_width`; an old `projects.json` still loads), the empty page with "Start a Shell in the Selected Project", and the action `NewShell` (now `NewSession`).
- Tests: `a_project_row_has_its_sessions_then_the_new_session_tab`, `without_sessions_the_lone_new_session_tab_shows_until_a_start_at_once`, `a_start_from_the_page_closes_the_new_session_tab_and_a_start_at_once_keeps_it`, `after_a_close_the_tab_at_its_place_shows_or_the_one_before_for_the_last`, `alt_numbers_and_steps_go_through_the_row_and_round_at_its_ends`, `a_saved_terminal_list_width_still_loads`, `an_error_shows_only_under_its_projects_tabs`, and the menu and key tests with New Session. Manual checks #199–#203 are not run yet.
- The website's Terminal screenshots show the old list; update them with the next release.

## Tab rows scroll to the selected tab (2026-12-07)

- The owner chose this from the open points of the terminal tabs review. Browse's and Terminal's tab rows now scroll to a tab when it becomes the selected one: a new tab, a click, ⌥1–⌥9, ⇧⌘[ ⇧⌘]. Otherwise the row stays where it was scrolled by hand. In Terminal, + now stays at the row's right end when the tabs do not fit.
- Test: `a_tab_row_scrolls_once_each_time_another_tab_shows`. Manual check #204 is not run yet.

## Start Again keeps a renamed session's name (2026-12-07)

- The owner chose this from the open points of the terminal tabs review. Start Again already kept the tab in its place; now it also keeps the name given with Rename. The number is new, as before.
- No automated test: the change is in the code that starts terminals, which tests cannot run. Manual check #202 now renames the session before Start Again.

## Terminal padding (2026-12-07)

- The owner asked for a bit more gap around the terminals. New setting `terminal_padding` in `config.json`: the gap in points, 8 by default (Ghostty's default is 2), a whole number from 0 to 40. Ghostty draws the gap in the terminal's background color, and a click in it still goes to the terminal. Running terminals take a change when `config.json` is read again.
- RAD's fork of gpui-libghostty got `TerminalOptions::extra_config` (commit 12df025 on `rad-open-url`): Ghostty settings written after the colors, kept by theme updates. `Cargo.toml` pins that commit.
- Tests: `terminal_padding_is_8_unless_the_file_says_otherwise`, `the_padding_goes_to_both_sides_of_the_terminal`, and in the fork `extra_config_follows_the_theme`, `theme_updates_keep_the_extra_config` and `terminal_options_have_no_extra_config_by_default`. Manual check #205 is not run yet.

## No ⌥1–⌥9 shortcuts (2026-12-07)

- The owner asked to remove ⌥1–⌥9 as shortcuts. They selected Terminal's tabs and Browse's editor tabs; on some keyboard layouts ⌥ and a digit type [ ] { } or |. Now the editor, a field or the terminal program gets them. ⇧⌘[ ⇧⌘] still step through the tabs.
- Gone: the actions `SelectSession` and `SelectTab`, and their bindings.
- Test: `each_shortcut_reaches_its_action` checks that ⌥0–⌥9 are bound nowhere. Manual check #206 is not run yet.
- The website still lists ⌥1–⌥9 (two lines in `site/index.html`); update them with the next release.

## Fixes from the manual checks of 2026-12-07 (2026-12-07)

- The owner asked to fix the failures of the evening run.
- #201: a press in the Terminal view that nothing under the mouse takes, as on the empty part of the tab row, in the header or in the bottom bar, leaves the keyboard focus in the shown terminal. Before, the view took the focus, and the next typed letters were lost.
- #117: in a terminal, ⌘=, ⌘+, ⌘- and ⌘0 change only that terminal's font. The terminal marks these keys as used, so macOS does not send them to the View menu too, which changed the code font. The View menu's items and the command palette still change the code font.
- #137: a ⌘-click on a file of a project under `/private`, such as `/tmp`, opens the file in Browse. The terminal writes such a path without `/private`; RAD now compares the real paths, through links.
- #195: a zoomed picture scrolls sideways, in Browse and in Review. The box around a zoomed picture is now as big as the picture, and at least as big as the area.
- Tests: `a_clicked_path_through_a_link_to_the_folder_comes_back_under_the_folder` and `the_font_keys_are_the_keys_that_change_the_font_size`. The focus (#201), the menu's keys (#117) and the scrolling (#195) need a GPUI window, which RAD's tests do not have. `missing_settings_are_added_with_the_values_in_use` no longer expects `terminal_padding`; `terminal_padding_is_8_unless_the_file_says_otherwise` and `the_padding_goes_to_both_sides_of_the_terminal` are gone. Manual checks #117, #137, #195 and #201 must run again; #205 is removed.
- #205: a new `terminal_padding` reached only new shells. The owner asked to keep the gap but not as a setting: a terminal's gap is now always 8 points. `terminal_padding` is gone from `config.json`, with the note for a bad value and the update of running terminals. A file that still has the key loads; RAD ignores it, as it ignores any key it does not know.
- Then the owner asked to fix four things that the run saw but did not check, and to align the New Session page's buttons on the left.
- #202: when the folder of a project comes back, RAD finds it at once. Before, the project said "missing folder" until ⌘R. RAD now watches the parent folder of a missing project folder, without its subfolders.
- #202: when the window gets narrower or wider, the tab rows of the Terminal view and of Browse scroll to the shown tab again. Before, the shown tab could stay out of view until a key selected a tab.
- #191: a file outside the project folder and its Git checkout, such as a Rust crate's source that Go to Definition opened, is read-only. It has no Edit button and no Copy Path; ⌘E shows "A file outside the project is read-only.", and Edit → Copy Path is off. Before, such a file could be edited, and Copy Path gave its absolute path. A file outside the project folder but in its checkout, which Review can open, still has both.
- #203: `rad.log` no longer gets GPUI's error "window not found" when a second window closes. macOS tells the closed window that it lost the focus after GPUI dropped the window, so nothing is wrong.
- #115: the New Session page's start buttons have the icon and the name at the left, so the icons stand in one column.
- #194 is not fixed. A file that became a symlink shows two parts with the same path. gpui-component's diff view keeps one fold state for each path, so the fold button of either part folds both. A fix needs a change in gpui-component.
- Tests: `a_missing_root_has_its_parent_watched_without_subfolders`, `a_file_outside_the_project_and_its_checkout_is_read_only`, `a_file_outside_the_project_has_no_reference_to_copy` and `the_note_about_a_closed_windows_focus_is_left_out` are new; `a_tab_row_scrolls_once_each_time_another_tab_shows` also checks a change of the width. Manual checks #115, #191, #202 and #203 must run again.
- The night run of 2026-12-07 checked all these fixes again, and they passed. For #191 it found Edit → Copy Path still on for a crate's source; `has_reference` now checks the same rule as the bar, and the check passed. The run also ran #138 and #141–#151: #147 failed (see the night run in `docs/manual-checks.md`).

## Fix from the night run of 2026-12-07 (2026-12-08)

- The owner asked to fix #147.
- #147: with the Tree closed, Branches gives the search field the focus, and typed letters go into it. Before, the panel showed only the note "Reading the branches…" while the branches were read. The search field that Branches had focused was not on screen, so RAD gave the focus to the view, and the letters went nowhere. Now the list and its search field show at once, with the note in place of the rows.
- The cursor of that list goes to what the Tree shows when the rows come in. Before, Branches looked for the pick in the rows that were there: none on the first open after RAD started, so the cursor went nowhere. This was found in the code, not in the run.
- Tests: `the_branch_list_has_a_note_in_place_of_its_rows_until_the_branches_are_read` is new. The focus and the cursor need a GPUI window, which RAD's tests do not have. Manual check #147 must run again.
- Batch S41 ran it again the same morning, and it passed: on the first open after a start and after a restart, and with the cursor on the pick after a new branch moved its row. The list step of #148 and About RAD's link (#139) passed too.

## Fixes of what the night run saw (2026-12-08)

- The owner asked to fix what the night run's checks saw but did not ask about, except #194.
- Terminal, ⌘-click (#137): Ghostty looks for the link under the pointer only after a key, or a move to another cell. RAD did not tell it of a modifier key alone. So a ⌘-click at a still pointer opened nothing. And a ⌘ let go while Browse had the focus stayed down in Ghostty, which underlined the link under the pointer when the terminal showed again. Now RAD sends each modifier key that goes down or up to Ghostty as a key, as Ghostty's own app does, and lets them go when the terminal is hidden or loses the focus.
- Tooltips (#202): GPUI keeps a tooltip while the pointer is in the bounds that its element had when the tooltip came, and a resize sends no mouse event. After a resize that leaves the pointer outside the window, the window now sends GPUI a mouse move to outside the window, and the tooltip goes.
- Go to File (#191): its field lets Enter go on to the dialog. The dialog's own OK then closed the dialog once more, and a quarter second later gave the focus back to what had it before ⌘K. Go to File and Go to Line now have an OK that does nothing, so only the field's Enter opens and closes. With no match, Enter leaves Go to File open.
- Review (#196): ↓ and ↑ (`NextChange`, `PreviousChange`, in Review's key context) select the next and the previous file of the list of changes, and the list scrolls to keep it in view. With no file selected, ↓ selects the first file and ↑ the last. A field, such as the commit message or the branch search, and the diff keep their own ↓ ↑.
- Tags (#141): a tag's badge had the kit's `secondary` color, which in default-light is the selected row's color. The new theme keys `tag_badge` and `tag_badge_foreground` give it its own grey: `#D4D4D4` with `#171717` text in default-light, and `#4E5157` with `#D1D3D9` text in default-dark.
- Ages (#141): the Tree read its ages from Git as text (`%ar`), once. Now it reads the author time (`%at`) and writes the age when it draws, with Git's rules. While the Tree is open, it draws again each second while the newest commit is less than 90 seconds old, and else every 30 seconds.
- Selection (#143): the kit shows a text selection at 30% opacity at most. Islands' `#214283` at 30% was almost the color of the commit's details. default-dark now selects in `#3871E1`, Islands' blue, which shows in the editor, the panels and the details.
- Tests: `a_modifier_pressed_or_released_alone_reaches_ghostty_as_its_key`, `down_and_up_step_through_the_changes_of_the_list`, `tag_badges_are_grey_and_show_on_a_selected_row`, `selected_text_shows_in_the_editor_the_panels_and_the_commits_details`, `ages_read_as_git_writes_them` and `the_tree_redraws_each_second_while_its_newest_age_counts_seconds` are new, and `each_shortcut_reaches_its_action` checks ↓ ↑ in Review; all failed first. The modifier keys, the tooltip, the focus after Go to File and the redraws need a GPUI window, which RAD's tests do not have. Manual checks #207–#214.

## Go to File lists file names first (2026-12-08)

- The owner typed `Foo.java` in Go to File (⌘K), and Foo.java came only after other files.
- Cause: the match took the letters of the query from the left of the whole path. A letter in a folder name, such as the f of `frontend/`, took the match away from the file name, and the file got a low score.
- Now Go to File ranks in tiers. First come the files whose name, or name without its extension, is the query, in any case. Then the files whose name starts with the query, then the files whose name has its letters in order, and last the files that match only by their path. In a tier, the old score and then the path give the order. A query with a slash matches the path, as before.
- Test: `go_to_file_lists_the_files_named_as_the_query_first`, which failed first. Manual check #215.

## Go to File lists files that Git ignores (2026-12-08)

- The owner saw that Go to File (⌘K) did not list files that are not in Git.
- Cause: Go to File and Find in Project walk the project with Git's ignore rules: the project's `.gitignore` files, the global excludes file and `.git/info/exclude`. Files that Git does not track yet were listed; files that Git ignores were not.
- Now Go to File lists them too, after the other files of the same tier. To show them all in place would be noisy: RAD's own `.tools/` folder (the Zig toolchain) has 20,370 ignored files, against 262 files in Git. A second walk without the ignore rules finds them. It can take 0.3 s, so Go to File first lists the other files, as fast as before, and adds the ignored ones when that walk ends. The line under the list says how many files Git ignores. The build folders and `.DS_Store` stay out of both walks. Find in Project still skips what Git ignores.
- With an empty field, the recent files are now the ones that are still on disk, not the ones that a walk listed. So ⌘K and Enter open the file before, also while the ignored files are not listed yet.
- Tests: `go_to_file_lists_ignored_files_after_the_others_of_their_tier` is new. `listing_keeps_ignored_files_apart_and_skips_build_dirs_and_ds_store` (was `listing_and_text_search_respect_ignores_and_build_dirs`) and `an_empty_field_lists_the_recent_files_that_still_exist` check the new behavior. All three failed first. Manual check #216.

## The line above a terminal is plain (2026-12-08)

- The owner asked for a plainer line above the terminal. It now shows the command's icon, the session's name and its folder.
- The session's name is in the regular font weight, not semibold.
- The project's name is gone: the Terminal tabs show the sessions of one project, and the window title names it.
- Running and Exited are gone: the dot in the session's tab is green while the session runs and red after it ends.
- No test covers how the line looks. Manual check #217.

## Split terminals (2026-12-08)

- The owner asked for split terminals, as in iTerm, but only in half. Now Terminal → Split Right (⌘D) and Split Down (⇧⌘D) split the shown session's tab in two halves. The new half runs a shell in the project folder and gets the focus. ⌘[ and ⌘] (Terminal → Switch Half) give the focus to the other half. These are iTerm's and Ghostty's keys. They were free in RAD's Terminal view. Design: `docs/superpowers/specs/2026-12-08-terminal-split-design.md`.
- One tab holds both halves. It shows the half that has the focus. Each half keeps its line and its bar. ⌘W closes the half with the focus, and × closes the tab with both halves, after one question when a half runs. When a half closes, the other fills the tab. There is no split in a half, and no divider to drag.
- `TerminalPanel` keeps its splits in `splits`. A split names the tab's session (`first`), the session next to it (`second`), the direction and the half with the focus. The second half comes right after the first in `sessions`, so it takes the first's place in the row when the first closes. The terminal now tells the panel when it gets the focus (`TerminalEvent::Focused`); a press on a half's line or bar also gives that half the focus.
- gpui-fast places each native view by its own bounds, so two Ghostty terminals show at the same time. RAD had not done this before.
- A drag now ends in the terminal it started in, also when the button comes up over the other half or out of the terminal. Before, that terminal did not get the release, and its selection followed the pointer until the next click. `Pressed` keeps the buttons that a terminal took the press of; only that terminal gets their release.
- Tests: `a_release_goes_to_the_terminal_that_took_the_press`, `a_press_gets_one_release`, `only_a_tab_with_one_session_splits`, `a_second_half_has_no_tab_and_belongs_to_the_tab_of_its_first_half`, `the_half_that_gets_the_focus_is_the_focused_half`, `when_a_half_closes_the_other_half_fills_the_tab`, `the_selected_tab_follows_its_session_to_the_other_half`, `start_again_keeps_the_half_in_its_place_and_gives_it_the_focus` and `the_terminate_question_names_the_running_sessions` are new; `the_terminal_menu_opens_agent_settings` and `each_shortcut_reaches_its_action` check the menu items and the keys. All of them failed first. Manual checks #218–#221.

## Terminal without a bottom bar (2026-12-08)

- The owner asked to drop Terminate and the whole bar under the terminal, and to move Rename to the right of the line above the terminal. Now that line has Rename at its right. An ended session also has Start Again, after Rename at the right end, as the owner asked: it had no other place, so it moved too. Close and Terminate went with the bar. × on the tab and ⌘W end and close a session, as before.
- The buttons are extra small, so that the line keeps its height. In a split tab, each half's line has its own buttons.
- No unit test: the change is in what the view draws. Manual check #222.

## Show in the file tree (2026-12-08)

- The owner asked for a Show button above Browse's file tree. The funnel at the left end of the top row opens a popup with Build folders, Hidden files and Compact folders. Apply saves the three settings in `config.json` (`show_build_folders`, `show_hidden_files`, `compact_folders`), and the tree of every window follows. A click outside the popup drops the changes. All three are on by default, so the tree looks as before until the owner changes them.
- Build folders are `target`, `build`, `out`, `dist`, `node_modules`, `.gradle` and `.kotlin`, at any depth. `bin` is not one: a Rust project keeps code in `src/bin`. Hidden files are names that start with a dot. Go to File and Find in Project keep their own rules.
- In the code, `TreeOptions` replaced the `compact_folders` setting: one value in `config.json`, in the global that every window observes, and in `FileTree`. The tree keeps whole folder listings and skips the hidden entries when it makes rows, follows compact chains and chooses the folders to read. So a change needs no new read; Apply still reads the open folders again. A file that the tree hides has no row and no Locate buttons.
- Tests: `the_tree_settings_are_on_unless_the_file_says_false`, `saving_the_tree_settings_keeps_the_rest_of_the_file`, `build_folders_and_hidden_files_can_be_hidden`, `a_build_folder_is_hidden_at_any_depth_but_a_file_with_its_name_is_not`, `entries_the_tree_hides_do_not_break_a_chain`, `hidden_folders_are_not_read_and_come_back_open`, `a_hidden_file_has_no_row_and_the_tree_does_not_wait_for_it`, `shows_file_follows_the_options`, `the_project_folder_itself_is_never_hidden` and `a_file_the_tree_hides_cannot_be_located` are new. All of them failed first. `every_kit_icon_that_rad_names_loads` found that RAD did not ship the funnel icon. Manual checks #223 and #224.

## View menu for the Show options (2026-12-08)

- The owner asked for menu items for the Show popup's options. The View menu has Show Build Folders, Show Hidden Files and Compact Folders together, after a separator. Each has a check mark while its option is on. A choice applies at once, without Apply: it saves `config.json`, and the tree of every window follows. The palette lists the items too, because it reads the menus.
- In the code, `view_menu` makes the View menu, and the window method `flip_tree_option` serves the three actions `ToggleBuildFolders`, `ToggleHiddenFiles` and `ToggleCompactFolders`.
- Tests: `the_view_menu_lists_the_file_tree_options_together` and `each_file_tree_option_marks_its_own_view_menu_item` are new. Both failed first. Manual check #225.

## One header line (2026-12-08)

- The owner asked for the line above a terminal to be as high as the line above Browse's editor. The line above Browse's editor, Review's diff and each terminal now comes from one function, `header_line` in `app/layout.rs`. It is 25 px high (`HEADER_LINE_HEIGHT`): an extra small button, 2 px above and below it, and the bottom border.
- The text on these lines is extra small. The terminal's session name and Review's file path were small before, so their lines were higher. Review's path stays semibold, and the name of the other half of a split tab stays muted.
- No unit test: the change is in what the views draw. Manual check #226.

## One set of UI parts (2026-12-08)

- The owner asked for one configuration in the code for the UI parts. `app/ui.rs` now holds the sizes of the bars, titles, buttons, tabs and list rows, and one function for each part: `top_row`, `tab_bar`, `tab`, `header_line`, `bottom_bar`, `panel_title`, `side_panel`, `bar_button`, `line_button`, `toggle_button`, `close_button`, `list_line`, `list_row` and `two_line_row`. The views call these functions. `app/layout.rs` keeps only the math that fits side panels into a narrow window. Design: `docs/superpowers/specs/2026-12-08-ui-components-design.md`.
- Every list has the file tree's colors (`config::row_colors`): the kit's list selection with its border, and a faint hover. The Projects bar keeps its own colors (`config::projects_row_colors`). A commit in Review's Tree gets the selection color without the border, so the graph's lines stay joined. List rows do not show a pointing hand.
- What changed on the screen: rows of the file tree and the outline are 24 px (were 22), the Projects bar's group and list rows 24 px (were 26), past sessions 24 px (were 20), and the results of Find in Project 44 px (were 36). The outline indents 14 px a level (was 12). The panel titles are 28 px, upper case and semibold, and the References title has no background. Browse's bottom bar has the padding of the other bottom bars, and its picture zoom buttons moved to the header line, as in Review. Review's Tree line is a header line. Details…, Open in Browse and Retry have no border. Browse's tab bar keeps its height when no file is open.
- Tests: `selection_and_hover_stay_visible_on_every_list_and_the_projects_bar` now also checks the view and dialog backgrounds, and `result_rows_are_list_rows_that_grow_with_the_code_font` makes a result row at least a list row high. Both failed first. Manual check #227 passed in a sandbox run.

## Terminal paths at the end of a sentence (2026-12-09)

- The owner reported that a ⌘-click on a relative path with a folder, such as `src/app/ui.rs:12`, underlined the path but showed "… was not found". Ghostty's path link keeps the marks that a path can contain, also at its end. So a click on "See src/app/ui.rs:12." gives RAD `src/app/ui.rs:12.`, and RAD read `12.` as part of the file name. Absolute paths have the same problem, but they seldom end a sentence.
- `clicked_path` now looks for the path again without the marks `.`, `:`, `;`, `!`, `?` and `*` at its end. Test: `a_clicked_path_at_the_end_of_a_sentence_leaves_out_the_mark_after_it` (failed first). Manual check #228 passed in a sandbox run; its Claude part was not run.

## grep and git diff paths in the terminal (2026-12-09)

- A ⌘-click on a path from `grep -n` output (`src/a.rs:12:fn`) or from `git diff` (`a/src/a.rs`, `b/src/a.rs`) showed "… was not found". When the path is not there as written, `clicked_path` now leaves out the text after the line and column, and then a leading `a/` or `b/`. A folder that is really named `a` still opens as written.
- The note for a path that is not found now names the folder that RAD looked in, such as "src/nope.rs:3 was not found in ~/prj/igr/rad.". This helps after a `cd`.
- Tests, each failed first: `a_clicked_path_from_grep_leaves_out_the_text_after_its_line`, `a_clicked_path_from_git_diff_leaves_out_a_or_b` and `the_not_found_note_names_the_folder_that_was_looked_in`. Manual check #229 passed in a sandbox run of a RAD Test copy.

## gpui-libghostty 0.4.1 on a fork branch per version (2026-12-09)

- The owner wants RAD's changes to gpui-libghostty kept as one exact set that goes on each new upstream version. Design: `docs/superpowers/specs/2026-12-09-gpui-libghostty-fork-branches-design.md`. Plan: `docs/superpowers/plans/2026-12-09-gpui-libghostty-fork-branches.md`.
- The fork now has one branch per upstream version. `rad/0.4.1` (`121f67d`) is upstream's 0.4.1 tag plus the two commits of `rad-open-url`, cherry-picked with no conflicts, and its diff is the same as on 0.4.1-rc.1. `rad-open-url` (`12df025`) stays as it is, because v5 to v20 pin it.
- Upstream's 0.4.1 adds one build fix: `toolchain()` in `build.rs` falls back to standalone Command Line Tools. RAD builds with Xcode, so this changes nothing for RAD.
- The fork's tests need `ZIG` set to RAD's Zig, because the fork has no `.cargo/config.toml`. With it, 20 tests and 1 doc test pass.
- `Cargo.toml` asks for `=0.4.1` and pins `121f67d`. `Cargo.lock` changed only the `gpui-libghostty` entry. In `THIRD_PARTY_NOTICES.md` only the `gpui-libghostty` row changed, by hand: `scripts/notices.py` would drop the hand-written Codex icon and Material Icon Theme rows, and it would add 14 tree-sitter crates that the file does not list yet.
- `docs/compatibility.md` has a new section, "gpui-libghostty fork": the branches, the two changes and the steps to move to a new upstream version.
- Checks: `cargo fmt --check`, clippy, and 484 tests pass (6 ignored). Manual check #230 passed: a ⌘-click on grep's path opens `panel.rs` in Browse at line 1482, and the gap is 8 pt in both themes.

## Terminal top row (2026-12-09)

- The owner asked for a top row in the Terminal view, like the ones in Browse and Review, so each view is the same. Design: `docs/superpowers/specs/2026-12-09-terminal-top-row-design.md`. Plan: `docs/superpowers/plans/2026-12-09-terminal-top-row.md`.
- The Terminal view now starts with `ui::top_row`, above the tab bar. It has Rename at its left end, and Split Right and Split Down at its right end. Rename renames the half of the shown tab that has the focus, as a double-click on the tab does. Split Right and Split Down run the same code as ⌘D and ⇧⌘D.
- Rename moved off the line above each terminal, as the owner chose, so a session has one Rename button. That line keeps the command's icon, the name, the folder, and Start Again for an ended session.
- Split Right and Split Down are grey on a split tab and on the New Session tab, where ⌘D and ⇧⌘D do nothing. Rename is grey on the New Session tab.
- Test, failed first: `rename_renames_the_half_of_the_shown_tab_that_has_the_focus`. Manual check #231 passed in sandbox runs of RAD Test copies, first with accessibility presses, then with mouse clicks.
- Rename puts the focus in the shown terminal before its dialog opens. The dialog gives the focus back to what had it, so after a press on an empty part of the Projects bar the keys typed after the dialog went nowhere. A double-click on the tab already focused the terminal first. No unit test: the repo has no GPUI window tests. Manual check #232 passed: in a build before the fix the keys went nowhere, in 31ee2b9 they went to the terminal.
- The support matrix's Rename row now names the session's tab, not a list, and says that right-click (#202) and ⌘W (#222) are verified.
- The owner asked to move Rename to the right side. Rename, Split Right and Split Down now stand together at the right end of the top row (`justify_end` instead of a spacer). No unit test: only the layout changed. Manual check #233 is new, and #231's check text is marked outdated. The site's Terminal screenshots (RAD 22) still show Rename at the left end.

## Terminal start buttons (2026-12-09)

- The owner asked for buttons at the left side of the Terminal top row: one for a new terminal and one for each agent that is on. Design: `docs/superpowers/specs/2026-12-09-terminal-start-buttons-design.md`. Plan: `docs/superpowers/plans/2026-12-09-terminal-start-buttons.md`.
- The top row now starts with Terminal, then Claude, Codex, OpenCode and Antigravity when Agent Settings has them on, with the icons and names of the New Session page. A click runs the page's start code (`start_in`): the session starts in a new tab, which shows. When the New Session tab shows, it closes, as after a click on the page; else an open New Session tab stays. The commands of `config.json` and the resume of past sessions stay on the New Session page.
- `Agents::enabled_commands` lists the agents that are on with their commands, for the page and the top row. Test, failed first: `enabled_commands_list_the_agents_that_are_on_in_order`.
- With all four agents on, the buttons at the right end are cut off in a very narrow window; the owner accepted this. Manual checks #233 and #234 passed in a sandbox run with mouse clicks in a RAD Test copy of 954709b (2026-12-09). In that run each agent's command was `cat`, so no agent ran.
- Fixes of the four minor review items (2026-12-09). The start buttons' icons are 12 px, as large as the icons of Rename and the split buttons: `command_icon` takes the size, and the New Session page, the tabs and the line above a terminal keep 14 px. In the RAD 23 shot (before the fix) the Terminal button's icon was 24 px at 2× and the split icons 20 px; they have the same square frame. `docs/setup.md` says what is at each end of the top row in its own sentence, and that an agent button's tooltip shows the agent's command. The doc comments of `start_in` and `ProjectTabs::started` say that a top-row click while the New Session tab shows also closes that tab. New manual check #235 covers the icon size and the tooltips.

## Prompt hooks before a command (2026-12-09)

- The owner's report: Claude in `~/prj/red` started without the token of `~/prj/red/.envrc`. RAD started it as `fish -i -c 'claude\nexec fish -l'`, and fish ran it before its first prompt, so direnv's hook (on the `fish_prompt` event) never ran. In iTerm a prompt comes first. Design: `docs/superpowers/specs/2026-12-09-prompt-hooks-before-commands-design.md`. Plan: `docs/superpowers/plans/2026-12-09-prompt-hooks-before-commands.md`.
- `terminal_command` now puts the shell's prompt hooks on a line before the command: `emit fish_prompt` in fish, a loop over `precmd` and `$precmd_functions` in zsh, and a loop over `PROMPT_COMMAND` in bash; other shells get no line. Every command start goes through it: agents, resumes, Start Again, a justfile ▶ and `shell_commands`. direnv's lines now show above the command.
- Tests, failed first: `prompt_hooks_run_before_the_command` (bash with `PROMPT_COMMAND` as a string, as an array in Homebrew bash, and with a hook that fails; zsh with `precmd_functions` and with `precmd`; fish) and the new expected string of `a_shell_command_runs_in_the_login_shell`. `another_shell_gets_no_hook_line` guards `/bin/sh`.
- Review fixes. In zsh, a hook with a shell error (for example `${x?}`) ended the whole script, so the command did not run; with `NO_UNSET`, an empty `precmd_functions` did the same. The zsh line now clears a hook's error with `always { TRY_BLOCK_ERROR=0; }` and reads `${precmd_functions-}`; new cases of `prompt_hooks_run_before_the_command` failed first. A case with two hooks guards their order. In the tests, fish's first prompt started a man page parser that outlived the test and wrote about 3 MB into the removed temporary HOME; the tests now make `.cache/fish/generated_completions` first, so fish does not start it.
- The login shell after the command got direnv's state from the hooks. Its login profile then put the system folders first in `PATH`, and direnv saw `.envrc` as loaded, so the project's `PATH` entries came last there; before this change they came first. The owner chose a line only for direnv: for fish, zsh and bash the script now ends with `exec /usr/bin/env -u DIRENV_WATCHES <shell> -l`, so direnv loads `.envrc` again at that shell's first prompt. `the_login_shell_after_the_command_has_no_direnv_watches` and the new expected string of `a_shell_command_runs_in_the_login_shell` failed first. A sandbox run with direnv 2.37.1 under a pty, in fish 4.9.3, `/bin/zsh` and `/bin/bash`: with the old line the project's `bin` was last in that shell (13 of 13), with the new line first; `cd ..` still unloads it. #236 now also checks `PATH` in that shell. Manual check #236 (an `.envrc` variable in a `shell_commands` session and in a Terminal session) passed in a sandbox run in a RAD Test copy of 4dfb865, in the owner's fish (2026-12-09).

## Terminal top row ▶ buttons (2026-12-09)

- The owner asked for the same black play icon on Terminal and the agent buttons of the Terminal top row, in place of their command icons, and for tooltips such as "Start new Claude session". `render_top_row` gives each start button `IconName::Play` through `line_button`'s `.icon()`, as Start Again has it, so it is as large as Rename's icon and has the text color. Its tooltip is "Start new <name> session"; an agent button's tooltip was the agent's command. The New Session page, the tabs and the line above a terminal keep the command icons at 14 px, so `command_icon` has no size parameter again. RAD has no test harness for views: manual check #235 checks the ▶ and the tooltips. It passed in a sandbox run in a RAD Test copy of 4dfb865 (2026-12-09).

## Gap above the tabs (2026-12-09)

- The owner asked for 2–3 px above the tabs in Browse and Review, so that they do not touch the top row. The tabs of Browse and Terminal filled their whole tab bar (28 of its 29 pt), so the active tab touched the line under the top row; Review has no tab bar. A pixel mock-up from the site screenshots showed a gap of 2 pt and of 3 pt, and the owner chose 3 pt.
- `ui::tab_bar` now has 3 pt of padding at the top (`TAB_GAP`) and `ui::tab` is 25 pt high, so the tab bar keeps its 29 pt and nothing under it moves. RAD has no test harness for views: manual check #237 checks the gap in a light and a dark theme. It passed in a sandbox run in a RAD Test copy built from this change (2026-12-09).

## Notices and review minors (2026-12-09)

- `THIRD_PARTY_NOTICES.md` now lists the 14 tree-sitter crates it did not have: astro-next, c, cpp, css, diff, go, html, javascript, jsdoc, make, python, sequel, swift and typescript (846 crates). `scripts/notices.py` now writes the Codex icon and Material Icon Theme rows, so a new run keeps them, and its grammar row says "Tree-sitter grammars", not "Java / Kotlin". The new run changed nothing else.
- The bash hook line reads `${PROMPT_COMMAND[@]+"${PROMPT_COMMAND[@]}"}`: with `set -u` and no `PROMPT_COMMAND`, macOS's bash 3.2 printed "PROMPT_COMMAND[@]: unbound variable" above each command. Test, failed first: `bash_with_set_u_and_no_prompt_command_prints_no_error`.
- `docs/setup.md`, the spec and the plan said "a fish greeting, if set". fish's greeting is on by default, and `set -U fish_greeting` turns it off.

## Plain Codex icon (2026-12-09)

- The Codex icon (`assets/icons/codex.png`, `codex_light.png`) was OpenAI's app artwork from ChatGPT.app. `THIRD_PARTY_NOTICES.md` marked it as not for publishing, but every release embedded it. The owner chose a plain icon.
- The two files are gone, so `rad_icon("codex", …)` finds nothing. Codex's row on the New Session page, its tabs and the line above its terminal show the plain terminal icon (`SquareTerminal`), as a command of `shell_commands` does. `Agent::command` still names the icon `codex`, so a `codex.svg` in `assets/icons` would show again. Test, failed first: `rad_icons_are_found_by_name` now expects no Codex icon. `scripts/notices.py` and `THIRD_PARTY_NOTICES.md` no longer have the Codex icon row. Manual check #238 checks the icon in a light and a dark theme. It passed in a sandbox run in a RAD Test copy built from this change (2026-12-09).
- Not changed: the site's two Terminal screenshots (RAD 23) still show the Codex app icon in the top row, and RAD 23 and earlier releases contain it.

## Popup icons (2026-12-10)

- The owner asked for two icons on the notes (popups), such as the one after a push: a green check for a success and a red cross for all errors. The notes had no icon: RAD gave `push_notification` plain text, and the kit draws an icon only for a note with a type.
- Each `push_notification` call now gives `Notification::success` (the kit's `CircleCheck` in the theme's `success` color, green) or `Notification::error` (`CircleX` in `danger`, red). Success: a Git action in Review ("<project>: <Git's text>") and the note with the language server log path. Error: all other notes, which are failed saves, theme and config notes, project list notes, refusals ("Save … first", edit refusals, a side of a comparison with no file content) and a ⌘-clicked path that is not found. The one dialog that shows an error, a failed Git action in Review, has the same red cross before its title (the alert dialog's `icon`). The other dialogs ask a question or take input, and they did not change.
- Test, failed first: `every_popup_shows_a_green_check_or_a_red_cross` reads RAD's source and fails for a `push_notification` call whose note is not `Notification::success` or `Notification::error`. It shares its file reader with `every_kit_icon_that_rad_names_loads`. Manual check #239 checks the icons in a light and a dark theme. It passed in a sandbox run in a RAD Test copy built from this change (2026-12-10). The check first used a note about a missing code font, but RAD reads `config.json` again only when a window becomes active, so a run in the background cannot show it; the check now uses ⌘E on a picture.

## The start command on the line above a terminal (2026-12-10)

- The owner saw that the line above a terminal repeats the tab's name. They asked for something more useful there, such as the shell command.
- The line now shows the session's icon, the command that the session started with, and its folder. The command is what RAD runs in the login shell, as Agent Settings, `shell_commands` or a resume give it, for example `claude --resume <id>`. A Terminal session shows the name of the shell, such as `fish`, not its path. A command of more than one line shows on one line.
- The tab does not change, and Rename changes only the tab. In a split tab, the command of the half without the focus is grey, as its name was. On a narrow line the folder gets shorter first, then the command.
- The command left this line on 2026-12-06, because the name said the same thing. The owner did not choose the other way: the folder after a `cd` and the program that runs now. It needs a change in RAD's gpui-libghostty fork, and in an agent session it would show almost the same. The live folder stays a parked idea.
- Tests: `a_shell_session_line_shows_the_shells_name_not_its_path`, `a_command_session_line_shows_its_command_not_its_name` and `a_command_of_several_lines_shows_on_one_line` are new. They failed first. Manual check #240 passed on the same day: the owner checked it in a dev build (`cargo run --release`). Its two `shell_commands` entries passed on 2026-12-15 in a sandbox run in a RAD Test copy, in a light and in a dark theme: the lines show `echo one echo two` and the long command, and the long entry's line gets narrower as the check says. Just before the folder goes away, it is only "…" (with the window 1360 pt and 1340 pt wide); the owner decided to leave that as it is.

## Stepping through files in Browse (2026-12-10)

- The owner asked for a way to move through the files in Browse with the up and down keys and a modifier.
- ⌃⌘↓ and ⌃⌘↑ (Navigate → Next File and Previous File) show the next and the previous file of the file tree. The editor keeps ⌘↑ and ⌘↓ (start and end of the text) and ⌥⌘↑ and ⌥⌘↓ (add a cursor), and macOS keeps ⌃↑ and ⌃↓ for Mission Control, so ⌃⌘ was free. The owner chose it over ⌥↑ and ⌥↓, which code editors use to move a line.
- A step opens the file as a click does, in the preview tab, so it adds no tabs. The order is the order of the tree's rows from top to bottom. Folders, the files in closed folders and "Loading…" rows are skipped. A step stops at the last and at the first file. When the active tab's file has no row, ⌃⌘↓ shows the first file and ⌃⌘↑ the last. The tree scrolls only when the row is out of view, and Find in Project stays open.
- Tests: `a_step_shows_the_file_row_below_or_above`, `stepping_skips_folders_and_placeholder_rows`, `stepping_stops_at_the_first_and_the_last_file` and `without_the_current_file_in_the_rows_a_step_starts_at_an_end` are new. `each_shortcut_reaches_its_action` and `the_navigate_menu_locates_the_open_file_in_the_project_tree` now also check the keys and the menu items. They failed first. Manual check #241 passed in a sandbox run in the background on 2026-12-10. Its folder-closing steps ran with files that have no row, because a click on a folder row brings the window to the front.

## Commit icon on snapshot tabs (2026-12-10)

- The owner asked for an icon in place of the word (commit) on a tab.
- The tab of a file of a commit, opened from Review's Tree with Open in Browse, now shows the file name and the commit icon: the dot on a line of Review's Commit button. The other snapshot tabs keep their word: (HEAD), (Index), (base) and (parent).
- The tab's tooltip now names the side of every snapshot, such as “src/a.rs (commit) in ~/prj/x”.
- Tests: `a_commit_snapshot_tab_shows_the_commit_icon_for_the_word` is new. It failed first. Manual check #243 passed in a sandbox run on 2026-12-10.

## Small fixes (2026-12-10)

- README.md lists ⌃⌘↑ ⌃⌘↓ for the previous and next file of the file tree, after ⇧⌘[ ⇧⌘] for the tabs.
- A Terminal session now quotes the path of the login shell, as a session that runs a command already did. Before, a login shell whose path has a space did not start: bash cut the path at the space.
- Tests: `a_login_shell_whose_path_has_a_space_starts` is new. It failed first. It runs the command with bash, the way Ghostty does, so it needs no manual check.
- An older review note said that Rename in the Terminal's top row loses the focus after a press on the Projects bar. That note is out of date: `start_rename` focuses the terminal before the dialog opens, since 31ee2b9.

## Side icons on snapshot tabs (2026-12-10)

- The owner asked for icons for the other side words on snapshot tabs too, in brackets, with the full name of the side in the tooltip. They picked the icons from a preview.
- A snapshot's tab now shows the file name and the icon of its side in brackets: a pin for HEAD, a package for the index, a fork for the base, an arrow back to a dot for the parent and the commit icon for a commit. The brackets and the icon have the color of the name.
- The tooltip spells out the side in brackets, such as “docs/a.md [parent commit] in ~/prj/x”. The line above the editor and the notes that name a file keep the words.
- Tests: `each_snapshot_tab_shows_its_side_as_an_icon_and_spells_it_out_in_the_tooltip` replaces the test of the commit icon. It failed first. `every_kit_icon_that_rad_names_loads` failed until the new icons were added to `ExtraIcons`. Manual check #244 passed on 2026-12-15 in a sandbox RAD Test copy, in a light and in a dark theme.
- The final review found that the two bracket labels got the element id of the name label, because `ui::tab_label` made all three at one place in the code. A debug build panics on that while an accessibility client is connected. `ui::tab_label` now gives each label the place of its caller (`#[track_caller]`). The test `every_label_helper_gives_the_label_the_id_of_its_caller` failed first.
- Design and plan: `docs/superpowers/specs/2026-12-10-snapshot-tab-icons-design.md` and `docs/superpowers/plans/2026-12-10-snapshot-tab-icons.md`.

## Reordering tabs in Browse and Terminal (2026-12-10)

- The owner asked to "logically reorder files and terminals". The tabs of Browse and the session tabs of the Terminal view now move with the mouse and with the keyboard, as in VS Code and Zed.
- A drag of a tab onto another tab puts it in the place of that tab: after it when it moves right, before it when it moves left, as in Zed. While you drag, the tab under the mouse has the theme's drop background and a 2 px line on the side where the tab will land. The owner picked this mark. A drop on the empty part of the bar moves the tab to the end. The dropped tab shows. The box that follows the mouse is `ui::drag_preview`, which the Projects bar now uses too.
- ⌥⇧⌘[ and ⌥⇧⌘] (Navigate → Move Tab Left and Move Tab Right, and Terminal → Move Session Left and Move Session Right) move the shown tab one place and stop at the ends. ⇧⌘[ and ⇧⌘] already step through the tabs, so ⌥ added to them moves the tab. Neither RAD nor the UI kit binds these keys, and in the Terminal view the binding gets them before the terminal program.
- A moved preview tab is kept, as in VS Code and Zed. Browse saves the new order with the other tabs.
- In the Terminal view, a split tab moves with its two halves. The New Session tab stays last: it does not move, and a drop on it moves the dragged tab to the end. The order lasts while RAD runs, as the sessions do.
- Tests: `the_active_tab_stays_on_its_tab_when_a_tab_moves`, `a_move_out_of_range_or_onto_itself_changes_nothing`, `a_moved_preview_tab_is_kept_and_the_other_tabs_keep_their_flag`, `a_session_tab_takes_the_place_of_the_tab_it_is_dropped_on`, `a_split_tab_moves_with_its_second_half`, `the_sessions_of_other_projects_keep_their_order`, `no_move_onto_itself_a_second_half_or_a_missing_session` and `the_keys_move_a_session_tab_to_its_neighbor_but_not_past_the_ends` are new. `each_shortcut_reaches_its_action`, `the_navigate_menu_locates_the_open_file_in_the_project_tree` and `the_terminal_menu_opens_agent_settings` now also check the keys and the menu items. They failed first. Manual check #245 passed in part in a sandbox run on 2026-12-10. On 2026-12-15, ⌥⇧⌘[ and ⌥⇧⌘] pressed as keys passed in Browse and with a terminal focused, and a double click on a kept tab showed it. Later on 2026-12-15, in a background run with events sent to the RAD Test process, the keys on a half-hidden tab and a double click on the preview tab passed in a light and in a dark theme, so the check passed in full.
- The final review found that a drop on the dragged tab itself showed nothing. A press that moves more than 2 px starts a drag, so a click that moved a little inside the tab no longer showed it, and a drag that started on × left the focus on ×. The design said that such a drop changes nothing; it now keeps the order and shows the tab, as a click does. The tests `a_drop_on_the_dragged_tab_itself_shows_it_as_a_click_does` and `a_drop_on_the_dragged_session_tab_itself_shows_it_as_a_click_does` failed first.
- Design and plan: `docs/superpowers/specs/2026-12-10-tab-reordering-design.md` and `docs/superpowers/plans/2026-12-10-tab-reordering.md`.

## Results as popups (2026-12-11)

- The owner asked that the result of Commit, "Committed N files (…).", show as a popup like the results of the other actions, with the green check or the red cross. The owner also asked which other inline messages should be popups.
- Stage and Commit that work show a note with a green check that names the worktree, as Pull and Push do. Stage, Commit, Generate and Use the last commit's message that fail open the dialog of a failed Git action: a red cross before the title, and the whole output, scrolled to its end. A popup closes by itself after a few seconds, which is too soon for a hook's output. Nothing shows under the Stage and Commit buttons any more, so the result no longer waits there for the worktree to show again.
- A Terminal session that cannot start shows a note with a red cross, in place of the red line with Dismiss under the project's tabs.
- The other inline messages stay, because they show a state that lasts: the save error inside Language Settings and Agent Settings, "No results." in the references panel, "Could not load the diff", the commit details that could not be read, the branch list while it loads, the missing project folder and the language server's state.
- Tests: `a_finished_action_names_its_worktree`, and `every_popup_shows_a_green_check_or_a_red_cross` checks the new notes. The tests of the cut texts (`first_lines`, `last_lines`) and of the Terminal's error line went with the code. Manual check #246 passed in the light and the dark theme in a sandbox run on 2026-12-11; older checks #69, #70, #71, #73 and #202 have outdated-text notes.
- Check #246 showed that after a Commit stopped Generate, the script ran on until it ended, up to 2 minutes, and RAD threw its result away. With a Codex script, that is a model call for nothing. Now the Generate task holds a `StopOnDrop` guard. When the Commit drops the task, the guard sets a flag, and `wait_group` stops the script's process group at once. The test `a_dropped_stop_guard_stops_the_command_and_its_group` failed first. Manual check #247 passed in a sandbox run on 2026-12-11.
- Design and plan: `docs/superpowers/specs/2026-12-11-result-popups-design.md` and `docs/superpowers/plans/2026-12-11-result-popups.md`.

## Collapsible groups in Review (2026-12-11)

- The owner asked for a quick way to collapse a group of Review's list, such as Staged. The state does not have to last after a restart.
- A click on a group's row collapses or expands it, as a click on a folder's row does. The row has a chevron after its checkbox, as folder rows have. A click on the checkbox only checks or unchecks the group's files.
- The state is kept in memory with the collapsed folders. The key of a whole group is `GROUP`, the root of its tree. `change_tree` leaves out all of a collapsed group, so ↓ and ↑ skip its files. The note about changes that are not listed hides with the group.
- Test: `a_collapsed_group_hides_all_its_rows` failed first. Manual check #248 passed in a sandbox run on 2026-12-11.

## Discard and the list menu in Review (2026-12-11)

- The owner chose "Discard + menu" from a list of UX ideas after a look at Tower, Zed and IntelliJ. Design: `docs/superpowers/specs/2026-12-11-review-discard-menu-design.md`; plan: `docs/superpowers/plans/2026-12-11-review-discard-menu.md`.
- A right-click on a file, folder or group row of Review's list opens a native menu: Open in Browse, Unstage, Discard Changes, Discard, Add to .gitignore, Copy Path and Reveal in Finder, as fits the row. File rows had only Copy Path and Open in Browse.
- Discard works per group: Unstaged goes back to the index (`git restore --worktree`), Untracked is deleted with the folders this empties. `discard::discard` first reads every path for Undo; folders and more than 64 MB refuse the whole discard. The note's Undo holds the content in memory; `Undo::put_back` puts back only the files that are still as the discard left them.
- Unstage is `git reset` (`git restore --staged` needs HEAD). Add to .gitignore writes an escaped `/path` line.
- Stage, Commit and the new actions share `run_write`, one write at a time; Review's results share `report`.
- Tests: `unstage_takes_files_out_of_the_index_and_keeps_them_on_disk`, six `discard::` tests, `ignore_adds_a_line_that_ignores_exactly_the_file` and `discard_and_unstage_take_the_paths_git_needs` failed first. Manual check #249 passed in the light and the dark theme in a sandbox run on 2026-12-11.
- The final review found that Undo stopped at the first file it could not write and dropped the rest. Now Undo goes on, names such files, and a new note keeps their Undo. A state that Undo cannot read never counts as unchanged, and Discard refuses a FIFO or another path that is not a file or a symlink instead of waiting on it. Tests: `undo_goes_on_after_a_file_that_cannot_be_put_back_and_keeps_it_for_another_undo`, `undo_leaves_a_path_that_it_cannot_read_as_it_is` and `discard_refuses_what_is_not_a_file_or_a_symlink_at_once` failed first.

## Trim the spaces at the end of edited lines (2026-12-14)

- The owner asked how hard it is to trim the spaces at the end of edited lines without Git, as IntelliJ does on save. Design: `docs/superpowers/specs/2026-12-14-trim-edited-lines-design.md`; plan: `docs/superpowers/plans/2026-12-14-trim-edited-lines.md`.
- Each save in Browse removes the spaces and tabs at the end of the lines that differ from `Tab::loaded`: the text that the tab last took from its file (`show_text`). RAD's own saves do not change it, so a line that an earlier save kept still counts. Enter copies the line's indent, so empty lines with an indent were the main source of such spaces.
- The caret's line keeps its spaces while editing goes on (⌘S, the editor's Blur, ▶). ⌘E, View, closing the tab, the project or the window, and quit remove them too. So `save_tab` also writes when a trim is due without unsaved changes, and `save_all` takes every tab in edit mode.
- `document::spaces_to_trim` finds the edited lines with a `similar` line diff. When the diff takes 100 ms or more, nothing is trimmed. Markdown keeps two or more spaces after text, diff files keep all spaces, and a CRLF line end keeps its `\r`.
- The editor gets the trimmed text through `replace_all`: one undo step. RAD puts back the selection and the scroll position; with more than one caret, one stays. `save_tab` marks the tab dirty before it writes, because the trim's Change event comes after the save; without that, the save's reload would clear the undo history and move `loaded`.
- A tab without unsaved changes writes only for a trim, and only while its file holds the text that RAD last read or wrote (`document::file_holds`). RAD's copy can be late: by the watcher's 250 ms, or for good for a file outside the project folder that Review opened. The final review found this.
- Limit: when a change on disk reloads a tab while its caret's line kept its spaces, that line is part of the loaded text from then on, so it keeps them.
- `"trim_edited_lines": true` in `config.json` (the global `TrimEditedLines`).
- Tests: `only_new_and_changed_lines_lose_their_end_spaces`, `the_line_of_keep_is_not_cut`, `crlf_line_ends_and_text_before_the_spaces_stay`, `markdown_keeps_two_or_more_spaces_after_text`, `diff_files_are_not_cut`, `offsets_move_back_by_the_cut_bytes_before_them`, `trim_edited_lines_is_on_unless_the_file_says_false` and `the_file_holds_the_text_until_another_program_changes_it` failed first. Manual checks #250 and #251 passed on 2026-12-15 in a sandbox RAD Test copy. #250 showed the known gap again: in a CRLF file, a line made with Return ends in LF.

## Replace in File and the trim option in the Edit menu (2026-12-14)

- The owner asked for Replace in a file and for a menu option for the trim of edited lines. Design: `docs/superpowers/specs/2026-12-14-replace-and-trim-toggle-design.md`; plan: `docs/superpowers/plans/2026-12-14-replace-and-trim-toggle.md`.
- Replace in File (⌥⌘F, `ReplaceInFile`) uses the editor engine's own Replace row, through `open_search(true)`. The engine binds ⌘⇧F to it, but RAD binds ⌘⇧F to Find in Project. Find and Replace share `BrowseView::open_find_bar`. A tab in view mode goes to edit mode first (`toggle_edit`). The editor takes edit mode's `readonly(false)` only when it renders next, and the engine opens the Replace row only in a writable editor, so `open_find_bar` makes the editor writable first.
- A replace from the find bar changes the text while the editor does not have the focus, so no Blur saves it. The editor's Change event now saves the tab at once when the editor does not have the focus. The final review found this; it has no unit test, and #252 checks the file on disk.
- Edit → Trim Trailing Spaces on Save (`ToggleTrimEditedLines`) is a checked item of `edit_menu`. A click writes `trim_edited_lines` with `config::update_trim_edited_lines` and calls `use_trim_edited_lines`, which sets the global and builds the menus again. `reload_config` calls it when a hand edit changed the value.
- Tests: `saving_the_trim_setting_keeps_the_rest_of_the_file`, `the_edit_menu_has_replace_after_find_and_the_trim_option_last` and `the_trim_option_is_checked_only_while_it_is_on` failed first. Manual checks #252 and #253 passed on 2026-12-15 in a sandbox RAD Test copy. #252 also showed that a Replace All that is clicked while the text has the focus is saved when the text loses the focus, as typed text is, and not at once. The owner chose to keep this and to correct `setup.md`, which now names both cases.

## New app icon (2026-12-14)

- The owner's new artwork, "Tangerine Tri-Loop" (an orange mark of three loops on a cream rounded square), replaces the RAD letters. The downloaded PNG had a flat grey background and no see-through margin, so the grey around the square was cut away by its color, with a soft edge (a one-off step). The result is `assets/rad-icon.png`.
- `scripts/make-icon.swift` and `iconutil` built `assets/AppIcon.icns` from it; the script did not change. `assets/icons/app-icon.png` (192 px, the About dialog), `site/icon.png` (512 px) and `site/favicon.png` (64 px) are copies of it.
- The site's pink, orange and teal, the colors of the old icon's letters, became one accent: the icon's tangerine, `#e1601f`, and `#e67841` in dark mode. It colors the tagline, the warning row, the selected view tab, the ✓ marks of the install section and the feature cards.
- The icon's cream square nearly matches the light page's cream background, so the site's hero icon has a thin edge and a soft shadow (two `drop-shadow` filters). In dark mode the shadow does not show, and the square stands out by itself.

## Language server switch per project (2026-12-14)

- The owner asked for configuration per project, first a switch that turns a project's language server off: on the owner's laptop, one project's server took the CPU. Design: `docs/superpowers/specs/2026-12-14-project-language-server-switch-design.md`; plan: `docs/superpowers/plans/2026-12-14-project-language-server-switch.md`.
- `Project::language_server` (on by default) is saved in `projects.json` as `"language_server": false` only while it is off. `projects.json` is in the config folder of this Mac, so the switch does not go to other computers.
- With the switch off, `LanguageManager::build_key_for` gives no server key but the note `SERVER_OFF`. `attach_doc` remembers the note per document (`DocInfo::off`), and `status_for` gives `LanguageStatus::Off`, which Browse's bar shows as "<server> off". Go to Definition and Find References get the same note.
- A file is served by the innermost open project that holds it (`ProjectStore::serving_project`), not the first one opened, and in every view: its switch decides, and its folder and build root give the server. Only a file outside every open project, such as a standard library source, goes by the project of the view. The final review found that the server of an inner project that was off started again for the outer project. Check #256 then found that Go to Definition in the outer project's view took the outer project's switch, while the bar took the inner one's: with the outer project off and the inner one on, the bar said "ready" and Go to Definition said that the server was off.
- A flip calls `reconfigure_project`, as Set Build Root does: it stops the project's servers, forgets the dependency sources of the stopped servers, and attaches the open documents again.
- The project's right-click menu in the Projects bar and Language → Language Server (`ToggleLanguageServer`) flip the switch. The menu bar is the same for every window, so the front window puts its selected project's switch into the `LanguageServerMark` global: when it becomes active, when its selection changes, and after a flip.
- Tests: `a_project_with_the_language_server_off_keeps_it`, `a_project_with_the_language_server_on_is_saved_without_the_switch`, `the_bar_says_when_the_language_server_is_off`, `the_language_menu_has_the_switch_before_restart` and `the_language_server_item_is_checked_only_while_the_server_is_on` and `a_file_belongs_to_the_innermost_open_project_that_holds_it` and `the_innermost_open_project_serves_a_file_in_every_view` failed first. Manual checks #254 to #256 passed in a sandbox RAD Test copy on 2026-12-14, #256 after the fix above.

## Language server switch: no restarts of other servers (2026-12-14)

- A flip of the switch, and Set Build Root, stopped every server whose build root was inside or around the project's folder. RAD then started the servers of the other projects again at once, and they indexed again, which costs the CPU that the switch must save. Seen in check #256: turning `w` on restarted the server of `w/gart`. Now `servers_to_stop` keeps a server that another open project uses: its build root is in that project's folder, or an open file of that project uses it. Restart Language Server and Reimport Project still act on every server around the project.
- A Go to Definition or Find References reply that came after Off remembered its stopped server as the owner of the target file. When the target opened, RAD started that server again. Now `remember_owners` keeps an owner only while its server runs.
- Tests: `a_project_change_stops_only_the_servers_no_other_open_project_uses` and `a_reply_that_comes_after_its_server_stopped_remembers_no_owner` failed first. Manual check #257 passed on 2026-12-15 in a sandbox RAD Test copy: a flip of `w` or of `w/gart` stopped and started only its own rust-analyzer, and the other server kept its process id and its "ready" bar.

## Branch list: menu, Delete Branch and a branch's changes (2026-12-15)

- The owner asked for a right-click menu in the branch list with an item that deletes a branch, and for a click that shows the branch on the left in place of the jump to the Tree, so that the owner moves between the branch list and the Tree when they choose. The owner chose "Branch changes" for what a click shows. Design: `docs/superpowers/specs/2026-12-15-branch-list-menu-and-changes-design.md`; plan: `docs/superpowers/plans/2026-12-15-branch-list-menu-and-changes.md`.
- A click or Enter keeps the branch list open (`pick_branch`). The Tree gets the pick as before, and `show_branch` reads `branch::branch_changes`: the files from the merge base of the branch and Review's base to the branch's commit, without a checkout. They are rows of the new `Category::Branch` (sides Base → Branch). `ShownBranch` holds them next to `ShownCommit`; `leave_shown` (the old `leave_commit`) goes back from either. A block above the files has the branch's badge and its commits since the base, and the base button shows while a branch shows.
- The shown branch is read again when the Git folders or the base change, and on Refresh. One read runs at a time: a change during a read asks for one more after it, as the Tree does. The result of a read shows unless the base changed meanwhile (`after_read`). When the branch lists no longer have the branch, the mode's list comes back.
- `branch_diff` and `branch_changes` share `merge_base_with` and `compare`; the no-common-commit note names HEAD or the branch.
- The menu's items come from the pure `branch_items`: Checkout, Show in Tree (what a click did before), Use as Base, Copy Branch Name, Open on GitHub on origin's rows (`push::branch_url`), and Delete Branch… on local rows. Checkout and Delete Branch… are off for the checked-out branch and while a Git action runs. `CopyCommitId` became `CopyText`.
- Delete Branch…: `push::own_commits` counts the commits that no other branch, no remote's branch and no tag has (`git rev-list --count <branch> --not --exclude=<name> --branches --remotes --tags`). The dialog says how many are lost, then `RemoteAction::DeleteBranch` runs `push::delete_branch` (`git branch -D`), and the popup names the old commit. One dialog and `-D` in place of `-d` first: after a squash merge on GitHub, `-d` refuses every time. The delete runs in the worktree of the row (`run_remote_in`), also when another project is selected before the dialog closes. Origin's branches have no Delete: it would delete the branch for everyone.
- The row's right-click handler stops the event, so the list component does not mark the row: its mark would stay after the menu closes.
- Tests that failed first: `own_commits_are_the_ones_no_other_branch_or_tag_has`, `commits_that_origin_has_are_not_a_branchs_own`, `delete_branch_deletes_an_unmerged_branch_and_says_where_it_was`, `git_refuses_to_delete_the_checked_out_branch`, `a_branch_has_its_page_on_github`, `a_branch_is_compared_with_the_base_without_a_checkout`, `a_branch_that_is_gone_or_unrelated_gives_a_note`, `a_comparison_says_why_it_has_no_rows`, `a_loaded_comparison_gives_its_rows_and_its_two_commits`, `a_shown_branch_has_the_badge_of_its_kind`, `a_branch_row_names_its_branch_for_the_menu`, `a_local_branch_can_be_deleted_unless_it_is_checked_out`, `origins_branch_has_its_github_page_and_no_delete` and `the_delete_dialog_says_how_many_commits_are_lost`.
- The final review found no way to delete a wrong branch. Its findings, fixed: a finished read of the shown branch was dropped when one more was asked for, so a long rebase in the Terminal could keep a branch on "Reading branch…" (`a_finished_read_of_a_branch_shows_unless_the_base_changed` failed first); `own_commits` failed in a repository with a file at the ref's path, such as `refs/heads/feature/x`, and now ends its revisions with `--` (`a_file_with_the_path_of_the_ref_does_not_stop_the_count_or_the_delete` failed first); check #260 did not try the delete with another project selected. `git_refuses_to_delete_a_branch_that_another_worktree_has_checked_out` pins what Git does there; it passed at once.
- Manual checks #258 and #260 passed, and #259 passed in part, in a sandbox RAD Test copy built from the working tree (2026-12-15), in the light and in the dark theme. They found no defect. Not run in #259: Copy Branch Name with the paste, and the click on Open on GitHub. The run does not write the owner's clipboard or open the owner's browser; both items show in the menu. While the Delete Branch dialog is open, the selection cannot change: ⇧⌘P does nothing, View → Select Project… is off, and a click on another project does nothing. So the delete can meet another selected project only between the click on the menu item and the dialog.
- After the GUI run the owner chose to keep the popup open when the delete loses commits: its id is the way back to them. `RemoteAction::DeleteBranch` now carries the count from the dialog (`own`), and `keeps_popup` turns the popup's autohide off for a count above zero, so it closes with its ✕, as Discard's note with Undo stays. A delete that loses nothing hides after 5 seconds as before. `the_popup_of_a_delete_stays_when_commits_are_lost` failed first. The rule test `every_popup_shows_a_green_check_or_a_red_cross` caught a first form that built the note in a variable. Manual check #261 passed in a second sandbox run on 2026-12-15: the popup stayed for 9 minutes, the popup of a delete that loses nothing showed in front of it and hid, the ✕ closed it, and a failed delete left no popup. Two lasting popups stay together, the newest in front, and spread out under the mouse. The check's text said that the second popup shows under the first; it shows in front, and the text now says so. No defect found. The lasting popup sits over the Branches and Tree buttons until it is closed, as every popup does for 5 seconds.

## Projects bar: no line for a folder without Git (2026-12-15)

- The owner found "not a Git folder" long and repetitive under each such project. Of three ways (nothing, the short text "no Git", a Git folder icon), the owner chose nothing.
- The row of an open project gets its second line from the pure `status_line`. A folder without Git has none: the row keeps its height, and the name sits in the middle. "missing folder", a failed read of the Git state and "…" during the read stay as before, so a Git project is the one with a Git line.
- Tests: `a_folder_without_git_has_no_status_line`, `a_missing_folder_is_an_error_also_without_git` and `the_other_states_keep_their_line` failed first (no `status_line`). Manual check #262 passed on 2026-12-15, in a light and in a dark theme. A look-only background run showed no second line, the name in the middle, rows of one height, and "missing folder" still in red. A second run, after the owner said they were away, showed the hover, a click that selects, and the session count: the count sits on the line of the name, so it is in the middle of a row without Git.

## Review's list: no sides on a group's row (2026-12-15)

- The owner found the sides after a group's name, such as "Empty → Working file" next to Untracked, not needed. Asked where to remove them, the owner chose the list only.
- The row of a group in Review's list now ends after its name and count. The line above the diff still names the sides, and so does the label of a picked line, such as "HEAD line 5". `Category::sides` stays for these two and for the pictures.
- No test covers how the row looks: RAD's tests have no GPUI window. `docs/setup.md` now says that the line above a diff names the sides of the group Branch. Manual check #263 passed on 2026-12-15, in a light and in a dark theme. A look-only background run showed the rows of Staged, Unstaged, Untracked and Branch commits with no sides. A second run, after the owner said they were away, showed the row of the group Branch with no sides, and the sides in the line above the diff for all five groups.

## Branch list: HEAD on the checked-out branch and a double click (2026-12-16)

- The owner asked for a double click on a row of the branch list that opens the branch in the Tree, as Show in Tree does. `show_in_tree` is what the menu item did; the double click calls it too. The first click of the two picks the row as before, so the left shows the branch's files. The second click stops at the row, because the list would pick it again.
- The owner asked to drop the words "and local branches" from the first row, and whether HEAD belongs next to the branches. With HEAD alone as its name, the row looked like a copy of the checked-out branch. The owner chose to put the HEAD pill on the checked-out branch, before its name, as the Tree does on commits (`PickRow.checked_out` replaces `pill`).
- The first row, and the Tree's line while it shows that graph, now say All local branches. The row has no age or subject, because it is no branch. The graph is the same: HEAD and the local branches. With a detached HEAD, no row has the pill.
- `the_picker_lists_all_local_branches_then_each_then_origins`, `the_head_pill_is_on_the_checked_out_branch` and `a_pick_is_named_as_the_line_shows_it` failed first. No test covers the double click or the look of the pills: RAD's tests have no GPUI window. Manual check #264 passed in both themes. At RAD's smallest window width (720 pt) a long name beside the HEAD pill has no room, and its pill is a narrow strip.

## Branch list: collapsible groups, and × in place of the first row (2026-12-16)

- The owner saw "Local" twice in the branch list: the group's header, and under it the row All local branches. The owner chose to remove the row and asked for collapsible groups.
- The row was the only way back to the graph of HEAD and the local branches after a pick. The owner chose a × on the line at the top of the panel, just after the branch's name. It does what the row did, with the list or the Tree in the panel.
- A click on Local or Origin collapses the group or opens it. The kit draws no header for a group without rows, so `branch_sections` gives the name of a collapsed group to the next open group, or puts it after the last one; with both collapsed, the names are the list's empty view. A search also finds rows of collapsed groups. The window keeps the state until it closes, for all its projects; RAD does not save it.
- `BranchRows` filters its own groups now, in place of the kit's `SearchableVec`: a group whose rows do not match is left out, also when its name matches what was typed.
- `the_picker_lists_the_local_branches_then_origins`, `a_collapsed_branch_group_keeps_only_its_name`, `a_branch_search_also_finds_rows_of_a_collapsed_group`, `a_branch_group_without_rows_has_no_name` and `the_branch_rows_find_a_pick_in_its_group` failed first. No test covers the look, the clicks or the ×: RAD's tests have no GPUI window. Manual check #265 passed. It first showed that the cursor stayed on the other project's row after a project switch, so `sync_branch_list` now moves the cursor whenever the pick changes, also for the ×.
- A long branch name or commit subject pushed the check of the picked branch out of the row: the kit gives the row's text 100% of the width beside its own check, and the text shrinks only to its own width. `PickRow` now draws the check itself, on the second line at the right. So it takes no width from the names, and all ages end at the same place. Manual check #266 passed.

## The name of Claude's session on its tab (2026-12-16)

- The owner wanted the name of Claude's session on the terminal tab. Of four ways (the terminal title, Claude's session file, `claude --name`, a hook) the owner chose the title: it changes at once with `/rename`, and RAD has no file to watch.
- Claude writes a status symbol, a space and the name. `name_from_title` takes only that form, and only for sessions with Claude's icon: a shell writes the folder or the command as the title before and after Claude runs, and Ghostty gives the folder when a program clears the title. Claude Code, the title of a session without a name, gives the command's name.
- Rename in RAD wins: `TerminalSession::renamed` stops the titles, also after Start Again. A session that the user did not rename starts again with the command's name.
- The fork's shim dropped titles. Its new commit `dd64d51` keeps the last one, and `Terminal::tick` takes it. A test program ran a script with such titles in the real Ghostty, without a window: each title came once, and an empty title came as the folder.
- Claude's documentation gives the form of the title, but not what a session without a name shows; the program file does not show it either. `claudes_title_names_its_session` failed first. Manual check #267 passed with a script in place of Claude, and the owner did its last step with the real Claude.
- A name on a tab is now at most 200 points wide (`TAB_NAME_WIDTH`) and ends with "…"; the number is a label of its own, so it is never cut. The check had shown that a very long name pushes the other tabs out of view. Manual check #268 passed. It showed that `drag_preview` had no text color, so its text was black in every theme; it now has the theme's `popover_foreground`. Manual check #269 passed.

## Resize the halves of a split tab (2026-12-17)

- The owner asked to resize split terminals. Before, the halves were always equal. Now a drag of the line between them resizes them.
- The line is the kit's `resize_handle`, so it looks and acts as the dividers of Browse and Review. It lies over the edges of both terminals; GPUI draws over the native views and gets the mouse first.
- `Split::share` keeps the first half's part of the tab, 0.5 at first. The halves take it as their flex basis, so they follow the window's size in proportion. It stays with the split in other tabs and views and after Start Again, and goes when a half closes. RAD does not save it, as it does not save the sessions.
- The kit's resizable group, which the side panels use, was the other way. Its state is an entity with sizes in pixels: the unit tests of `Split` have no app to make one in, and it needs a second frame to fit a new window size.
- A double-click on the line makes the halves equal again (`set_share`), as the kit suggests for its handle. Manual check #272 passed.
- A terminal takes its new size once its native view has it, one frame after the layout (`fills`). So in a fast drag the text reflows when the pointer slows down or stops, as when the window is resized.
- Each half keeps at least 160 × 100 px (`HALF_MIN`). In a narrower half, Start Again would reach over the other half's line.
- Test: `the_line_between_the_halves_stops_before_a_half_gets_too_small` failed first; `start_again_keeps_the_half_in_its_place_and_gives_it_the_focus` now also checks the share. The layout engine that GPUI uses (`taffy`) gave the right sizes for both directions at two window sizes, in a small program outside RAD. Manual check #270 passed, except the pointer's shape over the line, which the run could not show.

## The dot of a Claude tab shows when Claude stops (2026-12-17)

- The owner wants to know when an agent is finished. The full idea, a notification, stays parked. This is a small part of it: the tab's dot changes its color when Claude stops working.
- RAD already gets Claude's titles. The symbol in the title moves while Claude works and is `✳` while Claude rests or waits for the user. `claude_title` now gives both the sign for work and the name, and `SessionState` has two more states, `Working` and `Waiting`.
- Claude's documentation does not name the symbols; public bug reports for Claude Code do. The moving ones are `◐` and `◑` since 2.1.228 and were Braille characters before. So each symbol except `✳` is a sign for work, and a new animation changes nothing in RAD.
- The title does not tell "finished" from "needs you", so the dot has one color for both. It is the theme's `warning`, as red is the theme's `danger`.
- A session waits only after Claude worked. A new session stays green until the first answer. The user can turn off the sign for work in Claude (`/plugin`); the dot then stays green, as before.
- In the bug reports, the symbol of one older version also moved while Claude asked for a permission, and Claude rests when only its background commands run. With the owner's Claude the dot also changes when Claude asks for a permission.
- Claude can also report working, waiting and done in a protocol of its own (OSC 7501). RAD's Ghostty fork does not answer it, so that way is not small.
- Test: `a_session_waits_once_claude_stops_working` failed first. Manual check #271 passed, its last step with the real Claude.

## Branch commits: a base that is behind its upstream (2026-12-17)

- The owner asked why the Tree showed two commits of others between a new branch and the base. The branch started from `origin/dev`, and the local `dev`, the base, was two commits behind it: a fetch moves only `origin/dev`. The Tree was right, but Branch commits counted the two commits and their files as the branch's own.
- `merge_base_with` now also looks at the upstream of a local base. `git merge-base <tip> <base> <upstream>` gives the newest commit that the tip shares with either of them. When that is newer than the commit shared with the local base, the comparison starts there and takes the upstream's name. So the base button, the counts and the Tree's "base" badge agree. The saved base does not change, and Update uses it as before.
- The upstream itself, picked in Branches, is still compared with the local base. This shows what a fetch brought.
- The owner can also choose `origin/dev` as the base. That gives the same list, but only for one worktree, and Update then leaves the local `dev` where it is.
- Of 13 common Git flows in test repositories, 3 are better: a branch that starts from `origin/dev`, is rebased onto it, or merges it. 9 are the same, such as commits of `dev` that are not pushed, and pull requests merged with a squash or a rebase. One is different: after a pull request is merged with a merge commit, Branch commits is empty at the next fetch, and not only when the local `dev` moves.
- Tests: `commits_of_the_bases_upstream_are_not_the_branchs_own` failed first. `a_local_base_stays_for_its_upstream_and_for_its_own_commits` fails when one of the rule's two conditions is removed. Manual check #273 passed.

## Review without staging (2026-12-17)

- The owner asked for a simpler Review without the step to stage, as in IntelliJ. IntelliJ has one list of changes by default, and its staging area is an option that is off.
- Uncommitted now has the groups Conflicts, Changes and Untracked. A file that Git tracks has one row in Changes, staged or not, and its kind, line counts and diff go from the last commit to the file on disk. Before the first commit, the empty tree stands in for the last commit.
- The Stage button, the menus' Unstage and the index side of a diff (`GitRev::Index`) are gone. With them goes the view of only what changed since the last stage. `git add` and `git restore --staged` in the Terminal still work, and Commit is as before: `git commit --only` of the checked files, as they are on disk.
- Discard Changes now goes back to the last commit, also when the change is staged, and its note has Undo. Undo writes the files back and stages nothing. An added file is added again with `git add --intent-to-add`, so that it stays in Changes.
- Two cases could lose a file. When Git shows a file as deleted but it is on disk, such as after `git rm --cached`, only the index goes back and the file stays. When a rename changes only the case of letters, both names find the same file on a Mac, and one `git restore` with both names can delete it: RAD takes the new name away first, then brings the old one back.
- A change that only the index has stays in the list with an empty diff, for example a new file that was added and then deleted. Pull and Update refuse while there is one, so it must not be hidden. Discard Changes clears it.
- The line counts no longer write `.git/index`: `count_lines` reads a private copy of the index, as the diffs do.
- Tests: `a_tracked_file_has_one_row_whether_it_is_staged_or_not`, `count_lines_counts_from_the_last_commit_to_the_disk` and the new tests of Discard failed first.
- The run of manual check #274 found that RAD read the repository again and again: after one `git add`, "refreshing…" came back about every half second for a minute. `std::fs::copy` made the private copy of the index as a clone, and macOS reports a clone as a change of the index itself, which RAD watches. So each read started the next one. RAD 31 does the same while the diff of an Unstaged file is open.
- `copy_index` now copies the bytes, which is no change of the index. The copy keeps the time of the index, because Git compares it with the times of the files: with a later time, the diff misses an edit of the same size made in the second of the `git add`. The tests `private_copies_of_the_index_are_no_changes_of_it` and `an_edit_in_the_second_of_git_add_shows` failed first.
- Manual check #274 then passed in a RAD Test copy in both themes while the owner was away.

## Choose the base from a list of branches (2026-12-17)

- The owner asked for branches to choose from in Base Branch, with the usual search. The dialog had only a text field.
- The dialog now has the list of Branches: `BranchRows` with the same search, groups and rows. The base has the check and the cursor. A click or Enter takes a branch and closes the dialog, so Cancel and Use Base are gone.
- A tag or a commit can still be the base. A typed text that is not the name of a listed branch has a last group, Tag or commit, with one row. Text with a space or with a `-` at its start has no row, because it cannot be a base.
- `main` (or `master` without a `main`) goes back to the default: RAD then saves no base for the worktree, as the empty field did.
- The kit's Command and Combobox were the other choices. Command measures every row that has a layout of its own again each time the dialog is drawn, which is much work with hundreds of branches. A Combobox in a dialog needs more clicks.
- Tests: `the_base_dialog_has_a_row_for_a_typed_tag_or_commit`, `the_base_dialog_has_its_check_on_the_saved_base_or_on_the_default_one` and `a_row_of_the_base_dialog_gives_its_name_or_goes_back_to_the_default` failed first.
- The run of manual check #275 found that the smallest window cut the list off at the bottom. The list is now at most 350 pt high, so the dialog fits. The check then passed in a RAD Test copy in both themes while the owner was away.

## New/Checkout, and Refresh under the list (2026-12-17)

- The owner asked to move Refresh to Review's left panel, opposite Commit. They also asked to rename New Branch… to New/Checkout… and to give it the list of Base Branch: pick a branch to check it out, or type a new name to create it.
- Refresh and Commit are in a bar under the message box, as high as the other bottom bars. The bar shows in every mode, so Refresh is always there, and Commit only in Uncommitted. In a list too narrow for both labels, Refresh shows only its icon.
- Base Branch and New/Checkout are one component, `BranchDialog`. Only the title, the placeholder, the row for a typed text and what a row does are different.
- In New/Checkout a listed branch is checked out, as with Checkout in the Tree. A typed name that no listed branch has gets a last group, New branch, with one row that creates it. So Enter creates a branch only when no branch matches.
- The button also says "Checking out…" while a checkout runs, from the dialog, the Tree or the branch list.
- Tests: `the_new_checkout_dialog_has_a_row_for_the_name_of_a_new_branch`, `a_row_of_the_new_checkout_dialog_checks_out_its_branch_or_creates_the_typed_one` and `the_cursor_starts_on_the_first_match_of_what_was_typed_or_on_the_pick` failed first.
- The run of manual check #276 found that Refresh, ⌘R and the title bar's button did not fetch while the Tree was closed, although the tooltip and the guide say that they do. So New/Checkout did not show a branch that was new on origin. RAD 31 has the same fault: a running fetch was part of the Tree's state. It is now part of Review's, so Refresh always fetches, and opening the Tree during a fetch does not start a second one. Closing the Tree does not fetch.
- Manual check #276 then passed in a RAD Test copy in both themes while the owner was away.

## Drag and drop of files (2026-12-18)

- The owner asked whether RAD takes a file that is dropped on a terminal, and whether a file of Browse can be dragged out of RAD. RAD did neither.
- GPUI takes file drops for the whole window and gives their paths as `ExternalPaths`. A terminal now pastes them with `ghostty_surface_text`, the call that Ghostty's app also uses for drops, and gets the focus. The paths are escaped as Ghostty's app escapes them: a backslash before `\ ()[]{}<>"'`!#$&;|*?` and tab. So a program such as Claude gets what it gets from Ghostty. RAD's `shell_quote` (single quotes) was not used for this reason.
- GPUI also hands an in-app drag to macOS when it leaves the window. A row of Browse's tree is now a `DraggedFile` drag, which macOS gets as the file itself. GPUI offers it only as a copy outside RAD: Finder copies it, and the Trash refuses it.
- Browse and a terminal do not show together in one window, so no terminal takes a `DraggedFile`. In another RAD window, the row arrives from macOS as a file, as from Finder.
- Tests: `dropped_paths_are_escaped_as_ghostty_escapes_them_with_a_space_between` and `a_file_dragged_out_of_the_window_is_the_file_itself` failed first. `shells_read_a_dropped_path_back_as_the_path` runs bash, zsh and fish on the escaped text; it failed with `$` taken out of the escaped signs, as it should.
- Manual check #277 needs a real mouse and Finder, so the owner ran it in a RAD Test copy. All their steps passed: drops of one and of two files, a drop on the other half of a split tab, a picture dropped on Claude, drags from the tree to the desktop, into a Finder window and to the Trash, a click after a drag, and a drag onto a terminal of a second window.

## Add to Git in Review (2026-12-18)

- The owner asked for a way to move an untracked file to Changes, as IntelliJ's Add to VCS does. RAD had none: Commit adds a checked untracked file itself, and `git add` in the Terminal moves it.
- The menu of an untracked file or folder now has Add to Git, and the row of Untracked has Add All to Git. They run `git add`, as Commit does (`commit::add`). `git add --intent-to-add` would leave the content out of the index, but then `git stash` fails, so RAD does not use it.
- A repository inside this one is not added, because Git would take it as a submodule that has no URL. Its item is off, and Add All leaves it out, as Discard does.
- When the open file moved to another group, Review showed "This change is no longer present". Now the selection follows the file (`selected_row`), also after `git add` or `git restore --staged` in a shell. Git gives the same diff before and after the move, so the diff keeps its place and its picked line (`same_patch`).
- The way back is `git restore --staged <file>` in the Terminal.
- Tests: `added_files_move_from_untracked_to_changes`, `only_untracked_files_have_add_to_git`, `an_open_file_stays_open_when_it_moves_to_another_group` and the changed `refresh_keeps_the_view_only_for_the_identical_patch` failed first.
- Manual check #278 passed on 2026-12-18. It showed an older bug: a repository inside this one was a folder with a row that had no name, because its path ends with `/`. That row could be checked, also with the checkbox of its group, and Commit then added the repository as a submodule that has no URL. One without commits made the whole commit fail.
- Such a repository now has one row (`split_name`) without a checkbox (`can_check`), and Commit leaves it out also when its whole group is checked. A linked worktree in the project's folder is the same case.
- Tests for it: `a_repository_inside_this_one_is_one_row`, `a_repository_inside_this_one_is_never_picked` and `a_checked_repository_inside_this_one_is_not_committed` failed first. Manual check #279 passed on 2026-12-18.

## The view of each project (2026-12-18)

- The owner asked that each project in a window keeps its view (Browse, Review or Terminal), so that a switch of the project goes to the view it had.
- Before, a window had one view for all its projects. Now `WindowState` in `projects.json` also has `views`: the view of each project that is not selected. The selected project has `ui.active_view`, as before, so an older file loads as it is, and an older RAD ignores the new key.
- Every change of the selection goes through `WindowState::select`: a click, the project chooser, Show Window in another window, opening, closing and removing a project, and Open Group. It keeps the view of the project that is left and takes the view of the new one.
- A project that is new in the window takes the view that shows, as before. A closed project keeps its view for when it opens again in that window. A removed project leaves none.
- The Terminal no longer has its own flag for "the view shows": it reads the window's view. After a change of the selection, the keyboard focus goes to the view of the project, not only in Terminal.
- Tests: `each_project_keeps_its_view_in_a_window`, `a_closed_project_opens_again_in_its_view` and `a_removed_project_leaves_no_view` failed first. Manual check #280 passed on 2026-12-18.
- The owner then asked that Review also keeps its open file for each project. Since 2026-11-29 an open diff closed when a project of another worktree was selected, and a shown commit or branch of the Tree went away.
- `Shown` in `review/view.rs` has what Review shows of a worktree: the open file with its diff, picked line and zoom, the place in the list, and the commit or branch. `sync_shown` runs when the selected project or the list of worktrees changes: it puts the old one into `WorktreeReview::kept` and takes the one of the new worktree. Each has its own `DiffState`, because the kit keeps the place and the picked line there.
- A worktree that shows again looks for its open file in its present rows and reads the patch again. The same patch keeps its place, and a file that is gone says so. A branch is read again. A commit that was still being read goes.
- The mode is for the whole window, so a change of the mode drops the kept files of all its projects, and a new base those of its worktree. With the Tree closed, a kept commit or branch does not come back. Nothing of this is in `projects.json`.
- Tests: `the_open_file_of_a_commit_is_one_of_its_rows`, `only_the_rows_of_a_commit_or_a_branch_are_read_apart_from_the_status` and `a_worktree_shows_its_commit_again_while_the_tree_is_open` failed first.
- The first run of manual check #281 found two defects. A click on a project cleared the picked line before the project was left, because the kit clears a selection on every press outside it. Now the Projects bar, the title bar and the project chooser's menu keep it (`keep_text_selection`), as the buttons over the diff already did. The other one is older: when the open file changed on disk, the diff dropped its picked line, but the line over the diff still named it. Now both go. After the fixes, all steps of #281 passed on 2026-12-18.

## Move to Trash in Browse (2026-12-18)

- The owner asked for a Delete item in the right-click menu of the files and folders in Browse. It was built on 2026-12-10 on a branch that waited for its manual check. On 2026-12-18 the owner asked to finish it, and it came onto the main branch of that day.
- The file tree's right-click menu now ends with Move to Trash, after a line, for files and folders. It asks first: “Move “name” to the Trash?”, with Move to Trash and Cancel. For a folder, the dialog says that everything in it goes to the Trash too.
- RAD moves the item with `-[NSFileManager trashItemAtURL:resultingItemURL:error:]`, through `objc2`. This needs no new crate and no permission prompt. Finder's own way (AppleScript) gives Put Back for sure, but macOS then asks to let RAD control Finder. The owner chose the Trash over a delete for good, and a dialog over no dialog.
- After the move, the tabs of the file, or of the files in the folder, close. Git snapshot tabs stay. The tree and Review update from the file watcher. When macOS cannot move the item, a popup with the red cross says why, and nothing changes. A link moves as a link, so the folder that it points to stays.
- On a compact row such as `src/main/java`, the menu and a drag are now for the last folder, `java` (`Row::target`), and the dialog names it. Before, Copy Path, Reveal in Finder and a drag used the first folder, `src`. For Move to Trash that would take files that the tree does not show, such as hidden files in `src` or `src/main`.
- The reason of macOS goes through `platform::ns_text`, which the links in the terminal also use. It takes a missing string, so a failed move without a reason does not crash RAD.
- Manual check #242 ran on a small disk image, so nothing went to the owner's Trash. That volume's Trash had a Put Back record for each item, with its folder and its name, so Finder should offer Put Back. Nobody tried it in Finder yet.
- The check found one defect: the popup for a refused move named the file twice (“Could not move file.txt to the Trash: “file.txt” couldn’t be moved to the trash because…”). RAD now uses macOS's short reason (`localizedFailureReason`): “Could not move file.txt to the Trash: You don’t have permission.”
- Tests: `a_compact_row_stands_for_its_last_folder`, `move_to_trash_gives_the_reason_of_macos`, `a_missing_string_of_macos_has_no_text`, `the_trash_question_names_the_file_or_folder` and `only_the_tabs_of_the_trashed_path_close` are new. The platform test only tries a path that does not exist, so tests put nothing in the Trash. Manual check #242 passed in the light and the dark theme, except Put Back in Finder.

## Hex colors in Browse and Review (2026-12-18)

- The owner asked for hex colors such as `0xFFAE34` and `0xFFFFAE34` to show in their color. Browse's editor and Review's diff now draw each one on its own color, with black or white text on top, and View → Show Hex Colors turns it off and on.
- The rule is one pattern (`app::hex_colors`): `#` or `0x` with exactly 6 or 8 hex digits, with no letter, digit or `_` before the `0x` or after the digits. The first idea colored a `0x` number only near a word such as `Color` or `rgb`, because most 8-digit numbers in code are not colors. The owner wanted it simple: each number that matches gets its color.
- With 8 digits, the transparency comes first after `0x` (`0xAARRGGBB`) and last after `#` (`#RRGGBBAA`). RAD leaves it out. A number such as `0x00000001` would otherwise be white text on nothing.
- In Browse, the colors are decorations of the editor: a fill (`RangeDecoration`) and the color of the text (`TextDecoration`). They move with the text. The kit also has a provider for colors (`DocumentColorProvider`), but it paints over the selection and the matches of Find in File, so a selected color would not look selected.
- In Review, `diff_colors` reads the patch, and gives the kit's diff a span for each color on the old and the new side. It runs with the parser, off the UI thread.
- The kit's diff draws the selection in place of a color, but keeps the white or black text of the number. The first run of #282 showed white digits on the pale blue selection, which were hard to read. So `diff_highlights` leaves out the numbers in the selected text. The kit gives the selected text but not its place, so an equal number in another place of the diff is plain too. A picked line (a click on its number) keeps its colors: the kit draws them over its fill.
- The editor needs longer for a color the farther right it is in its line, because the text system counts the letters from the start of the line. So only colors that start in the first 1,000 bytes of a line show. A text or a diff shows at most 10,000.
- `"show_hex_colors": true` in `config.json` (the global `ShowHexColors`). Each window observes it.
- Tests: `a_hash_or_0x_with_six_digits_is_a_color`, `eight_digits_have_the_transparency_first_after_0x_and_last_after_a_hash`, `other_numbers_and_words_are_not_colors`, `a_color_far_to_the_right_in_a_line_stays_plain`, `the_text_is_white_on_dark_colors_and_black_on_light_ones`, `a_diff_has_the_colors_of_its_lines_on_their_sides`, `each_file_of_a_diff_has_its_own_colors`, `a_number_in_the_selected_text_of_a_diff_is_plain`, `hex_colors_show_unless_the_file_says_false`, `saving_the_hex_color_setting_keeps_the_rest_of_the_file` and the two tests of the View menu failed first, except the one about other numbers. Manual check #282 passed in RAD Test copies in both themes.

## Edit from Review (2026-12-18)

- The owner asked that ⌘E in Review goes to Browse, opens the file when that is possible, and turns edit mode on. Review now handles the same action as Browse (`ToggleEditMode`), so Edit → Toggle Edit Mode is on there too while a file is selected.
- ⌘E opens the file on disk, also for a row of Branch Commits or of a commit in the Tree, because only the file on disk can be edited. Open in Browse (⌘↓) still opens the snapshot that the diff compares.
- The picked line shows only when the file on disk has the same line numbers (`fits_disk`): on the right side of an uncommitted change, or on HEAD's side of a file without one. RAD does not look for the place of other lines.
- A file that still has to load goes to edit mode once its text is there (`BrowseView::edit_when_loaded`), when its tab is still the active one. Opening another file drops the request. A tab that is in edit mode already stays in it.
- The page that Review shows for a file in Conflicts now names ⌘E. It said that RAD shows conflicts read-only. This text changed after #283; #284 looked at it in the app.
- The owner chose one more item: Edit in Browse in the right-click menu of a file in Review's list, below Open in Browse. It selects the file and does what ⌘E does. `file_on_disk` says for both which rows have a file to edit, so the item is off for a deleted file and for a repository inside the project.
- Tests: `a_picked_line_fits_the_file_on_disk_only_while_both_are_the_same_file` and the ⌘E part of `each_shortcut_reaches_its_action` failed first, and so did `a_row_can_be_edited_while_its_file_is_on_disk`. Manual checks #283 and #284 (Edit in Browse and the conflict page) passed in a RAD Test copy.

## Only the changed files in Browse (2026-12-18)

- The owner asked for a filter in Browse that shows only the changes: a button next to Show, and View → Toggle Only Changed Files.
- The changed files have a `FileTree` of their own (`ProjectBrowse::changed`). `git status` fills it, not the disk. So the full tree keeps its open folders and its scroll position, and compact rows and ⌃⌘↓ ⌃⌘↑ need no other code.
- `changed_dirs` takes the files with a Git color that are on disk in the project folder. A deleted file has no row, because Browse cannot open it. A submodule and a repository inside the project are folders, so they have none either.
- The switch belongs to one project in one window, and RAD does not save it.
- A changed file shows also when Show hides its folder, so no change goes unseen.
- Locate turns the switch off for a file without a change. Go to File does not, because it is for all files.
- Tests: `changed_files_show_with_their_folders_open`, `only_changed_files_of_the_project_on_disk_show`, `the_changed_files_wait_for_git_and_can_be_none`, `a_closed_folder_of_changed_files_stays_closed_and_a_new_one_opens`, `the_file_tree_shows_only_changed_files_and_comes_back_as_it_was`, `only_changed_files_show_in_place_of_find_in_project`, `go_to_file_keeps_only_the_changed_files`, `a_file_that_the_tree_hides_can_be_located_among_the_changed_files`, `locate_shows_an_unchanged_file_among_all_files` and the test of the View menu failed first. Manual check #285 passed in a RAD Test copy.

## Codex's icon, and the name and the dot of its tab (2026-12-21)

- The owner asked for a Codex icon, and for the name of Codex's session on its tab, as a Claude tab has it.
- The icon is `assets/icons/codex.svg`, so `rad_icon("codex", …)` finds it again and no other code changed. Its shape and its colors come from the Codex icon of Lobe Icons (MIT), without the white tile of its color version. One file fits light and dark themes. The picture that RAD had before 2026-12-09 was OpenAI's app artwork, without a license to publish it. The license text is next to the icon, and `scripts/notices.py` writes its row.
- Codex writes the terminal's title too. By default it is a sign, the session's name and the project: `⠋ Fix the login | rad`. This comes from the source of Codex 0.179.0, the version on the owner's Mac; Codex 0.150 did not write the name yet. Codex names a session by itself after the first prompt, and `/rename` changes the name.
- `codex_title` takes only a title that ends with the name of the session's folder, or of a folder above it, because Codex writes the repository's folder. So a shell that shows `git log | head` as its title does not rename the tab. Codex cuts a project's name to 24 letters, with "..." at its end.
- Without a name Codex writes only the project. The tab then has the command's name, so the old name goes after `/new`.
- The owner then chose the dot too. While Codex works, the sign is a moving Braille character; when it asks the user, the title starts with "[ ! ] Action Required", and the "!" blinks. So the tab's dot follows Codex with the same `SessionState` as for Claude.
- Codex shows the sign for work also while it starts its MCP servers. So the dot of a new session can take the warning color before the first prompt. RAD cannot tell this from work, and a rule for sessions without a name could miss the end of a review that is the first command.
- Tests, each failed first: `rad_icons_are_found_by_name`, `codexs_title_names_its_session`, `codexs_title_ends_with_the_repositorys_folder_cut_at_24_letters` and `a_session_waits_once_codex_stops_working`. `only_codexs_sessions_take_codexs_title` fails without the check for Codex. Manual check #286 passed on 2026-12-21 in a RAD Test copy, in both themes. The owner tried the real Codex there, and it worked.

## The Terminal view without a top row (2026-12-21)

- The ▷ buttons in the Terminal view's top row were too noisy for the owner, who thought of one ▷ New… in their place. The + beside the tabs already opens the New Session page, which has the same buttons and the past sessions. From a drawing of three versions, the owner chose the one without a top row.
- The tabs are now at the top of the Terminal view. Split Right and Split Down are icons at the right end of the tabs, with their old tooltips, and grey where they do nothing. Rename stays on a double-click on the tab and in the tab's right-click menu. This replaces the top row of 2026-12-09.
- A new session takes two clicks from another session: +, then its button on the page. The terminal is 29 pt higher.
- `render_top_row` and `rename_target`, with its test, are gone. No new unit test: only the layout changed. Manual check #287 passed in RAD Test copies, in both themes.
- Not changed: the site's two Terminal pictures still show the top row.

## GPUI Kit 1.1.0 (2026-12-21)

- The owner asked for the update of GPUI Kit, from 0.11.0 to 1.1.0. It uses the official `gpui` 0.3.0, not the snapshot `gpui-pre` 0.3.14, and it needs Rust 1.100.
- The library now does some things in another way. RAD's code changed so that these stay as they were:
  - Terminal: a native view takes the mouse input from what is over it, unless that blocks the mouse. Such a layer hears only the press, no moves and no scrolling. So the terminal's layer for the mouse now blocks it (`occlude`).
  - Questions: a dialog now focuses its first button, Cancel, and Enter takes the focused button. `confirm` focuses its OK button. Delete Branch and Force Push now use `confirm` too.
  - Agent Settings and Language Settings: a focused check box or button takes Enter for itself, so Enter has a key binding there (`SETTINGS_CONTEXT`) that saves.
  - About: the text has the focus, not the link, so Enter closes the dialog and does not open the website.
  - Selected text: the library no longer limits `selection.background` to 30% opacity. The two built-in themes give that opacity now. A user's own theme needs it too.
- `open_window` now returns a task. RAD registers the window while it opens, and forgets it when it cannot open.
- One thing is different now: when an editor becomes read-only, the library clears its undo history. So after ⌘E, and ⌘E again, ⌘Z has nothing to undo. The library has no option for it. ⌘S in edit mode keeps the history. GPUI Kit 1.2.0 keeps the history (see its section).
- What looks different: an empty check box has a darker border, because the library now draws it with `muted_foreground`. There is no theme value for the border alone; the owner keeps the darker border. The main button of a question, and the first check box of Agent Settings, show a focus ring. The focus ring of a text field in a dialog is no longer cut off at the top. Force Push and Delete Branch have two wide buttons, as RAD's other questions.
- The comments and docs called the terminal's native view gpui-fast's. It is GPUI's own; RAD's macOS build has no gpui-fast.
- Not used: `gpui_kit::test` can test views, dialogs and keys without a window on the screen. It needs more crates.
- Tests: `selected_text_shows_in_the_editor_the_panels_and_the_commits_details` and `each_shortcut_reaches_its_action` failed first. The focus of the dialogs and the terminal's mouse have no unit test. Manual check #288 passed in RAD Test copies in both themes. The owner did the drop of a file from Finder on the terminal by hand, in a RAD Test copy of the build for release 37.
- At each start the library writes one warning about the font `gpui-kit-font-that-is-not-installed`. It is a probe of the library (`theme/mono_font.rs`), not a problem in RAD.

## Long notes in Language Settings (2026-12-21)

- Found in the run of #288, and also in RAD 36: with a long path in the note "Automatic: …", the row "Java runtime for JDT LS" was wider than the dialog. Its field started further to the left than the others, and its Choose… button was cut off.
- GPUI takes the whole length of a text, without line breaks, as the smallest width of a flex item. So the column with the field and the note grew. It now has `min_w_0`, and the note wraps. All rows of the dialog use this column.
- No new unit test: only the layout changed. Manual check #289 passed in RAD Test copies, in both themes.

## Tests of the window and its dialogs (2026-12-21)

- The owner asked for the first UI tests in `cargo test`, with GPUI Kit's test mode (`gpui_kit::test`). A test opens RAD's own window, presses keys, and reads which control has the focus and where the controls are. Nothing shows on the screen.
- Three things from #288 and #289 that had only a manual check: `enter_takes_the_main_button_of_a_question_and_esc_takes_none`, `enter_on_a_check_box_saves_agent_settings` and `a_long_note_keeps_the_choose_buttons_in_line`. Each test failed when its fix was taken out of the code.
- `open_rad` in the tests of `src/app/mod.rs` opens the window with its config and its data in a temporary folder. For this, `main` now gives `Projects::load` and `LanguageManager::new` their folders, and it starts the login shell (`read_login_env`). So a test never touches the user's folders and never starts the shell. It does not call `app::init`, which also adds the macOS key monitor for the double Shift.
- The tests need 14 more crates. The app does not get them: `cargo tree -e normal,build` is the same as before. `Cargo.lock` has 49 new packages, because cargo also writes down crates behind features that are off: it downloads 29 that it never compiles, and 6 are only for Windows or Linux.
- `scripts/notices.py` now takes the crates from `cargo tree`. `cargo metadata` puts the features of the tests and of the app together, so it would list all 49 as crates of the app. `THIRD_PARTY_NOTICES.md` now has 730 crates, not 837: 107 that RAD compiles on no platform are gone. All crates of the release build are in it.
- A test cannot see real fonts, colors, macOS menus, Finder or the terminal's native view. These stay manual checks.

## The microphone in a terminal (2026-12-23)

- The owner asked how a program in a terminal can use the microphone. macOS asks for it as the app that started the program. For a terminal of RAD this is RAD: neither RAD nor the terminal library gives this role away. macOS asks only when the app's Info.plist has `NSMicrophoneUsageDescription` and, with the hardened runtime, when the app's signature has the entitlement `com.apple.security.device.audio-input`. RAD 37 had neither. So macOS refused without a question, and RAD was not in System Settings → Privacy & Security → Microphone. There was no setting to turn on.
- `scripts/package-app.sh` now writes the text "A program in a RAD terminal wants to use the microphone." `scripts/sign-and-notarize.sh` writes the entitlements file in its temporary folder and signs with it. A local build has no hardened runtime, so the text is enough for it.
- No unit test: only the scripts changed. Checked: both scripts pass `sh -n`. A new `dist/RAD.app` has the text (`plutil -lint`, `plutil -extract`) and passes `codesign --verify --strict`. A copy signed ad hoc with `--options runtime` and the script's entitlements file passes `codesign --verify --strict`, and `codesign -d --entitlements -` shows the entitlement. Manual check #290 passed: the owner ran it in a RAD Test copy signed ad hoc with the hardened runtime and the entitlement. The Developer ID signature of a release is not checked yet.

## Five small additions (2026-12-23)

- The owner asked for these from a list of small additions.
- Browse's tabs have a right-click menu: Close Tab, Close Other Tabs and Close All Tabs. They close from the last tab, each after its changes are saved, as ⌘W does; a tab that cannot save stays. The kept tab becomes the active one.
- Browse's file tree has New File… and New Folder… at the top of a row's menu, and the empty part under the rows has them for the project folder. `tree::create_entry` makes the file or folder, and the folders that a name with `/` needs; it refuses an empty part, `.`, `..` and a name that exists. The dialog's title names the folder. A new file opens in edit mode; the tree reads its folders again at once, without the file watcher. `name_dialog` now gives its callback the window, and its title can be any text.
- View → Soft Wrap: `soft_wrap` in `config.json` (default `false`), the `SoftWrap` global, and `set_soft_wrap` on every open editor when it changes. The ▶ strip of a justfile asks the editor for the place of each recipe line (`range_to_bounds`), and hex colors are range decorations, so both follow wrapped lines.
- Open in Terminal, in the file tree's menus: a new session with a shell in the row's folder (for a file, its folder). A session keeps its folder for Start Again. A ⌘-click on a path opens it in Browse when it is in the project, not only in the session's folder.
- Review's Amend check box: `commit::amend` runs `git commit --amend --only`, with the checked files or with none (then only the message changes). Amend fills an empty message box with the last commit's message, the button says Amend, and Amend is off on a branch with no commit. Generate still needs checked files.
- Manual checks #291–#295 passed on 2026-12-23 in a RAD Test copy. The run found two defects, fixed on the same day. A ⌘-click on a file of the project outside the session's folder opened the file in its macOS app when the project's path goes through a link, such as `/tmp`: `clicked_path` now finds the real path in the project's folder, with a test. And a tab's path tooltip covered the tab's menu: the tabs have no tooltip while a tab's menu is open (GPUI keeps the tooltip's state to itself, so only the manual check covers it).
- Tests: two UI tests with GPUI Kit's test mode (the tab menu closes the other tabs and all tabs; New File… in a row's menu makes `notes/todo.md` and opens it), `create_entry`, Soft Wrap in config.json and the View menu, and two Git tests of Amend. The UI tests stop the file watcher: GPUI's test scheduler fails a test when the watcher's thread wakes a task. Browse's tabs and tree rows are now registered for UI tests (`test_support`). Open in Terminal starts a real shell, which the test mode cannot run. Manual checks #291–#295.

## Sessions in another Claude or Codex folder (2026-12-23)

- The owner keeps the Claude sessions of some projects in another folder: direnv's `.envrc` sets `CLAUDE_CONFIG_DIR`. The New Session page read only `~/.claude`, so the newest sessions of those projects were not in the list.
- `AgentHomes` holds the two folders: `CLAUDE_CONFIG_DIR` and `CODEX_HOME`, else `~/.claude` and `~/.codex`. `AgentHomes::of_folder` gets them from the environment of a terminal in the folder. `folder_environment_command` runs the login shell with `-i`, its prompt hooks and `env -0` in the folder, and `platform::environment_of` reads the result (`resolve_login_environment` uses it too now). A NUL comes before the output of `env -0`: fish 4 prints its folder (OSC 7) without a new line, and that hid the first variable.
- The Terminal panel asks once for each project folder while RAD runs (`agent_homes`, a shared task, so lists that open at the same time ask only once). A shell that does not answer in 15 seconds gives the default folders.
- Tests: the folders that the variables give, Claude's list from another folder, and the variables that the prompt hooks of bash, zsh and fish set in a folder. A run on the owner's projects listed the missing sessions, and a project without the variable stayed on `~/.claude`.
- Manual check #296 passed on 2026-12-23, in a RAD Test copy.

## Update a branch from the branch list (2026-12-23)

- The owner asked for an item in the branch list's menu that updates a local branch without a checkout.
- A local branch that follows a remote branch has Update from origin/<name>, after Checkout. `push::update_branch` refuses the checked-out branch (Pull updates it) and a branch without a remote branch. Then it fetches the remote branch and fast-forwards the local one with `fast_forward`, which Update's base uses too now. It never merges or rebases: a branch with commits of its own while its remote branch moved on stays as it was, and a dialog says so.
- `BranchTip` has the branch's `upstream` (from `%(upstream:short)`; none when the remote is `.`), so the menu names the remote branch and the item is off without one. The action is `FastForwardBranch`, because the Git menu's Update already has the name `UpdateBranch`.
- Tests: the remote branch of each local branch, the fast-forward of a branch that is not checked out, its refusals, and the menu's items.
- Rows under Origin have no Update: the owner chose that on 2026-12-23. Their Checkout is off when the local branch of the same name is checked out.

## Switch from the branch list (2026-12-28)

- The owner asked for Switch after Checkout in the branch list's menu: stash everything, check out the branch, apply the stash; when the stash does not apply, go back and apply it there.
- `push::switch` stashes with `--include-untracked`, checks out with `switch_to`, which Checkout uses too, and pops the stash. A failed pop keeps the stash: `go_back` removes the stash's new files that the pop put back, runs `git reset --hard`, checks out the branch or the commit where RAD started, and pops there. When the checkout fails, RAD pops at once. The dialog names the files with conflicts and the new files that the branch has too.
- `git stash push --include-untracked` runs without `--literal-pathspecs` (`git::run_with_magic_pathspecs`). Git removes the new files with `git clean :/`, and with literal pathspecs `:/` matched no file, so the new files stayed.
- Switch has the menu item "Switch to <branch>", also under Origin, and is off where Checkout is. While it runs, the New/Checkout button says "Switching…".
- Tests: the changes and new files on the branch, origin's branch, no changes, a conflict with a new file that the branch has too, a detached HEAD, a branch that another worktree has, the menu's items and the button's label.
- Manual check #298 passed on 2026-12-28, in a RAD Test copy.
- Then the owner asked for a separator after Switch and for icons: Checkout has `GitBranch` (in the Tree, `Tag` for a tag, by `checkout_icon`), Switch `ArrowRightLeft`. The native menu loads them as template images, so they take the color of the text. Not run yet: #299.
- macOS 27 hides the image of a menu item in an app built with the macOS 27 SDK, unless the item sets `preferredImageVisibility` to visible. GPUI Kit 1.1.0 and 1.2.0 do not set it (`native_menu/macos.rs` calls only `setImage:`). The release is built on GitHub's `macos-15` runner (SDK 15.5), where the images stay visible; a local build (SDK 27.3) shows none. A probe showed it without the screen: `NSMenu.size` grows for a 48 × 48 item image only with SDK 15.5 or with `.visible`. To see the icons in a RAD Test copy, mark it like the release: `vtool -set-build-version macos 11.0 15.5 -replace`, then sign it again. When the release moves to a newer SDK, the icons go away until GPUI Kit sets the visibility.

## GPUI Kit 1.2.0 (2026-12-28)

- GPUI Kit 1.2.0 came out on 2026-12-28; the owner said "Do this task here" and "Yes, download them". `gpui-kit`, `gpui-component`, `gpui-base`, `gpui-component-macros` and `gpui-kit-assets` go from 1.1.0 to 1.2.0, still on the official `gpui` 0.3.0. GPUI Fast and its 11 crates go from 0.1.24 to 0.1.25 in `Cargo.lock` only: they belong to GPUI Kit's `gpui-fast` feature, which RAD does not turn on, and `cargo tree -i` finds none of them in the app or in the tests. 17 crates in all, none new; Lucide stays at 1.43.0. One more change in `Cargo.lock`: `dirs-sys` takes `windows-sys` 0.101.0 in place of 0.61.2; both were in the file already, and both are only for Windows.
- The app's code needs no change. Checked against the release's "Upgrading from 1.1": RAD's `confirm` focuses OK itself; both themes have `highlight`; RAD has no action named `Rename`, no completions, no Combobox, no `on_reorder` and no `scroll_to_line`; a file read again from disk goes in with `set_value`, which clears the undo history, so a reload cannot be undone. RAD binds no ⌥⌘R, which the find bar takes now.
- Undo works again after ⌘E, ⌘E: the library keeps the undo history while an editor is read-only, and RAD's own save does not load the file again (`save_tab` sets `shown_revision`). The new test `undo_works_after_edit_mode_ends_and_starts_again` failed on 1.1.0 (the file kept "Qa.txt") and passes on 1.2.0. That ends the one difference that the 1.1.0 update brought in. The guide says now that the history stays until the tab loads the file again.
- New in the find bar (⌘F): a Regular Expression button (⌥⌘R) after the letter case and Whole Word buttons; with it, a replacement can use `$1`, `$name` and `$0`. The kit's own icons have `regex.svg` now. The guide names the three buttons.
- To see in the app (#300): the bracket pair at the caret has an outline in Browse (on by default in the code editor; `match_brackets(false)` turns it off; the owner keeps it); a menu opens with its checked item highlighted, so Enter right after opening takes that item; a control that is off fades as a whole; scrollbars stay when macOS shows scroll bars always; when a window starts without the Projects bar, ⌘P opens it at its saved width (a resizable panel hidden at first gets its declared size now).
- `THIRD_PARTY_NOTICES.md` and `docs/compatibility.md` changed by hand: `scripts/notices.py` would download 6 more crates.
- fmt, clippy and 653 tests pass (6 ignored).
- Still not fixed in 1.2.0: the menu icons with the macOS 27 SDK (see the section above).

## Copy GitHub Link and Copy Diff (2026-12-28)

- The owner asked for small additions that need no language server and said "build 1, 2; add 3 as an issue". The third, the stashes in Review's branch list, is issue #4.
- Browse: Edit → Copy GitHub Link, also in the editor's right-click menu after Copy Path. It copies `https://github.com/<owner>/<repo>/blob/<HEAD's id>/<path>`, and `?plain=1#L23-L34` for selected lines. `?plain=1` makes GitHub show a Markdown file as text, so that its lines can be marked. The lines follow Copy Path's rule: `selected_lines` came out of `copy_reference`, which takes the lines now. `push::github_link` finds the worktree of the file's own folder (a repository inside the project gets its own link), origin's GitHub page and HEAD, and `git cat-file -e` checks that the file is in HEAD. Without a link, a note says why. RAD does not check that HEAD is pushed; the guide says to push first.
- Review: Copy Diff in the menus of a file, a folder and a category's row; not for Conflicted, whose row still opens no menu. The rows of Changes and Untracked use `checked_diff`, the diff that Generate sends, new files too. The rows of a comparison (Branch commits, a commit of the Tree, a branch of the branch list) use the new `message::range_diff` between its two commits; a category's row gives no file names, so it has no file limit. A renamed file takes its old name along (`checks::pick`). The note says how many files the diff has. At most 16 MB, cut with the note that Generate's diff has. `listed` reads the rows of a commit of the Tree and of a branch of the branch list too, and the preview shares `range_for`.
- `checked_diff`'s refusal of more than 2000 files does not name Generate now: "RAD reads the diff of at most 2000 files at a time. Pick fewer files."
- New tests: `a_file_has_its_page_on_github_with_the_lines_marked`, `the_github_link_of_a_file_is_at_the_last_commit`, `the_diff_between_two_commits_has_the_asked_files_or_all`, `every_list_menu_but_one_of_conflicts_has_copy_diff`, `the_edit_menu_has_copy_github_link_after_copy_path`, and two UI tests that read the test clipboard: `copy_github_link_copies_the_link_of_the_file_at_the_last_commit` and `copy_diff_copies_the_diff_of_the_rows_as_review_shows_it`. `more_files_than_the_limit_are_refused` checks `range_diff` too.
- fmt, clippy and 660 tests pass (6 ignored).
- #301 passed on 2026-12-28: the owner ran it in RAD Test, on a sandbox clone of RAD at a pushed commit, with origin on GitHub. The links opened on GitHub with the lines marked; each Copy Diff gave the diff that Review shows. The conflict step was not run, because the sandbox had no conflict; a unit test covers it.

## Buttons on the branch list's rows (2026-12-28)

- The owner asked where buttons for Checkout, Switch and Update would go in Review's branch list, then said "add Buttons in Review as explained. The time "xxx minutes ago" can be removed for selected branch in favor of buttons".
- The row with the cursor and the row under the pointer show icon buttons in place of the age: Checkout (`GitBranch`), Switch (`ArrowRightLeft`) and, on a local branch, Update (`CloudDownload`). `CloudDownload` differs from the icons of Pull (`ArrowDownToLine`) and of the bottom bar's Update (`GitPullRequestArrow`). The menu's Update item has the same icon now.
- `branch_command` gives the name, icon and action of the three, for the menu and the buttons. `BranchRows::buttons_at` takes the row's buttons from `branch_items`, so a button is off where its menu item is off. The rows of the checked-out branch keep the age, also origin's row of it. A dialog's rows have no buttons.
- The delegate keeps the cursor's row (`set_selected_index`) and the row under the pointer (`on_hover`, as the kit's `ListItem` asks); typing in the search forgets the row under the pointer. `sync_branch_list` gives the rows the worktree, the checked-out branch and whether a Git action runs. A button runs its action from the branch list, as the menu does. The buttons' group stops the click, so the row is not picked, also when the button is off.
- A row's id is `branch-<title>` now (`branch-main`, `branch-origin/main`), so that UI tests find a row by its name; the kit's `list-item-<index>` around it keeps the ids apart.
- Tests: `a_branch_row_has_checkout_switch_and_update_while_selected_or_under_the_pointer`, `a_branch_rows_buttons_have_the_names_icons_and_actions_of_its_menu_items`, and the UI test `the_selected_branch_and_the_one_under_the_pointer_have_checkout_switch_and_update`. The UI test hovers a row, picks another one, reads which rows show their age (`gpui_kit::base::test_support::texts`), clicks Update and Checkout, and checks the checkout in Git. It found a row without buttons that had lost its age; that is fixed.
- #302 passed on 2026-12-28: Claude ran it from Bash in a RAD Test copy marked as built with SDK 15.5, in both themes. Posted events moved the pointer over rows and buttons, pressed ↑ and ↓, and clicked Update and Switch; the accessibility tree gave the buttons, their names and whether they are off. The same run showed the Branches half of #299.

## One Checkout (2026-12-29)

- The owner asked whether one Checkout, as in IntelliJ, should take the place of Checkout and Switch, then said "Merge them". Without changes Switch already was a plain checkout, and Checkout only refused changes, so Checkout now does what Switch did. IntelliJ asks first (Smart Checkout, Force Checkout, Don't Checkout). RAD does not ask, because it goes back on a conflict, and it has no Force Checkout, which loses the changes.
- `push::checkout` and `push::checkout_tag` run their checkout in `carrying`, the old body of `push::switch`: it stashes with `--include-untracked`, checks out, pops, and after a failed pop goes back with `go_back`. Without a commit there is nothing to stash on, so `carrying` only checks out, and Git refuses to overwrite files, as before. The stash's message is "RAD Checkout from <from> to <to>"; for a tag, `<to>` is "tag <name>".
- So the branch list's menu and its rows' Checkout button, the Tree's Checkout and Checkout Tag, and New/Checkout take the changes along. The menu has Checkout, a separator, then Update; a row shows Checkout and, on a local branch, Update. `SwitchBranch`, `RemoteAction::Switch`, `BranchItem::Switch` and the `ArrowRightLeft` icon are gone.
- Tests: the Switch tests run `checkout` now. New: `checkout_without_a_commit_yet_has_nothing_to_stash` (it failed while `carrying` refused a repository without a commit), `checking_out_a_tag_takes_the_changes_along` and `checking_out_a_tag_goes_back_when_the_changes_conflict_with_it`. The UI test `the_selected_branch_and_the_one_under_the_pointer_have_checkout_and_update` changes `a.txt` before its Checkout click and checks that the change stays.
- fmt, clippy and 665 tests pass (6 ignored).
- #303 passed on 2026-12-29: Claude ran it from Bash in a RAD Test copy built from this change, in the light theme. Checkout Tag in the Tree, the row's Checkout button and New/Checkout took `new.txt` along; the branch's menu had no Switch, and its row showed two buttons. A change to a line that `main` changed made the checkout of `main` go back to `feature` with the change, and the dialog said so. The helper got two commands: `menu <pid> press <title>` and `type <pid> <text>`.
- The website still names Switch in two lines of Review's list (from RAD 40 and RAD 41). Change them when the release with one Checkout goes on the website.

## Next

1. Not run yet: the conflict step of #301, GPUI Kit 1.2.0 in the app (#300), the Tree's menu icons of a branch and a tag (#299), the rest of Update from the branch list (#297), the Codex parts of #72 and #73, Claude reading a copied reference (#80), Add Project… from the group menu (#55), Put Back in Finder after Move to Trash (#242), Copy Branch Name and Open on GitHub in the branch list's menu (#259), and the pointer's shape over the line of a split tab (#270).
2. Optional: IME support in the terminal component (upstream).
