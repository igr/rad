//! Window-owned terminal sessions and the Terminal view.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Escape, Input, InputEvent, InputState},
    label::Label,
    menu::PopupMenu,
    native_menu::NativeMenu,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_libghostty::{
    ClipboardOperation, TerminalColor, TerminalConfiguration, TerminalOptions, TerminalTheme,
};

use super::history::{self, Agent, PastSession};
use super::launch::{LaunchSpec, terminal_command};
use crate::app::assets::rad_icon;
use crate::app::layout::{FittedLayout, SIDE_MIN, fit_sides, view_width};
use crate::app::{
    NextSession, PreviousSession, RenameSession, SelectSession, TERMINAL_VIEW_CONTEXT, step_index,
};
use crate::config::{ShellCommand, ShellCommands};
use crate::platform;
use crate::projects::model::{ProjectId, group_name};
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
    Exited,
}

pub struct TerminalSession {
    pub id: TerminalSessionId,
    pub project_id: ProjectId,
    pub title: String,
    pub command_label: String,
    pub cwd: PathBuf,
    /// `None`: the built-in Terminal (the login shell).
    pub command: Option<ShellCommand>,
    pub terminal: Entity<Terminal>,
    pub state: SessionState,
}

impl TerminalSession {
    pub fn is_running(&self) -> bool {
        self.state == SessionState::Running
    }
}

/// A picture of the active terminal that stands in for it while a menu, a dialog or a note hides
/// it.
struct Snapshot {
    session: TerminalSessionId,
    /// The terminal's last frame; `None` when Ghostty had no frame to give.
    picture: Option<Arc<RenderImage>>,
    /// A frame with the picture was drawn. The terminal hides only on a later frame: GPUI's
    /// frames reach the screen later than AppKit hides a view, so its area would be empty for a
    /// frame.
    drawn: bool,
}

