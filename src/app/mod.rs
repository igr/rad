pub mod assets;
mod settings;
mod window;

use gpui_kit::*;

pub use window::RadWindow;

actions!(
    rad,
    [
        ShowBrowse,
        ShowTerminal,
        ShowReview,
        AddProject,
        RemoveProject,
        Refresh,
        NewGroup,
        CloseProject,
        Quit,
        CloseWindow,
        GoBack,
        GoForward,
        QuickOpen,
        FindInFile,
        FindInProject,
        GoToDefinition,
        FindReferences,
        NewShell,
        ToggleOutline,
        ToggleProjects,
        AppearanceSystem,
        AppearanceLight,
        AppearanceDark,
        ToggleDiffLayout,
        RestartLanguageServer,
        ReimportProject,
        ShowLanguageLog,
        EditLaunchConfigs,
        OpenLanguageSettings,
        SetBuildRoot,
        ClearBuildRoot,
        About
    ]
);

pub const WINDOW_CONTEXT: &str = "RadWindow";
pub const BROWSE_CONTEXT: &str = "RadBrowse";

/// Key context of the embedded terminal (set by the terminal component).
pub const TERMINAL_CONTEXT: &str = "Terminal";

/// Keys that GPUI Kit binds at the window root but that a focused terminal must receive:
/// Tab/Shift-Tab (completion, Claude Code mode switching) and Cmd-C (copy selection).
pub fn terminal_passthrough_bindings() -> Vec<KeyBinding> {
    ["tab", "shift-tab", "cmd-c"]
        .into_iter()
        .map(|k| KeyBinding::new(k, NoAction, Some(TERMINAL_CONTEXT)))
        .collect()
}

