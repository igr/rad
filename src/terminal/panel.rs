//! Window-owned terminal sessions and the Terminal view.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    label::Label,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_libghostty::{
    ClipboardOperation, TerminalColor, TerminalConfiguration, TerminalOptions, TerminalTheme,
};

use super::launch::{LaunchSpec, read_status_file, terminal_command};
use crate::app::RenameSession;
use crate::platform;
use crate::projects::model::{LaunchConfig, ProjectId};
use crate::projects::session::{Session, SessionEvent};

// The adapter macro uses GPUI names that this GPUI version marks deprecated.
#[allow(deprecated)]
mod ghostty_binding {
    gpui_libghostty::bind_gpui!(gpui_kit);
}
pub use ghostty_binding::Terminal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TerminalSessionId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub enum SessionState {
    Running,
    Exited { status: Option<i32> },
}

pub struct TerminalSession {
    pub id: TerminalSessionId,
    pub project_id: ProjectId,
    pub title: String,
    pub command_label: String,
    pub cwd: PathBuf,
    pub launch: Option<LaunchConfig>,
    pub terminal: Entity<Terminal>,
    pub state: SessionState,
    status_file: Option<PathBuf>,
}

impl TerminalSession {
    pub fn is_running(&self) -> bool {
        self.state == SessionState::Running
    }
}