pub struct TerminalPanel {
    session: Entity<Session>,
    sessions: Vec<TerminalSession>,
    active: Option<TerminalSessionId>,
    shown: bool,
    menu_open: bool,
    /// While a menu, a dialog or a note is open over the active terminal: its picture.
    snapshot: Option<Snapshot>,
    error: Option<String>,
    next_id: u64,
    focus: FocusHandle,
    /// The session whose name the header shows as a text field, while it is renamed.
    renaming: Option<(TerminalSessionId, Entity<InputState>, Subscription)>,
    /// The Claude and Codex folders that are open, while RAD runs, with how many sessions each
    /// lists.
    open_folders: HashMap<Agent, usize>,
    /// Past sessions by agent and project folder; `None` while the first read runs.
    past: HashMap<(Agent, PathBuf), Option<Vec<PastSession>>>,
    /// The user's home folder, where `.claude` and `.codex` are.
    home: PathBuf,
    /// The list of sessions and the terminal.
    panels: FittedLayout,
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
                this.load_past(cx);
            }
        });
        Self {
            session,
            sessions: Vec::new(),
            active: None,
            shown: false,
            menu_open: false,
            snapshot: None,
            error: None,
            next_id: 1,
            focus: cx.focus_handle(),
            renaming: None,
            open_folders: HashMap::new(),
            past: HashMap::new(),
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default(),
            panels: FittedLayout::default(),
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
                s.state = SessionState::Exited;
                changed = true;
            }
        }
        if changed {
            // An ended Claude or Codex session is now in its folder.
            self.load_past(cx);
            cx.notify();
        }
    }

    fn select_first_for_selected_project(&mut self, cx: &mut Context<Self>) {
        let selected = self.session.read(cx).selected_project(cx);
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
            self.load_past(cx);
        }
        cx.notify();
    }

    /// Opens or closes the folder of past `agent` sessions. It opens with `LISTED` sessions.
    fn toggle_folder(&mut self, agent: Agent, cx: &mut Context<Self>) {
        if self.open_folders.remove(&agent).is_none() {
            self.open_folders.insert(agent, history::LISTED);
            self.load_past(cx);
        }
        cx.notify();
    }

    /// "…more": the open folder of `agent` lists `LISTED` more sessions.
    fn list_more(&mut self, agent: Agent, cx: &mut Context<Self>) {
        if let Some(listed) = self.open_folders.get_mut(&agent) {
            *listed += history::LISTED;
            self.load_past(cx);
        }
        cx.notify();
    }

    /// Reads, in the background, the past sessions of the open folders for the selected
    /// project's folder: one more than a folder lists, so it knows when to show "…more". A list
    /// read before stays until the new one arrives.
    pub fn load_past(&mut self, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let Some(folder) = ws
            .selected_project(cx)
            .and_then(|id| ws.store(cx).project(id))
            .map(|p| p.root.clone())
        else {
            return;
        };
        let shown = crate::config::show_agents(cx);
        for agent in Agent::ALL {
            let Some(&listed) = self.open_folders.get(&agent) else {
                continue;
            };
            if !shown.shows(agent) {
                continue;
            }
            let key = (agent, folder.clone());
            self.past.entry(key.clone()).or_insert(None);
            let (home, folder) = (self.home.clone(), folder.clone());
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let list = cx
                    .background_spawn(async move { agent.sessions(&home, &folder, listed + 1) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    // A shorter read that ends after a longer one would hide "…more".
                    if this.open_folders.get(&agent) == Some(&listed) {
                        this.past.insert(key, Some(list));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// Hides the surfaces while a menu of the window is open over them.
    pub fn set_menu_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = open;
        self.sync_visibility(window, cx);
        cx.notify();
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

    pub fn sync_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Native terminal surfaces sit above GPUI content; hide them under dialogs, sheets, menus
        // and notes (a note shows for a few seconds, and RAD shows notes rarely). A picture of the
        // active terminal, taken before it hides, stands in for it meanwhile.
        let overlay = self.menu_open
            || window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
            || !window.notifications(cx).is_empty();
        let pictured = pictured(self.shown, overlay, self.active);
        if self.snapshot.as_ref().map(|s| s.session) != pictured {
            if let Some(picture) = self.snapshot.take().and_then(|s| s.picture) {
                let _ = window.drop_image(picture);
            }
            self.snapshot = pictured.map(|session| {
                let terminal = self.sessions.iter().find(|s| s.id == session);
                let picture =
                    terminal.and_then(|s| s.terminal.update(cx, |t, _| t.snapshot()).ok());
                Snapshot {
                    session,
                    picture,
                    drawn: false,
                }
            });
        }
        let hidden = self
            .snapshot
            .as_ref()
            .map_or(overlay, |s| hides(overlay, s.picture.is_some(), s.drawn));
        for s in &self.sessions {
            let visible = self.shown && !hidden && Some(s.id) == self.active;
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

    /// ⌥1–⌥9: selects session `number` of the Sessions list.
    fn select_number(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let open: Vec<ProjectId> = ws.open_projects(cx).map(|p| p.id).collect();
        if let Some(id) = numbered(&open, &self.sessions, |s| s.project_id, number).map(|s| s.id) {
            self.select(id, window, cx);
        }
    }

    /// ⌘⌥← ⌘⌥→ and ⇧⌘[ ⇧⌘]: selects the session above or below the active one in the Sessions
    /// list.
    fn step_session(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let open: Vec<ProjectId> = ws.open_projects(cx).map(|p| p.id).collect();
        let active = self.active;
        let next = neighbor(
            &open,
            &self.sessions,
            |s| s.project_id,
            |s| Some(s.id) == active,
            forward,
        );
        if let Some(id) = next.map(|s| s.id) {
            self.select(id, window, cx);
        }
    }

    /// Starts a session for `project`. `command == None` starts the built-in Terminal.
    pub fn start(
        &mut self,
        project: ProjectId,
        command: Option<ShellCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.spawn_session(project, command, window, cx) {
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
        command: Option<ShellCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<TerminalSessionId, String> {
        let ws = self.session.read(cx);
        let project = ws
            .store(cx)
            .project(project_id)
            .ok_or("The project no longer exists.")?;
        if !project.root.is_dir() {
            return Err(format!(
                "Cannot start a terminal: {} is missing.",
                platform::tilde(&project.root)
            ));
        }
        let id = TerminalSessionId(self.next_id);
        let cwd = project.root.clone();
        let shell = ws.login_shell(cx);
        let (spec, title, command_label) = match &command {
            None => {
                let name = shell
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "shell".into());
                let label = platform::tilde(&shell);
                (LaunchSpec::LoginShell { shell }, name, label)
            }
            Some(c) => (
                LaunchSpec::ShellCommand {
                    shell,
                    command: c.command.clone(),
                },
                c.name.clone(),
                c.command.clone(),
            ),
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
            command,
            terminal,
            state: SessionState::Running,
        });
        Ok(id)
    }

    /// Restarts an exited session in place with the same command.
    pub fn restart(&mut self, id: TerminalSessionId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let project = self.sessions[ix].project_id;
        let command = self.sessions[ix].command.clone();
        self.remove_session(id, cx);
        self.start(project, command, window, cx);
    }

    /// Stops an owned session. Dropping the terminal closes its PTY; the component signals the
    /// process group it created (SIGHUP), never processes found by name.
    fn remove_session(&mut self, id: TerminalSessionId, cx: &mut Context<Self>) {
        if let Some(ix) = self.sessions.iter().position(|s| s.id == id) {
            drop(self.sessions.remove(ix));
        }
        if self.active == Some(id) {
            let selected = self.session.read(cx).selected_project(cx);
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

    /// Rename: shows session `id` and turns its name in the header into a text field. No dialog,
    /// so the terminal stays visible. Enter or a click elsewhere keeps the new name; Escape keeps
    /// the old one.
    pub fn start_rename(
        &mut self,
        id: TerminalSessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((renamed, input, _)) = &self.renaming
            && *renamed == id
        {
            input.update(cx, |i, cx| i.focus(window, cx));
            return;
        }
        // Another session's Rename ends first and keeps its typed name.
        self.finish_rename(true, window, cx);
        let Some(title) = self.title(id) else {
            return;
        };
        if self.active != Some(id) {
            self.select(id, window, cx);
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |i, cx| {
            i.select_all(window, cx);
            i.focus(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_rename(true, window, cx);
            }
        });
        self.renaming = Some((id, input, events));
        cx.notify();
    }

    /// Ends Rename; `keep` saves the typed name unless it is blank. The terminal gets the keys
    /// again.
    fn finish_rename(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, input, _)) = self.renaming.take() else {
            return;
        };
        let text = input.read(cx).value().to_string();
        if keep && let Some(name) = group_name(&text) {
            self.rename(id, name.to_string(), cx);
        }
        self.focus_active(window, cx);
        cx.notify();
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
        // A macOS alert opens above the terminal surface, so the terminal stays visible.
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Terminate “{}”?", s.title),
            Some(
                "The running process and its children in this session will be stopped. Its \
                 output will be lost.",
            ),
            &[
                PromptButton::ok("Terminate"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.remove_session(id, cx);
                    this.sync_visibility(window, cx);
                });
            }
        })
        .detach();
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
    }

    pub fn new_shell_for_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.session.read(cx).selected_project(cx) {
            self.start(project, None, window, cx);
        }
    }

    /// A "New in" row: a button that starts `command` (`None`: the login shell). Claude and Codex
    /// have an arrow before it that opens their folder of past sessions; other rows leave room
    /// for one.
    fn start_row(
        &self,
        project: ProjectId,
        command: Option<ShellCommand>,
        agent: Option<Agent>,
        ix: usize,
        dark: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let name = command
            .as_ref()
            .map_or("Terminal", |c| c.name.as_str())
            .to_string();
        let arrow = div().flex_none().w(px(18.)).h_6();
        let arrow = match agent {
            Some(agent) => {
                let open = self.open_folders.contains_key(&agent);
                let hover = cx.theme().accent.opacity(0.6);
                arrow
                    .id(("folder", ix))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(move |d| d.bg(hover))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new("Past sessions in this folder")
                            .build(window, cx)
                    })
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_folder(agent, cx)))
                    .into_any_element()
            }
            None => arrow.into_any_element(),
        };
        h_flex().gap_1().child(arrow).child(
            Button::new(("start", ix))
                .small()
                .flex_1()
                .accessibility_label(name.clone())
                .child(command_icon(command.as_ref(), dark))
                .child(SharedString::from(name))
                .when_some(command.as_ref(), |b, c| b.tooltip(c.command.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start(project, command.clone(), window, cx)
                })),
        )
    }

    /// The rows of an open Claude or Codex folder: the `listed` newest sessions of `folder`, a
    /// click resumes one in a new session; then "…more" when there are more.
    fn past_rows(
        &self,
        project: ProjectId,
        agent: Agent,
        listed: usize,
        folder: &Path,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let muted = cx.theme().muted_foreground;
        let note = |text: &'static str| {
            div()
                .pl(px(28.))
                .child(Label::new(text).text_xs().text_color(muted))
                .into_any_element()
        };
        let list = match self.past.get(&(agent, folder.to_path_buf())) {
            None | Some(None) => return vec![note("Reading…")],
            Some(Some(list)) if list.is_empty() => return vec![note("No sessions in this folder")],
            Some(Some(list)) => list,
        };
        let now = SystemTime::now();
        let (id, more_id) = match agent {
            Agent::Claude => ("past-claude", "more-claude"),
            Agent::Codex => ("past-codex", "more-codex"),
            Agent::OpenCode => ("past-opencode", "more-opencode"),
        };
        let mut rows: Vec<AnyElement> = list
            .iter()
            .take(listed)
            .enumerate()
            .map(|(i, past)| {
                let command = agent.resume(past);
                let title = SharedString::from(past.title.clone());
                h_flex()
                    .id((id, i))
                    .gap_2()
                    .pl(px(28.))
                    .pr_1()
                    .py(px(2.))
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|d| d.bg(cx.theme().accent.opacity(0.6)))
                    .child(Label::new(title.clone()).text_xs().truncate().flex_1())
                    .child(
                        Label::new(history::age(now, past.modified))
                            .text_xs()
                            .text_color(muted),
                    )
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start(project, Some(command.clone()), window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        if list.len() > listed {
            rows.push(
                div()
                    .id(more_id)
                    .pl(px(28.))
                    .pr_1()
                    .py(px(2.))
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|d| d.bg(cx.theme().accent.opacity(0.6)))
                    .child(Label::new("…more").text_xs().text_color(muted))
                    .on_click(cx.listener(move |this, _, _, cx| this.list_more(agent, cx)))
                    .into_any_element(),
            );
        }
        rows
    }

    fn render_session_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().mode.is_dark();
        let ws = self.session.read(cx);
        let selected_project = ws.selected_project(cx);
        let mut col = v_flex().flex_shrink_0().gap_1().p_2();
        if let Some(project) = selected_project.and_then(|id| ws.store(cx).project(id)) {
            let project_id = project.id;
            col = col.child(
                Label::new(format!("New in {}", project.name))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            );
            // Terminal, Claude, Codex and OpenCode are built in; then the commands of config.json.
            let shown = crate::config::show_agents(cx);
            let extra = cx
                .try_global::<ShellCommands>()
                .map(|c| history::extra_commands(&c.0))
                .unwrap_or_default();
            let folder = project.root.clone();
            let mut ix = 0;
            col = col.child(self.start_row(project_id, None, None, ix, dark, cx));
            for agent in Agent::ALL {
                if !shown.shows(agent) {
                    continue;
                }
                ix += 1;
                let command = Some(agent.command());
                let folder_of = Some(agent).filter(|a| a.lists_sessions());
                col = col.child(self.start_row(project_id, command, folder_of, ix, dark, cx));
                if let Some(&listed) = self.open_folders.get(&agent) {
                    col = col.children(self.past_rows(project_id, agent, listed, &folder, cx));
                }
            }
            for command in extra {
                ix += 1;
                col = col.child(self.start_row(project_id, Some(command), None, ix, dark, cx));
            }
        }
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
        let open: Vec<ProjectId> = ws.open_projects(cx).map(|p| p.id).collect();
        for (project, mine) in by_open_project(&open, &self.sessions, |s| s.project_id) {
            let name = ws.store(cx).project(project).map(|p| p.name.clone());
            col = col.child(
                Label::new(name.unwrap_or_default())
                    .text_xs()
                    .font_semibold()
                    .mt_1(),
            );
            for s in mine {
                let id = s.id;
                let active = Some(id) == self.active;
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
                        .child(command_icon(s.command.as_ref(), dark))
                        .child(
                            Label::new(format!("{} #{}", s.title, id.0))
                                .text_sm()
                                .flex_1(),
                        )
                        .child(
                            div()
                                .flex_none()
                                .size(px(7.))
                                .rounded_full()
                                .bg(state_color(&s.state, cx)),
                        )
                        // A native menu opens above the terminal surface, so the terminal
                        // stays visible.
                        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                            cx.stop_propagation();
                            NativeMenu::new()
                                .menu("Rename", Box::new(RenameSession { id }))
                                .show(ev.position, window, cx);
                        }),
                );
            }
        }
        // Open folders and many sessions can be taller than the window.
        v_flex()
            .id("session-list")
            .size_full()
            .overflow_y_scroll()
            .bg(crate::config::colors(cx).panel_background)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(col)
    }
}

