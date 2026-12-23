use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    label::Label,
    link::Link,
    menu::{PopupMenu, PopupMenuItem},
    notification::Notification,
    popover::Popover,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

mod projects_bar;

/// Title bar icon buttons, as tall as the view tabs; the kit draws their icons at 18 px.
const TITLE_ICON_BUTTON: Pixels = px(24.);

use super::layout::{self, Fit, FittedLayout, PROJECTS_BAR};
use super::settings::{AgentSettingsView, LanguageSettingsView};
use super::*;
use crate::browse::BrowseView;
use crate::config::UiTheme;
use crate::projects::model::{ProjectId, SavedBounds, ViewKind};
use crate::projects::session::{Discovery, Session, SessionEvent};
use crate::projects::shared::{AppProjects, WindowKey};
use crate::review::view::ReviewView;
use crate::terminal::panel::TerminalPanel;
use gpui_libghostty::TerminalTheme;

pub struct RadWindow {
    session: Entity<Session>,
    browse: Entity<BrowseView>,
    terminal: Entity<TerminalPanel>,
    review: Entity<ReviewView>,
    focus: FocusHandle,
    /// Set after the user confirmed closing; lets the next close request through.
    closing_confirmed: bool,
    /// Set by `shutdown`, which runs only once.
    shut_down: bool,
    /// Problems in config.json already shown; shown again only when they change.
    config_notes: Vec<String>,
    /// The shared settings that this window's views show: the theme (name, file text, terminal
    /// colors), the file tree options, and the shown agents.
    theme_shown: (String, String, Option<TerminalTheme>),
    tree_shown: crate::config::TreeOptions,
    agents_shown: crate::config::Agents,
    /// The Projects bar and the view beside it.
    main_layout: FittedLayout,
    /// The menu of the project chooser in the title bar while it is open, and its dismissal.
    project_menu: Option<(Entity<PopupMenu>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl RadWindow {
    fn toggle_projects(&mut self, _: &ToggleProjects, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.update_ui(cx, |ui| ui.sidebar_visible = !ui.sidebar_visible)
        });
        cx.notify();
    }

    /// View → Theme: applies the theme and saves its name in `config.json`.
    fn set_theme(&mut self, action: &SetTheme, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.session.read(cx).config_dir.clone();
        if let Err(e) = crate::config::update_theme(&dir, &action.name) {
            window.push_notification(
                Notification::error(format!("Could not save the theme: {e}")),
                cx,
            );
        }
        let (theme, notes) = UiTheme::load(&dir, &action.name);
        for n in notes {
            window.push_notification(Notification::error(n), cx);
        }
        self.use_theme(theme, cx);
    }

    /// View → Show Build Folders, Show Hidden Files and Compact Folders: `flip` turns one file
    /// tree option on or off, and the options are saved in `config.json`.
    fn flip_tree_option(
        &mut self,
        flip: impl FnOnce(&mut crate::config::TreeOptions),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut options = crate::config::tree_options(cx);
        flip(&mut options);
        let dir = self.session.read(cx).config_dir.clone();
        crate::app::save_tree_options(&dir, options, window, cx);
    }

    /// Gives the agent settings to every window.
    fn use_agents(&mut self, agents: crate::config::Agents, cx: &mut Context<Self>) {
        cx.set_global(agents);
    }

    /// Applies `theme` when it differs from the current one, and lists the themes in the menu.
    /// Every window then takes its colors (see `theme_changed`).
    fn use_theme(&mut self, theme: UiTheme, cx: &mut Context<Self>) {
        let current = cx.global::<UiTheme>();
        let menus = current.name != theme.name || current.names != theme.names;
        let changed = current.name != theme.name || current.source != theme.source;
        if changed {
            crate::config::apply_theme(&theme, cx);
        }
        cx.set_global(theme);
        if menus {
            crate::app::set_menus(cx);
        }
    }