pub struct TerminalPanel {
    session: Entity<Session>,
    sessions: Vec<TerminalSession>,
    active: Option<TerminalSessionId>,
    shown: bool,
    menu_open: bool,
    error: Option<String>,
    next_id: u64,
    status_dir: PathBuf,
    focus: FocusHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// Ghostty's own colors, for a running terminal when the new theme has no terminal colors.
/// New terminals then use Ghostty's defaults directly.
const GHOSTTY_COLORS: TerminalTheme = {
    const fn rgb(v: u32) -> TerminalColor {
        TerminalColor::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    TerminalTheme::new(
        rgb(0x282C34),
        rgb(0xFFFFFF),
        [
            rgb(0x1D1F21),
            rgb(0xCC6666),
            rgb(0xB5BD68),
            rgb(0xF0C674),
            rgb(0x81A2BE),
            rgb(0xB294BB),
            rgb(0x8ABEB7),
            rgb(0xC5C8C6),
            rgb(0x666666),
            rgb(0xD54E53),
            rgb(0xB9CA4A),
            rgb(0xE7C547),
            rgb(0x7AA6DA),
            rgb(0xC397D8),
            rgb(0x70C0B1),
            rgb(0xEAEAEA),
        ],
    )
};

/// The terminal colors of the current theme.
fn theme_colors(cx: &App) -> Option<TerminalTheme> {
    cx.try_global::<crate::config::UiTheme>()
        .and_then(|t| t.terminal)
}

impl TerminalPanel {
    /// Gives the running terminals the colors of a new theme.
    pub fn apply_theme(&mut self, theme: Option<TerminalTheme>, cx: &mut Context<Self>) {
        let theme = theme.unwrap_or(GHOSTTY_COLORS);
        for s in &self.sessions {
            if let Err(e) = s.terminal.update(cx, |t, _| t.update_theme(theme)) {
                log::warn!("terminal {:?}: the theme colors did not apply: {e}", s.id);
            }
        }
    }

    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                if this.update(cx, |this, cx| this.poll_liveness(cx)).is_err() {
                    break;
                }
            }
        });
        let sub = cx.subscribe(&session, |this, _, event, cx| {
            if let SessionEvent::SelectionChanged = event {
                // Selecting another project never changes or moves an existing session.
                this.select_first_for_selected_project(cx);
            }
        });
        let status_dir = std::env::temp_dir().join(format!("rad-{}", std::process::id()));
        Self {
            session,
            sessions: Vec::new(),
            active: None,
            shown: false,
            menu_open: false,
            error: None,
            next_id: 1,
            status_dir,
            focus: cx.focus_handle(),
            _poll: poll,
            _subscriptions: vec![sub],
        }
    }

    pub fn running_count(&self) -> usize {
        self.sessions.iter().filter(|s| s.is_running()).count()
    }

    pub fn running_for_project(&self, project: ProjectId) -> usize {
        self.sessions
            .iter()
            .filter(|s| s.project_id == project && s.is_running())
            .count()
    }

    fn poll_liveness(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        for s in &mut self.sessions {
            if s.state == SessionState::Running && !s.terminal.read(cx).is_alive() {
                let status = s.status_file.as_deref().and_then(read_status_file);
                s.state = SessionState::Exited { status };
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    fn select_first_for_selected_project(&mut self, cx: &mut Context<Self>) {
        let selected = self.session.read(cx).selected_project();
        let active_project = self
            .active
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.project_id);
        if selected.is_some()
            && active_project != selected
            && let Some(first) = self
                .sessions
                .iter()
                .find(|s| Some(s.project_id) == selected)
        {
            self.active = Some(first.id);
        }
        cx.notify();
    }

    /// Called when the Terminal view is shown or hidden. Processes keep running either way.
    pub fn set_shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        self.sync_visibility(window, cx);
        if shown {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    /// Re-applies native surface visibility (call after opening a dialog over the window).
    pub fn sync_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_visibility(window, cx);
    }

    /// Hides the surfaces while a menu of the window is open over them.
    pub fn set_menu_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = open;
        self.sync_visibility(window, cx);
    }

    /// Hides the surfaces while a context menu is open. Call it from the menu's builder.
    pub fn hide_under_menu(
        this: &WeakEntity<Self>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) {
        let _ = this.update(cx, |t, cx| t.set_menu_open(true, window, cx));
        let this = this.clone();
        let menu = cx.entity();
        cx.subscribe_in(&menu, window, move |_, _, _: &DismissEvent, window, cx| {
            let _ = this.update(cx, |t, cx| t.set_menu_open(false, window, cx));
        })
        .detach();
    }

    fn sync_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Native terminal surfaces sit above GPUI content; hide them under dialogs, sheets and
        // menus.
        let overlay = self.menu_open || window.has_active_dialog(cx) || window.has_active_sheet(cx);
        for s in &self.sessions {
            let visible = self.shown && !overlay && Some(s.id) == self.active;
            s.terminal.update(cx, |t, _| t.set_visible(visible));
        }
    }

    pub fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self
            .active
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
        {
            s.terminal.update(cx, |t, cx| t.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    pub fn select(&mut self, id: TerminalSessionId, window: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(id);
        self.sync_visibility(window, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Starts a session for `project`. `launch == None` starts the user's login shell.
    pub fn start(
        &mut self,
        project: ProjectId,
        launch: Option<LaunchConfig>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.spawn_session(project, launch, window, cx) {
            Ok(id) => {
                self.error = None;
                self.active = Some(id);
                self.sync_visibility(window, cx);
                self.focus_active(window, cx);
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn spawn_session(
        &mut self,
        project_id: ProjectId,
        launch: Option<LaunchConfig>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<TerminalSessionId, String> {
        let ws = self.session.read(cx);
        let project = ws
            .store
            .project(project_id)
            .ok_or("The project no longer exists.")?;
        if !project.root.is_dir() {
            return Err(format!(
                "Cannot start a terminal: {} is missing.",
                platform::tilde(&project.root)
            ));
        }
        let id = TerminalSessionId(self.next_id);
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let cwd = launch
            .as_ref()
            .and_then(|l| l.cwd.as_ref())
            .map(|c| PathBuf::from(platform::expand_home(&c.to_string_lossy(), home.as_deref())))
            .map(|c| {
                if c.is_absolute() {
                    c
                } else {
                    project.root.join(c)
                }
            })
            .unwrap_or_else(|| project.root.clone());
        let (spec, title, command_label, status_file) = match &launch {
            None => {
                let shell = ws.login_shell.clone();
                let name = shell
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "shell".into());
                let label = platform::tilde(&shell);
                (LaunchSpec::LoginShell { shell }, name, label, None)
            }
            Some(cfg) => {
                let env = ws.login_env.clone();
                if env.is_none() {
                    return Err(
                        "Your login shell environment is still loading. Try again in a moment."
                            .into(),
                    );
                }
                let dirs = env
                    .as_deref()
                    .map(|e| e.path_dirs())
                    .unwrap_or_else(|| platform::LoginEnvironment::default().path_dirs());
                let executable = platform::expand_home(&cfg.executable, home.as_deref());
                let exe = platform::find_executable(&executable, &dirs, &cwd).ok_or_else(|| {
                    format!(
                        "Command not found: {}. Set an absolute path in the launch settings. Searched: {}",
                        platform::tilde(Path::new(&cfg.executable)),
                        dirs.iter().map(|d| platform::tilde(d)).collect::<Vec<_>>().join(":")
                    )
                })?;
                let mut vars = cfg.env.clone();
                if let Some(path) = env.as_deref().and_then(|e| e.path_var()) {
                    vars.entry("PATH".into())
                        .or_insert_with(|| path.to_string());
                }
                std::fs::create_dir_all(&self.status_dir).map_err(|e| e.to_string())?;
                let status = self.status_dir.join(format!("session-{}.status", id.0));
                let _ = std::fs::remove_file(&status);
                let mut label = vec![platform::tilde(&exe)];
                label.extend(cfg.args.iter().cloned());
                (
                    LaunchSpec::Program {
                        executable: exe,
                        args: cfg.args.clone(),
                        env: vars,
                        status_file: Some(status.clone()),
                    },
                    cfg.name.clone(),
                    label.join(" "),
                    Some(status),
                )
            }
        };
        let mut options = TerminalOptions::new(terminal_command(&spec), cwd.clone());
        options.focus_on_spawn = self.shown;
        options.quiet_login = true;
        options.configuration = match theme_colors(cx) {
            Some(theme) => TerminalConfiguration::Custom(theme),
            None => TerminalConfiguration::Default,
        };
        // User-initiated pastes are allowed; programs reading the clipboard (OSC 52) are not.
        options.clipboard_approval = Some(Arc::new(|request| {
            request.operation == ClipboardOperation::Paste
        }));
        let terminal = Terminal::spawn(options, window, cx)
            .map_err(|e| format!("The terminal could not start: {e}"))?;
        self.next_id += 1;
        self.sessions.push(TerminalSession {
            id,
            project_id,
            title,
            command_label,
            cwd,
            launch,
            terminal,
            state: SessionState::Running,
            status_file,
        });
        Ok(id)
    }

    /// Restarts an exited session in place with the same launch settings.
    pub fn restart(&mut self, id: TerminalSessionId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let project = self.sessions[ix].project_id;
        let launch = self.sessions[ix].launch.clone();
        self.remove_session(id, cx);
        self.start(project, launch, window, cx);
    }

    /// Stops an owned session. Dropping the terminal closes its PTY; the component signals the
    /// process group it created (SIGHUP), never processes found by name.
    fn remove_session(&mut self, id: TerminalSessionId, cx: &mut Context<Self>) {
        if let Some(ix) = self.sessions.iter().position(|s| s.id == id) {
            let s = self.sessions.remove(ix);
            if let Some(f) = &s.status_file {
                let _ = std::fs::remove_file(f);
            }
            drop(s);
        }
        if self.active == Some(id) {
            let selected = self.session.read(cx).selected_project();
            self.active = self
                .sessions
                .iter()
                .find(|s| Some(s.project_id) == selected)
                .or_else(|| self.sessions.last())
                .map(|s| s.id);
        }
        cx.notify();
    }

    pub fn title(&self, id: TerminalSessionId) -> Option<String> {
        self.sessions
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.title.clone())
    }

    /// Gives session `id` a new name. It lasts while the session runs.
    pub fn rename(&mut self, id: TerminalSessionId, name: String, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.title = name;
            cx.notify();
        }
    }

    /// Closes the shown session, asking first when its process is still running.
    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.active {
            self.request_close(id, window, cx);
        }
    }

    /// Closes a session, asking first when its process is still running.
    pub fn request_close(
        &mut self,
        id: TerminalSessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.sessions.iter().find(|s| s.id == id) else {
            return;
        };
        if !s.is_running() {
            self.remove_session(id, cx);
            self.sync_visibility(window, cx);
            return;
        }
        let title = s.title.clone();
        let panel = cx.entity().downgrade();
        let panel2 = panel.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let panel = panel.clone();
            let panel2 = panel2.clone();
            alert
                .title(format!("Terminate “{title}”?"))
                .description("The running process and its children in this session will be stopped. Its output will be lost.")
                .confirm()
                .ok_text("Terminate")
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let _ = panel.update(cx, |this, cx| {
                        this.remove_session(id, cx);
                        this.sync_visibility(window, cx);
                    });
                    true
                })
                .on_close(move |_, window, cx| {
                    let _ = panel2.update(cx, |this, cx| {
                        this.sync_visibility(window, cx);
                        cx.notify();
                    });
                })
        });
        self.sync_visibility(window, cx);
    }

    /// Stops every session of `project` (used when the project is removed).
    pub fn terminate_project(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        let ids: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| s.project_id == project)
            .map(|s| s.id)
            .collect();
        for id in ids {
            self.remove_session(id, cx);
        }
    }

    pub fn terminate_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.sessions.iter().map(|s| s.id).collect();
        for id in ids {
            self.remove_session(id, cx);
        }
        let _ = std::fs::remove_dir_all(&self.status_dir);
    }

    pub fn new_shell_for_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.session.read(cx).selected_project() {
            self.start(project, None, window, cx);
        }
    }

    fn render_session_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.session.read(cx);
        let selected_project = ws.selected_project();
        let mut col = v_flex()
            .gap_1()
            .p_2()
            .w(px(230.))
            .h_full()
            .bg(crate::config::colors(cx).panel_background)
            .border_r_1()
            .border_color(cx.theme().border);
        if let Some(project) = selected_project.and_then(|id| ws.store.project(id)) {
            let project_id = project.id;
            col = col.child(
                Label::new(format!("New in {}", project.name))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
            col = col.child(
                Button::new("new-shell")
                    .small()
                    .icon(Icon::new(gpui_kit::assets::IconName::SquareTerminal))
                    .label("Shell")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start(project_id, None, window, cx)
                    })),
            );
            for (ix, cfg) in project.launch_configs.iter().enumerate() {
                let cfg = cfg.clone();
                col = col.child(
                    Button::new(("launch", ix))
                        .small()
                        .icon(Icon::new(gpui_kit::assets::IconName::Play))
                        .label(cfg.name.clone())
                        .tooltip(format!(
                            "{} {}",
                            platform::tilde(Path::new(&cfg.executable)),
                            cfg.args.join(" ")
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start(project_id, Some(cfg.clone()), window, cx)
                        })),
                );
            }
        }
        col = col.child(
            Button::new("edit-launch")
                .xsmall()
                .ghost()
                .label("Edit Commands…")
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(crate::app::EditLaunchConfigs), cx)
                }),
        );
        col = col.child(div().h_2());
        col = col.child(
            Label::new("Sessions")
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        );
        if self.sessions.is_empty() {
            col = col.child(
                Label::new("No sessions yet")
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        let panel = cx.entity().downgrade();
        for project in ws.store.open_projects() {
            let mine: Vec<&TerminalSession> = self
                .sessions
                .iter()
                .filter(|s| s.project_id == project.id)
                .collect();
            if mine.is_empty() {
                continue;
            }
            col = col.child(
                Label::new(project.name.clone())
                    .text_xs()
                    .font_semibold()
                    .mt_1(),
            );
            let running = crate::config::colors(cx).projects_open_mark;
            for s in mine {
                let id = s.id;
                let panel = panel.clone();
                let active = Some(id) == self.active;
                let state = match &s.state {
                    SessionState::Running => "running".to_string(),
                    SessionState::Exited { status: Some(c) } => format!("exited {c}"),
                    SessionState::Exited { status: None } => "exited".to_string(),
                };
                col = col.child(
                    h_flex()
                        .id(("session-row", id.0))
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .when(active, |d| d.bg(cx.theme().accent))
                        .hover(|d| d.bg(cx.theme().accent.opacity(0.6)))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                            this.select(id, window, cx);
                            if ev.click_count() == 2 {
                                window.dispatch_action(Box::new(RenameSession { id }), cx);
                            }
                        }))
                        .child(div().size(px(7.)).rounded_full().bg(if s.is_running() {
                            running
                        } else {
                            cx.theme().muted_foreground
                        }))
                        .child(
                            Label::new(format!("{} #{}", s.title, id.0))
                                .text_sm()
                                .flex_1(),
                        )
                        .child(
                            Label::new(state)
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .context_menu(move |menu, window, cx| {
                            Self::hide_under_menu(&panel, window, cx);
                            menu.item(PopupMenuItem::new("Rename…").on_click(
                                move |_, window, cx| {
                                    window.dispatch_action(Box::new(RenameSession { id }), cx)
                                },
                            ))
                        }),
                );
            }
        }
        col
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_visibility(window, cx);
        let active = self
            .active
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));
        let ws = self.session.read(cx);
        let main: AnyElement = match active {
            Some(s) => {
                let project_name = ws
                    .store
                    .project(s.project_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "removed project".into());
                let id = s.id;
                let running = s.is_running();
                let header = h_flex()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(Icon::new(gpui_kit::assets::IconName::SquareTerminal).small())
                    .child(
                        Label::new(format!("{} — {}", project_name, s.title))
                            .text_sm()
                            .font_semibold(),
                    )
                    .child(
                        Label::new(format!(
                            "{}  ·  {}",
                            platform::tilde(&s.cwd),
                            s.command_label
                        ))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .flex_1()
                        .truncate(),
                    )
                    .child(match &s.state {
                        SessionState::Running => Label::new("Running")
                            .text_xs()
                            .text_color(cx.theme().success),
                        SessionState::Exited { status: Some(c) } => {
                            Label::new(format!("Exited with status {c}"))
                                .text_xs()
                                .text_color(cx.theme().danger)
                        }
                        SessionState::Exited { status: None } => {
                            Label::new("Exited").text_xs().text_color(cx.theme().danger)
                        }
                    })
                    .when(!running, |h| {
                        h.child(
                            Button::new("restart")
                                .xsmall()
                                .label("Start Again")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.restart(id, window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("rename-session")
                            .xsmall()
                            .ghost()
                            .label("Rename…")
                            .tooltip("Or double-click the session in the list")
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(Box::new(RenameSession { id }), cx)
                            }),
                    )
                    .child(
                        Button::new("close-session")
                            .xsmall()
                            .ghost()
                            .label(if running { "Terminate…" } else { "Close" })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.request_close(id, window, cx)
                            })),
                    );
                v_flex()
                    .size_full()
                    .child(header)
                    .child(div().flex_1().min_h_0().child(s.terminal.clone()))
                    .into_any_element()
            }
            None => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Label::new("No terminal session selected")
                        .text_color(cx.theme().muted_foreground),
                )
                .when(ws.selected_project().is_some(), |d| {
                    d.child(
                        Button::new("start-shell-empty")
                            .label("Start a Shell in the Selected Project")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_shell_for_selected(window, cx)
                            })),
                    )
                })
                .when(ws.selected_project().is_none(), |d| {
                    d.child(Label::new("No open project. Open one in the Projects bar.").text_sm())
                })
                .into_any_element(),
        };
        let error = self.error.clone();
        h_flex()
            .size_full()
            .track_focus(&self.focus)
            .child(self.render_session_list(cx))
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .when_some(error, |d, e| {
                        d.child(
                            h_flex()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .bg(cx.theme().danger.opacity(0.12))
                                .child(Icon::new(gpui_kit::assets::IconName::CircleAlert).small())
                                .child(Label::new(e).text_sm().flex_1())
                                .child(
                                    Button::new("launch-settings")
                                        .xsmall()
                                        .label("Launch Settings…")
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(
                                                Box::new(crate::app::EditLaunchConfigs),
                                                cx,
                                            )
                                        }),
                                )
                                .child(
                                    Button::new("dismiss-error")
                                        .xsmall()
                                        .ghost()
                                        .label("Dismiss")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.error = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .child(main),
            )
    }
}

impl Drop for TerminalPanel {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.status_dir);
    }
}
