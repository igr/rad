use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, TitleBar,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputState},
    label::Label,
    menu::{DropdownMenu as _, PopupMenuItem},
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

mod projects_bar;

/// Title bar icon buttons, as tall as the view tabs; the kit draws their icons at 18 px.
const TITLE_ICON_BUTTON: Pixels = px(24.);

use super::settings::{LanguageSettingsView, LaunchSettingsView};
use super::*;
use crate::browse::BrowseView;
use crate::config::UiTheme;
use crate::projects::model::{ProjectId, ViewKind, group_name};
use crate::projects::session::{Discovery, Session, SessionEvent};
use crate::review::view::ReviewView;
use crate::terminal::panel::TerminalPanel;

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
    _subscriptions: Vec<Subscription>,
}

impl RadWindow {
    fn toggle_projects(&mut self, _: &ToggleProjects, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.store.ui.sidebar_visible = !s.store.ui.sidebar_visible;
            s.mark_dirty(cx);
        });
        cx.notify();
    }

    /// View → Theme: applies the theme and saves its name in `config.json`.
    fn set_theme(&mut self, action: &SetTheme, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.session.read(cx).config_dir.clone();
        if let Err(e) = crate::config::update_theme(&dir, &action.name) {
            window.push_notification(format!("Could not save the theme: {e}"), cx);
        }
        let (theme, notes) = UiTheme::load(&dir, &action.name);
        for n in notes {
            window.push_notification(n, cx);
        }
        self.use_theme(theme, cx);
        window.refresh();
    }

    /// Applies `theme` when it differs from the current one, and lists the themes in the menu.
    fn use_theme(&mut self, theme: UiTheme, cx: &mut Context<Self>) {
        let current = cx.global::<UiTheme>();
        let menus = current.name != theme.name || current.names != theme.names;
        let changed = current.name != theme.name || current.source != theme.source;
        let terminal = (current.terminal != theme.terminal).then_some(theme.terminal);
        if changed {
            crate::config::apply_theme(&theme, cx);
        }
        if let Some(colors) = terminal {
            self.terminal.update(cx, |t, cx| t.apply_theme(colors, cx));
        }
        cx.set_global(theme);
        if menus {
            crate::app::set_menus(cx);
        }
    }

    /// Reads config.json again, so a hand edit applies when the window becomes active.
    fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.session.read(cx).config_dir.clone();
        let (config, loaded) = crate::config::load(&dir, &dir);
        let (theme, theme_notes) = UiTheme::load(&dir, &config.theme);
        cx.set_global(crate::config::CommitMessage(config.commit_message.clone()));
        let mut notes = loaded.all();
        notes.extend(theme_notes);
        self.use_theme(theme, cx);
        notes.extend(crate::config::apply_code_font(&config.code_font, cx));
        // Server settings apply only from a usable section; otherwise the running ones stay.
        let usable = loaded.file.is_none() && loaded.language_servers.is_none();
        let servers = usable.then(|| config.language_servers.clone());
        let note = loaded.file.clone().or(loaded.language_servers.clone());
        let language = self.browse.read(cx).language.clone();
        language.update(cx, |l, cx| l.apply_settings(servers, note, cx));
        if notes != self.config_notes {
            for n in &notes {
                window.push_notification(n.clone(), cx);
            }
            self.config_notes = notes;
        }
        window.refresh();
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = cx.new(Session::load);
        let browse = cx.new(|cx| BrowseView::new(session.clone(), window, cx));
        let terminal = cx.new(|cx| TerminalPanel::new(session.clone(), cx));
        let review = cx.new(|cx| ReviewView::new(session.clone(), browse.clone(), window, cx));
        let subs = vec![
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&terminal, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &session,
                window,
                |this, _, ev: &SessionEvent, window, cx| match ev {
                    SessionEvent::SelectionChanged => this.update_title(window, cx),
                    SessionEvent::Notice(msg) => window.push_notification(msg.clone(), cx),
                    _ => {}
                },
            ),
            // If the focused element disappears (for example a closed tab), refocus the view.
            cx.on_focus_lost(window, |this, window, cx| {
                this.focus_current_view(window, cx)
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                // Refresh on focus recovers from missed or coalesced file events.
                if window.is_window_active() {
                    this.session.update(cx, |s, cx| s.request_refresh(cx));
                    this.reload_config(window, cx);
                }
            }),
            // Every quit runs this, also Dock → Quit, logout and restart.
            cx.on_app_quit(|this, cx| {
                this.shutdown(cx);
                async {}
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
            _subscriptions: subs,
        };
        this.update_title(window, cx);
        // Root (dialogs, notifications) is created after this view; finish setup once it exists.
        cx.defer_in(window, |this, window, cx| {
            let view = this.session.read(cx).store.ui.active_view;
            this.apply_view(view, window, cx);
            let notices = this
                .session
                .update(cx, |s, _| std::mem::take(&mut s.notices));
            for n in notices {
                window.push_notification(n, cx);
            }
            this.focus.focus(window, cx);
        });
        this
    }

    fn update_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.session.read(cx);
        let title = s
            .selected_project()
            .and_then(|id| s.store.project(id))
            .map(|p| format!("{} — RAD", p.name))
            .unwrap_or_else(|| "RAD".into());
        window.set_window_title(&title);
    }

    fn apply_view(&mut self, view: ViewKind, window: &mut Window, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| s.set_active_view(view, cx));
        let shown = view == ViewKind::Terminal;
        self.terminal
            .update(cx, |t, cx| t.set_shown(shown, window, cx));
        if view == ViewKind::Review {
            self.review.update(cx, |r, cx| r.on_shown(window, cx));
        }
        self.focus_current_view(window, cx);
        cx.notify();
    }

    /// Puts keyboard focus on something the current view draws, so shortcuts and menus work.
    fn focus_current_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.read(cx).store.ui.active_view {
            ViewKind::Browse => self.browse.update(cx, |b, cx| b.focus_main(window, cx)),
            ViewKind::Review => self.review.update(cx, |r, cx| r.focus(window, cx)),
            ViewKind::Terminal => self.terminal.update(cx, |t, cx| t.focus_active(window, cx)),
        }
    }

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing_confirmed {
            return true;
        }
        let running = self.terminal.read(cx).running_count();
        if running == 0 {
            self.shutdown(cx);
            return true;
        }
        self.confirm_terminate_all(running, CloseKind::Window, window, cx);
        false
    }

    fn shutdown(&mut self, cx: &mut Context<Self>) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        // UI state first, then one synchronous save (a delayed save would not run at quit).
        self.browse.update(cx, |b, cx| b.save_ui(cx));
        self.session.update(cx, |s, _| s.save_now());
        self.terminal.update(cx, |t, cx| t.terminate_all(cx));
        self.browse.update(cx, |b, cx| b.shutdown(cx));
    }

    fn confirm_terminate_all(
        &mut self,
        running: usize,
        kind: CloseKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let (title, ok) = match kind {
            CloseKind::Window => ("Close the RAD window?", "Terminate and Close"),
            CloseKind::Quit => ("Quit RAD?", "Terminate and Quit"),
        };
        window.open_alert_dialog(cx, move |alert, _, _| {
            let weak = weak.clone();
            alert
                .title(title)
                .description(format!(
                    "{running} terminal session{} still running. Their processes will be stopped.",
                    if running == 1 { " is" } else { "s are" }
                ))
                .confirm()
                .ok_text(ok)
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.closing_confirmed = true;
                        match kind {
                            CloseKind::Quit => cx.quit(),
                            CloseKind::Window => {
                                this.shutdown(cx);
                                window.remove_window();
                            }
                        }
                    });
                    true
                })
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn on_quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        let running = self.terminal.read(cx).running_count();
        if running == 0 {
            cx.quit();
        } else {
            self.confirm_terminate_all(running, CloseKind::Quit, window, cx);
        }
    }

    /// Terminal: asks for a new name of a session.
    fn rename_session(&mut self, a: &RenameSession, window: &mut Window, cx: &mut Context<Self>) {
        let id = a.id;
        let Some(name) = self.terminal.read(cx).title(id) else {
            return;
        };
        self.open_name_dialog(
            "Rename Session",
            "Rename",
            name,
            move |name, this, cx| this.terminal.update(cx, |t, cx| t.rename(id, name, cx)),
            window,
            cx,
        );
    }

    /// ⌘W closes the active editor tab in Browse and the shown session in Terminal (asking first
    /// when it runs). It never closes the window.
    fn close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        match self.session.read(cx).store.ui.active_view {
            ViewKind::Browse => self.browse.update(cx, |b, cx| b.close_active_tab(cx)),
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
        if let Some(id) = self.session.read(cx).selected_project() {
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
            .store
            .project(id)
            .map(|p| p.name.clone())
        else {
            return;
        };
        let running = self.terminal.read(cx).running_for_project(id);
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let weak = weak.clone();
            let description = if running > 0 {
                format!(
                    "{running} terminal session{} of this project will be terminated. Only RAD's record is removed; files on disk are not touched.",
                    if running == 1 { "" } else { "s" }
                )
            } else {
                "Only RAD's record is removed; files on disk are not touched.".to_string()
            };
            alert
                .title(format!("Remove “{name}” from RAD?"))
                .description(description)
                .confirm()
                .ok_text(if running > 0 { "Terminate Sessions and Remove" } else { "Remove" })
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.terminal.update(cx, |t, cx| t.terminate_project(id, cx));
                        this.session.update(cx, |s, cx| s.remove_project(id, cx));
                        let view = this.session.read(cx).store.ui.active_view;
                        this.apply_view(view, window, cx);
                    });
                    true
                })
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn new_group(&mut self, _: &NewGroup, window: &mut Window, cx: &mut Context<Self>) {
        self.open_name_dialog(
            "New Group",
            "Create",
            String::new(),
            |name, this, cx| {
                this.session.update(cx, |s, cx| {
                    s.new_group(name, cx);
                });
            },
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
        if let Some(id) = self.session.read(cx).selected_project() {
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
        let store = &self.session.read(cx).store;
        let ids: Vec<ProjectId> = ids.into_iter().filter(|id| store.is_open(*id)).collect();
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
        let terminal = self.terminal.read(cx);
        let running: usize = ids.iter().map(|id| terminal.running_for_project(*id)).sum();
        if running == 0 {
            self.close_projects(&ids, window, cx);
            return;
        }
        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let weak = weak.clone();
            let ids = ids.clone();
            alert
                .title(title.clone())
                .description(format!(
                    "{running} terminal session{} will be stopped.",
                    if running == 1 { "" } else { "s" }
                ))
                .confirm()
                .ok_text("Terminate and Close")
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.close_projects(&ids, window, cx));
                    true
                })
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    /// Saves Browse state, stops the projects' terminals, then closes them.
    fn close_projects(&mut self, ids: &[ProjectId], window: &mut Window, cx: &mut Context<Self>) {
        self.browse.update(cx, |b, cx| b.save_ui(cx));
        for id in ids {
            self.terminal
                .update(cx, |t, cx| t.terminate_project(*id, cx));
            self.session.update(cx, |s, cx| s.close_project(*id, cx));
        }
        let view = self.session.read(cx).store.ui.active_view;
        self.apply_view(view, window, cx);
    }

    /// A dialog with one name field; `on_ok` gets the name as typed.
    fn open_name_dialog(
        &mut self,
        title: &'static str,
        ok: &'static str,
        initial: String,
        on_ok: impl Fn(String, &mut RadWindow, &mut Context<RadWindow>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                .title(title)
                .child(v_flex().gap_1().child(Input::new(&input)).when(blank, |d| {
                    d.child(
                        Label::new("The name cannot be empty.")
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                }))
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("cancel").label("Cancel").outline()),
                        )
                        .child(
                            DialogAction::new()
                                .child(Button::new("ok").label(ok).primary().disabled(blank)),
                        ),
                )
                .on_ok(move |_, _, cx| {
                    let text = input2.read(cx).value().to_string();
                    let Some(name) = group_name(&text).map(str::to_string) else {
                        return false;
                    };
                    let _ = weak.update(cx, |this, cx| on_ok(name, this, cx));
                    true
                })
        });
        // Opening a dialog moves focus to the dialog; focus the field afterwards.
        field.update(cx, |i, cx| i.focus(window, cx));
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn set_build_root(&mut self, _: &SetBuildRoot, _: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.session.read(cx).selected_project() else {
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
        let Some(project) = self.session.read(cx).selected_project() else {
            return;
        };
        self.session
            .update(cx, |s, cx| s.set_build_root_override(project, None, cx));
        let language = self.browse.read(cx).language.clone();
        language.update(cx, |l, cx| l.reconfigure_project(project, cx));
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
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("cancel").label("Cancel").outline()),
                        )
                        .child(
                            DialogAction::new().child(
                                Button::new("ok")
                                    .label("Save and Restart Servers")
                                    .primary(),
                            ),
                        ),
                )
                .on_ok(move |_, _, cx| v.update(cx, |v, cx| v.save(cx)))
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn open_launch_settings(
        &mut self,
        _: &EditLaunchConfigs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.session.read(cx).selected_project() else {
            window.push_notification("Select a project first.", cx);
            return;
        };
        let session = self.session.clone();
        let view = cx.new(|cx| LaunchSettingsView::new(session, project, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let v = view.clone();
            dialog
                .title("Launch Settings")
                .w(px(680.))
                .child(
                    div()
                        .id("launch-settings")
                        .max_h(px(560.))
                        .overflow_y_scroll()
                        .child(view.clone()),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("cancel").label("Cancel").outline()),
                        )
                        .child(
                            DialogAction::new().child(Button::new("ok").label("Save").primary()),
                        ),
                )
                .on_ok(move |_, _, cx| v.update(cx, |v, cx| v.save(cx)))
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.session.read(cx);
        let view = ws.store.ui.active_view;
        let project = ws
            .selected_project()
            .and_then(|id| ws.store.project(id))
            .map(|p| p.name.clone());
        let open: Vec<(ProjectId, SharedString)> = ws
            .store
            .open
            .iter()
            .filter_map(|id| ws.store.project(*id).map(|p| (*id, p.name.clone().into())))
            .collect();
        let selected = ws.selected_project();
        let tab = |id: &'static str, label: &'static str, kind: ViewKind, key: &'static str| {
            Button::new(id)
                .small()
                .label(label)
                .tooltip(key)
                .when(view == kind, |b| b.primary())
                .when(view != kind, |b| b.ghost())
                .on_click(cx.listener(move |this, _, window, cx| this.apply_view(kind, window, cx)))
        };
        let status = self.browse.read(cx).status_summary(cx);
        let projects_shown = ws.store.ui.sidebar_visible;
        let outline_button = view == ViewKind::Browse && project.is_some();
        let outline_shown = self.browse.read(cx).outline_shown(cx);
        TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .gap_3()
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
                        let session = self.session.downgrade();
                        let this = cx.entity().downgrade();
                        Button::new("project-menu")
                            .xsmall()
                            .ghost()
                            .label(format!("Project: {name}"))
                            .dropdown_caret(true)
                            .dropdown_menu(move |menu, _, _| {
                                open.iter().fold(menu, |menu, (id, name)| {
                                    let (id, session) = (*id, session.clone());
                                    menu.item(
                                        PopupMenuItem::new(name.clone())
                                            .checked(selected == Some(id))
                                            .on_click(move |_, _, cx| {
                                                let _ = session
                                                    .update(cx, |s, cx| s.select_project(id, cx));
                                            }),
                                    )
                                })
                            })
                            .on_open_change(move |open, window, cx| {
                                let open = *open;
                                let _ = this.update(cx, |this, cx| {
                                    this.terminal
                                        .update(cx, |t, cx| t.set_menu_open(open, window, cx));
                                    if !open {
                                        this.focus_current_view(window, cx);
                                    }
                                });
                            })
                            .into_any_element()
                    }
                    None => Label::new("No project selected")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element(),
                })
                .child(div().flex_1())
                .when_some(status, |h, s| {
                    h.child(
                        Label::new(s)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                })
                .child(
                    Button::new("refresh")
                        .with_size(TITLE_ICON_BUTTON)
                        .ghost()
                        .icon(Icon::new(gpui_kit::assets::IconName::RefreshCw))
                        .tooltip("Refresh (⌘R)")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.update(cx, |s, cx| s.request_refresh(cx))
                        })),
                )
                .when(outline_button, |h| {
                    h.child(
                        Button::new("toggle-outline")
                            .with_size(TITLE_ICON_BUTTON)
                            .ghost()
                            .icon(if outline_shown {
                                IconName::PanelRightClose
                            } else {
                                IconName::PanelRightOpen
                            })
                            .tooltip(if outline_shown {
                                "Hide Outline (⌘O)"
                            } else {
                                "Show Outline (⌘O)"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.browse.update(cx, |b, cx| b.toggle_outline(cx))
                            })),
                    )
                }),
        )
    }
}