    /// The theme changed (in any window): this window's terminals take its colors, and the
    /// window draws again.
    fn theme_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = cx.global::<UiTheme>();
        let shown = (theme.name.clone(), theme.source.clone(), theme.terminal);
        if shown == self.theme_shown {
            return;
        }
        if shown.2 != self.theme_shown.2 {
            self.terminal.update(cx, |t, cx| t.apply_theme(shown.2, cx));
        }
        self.theme_shown = shown;
        window.refresh();
    }

    /// The file tree options changed (in any window): this window's file trees follow.
    fn tree_changed(&mut self, cx: &mut Context<Self>) {
        let options = crate::config::tree_options(cx);
        if options != self.tree_shown {
            self.tree_shown = options;
            self.browse
                .update(cx, |b, cx| b.set_tree_options(options, cx));
        }
    }

    /// An agent was shown or hidden (in any window): this window's Terminal view follows.
    fn agents_changed(&mut self, cx: &mut Context<Self>) {
        let agents = crate::config::agents(cx);
        if agents != self.agents_shown {
            self.agents_shown = agents;
            self.terminal.update(cx, |t, cx| {
                t.load_past(cx);
                cx.notify();
            });
        }
    }

    /// Reads config.json again, so a hand edit applies when the window becomes active.
    fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.session.read(cx).config_dir.clone();
        let (config, loaded) = crate::config::load(&dir);
        let (theme, theme_notes) = UiTheme::load(&dir, &config.theme);
        cx.set_global(crate::config::CommitMessage(config.commit_message.clone()));
        cx.set_global(crate::config::ShellCommands(config.shell_commands.clone()));
        if config.show_hex_colors != crate::config::show_hex_colors(cx) {
            crate::app::use_hex_colors(config.show_hex_colors, cx);
        }
        if config.soft_wrap != crate::config::soft_wrap(cx) {
            crate::app::use_soft_wrap(config.soft_wrap, cx);
        }
        if config.trim_edited_lines != crate::config::trim_edited_lines(cx) {
            crate::app::use_trim_edited_lines(config.trim_edited_lines, cx);
        }
        if config.tree != crate::config::tree_options(cx) {
            crate::app::use_tree_options(config.tree, cx);
        }
        if config.agents != crate::config::agents(cx) {
            self.use_agents(config.agents.clone(), cx);
        }
        let mut notes = loaded.all();
        notes.extend(theme_notes);
        self.use_theme(theme, cx);
        notes.extend(crate::config::apply_code_font(&config.code_font, cx));
        // Server settings apply only from a usable section; otherwise the running ones stay.
        let usable = loaded.file.is_none() && loaded.language_servers.is_none();
        let servers = usable.then(|| config.language_servers.clone());
        let note = loaded.file.clone().or(loaded.language_servers);
        let language = self.browse.read(cx).language.clone();
        language.update(cx, |l, cx| l.apply_settings(servers, note, cx));
        if notes != self.config_notes {
            for n in &notes {
                window.push_notification(Notification::error(n.clone()), cx);
            }
            self.config_notes = notes;
        }
        // The code font is part of the UI kit's theme: every window draws again.
        cx.refresh_windows();
    }

    /// The window `key` of `Projects`; `notices` show once it is open.
    pub fn new(
        key: WindowKey,
        notices: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let projects = cx.global::<AppProjects>().0.clone();
        let session = cx.new(|cx| Session::new(projects, key, cx));
        let browse = cx.new(|cx| BrowseView::new(session.clone(), window, cx));
        let terminal = cx.new(|cx| TerminalPanel::new(session.clone(), browse.clone(), cx));
        let review = cx.new(|cx| ReviewView::new(session.clone(), browse.clone(), window, cx));
        let subs = vec![
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&terminal, |_, _, cx| cx.notify()),
            // Shared settings changed in any window.
            cx.observe_global_in::<UiTheme>(window, |this, window, cx| {
                this.theme_changed(window, cx)
            }),
            cx.observe_global_in::<crate::config::TreeOptions>(window, |this, _, cx| {
                this.tree_changed(cx)
            }),
            cx.observe_global_in::<crate::config::ShowHexColors>(window, |this, _, cx| {
                this.browse.update(cx, |b, cx| b.hex_colors_changed(cx));
                this.review.update(cx, |_, cx| cx.notify());
            }),
            cx.observe_global_in::<crate::config::SoftWrap>(window, |this, window, cx| {
                this.browse
                    .update(cx, |b, cx| b.soft_wrap_changed(window, cx));
            }),
            cx.observe_global_in::<crate::config::Agents>(window, |this, _, cx| {
                this.agents_changed(cx)
            }),
            cx.subscribe_in(
                &session,
                window,
                |this, _, ev: &SessionEvent, window, cx| {
                    if let SessionEvent::SelectionChanged = ev {
                        this.update_title(window, cx);
                        this.show_language_server(window, cx);
                        // The project can show another view. Also when another window or a closed
                        // project changed the selection, typing goes to that view.
                        if !window.has_active_dialog(cx) {
                            this.focus_current_view(window, cx)
                        }
                    }
                },
            ),
            // If the focused element disappears (for example a closed tab), refocus the view.
            cx.on_focus_lost(window, |this, window, cx| {
                this.focus_current_view(window, cx)
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                // Refresh on focus recovers from missed or coalesced file events.
                if window.is_window_active() {
                    this.session
                        .update(cx, |s, cx| s.request_refresh(false, cx));
                    this.reload_config(window, cx);
                    this.show_language_server(window, cx);
                }
            }),
            // GPUI keeps a tooltip while the pointer is in the bounds its element had when the
            // tooltip came, and a resize sends no mouse event. So after a resize that leaves the
            // pointer outside the window, a move to outside the window lets the tooltip go.
            cx.observe_window_bounds(window, |_, window, cx| {
                let viewport = Bounds::new(Point::default(), window.viewport_size());
                if viewport.contains(&window.mouse_position()) || window.last_input_was_keyboard() {
                    return;
                }
                window.defer(cx, |window, cx| {
                    let modifiers = window.modifiers();
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: point(px(-1.), px(-1.)),
                            pressed_button: None,
                            modifiers,
                        }),
                        cx,
                    );
                });
            }),
        ];
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.should_close(window, cx))
                .unwrap_or(true)
        });
        let this = Self {
            session,
            browse,
            terminal,
            review,
            focus: cx.focus_handle(),
            closing_confirmed: false,
            shut_down: false,
            config_notes: Vec::new(),
            theme_shown: {
                let theme = cx.global::<UiTheme>();
                (theme.name.clone(), theme.source.clone(), theme.terminal)
            },
            tree_shown: crate::config::tree_options(cx),
            agents_shown: crate::config::agents(cx),
            main_layout: FittedLayout::default(),
            project_menu: None,
            _subscriptions: subs,
        };
        this.update_title(window, cx);
        // Root (dialogs, notifications) is created after this view; finish setup once it exists.
        cx.defer_in(window, |this, window, cx| {
            let view = this.session.read(cx).ui(cx).active_view;
            this.apply_view(view, window, cx);
            for n in notices {
                window.push_notification(Notification::error(n), cx);
            }
        });
        this
    }

    fn update_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.session.read(cx);
        let title = s
            .selected_project(cx)
            .and_then(|id| s.store(cx).project(id))
            .map(|p| format!("{} — RAD", p.name))
            .unwrap_or_else(|| "RAD".into());
        window.set_window_title(&title);
    }

    fn apply_view(&mut self, view: ViewKind, window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.set_active_view(view, cx));
        self.terminal.update(cx, |t, cx| t.view_changed(cx));
        self.focus_current_view(window, cx);
        cx.notify();
    }

    /// Puts keyboard focus on something the current view draws, so shortcuts and menus work.
    fn focus_current_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.read(cx).ui(cx).active_view {
            ViewKind::Browse => self.browse.update(cx, |b, cx| b.focus_main(window, cx)),
            ViewKind::Review => self.review.update(cx, |r, cx| r.focus(window, cx)),
            ViewKind::Terminal => self.terminal.update(cx, |t, cx| t.focus_active(window, cx)),
        }
    }

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing_confirmed {
            return true;
        }
        // A file that cannot be saved keeps the window open; a note says why.
        if !self.save_files(None, window, cx) {
            return false;
        }
        let running = self.terminal.read(cx).running_count();
        if running == 0 {
            self.finish_close(window, cx);
            return true;
        }
        self.confirm_terminate_all(running, CloseKind::Window, window, cx);
        false
    }

    /// The window closes: with other windows open, its projects close and RAD forgets it; the
    /// last window is saved, so the next start opens it again.
    fn finish_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shutdown(window, cx);
        let (projects, key) = {
            let s = self.session.read(cx);
            (s.projects.clone(), s.key)
        };
        if super::windows::count(cx) > 1 {
            projects.update(cx, |p, cx| p.forget_window(key, cx));
        } else {
            projects.update(cx, |p, _| p.save_now());
        }
        super::windows::unregister(key, cx);
    }

    /// Saves the window's place, Browse's unsaved changes and Browse state, and stops its
    /// terminal sessions. Runs once.
    pub fn shutdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.save_files(None, window, cx);
        let bounds = saved_bounds(window, cx);
        self.session.update(cx, |s, cx| s.set_bounds(bounds, cx));
        self.browse.update(cx, |b, cx| b.save_ui(cx));
        self.terminal.update(cx, |t, cx| t.terminate_all(cx));
        self.browse.update(cx, |b, cx| b.release(cx));
    }

    pub fn running_sessions(&self, cx: &App) -> usize {
        self.terminal.read(cx).running_count()
    }

    /// Writes Browse's unsaved changes into their files: of `projects`, or of all. False when a
    /// file could not be written; a note says which.
    pub fn save_files(
        &mut self,
        projects: Option<&[ProjectId]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.browse
            .update(cx, |b, cx| b.save_all(projects, window, cx))
    }

    pub fn running_for_project(&self, id: ProjectId, cx: &App) -> usize {
        self.terminal.read(cx).running_for_project(id)
    }

    pub fn terminate_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        self.terminal
            .update(cx, |t, cx| t.terminate_project(id, cx));
    }

    /// Quit with `running` terminal sessions in all windows: asks first.
    pub fn confirm_quit(&mut self, running: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_terminate_all(running, CloseKind::Quit, window, cx);
    }

    fn confirm_terminate_all(
        &mut self,
        running: usize,
        kind: CloseKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, ok) = match kind {
            CloseKind::Window => ("Close the RAD window?", "Terminate and Close"),
            CloseKind::Quit => ("Quit RAD?", "Terminate and Quit"),
        };
        let text = format!(
            "{} {} still running. Their processes will be stopped.",
            plural(running, "terminal session"),
            if running == 1 { "is" } else { "are" }
        );
        confirm(
            title,
            text,
            ok,
            move |this, window, cx| {
                this.closing_confirmed = true;
                match kind {
                    CloseKind::Quit => cx.quit(),
                    CloseKind::Window => {
                        this.finish_close(window, cx);
                        window.remove_window();
                    }
                }
            },
            window,
            cx,
        );
    }

    /// Terminal: asks for the session's new name in the Rename Session dialog.
    fn rename_session(&mut self, a: &RenameSession, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal
            .update(cx, |t, cx| t.start_rename(a.id, window, cx));
    }

    /// ⌘W closes the active editor tab in Browse and the selected tab in Terminal (asking first
    /// when its session runs). It never closes the window.
    fn close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.read(cx).ui(cx).active_view {
            ViewKind::Browse => self
                .browse
                .update(cx, |b, cx| b.close_active_tab(window, cx)),
            ViewKind::Terminal => self.terminal.update(cx, |t, cx| t.close_active(window, cx)),
            ViewKind::Review => {}
        }
    }

    fn on_close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    fn add_project(&mut self, _: &AddProject, _: &mut Window, cx: &mut Context<Self>) {
        self.add_projects_to(None, cx);
    }

    fn remove_selected_project(
        &mut self,
        _: &RemoveProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.session.read(cx).selected_project(cx) {
            self.request_remove_project(id, window, cx);
        }
    }

    fn request_remove_project(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self
            .session
            .read(cx)
            .store(cx)
            .project(id)
            .map(|p| p.name.clone())
        else {
            return;
        };
        // A file that cannot be saved keeps the project; a note says why. Another window that
        // has the project saves its files when the project closes there.
        if self.other_owner(id, cx).is_none() && !self.save_files(Some(&[id]), window, cx) {
            return;
        }
        let running = match self.other_owner(id, cx) {
            Some(view) => view.read(cx).running_for_project(id, cx),
            None => self.terminal.read(cx).running_for_project(id),
        };
        let kept = "Only RAD's record is removed; files on disk are not touched.";
        let (text, ok) = if running > 0 {
            let sessions = plural(running, "terminal session");
            let text = format!("{sessions} of this project will be terminated. {kept}");
            (text, "Terminate Sessions and Remove")
        } else {
            (kept.to_string(), "Remove")
        };
        confirm(
            format!("Remove “{name}” from RAD?"),
            text,
            ok,
            move |this, window, cx| {
                // The window that has the project now: it may have moved while RAD asked.
                match this.other_owner(id, cx) {
                    Some(view) => view.update(cx, |w, cx| w.terminate_project(id, cx)),
                    None => this.terminate_project(id, cx),
                }
                this.session.update(cx, |s, cx| s.remove_project(id, cx));
                let view = this.session.read(cx).ui(cx).active_view;
                this.apply_view(view, window, cx);
            },
            window,
            cx,
        );
    }

    /// Another RAD window that has the project open; its terminal sessions run there.
    fn other_owner(&self, id: ProjectId, cx: &App) -> Option<Entity<RadWindow>> {
        let s = self.session.read(cx);
        s.window_of(id, cx)
            .filter(|owner| *owner != s.key)
            .and_then(|owner| super::windows::find(owner, cx))
            .and_then(|w| w.view.upgrade())
    }

    fn new_group(&mut self, _: &NewGroup, window: &mut Window, cx: &mut Context<Self>) {
        name_dialog(
            "New Group",
            "Create",
            String::new(),
            |name, this, _, cx| this.session.update(cx, |s, cx| s.new_group(name, cx)),
            window,
            cx,
        );
    }

    fn close_selected_project(
        &mut self,
        _: &CloseProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.session.read(cx).selected_project(cx) {
            self.request_close_projects(vec![id], window, cx);
        }
    }

    /// Closes the projects. Asks first when they have running terminal sessions.
    fn request_close_projects(
        &mut self,
        ids: Vec<ProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ws = self.session.read(cx);
        let store = ws.store(cx);
        let ids: Vec<ProjectId> = ids.into_iter().filter(|id| ws.is_open(*id, cx)).collect();
        let title = match ids.as_slice() {
            [] => return,
            [id] => format!(
                "Close “{}”?",
                store
                    .project(*id)
                    .map(|p| p.name.clone())
                    .unwrap_or_default()
            ),
            _ => format!("Close {} projects?", ids.len()),
        };
        if !self.save_files(Some(&ids), window, cx) {
            return;
        }
        let terminal = self.terminal.read(cx);
        let running: usize = ids.iter().map(|id| terminal.running_for_project(*id)).sum();
        if running == 0 {
            self.close_projects(&ids, window, cx);
            return;
        }
        let text = format!("{} will be stopped.", plural(running, "terminal session"));
        confirm(
            title,
            text,
            "Terminate and Close",
            move |this, window, cx| this.close_projects(&ids, window, cx),
            window,
            cx,
        );
    }

    /// Saves Browse state, stops the projects' terminals, then closes them.
    fn close_projects(&mut self, ids: &[ProjectId], window: &mut Window, cx: &mut Context<Self>) {
        self.browse.update(cx, |b, cx| b.save_ui(cx));
        for id in ids {
            self.terminal
                .update(cx, |t, cx| t.terminate_project(*id, cx));
            self.session.update(cx, |s, cx| s.close_project(*id, cx));
        }
        let view = self.session.read(cx).ui(cx).active_view;
        self.apply_view(view, window, cx);
    }

    /// Opens the menu of the open projects under the project chooser in the title bar (⇧⌘P, or a
    /// click on the chooser). The menu has the keyboard focus. Without a selected project there is
    /// no chooser.
    fn open_project_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let Some(selected) = ws.selected_project(cx) else {
            return;
        };
        if self.project_menu.is_some() {
            return;
        }
        let open: Vec<(ProjectId, SharedString)> = ws
            .open_projects(cx)
            .map(|p| (p.id, p.name.clone().into()))
            .collect();
        let session = self.session.downgrade();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            open.into_iter().fold(menu, |menu, (id, name)| {
                let session = session.clone();
                menu.item(PopupMenuItem::new(name).checked(id == selected).on_click(
                    move |_, _, cx| {
                        let _ = session.update(cx, |s, cx| s.select_project(id, cx));
                    },
                ))
            })
        });
        menu.focus_handle(cx).focus(window, cx);
        let dismissed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_project_menu(window, cx)
        });
        self.project_menu = Some((menu, dismissed));
        cx.notify();
    }

    /// Closes the project chooser's menu; typing goes to the view again.
    fn close_project_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_menu.take().is_some() {
            self.focus_current_view(window, cx);
            cx.notify();
        }
    }

    /// About RAD: the app icon, what the name stands for, the version and a link to the website.
    fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        let content = focus.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog.w(px(300.)).child(
                v_flex()
                    .track_focus(&content)
                    .items_center()
                    .gap_3()
                    .py_4()
                    .child(img(super::assets::APP_ICON).size(px(96.)))
                    .child(Label::new("Read · Ask · Decide").text_lg())
                    .child(
                        Label::new(super::version_label(env!("CARGO_PKG_VERSION")))
                            .text_sm()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Link::new("website")
                            .href("https://igr.github.io/rad/")
                            .child("igr.github.io/rad")
                            .text_sm(),
                    ),
            )
        });
        // A dialog focuses its first control, the link, and Enter would open the website.
        focus.focus(window, cx);
    }

    fn set_build_root(&mut self, _: &SetBuildRoot, _: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.session.read(cx).selected_project(cx) else {
            return;
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use as Build Root".into()),
        });
        let session = self.session.clone();
        let language = self.browse.read(cx).language.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(root) = paths.into_iter().next()
            {
                session.update(cx, |s, cx| {
                    s.set_build_root_override(project, Some(root), cx)
                });
                language.update(cx, |l, cx| l.reconfigure_project(project, cx));
            }
        })
        .detach();
    }

    fn clear_build_root(&mut self, _: &ClearBuildRoot, _: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.session.read(cx).selected_project(cx) else {
            return;
        };
        self.session
            .update(cx, |s, cx| s.set_build_root_override(project, None, cx));
        let language = self.browse.read(cx).language.clone();
        language.update(cx, |l, cx| l.reconfigure_project(project, cx));
    }

    /// Turns the language server of `project` on or off: stops its servers, or starts servers
    /// for its open files.
    pub(super) fn set_language_server(
        &mut self,
        project: ProjectId,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session
            .update(cx, |s, cx| s.set_language_server(project, on, cx));
        let language = self.browse.read(cx).language.clone();
        language.update(cx, |l, cx| l.reconfigure_project(project, cx));
        self.show_language_server(window, cx);
    }

    fn toggle_language_server(
        &mut self,
        _: &ToggleLanguageServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((project, on)) = self.selected_language_server(cx) {
            self.set_language_server(project, !on, window, cx);
        }
    }

    /// The selected project and its language server switch.
    fn selected_language_server(&self, cx: &App) -> Option<(ProjectId, bool)> {
        let session = self.session.read(cx);
        let project = session.selected_project(cx)?;
        let on = session
            .store(cx)
            .project(project)
            .is_none_or(|p| p.language_server);
        Some((project, on))
    }

    /// While this window is in front, the Language menu shows its selected project's switch.
    fn show_language_server(&self, window: &Window, cx: &mut App) {
        if window.is_window_active() {
            let on = self.selected_language_server(cx).map(|(_, on)| on);
            crate::app::show_language_server(on, cx);
        }
    }

    fn open_language_settings(
        &mut self,
        _: &OpenLanguageSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = self.browse.read(cx).language.clone();
        let session = self.session.clone();
        let view = cx.new(|cx| LanguageSettingsView::new(language, session, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let v = view.clone();
            dialog
                .title("Language Settings")
                .w(px(620.))
                .child(view.clone())
                .footer(ok_cancel_footer(
                    Button::new("ok").label("Save and Restart Servers"),
                ))
                .on_ok(move |_, _, cx| v.update(cx, |v, cx| v.save(cx)))
        });
    }

    fn open_agent_settings(
        &mut self,
        _: &OpenAgentSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.session.read(cx).config_dir.clone();
        let view = cx.new(|cx| AgentSettingsView::new(dir, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let v = view.clone();
            dialog
                .title("Agent Settings")
                .w(px(480.))
                .child(view.clone())
                .footer(ok_cancel_footer(Button::new("ok").label("Save")))
                .on_ok(move |_, _, cx| v.update(cx, |v, cx| v.save(cx)))
        });
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.session.read(cx);
        let view = ws.ui(cx).active_view;
        let project = ws
            .selected_project(cx)
            .and_then(|id| ws.store(cx).project(id))
            .map(|p| p.name.clone());
        let tab = |id: &'static str, label: &'static str, kind: ViewKind, key: &'static str| {
            Button::new(id)
                .small()
                .label(label)
                .tooltip(key)
                .when(view == kind, |b| b.primary())
                .when(view != kind, |b| b.ghost())
                .on_click(cx.listener(move |this, _, window, cx| this.apply_view(kind, window, cx)))
        };
        let projects_shown = ws.ui(cx).sidebar_visible;
        TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .gap_3()
                // For the project chooser, as in the Projects bar.
                .keep_text_selection("title-bar")
                .child(
                    Button::new("toggle-projects")
                        .with_size(TITLE_ICON_BUTTON)
                        .ghost()
                        .icon(if projects_shown {
                            IconName::PanelLeftClose
                        } else {
                            IconName::PanelLeftOpen
                        })
                        .tooltip(if projects_shown {
                            "Hide Projects (⌘P)"
                        } else {
                            "Show Projects (⌘P)"
                        })
                        .on_click(
                            cx.listener(|this, _, _, cx| this.toggle_projects(&ToggleProjects, cx)),
                        ),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .child(tab("view-browse", "Browse", ViewKind::Browse, "⌘1"))
                        .child(tab("view-review", "Review", ViewKind::Review, "⌘2"))
                        .child(tab("view-terminal", "Terminal", ViewKind::Terminal, "⌘3")),
                )
                .child(match project {
                    Some(name) => {
                        // Open while `project_menu` is set, so ⇧⌘P can open it too.
                        let menu = self.project_menu.as_ref().map(|(menu, _)| menu.clone());
                        let this = cx.entity().downgrade();
                        Popover::new("project-menu")
                            .appearance(false)
                            .overlay_closable(false)
                            .open(menu.is_some())
                            .when_some(menu.as_ref(), |p, menu| {
                                p.track_focus(&menu.focus_handle(cx))
                            })
                            .on_open_change(move |open, window, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if *open {
                                        this.open_project_menu(window, cx)
                                    } else {
                                        this.close_project_menu(window, cx)
                                    }
                                });
                            })
                            .trigger(
                                // In the selected project's color of the Projects bar.
                                Button::new("project-chooser")
                                    .xsmall()
                                    .ghost()
                                    .bg(crate::config::colors(cx).projects_active)
                                    .icon(Icon::new(gpui_kit::assets::IconName::Folder))
                                    .label(name)
                                    .dropdown_caret(true)
                                    .tooltip("Select Project (⇧⌘P)"),
                            )
                            .content(move |_, _, _| {
                                div()
                                    .children(menu.clone())
                                    .keep_text_selection("project-menu")
                            })
                            .into_any_element()
                    }
                    None => Label::new("No project selected")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element(),
                })
                .child(div().flex_1())
                .child(
                    Button::new("refresh")
                        .with_size(TITLE_ICON_BUTTON)
                        .ghost()
                        .icon(Icon::new(gpui_kit::assets::IconName::RefreshCw))
                        .tooltip("Refresh (⌘R)")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.update(cx, |s, cx| s.request_refresh(true, cx))
                        })),
                ),
        )
    }
}