/// The sessions as the Sessions list shows them: by open project, in the order of the open
/// projects; each project's sessions in start order.
fn by_open_project<'a, T>(
    open: &[ProjectId],
    sessions: &'a [T],
    project_of: impl Fn(&T) -> ProjectId,
) -> Vec<(ProjectId, Vec<&'a T>)> {
    open.iter()
        .map(|&p| {
            let mine: Vec<&T> = sessions.iter().filter(|s| project_of(s) == p).collect();
            (p, mine)
        })
        .filter(|(_, mine)| !mine.is_empty())
        .collect()
}

/// Session `number` of the Sessions list, counted from 1.
fn numbered<'a, T>(
    open: &[ProjectId],
    sessions: &'a [T],
    project_of: impl Fn(&T) -> ProjectId,
    number: usize,
) -> Option<&'a T> {
    let index = number.checked_sub(1)?;
    by_open_project(open, sessions, project_of)
        .into_iter()
        .flat_map(|(_, mine)| mine)
        .nth(index)
}

/// The session after (`forward`) or before the active one in the Sessions list, going round at
/// its ends.
fn neighbor<'a, T>(
    open: &[ProjectId],
    sessions: &'a [T],
    project_of: impl Fn(&T) -> ProjectId,
    is_active: impl Fn(&T) -> bool,
    forward: bool,
) -> Option<&'a T> {
    let list: Vec<&T> = by_open_project(open, sessions, project_of)
        .into_iter()
        .flat_map(|(_, mine)| mine)
        .collect();
    let current = list.iter().position(|s| is_active(s));
    step_index(current, list.len(), forward).map(|ix| list[ix])
}

