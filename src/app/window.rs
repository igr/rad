use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, TitleBar,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputState},
    label::Label,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::settings::{LanguageSettingsView, LaunchSettingsView};
use super::*;
use crate::browse::BrowseView;
use crate::config::{Appearance, UiTheme};
use crate::review::view::ReviewView;
use crate::terminal::panel::TerminalPanel;
use crate::workspace::model::{ProjectId, ViewKind, Workspace};
use crate::workspace::persistence;
use crate::workspace::session::{Discovery, SessionEvent, WorkspaceSession};

pub struct RadWindow {
    session: Entity<WorkspaceSession>,
    browse: Entity<BrowseView>,
    terminal: Entity<TerminalPanel>,
    review: Entity<ReviewView>,
    focus: FocusHandle,
    /// Set after the user confirmed closing; lets the next close request through.
    closing_confirmed: bool,
    /// Problems in config.json already shown; shown again only when they change.
    config_notes: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

impl RadWindow {
    fn toggle_projects(&mut self, _: &ToggleProjects, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.workspace.ui.sidebar_visible = !s.workspace.ui.sidebar_visible;
            s.mark_dirty(cx);
        });
        cx.notify();
    }

    /// Reads config.json again, so a hand edit applies when the window becomes active.
    fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.session.read(cx).config_dir.clone();
        let (config, loaded) = crate::config::load(&dir, &dir);
        let (theme, colors) = UiTheme::new(&config.theme);
        let mut notes = loaded.all();
        notes.extend(colors);
        let appearance = theme.appearance;
        let changed = cx.global::<UiTheme>().appearance != appearance;
        cx.set_global(theme);
        if changed {
            crate::config::apply_appearance(appearance, Some(window), cx);
        }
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
        let session = cx.new(WorkspaceSession::load_or_create);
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
                    SessionEvent::WorkspaceRenamed => this.update_title(window, cx),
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
            // Follow light/dark changes of the system while running, not only at launch.
            cx.observe_window_appearance(window, |_, window, cx| {
                if cx.global::<UiTheme>().appearance == Appearance::System {
                    gpui_kit::component::Theme::sync_system_appearance(Some(window), cx);
                }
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
            config_notes: Vec::new(),
            _subscriptions: subs,
        };
        this.update_title(window, cx);
        // Root (dialogs, notifications) is created after this view; finish setup once it exists.
        cx.defer_in(window, |this, window, cx| {
            let view = this.session.read(cx).workspace.ui.active_view;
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
        let name = self.session.read(cx).workspace.name.clone();
        window.set_window_title(&format!("{name} — RAD"));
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
        match self.session.read(cx).workspace.ui.active_view {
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
            CloseKind::Window => ("Close the workspace window?", "Terminate and Close"),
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
                        this.shutdown(cx);
                        match kind {
                            CloseKind::Quit => cx.quit(),
                            CloseKind::Window => window.remove_window(),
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
            self.shutdown(cx);
            cx.quit();
        } else {
            self.confirm_terminate_all(running, CloseKind::Quit, window, cx);
        }
    }

    fn on_close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    fn add_project(&mut self, _: &AddProject, _: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add Project".into()),
        });
        let session = self.session.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            if let Ok(Ok(Some(paths))) = rx.await {
                session.update(cx, |s, cx| s.add_projects(paths, cx));
            }
        })
        .detach();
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
            .workspace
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
                .title(format!("Remove “{name}” from the workspace?"))
                .description(description)
                .confirm()
                .ok_text(if running > 0 { "Terminate Sessions and Remove" } else { "Remove" })
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.terminal.update(cx, |t, cx| t.terminate_project(id, cx));
                        this.session.update(cx, |s, cx| s.remove_project(id, cx));
                        let view = this.session.read(cx).workspace.ui.active_view;
                        this.apply_view(view, window, cx);
                    });
                    true
                })
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn rename_workspace(
        &mut self,
        _: &RenameWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.session.read(cx).workspace.name.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(current));
        self.open_name_dialog("Rename Workspace", "Rename", input, false, window, cx);
    }

    fn new_workspace(&mut self, _: &NewWorkspace, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value("New Workspace"));
        self.open_name_dialog("New Workspace", "Create", input, true, window, cx);
    }

    fn open_name_dialog(
        &mut self,
        title: &'static str,
        ok: &'static str,
        input: Entity<InputState>,
        create: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            let input2 = input.clone();
            dialog
                .title(title)
                .child(Input::new(&input))
                .footer(
                    DialogFooter::new()
                        .child(
                            DialogClose::new()
                                .child(Button::new("cancel").label("Cancel").outline()),
                        )
                        .child(DialogAction::new().child(Button::new("ok").label(ok).primary())),
                )
                .on_ok(move |_, window, cx| {
                    let name = input2.read(cx).value().to_string();
                    let _ = weak.update(cx, |this, cx| {
                        if create {
                            this.switch_workspace(Workspace::new(name), window, cx);
                        } else {
                            this.session
                                .update(cx, |s, cx| s.rename_workspace(name, cx));
                        }
                    });
                    true
                })
        });
        // Opening a dialog moves focus to the dialog; focus the field afterwards.
        field.update(cx, |i, cx| i.focus(window, cx));
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn open_workspace(&mut self, _: &OpenWorkspace, window: &mut Window, cx: &mut Context<Self>) {
        let config_dir = self.session.read(cx).config_dir.clone();
        let current = self.session.read(cx).workspace.id;
        let (list, failed) = persistence::list_workspaces(&config_dir);
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let mut body = v_flex().gap_1();
            for entry in &list {
                let path = entry.path.clone();
                let weak = weak.clone();
                let is_current = entry.id == current;
                body = body.child(
                    Button::new(SharedString::from(format!("ws-{}", entry.id)))
                        .w_full()
                        .label(if is_current {
                            format!("{} (open)", entry.name)
                        } else {
                            entry.name.clone()
                        })
                        .disabled(is_current)
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            match persistence::load_workspace(&path) {
                                Ok(ws) => {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.switch_workspace(ws, window, cx)
                                    });
                                }
                                Err(e) => window
                                    .push_notification(format!("Cannot open workspace: {e}"), cx),
                            }
                        }),
                );
            }
            for (path, err) in &failed {
                body = body.child(
                    Label::new(format!("{}: {err}", crate::platform::tilde(path)))
                        .text_xs()
                        .text_color(cx.theme().danger),
                );
            }
            if list.is_empty() {
                body = body.child(Label::new("No saved workspaces."));
            }
            dialog.title("Open Workspace").child(body)
        });
        self.terminal.update(cx, |t, cx| t.sync_overlay(window, cx));
    }

    fn switch_workspace(&mut self, ws: Workspace, window: &mut Window, cx: &mut Context<Self>) {
        let running = self.terminal.read(cx).running_count();
        if running > 0 {
            window.push_notification(
                "Close or terminate the running terminal sessions before switching workspaces.",
                cx,
            );
            return;
        }
        self.terminal.update(cx, |t, cx| t.terminate_all(cx));
        self.browse.update(cx, |b, cx| {
            b.save_ui(cx);
            b.shutdown(cx);
        });
        self.session.update(cx, |s, cx| s.switch_to(ws, cx));
        self.update_title(window, cx);
        let view = self.session.read(cx).workspace.ui.active_view;
        self.apply_view(view, window, cx);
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

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::config::colors(cx);
        let hover = crate::config::row_colors(cx.theme(), &colors).projects_hover;
        let ws = self.session.read(cx);
        let selected = ws.selected_project();
        let terminal = self.terminal.read(cx);
        let mut list = v_flex().gap_0p5().px_1();
        if ws.workspace.projects.is_empty() {
            list = list.child(
                v_flex()
                    .p_2()
                    .gap_2()
                    .child(
                        Label::new("No projects yet. Add a folder to browse code, run a terminal, and review changes.")
                            .text_sm()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        Button::new("add-first-project")
                            .small()
                            .primary()
                            .label("Add Project Folder…")
                            .on_click(cx.listener(|this, _, window, cx| this.add_project(&AddProject, window, cx))),
                    ),
            );
        }
        for project in &ws.workspace.projects {
            let id = project.id;
            let rt = ws.runtime.get(&id);
            let (status, color) = match rt.map(|r| (&r.discovery, r.exists)) {
                Some((_, false)) => ("missing folder".to_string(), cx.theme().danger),
                Some((Discovery::Git(info), _)) => (
                    if info.is_linked() {
                        format!("linked worktree · {}", info.name())
                    } else if info.root != project.root {
                        format!("in {}", info.name())
                    } else {
                        "git".to_string()
                    },
                    cx.theme().muted_foreground,
                ),
                Some((Discovery::NotGit, _)) => {
                    ("not a Git folder".to_string(), cx.theme().muted_foreground)
                }
                Some((Discovery::Failed(e), _)) => (e.clone(), cx.theme().danger),
                _ => ("…".to_string(), cx.theme().muted_foreground),
            };
            let sessions = terminal.running_for_project(id);
            let is_selected = Some(id) == selected;
            list = list.child(
                v_flex()
                    .id(SharedString::from(format!("project-{id}")))
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .when(is_selected, |d| d.bg(colors.projects_active))
                    .when(!is_selected, |d| d.hover(|d| d.bg(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.select_project(id, cx));
                    }))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(Icon::new(gpui_kit::assets::IconName::Folder).xsmall())
                            .child(
                                Label::new(project.name.clone())
                                    .text_sm()
                                    .font_medium()
                                    .flex_1()
                                    .truncate(),
                            )
                            .when(sessions > 0, |h| {
                                h.child(
                                    h_flex()
                                        .gap_0p5()
                                        .child(
                                            Icon::new(gpui_kit::assets::IconName::SquareTerminal)
                                                .xsmall(),
                                        )
                                        .child(Label::new(sessions.to_string()).text_xs()),
                                )
                            }),
                    )
                    .child(Label::new(status).text_xs().text_color(color).truncate()),
            );
        }
        v_flex()
            .size_full()
            .bg(colors.projects_background)
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .child(
                        Label::new("PROJECTS")
                            .text_xs()
                            .font_semibold()
                            .text_color(cx.theme().muted_foreground)
                            .flex_1(),
                    )
                    .child(
                        Button::new("add-project")
                            .xsmall()
                            .ghost()
                            .icon(IconName::Plus)
                            .tooltip("Add Project Folder…")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_project(&AddProject, window, cx)
                            })),
                    )
                    .when(selected.is_some(), |h| {
                        h.child(
                            Button::new("remove-project")
                                .xsmall()
                                .ghost()
                                .icon(IconName::Minus)
                                .tooltip("Remove Selected Project…")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.remove_selected_project(&RemoveProject, window, cx)
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .id("project-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(list),
            )
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.session.read(cx);
        let view = ws.workspace.ui.active_view;
        let project = ws
            .selected_project()
            .and_then(|id| ws.workspace.project(id))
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
        let status = self.browse.read(cx).status_summary(cx);
        let projects_shown = ws.workspace.ui.sidebar_visible;
        let outline_button = view == ViewKind::Browse && project.is_some();
        let outline_shown = self.browse.read(cx).outline_shown(cx);
        TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .gap_3()
                .child(
                    Button::new("toggle-projects")
                        .xsmall()
                        .ghost()
                        .icon(if projects_shown {
                            IconName::PanelLeftClose
                        } else {
                            IconName::PanelLeftOpen
                        })
                        .tooltip(if projects_shown {
                            "Hide Projects (⌃⌘S)"
                        } else {
                            "Show Projects (⌃⌘S)"
                        })
                        .on_click(
                            cx.listener(|this, _, _, cx| this.toggle_projects(&ToggleProjects, cx)),
                        ),
                )
                .child(
                    div()
                        .id("workspace-name")
                        .cursor_pointer()
                        .child(
                            Label::new(ws.workspace.name.clone())
                                .text_sm()
                                .font_semibold(),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.rename_workspace(&RenameWorkspace, window, cx)
                        })),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .child(tab("view-browse", "Browse", ViewKind::Browse, "⌘1"))
                        .child(tab("view-terminal", "Terminal", ViewKind::Terminal, "⌘2"))
                        .child(tab("view-review", "Review", ViewKind::Review, "⌘3")),
                )
                .child(
                    Label::new(
                        project
                            .map(|p| format!("Project: {p}"))
                            .unwrap_or_else(|| "No project selected".into()),
                    )
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .flex_1()
                    .truncate(),
                )
                .when_some(status, |h, s| {
                    h.child(
                        Label::new(s)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                })
                .child(
                    Button::new("refresh")
                        .xsmall()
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
                            .xsmall()
                            .ghost()
                            .icon(if outline_shown {
                                IconName::PanelRightClose
                            } else {
                                IconName::PanelRightOpen
                            })
                            .tooltip(if outline_shown {
                                "Hide Outline (⌘⇧B)"
                            } else {
                                "Show Outline (⌘⇧B)"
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
        let ui = &self.session.read(cx).workspace.ui;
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
                        s.workspace.ui.sidebar_width = f32::from(w);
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
            .key_context(WORKSPACE_CONTEXT)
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
            .on_action(cx.listener(Self::add_project))
            .on_action(cx.listener(Self::remove_selected_project))
            .on_action(cx.listener(Self::rename_workspace))
            .on_action(cx.listener(Self::new_workspace))
            .on_action(cx.listener(Self::open_workspace))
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
                        "RAD {} — native GPUI workspace for browsing, terminals and review.",
                        env!("CARGO_PKG_VERSION")
                    ),
                    cx,
                );
            }))
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().child(main))
    }
}
