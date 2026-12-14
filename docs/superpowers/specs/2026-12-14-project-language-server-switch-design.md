# Language server switch per project: design

Date: 2026-12-14. The owner approved this design ("Yes build it and add the switch to Language menu too!").

## Intent

- The owner wants configuration per project. The first setting is a switch that turns the language server on or off for one project.
- Why: on the owner's laptop, the project gart starts a language server, and the server takes the CPU. The owner wants to turn it off there.
- The CPU problem belongs to one Mac, so the switch stays on that Mac.

## Behavior

- Each project has a language server switch. It is on by default, so nothing changes until the owner turns it off.
- `projects.json` (in RAD's config folder, next to `config.json`) keeps the switch in the project's entry as `"language_server": false`, only while it is off. An entry without it reads as on.
- Two checked items, both named Language Server, show the switch and flip it:
  - in the project's right-click menu in the Projects bar, for that project;
  - in the Language menu, for the selected project of the front window. Its check follows a change of the selected project and a change of the front window. Without a selected project, it has no check and does nothing.
- Off: RAD stops the project's running language servers at once. It starts no server for the project's files until the switch is on again.
- For a file of such a project, Browse's bottom bar shows "<server> off", for example "rust-analyzer off". Its tooltip says that the language server is off for this project and that Language → Language Server turns it on.
- Go to Definition and Find References show the same note.
- On: RAD starts the servers again for the project's open files, as it does after Set Build Root.
- The switch is saved with the usual save of `projects.json`, so it stays after a restart.
- The command palette lists the Language menu item with its check, as it lists the other menu items.

## Approaches

- Place of the switch: `projects.json` (chosen: it is this Mac's list of projects and already keeps each project's build root), a file in the project folder (no: Git carries it to every Mac, and Review lists it), or `config.json` (no: it holds settings for the whole app).
- Where to flip it: the project's right-click menu (chosen), and the Language menu too (the owner asked for it).

## Non-goals

- Other settings per project, and a settings window for projects.
- A switch per language: the switch covers every server of the project.
- Moving `build_root_override` to a new place.

## Left to the builder

- Names: `Project::language_server: bool` (default true, not written while true); `Projects::set_language_server(id, on, cx)` and `Session::set_language_server`; the action `ToggleLanguageServer`; a `language_menu(server: Option<bool>) -> Menu` taken out of `menus`, as `edit_menu` is; `LanguageStatus::Off`; a global that holds the Language menu's check.
- `LanguageManager::reconfigure_project` already stops a project's servers and starts servers for the open documents. Both directions use it.
- The menu bar is the same for every window, so the front window sets the check: when it becomes active, when its selection changes, and after a flip.