/// The window's place on its display, to open it there again. A full-screen window keeps the
/// place it had before.
fn saved_bounds(window: &Window, cx: &App) -> SavedBounds {
    let (WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b)) =
        window.window_bounds();
    SavedBounds {
        display: window.display(cx).and_then(|d| d.uuid().ok()),
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        width: f32::from(b.size.width),
        height: f32::from(b.size.height),
    }
}

/// Go to File and Find in Project open from every view but Terminal: there ⌘K and ⌘⇧F belong
/// to the shell, so their menu items are off and do not take the keys too.
fn opens_browse_tools(view: ViewKind) -> bool {
    view != ViewKind::Terminal
}

#[derive(Clone, Copy)]
enum CloseKind {
    Window,
    Quit,
}

impl Render for RadWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.session.read(cx).ui(cx);
        let (view, sidebar_width, sidebar_visible) =
            (ui.active_view, ui.sidebar_width, ui.sidebar_visible);
        // In a narrow window the bar gets narrower, so the view keeps room for its panels.
        let bar_max = layout::projects_bar_max(f32::from(window.viewport_size().width));
        let bar = Fit {
            width: sidebar_width.clamp(PROJECTS_BAR.start, bar_max),
            max: bar_max,
        };
        let state = self.main_layout.state(&[bar], cx);
        let content: AnyElement = match view {
            ViewKind::Browse => self.browse.clone().into_any_element(),
            ViewKind::Terminal => self.terminal.clone().into_any_element(),
            ViewKind::Review => self.review.clone().into_any_element(),
        };
        let session = self.session.clone();
        // Always the same element tree: hiding the bar must not reset the views' scroll state.
        let main = h_resizable("rad-main")
            .with_state(&state)
            .on_resize(move |state, _, cx| {
                if let Some(w) = state.read(cx).sizes().first().copied() {
                    session.update(cx, |s, cx| {
                        s.update_ui(cx, |ui| ui.sidebar_width = f32::from(w))
                    });
                }
            })
            .child(
                resizable_panel()
                    .visible(sidebar_visible)
                    .size(px(sidebar_width))
                    .size_range(bar.range(PROJECTS_BAR))
                    .fixed()
                    .child(self.render_sidebar(cx)),
            )
            .child(resizable_panel().child(div().size_full().min_w_0().child(content)));
        v_flex()
            .size_full()
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(
                cx.listener(|this, _: &ShowBrowse, w, cx| this.apply_view(ViewKind::Browse, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowTerminal, w, cx| {
                this.apply_view(ViewKind::Terminal, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowReview, w, cx| this.apply_view(ViewKind::Review, w, cx)),
            )
            .on_action(cx.listener(Self::on_close_window))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
            .on_action(cx.listener(Self::close_tab))
            .on_action(cx.listener(Self::rename_session))
            .on_action(cx.listener(Self::add_project))
            .on_action(cx.listener(Self::remove_selected_project))
            .on_action(cx.listener(Self::new_group))
            .on_action(cx.listener(Self::set_theme))
            .on_action(cx.listener(|this, _: &ToggleBuildFolders, w, cx| {
                this.flip_tree_option(|o| o.show_build_folders = !o.show_build_folders, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleHiddenFiles, w, cx| {
                this.flip_tree_option(|o| o.show_hidden_files = !o.show_hidden_files, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleCompactFolders, w, cx| {
                this.flip_tree_option(|o| o.compact_folders = !o.compact_folders, w, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleHexColors, w, cx| {
                let on = !crate::config::show_hex_colors(cx);
                let dir = this.session.read(cx).config_dir.clone();
                crate::app::save_hex_colors(&dir, on, w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSoftWrap, w, cx| {
                let on = !crate::config::soft_wrap(cx);
                let dir = this.session.read(cx).config_dir.clone();
                crate::app::save_soft_wrap(&dir, on, w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTrimEditedLines, w, cx| {
                let on = !crate::config::trim_edited_lines(cx);
                let dir = this.session.read(cx).config_dir.clone();
                crate::app::save_trim_edited_lines(&dir, on, w, cx);
            }))
            .on_action(cx.listener(Self::close_selected_project))
            .on_action(cx.listener(Self::open_language_settings))
            .on_action(cx.listener(Self::open_agent_settings))
            .on_action(cx.listener(Self::set_build_root))
            .on_action(cx.listener(Self::clear_build_root))
            .on_action(cx.listener(Self::toggle_language_server))
            .on_action(cx.listener(|this, a: &ToggleProjects, _, cx| this.toggle_projects(a, cx)))
            .on_action(
                cx.listener(|this, _: &SelectProject, window, cx| {
                    this.open_project_menu(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.session.update(cx, |s, cx| s.request_refresh(true, cx))
            }))
            .on_action(cx.listener(|this, _: &NewSession, window, cx| {
                this.apply_view(ViewKind::Terminal, window, cx);
                this.terminal
                    .update(cx, |t, cx| t.open_new_session(window, cx));
            }))
            .on_action(cx.listener(|this, a: &OpenInTerminal, window, cx| {
                let Some(project) = this.session.read(cx).selected_project(cx) else {
                    return;
                };
                this.apply_view(ViewKind::Terminal, window, cx);
                let folder = a.folder.clone();
                this.terminal
                    .update(cx, |t, cx| t.open_folder(project, folder, window, cx));
            }))
            .on_action(cx.listener(|this, a: &RunInTerminal, window, cx| {
                let Some(project) = this.session.read(cx).selected_project(cx) else {
                    return;
                };
                this.apply_view(ViewKind::Terminal, window, cx);
                let command = a.command.clone();
                this.terminal
                    .update(cx, |t, cx| t.start(project, Some(command), window, cx));
            }))
            .when(opens_browse_tools(view), |el| {
                el.on_action(cx.listener(|this, _: &QuickOpen, window, cx| {
                    this.apply_view(ViewKind::Browse, window, cx);
                    this.browse.update(cx, |b, cx| b.quick_open(window, cx));
                }))
                .on_action(cx.listener(|this, _: &FindInProject, window, cx| {
                    this.apply_view(ViewKind::Browse, window, cx);
                    this.browse
                        .update(cx, |b, cx| b.find_in_project(window, cx));
                }))
            })
            .on_action(cx.listener(|this, _: &About, window, cx| this.show_about(window, cx)))
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().child(main))
    }
}

#[cfg(test)]
mod tests {
    use super::opens_browse_tools;
    use crate::projects::model::ViewKind;

    #[test]
    fn go_to_file_and_find_in_project_leave_the_terminal_its_keys() {
        assert!(opens_browse_tools(ViewKind::Browse));
        assert!(opens_browse_tools(ViewKind::Review));
        assert!(!opens_browse_tools(ViewKind::Terminal));
    }
}
