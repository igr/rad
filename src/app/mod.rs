pub mod assets;
pub mod hex_colors;
pub mod layout;
mod palette;
pub mod picture;
pub mod placement;
mod settings;
pub mod ui;
mod window;
pub mod windows;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{Confirm, DialogAction, DialogClose, DialogFooter},
    input::{Input, InputState},
    label::Label,
    notification::Notification,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::projects::model::group_name;
use crate::projects::shared::{AppProjects, ProjectsEvent};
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
        NewWindow,
        NextWindow,
        CloseWindow,
        Minimize,
        Zoom,
        CloseTab,
        QuickOpen,
        LocateInTree,
        FindInFile,
        ReplaceInFile,
        FindNext,
        FindPrevious,
        FindInProject,
        CloseFindInProject,
        GoToDefinition,
        FindReferences,
        CopyReference,
        CopyGitHubLink,
        NewSession,
        SplitRight,
        SplitDown,
        SwitchHalf,
        ToggleOutline,
        TogglePreview,
        ToggleOnlyChangedFiles,
        ToggleEditMode,
        SaveFile,
        PreviousTab,
        NextTab,
        MoveTabLeft,
        MoveTabRight,
        PreviousFile,
        NextFile,
        PreviousSession,
        NextSession,
        MoveSessionLeft,
        MoveSessionRight,
        GoToLine,
        IncreaseFontSize,
        DecreaseFontSize,
        ResetFontSize,
        ZoomInPicture,
        ZoomOutPicture,
        FitPicture,
        ToggleBuildFolders,
        ToggleHiddenFiles,
        ToggleCompactFolders,
        ToggleHexColors,
        ToggleTrimEditedLines,
        ToggleSoftWrap,
        ToggleTree,
        ToggleProjects,
        SelectProject,
        ToggleDiffLayout,
        OpenInBrowse,
        NextChange,
        PreviousChange,
        ShowUncommitted,
        ShowBranchCommits,
        CommitChecked,
        PullBranch,
        UpdateBranch,
        PushBranch,
        ForcePushBranch,
        NewOrCheckout,
        CreatePullRequest,
        RestartLanguageServer,
        ToggleLanguageServer,
        ReimportProject,
        ShowLanguageLog,
        OpenLanguageSettings,
        OpenAgentSettings,
        SetBuildRoot,
        ClearBuildRoot,
        About
    ]
);

/// View → Theme: use the theme file `name`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct SetTheme {
    pub name: String,
}

/// Terminal: rename session `id`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct RenameSession {
    pub id: crate::terminal::panel::TerminalSessionId,
}

/// Right-click menus of files and projects: shows `path` in Finder.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct RevealInFinder {
    pub path: std::path::PathBuf,
}

/// Browse's file tree: opens `path` in its default app (`open`).
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct OpenWithDefaultApp {
    pub path: std::path::PathBuf,
}

/// Browse's file tree: asks, then moves `path` to the Trash.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct MoveToTrash {
    pub path: std::path::PathBuf,
}

/// Browse's file tree: asks for a name, then makes a file in `folder`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct NewFile {
    pub folder: std::path::PathBuf,
}

/// Browse's file tree: asks for a name, then makes a folder in `folder`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct NewFolder {
    pub folder: std::path::PathBuf,
}

/// Browse's file tree: starts a shell in `folder` in a new Terminal session of the selected
/// project and shows the Terminal view.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct OpenInTerminal {
    pub folder: std::path::PathBuf,
}

/// Right-click menus of files and projects: copies `text`, a path.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct CopyPath {
    pub text: String,
}

/// Adds Copy Path, which copies `copied`, a separator, and Reveal in Finder (off when `path` is
/// gone).
pub fn path_items(
    menu: gpui_kit::component::menu::PopupMenu,
    path: &std::path::Path,
    copied: String,
) -> gpui_kit::component::menu::PopupMenu {
    let reveal = Box::new(RevealInFinder {
        path: path.to_path_buf(),
    });
    menu.menu("Copy Path", Box::new(CopyPath { text: copied }))
        .separator()
        .menu_with_disabled("Reveal in Finder", reveal, !path.exists())
}

/// The item after (`forward`) or before `current` among `count` items, going round at the ends
/// (the editor tabs and the sessions with ⇧⌘[ ⇧⌘]). Without a current item: the
/// first going forward, the last going back.
pub fn step_index(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match current.filter(|c| *c <= last) {
        None if forward => 0,
        None => last,
        Some(c) if forward => {
            if c == last {
                0
            } else {
                c + 1
            }
        }
        Some(c) => {
            if c == 0 {
                last
            } else {
                c - 1
            }
        }
    })
}

/// Starts `command` in a new Terminal session of the selected project and shows the Terminal
/// view.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = rad, no_json)]
pub struct RunInTerminal {
    pub command: crate::config::ShellCommand,
}

pub const WINDOW_CONTEXT: &str = "RadWindow";
pub const BROWSE_CONTEXT: &str = "RadBrowse";
/// Browse's Find in Project panel, where Esc closes it.
pub const FIND_IN_PROJECT_CONTEXT: &str = "RadFindInProject";
/// The Review view, for its own shortcuts.
pub const REVIEW_CONTEXT: &str = "RadReview";

/// The Terminal view, for its own shortcuts.
pub const TERMINAL_VIEW_CONTEXT: &str = "RadTerminal";

/// Key context of the embedded terminal (set by the terminal component).
pub const TERMINAL_CONTEXT: &str = "Terminal";

/// A picture in Browse or Review, while it has the keyboard focus: ⌘= ⌘+ ⌘- ⌘0 zoom it.
pub const PICTURE_CONTEXT: &str = "RadPicture";

/// The content of Language Settings and Agent Settings, where Enter saves.
pub const SETTINGS_CONTEXT: &str = "RadSettings";

/// Keys that GPUI Kit binds at the window root but that a focused terminal must receive:
/// Tab/Shift-Tab (completion, Claude Code mode switching) and Cmd-C (copy selection).
pub fn terminal_passthrough_bindings() -> Vec<KeyBinding> {
    ["tab", "shift-tab", "cmd-c"]
        .into_iter()
        .map(|k| KeyBinding::new(k, NoAction, Some(TERMINAL_CONTEXT)))
        .collect()
}

/// The keys that change the font size: the code font, or in a terminal the terminal's own.
const FONT_KEYS: [&str; 4] = ["cmd-=", "cmd-+", "cmd--", "cmd-0"];

/// Whether `keystroke` is one of the keys that change the font size.
pub fn is_font_key(keystroke: &Keystroke) -> bool {
    FONT_KEYS.into_iter().any(|k| {
        KeyBinding::new(k, NoAction, None).match_keystrokes(std::slice::from_ref(keystroke))
            == Some(false)
    })
}