#[derive(Clone, Copy)]
enum CloseKind {
    Window,
    Quit,
}

impl Render for RadWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = &self.session.read(cx).store.ui;
        let (view, sidebar_width, sidebar_visible) =
            (ui.active_view, ui.sidebar_width, ui.sidebar_visible);
        let content: AnyElement = match view {
            ViewKind::Browse => self.browse.clone().into_any_element(),
            ViewKind::Terminal => self.terminal.clone().into_any_element(),
            ViewKind::Review => self.review.clone().into_any_element(),
        };
        let session = self.session.clone();
        // Always the same element tree: hiding the bar must not reset the views' scroll state.
        let main = h_resizable("rad-main")
            .on_resize(move |state, _, cx| {
                if let Some(w) = state.read(cx).sizes().first().copied() {
                    session.update(cx, |s, cx| {
                        s.store.ui.sidebar_width = f32::from(w);
                        s.mark_dirty(cx);
                    });
                }
            })
            .child(
                resizable_panel()
                    .visible(sidebar_visible)
                    .size(px(sidebar_width))
                    .size_range(px(160.)..px(420.))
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
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_close_window))
            .on_action(cx.listener(Self::close_tab))
            .on_action(cx.listener(Self::rename_session))
            .on_action(cx.listener(Self::add_project))
            .on_action(cx.listener(Self::remove_selected_project))
            .on_action(cx.listener(Self::new_group))
            .on_action(cx.listener(Self::set_theme))
            .on_action(cx.listener(Self::close_selected_project))
            .on_action(cx.listener(Self::open_language_settings))
            .on_action(cx.listener(Self::set_build_root))
            .on_action(cx.listener(Self::clear_build_root))
            .on_action(cx.listener(Self::open_launch_settings))
            .on_action(cx.listener(|this, a: &ToggleProjects, _, cx| this.toggle_projects(a, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.session.update(cx, |s, cx| s.request_refresh(cx))
            }))
            .on_action(cx.listener(|this, _: &NewShell, window, cx| {
                this.apply_view(ViewKind::Terminal, window, cx);
                this.terminal
                    .update(cx, |t, cx| t.new_shell_for_selected(window, cx));
            }))
            .on_action(cx.listener(|this, _: &QuickOpen, window, cx| {
                this.apply_view(ViewKind::Browse, window, cx);
                this.browse.update(cx, |b, cx| b.quick_open(window, cx));
            }))
            .on_action(cx.listener(|this, _: &FindInProject, window, cx| {
                this.apply_view(ViewKind::Browse, window, cx);
                this.browse
                    .update(cx, |b, cx| b.find_in_project(window, cx));
            }))
            .on_action(cx.listener(|_, _: &About, window, cx| {
                window.push_notification(
                    format!(
                        "RAD {} — a native GPUI app for browsing, terminals and review.",
                        env!("CARGO_PKG_VERSION")
                    ),
                    cx,
                );
            }))
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().child(main))
    }
}