/// The icon of a command and of its sessions: the command's own icon, or the terminal icon.
/// `dark`: the theme is dark.
fn command_icon(command: Option<&ShellCommand>, dark: bool) -> AnyElement {
    let icon = command.and_then(|c| c.icon.as_deref());
    match icon.and_then(|name| rad_icon(name, dark)) {
        Some(path) => img(path).flex_none().size_3p5().into_any_element(),
        None => Icon::new(gpui_kit::assets::IconName::SquareTerminal)
            .small()
            .into_any_element(),
    }
}

/// The session that a picture stands in for, while its terminal hides under a menu, a dialog or a
/// note: the active session, while the Terminal view shows.
fn pictured(
    shown: bool,
    overlay: bool,
    active: Option<TerminalSessionId>,
) -> Option<TerminalSessionId> {
    active.filter(|_| shown && overlay)
}

/// Whether the active terminal hides while a menu, a dialog or a note is open over it. With a
/// `picture`, only once a frame with it was `drawn`.
fn hides(overlay: bool, picture: bool, drawn: bool) -> bool {
    overlay && (!picture || drawn)
}

/// The color of a session's state, in the session list and the header: while it runs, the
/// green of the Projects bar's open mark; once it exited, red.
fn state_color(state: &SessionState, cx: &App) -> Hsla {
    match state {
        SessionState::Running => crate::config::colors(cx).projects_open_mark,
        SessionState::Exited => cx.theme().danger,
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::scale::sync_layer_scale(window);
        self.sync_visibility(window, cx);
        // This frame draws the picture under the terminal; the next one hides the terminal.
        if let Some(s) = self
            .snapshot
            .as_mut()
            .filter(|s| s.picture.is_some() && !s.drawn)
        {
            s.drawn = true;
            window.request_animation_frame();
        }
        let dark = cx.theme().mode.is_dark();
        let active = self
            .active
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));
        let ws = self.session.read(cx);
        let main: AnyElement = match active {
            Some(s) => {
                let project_name = ws
                    .store(cx)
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
                    .child(command_icon(s.command.as_ref(), dark))
                    .child(match self.renaming.as_ref().filter(|(r, _, _)| *r == id) {
                        Some((_, input, _)) => h_flex()
                            .gap_1()
                            .child(
                                Label::new(format!("{project_name} —"))
                                    .text_sm()
                                    .font_semibold(),
                            )
                            .child(
                                div()
                                    .w(px(220.))
                                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                                        this.finish_rename(false, window, cx)
                                    }))
                                    .child(Input::new(input).xsmall()),
                            )
                            .into_any_element(),
                        None => Label::new(format!("{} — {}", project_name, s.title))
                            .text_sm()
                            .font_semibold()
                            .into_any_element(),
                    })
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
                    .child(
                        Label::new(match &s.state {
                            SessionState::Running => "Running",
                            SessionState::Exited => "Exited",
                        })
                        .text_xs()
                        .text_color(state_color(&s.state, cx)),
                    )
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
                            .icon(Icon::new(IconName::Pencil))
                            .label("Rename")
                            .tooltip("Or double-click the session in the list")
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(Box::new(RenameSession { id }), cx)
                            }),
                    )
                    .child(
                        Button::new("close-session")
                            .xsmall()
                            .ghost()
                            .icon(Icon::new(if running {
                                IconName::CircleStop
                            } else {
                                IconName::X
                            }))
                            .label(if running { "Terminate" } else { "Close" })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.request_close(id, window, cx)
                            })),
                    );
                let picture = self
                    .snapshot
                    .as_ref()
                    .filter(|snapshot| snapshot.session == s.id)
                    .and_then(|snapshot| snapshot.picture.clone());
                v_flex()
                    .size_full()
                    .child(header)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .child(s.terminal.clone())
                            .when_some(picture, |d, picture| {
                                d.child(
                                    img(picture)
                                        .absolute()
                                        .inset_0()
                                        .size_full()
                                        .object_fit(ObjectFit::Fill),
                                )
                            }),
                    )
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
                .when(ws.selected_project(cx).is_some(), |d| {
                    d.child(
                        Button::new("start-shell-empty")
                            .label("Start a Shell in the Selected Project")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_shell_for_selected(window, cx)
                            })),
                    )
                })
                .when(ws.selected_project(cx).is_none(), |d| {
                    d.child(Label::new("No open project. Open one in the Projects bar.").text_sm())
                })
                .into_any_element(),
        };
        let error = self.error.clone();
        let right = v_flex()
            .size_full()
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
            .child(main);
        // In a narrow window the list gives up width, so the terminal keeps room.
        let (list_width, available) = {
            let ui = self.session.read(cx).ui(cx);
            (
                ui.terminal_list_width,
                view_width(
                    f32::from(window.viewport_size().width),
                    ui.sidebar_visible,
                    ui.sidebar_width,
                ),
            )
        };
        let fits = fit_sides(available, &[(list_width, SIDE_MIN)]);
        let state = self.panels.state(&fits, cx);
        let session = self.session.clone();
        let layout = h_resizable("terminal-layout")
            .with_state(&state)
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                session.update(cx, |s, cx| {
                    s.update_ui(cx, |ui| {
                        if let Some(w) = sizes.first() {
                            ui.terminal_list_width = f32::from(*w);
                        }
                    })
                });
            })
            .child(
                resizable_panel()
                    .size(px(list_width))
                    .size_range(fits[0].range(160.0..600.0))
                    .fixed()
                    .child(self.render_session_list(cx)),
            )
            .child(resizable_panel().child(right));
        h_flex()
            .size_full()
            .key_context(TERMINAL_VIEW_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, a: &SelectSession, window, cx| {
                this.select_number(a.number, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PreviousSession, window, cx| {
                this.step_session(false, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &NextSession, window, cx| {
                    this.step_session(true, window, cx)
                }),
            )
            .child(layout)
    }
}

#[cfg(test)]
mod tests {
    use super::{TerminalSessionId, by_open_project, hides, neighbor, numbered, pictured};
    use crate::projects::model::ProjectId;

    #[test]
    fn a_picture_stands_in_for_the_active_terminal_only_under_an_overlay() {
        let active = Some(TerminalSessionId(1));
        assert_eq!(pictured(true, true, active), active);
        assert_eq!(pictured(true, false, active), None);
        assert_eq!(pictured(false, true, active), None);
        assert_eq!(pictured(true, true, None), None);
    }

    #[test]
    fn the_terminal_hides_only_once_its_picture_is_on_screen() {
        assert!(!hides(false, true, true));
        // The picture is drawn under the terminal first; it hides on the next frame.
        assert!(!hides(true, true, false));
        assert!(hides(true, true, true));
        // No picture to wait for.
        assert!(hides(true, false, false));
    }

    #[test]
    fn the_list_groups_sessions_by_open_project_and_alt_numbers_count_its_rows() {
        let (a, b, closed) = (ProjectId::new(), ProjectId::new(), ProjectId::new());
        // (session, project), in start order.
        let sessions = [(1, b), (2, a), (3, closed), (4, b)];
        let groups: Vec<(ProjectId, Vec<i32>)> = by_open_project(&[a, b], &sessions, |s| s.1)
            .into_iter()
            .map(|(p, g)| (p, g.iter().map(|s| s.0).collect()))
            .collect();
        assert_eq!(groups, vec![(a, vec![2]), (b, vec![1, 4])]);
        let number = |n| numbered(&[a, b], &sessions, |s| s.1, n).map(|s| s.0);
        assert_eq!(
            [number(1), number(2), number(3), number(4), number(0)],
            [Some(2), Some(1), Some(4), None, None]
        );
    }

    #[test]
    fn up_and_down_go_through_the_list_and_round_at_its_ends() {
        let (a, b, closed) = (ProjectId::new(), ProjectId::new(), ProjectId::new());
        // The list shows 2, then 1 and 4; session 3 belongs to a closed project.
        let sessions = [(1, b), (2, a), (3, closed), (4, b)];
        let step = |active: Option<i32>, forward| {
            neighbor(
                &[a, b],
                &sessions,
                |s| s.1,
                |s| Some(s.0) == active,
                forward,
            )
            .map(|s| s.0)
        };
        assert_eq!(step(Some(2), true), Some(1));
        assert_eq!(step(Some(1), true), Some(4));
        assert_eq!(step(Some(4), true), Some(2));
        assert_eq!(step(Some(2), false), Some(4));
        assert_eq!(step(Some(1), false), Some(2));
        assert_eq!(step(None, true), Some(2));
        assert_eq!(step(None, false), Some(4));
        // A session that the list does not show counts as none.
        assert_eq!(step(Some(3), true), Some(2));
        let none: [(i32, ProjectId); 0] = [];
        assert_eq!(
            neighbor(&[a], &none, |s| s.1, |_| true, true).map(|s| s.0),
            None
        );
    }
}