/// RAD's own shortcuts. Registered after GPUI Kit's, so they win at equal context depth.
pub fn key_bindings() -> Vec<KeyBinding> {
    let mut bindings = terminal_passthrough_bindings();
    bindings.extend([
        KeyBinding::new("cmd-1", ShowBrowse, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-2", ShowReview, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-3", ShowTerminal, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", CloseWindow, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-shift-o", AddProject, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-r", Refresh, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-t", NewShell, Some(WINDOW_CONTEXT)),
        KeyBinding::new("ctrl-cmd-s", ToggleProjects, Some(WINDOW_CONTEXT)),
        // Browse-only shortcuts, so they never take keys from a focused terminal.
        KeyBinding::new("cmd-p", QuickOpen, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-f", FindInFile, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-f", FindInProject, Some(BROWSE_CONTEXT)),
        // The read-only editor's "Input" context binds cmd-shift-f to Replace; project search wins in Browse.
        KeyBinding::new("cmd-shift-f", FindInProject, Some("RadBrowse > Input")),
        KeyBinding::new("cmd-[", GoBack, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-]", GoForward, Some(BROWSE_CONTEXT)),
        KeyBinding::new("ctrl--", GoBack, Some(BROWSE_CONTEXT)),
        KeyBinding::new("ctrl-shift--", GoForward, Some(BROWSE_CONTEXT)),
        KeyBinding::new("f12", GoToDefinition, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-b", GoToDefinition, Some(BROWSE_CONTEXT)),
        KeyBinding::new("shift-f12", FindReferences, Some(BROWSE_CONTEXT)),
        KeyBinding::new("alt-f7", FindReferences, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-b", ToggleOutline, Some(BROWSE_CONTEXT)),
    ]);
    bindings
}

pub fn init(cx: &mut App) {
    cx.bind_keys(key_bindings());
    let appearance = cx.global::<crate::config::UiTheme>().appearance;
    set_menus(appearance, cx);
}

/// The app menus; View → Appearance marks the current choice.
pub fn set_menus(appearance: crate::config::Appearance, cx: &mut App) {
    use crate::config::Appearance;
    cx.set_menus([
        Menu::new("RAD").items([
            MenuItem::action("About RAD", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit RAD", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("Add Project Folder…", AddProject),
            MenuItem::action("New Group…", NewGroup),
            MenuItem::separator(),
            MenuItem::action("Close Project", CloseProject),
            MenuItem::action("Remove Selected Project…", RemoveProject),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Copy", gpui_kit::component::input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", gpui_kit::component::input::Paste, OsAction::Paste),
            MenuItem::os_action(
                "Select All",
                gpui_kit::component::input::SelectAll,
                OsAction::SelectAll,
            ),
            MenuItem::separator(),
            MenuItem::action("Find in File", FindInFile),
            MenuItem::action("Find in Project…", FindInProject),
        ]),
        Menu::new("View").items([
            MenuItem::action("Browse", ShowBrowse),
            MenuItem::action("Review", ShowReview),
            MenuItem::action("Terminal", ShowTerminal),
            MenuItem::separator(),
            MenuItem::submenu(
                Menu::new("Appearance").items([
                    MenuItem::action("System", AppearanceSystem)
                        .checked(appearance == Appearance::System),
                    MenuItem::action("Light", AppearanceLight)
                        .checked(appearance == Appearance::Light),
                    MenuItem::action("Dark", AppearanceDark)
                        .checked(appearance == Appearance::Dark),
                ]),
            ),
            MenuItem::separator(),
            MenuItem::action("Toggle Projects", ToggleProjects),
            MenuItem::action("Toggle Outline", ToggleOutline),
            MenuItem::action("Toggle Split Diff", ToggleDiffLayout),
            MenuItem::separator(),
            MenuItem::action("Refresh", Refresh),
        ]),
        Menu::new("Navigate").items([
            MenuItem::action("Go to File…", QuickOpen),
            MenuItem::action("Go to Definition", GoToDefinition),
            MenuItem::action("Find References", FindReferences),
            MenuItem::separator(),
            MenuItem::action("Back", GoBack),
            MenuItem::action("Forward", GoForward),
        ]),
        Menu::new("Terminal").items([
            MenuItem::action("New Shell in Selected Project", NewShell),
            MenuItem::action("Launch Settings…", EditLaunchConfigs),
        ]),
        Menu::new("Language").items([
            MenuItem::action("Language Settings…", OpenLanguageSettings),
            MenuItem::separator(),
            MenuItem::action("Restart Language Server", RestartLanguageServer),
            MenuItem::action("Reimport Project", ReimportProject),
            MenuItem::action("Set Build Root…", SetBuildRoot),
            MenuItem::action("Clear Build Root", ClearBuildRoot),
            MenuItem::action("Show Language Server Log", ShowLanguageLog),
        ]),
    ]);
}

pub fn open_main_window(cx: &mut App) {
    let mut options = gpui_kit::component::TitleBar::window_options();
    options.window_bounds = Some(WindowBounds::centered(None, size(px(1280.), px(820.)), cx));
    options.window_min_size = Some(size(px(720.), px(480.)));
    options.app_id = Some("dev.oblac.rad".into());
    match gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| RadWindow::new(window, cx))
    }) {
        Ok(_) => {}
        Err(e) => {
            log::error!("cannot open window: {e:#}");
            cx.quit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn project_search_works_while_the_editor_has_focus() {
        // GPUI Kit binds cmd-shift-f to Replace in the editor's "Input" context (registered first).
        let mut bindings = vec![KeyBinding::new("cmd-shift-f", ShowReview, Some("Input"))];
        bindings.extend(key_bindings());
        let keymap = Keymap::new(bindings);
        let stack: Vec<KeyContext> = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT, "Input"]
            .iter()
            .map(|n| KeyContext::parse(n).unwrap())
            .collect();
        let (found, _) =
            keymap.bindings_for_input(&[Keystroke::parse("cmd-shift-f").unwrap()], &stack);
        assert!(
            found
                .first()
                .is_some_and(|b| b.action().partial_eq(&FindInProject)),
            "cmd-shift-f must open project search from the editor"
        );
    }

    #[test]
    fn terminal_context_receives_tab_shift_tab_and_copy() {
        // Stand-ins for GPUI Kit's root bindings (Tab/TabPrev/Copy in the "Root" context).
        let mut bindings = vec![
            KeyBinding::new("tab", ShowBrowse, Some("Root")),
            KeyBinding::new("shift-tab", ShowReview, Some("Root")),
            KeyBinding::new("cmd-c", ShowTerminal, Some("Root")),
            KeyBinding::new("cmd-3", ShowTerminal, Some(WINDOW_CONTEXT)),
        ];
        bindings.extend(terminal_passthrough_bindings());
        let keymap = Keymap::new(bindings);
        let stack = |names: &[&str]| -> Vec<KeyContext> {
            names
                .iter()
                .map(|n| KeyContext::parse(n).unwrap())
                .collect()
        };
        let in_terminal = stack(&["Root", WINDOW_CONTEXT, TERMINAL_CONTEXT]);
        let in_browse = stack(&["Root", WINDOW_CONTEXT, BROWSE_CONTEXT]);
        for key in ["tab", "shift-tab", "cmd-c"] {
            let input = [Keystroke::parse(key).unwrap()];
            let (found, _) = keymap.bindings_for_input(&input, &in_terminal);
            assert!(found.is_empty(), "{key} would be taken from the terminal");
            let (found, _) = keymap.bindings_for_input(&input, &in_browse);
            assert_eq!(
                found.len(),
                1,
                "{key} must keep working outside the terminal"
            );
        }
        // View switching still works while the terminal has focus.
        let (found, _) =
            keymap.bindings_for_input(&[Keystroke::parse("cmd-3").unwrap()], &in_terminal);
        assert_eq!(found.len(), 1);
    }
}