/// RAD's own shortcuts. Registered after GPUI Kit's, so they win at equal context depth.
pub fn key_bindings() -> Vec<KeyBinding> {
    let mut bindings = terminal_passthrough_bindings();
    // Inputs in Browse, such as the read-only editor. The UI kit binds cmd-shift-f (Replace) and
    // cmd-[ / cmd-] (Outdent, Indent) there; RAD's actions win.
    let browse_input = Some("RadBrowse > Input");
    bindings.extend([
        KeyBinding::new("cmd-1", ShowBrowse, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-2", ShowReview, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-3", ShowTerminal, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-p", ToggleProjects, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-shift-p", SelectProject, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-r", Refresh, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-t", NewSession, Some(WINDOW_CONTEXT)),
        // In Review ⌘T opens and closes the Tree instead.
        KeyBinding::new("cmd-t", ToggleTree, Some(REVIEW_CONTEXT)),
        KeyBinding::new("cmd-down", OpenInBrowse, Some(REVIEW_CONTEXT)),
        // In Review ⌘E opens the file of the selected row in Browse, in edit mode.
        KeyBinding::new("cmd-e", ToggleEditMode, Some(REVIEW_CONTEXT)),
        KeyBinding::new("down", NextChange, Some(REVIEW_CONTEXT)),
        KeyBinding::new("up", PreviousChange, Some(REVIEW_CONTEXT)),
        KeyBinding::new("cmd-w", CloseTab, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-shift-w", CloseWindow, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-m", Minimize, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-n", NewWindow, None),
        // macOS does not cycle GPUI windows by itself.
        KeyBinding::new("cmd-`", NextWindow, None),
        KeyBinding::new("cmd-q", Quit, None),
        // Browse-only shortcuts, so they never take keys from a focused terminal.
        KeyBinding::new("cmd-k", QuickOpen, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-f", FindInFile, Some(BROWSE_CONTEXT)),
        KeyBinding::new("alt-cmd-f", ReplaceInFile, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-g", FindNext, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-g", FindPrevious, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-f", FindInProject, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-b", GoToDefinition, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-u", FindReferences, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-o", ToggleOutline, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-v", TogglePreview, Some(BROWSE_CONTEXT)),
        KeyBinding::new("alt-cmd-c", CopyReference, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-e", ToggleEditMode, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-s", SaveFile, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-shift-f", FindInProject, browse_input),
        // ⇧⌘[ ⇧⌘]: the editor tab before and after.
        KeyBinding::new("cmd-{", PreviousTab, Some(BROWSE_CONTEXT)),
        KeyBinding::new("cmd-}", NextTab, Some(BROWSE_CONTEXT)),
        // ⌥⇧⌘[ ⌥⇧⌘]: move the editor tab one place.
        KeyBinding::new("alt-cmd-{", MoveTabLeft, Some(BROWSE_CONTEXT)),
        KeyBinding::new("alt-cmd-}", MoveTabRight, Some(BROWSE_CONTEXT)),
        // ⌃⌘↑ ⌃⌘↓: the file before and after in the file tree. The editor keeps ⌘↑ ⌘↓ and ⌥⌘↑ ⌥⌘↓.
        KeyBinding::new("ctrl-cmd-up", PreviousFile, Some(BROWSE_CONTEXT)),
        KeyBinding::new("ctrl-cmd-down", NextFile, Some(BROWSE_CONTEXT)),
        // The same keys for the tab before and after in the Terminal view's row, also while a
        // terminal has focus.
        KeyBinding::new("cmd-{", PreviousSession, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("cmd-}", NextSession, Some(TERMINAL_VIEW_CONTEXT)),
        // ⌥⇧⌘[ ⌥⇧⌘]: move the session tab one place, also while a terminal has focus.
        KeyBinding::new("alt-cmd-{", MoveSessionLeft, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("alt-cmd-}", MoveSessionRight, Some(TERMINAL_VIEW_CONTEXT)),
        // iTerm's and Ghostty's keys: split the shown session's tab, and go to its other half.
        KeyBinding::new("cmd-d", SplitRight, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("cmd-shift-d", SplitDown, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("cmd-[", SwitchHalf, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("cmd-]", SwitchHalf, Some(TERMINAL_VIEW_CONTEXT)),
        KeyBinding::new("cmd-l", GoToLine, Some(BROWSE_CONTEXT)),
        KeyBinding::new("escape", CloseFindInProject, Some(FIND_IN_PROJECT_CONTEXT)),
        // A focused check box or button would take Enter for itself.
        KeyBinding::new(
            "enter",
            Confirm { secondary: false },
            Some(SETTINGS_CONTEXT),
        ),
        // The code font, from every view.
        KeyBinding::new("cmd-=", IncreaseFontSize, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-+", IncreaseFontSize, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd--", DecreaseFontSize, Some(WINDOW_CONTEXT)),
        KeyBinding::new("cmd-0", ResetFontSize, Some(WINDOW_CONTEXT)),
    ]);
    // A focused terminal gets them: Ghostty makes its own font bigger or smaller.
    bindings.extend(FONT_KEYS.map(|k| KeyBinding::new(k, NoAction, Some(TERMINAL_CONTEXT))));
    // A focused picture zooms instead.
    bindings.extend([
        KeyBinding::new("cmd-=", ZoomInPicture, Some(PICTURE_CONTEXT)),
        KeyBinding::new("cmd-+", ZoomInPicture, Some(PICTURE_CONTEXT)),
        KeyBinding::new("cmd--", ZoomOutPicture, Some(PICTURE_CONTEXT)),
        KeyBinding::new("cmd-0", FitPicture, Some(PICTURE_CONTEXT)),
    ]);
    bindings
}

pub fn init(cx: &mut App) {
    cx.bind_keys(key_bindings());
    set_menus(cx);
    cx.set_dock_menu(vec![MenuItem::action("New Window", NewWindow)]);
    // App-wide, so they work from the Dock menu and from every window.
    cx.on_action(|_: &NewWindow, cx| windows::open_new(Vec::new(), cx));
    cx.on_action(|_: &Quit, cx| windows::quit(cx));
    cx.on_action(|_: &NextWindow, cx| windows::next(cx));
    cx.on_action(|_: &IncreaseFontSize, cx| crate::config::change_font_size(Some(1.), cx));
    cx.on_action(|_: &DecreaseFontSize, cx| crate::config::change_font_size(Some(-1.), cx));
    cx.on_action(|_: &ResetFontSize, cx| crate::config::change_font_size(None, cx));
    cx.on_action(|a: &RevealInFinder, cx| cx.reveal_path(&a.path));
    cx.on_action(|a: &OpenWithDefaultApp, cx| cx.open_with_system(&a.path));
    cx.on_action(|a: &CopyPath, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(a.text.clone()))
    });
    palette::watch_double_shift(cx);
    // A note about the project list (for example a failed save) shows once, in the front window.
    let projects = cx.global::<AppProjects>().0.clone();
    cx.subscribe(&projects, |_, ev: &ProjectsEvent, cx| {
        if let ProjectsEvent::Notice(text) = ev {
            windows::show_notice(text.clone(), cx);
        }
    })
    .detach();
}

pub fn set_menus(cx: &mut App) {
    cx.set_menus(menus(cx));
}

/// Gives the file tree options to every window and to their check marks in the View menu.
pub fn use_tree_options(options: crate::config::TreeOptions, cx: &mut App) {
    cx.set_global(options);
    set_menus(cx);
}

/// The language server switch of the front window's selected project; `None` without one.
pub struct LanguageServerMark(pub Option<bool>);

impl Global for LanguageServerMark {}

/// Shows `on` as the check mark of Language → Language Server.
pub fn show_language_server(on: Option<bool>, cx: &mut App) {
    if cx.try_global::<LanguageServerMark>().map(|m| m.0) != Some(on) {
        cx.set_global(LanguageServerMark(on));
        set_menus(cx);
    }
}

/// Turns the trim of edited lines on save on or off in every window and in the check mark of
/// Edit → Trim Trailing Spaces on Save.
pub fn use_trim_edited_lines(on: bool, cx: &mut App) {
    cx.set_global(crate::config::TrimEditedLines(on));
    set_menus(cx);
}

/// Edit → Trim Trailing Spaces on Save: saves `on` in `config.json` and uses it. When the file
/// cannot be saved, `window` says so; the setting applies anyway.
pub fn save_trim_edited_lines(dir: &std::path::Path, on: bool, window: &mut Window, cx: &mut App) {
    if let Err(e) = crate::config::update_trim_edited_lines(dir, on) {
        window.push_notification(
            Notification::error(format!("Could not save the trim setting: {e}")),
            cx,
        );
    }
    use_trim_edited_lines(on, cx);
}

/// Draws hex colors on their own color, or as plain text, in every window, and marks View → Show
/// Hex Colors.
pub fn use_hex_colors(on: bool, cx: &mut App) {
    cx.set_global(crate::config::ShowHexColors(on));
    set_menus(cx);
}

/// View → Show Hex Colors: saves `on` in `config.json` and uses it. When the file cannot be saved,
/// `window` says so; the setting applies anyway.
pub fn save_hex_colors(dir: &std::path::Path, on: bool, window: &mut Window, cx: &mut App) {
    if let Err(e) = crate::config::update_show_hex_colors(dir, on) {
        window.push_notification(
            Notification::error(format!("Could not save the hex color setting: {e}")),
            cx,
        );
    }
    use_hex_colors(on, cx);
}

/// Wraps long lines, or not, in Browse's editors of every window, and marks View → Soft Wrap.
pub fn use_soft_wrap(on: bool, cx: &mut App) {
    cx.set_global(crate::config::SoftWrap(on));
    set_menus(cx);
}

/// View → Soft Wrap: saves `on` in `config.json` and uses it. When the file cannot be saved,
/// `window` says so; the setting applies anyway.
pub fn save_soft_wrap(dir: &std::path::Path, on: bool, window: &mut Window, cx: &mut App) {
    if let Err(e) = crate::config::update_soft_wrap(dir, on) {
        window.push_notification(
            Notification::error(format!("Could not save the soft wrap setting: {e}")),
            cx,
        );
    }
    use_soft_wrap(on, cx);
}

/// Browse's Show popup and the View menu: save the file tree options in `config.json`
/// and uses them. When the file cannot be saved, `window` says so; the options apply anyway.
pub fn save_tree_options(
    dir: &std::path::Path,
    options: crate::config::TreeOptions,
    window: &mut Window,
    cx: &mut App,
) {
    if let Err(e) = crate::config::update_tree_options(dir, &options) {
        window.push_notification(
            Notification::error(format!("Could not save the file tree settings: {e}")),
            cx,
        );
    }
    use_tree_options(options, cx);
}

/// The app menus; View → Theme lists the themes and marks the current one.
fn menus(cx: &App) -> Vec<Menu> {
    let theme = cx.global::<crate::config::UiTheme>();
    let themes: Vec<MenuItem> = theme
        .names
        .iter()
        .map(|name| {
            MenuItem::action(name.clone(), SetTheme { name: name.clone() })
                .checked(*name == theme.name)
        })
        .collect();
    vec![
        Menu::new("RAD").items([
            MenuItem::action("About RAD", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit RAD", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Window", NewWindow),
            MenuItem::separator(),
            MenuItem::action("Add Project Folder…", AddProject),
            MenuItem::action("New Group…", NewGroup),
            MenuItem::separator(),
            MenuItem::action("Close Project", CloseProject),
            MenuItem::action("Remove Selected Project…", RemoveProject),
            MenuItem::separator(),
            MenuItem::action("Save", SaveFile),
            MenuItem::separator(),
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        edit_menu(crate::config::trim_edited_lines(cx)),
        view_menu(
            themes,
            crate::config::tree_options(cx),
            crate::config::show_hex_colors(cx),
            crate::config::soft_wrap(cx),
        ),
        navigate_menu(),
        review_menu(),
        terminal_menu(),
        language_menu(cx.try_global::<LanguageServerMark>().and_then(|m| m.0)),
        // macOS lists the open windows in the menu named "Window".
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action("Next Window", NextWindow),
        ]),
    ]
}

/// The Language menu. Language Server has a check mark while the selected project's `server`
/// switch is on.
fn language_menu(server: Option<bool>) -> Menu {
    Menu::new("Language").items([
        MenuItem::action("Language Settings…", OpenLanguageSettings),
        MenuItem::separator(),
        MenuItem::action("Language Server", ToggleLanguageServer).checked(server == Some(true)),
        MenuItem::action("Restart Language Server", RestartLanguageServer),
        MenuItem::action("Reimport Project", ReimportProject),
        MenuItem::action("Set Build Root…", SetBuildRoot),
        MenuItem::action("Clear Build Root", ClearBuildRoot),
        MenuItem::action("Show Language Server Log", ShowLanguageLog),
    ])
}

/// The Edit menu. Trim Trailing Spaces on Save has a check mark while `trim` is on.
fn edit_menu(trim: bool) -> Menu {
    Menu::new("Edit").items([
        MenuItem::os_action("Copy", gpui_kit::component::input::Copy, OsAction::Copy),
        MenuItem::action("Copy Path", CopyReference),
        MenuItem::action("Copy GitHub Link", CopyGitHubLink),
        MenuItem::os_action("Paste", gpui_kit::component::input::Paste, OsAction::Paste),
        MenuItem::os_action(
            "Select All",
            gpui_kit::component::input::SelectAll,
            OsAction::SelectAll,
        ),
        MenuItem::separator(),
        MenuItem::action("Find in File", FindInFile),
        MenuItem::action("Replace in File", ReplaceInFile),
        MenuItem::action("Find Next", FindNext),
        MenuItem::action("Find Previous", FindPrevious),
        MenuItem::action("Find in Project…", FindInProject),
        MenuItem::separator(),
        MenuItem::action("Toggle Edit Mode", ToggleEditMode),
        MenuItem::action("Trim Trailing Spaces on Save", ToggleTrimEditedLines).checked(trim),
    ])
}

/// The View menu. Theme lists `themes`; each file tree option has a check mark while it is on, and
/// so has Show Hex Colors.
fn view_menu(
    themes: Vec<MenuItem>,
    tree: crate::config::TreeOptions,
    hex_colors: bool,
    soft_wrap: bool,
) -> Menu {
    Menu::new("View").items([
        MenuItem::action("Browse", ShowBrowse),
        MenuItem::action("Review", ShowReview),
        MenuItem::action("Terminal", ShowTerminal),
        MenuItem::separator(),
        MenuItem::submenu(Menu::new("Theme").items(themes)),
        MenuItem::separator(),
        MenuItem::action("Toggle Projects", ToggleProjects),
        MenuItem::action("Select Project…", SelectProject),
        MenuItem::action("Toggle Outline", ToggleOutline),
        MenuItem::action("Toggle Preview", TogglePreview),
        MenuItem::action("Toggle Only Changed Files", ToggleOnlyChangedFiles),
        MenuItem::separator(),
        MenuItem::action("Show Build Folders", ToggleBuildFolders).checked(tree.show_build_folders),
        MenuItem::action("Show Hidden Files", ToggleHiddenFiles).checked(tree.show_hidden_files),
        MenuItem::action("Compact Folders", ToggleCompactFolders).checked(tree.compact_folders),
        MenuItem::action("Show Hex Colors", ToggleHexColors).checked(hex_colors),
        MenuItem::action("Soft Wrap", ToggleSoftWrap).checked(soft_wrap),
        MenuItem::separator(),
        MenuItem::action("Increase Font Size", IncreaseFontSize),
        MenuItem::action("Decrease Font Size", DecreaseFontSize),
        MenuItem::action("Reset Font Size", ResetFontSize),
        MenuItem::separator(),
        MenuItem::action("Refresh", Refresh),
    ])
}

/// The Navigate menu. Browse handles Locate in Project Tree only for a file of the project, so
/// for other tabs it is grey.
fn navigate_menu() -> Menu {
    Menu::new("Navigate").items([
        MenuItem::action("Go to File…", QuickOpen),
        MenuItem::action("Locate in Project Tree", LocateInTree),
        MenuItem::action("Go to Line…", GoToLine),
        MenuItem::action("Go to Definition", GoToDefinition),
        MenuItem::action("Find References", FindReferences),
        MenuItem::action("Open in Browse", OpenInBrowse),
        MenuItem::separator(),
        MenuItem::action("Previous Tab", PreviousTab),
        MenuItem::action("Next Tab", NextTab),
        MenuItem::action("Move Tab Left", MoveTabLeft),
        MenuItem::action("Move Tab Right", MoveTabRight),
        MenuItem::action("Previous File", PreviousFile),
        MenuItem::action("Next File", NextFile),
    ])
}

/// The Review menu: its modes, panels and the commands of its buttons. Review handles an item
/// only while its button is on, so the others are grey.
fn review_menu() -> Menu {
    Menu::new("Review").items([
        MenuItem::action("Uncommitted", ShowUncommitted),
        MenuItem::action("Branch Commits", ShowBranchCommits),
        MenuItem::separator(),
        MenuItem::action("Toggle Tree", ToggleTree),
        MenuItem::action("Toggle Split Diff", ToggleDiffLayout),
        MenuItem::action("Open in Browse", OpenInBrowse),
        MenuItem::separator(),
        MenuItem::action("Commit", CommitChecked),
        MenuItem::separator(),
        MenuItem::action("Pull", PullBranch),
        MenuItem::action("Update", UpdateBranch),
        MenuItem::action("Push", PushBranch),
        MenuItem::action("Force Push…", ForcePushBranch),
        MenuItem::separator(),
        MenuItem::action("New/Checkout…", NewOrCheckout),
        MenuItem::action("Create Pull Request on GitHub", CreatePullRequest),
    ])
}

/// The Terminal menu. Agent Settings… opens the settings of the agents.
fn terminal_menu() -> Menu {
    Menu::new("Terminal").items([
        MenuItem::action("New Session", NewSession),
        MenuItem::separator(),
        MenuItem::action("Split Right", SplitRight),
        MenuItem::action("Split Down", SplitDown),
        MenuItem::action("Switch Half", SwitchHalf),
        MenuItem::separator(),
        MenuItem::action("Previous Session", PreviousSession),
        MenuItem::action("Next Session", NextSession),
        MenuItem::action("Move Session Left", MoveSessionLeft),
        MenuItem::action("Move Session Right", MoveSessionRight),
        MenuItem::separator(),
        MenuItem::action("Agent Settings…", OpenAgentSettings),
    ])
}

/// An alert with Cancel and `ok`, which Enter takes too; `on_ok` runs on the entity of `cx`.
pub fn confirm<T: 'static>(
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    ok: &'static str,
    on_ok: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let (title, text) = (title.into(), text.into());
    let this = cx.entity().downgrade();
    let on_ok = std::rc::Rc::new(on_ok);
    let focus = cx.focus_handle();
    let ok_focus = focus.clone();
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (this, on_ok) = (this.clone(), on_ok.clone());
        alert
            .title(title.clone())
            .description(text.clone())
            .footer(ok_cancel_footer(
                Button::new("ok").label(ok).track_focus(&ok_focus),
            ))
            .on_ok(move |_, window, cx| {
                let _ = this.update(cx, |this, cx| on_ok(this, window, cx));
                true
            })
    });
    // A dialog focuses its first button, Cancel, and Enter would take that one.
    focus.focus(window, cx);
}

/// A dialog with one name field, its text selected; `on_ok` gets the name as typed and runs on
/// the entity of `cx`. A blank name cannot be confirmed.
pub fn name_dialog<T: 'static>(
    title: impl Into<SharedString>,
    ok: &'static str,
    initial: String,
    on_ok: impl Fn(String, &mut T, &mut Window, &mut Context<T>) + 'static,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let title = title.into();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    let weak = cx.entity().downgrade();
    let field = input.clone();
    let on_ok = std::rc::Rc::new(on_ok);
    window.open_dialog(cx, move |dialog, _, cx| {
        let weak = weak.clone();
        let input2 = input.clone();
        let on_ok = on_ok.clone();
        // A blank name (empty or only white space) cannot be confirmed.
        let blank = group_name(&input.read(cx).value()).is_none();
        dialog
            .title(title.clone())
            .child(v_flex().gap_1().child(Input::new(&input)).when(blank, |d| {
                d.child(
                    Label::new("The name cannot be empty.")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
            }))
            .footer(ok_cancel_footer(
                Button::new("ok").label(ok).disabled(blank),
            ))
            .on_ok(move |_, window, cx| {
                let text = input2.read(cx).value().to_string();
                let Some(name) = group_name(&text).map(str::to_string) else {
                    return false;
                };
                let _ = weak.update(cx, |this, cx| on_ok(name, this, window, cx));
                true
            })
    });
    // Opening a dialog moves focus to the dialog; focus the field afterwards.
    field.update(cx, |i, cx| {
        i.select_all(window, cx);
        i.focus(window, cx);
    });
}

/// Cancel, and `ok` as the main button.
pub fn ok_cancel_footer(ok: Button) -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().trigger(|cancel| cancel.label("Cancel")))
        .child(DialogAction::new().child(ok.primary()))
}

/// The version as About shows it. Releases are numbered 1, 2, 3…; Cargo needs three parts, so
/// `Cargo.toml` keeps release N as `N.0.0`.
pub fn version_label(version: &str) -> String {
    match version.strip_suffix(".0.0") {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => format!("Version {n}"),
        _ => format!("Version {version}"),
    }
}

/// `n word`, with an `s` unless `n` is 1.
pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DEFAULT_THEME, UiTheme};
    use crate::language::{AppLanguage, LanguageManager};
    use crate::projects::shared::Projects;
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt as _;
    use std::path::Path;

    #[test]
    fn the_font_keys_are_the_keys_that_change_the_font_size() {
        let key = |k| Keystroke::parse(k).unwrap();
        for k in ["cmd-=", "cmd-+", "cmd--", "cmd-0"] {
            assert!(is_font_key(&key(k)), "{k}");
        }
        for k in [
            "cmd-c",
            "cmd-k",
            "cmd-1",
            "=",
            "0",
            "alt-cmd-=",
            "ctrl-cmd-0",
        ] {
            assert!(!is_font_key(&key(k)), "{k}");
        }
    }

    #[test]
    fn about_shows_the_release_number() {
        assert_eq!(version_label("3.0.0"), "Version 3");
        assert_eq!(version_label("10.0.0"), "Version 10");
        assert_eq!(version_label("0.0.0"), "Version 0");
        // Not a release number: shown as it is.
        assert_eq!(version_label("1.2.3"), "Version 1.2.3");
        assert_eq!(version_label(".0.0"), "Version .0.0");
    }

    /// A menu item as text: `✓` for a check mark, the action's name, a submenu's items in `[]`.
    fn menu_text(item: &MenuItem) -> String {
        match item {
            MenuItem::Separator => "-".into(),
            MenuItem::Action {
                name,
                action,
                checked,
                ..
            } => {
                let mark = if *checked { "✓ " } else { "" };
                format!("{mark}{name} ({})", action.name())
            }
            MenuItem::Submenu(menu) => {
                let items: Vec<String> = menu.items.iter().map(menu_text).collect();
                format!("{} [{}]", menu.name, items.join(", "))
            }
            MenuItem::SystemMenu(menu) => menu.name.to_string(),
        }
    }

    #[test]
    fn the_terminal_menu_opens_agent_settings() {
        let menu = terminal_menu();
        assert_eq!(menu.name, "Terminal");
        let items: Vec<String> = menu.items.iter().map(menu_text).collect();
        assert_eq!(
            items,
            [
                "New Session (rad::NewSession)",
                "-",
                "Split Right (rad::SplitRight)",
                "Split Down (rad::SplitDown)",
                "Switch Half (rad::SwitchHalf)",
                "-",
                "Previous Session (rad::PreviousSession)",
                "Next Session (rad::NextSession)",
                "Move Session Left (rad::MoveSessionLeft)",
                "Move Session Right (rad::MoveSessionRight)",
                "-",
                "Agent Settings… (rad::OpenAgentSettings)",
            ]
        );
    }

    #[test]
    fn the_navigate_menu_locates_the_open_file_in_the_project_tree() {
        let menu = navigate_menu();
        assert_eq!(menu.name, "Navigate");
        let items: Vec<String> = menu.items.iter().map(menu_text).collect();
        assert_eq!(
            items,
            [
                "Go to File… (rad::QuickOpen)",
                "Locate in Project Tree (rad::LocateInTree)",
                "Go to Line… (rad::GoToLine)",
                "Go to Definition (rad::GoToDefinition)",
                "Find References (rad::FindReferences)",
                "Open in Browse (rad::OpenInBrowse)",
                "-",
                "Previous Tab (rad::PreviousTab)",
                "Next Tab (rad::NextTab)",
                "Move Tab Left (rad::MoveTabLeft)",
                "Move Tab Right (rad::MoveTabRight)",
                "Previous File (rad::PreviousFile)",
                "Next File (rad::NextFile)",
            ]
        );
    }

    #[test]
    fn the_review_menu_has_the_modes_the_panels_and_the_git_commands() {
        let menu = review_menu();
        assert_eq!(menu.name, "Review");
        let items: Vec<String> = menu.items.iter().map(menu_text).collect();
        assert_eq!(
            items,
            [
                "Uncommitted (rad::ShowUncommitted)",
                "Branch Commits (rad::ShowBranchCommits)",
                "-",
                "Toggle Tree (rad::ToggleTree)",
                "Toggle Split Diff (rad::ToggleDiffLayout)",
                "Open in Browse (rad::OpenInBrowse)",
                "-",
                "Commit (rad::CommitChecked)",
                "-",
                "Pull (rad::PullBranch)",
                "Update (rad::UpdateBranch)",
                "Push (rad::PushBranch)",
                "Force Push… (rad::ForcePushBranch)",
                "-",
                "New/Checkout… (rad::NewOrCheckout)",
                "Create Pull Request on GitHub (rad::CreatePullRequest)",
            ]
        );
    }

    #[test]
    fn the_view_menu_lists_its_options_together() {
        let menu = view_menu(
            Vec::new(),
            crate::config::TreeOptions::default(),
            true,
            true,
        );
        assert_eq!(menu.name, "View");
        let items: Vec<String> = menu.items.iter().map(menu_text).collect();
        assert_eq!(
            items,
            [
                "Browse (rad::ShowBrowse)",
                "Review (rad::ShowReview)",
                "Terminal (rad::ShowTerminal)",
                "-",
                "Theme []",
                "-",
                "Toggle Projects (rad::ToggleProjects)",
                "Select Project… (rad::SelectProject)",
                "Toggle Outline (rad::ToggleOutline)",
                "Toggle Preview (rad::TogglePreview)",
                "Toggle Only Changed Files (rad::ToggleOnlyChangedFiles)",
                "-",
                "✓ Show Build Folders (rad::ToggleBuildFolders)",
                "✓ Show Hidden Files (rad::ToggleHiddenFiles)",
                "✓ Compact Folders (rad::ToggleCompactFolders)",
                "✓ Show Hex Colors (rad::ToggleHexColors)",
                "✓ Soft Wrap (rad::ToggleSoftWrap)",
                "-",
                "Increase Font Size (rad::IncreaseFontSize)",
                "Decrease Font Size (rad::DecreaseFontSize)",
                "Reset Font Size (rad::ResetFontSize)",
                "-",
                "Refresh (rad::Refresh)",
            ]
        );
    }

    #[test]
    fn each_option_marks_its_own_view_menu_item() {
        use crate::config::TreeOptions;
        let marked = |options, hex_colors, soft_wrap| -> Vec<String> {
            view_menu(Vec::new(), options, hex_colors, soft_wrap)
                .items
                .iter()
                .map(menu_text)
                .filter_map(|t| t.strip_prefix("✓ ").map(str::to_owned))
                .collect()
        };
        let on = TreeOptions::default();
        let build = "Show Build Folders (rad::ToggleBuildFolders)";
        let hidden = "Show Hidden Files (rad::ToggleHiddenFiles)";
        let compact = "Compact Folders (rad::ToggleCompactFolders)";
        let colors = "Show Hex Colors (rad::ToggleHexColors)";
        let no_build = TreeOptions {
            show_build_folders: false,
            ..on
        };
        let no_hidden = TreeOptions {
            show_hidden_files: false,
            ..on
        };
        let no_compact = TreeOptions {
            compact_folders: false,
            ..on
        };
        let wrap = "Soft Wrap (rad::ToggleSoftWrap)";
        assert_eq!(marked(no_build, true, false), [hidden, compact, colors]);
        assert_eq!(marked(no_hidden, true, false), [build, compact, colors]);
        assert_eq!(marked(no_compact, true, false), [build, hidden, colors]);
        assert_eq!(marked(on, false, false), [build, hidden, compact]);
        assert_eq!(marked(on, false, true), [build, hidden, compact, wrap]);
    }

    #[test]
    fn the_edit_menu_has_replace_after_find_and_the_trim_option_last() {
        let items: Vec<String> = edit_menu(true).items.iter().map(menu_text).collect();
        let find = items
            .iter()
            .position(|t| t == "Find in File (rad::FindInFile)")
            .unwrap();
        assert_eq!(
            items[find..],
            [
                "Find in File (rad::FindInFile)",
                "Replace in File (rad::ReplaceInFile)",
                "Find Next (rad::FindNext)",
                "Find Previous (rad::FindPrevious)",
                "Find in Project… (rad::FindInProject)",
                "-",
                "Toggle Edit Mode (rad::ToggleEditMode)",
                "✓ Trim Trailing Spaces on Save (rad::ToggleTrimEditedLines)",
            ]
        );
    }

    #[test]
    fn the_edit_menu_has_copy_github_link_after_copy_path() {
        let items: Vec<String> = edit_menu(false).items.iter().map(menu_text).collect();
        let path = items
            .iter()
            .position(|t| t == "Copy Path (rad::CopyReference)")
            .unwrap();
        assert_eq!(items[path + 1], "Copy GitHub Link (rad::CopyGitHubLink)");
    }

    #[test]
    fn the_trim_option_is_checked_only_while_it_is_on() {
        let items: Vec<String> = edit_menu(false).items.iter().map(menu_text).collect();
        assert_eq!(
            items.last().unwrap(),
            "Trim Trailing Spaces on Save (rad::ToggleTrimEditedLines)"
        );
        assert!(!items.iter().any(|t| t.starts_with("✓ ")));
    }

    #[test]
    fn the_language_menu_has_the_switch_before_restart() {
        let items: Vec<String> = language_menu(Some(true))
            .items
            .iter()
            .map(menu_text)
            .collect();
        assert_eq!(
            items,
            [
                "Language Settings… (rad::OpenLanguageSettings)",
                "-",
                "✓ Language Server (rad::ToggleLanguageServer)",
                "Restart Language Server (rad::RestartLanguageServer)",
                "Reimport Project (rad::ReimportProject)",
                "Set Build Root… (rad::SetBuildRoot)",
                "Clear Build Root (rad::ClearBuildRoot)",
                "Show Language Server Log (rad::ShowLanguageLog)",
            ]
        );
    }

    #[test]
    fn the_language_server_item_is_checked_only_while_the_server_is_on() {
        for server in [Some(false), None] {
            let items: Vec<String> = language_menu(server).items.iter().map(menu_text).collect();
            assert!(items.contains(&"Language Server (rad::ToggleLanguageServer)".to_string()));
            assert!(!items.iter().any(|t| t.starts_with("✓ ")), "{server:?}");
        }
    }

    #[test]
    fn counts_read_as_words() {
        assert_eq!(plural(1, "terminal session"), "1 terminal session");
        assert_eq!(plural(2, "terminal session"), "2 terminal sessions");
        assert_eq!(plural(0, "terminal session"), "0 terminal sessions");
    }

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
    fn each_shortcut_reaches_its_action() {
        // Stand-ins for the UI kit's editor bindings in the "Input" context (registered first).
        let mut bindings = vec![
            KeyBinding::new("cmd-shift-f", ShowReview, Some("Input")),
            KeyBinding::new("cmd-[", ShowReview, Some("Input")),
            KeyBinding::new("cmd-]", ShowReview, Some("Input")),
            KeyBinding::new("escape", ShowReview, Some("Input")),
            KeyBinding::new("down", ShowReview, Some("Input")),
            KeyBinding::new("up", ShowReview, Some("Input")),
            KeyBinding::new("down", ShowReview, Some("Diff")),
            KeyBinding::new("up", ShowReview, Some("Diff")),
        ];
        bindings.extend(key_bindings());
        let keymap = Keymap::new(bindings);
        let stack = |names: &[&str]| -> Vec<KeyContext> {
            names
                .iter()
                .map(|n| KeyContext::parse(n).unwrap())
                .collect()
        };
        let found = |key: &'static str, names: &[&str]| -> Option<Box<dyn Action>> {
            let keys = [Keystroke::parse(key).unwrap()];
            let (bindings, _) = keymap.bindings_for_input(&keys, &stack(names));
            bindings.first().map(|b| b.action().boxed_clone())
        };
        let does = |key: &'static str, names: &[&str], action: &dyn Action| {
            found(key, names).is_some_and(|a| a.partial_eq(action))
        };
        // GPUI tries the next binding when the action of one is passed on.
        let later = |key: &'static str, names: &[&str], action: &dyn Action| {
            let keys = [Keystroke::parse(key).unwrap()];
            let (bindings, _) = keymap.bindings_for_input(&keys, &stack(names));
            bindings
                .iter()
                .skip(1)
                .any(|b| b.action().partial_eq(action))
        };
        // The code editor; a search field in Browse is a plain "Input".
        let editor = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT, "Input mode=editor"];
        let search_field = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT, "Input"];
        let terminal = [
            "Root",
            WINDOW_CONTEXT,
            TERMINAL_VIEW_CONTEXT,
            TERMINAL_CONTEXT,
        ];
        let terminal_view = ["Root", WINDOW_CONTEXT, TERMINAL_VIEW_CONTEXT];
        let review = ["Root", WINDOW_CONTEXT, REVIEW_CONTEXT];
        let anywhere: [(&'static str, &dyn Action); 7] = [
            ("cmd-1", &ShowBrowse),
            ("cmd-2", &ShowReview),
            ("cmd-3", &ShowTerminal),
            ("cmd-p", &ToggleProjects),
            ("cmd-shift-p", &SelectProject),
            ("cmd-r", &Refresh),
            ("cmd-w", &CloseTab),
        ];
        for names in [&editor[..], &terminal[..], &terminal_view[..], &review[..]] {
            for (key, action) in anywhere {
                assert!(does(key, names, action), "{key} in {names:?}");
            }
        }
        // Window shortcuts work everywhere, also while a terminal has focus.
        for names in [&editor[..], &terminal[..], &terminal_view[..], &review[..]] {
            assert!(does("cmd-n", names, &NewWindow), "cmd-n in {names:?}");
            assert!(
                does("cmd-shift-w", names, &CloseWindow),
                "cmd-shift-w in {names:?}"
            );
            assert!(does("cmd-m", names, &Minimize), "cmd-m in {names:?}");
            assert!(does("cmd-`", names, &NextWindow), "cmd-` in {names:?}");
        }
        // ⌘T: the New Session tab, except in Review, where it opens and closes the Tree.
        assert!(does("cmd-t", &editor, &NewSession));
        assert!(does("cmd-t", &terminal, &NewSession));
        assert!(does("cmd-t", &terminal_view, &NewSession));
        assert!(does("cmd-t", &review, &ToggleTree));
        // ⌥1–⌥9 are no shortcuts: some keyboard layouts type [ ] { } | with ⌥ and a digit, in the
        // editor, a search field and the terminal program alike.
        let browse_view = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT];
        for key in [
            "alt-0", "alt-1", "alt-2", "alt-3", "alt-4", "alt-5", "alt-6", "alt-7", "alt-8",
            "alt-9",
        ] {
            for names in [
                &terminal[..],
                &terminal_view[..],
                &editor[..],
                &browse_view[..],
                &search_field[..],
                &review[..],
            ] {
                assert!(found(key, names).is_none(), "{key} in {names:?}");
            }
        }
        // ⇧⌘[ ⇧⌘]: the tab before and after, and the session before and after. RAD does not take
        // ⌘⌥← ⌘⌥→, nor ⌘↑ ⌘↓: the editor and the terminal program keep them.
        let not_rads = ["alt-cmd-left", "alt-cmd-right", "cmd-up", "cmd-down"];
        for names in [&editor[..], &browse_view[..], &search_field[..]] {
            assert!(does("cmd-{", names, &PreviousTab), "in {names:?}");
            assert!(does("cmd-}", names, &NextTab), "in {names:?}");
            for key in not_rads {
                assert!(found(key, names).is_none(), "{key} in {names:?}");
            }
        }
        // ⌃⌘↑ ⌃⌘↓: the file before and after in Browse's file tree. Review and Terminal do not take
        // them.
        for names in [&editor[..], &browse_view[..], &search_field[..]] {
            assert!(does("ctrl-cmd-up", names, &PreviousFile), "in {names:?}");
            assert!(does("ctrl-cmd-down", names, &NextFile), "in {names:?}");
        }
        for names in [&terminal[..], &terminal_view[..], &review[..]] {
            for key in ["ctrl-cmd-up", "ctrl-cmd-down"] {
                assert!(found(key, names).is_none(), "{key} in {names:?}");
            }
        }
        // ⌥⇧⌘[ ⌥⇧⌘]: move the editor tab one place. Review does not take them.
        for names in [&editor[..], &browse_view[..], &search_field[..]] {
            assert!(does("alt-cmd-{", names, &MoveTabLeft), "in {names:?}");
            assert!(does("alt-cmd-}", names, &MoveTabRight), "in {names:?}");
        }
        for key in ["alt-cmd-{", "alt-cmd-}"] {
            assert!(found(key, &review).is_none(), "{key} in Review");
        }
        // The same keys move the session tab, also while a terminal has focus.
        for names in [&terminal[..], &terminal_view[..]] {
            assert!(does("alt-cmd-{", names, &MoveSessionLeft), "in {names:?}");
            assert!(does("alt-cmd-}", names, &MoveSessionRight), "in {names:?}");
        }
        for names in [&terminal[..], &terminal_view[..]] {
            assert!(does("cmd-{", names, &PreviousSession), "in {names:?}");
            assert!(does("cmd-}", names, &NextSession), "in {names:?}");
            for key in not_rads {
                assert!(found(key, names).is_none(), "{key} in {names:?}");
            }
        }
        // ⌘D ⇧⌘D split the shown session's tab; ⌘[ ⌘] give the focus to its other half.
        for names in [&terminal[..], &terminal_view[..]] {
            assert!(does("cmd-d", names, &SplitRight), "in {names:?}");
            assert!(does("cmd-shift-d", names, &SplitDown), "in {names:?}");
            assert!(does("cmd-[", names, &SwitchHalf), "in {names:?}");
            assert!(does("cmd-]", names, &SwitchHalf), "in {names:?}");
        }
        for names in [
            &editor[..],
            &browse_view[..],
            &search_field[..],
            &review[..],
        ] {
            assert!(found("cmd-d", names).is_none(), "cmd-d in {names:?}");
            assert!(
                found("cmd-shift-d", names).is_none(),
                "cmd-shift-d in {names:?}"
            );
        }
        for key in ["alt-cmd-left", "cmd-{", "cmd-up"] {
            assert!(found(key, &review).is_none(), "{key} in Review");
        }
        // ⌘↓: Open in Browse from Review, as IntelliJ's Jump to Source. The commit message field
        // keeps its own ⌘↓, because its "Input" context is deeper.
        assert!(does("cmd-down", &review, &OpenInBrowse));
        // ↓ ↑: the next and the previous change in Review's list. A field, such as the commit
        // message, and the diff keep their own ↓ ↑.
        assert!(does("down", &review, &NextChange));
        assert!(does("up", &review, &PreviousChange));
        for inner in ["Input", "Diff"] {
            let names = ["Root", WINDOW_CONTEXT, REVIEW_CONTEXT, inner];
            assert!(!does("down", &names, &NextChange), "down in {inner}");
            assert!(!does("up", &names, &PreviousChange), "up in {inner}");
        }
        for names in [
            &editor[..],
            &browse_view[..],
            &terminal[..],
            &terminal_view[..],
        ] {
            assert!(!does("down", names, &NextChange), "down in {names:?}");
        }
        // ⌘L: Go to Line in Browse, as in IntelliJ.
        assert!(does("cmd-l", &editor, &GoToLine));
        assert!(does("cmd-l", &browse_view, &GoToLine));
        assert!(found("cmd-l", &terminal).is_none());
        assert!(found("cmd-l", &review).is_none());
        // ⌘= ⌘- ⌘0: the code font, from every view. A focused terminal gets them, and changes
        // its own font (Ghostty's keys).
        let font: [(&'static str, &dyn Action); 4] = [
            ("cmd-=", &IncreaseFontSize),
            ("cmd-+", &IncreaseFontSize),
            ("cmd--", &DecreaseFontSize),
            ("cmd-0", &ResetFontSize),
        ];
        for (key, action) in font {
            for names in [
                &editor[..],
                &browse_view[..],
                &review[..],
                &terminal_view[..],
            ] {
                assert!(does(key, names, action), "{key} in {names:?}");
            }
            assert!(
                found(key, &terminal).is_none(),
                "{key} reaches the terminal"
            );
        }
        // In a picture, ⌘= ⌘+ ⌘- ⌘0 zoom it; elsewhere they still change the code font.
        let browse_picture = ["Root", WINDOW_CONTEXT, BROWSE_CONTEXT, PICTURE_CONTEXT];
        let review_picture = ["Root", WINDOW_CONTEXT, REVIEW_CONTEXT, PICTURE_CONTEXT];
        let zoom: [(&'static str, &dyn Action); 4] = [
            ("cmd-=", &ZoomInPicture),
            ("cmd-+", &ZoomInPicture),
            ("cmd--", &ZoomOutPicture),
            ("cmd-0", &FitPicture),
        ];
        for (key, action) in zoom {
            for names in [&browse_picture[..], &review_picture[..]] {
                assert!(does(key, names, action), "{key} in {names:?}");
            }
        }
        // ⌘K in a focused terminal clears it (Ghostty's key).
        assert!(found("cmd-k", &terminal_view).is_none());
        // ⌘Enter in the commit message goes to the message field, which commits.
        let message = ["Root", WINDOW_CONTEXT, REVIEW_CONTEXT, "Input"];
        assert!(found("cmd-enter", &message).is_none());
        // Enter in Language Settings and Agent Settings saves, also on a check box or a button.
        let settings = ["Root", "Dialog", "DialogContent", SETTINGS_CONTEXT];
        assert!(does("enter", &settings, &Confirm { secondary: false }));
        // ⌘E: edit mode in Browse. Review opens the file of the selected row there, in edit mode.
        for names in [&editor[..], &browse_view[..], &review[..], &message[..]] {
            assert!(does("cmd-e", names, &ToggleEditMode), "cmd-e in {names:?}");
        }
        for names in [&terminal[..], &terminal_view[..]] {
            assert!(found("cmd-e", names).is_none(), "cmd-e in {names:?}");
        }
        let browse: [(&'static str, &dyn Action); 10] = [
            ("alt-cmd-c", &CopyReference),
            ("cmd-s", &SaveFile),
            ("cmd-k", &QuickOpen),
            ("cmd-shift-f", &FindInProject),
            ("cmd-b", &GoToDefinition),
            ("cmd-u", &FindReferences),
            ("cmd-o", &ToggleOutline),
            ("cmd-shift-v", &TogglePreview),
            ("cmd-g", &FindNext),
            ("cmd-shift-g", &FindPrevious),
        ];
        for (key, action) in browse {
            assert!(does(key, &editor, action), "{key} in the editor");
            assert!(found(key, &review).is_none(), "{key} is for Browse only");
            assert!(
                found(key, &terminal).is_none(),
                "{key} reaches the terminal"
            );
        }
        // Browse has no Back and Forward: ⌘[ and ⌘] are the editor's own Outdent and Indent.
        for key in ["cmd-[", "cmd-]"] {
            assert!(does(key, &editor, &ShowReview), "{key} in the editor");
            assert!(found(key, &browse_view).is_none(), "{key} in Browse");
        }
        // Also in the find field, where Enter and ⇧Enter do the same.
        assert!(does("cmd-g", &search_field, &FindNext));
        assert!(does("cmd-shift-g", &search_field, &FindPrevious));
        for old in [
            "ctrl-cmd-s",
            "cmd-shift-o",
            "f12",
            "shift-f12",
            "alt-f7",
            "ctrl--",
            "ctrl-shift--",
            "cmd-shift-b",
            "ctrl-g",
        ] {
            assert!(found(old, &editor).is_none(), "{old} is gone");
            assert!(found(old, &review).is_none(), "{old} is gone");
        }
        // Esc closes Find in Project, as its X does: on its buttons, and in its field after the
        // field's own Escape, which passes it on when it has nothing to undo.
        let find = [
            "Root",
            WINDOW_CONTEXT,
            BROWSE_CONTEXT,
            FIND_IN_PROJECT_CONTEXT,
        ];
        let find_field = [
            "Root",
            WINDOW_CONTEXT,
            BROWSE_CONTEXT,
            FIND_IN_PROJECT_CONTEXT,
            "Input",
        ];
        assert!(does("escape", &find, &CloseFindInProject));
        assert!(!does("escape", &find_field, &CloseFindInProject));
        assert!(later("escape", &find_field, &CloseFindInProject));
        assert!(found("escape", &browse_view).is_none());
        assert!(!later("escape", &editor, &CloseFindInProject));
    }

    #[test]
    fn a_step_goes_to_the_next_or_previous_item_and_round_at_the_ends() {
        assert_eq!(step_index(Some(0), 3, true), Some(1));
        assert_eq!(step_index(Some(2), 3, true), Some(0));
        assert_eq!(step_index(Some(1), 3, false), Some(0));
        assert_eq!(step_index(Some(0), 3, false), Some(2));
        assert_eq!(step_index(Some(0), 1, true), Some(0));
        // Without a current item: the first going forward, the last going back.
        assert_eq!(step_index(None, 3, true), Some(0));
        assert_eq!(step_index(None, 3, false), Some(2));
        assert_eq!(step_index(None, 0, true), None);
        assert_eq!(step_index(Some(0), 0, false), None);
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

    /// RAD's window, but not on the screen. Its config and its data are in `dir`.
    fn open_rad(dir: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
            cx.bind_keys(key_bindings());
            cx.set_global(UiTheme::load(dir, DEFAULT_THEME).0);
            let projects = cx.new(|cx| {
                let mut projects = Projects::load(dir.into(), cx);
                projects.stop_watching();
                projects
            });
            let language = cx.new(|cx| LanguageManager::new(projects.clone(), dir, cx));
            cx.set_global(AppProjects(projects));
            cx.set_global(AppLanguage(language));
            windows::open_saved(cx);
        });
        cx.run_until_parked();
        cx.windows()[0]
    }

    fn dialog_is_open(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
        cx.update_window(window, |_, window, cx| window.has_active_dialog(cx))
            .unwrap()
    }

    #[gpui_kit::test]
    fn enter_takes_the_main_button_of_a_question_and_esc_takes_none(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let window = open_rad(dir.path(), cx);
        for (key, times) in [("enter", 1), ("escape", 0)] {
            let deleted = cx.update(|cx| cx.new(|_| 0));
            cx.update_window(window, |_, window, cx| {
                deleted.update(cx, |_, cx| {
                    confirm("Delete?", "", "Delete", |n, _, _| *n += 1, window, cx)
                })
            })
            .unwrap();
            assert!(dialog_is_open(window, cx));
            cx.update_window(window, |_, window, cx| window.press(key, cx))
                .unwrap();
            assert!(!dialog_is_open(window, cx), "{key} closes the question");
            assert_eq!(cx.read(|cx| *deleted.read(cx)), times, "{key}");
        }
    }

    #[gpui_kit::test]
    fn enter_on_a_check_box_saves_agent_settings(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let window = open_rad(dir.path(), cx);
        cx.dispatch_action(window, OpenAgentSettings);
        cx.update_window(window, |_, window, cx| {
            let claude = ("agent-enabled", 0usize);
            assert_eq!(window.find(claude).focused(), Some(true));
            window.press("space", cx);
            assert_eq!(window.find(claude).checked(), Some(false));
            window.press("enter", cx);
        })
        .unwrap();
        let saved = std::fs::read(dir.path().join("config.json")).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(saved["agents"]["claude"]["enabled"], false);
        assert!(!dialog_is_open(window, cx));
    }

    #[gpui_kit::test]
    fn a_long_note_keeps_the_choose_buttons_in_line(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        // The note under the first field, "… was not found", is longer than the dialog is wide.
        let command = "/no-such-folder".repeat(10);
        let config = serde_json::json!({"language_servers": {"java": {"command": command}}});
        std::fs::write(dir.path().join("config.json"), config.to_string()).unwrap();
        let window = open_rad(dir.path(), cx);
        cx.dispatch_action(window, OpenLanguageSettings);
        cx.update_window(window, |_, window, _| {
            let dialog = window.within("dialog").find("surface").bounds().right();
            let first = window.find("choose-jdtls").bounds().right();
            assert!(first < dialog, "{first} is not inside the dialog, {dialog}");
            for id in [
                "choose-java-home",
                "choose-kotlin",
                "choose-kotlin-home",
                "choose-typescript",
                "choose-rust-analyzer",
            ] {
                assert_eq!(window.find(id).bounds().right(), first, "{id}");
            }
        })
        .unwrap();
    }

    const DEMO: &str = "58962e50-c905-4296-b42f-801a447977af";

    /// `dir` gets the project `demo` with `files`, all open in Browse. Gives the project folder.
    fn open_files_in_browse(dir: &Path, files: &[&str]) -> std::path::PathBuf {
        let root = dir.join("demo");
        std::fs::create_dir_all(&root).unwrap();
        let docs: Vec<_> = files
            .iter()
            .map(|name| {
                std::fs::write(root.join(name), *name).unwrap();
                serde_json::json!({"uri": format!("file://{}", root.join(name).display())})
            })
            .collect();
        let projects = serde_json::json!({
            "schema_version": 2,
            "projects": [{"id": DEMO, "name": "demo", "root": root}],
            "windows": [{"open": [DEMO], "ui": {"active_view": "browse", "selected_project": DEMO}}],
            "project_ui": {DEMO: {"open_documents": docs}},
        });
        std::fs::write(dir.join("projects.json"), projects.to_string()).unwrap();
        root
    }

    /// The names of the files that Browse has open, as `projects.json` keeps them.
    fn files_open_in_browse(dir: &Path, cx: &mut TestAppContext) -> Vec<String> {
        cx.update(|cx| {
            let projects = cx.global::<AppProjects>().0.clone();
            projects.update(cx, |p, _| p.save_now());
        });
        let saved = std::fs::read(dir.join("projects.json")).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        let docs = saved["project_ui"][DEMO]["open_documents"]
            .as_array()
            .cloned();
        docs.unwrap_or_default()
            .iter()
            .map(|d| {
                d["uri"]
                    .as_str()
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    /// Right-clicks `target` and clicks item `item` of the menu that opens.
    fn menu_item(
        window: AnyWindowHandle,
        target: impl Into<ElementId>,
        item: usize,
        cx: &mut TestAppContext,
    ) {
        let target = target.into();
        cx.update_window(window, |_, window, cx| window.right_click(target, cx))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(item, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_menu_of_a_tab_closes_the_other_tabs_or_all_tabs(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        open_files_in_browse(&dir, &["a.txt", "b.txt", "c.txt"]);
        let window = open_rad(&dir, cx);
        // Close Tab, Close Other Tabs, Close All Tabs.
        menu_item(window, ("tab", 1usize), 1, cx);
        assert_eq!(files_open_in_browse(&dir, cx), ["b.txt"]);
        menu_item(window, ("tab", 0usize), 2, cx);
        assert!(files_open_in_browse(&dir, cx).is_empty());
    }

    #[gpui_kit::test]
    fn new_file_in_the_menu_of_a_tree_row_makes_the_file_and_opens_it(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let root = open_files_in_browse(&dir, &["a.txt"]);
        let window = open_rad(&dir, cx);
        // The row of a.txt; New File… is the first item.
        menu_item(window, ("tree-row", 0usize), 0, cx);
        cx.update_window(window, |_, window, cx| {
            window.input("notes/todo.md", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(root.join("notes/todo.md").is_file());
        assert_eq!(files_open_in_browse(&dir, cx), ["a.txt", "todo.md"]);
    }

    /// Presses `keys` one after the other; the window draws after each, as on the screen.
    fn press(window: AnyWindowHandle, keys: &[&str], cx: &mut TestAppContext) {
        for key in keys {
            cx.update_window(window, |_, window, cx| {
                window.press(key, cx);
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
    }

    #[gpui_kit::test]
    fn undo_works_after_edit_mode_ends_and_starts_again(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let file = open_files_in_browse(&dir, &["a.txt"]).join("a.txt");
        let window = open_rad(&dir, cx);
        cx.update_window(window, |_, window, cx| window.click(("tab", 0usize), cx))
            .unwrap();
        press(window, &["cmd-e"], cx);
        cx.update_window(window, |_, window, cx| window.input("Q", cx))
            .unwrap();
        // ⌘E saves the typed Q and ends edit mode.
        press(window, &["cmd-e"], cx);
        let typed = std::fs::read_to_string(&file).unwrap();
        assert!(typed.contains('Q'), "{typed:?}");
        // ⌘E again, ⌘Z takes the Q back, and ⌘E saves that.
        press(window, &["cmd-e", "cmd-z", "cmd-e"], cx);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a.txt");
    }

    /// Makes `root` a repository whose origin is on GitHub, with its files in one commit. Gives
    /// the commit's id.
    fn commit_all(root: &Path) -> String {
        use crate::review::commit::tests::git_ok;
        git_ok(root, &["init", "-q"]);
        git_ok(root, &["remote", "add", "origin", "git@github.com:o/r.git"]);
        git_ok(root, &["add", "-A"]);
        let user = [
            "-c",
            "user.name=RAD Test",
            "-c",
            "user.email=test@example.invalid",
        ];
        let commit = ["-c", "commit.gpgsign=false", "commit", "-qm", "files"];
        git_ok(root, &[&user[..], &commit[..]].concat());
        git_ok(root, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// Dispatches `action` in `window`, waits, and gives the text on the (test) clipboard.
    fn copied(
        window: AnyWindowHandle,
        action: Box<dyn Action>,
        cx: &mut TestAppContext,
    ) -> Option<String> {
        cx.update_window(window, |_, window, cx| window.dispatch_action(action, cx))
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| cx.read_from_clipboard())
            .and_then(|c| c.text())
    }

    #[gpui_kit::test]
    fn copy_github_link_copies_the_link_of_the_file_at_the_last_commit(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let root = open_files_in_browse(&dir, &["a.txt"]);
        let head = commit_all(&root);
        let window = open_rad(&dir, cx);
        cx.update_window(window, |_, window, cx| window.click(("tab", 0usize), cx))
            .unwrap();
        let page = format!("https://github.com/o/r/blob/{head}/a.txt");
        assert_eq!(
            copied(window, Box::new(CopyGitHubLink), cx),
            Some(page.clone())
        );
        press(window, &["cmd-a"], cx);
        assert_eq!(
            copied(window, Box::new(CopyGitHubLink), cx),
            Some(format!("{page}?plain=1#L1"))
        );
    }

    #[gpui_kit::test]
    fn the_selected_branch_and_the_one_under_the_pointer_have_checkout_and_update(
        cx: &mut TestAppContext,
    ) {
        use crate::review::commit::tests::git_ok;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let root = open_files_in_browse(&dir, &["a.txt"]);
        git_ok(&dir, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git_ok(&root, &["init", "-q", "-b", "main"]);
        let origin = dir.join("origin.git");
        git_ok(
            &root,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git_ok(&root, &["add", "-A"]);
        let commit = [
            "-c",
            "user.name=RAD Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "files",
        ];
        git_ok(&root, &commit);
        git_ok(&root, &["branch", "feature"]);
        git_ok(&root, &["branch", "solo"]);
        git_ok(&root, &["push", "-q", "-u", "origin", "main", "feature"]);
        let window = open_rad(&dir, cx);
        press(window, &["cmd-2"], cx);
        let shown = |id: &'static str, cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, _| window.try_find(id).is_some())
                .unwrap()
        };
        let act = |cx: &mut TestAppContext, f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .unwrap();
            cx.run_until_parked();
        };
        let age = |row: &'static str, cx: &mut TestAppContext| {
            let row = ElementId::Name(row.into());
            cx.update_window(window, |_, window, _| {
                let texts = gpui_kit::base::test_support::texts(window);
                (texts.iter()).any(|t| t.path().contains(&row) && t.text().ends_with(" ago"))
            })
            .unwrap()
        };
        act(cx, &|window, cx| window.click("review-branches", cx));
        assert!(
            !shown("checkout-feature", cx),
            "no row is selected or under the pointer"
        );
        act(cx, &|window, cx| window.hover("branch-feature", cx));
        for id in ["checkout-feature", "update-feature"] {
            assert!(shown(id, cx), "{id}");
        }
        assert!(
            !shown("checkout-main", cx),
            "the checked-out branch keeps its age"
        );
        assert!(age("branch-main", cx) && age("branch-solo", cx));
        assert!(
            !age("branch-feature", cx),
            "the buttons are in place of the age"
        );
        act(cx, &|window, cx| window.click("branch-solo", cx));
        act(cx, &|window, cx| window.hover("review-branches", cx));
        assert!(shown("checkout-solo", cx), "the selected row");
        assert!(
            !shown("checkout-feature", cx),
            "no longer under the pointer"
        );
        assert!(age("branch-feature", cx) && !age("branch-solo", cx));
        let update_off = cx
            .update_window(window, |_, window, _| window.find("update-solo").disabled())
            .unwrap();
        assert_eq!(update_off, Some(true), "solo follows no remote branch");
        act(cx, &|window, cx| window.hover("branch-feature", cx));
        act(cx, &|window, cx| window.click("update-feature", cx));
        assert!(
            shown("checkout-solo", cx),
            "a click on a button does not pick its row"
        );
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        act(cx, &|window, cx| window.click("checkout-solo", cx));
        let head = git_ok(&root, &["rev-parse", "--abbrev-ref", "HEAD"]);
        assert_eq!(head.trim(), "solo");
        let text = std::fs::read_to_string(root.join("a.txt")).unwrap();
        assert_eq!(text, "changed\n", "Checkout takes the changes along");
        assert!(!shown("checkout-solo", cx), "solo is checked out now");
    }

    #[gpui_kit::test]
    fn copy_diff_copies_the_diff_of_the_rows_as_review_shows_it(cx: &mut TestAppContext) {
        use crate::review::commit::tests::p;
        use crate::review::git::Category;
        use crate::review::view::CopyDiff;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let root = open_files_in_browse(&dir, &["a.txt"]);
        commit_all(&root);
        std::fs::write(root.join("a.txt"), "a changed\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        let window = open_rad(&dir, cx);
        press(window, &["cmd-2"], cx);
        let copy = |category, paths| {
            let worktree = root.clone();
            Box::new(CopyDiff {
                worktree,
                category,
                paths,
            })
        };
        let changed = copied(window, copy(Category::Changes, Some(vec![p("a.txt")])), cx);
        let changed = changed.unwrap_or_default();
        assert!(changed.contains("+a changed"), "{changed}");
        assert!(!changed.contains("new.txt"), "{changed}");
        let new = copied(window, copy(Category::Untracked, None), cx).unwrap_or_default();
        assert!(new.contains("+new"), "{new}");
        assert!(!new.contains("a changed"), "{new}");
    }
}
