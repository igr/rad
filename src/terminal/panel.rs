//! Window-owned terminal sessions and the Terminal view.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _, button::Button, h_flex,
    label::Label, menu::ContextMenuExt as _, notification::Notification, resizable::resize_handle,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_libghostty::{
    ClipboardOperation, TerminalColor, TerminalConfiguration, TerminalOptions, TerminalTheme,
};

use super::ghostty::TerminalEvent;
use super::history::{self, Agent, PastSession};
use super::launch::{LaunchSpec, terminal_command};
use crate::app::assets::rad_icon;
use crate::app::ui;
use crate::app::{
    MoveSessionLeft, MoveSessionRight, NextSession, PreviousSession, RenameSession, SplitDown,
    SplitRight, SwitchHalf, TERMINAL_VIEW_CONTEXT, step_index,
};
use crate::browse::BrowseView;
use crate::browse::document::DocUri;
use crate::browse::quick_open::{file_and_place, place_reveal};
use crate::config::{ShellCommand, ShellCommands};
use crate::platform;
use crate::projects::model::{ProjectId, ViewKind};
use crate::projects::session::{Session, SessionEvent};

pub use super::ghostty::Terminal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TerminalSessionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SessionState {
    Running,
    /// Claude or Codex works, as its title shows.
    Working,
    /// Claude or Codex stopped working: it is finished or needs the user.
    Waiting,
    Exited,
}

impl SessionState {
    /// The state after a new terminal title. `works`: whether the agent works, when the title is
    /// Claude's or Codex's. A session waits only after the agent worked, so it does not wait when
    /// the user turned off the sign for work in the agent's titles.
    fn titled(self, works: Option<bool>) -> Self {
        match (self, works) {
            (Self::Exited, _) => Self::Exited,
            (_, None) | (Self::Running, Some(false)) => Self::Running,
            (_, Some(true)) => Self::Working,
            (_, Some(false)) => Self::Waiting,
        }
    }
}

pub struct TerminalSession {
    pub id: TerminalSessionId,
    pub project_id: ProjectId,
    pub title: String,
    /// The user named the session: the program's titles no longer change its name.
    renamed: bool,
    pub cwd: PathBuf,
    /// `None`: the built-in Terminal (the login shell).
    pub command: Option<ShellCommand>,
    /// The line above the terminal shows it: see [`command_line`].
    pub command_line: String,
    pub terminal: Entity<Terminal>,
    pub state: SessionState,
    /// The terminal's Command-clicks on paths, its focus and its title.
    _events: Subscription,
}

impl TerminalSession {
    pub fn is_running(&self) -> bool {
        self.state != SessionState::Exited
    }
}

/// A tab of a project's row in the Terminal view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Session(TerminalSessionId),
    /// The New Session tab, with the start buttons.
    New,
}

/// A project's tabs, while RAD runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ProjectTabs {
    /// `None` until a tab is selected: the row's first tab shows.
    selected: Option<Tab>,
    /// A New Session tab is open next to sessions. A project without sessions always has the
    /// lone one.
    new_open: bool,
}

/// `project`'s row: its sessions in the order of `sessions` (every session of the window, as id
/// and project), then the New Session tab when it is open or the project has no session.
fn row(
    sessions: &[(TerminalSessionId, ProjectId)],
    project: ProjectId,
    new_open: bool,
) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = sessions
        .iter()
        .filter(|(_, p)| *p == project)
        .map(|(id, _)| Tab::Session(*id))
        .collect();
    if new_open || tabs.is_empty() {
        tabs.push(Tab::New);
    }
    tabs
}

impl ProjectTabs {
    /// The tab that shows: the selected one when `row` has it, else the row's first.
    fn shown(&self, row: &[Tab]) -> Tab {
        self.selected
            .filter(|tab| row.contains(tab))
            .unwrap_or(row[0])
    }

    /// ⌘T and +: opens the New Session tab next to the project's sessions, or selects the lone
    /// one.
    fn open_new(&mut self, has_sessions: bool) {
        self.new_open |= has_sessions;
        self.selected = Some(Tab::New);
    }

    /// Session `id` started and shows. `from_page`: it started from the New Session page, or from
    /// the top row while the New Session tab showed; that tab closes. Any other start leaves an
    /// open New Session tab open.
    fn started(&mut self, id: TerminalSessionId, from_page: bool) {
        if from_page {
            self.new_open = false;
        }
        self.selected = Some(Tab::Session(id));
    }

    /// Tab `closing` of `row`, the row before the close, closes. When it showed, the tab at its
    /// place shows, or the one before when it was the last. `sessions_left`: the project still
    /// has sessions.
    fn closed(&mut self, row: &[Tab], closing: Tab, sessions_left: bool) {
        let shown = self.shown(row);
        if shown == closing {
            let rest: Vec<Tab> = row.iter().copied().filter(|t| *t != closing).collect();
            let ix = row.iter().position(|t| *t == closing).unwrap_or(0);
            self.selected = rest
                .get(ix)
                .or_else(|| ix.checked_sub(1).and_then(|i| rest.get(i)))
                .copied();
        } else {
            self.selected = Some(shown);
        }
        if closing == Tab::New || !sessions_left {
            self.new_open = false;
        }
    }

    /// The tab of session `old` now holds `new`, as when the first half of a split closes and the
    /// second fills the tab. A selected `old` stays selected as `new`.
    fn replaced(&mut self, old: TerminalSessionId, new: TerminalSessionId) {
        if self.selected == Some(Tab::Session(old)) {
            self.selected = Some(Tab::Session(new));
        }
    }
}

/// Where Split Right and Split Down put the new half.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitDirection {
    Right,
    Down,
}

/// A tab in two halves: `first` is the tab's session, `second` the session next to it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Split {
    first: TerminalSessionId,
    second: TerminalSessionId,
    direction: SplitDirection,
    /// The second half has the focus, or had it last.
    second_focused: bool,
    /// The part of the tab's width or height that the first half has: 0.5 until a drag of the line
    /// between the halves changes it, and again after a double-click on the line.
    share: f32,
}

impl Split {
    /// The half that has the focus, or had it last.
    fn focused(&self) -> TerminalSessionId {
        if self.second_focused {
            self.second
        } else {
            self.first
        }
    }

    fn has(&self, id: TerminalSessionId) -> bool {
        self.first == id || self.second == id
    }
}

/// The least size of a half. A narrower half has no room for Start Again on its line.
const HALF_MIN: Size<Pixels> = size(px(160.), px(100.));

/// The first half's [`Split::share`] when the line between the halves is `at` px into a tab that is
/// `length` px wide or high. Each half keeps `min` px.
fn share_at(at: Pixels, length: Pixels, min: Pixels) -> f32 {
    let min = (min / length).min(0.5);
    (at / length).clamp(min, 1. - min)
}

/// The payload of a drag of the line between two halves.
struct SplitLine;

/// The session that Split Right and Split Down split: the shown tab's, when that tab has one
/// session. `None` for the New Session tab and a split tab.
fn split_target(shown: Tab, splits: &[Split]) -> Option<TerminalSessionId> {
    match shown {
        Tab::Session(id) if !splits.iter().any(|s| s.has(id)) => Some(id),
        _ => None,
    }
}

/// The session that Rename renames: the half of the shown tab that has the focus. `None` for the
/// New Session tab.
fn rename_target(shown: Tab, splits: &[Split]) -> Option<TerminalSessionId> {
    match shown {
        Tab::Session(id) => Some(
            splits
                .iter()
                .find(|s| s.first == id)
                .map_or(id, Split::focused),
        ),
        Tab::New => None,
    }
}

/// Whether session `id` is a second half: it has no tab of its own.
fn is_second(splits: &[Split], id: TerminalSessionId) -> bool {
    splits.iter().any(|s| s.second == id)
}

/// The session whose tab holds session `id`: the first half for a second half, else `id`.
fn tab_session(splits: &[Split], id: TerminalSessionId) -> TerminalSessionId {
    splits
        .iter()
        .find(|s| s.second == id)
        .map_or(id, |s| s.first)
}

/// Session `id` got the focus: in its split, it is the focused half.
fn half_focused(splits: &mut [Split], id: TerminalSessionId) {
    if let Some(split) = splits.iter_mut().find(|s| s.has(id)) {
        split.second_focused = split.second == id;
    }
}

/// Session `id` closes: its split goes, and the other half, which now fills the tab, comes back.
fn split_closed(splits: &mut Vec<Split>, id: TerminalSessionId) -> Option<TerminalSessionId> {
    let ix = splits.iter().position(|s| s.has(id))?;
    let split = splits.remove(ix);
    Some(if split.first == id {
        split.second
    } else {
        split.first
    })
}

/// Start Again put session `new` in the place of `old`: its split keeps `new` in that half, and
/// that half gets the focus.
fn split_restarted(splits: &mut [Split], old: TerminalSessionId, new: TerminalSessionId) {
    if let Some(split) = splits.iter_mut().find(|s| s.has(old)) {
        if split.first == old {
            split.first = new;
        } else {
            split.second = new;
        }
        split.second_focused = split.second == new;
    }
}

/// The question before RAD stops the running sessions named `running`.
fn terminate_question(running: &[&str]) -> String {
    let names: Vec<String> = running.iter().map(|name| format!("“{name}”")).collect();
    format!("Terminate {}?", names.join(" and "))
}

/// The widest name on a session's tab, in points. A longer one ends with "…".
const TAB_NAME_WIDTH: f32 = 200.;

/// The Ghostty settings for a gap of 8 points around a terminal's text, in the terminal's
/// background color. Ghostty's own gap is 2.
const PADDING_CONFIG: &str = "window-padding-x = 8\nwindow-padding-y = 8\n";

/// The text under the question before RAD stops one running session, and before it stops two.
const TERMINATE_ONE: &str = "The running process and its children in this session will be \
                             stopped. Its output will be lost.";
const TERMINATE_TWO: &str = "The running processes and their children in these sessions will \
                             be stopped. Their output will be lost.";

/// The tab after (`forward`) or before `current` in `row`, going round at its ends (⇧⌘[ ⇧⌘]).
fn neighbor_tab(row: &[Tab], current: Tab, forward: bool) -> Option<Tab> {
    let current = row.iter().position(|t| *t == current);
    step_index(current, row.len(), forward).map(|ix| row[ix])
}

/// The order of `sessions` after the tab of session `dragged` moves to the place of the tab of
/// session `target`: before it when `dragged` came after it, else after it. A split tab moves
/// with its second half. `None` when the two are the same, or either is missing or a second
/// half.
fn moved_sessions(
    sessions: &[TerminalSessionId],
    splits: &[Split],
    dragged: TerminalSessionId,
    target: TerminalSessionId,
) -> Option<Vec<TerminalSessionId>> {
    let from = sessions.iter().position(|&id| id == dragged)?;
    let to = sessions.iter().position(|&id| id == target)?;
    if from == to || is_second(splits, dragged) || is_second(splits, target) {
        return None;
    }
    let second = |first| splits.iter().find(|s| s.first == first).map(|s| s.second);
    let block: Vec<_> = std::iter::once(dragged).chain(second(dragged)).collect();
    let mut order: Vec<_> = sessions
        .iter()
        .copied()
        .filter(|id| !block.contains(id))
        .collect();
    let at = if from > to {
        order.iter().position(|&id| id == target)?
    } else {
        let last = second(target).unwrap_or(target);
        order.iter().position(|&id| id == last)? + 1
    };
    order.splice(at..at, block);
    Some(order)
}

/// The session whose tab the shown tab takes the place of when it moves one place to the right
/// or the left (⌥⇧⌘[ ⌥⇧⌘]). `None` at an end, before the New Session tab, and for that tab.
fn move_target(row: &[Tab], shown: Tab, right: bool) -> Option<TerminalSessionId> {
    let Tab::Session(_) = shown else { return None };
    let ix = row.iter().position(|t| *t == shown)?;
    let next = if right { ix + 1 } else { ix.checked_sub(1)? };
    match row.get(next)? {
        Tab::Session(id) => Some(*id),
        Tab::New => None,
    }
}

/// The session whose tab the tab of session `dragged` takes the place of for a drop on the tab of
/// session `target`, or at the end of `row` (`None`). That is `dragged` itself for a drop that does
/// not move the tab, which then shows as after a click. `None` when either tab is not in `row`.
fn drop_target(
    row: &[Tab],
    dragged: TerminalSessionId,
    target: Option<TerminalSessionId>,
) -> Option<TerminalSessionId> {
    let target = target.or_else(|| {
        row.iter().rev().find_map(|t| match t {
            Tab::Session(id) => Some(*id),
            Tab::New => None,
        })
    })?;
    let has = |id| row.contains(&Tab::Session(id));
    (has(dragged) && has(target)).then_some(target)
}

/// The value and the preview of a dragged session tab. `id` is the tab's session, the first
/// half of a split tab, and `ix` the tab's place in the row when the drag started, for the mark
/// on the tab under the mouse.
#[derive(Clone)]
struct DraggedSession {
    project: ProjectId,
    id: TerminalSessionId,
    ix: usize,
    title: SharedString,
}

impl Render for DraggedSession {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::drag_preview(self.title.clone(), cx)
    }
}

pub struct TerminalPanel {
    session: Entity<Session>,
    /// Where a Command-clicked file of the project opens.
    browse: Entity<BrowseView>,
    sessions: Vec<TerminalSession>,
    /// Each open project's tabs, while RAD runs.
    tabs: HashMap<ProjectId, ProjectTabs>,
    /// The tabs in two halves. A second half comes right after its first in `sessions`.
    splits: Vec<Split>,
    tab_scroll: ScrollHandle,
    /// The shown tab that the row scrolled to last.
    scrolled_to: Option<((ProjectId, Tab), Pixels)>,
    next_id: u64,
    focus: FocusHandle,
    /// The Claude and Codex folders that are open, while RAD runs, with how many sessions each
    /// lists.
    open_folders: HashMap<Agent, usize>,
    /// Past sessions by agent and project folder; `None` while the first read runs.
    past: HashMap<(Agent, PathBuf), Option<Vec<PastSession>>>,
    /// The user's home folder, where `.claude` and `.codex` are.
    home: PathBuf,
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
            if let Err(e) = s.terminal.update(cx, |t, cx| t.update_theme(theme, cx)) {
                log::warn!("terminal {:?}: the theme colors did not apply: {e}", s.id);
            }
        }
    }

    pub fn new(
        session: Entity<Session>,
        browse: Entity<BrowseView>,
        cx: &mut Context<Self>,
    ) -> Self {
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
                // The newly selected project shows its own view and row.
                this.sync_visibility(cx);
                this.load_past(cx);
                cx.notify();
            }
        });
        Self {
            session,
            browse,
            sessions: Vec::new(),
            tabs: HashMap::new(),
            splits: Vec::new(),
            tab_scroll: ScrollHandle::new(),
            scrolled_to: None,
            next_id: 1,
            focus: cx.focus_handle(),
            open_folders: HashMap::new(),
            past: HashMap::new(),
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default(),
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
            if s.is_running() && !s.terminal.read(cx).is_alive() {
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

    fn selected_project(&self, cx: &App) -> Option<ProjectId> {
        self.session.read(cx).selected_project(cx)
    }

    fn has_sessions(&self, project: ProjectId) -> bool {
        self.sessions.iter().any(|s| s.project_id == project)
    }

    /// `project`'s row of tabs. A second half has no tab of its own.
    fn project_row(&self, project: ProjectId) -> Vec<Tab> {
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| !is_second(&self.splits, s.id))
            .map(|s| (s.id, s.project_id))
            .collect();
        let new_open = self.tabs.get(&project).is_some_and(|t| t.new_open);
        row(&sessions, project, new_open)
    }

    /// The tab that `project` shows.
    fn shown_tab(&self, project: ProjectId) -> Tab {
        let tabs = self.tabs.get(&project).copied().unwrap_or_default();
        tabs.shown(&self.project_row(project))
    }

    /// The session that the selected project shows; `None` for its New Session page.
    fn shown_session(&self, cx: &App) -> Option<&TerminalSession> {
        match self.shown_tab(self.selected_project(cx)?) {
            Tab::Session(id) => self.sessions.iter().find(|s| s.id == id),
            Tab::New => None,
        }
    }

    /// After the shown tab changed: shows its terminal and gives it the focus. The New Session
    /// page reads the past sessions of its open folders.
    fn tab_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_visibility(cx);
        self.focus_active(window, cx);
        if self.shown_session(cx).is_none() {
            self.load_past(cx);
        }
        cx.notify();
    }

    /// Whether the window shows the Terminal view.
    fn view_shows(&self, cx: &App) -> bool {
        self.session.read(cx).ui(cx).active_view == ViewKind::Terminal
    }

    /// Called when the window goes to another view. Processes keep running either way.
    pub fn view_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_visibility(cx);
        if self.view_shows(cx) {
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
        let agents = crate::config::agents(cx);
        for agent in Agent::ALL {
            let Some(&listed) = self.open_folders.get(&agent) else {
                continue;
            };
            if !agents.get(agent).enabled {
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

    /// Only the shown tab's terminals are visible, while the Terminal view shows: its session's,
    /// and its second half's when the tab is split.
    fn sync_visibility(&mut self, cx: &mut Context<Self>) {
        let shown = self
            .shown_session(cx)
            .filter(|_| self.view_shows(cx))
            .map(|s| s.id);
        let second = shown.and_then(|id| self.split_of(id)).map(|s| s.second);
        for s in &self.sessions {
            let visible = Some(s.id) == shown || Some(s.id) == second;
            s.terminal.update(cx, |t, _| t.set_visible(visible));
        }
    }

    /// The split whose tab is session `first`.
    fn split_of(&self, first: TerminalSessionId) -> Option<&Split> {
        self.splits.iter().find(|s| s.first == first)
    }

    /// The half of session `first`'s tab that has the focus, or had it last; `first` when the
    /// tab is not split.
    fn focused_half(&self, first: TerminalSessionId) -> TerminalSessionId {
        self.split_of(first).map_or(first, Split::focused)
    }

    /// Focuses the shown tab's terminal (in a split tab, the half that had the focus last), or the
    /// view itself for the New Session page, so its keys work there too.
    pub fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let half = self.shown_session(cx).map(|s| self.focused_half(s.id));
        let terminal = half
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.terminal.clone());
        match terminal {
            Some(terminal) => terminal.update(cx, |t, cx| t.focus(window, cx)),
            None => self.focus.focus(window, cx),
        }
    }

    fn select_tab(
        &mut self,
        project: ProjectId,
        tab: Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.entry(project).or_default().selected = Some(tab);
        self.tab_changed(window, cx);
    }

    /// ⇧⌘[ ⇧⌘]: selects the tab before or after the shown one in the selected project's row.
    fn step_session(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx) else {
            return;
        };
        let row = self.project_row(project);
        if let Some(tab) = neighbor_tab(&row, self.shown_tab(project), forward) {
            self.select_tab(project, tab, window, cx);
        }
    }

    /// Moves the tab of session `dragged` to the place of the tab of session `target` (see
    /// [`moved_sessions`]). The row scrolls to the shown tab again when it is out of view.
    /// Returns whether the tab moved.
    fn move_session(
        &mut self,
        dragged: TerminalSessionId,
        target: TerminalSessionId,
        cx: &mut Context<Self>,
    ) -> bool {
        let ids: Vec<_> = self.sessions.iter().map(|s| s.id).collect();
        let Some(order) = moved_sessions(&ids, &self.splits, dragged, target) else {
            return false;
        };
        self.sessions
            .sort_by_key(|s| order.iter().position(|&id| id == s.id));
        self.scrolled_to = None;
        cx.notify();
        true
    }

    /// ⌥⇧⌘[ ⌥⇧⌘]: moves the shown session tab one place to the left or the right. Nothing at an
    /// end, and nothing for the New Session tab.
    fn move_shown_session(&mut self, right: bool, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx) else {
            return;
        };
        let shown = self.shown_tab(project);
        if let Tab::Session(id) = shown
            && let Some(target) = move_target(&self.project_row(project), shown, right)
        {
            self.move_session(id, target, cx);
        }
    }

    /// A drop of `dragged` on the tab of session `target` of `project`, or at the end of the row
    /// (`None`): the dragged tab moves to that place and shows, also when it does not move.
    fn drop_session(
        &mut self,
        project: ProjectId,
        dragged: &DraggedSession,
        target: Option<TerminalSessionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if dragged.project != project {
            return;
        }
        let Some(target) = drop_target(&self.project_row(project), dragged.id, target) else {
            return;
        };
        self.move_session(dragged.id, target, cx);
        self.select_tab(project, Tab::Session(dragged.id), window, cx);
    }

    /// ⌘T, + and Terminal → New Session: opens the selected project's New Session tab.
    pub fn open_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx) else {
            return;
        };
        let has_sessions = self.has_sessions(project);
        self.tabs.entry(project).or_default().open_new(has_sessions);
        self.tab_changed(window, cx);
    }

    /// ⌘D ⇧⌘D, Terminal → Split Right and Split Down: a shell starts in the project folder, in a
    /// second half of the shown session's tab, and gets the focus. Nothing for the New Session tab
    /// and a tab that is split.
    fn split(&mut self, direction: SplitDirection, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx) else {
            return;
        };
        let Some(first) = split_target(self.shown_tab(project), &self.splits) else {
            return;
        };
        match self.spawn_session(project, None, window, cx) {
            Ok(session) => {
                let second = session.id;
                // Right after the first half: when that closes, the second takes its place.
                let ix = self
                    .sessions
                    .iter()
                    .position(|s| s.id == first)
                    .map_or(self.sessions.len(), |ix| ix + 1);
                self.sessions.insert(ix, session);
                self.splits.push(Split {
                    first,
                    second,
                    direction,
                    second_focused: true,
                    share: 0.5,
                });
                self.tab_changed(window, cx);
            }
            Err(e) => window.push_notification(Notification::error(e), cx),
        }
    }

    /// Moves the line between the halves of the split tab whose first half is `first`.
    fn set_share(&mut self, first: TerminalSessionId, share: f32, cx: &mut Context<Self>) {
        if let Some(split) = self.splits.iter_mut().find(|s| s.first == first) {
            split.share = share;
            cx.notify();
        }
    }

    /// ⌘[ ⌘], Terminal → Switch Half: the other half of the shown tab gets the focus.
    fn switch_half(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(first) = self.shown_session(cx).map(|s| s.id) else {
            return;
        };
        let Some(split) = self.splits.iter_mut().find(|s| s.first == first) else {
            return;
        };
        split.second_focused = !split.second_focused;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Starts a session for `project` at once (New Shell, a justfile ▶). `command == None` starts
    /// the built-in Terminal.
    pub fn start(
        &mut self,
        project: ProjectId,
        command: Option<ShellCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_in(project, command, false, window, cx);
    }

    /// Starts a session and shows its tab. `from_page`: from the New Session page, or from the top
    /// row while the New Session tab shows; that tab closes then.
    fn start_in(
        &mut self,
        project: ProjectId,
        command: Option<ShellCommand>,
        from_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.spawn_session(project, command, window, cx) {
            Ok(session) => {
                let id = session.id;
                self.sessions.push(session);
                self.tabs.entry(project).or_default().started(id, from_page);
                self.tab_changed(window, cx);
            }
            Err(e) => window.push_notification(Notification::error(e), cx),
        }
    }

    fn spawn_session(
        &mut self,
        project_id: ProjectId,
        command: Option<ShellCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<TerminalSession, String> {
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
        let line = command_line(command.as_ref(), &shell);
        let (spec, title) = match &command {
            None => (LaunchSpec::LoginShell { shell }, line.clone()),
            Some(c) => (
                LaunchSpec::ShellCommand {
                    shell,
                    command: c.command.clone(),
                },
                c.name.clone(),
            ),
        };
        let mut options = TerminalOptions::new(terminal_command(&spec), cwd.clone());
        options.focus_on_spawn = self.view_shows(cx);
        options.quiet_login = true;
        options.extra_config = PADDING_CONFIG.into();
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
        let events = cx.subscribe_in(&terminal, window, move |this, _, event, window, cx| {
            match event {
                TerminalEvent::OpenFile(path) => this.open_clicked_path(id, path, window, cx),
                // The tab shows the half that has the focus.
                TerminalEvent::Focused => {
                    half_focused(&mut this.splits, id);
                    cx.notify();
                }
                TerminalEvent::Title(title) => this.title_changed(id, title, cx),
            }
        });
        self.next_id += 1;
        Ok(TerminalSession {
            id,
            project_id,
            title,
            renamed: false,
            cwd,
            command,
            command_line: line,
            terminal,
            state: SessionState::Running,
            _events: events,
        })
    }

    /// A Command-click on a path in session `id`. A file of the session's project opens in Browse,
    /// at the line after the path; another file, or a folder, opens in its macOS app.
    fn open_clicked_path(
        &mut self,
        id: TerminalSessionId,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.sessions.iter().find(|s| s.id == id) else {
            return;
        };
        let (project, folder) = (s.project_id, s.cwd.clone());
        match clicked_path(text, &folder) {
            Some((path, place)) if path.is_file() && path.starts_with(&folder) => {
                let reveal = place.map(place_reveal);
                self.browse.update(cx, |b, cx| {
                    b.open_location(project, DocUri::File(path), reveal, window, cx)
                });
                self.session
                    .update(cx, |s, cx| s.set_active_view(ViewKind::Browse, cx));
            }
            Some((path, _)) => cx.open_with_system(&path),
            None => {
                window.push_notification(Notification::error(not_found_note(text, &folder)), cx)
            }
        }
    }

    /// Starts an exited session again with the same command, in its tab's place. When the start
    /// fails, the ended session stays.
    pub fn restart(&mut self, id: TerminalSessionId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let project = self.sessions[ix].project_id;
        let command = self.sessions[ix].command.clone();
        match self.spawn_session(project, command, window, cx) {
            Ok(mut session) => {
                let new_id = session.id;
                // A renamed session keeps its name.
                let ended = &mut self.sessions[ix];
                if ended.renamed {
                    session.title = std::mem::take(&mut ended.title);
                    session.renamed = true;
                }
                // The ended session drops here.
                self.sessions[ix] = session;
                split_restarted(&mut self.splits, id, new_id);
                let tab = tab_session(&self.splits, new_id);
                self.tabs.entry(project).or_default().started(tab, false);
                self.tab_changed(window, cx);
            }
            Err(e) => window.push_notification(Notification::error(e), cx),
        }
    }

    /// Stops an owned session. Dropping the terminal closes its PTY; the component signals the
    /// process group it created (SIGHUP), never processes found by name. A half of a split tab
    /// leaves the other half in the tab.
    fn remove_session(&mut self, id: TerminalSessionId, cx: &mut Context<Self>) {
        let Some(ix) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let project = self.sessions[ix].project_id;
        if let Some(left) = split_closed(&mut self.splits, id) {
            // A second half is right after its first: the tab keeps its place in the row.
            drop(self.sessions.remove(ix));
            self.tabs.entry(project).or_default().replaced(id, left);
            cx.notify();
            return;
        }
        let before = self.project_row(project);
        drop(self.sessions.remove(ix));
        let left = self.has_sessions(project);
        self.tabs
            .entry(project)
            .or_default()
            .closed(&before, Tab::Session(id), left);
        cx.notify();
    }

    /// The program in session `id` set the terminal title `title`.
    fn title_changed(&mut self, id: TerminalSessionId, title: &str, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) else {
            return;
        };
        let command = s.command.as_ref();
        let (works, name) = claude_title(command, title)
            .or_else(|| codex_title(command, &s.cwd, title))
            .unzip();
        let state = s.state.titled(works);
        let name = name.filter(|name| !s.renamed && *name != s.title);
        // The sign for work in the title changes each second in Claude and ten times a second in
        // Codex: only a new state or name draws again.
        if state == s.state && name.is_none() {
            return;
        }
        s.state = state;
        if let Some(name) = name {
            s.title = name;
        }
        cx.notify();
    }

    /// Gives session `id` a new name. It lasts while RAD runs, also after Start Again.
    pub fn rename(&mut self, id: TerminalSessionId, name: String, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.title = name;
            s.renamed = true;
            cx.notify();
        }
    }

    /// Rename: shows session `id` and asks for its new name in the name dialog. The dialog gives
    /// the focus back to what had it, so the terminal gets the focus first, also after a press on
    /// the Projects bar.
    pub fn start_rename(
        &mut self,
        id: TerminalSessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.sessions.iter().find(|s| s.id == id) else {
            return;
        };
        let (project, title) = (s.project_id, s.title.clone());
        let tab = Tab::Session(tab_session(&self.splits, id));
        if self.shown_tab(project) != tab {
            self.select_tab(project, tab, window, cx);
        }
        self.focus_active(window, cx);
        crate::app::name_dialog(
            "Rename Session",
            "Rename",
            title,
            move |name, this: &mut Self, cx| this.rename(id, name, cx),
            window,
            cx,
        );
    }

    /// ⌘W: closes the shown tab, or the focused half of a split tab, asking first when its session
    /// still runs.
    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.selected_project(cx) else {
            return;
        };
        match self.shown_tab(project) {
            Tab::Session(id) => self.request_close(self.focused_half(id), window, cx),
            Tab::New => self.close_new(project, window, cx),
        }
    }

    /// Closes `project`'s New Session tab. The lone one of a project without sessions stays.
    fn close_new(&mut self, project: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_sessions(project) {
            return;
        }
        let before = self.project_row(project);
        self.tabs
            .entry(project)
            .or_default()
            .closed(&before, Tab::New, true);
        self.tab_changed(window, cx);
    }

    /// Closes a session, asking first when its process is still running.
    pub fn request_close(
        &mut self,
        id: TerminalSessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_sessions(vec![id], window, cx);
    }

    /// × on a session's tab: closes the tab, with both halves when it is split.
    fn request_close_tab(
        &mut self,
        id: TerminalSessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut ids = vec![id];
        ids.extend(self.split_of(id).map(|s| s.second));
        self.close_sessions(ids, window, cx);
    }

    /// Closes sessions `ids`, asking first, once, when one of them still runs.
    fn close_sessions(
        &mut self,
        ids: Vec<TerminalSessionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let running: Vec<&str> = self
            .sessions
            .iter()
            .filter(|s| ids.contains(&s.id) && s.is_running())
            .map(|s| s.title.as_str())
            .collect();
        if running.is_empty() {
            for &id in &ids {
                self.remove_session(id, cx);
            }
            self.tab_changed(window, cx);
            return;
        }
        let text = if running.len() == 1 {
            TERMINATE_ONE
        } else {
            TERMINATE_TWO
        };
        crate::app::confirm(
            terminate_question(&running),
            text,
            "Terminate",
            move |this, window, cx| {
                for &id in &ids {
                    this.remove_session(id, cx);
                }
                this.tab_changed(window, cx);
            },
            window,
            cx,
        );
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
        self.tabs.remove(&project);
    }

    pub fn terminate_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.sessions.iter().map(|s| s.id).collect();
        for id in ids {
            self.remove_session(id, cx);
        }
    }

    /// A start row: a button that starts `command` (`None`: the login shell). Claude and Codex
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
                // Filling the button, so the icons of the buttons stand in one column.
                .child(
                    h_flex()
                        .flex_1()
                        .gap_1()
                        .child(command_icon(command.as_ref(), dark))
                        .child(SharedString::from(name)),
                )
                .when_some(command.as_ref(), |b, c| b.tooltip(c.command.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_in(project, command.clone(), true, window, cx)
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
        let program = crate::config::agents(cx).get(agent).command.clone();
        let list = match self.past.get(&(agent, folder.to_path_buf())) {
            None | Some(None) => return vec![note("Reading…")],
            Some(Some(list)) if list.is_empty() => return vec![note("No sessions in this folder")],
            Some(Some(list)) => list,
        };
        let now = SystemTime::now();
        let rows_colors = crate::config::row_colors(cx.theme());
        let (id, more_id) = match agent {
            Agent::Claude => ("past-claude", "more-claude"),
            Agent::Codex => ("past-codex", "more-codex"),
            Agent::OpenCode => ("past-opencode", "more-opencode"),
            Agent::Antigravity => ("past-antigravity", "more-antigravity"),
        };
        let mut rows: Vec<AnyElement> = list
            .iter()
            .take(listed)
            .enumerate()
            .map(|(i, past)| {
                let command = agent.resume(&program, past);
                let title = SharedString::from(past.title.clone());
                ui::list_row((id, i), false, rows_colors, cx)
                    .pl(px(28.))
                    .pr_1()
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
                        this.start_in(project, Some(command.clone()), true, window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        if list.len() > listed {
            rows.push(
                ui::list_row(more_id, false, rows_colors, cx)
                    .pl(px(28.))
                    .pr_1()
                    .child(Label::new("…more").text_xs().text_color(muted))
                    .on_click(cx.listener(move |this, _, _, cx| this.list_more(agent, cx)))
                    .into_any_element(),
            );
        }
        rows
    }

    /// The selected project's row: a tab for each session, the New Session tab, then +.
    fn render_tabs(
        &self,
        project: ProjectId,
        row: &[Tab],
        shown: Tab,
        dark: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let has_sessions = self.has_sessions(project);
        let session_tabs = row.iter().filter(|t| matches!(t, Tab::Session(_))).count();
        let mut tabs = h_flex()
            .id("terminal-tabs")
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        for (ix, &tab) in row.iter().enumerate() {
            let active = tab == shown;
            let element = match tab {
                Tab::Session(id) => {
                    // A split tab shows, and renames, the half that has the focus.
                    let half = self.focused_half(id);
                    let Some(s) = self.sessions.iter().find(|s| s.id == half) else {
                        continue;
                    };
                    let dragged = DraggedSession {
                        project,
                        id,
                        ix,
                        title: format!("{} #{}", s.title, half.0).into(),
                    };
                    ui::tab(("terminal-tab", id.0), active, cx)
                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                            this.select_tab(project, tab, window, cx);
                            if ev.click_count() == 2 {
                                window.dispatch_action(Box::new(RenameSession { id: half }), cx);
                            }
                        }))
                        // A drop puts the dragged tab in this tab's place.
                        .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                        .drag_over::<DraggedSession>(move |s, d, _, cx| {
                            ui::drop_mark(s, ix.cmp(&d.ix), cx)
                        })
                        .on_drop(cx.listener(move |this, d: &DraggedSession, window, cx| {
                            cx.stop_propagation();
                            this.drop_session(project, d, Some(id), window, cx)
                        }))
                        .context_menu(move |menu, _, _| {
                            menu.menu("Rename", Box::new(RenameSession { id: half }))
                        })
                        .child(command_icon(s.command.as_ref(), dark))
                        // Claude's session names can be long. The number is never cut.
                        .child(
                            ui::tab_label(s.title.clone(), active, cx)
                                .max_w(px(TAB_NAME_WIDTH))
                                .truncate(),
                        )
                        .child(ui::tab_label(format!("#{}", half.0), active, cx))
                        .child(
                            div()
                                .flex_none()
                                .size(px(7.))
                                .rounded_full()
                                .bg(state_color(s.state, cx)),
                        )
                        .child(ui::close_button(("close-terminal-tab", id.0)).on_click(
                            cx.listener(move |this, _, window, cx| {
                                // The tab under the button must not take the click too.
                                cx.stop_propagation();
                                this.request_close_tab(id, window, cx)
                            }),
                        ))
                        .into_any_element()
                }
                // The New Session tab stays last: it does not move, and a drop on it moves the
                // dragged tab to the end of the session tabs.
                Tab::New => ui::tab("terminal-new-tab", active, cx)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_tab(project, Tab::New, window, cx)
                    }))
                    .drag_over::<DraggedSession>(move |s, d, _, cx| {
                        let side = if d.ix + 1 < ix {
                            std::cmp::Ordering::Less
                        } else {
                            std::cmp::Ordering::Equal
                        };
                        ui::drop_mark(s, side, cx)
                    })
                    .on_drop(cx.listener(move |this, d: &DraggedSession, window, cx| {
                        cx.stop_propagation();
                        this.drop_session(project, d, None, window, cx)
                    }))
                    .child(Icon::new(IconName::Plus).xsmall())
                    .child(ui::tab_label("New Session", active, cx))
                    // The lone New Session tab of a project without sessions does not close.
                    .when(has_sessions, |d| {
                        d.child(ui::close_button("close-new-tab").on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_new(project, window, cx)
                            },
                        )))
                    })
                    .into_any_element(),
            };
            tabs = tabs.child(element);
        }
        // + stays in view when the tabs do not fit.
        ui::tab_bar(cx)
            .child(tabs)
            .child(
                ui::line_button("new-session")
                    .mx_1()
                    .icon(IconName::Plus)
                    .tooltip("New Session (⌘T)")
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_session(window, cx))),
            )
            // A drop on the empty part of the row moves the tab to the end.
            .child(
                div()
                    .id("terminal-tabs-end")
                    .flex_grow_1()
                    .min_w(px(24.))
                    .h_full()
                    .drag_over::<DraggedSession>(move |s, d, _, cx| {
                        if d.ix + 1 < session_tabs {
                            s.bg(cx.theme().drop_target)
                        } else {
                            s
                        }
                    })
                    .on_drop(cx.listener(move |this, d: &DraggedSession, window, cx| {
                        cx.stop_propagation();
                        this.drop_session(project, d, None, window, cx)
                    })),
            )
    }

    /// The row at the top, as in Browse and Review. At the left end, Terminal and a button for each
    /// agent that is on start a session in a new tab, as the New Session page does; the page's tab
    /// closes when it shows. Each has the ▶ of Start Again, not its command's icon, and the
    /// tooltip "Start new <name> session". At the right end, Rename, Split Right and Split Down,
    /// each grey where its action does nothing.
    fn render_top_row(
        &self,
        project: ProjectId,
        shown: Tab,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rename = rename_target(shown, &self.splits);
        let cannot_split = split_target(shown, &self.splits).is_none();
        let agents = crate::config::agents(cx).enabled_commands();
        let commands = std::iter::once(None).chain(agents.into_iter().map(|(_, c)| Some(c)));
        let starts = commands.enumerate().map(|(ix, command)| {
            let name = command
                .as_ref()
                .map_or("Terminal", |c| c.name.as_str())
                .to_string();
            ui::line_button(("terminal-start", ix))
                .accessibility_label(name.clone())
                .icon(Icon::new(IconName::Play))
                .tooltip(format!("Start new {name} session"))
                .label(name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_in(project, command.clone(), shown == Tab::New, window, cx)
                }))
        });
        ui::top_row(cx)
            .children(starts)
            .child(div().flex_1())
            .child(
                ui::line_button("terminal-rename")
                    .icon(Icon::new(IconName::Pencil))
                    .label("Rename")
                    .tooltip("Or double-click the session's tab")
                    .disabled(rename.is_none())
                    .on_click(move |_, window, cx| {
                        if let Some(id) = rename {
                            window.dispatch_action(Box::new(RenameSession { id }), cx)
                        }
                    }),
            )
            .child(
                ui::line_button("terminal-split-right")
                    .icon(Icon::new(IconName::Columns2))
                    .label("Split Right")
                    .tooltip("Split Right (⌘D)")
                    .disabled(cannot_split)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.split(SplitDirection::Right, window, cx)
                    })),
            )
            .child(
                ui::line_button("terminal-split-down")
                    .icon(Icon::new(IconName::Rows2))
                    .label("Split Down")
                    .tooltip("Split Down (⇧⌘D)")
                    .disabled(cannot_split)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.split(SplitDirection::Down, window, cx)
                    })),
            )
    }

    /// The New Session page: the start buttons, with the Claude and Codex folders.
    fn render_new_session_page(
        &self,
        project: ProjectId,
        dark: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut col = v_flex()
            .w(px(420.))
            .max_w_full()
            .gap_1()
            .pt_8()
            .pb_4()
            .px_2();
        let folder = self
            .session
            .read(cx)
            .store(cx)
            .project(project)
            .map(|p| p.root.clone());
        if let Some(folder) = folder {
            // Terminal and the agents are built in; then the commands of config.json.
            let agents = crate::config::agents(cx);
            let extra = cx
                .try_global::<ShellCommands>()
                .map(|c| history::extra_commands(&c.0, &agents.built_in_commands()))
                .unwrap_or_default();
            let mut ix = 0;
            col = col.child(self.start_row(project, None, None, ix, dark, cx));
            for (agent, command) in agents.enabled_commands() {
                ix += 1;
                let folder_of = Some(agent).filter(|a| a.lists_sessions());
                col = col.child(self.start_row(project, Some(command), folder_of, ix, dark, cx));
                if let Some(&listed) = self.open_folders.get(&agent) {
                    col = col.children(self.past_rows(project, agent, listed, &folder, cx));
                }
            }
            for command in extra {
                ix += 1;
                col = col.child(self.start_row(project, Some(command), None, ix, dark, cx));
            }
        }
        // Open folders can be taller than the view.
        v_flex()
            .id("new-session-page")
            .size_full()
            .overflow_y_scroll()
            .items_center()
            .child(col)
    }

    /// A session: the line with its icon, command, folder and Start Again, and the terminal.
    /// `focused`: the session is not the other half of a split tab, whose command is muted.
    fn render_session(
        &self,
        s: &TerminalSession,
        dark: bool,
        focused: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = s.id;
        let running = s.is_running();
        let muted = cx.theme().muted_foreground;
        let header = ui::header_line(cx)
            .child(command_icon(s.command.as_ref(), dark))
            // The folder gets shorter first: its width is what the command leaves.
            .child(
                Label::new(s.command_line.clone())
                    .text_xs()
                    .min_w_0()
                    .truncate()
                    .when(!focused, |l| l.text_color(muted)),
            )
            .child(
                Label::new(platform::tilde(&s.cwd))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .flex_1()
                    .truncate(),
            )
            // The tab's × and ⌘W end and close the session.
            .when(!running, |header| {
                header.child(
                    ui::line_button("restart")
                        .icon(Icon::new(IconName::Play))
                        .label("Start Again")
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.restart(id, window, cx)),
                        ),
                )
            });
        // Its own id: the two halves of a split tab have the same buttons.
        v_flex()
            .id(("session", s.id.0))
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(s.terminal.clone()))
    }

    /// A split tab: its two halves, side by side or one above the other. A drag of the line between
    /// them resizes them.
    fn render_split(
        &self,
        first: &TerminalSession,
        second: &TerminalSession,
        split: Split,
        dark: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let half = |s: &TerminalSession, share: f32| {
            let id = s.id;
            div()
                .flex_basis(relative(share))
                .min_w(HALF_MIN.width)
                .min_h(HALF_MIN.height)
                // A press on the half's line gives it the focus too, as the panel would
                // give it back to the other half. A press in the terminal takes the focus itself.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        if !window.default_prevented() {
                            window.prevent_default();
                            half_focused(&mut this.splits, id);
                            this.focus_active(window, cx);
                            cx.notify();
                        }
                    }),
                )
                .child(self.render_session(s, dark, split.focused() == id, cx))
        };
        let axis = match split.direction {
            SplitDirection::Right => Axis::Horizontal,
            SplitDirection::Down => Axis::Vertical,
        };
        let line = resize_handle("split-line", axis)
            .on_drag(SplitLine, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if ev.click_count() == 2 {
                    this.set_share(split.first, 0.5, cx);
                }
            }));
        // Not `h_flex`, which would center the halves instead of giving them the full height.
        div()
            .flex()
            .when(axis == Axis::Vertical, |d| d.flex_col())
            .size_full()
            .on_drag_move(
                cx.listener(move |this, drag: &DragMoveEvent<SplitLine>, _, cx| {
                    let at = (drag.event.position - drag.bounds.origin).along(axis);
                    let length = drag.bounds.size.along(axis);
                    let share = share_at(at, length, HALF_MIN.along(axis));
                    this.set_share(split.first, share, cx);
                }),
            )
            .child(half(first, split.share))
            // The line lies over the edges of both halves, so it comes last.
            .child(half(second, 1. - split.share).relative().child(line))
    }
}

/// What a session started with, on one line: the command that RAD runs in the login shell
/// `shell`, or for the built-in Terminal the shell's name.
fn command_line(command: Option<&ShellCommand>, shell: &Path) -> String {
    match command {
        None => shell
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "shell".into()),
        Some(c) => c
            .command
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// What the terminal title `title` says of a session of `command`: whether Claude works, and the
/// name of the session. Only Claude's titles say it: a status symbol, a space and the name of
/// Claude's session. A shell's titles, before and after Claude runs, have no symbol. Without a name
/// Claude writes its own name: the session then has the command's name.
fn claude_title(command: Option<&ShellCommand>, title: &str) -> Option<(bool, String)> {
    let command = command.filter(|c| c.icon.as_deref() == Some(Agent::Claude.program()))?;
    let (symbol, name) = title.split_once(' ')?;
    let mut symbol = symbol.chars();
    let is_symbol = |c: &char| !c.is_ascii() && !c.is_alphanumeric();
    // While Claude works, the symbol moves (◐ ◑). Claude's versions use different ones for that, so
    // each symbol except the one for rest is a sign for work.
    let works = symbol.next().filter(is_symbol)? != '✳';
    if symbol.next().is_some() {
        return None;
    }
    let name = match name.trim() {
        "" => return None,
        "Claude Code" => command.name.clone(),
        name => name.into(),
    };
    Some((works, name))
}

/// As [`claude_title`], for a session of Codex in `folder`. Its titles are `<name> | <project>`,
/// after a sign while Codex works or asks the user. The project is the folder's name, or the name
/// of the repository's folder above it: a shell's titles, before and after Codex runs, do not end
/// that way. Without a name Codex writes only the project.
fn codex_title(
    command: Option<&ShellCommand>,
    folder: &Path,
    title: &str,
) -> Option<(bool, String)> {
    let command = command.filter(|c| c.icon.as_deref() == Some(Agent::Codex.program()))?;
    // ● shows that Codex's microphone is on.
    let title = title.trim_start_matches("● ");
    // The dots (⠋ ⠙) move while Codex works.
    let working = title.strip_prefix(|c| matches!(c, '\u{2800}'..='\u{28ff}'));
    let title = working.map_or(title, str::trim_start);
    let title = ["[ ! ] Action Required | ", "[ . ] Action Required | "]
        .iter()
        .find_map(|sign| title.strip_prefix(sign))
        .unwrap_or(title);
    let (name, project) = title.rsplit_once(" | ").unwrap_or(("", title));
    // Codex cuts a long name and ends it with "...".
    let is_project = |folder: &str| match project.strip_suffix("...") {
        Some(start) => folder.starts_with(start),
        None => folder == project,
    };
    folder
        .ancestors()
        .filter_map(|f| f.file_name()?.to_str())
        .any(is_project)
        .then(|| match name {
            "" => command.name.clone(),
            name => name.into(),
        })
        .map(|name| (working.is_some(), name))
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

/// The color of a session's state, in the session's tab: while it runs, the green of the
/// Projects bar's open mark; while its agent waits for the user, orange; once it exited, red.
fn state_color(state: SessionState, cx: &App) -> Hsla {
    match state {
        SessionState::Running | SessionState::Working => {
            crate::config::colors(cx).projects_open_mark
        }
        SessionState::Waiting => cx.theme().warning,
        SessionState::Exited => cx.theme().danger,
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_visibility(cx);
        let dark = cx.theme().mode.is_dark();
        let body = match self.selected_project(cx) {
            Some(project) => {
                let row = self.project_row(project);
                let shown = self.shown_tab(project);
                if ui::scroll_to_shown(
                    &mut self.scrolled_to,
                    (project, shown),
                    window.viewport_size().width,
                ) && let Some(ix) = row.iter().position(|t| *t == shown)
                {
                    self.tab_scroll.scroll_to_item(ix);
                }
                let session = match shown {
                    Tab::Session(id) => self.sessions.iter().find(|s| s.id == id),
                    Tab::New => None,
                };
                let main = match session {
                    Some(s) => {
                        let split = self.split_of(s.id).copied();
                        let second =
                            split.and_then(|sp| self.sessions.iter().find(|x| x.id == sp.second));
                        match (split, second) {
                            (Some(split), Some(second)) => self
                                .render_split(s, second, split, dark, cx)
                                .into_any_element(),
                            _ => self.render_session(s, dark, true, cx).into_any_element(),
                        }
                    }
                    None => self
                        .render_new_session_page(project, dark, cx)
                        .into_any_element(),
                };
                v_flex()
                    .size_full()
                    .child(self.render_top_row(project, shown, cx))
                    .child(self.render_tabs(project, &row, shown, dark, cx))
                    .child(div().flex_1().min_h_0().child(main))
            }
            None => v_flex().size_full().child(
                v_flex().flex_1().items_center().justify_center().child(
                    Label::new("No open project. Open one in the Projects bar.")
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                ),
            ),
        };
        v_flex()
            .size_full()
            .key_context(TERMINAL_VIEW_CONTEXT)
            .track_focus(&self.focus)
            // A press that nothing under the mouse takes, as on the empty part of the tab row,
            // leaves the keyboard focus in the shown terminal; `track_focus` would take it.
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                if !window.default_prevented() {
                    window.prevent_default();
                    this.focus_active(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousSession, window, cx| {
                this.step_session(false, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &NextSession, window, cx| {
                    this.step_session(true, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &MoveSessionLeft, _, cx| this.move_shown_session(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveSessionRight, _, cx| this.move_shown_session(true, cx)),
            )
            .on_action(cx.listener(|this, _: &SplitRight, window, cx| {
                this.split(SplitDirection::Right, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitDown, window, cx| {
                this.split(SplitDirection::Down, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SwitchHalf, window, cx| this.switch_half(window, cx)))
            .child(body)
    }
}

/// A path that a Command-click in a terminal gave, maybe relative to the session's `folder` and with
/// `:line`, `:line:column` or `:line-line` after it, as the file or folder and the place in it,
/// counted from 0. A path in `folder` comes back under `folder` also when the terminal wrote it
/// through a link, as `/tmp/…` for `/private/tmp/…`. Ghostty's link also takes what can follow a
/// path: the marks that end a sentence ("See src/a.rs:12."), the text after the line in `grep -n`
/// output ("src/a.rs:12:fn"), and `git diff` puts `a/` or `b/` before it. When the path is not
/// there as written, it is looked for again without these. `None` when nothing is there.
fn clicked_path(text: &str, folder: &Path) -> Option<(PathBuf, Option<(usize, usize)>)> {
    let cleaned = without_text_after_place(text)
        .unwrap_or_else(|| text.trim_end_matches(['.', ':', ';', '!', '?', '*']));
    let git = cleaned
        .strip_prefix("a/")
        .or_else(|| cleaned.strip_prefix("b/"));
    [Some(text), Some(cleaned), git]
        .into_iter()
        .flatten()
        .find_map(|text| {
            let (file, place) = file_and_place(text, folder);
            let mut path = PathBuf::new();
            for part in folder.join(file).components() {
                if part == Component::ParentDir {
                    path.pop();
                } else {
                    path.push(part);
                }
            }
            path.exists().then(|| (under_folder(path, folder), place))
        })
}

/// `text` up to the end of its place: the line after the first `:`, then a column or a last line
/// after `:` or `-`. `None` when no line follows the `:`.
fn without_text_after_place(text: &str) -> Option<&str> {
    let start = text.find(':')? + 1;
    let digits = |from: usize| text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut end = start + digits(start);
    if end == start {
        return None;
    }
    if matches!(text.as_bytes().get(end), Some(b':' | b'-')) && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    Some(&text[..end])
}

/// The note for a clicked path `text` that `clicked_path` did not find in `folder`.
fn not_found_note(text: &str, folder: &Path) -> String {
    format!("{text} was not found in {}.", platform::tilde(folder))
}

/// `path` under `folder` when it is in `folder` but written through a link; else `path`.
fn under_folder(path: PathBuf, folder: &Path) -> PathBuf {
    if path.starts_with(folder) {
        return path;
    }
    let rest = path.canonicalize().ok().and_then(|real| {
        let real_folder = folder.canonicalize().ok()?;
        real.strip_prefix(real_folder).ok().map(Path::to_path_buf)
    });
    rest.map_or(path, |rest| folder.join(rest))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui_kit::px;

    use super::{
        ProjectTabs, SessionState, Split, SplitDirection, Tab, TerminalSessionId, claude_title,
        clicked_path, codex_title, command_line, drop_target, half_focused, is_second, move_target,
        moved_sessions, neighbor_tab, not_found_note, rename_target, row, share_at, split_closed,
        split_restarted, split_target, tab_session, terminate_question,
    };
    use crate::config::ShellCommand;
    use crate::projects::model::ProjectId;

    #[test]
    fn a_project_row_has_its_sessions_then_the_new_session_tab() {
        let (a, b, c) = (ProjectId::new(), ProjectId::new(), ProjectId::new());
        let s = |n| Tab::Session(TerminalSessionId(n));
        let sessions = [
            (TerminalSessionId(1), a),
            (TerminalSessionId(2), b),
            (TerminalSessionId(3), a),
        ];
        assert_eq!(row(&sessions, a, false), [s(1), s(3)]);
        assert_eq!(row(&sessions, a, true), [s(1), s(3), Tab::New]);
        assert_eq!(row(&sessions, b, false), [s(2)]);
        // Without sessions the row is the New Session tab, once.
        assert_eq!(row(&sessions, c, false), [Tab::New]);
        assert_eq!(row(&sessions, c, true), [Tab::New]);
    }

    #[test]
    fn without_sessions_the_lone_new_session_tab_shows_until_a_start_at_once() {
        let a = ProjectId::new();
        let mut tabs = ProjectTabs::default();
        assert_eq!(tabs.shown(&row(&[], a, tabs.new_open)), Tab::New);
        // ⌘T selects the lone tab and opens no second one.
        tabs.open_new(false);
        assert_eq!(
            tabs,
            ProjectTabs {
                selected: Some(Tab::New),
                new_open: false
            }
        );
        // New Shell in the Projects bar, or a justfile ▶.
        tabs.started(TerminalSessionId(4), false);
        let after = row(&[(TerminalSessionId(4), a)], a, tabs.new_open);
        assert_eq!(after, [Tab::Session(TerminalSessionId(4))]);
        assert_eq!(tabs.shown(&after), Tab::Session(TerminalSessionId(4)));
    }

    #[test]
    fn a_start_from_the_page_closes_the_new_session_tab_and_a_start_at_once_keeps_it() {
        let s = |n| Tab::Session(TerminalSessionId(n));
        let mut tabs = ProjectTabs {
            selected: Some(s(1)),
            new_open: false,
        };
        tabs.open_new(true);
        tabs.open_new(true);
        assert_eq!(
            tabs,
            ProjectTabs {
                selected: Some(Tab::New),
                new_open: true
            }
        );
        tabs.started(TerminalSessionId(2), false);
        assert_eq!(
            tabs,
            ProjectTabs {
                selected: Some(s(2)),
                new_open: true
            }
        );
        tabs.open_new(true);
        tabs.started(TerminalSessionId(3), true);
        assert_eq!(
            tabs,
            ProjectTabs {
                selected: Some(s(3)),
                new_open: false
            }
        );
    }

    #[test]
    fn after_a_close_the_tab_at_its_place_shows_or_the_one_before_for_the_last() {
        let s = |n| Tab::Session(TerminalSessionId(n));
        let close = |row: &[Tab], shown: Tab, closing: Tab, sessions_left: bool| {
            let mut tabs = ProjectTabs {
                selected: Some(shown),
                new_open: row.contains(&Tab::New),
            };
            tabs.closed(row, closing, sessions_left);
            tabs
        };
        let three = [s(1), s(2), s(3)];
        assert_eq!(close(&three, s(2), s(2), true).selected, Some(s(3)));
        assert_eq!(close(&three, s(3), s(3), true).selected, Some(s(2)));
        // A tab that does not show closes: the shown one stays.
        assert_eq!(close(&three, s(1), s(3), true).selected, Some(s(1)));
        let new_closed = close(&[s(1), Tab::New], Tab::New, Tab::New, true);
        assert_eq!(
            new_closed,
            ProjectTabs {
                selected: Some(s(1)),
                new_open: false
            }
        );
        // The last session closes: the lone New Session tab shows.
        let last = close(&[s(1), Tab::New], s(1), s(1), false);
        assert!(!last.new_open);
        assert_eq!(last.shown(&[Tab::New]), Tab::New);
        assert_eq!(
            close(&[s(1)], s(1), s(1), false).shown(&[Tab::New]),
            Tab::New
        );
        // A selected session that is gone (its project closed): the row's first tab shows.
        let gone = ProjectTabs {
            selected: Some(s(9)),
            new_open: false,
        };
        assert_eq!(gone.shown(&[s(1), Tab::New]), s(1));
    }

    #[test]
    fn steps_go_through_the_row_and_round_at_its_ends() {
        let s = |n| Tab::Session(TerminalSessionId(n));
        let r = [s(1), s(2), Tab::New];
        assert_eq!(neighbor_tab(&r, s(1), true), Some(s(2)));
        assert_eq!(neighbor_tab(&r, Tab::New, true), Some(s(1)));
        assert_eq!(neighbor_tab(&r, s(1), false), Some(Tab::New));
        assert_eq!(neighbor_tab(&[Tab::New], Tab::New, true), Some(Tab::New));
    }

    #[test]
    fn a_clicked_path_counts_from_the_session_folder_and_keeps_its_line() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.rs"), "").unwrap();
        let file = folder.join("src/a.rs");
        // As Claude, compilers and stack traces write it.
        let at = |line, column| Some((file.clone(), Some((line, column))));
        assert_eq!(clicked_path("src/a.rs:12:5", folder), at(11, 4));
        assert_eq!(clicked_path("src/a.rs:12-20", folder), at(11, 0));
        assert_eq!(
            clicked_path(&format!("{}:3", file.display()), folder),
            at(2, 0)
        );
        assert_eq!(
            clicked_path("./src/a.rs", folder),
            Some((file.clone(), None))
        );
        assert_eq!(
            clicked_path("src/../src/a.rs", folder),
            Some((file.clone(), None))
        );
        // A folder is there too; a missing file is not.
        assert_eq!(
            clicked_path("src", folder),
            Some((folder.join("src"), None))
        );
        assert_eq!(clicked_path("src/b.rs:1", folder), None);
    }

    #[test]
    fn a_clicked_path_at_the_end_of_a_sentence_leaves_out_the_mark_after_it() {
        // Ghostty's path link takes the marks that a path can have, so the click on "See
        // src/a.rs:12." gives "src/a.rs:12.".
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.rs"), "").unwrap();
        let file = folder.join("src/a.rs");
        let at = |line, column| Some((file.clone(), Some((line, column))));
        assert_eq!(clicked_path("src/a.rs:12.", folder), at(11, 0));
        assert_eq!(clicked_path("src/a.rs:12:5;", folder), at(11, 4));
        assert_eq!(clicked_path("src/a.rs:12?", folder), at(11, 0));
        assert_eq!(clicked_path("src/a.rs:12**", folder), at(11, 0));
        assert_eq!(
            clicked_path("src/a.rs.", folder),
            Some((file.clone(), None))
        );
        assert_eq!(
            clicked_path("src/a.rs!", folder),
            Some((file.clone(), None))
        );
        assert_eq!(
            clicked_path(&format!("{}:3.", file.display()), folder),
            at(2, 0)
        );
        assert_eq!(clicked_path("src/b.rs:1.", folder), None);
    }

    #[test]
    fn a_clicked_path_from_grep_leaves_out_the_text_after_its_line() {
        // `grep -n` writes "src/a.rs:12:fn main()", and Ghostty's link takes "src/a.rs:12:fn";
        // `rg --vimgrep` adds the column.
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.rs"), "").unwrap();
        let file = folder.join("src/a.rs");
        let at = |line, column| Some((file.clone(), Some((line, column))));
        assert_eq!(clicked_path("src/a.rs:12:fn", folder), at(11, 0));
        assert_eq!(clicked_path("src/a.rs:12:5:let", folder), at(11, 4));
        assert_eq!(clicked_path("src/b.rs:12:fn", folder), None);
    }

    #[test]
    fn a_clicked_path_from_git_diff_leaves_out_a_or_b() {
        // `git diff` writes "--- a/src/a.rs" and "+++ b/src/a.rs".
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        std::fs::create_dir(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.rs"), "").unwrap();
        let file = folder.join("src/a.rs");
        assert_eq!(
            clicked_path("a/src/a.rs", folder),
            Some((file.clone(), None))
        );
        assert_eq!(
            clicked_path("b/src/a.rs", folder),
            Some((file.clone(), None))
        );
        assert_eq!(clicked_path("c/src/a.rs", folder), None);
        // A folder that is named a opens as it is written.
        std::fs::create_dir_all(folder.join("a/src")).unwrap();
        std::fs::write(folder.join("a/src/a.rs"), "").unwrap();
        assert_eq!(
            clicked_path("a/src/a.rs", folder),
            Some((folder.join("a/src/a.rs"), None))
        );
    }

    #[test]
    fn the_not_found_note_names_the_folder_that_was_looked_in() {
        assert_eq!(
            not_found_note("src/b.rs:1", std::path::Path::new("/p")),
            "src/b.rs:1 was not found in /p."
        );
    }

    #[test]
    fn a_clicked_path_through_a_link_to_the_folder_comes_back_under_the_folder() {
        // As the terminal writes /tmp/… for a project in /private/tmp/….
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("project");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.rs"), "").unwrap();
        std::os::unix::fs::symlink(&folder, dir.path().join("link")).unwrap();
        let through_link = dir.path().join("link/src/a.rs");
        assert_eq!(
            clicked_path(&format!("{}:3", through_link.display()), &folder),
            Some((folder.join("src/a.rs"), Some((2, 0))))
        );
        // A file outside the folder stays as it is.
        let outside = dir.path().join("b.rs");
        std::fs::write(&outside, "").unwrap();
        assert_eq!(
            clicked_path(&outside.display().to_string(), &folder),
            Some((outside, None))
        );
    }

    fn s(n: u64) -> TerminalSessionId {
        TerminalSessionId(n)
    }

    fn split() -> Split {
        Split {
            first: s(1),
            second: s(2),
            direction: SplitDirection::Right,
            second_focused: true,
            share: 0.3,
        }
    }

    #[test]
    fn a_session_tab_takes_the_place_of_the_tab_it_is_dropped_on() {
        let ids = [s(1), s(2), s(3), s(4)];
        // To the right, after the target; to the left, before it.
        assert_eq!(
            moved_sessions(&ids, &[], s(1), s(3)),
            Some(vec![s(2), s(3), s(1), s(4)])
        );
        assert_eq!(
            moved_sessions(&ids, &[], s(4), s(2)),
            Some(vec![s(1), s(4), s(2), s(3)])
        );
    }

    #[test]
    fn a_split_tab_moves_with_its_second_half() {
        let ids = [s(1), s(2), s(3), s(4)];
        assert_eq!(
            moved_sessions(&ids, &[split()], s(1), s(3)),
            Some(vec![s(3), s(1), s(2), s(4)])
        );
        assert_eq!(
            moved_sessions(&ids, &[split()], s(4), s(1)),
            Some(vec![s(4), s(1), s(2), s(3)])
        );
        // A tab that moves right onto a split tab lands after its second half.
        let ids = [s(3), s(1), s(2), s(4)];
        assert_eq!(
            moved_sessions(&ids, &[split()], s(3), s(1)),
            Some(vec![s(1), s(2), s(3), s(4)])
        );
    }

    #[test]
    fn the_sessions_of_other_projects_keep_their_order() {
        // 1, 2 and 3 are one project's sessions; 5 and 6 are another project's.
        let ids = [s(1), s(5), s(2), s(6), s(3)];
        assert_eq!(
            moved_sessions(&ids, &[], s(1), s(3)),
            Some(vec![s(5), s(2), s(6), s(3), s(1)])
        );
        assert_eq!(
            moved_sessions(&ids, &[], s(3), s(2)),
            Some(vec![s(1), s(5), s(3), s(2), s(6)])
        );
    }

    #[test]
    fn no_move_onto_itself_a_second_half_or_a_missing_session() {
        let ids = [s(1), s(2), s(3)];
        for (dragged, target) in [
            (s(3), s(3)),
            (s(2), s(3)),
            (s(3), s(2)),
            (s(9), s(1)),
            (s(1), s(9)),
        ] {
            assert_eq!(moved_sessions(&ids, &[split()], dragged, target), None);
        }
    }

    #[test]
    fn the_keys_move_a_session_tab_to_its_neighbor_but_not_past_the_ends() {
        let row = [Tab::Session(s(1)), Tab::Session(s(2)), Tab::New];
        assert_eq!(move_target(&row, Tab::Session(s(1)), true), Some(s(2)));
        assert_eq!(move_target(&row, Tab::Session(s(2)), false), Some(s(1)));
        assert_eq!(move_target(&row, Tab::Session(s(1)), false), None);
        // The New Session tab stays last and does not move.
        assert_eq!(move_target(&row, Tab::Session(s(2)), true), None);
        assert_eq!(move_target(&row, Tab::New, false), None);
        assert_eq!(move_target(&row, Tab::New, true), None);
    }

    #[test]
    fn a_drop_on_the_dragged_session_tab_itself_shows_it_as_a_click_does() {
        let row = [Tab::Session(s(1)), Tab::Session(s(2)), Tab::New];
        assert_eq!(drop_target(&row, s(2), Some(s(2))), Some(s(2)));
        // At the end of the row, where the dragged tab already is.
        assert_eq!(drop_target(&row, s(2), None), Some(s(2)));
        assert_eq!(drop_target(&row, s(1), None), Some(s(2)));
        // A tab that closed while the drag went on.
        assert_eq!(drop_target(&row, s(1), Some(s(9))), None);
        assert_eq!(drop_target(&row, s(9), Some(s(1))), None);
        assert_eq!(drop_target(&[Tab::New], s(1), None), None);
    }

    #[test]
    fn only_a_tab_with_one_session_splits() {
        assert_eq!(split_target(Tab::Session(s(3)), &[split()]), Some(s(3)));
        assert_eq!(split_target(Tab::Session(s(1)), &[split()]), None);
        assert_eq!(split_target(Tab::New, &[]), None);
    }

    fn agent_command(name: &str, program: &str) -> ShellCommand {
        ShellCommand {
            name: name.into(),
            command: program.into(),
            icon: Some(program.into()),
        }
    }

    #[test]
    fn claudes_title_names_its_session() {
        let claude = agent_command("Claude", "claude");
        let name = |title: &str| claude_title(Some(&claude), title).map(|(_, name)| name);
        assert_eq!(name("✳ Fix the login").as_deref(), Some("Fix the login"));
        assert_eq!(name("◐ Fix the login").as_deref(), Some("Fix the login"));
        // A session without a name yet, also after /clear.
        assert_eq!(name("✳ Claude Code").as_deref(), Some("Claude"));
        // The shell's titles, before Claude starts and after it ends.
        assert_eq!(name("claude ~/prj/rad"), None);
        assert_eq!(name("~/prj/rad"), None);
        assert_eq!(name("/Users/me/prj/rad"), None);
        assert_eq!(name("✳ "), None);
        assert_eq!(name(""), None);
    }

    #[test]
    fn only_claudes_sessions_take_the_title() {
        let codex = agent_command("Codex", "codex");
        assert_eq!(claude_title(Some(&codex), "✳ Fix the login"), None);
        assert_eq!(claude_title(None, "✳ Fix the login"), None);
    }

    #[test]
    fn codexs_title_names_its_session() {
        let codex = agent_command("Codex", "codex");
        let folder = Path::new("/Users/me/prj/rad");
        let name = |title: &str| codex_title(Some(&codex), folder, title).map(|(_, name)| name);
        for title in [
            "Fix the login | rad",
            // Codex works. The second title is with its microphone on.
            "⠋ Fix the login | rad",
            "● ⠙ Fix the login | rad",
            // Codex asks the user, with a sign that blinks.
            "[ ! ] Action Required | Fix the login | rad",
            "[ . ] Action Required | Fix the login | rad",
        ] {
            assert_eq!(name(title).as_deref(), Some("Fix the login"), "{title}");
        }
        assert_eq!(name("a | b | rad").as_deref(), Some("a | b"));
        // A session without a name yet, also after /new.
        for title in ["rad", "⠋ rad", "[ ! ] Action Required | rad"] {
            assert_eq!(name(title).as_deref(), Some("Codex"), "{title}");
        }
        // The shell's titles, before Codex starts and after it ends.
        for title in [
            "codex ~/prj/rad",
            "~/prj/rad",
            "/Users/me/prj/rad",
            "git log | head",
            "",
        ] {
            assert_eq!(name(title), None, "{title}");
        }
    }

    #[test]
    fn codexs_title_ends_with_the_repositorys_folder_cut_at_24_letters() {
        let codex = agent_command("Codex", "codex");
        let name = |folder: &str, title: &str| {
            codex_title(Some(&codex), Path::new(folder), title).map(|(_, name)| name)
        };
        // The project is a folder of the repository.
        let inside = "/Users/me/prj/rad/site";
        let named = Some("Fix the login".to_string());
        assert_eq!(name(inside, "Fix the login | rad"), named);
        assert_eq!(name(inside, "Fix the login | radio"), None);
        let long = "/Users/me/prj/a-folder-with-a-very-long-name";
        assert_eq!(
            name(long, "Fix the login | a-folder-with-a-very-..."),
            named
        );
        assert_eq!(name(long, "Fix the login | another-folder-with-a..."), None);
    }

    #[test]
    fn only_codexs_sessions_take_codexs_title() {
        let folder = Path::new("/Users/me/prj/rad");
        let claude = agent_command("Claude", "claude");
        assert_eq!(
            codex_title(Some(&claude), folder, "Fix the login | rad"),
            None
        );
        assert_eq!(codex_title(None, folder, "Fix the login | rad"), None);
    }

    #[test]
    fn a_session_waits_once_claude_stops_working() {
        use SessionState::{Exited, Running, Waiting, Working};
        let claude = agent_command("Claude", "claude");
        let after = |state: SessionState, title: &str| {
            state.titled(claude_title(Some(&claude), title).map(|(works, _)| works))
        };
        assert_eq!(after(Running, "◐ Fix the login"), Working);
        assert_eq!(after(Working, "◑ Fix the login"), Working);
        assert_eq!(after(Working, "✳ Fix the login"), Waiting);
        assert_eq!(after(Waiting, "✳ Fix the logout"), Waiting);
        // The symbols of older versions.
        assert_eq!(after(Waiting, "⠂ Fix the logout"), Working);
        // Before the first prompt. Also when the user turned off the sign for work in Claude.
        assert_eq!(after(Running, "✳ Claude Code"), Running);
        // Claude ended, and the shell runs.
        assert_eq!(after(Waiting, "~/prj/rad"), Running);
        assert_eq!(after(Working, "~/prj/rad"), Running);
        // The last title of a session that ended.
        assert_eq!(after(Exited, "✳ Fix the login"), Exited);
    }

    #[test]
    fn a_session_waits_once_codex_stops_working() {
        use SessionState::{Exited, Running, Waiting, Working};
        let codex = agent_command("Codex", "codex");
        let after = |state: SessionState, title: &str| {
            let title = codex_title(Some(&codex), Path::new("/Users/me/prj/rad"), title);
            state.titled(title.map(|(works, _)| works))
        };
        assert_eq!(after(Running, "⠋ Fix the login | rad"), Working);
        assert_eq!(after(Working, "⠙ Fix the login | rad"), Working);
        assert_eq!(after(Working, "Fix the login | rad"), Waiting);
        // Codex asks the user, with a sign that blinks.
        let asks = "[ ! ] Action Required | Fix the login | rad";
        assert_eq!(after(Working, asks), Waiting);
        assert_eq!(after(Waiting, &asks.replace('!', ".")), Waiting);
        assert_eq!(after(Waiting, "● ⠹ Fix the login | rad"), Working);
        // A session without a name.
        assert_eq!(after(Running, "⠋ rad"), Working);
        assert_eq!(after(Working, "rad"), Waiting);
        // Before the first prompt. Also when the user turned off Codex's animations.
        assert_eq!(after(Running, "rad"), Running);
        assert_eq!(after(Running, "Fix the login | rad"), Running);
        // Codex ended, and the shell runs.
        assert_eq!(after(Waiting, "/Users/me/prj/rad"), Running);
        assert_eq!(after(Exited, "⠋ Fix the login | rad"), Exited);
    }

    #[test]
    fn rename_renames_the_half_of_the_shown_tab_that_has_the_focus() {
        assert_eq!(rename_target(Tab::Session(s(3)), &[split()]), Some(s(3)));
        assert_eq!(rename_target(Tab::Session(s(1)), &[split()]), Some(s(2)));
        let first_focused = Split {
            second_focused: false,
            ..split()
        };
        assert_eq!(
            rename_target(Tab::Session(s(1)), &[first_focused]),
            Some(s(1))
        );
        assert_eq!(rename_target(Tab::New, &[split()]), None);
    }

    #[test]
    fn a_second_half_has_no_tab_and_belongs_to_the_tab_of_its_first_half() {
        assert!(is_second(&[split()], s(2)));
        assert!(!is_second(&[split()], s(1)) && !is_second(&[split()], s(3)));
        assert_eq!(tab_session(&[split()], s(2)), s(1));
        assert_eq!(tab_session(&[split()], s(1)), s(1));
        assert_eq!(tab_session(&[split()], s(3)), s(3));
    }

    #[test]
    fn the_half_that_gets_the_focus_is_the_focused_half() {
        let mut splits = [split()];
        half_focused(&mut splits, s(1));
        assert_eq!(splits[0].focused(), s(1));
        half_focused(&mut splits, s(3));
        assert_eq!(splits[0].focused(), s(1));
        half_focused(&mut splits, s(2));
        assert_eq!(splits[0].focused(), s(2));
    }

    #[test]
    fn when_a_half_closes_the_other_half_fills_the_tab() {
        let mut splits = vec![split()];
        assert_eq!(split_closed(&mut splits, s(1)), Some(s(2)));
        assert!(splits.is_empty());
        let mut splits = vec![split()];
        assert_eq!(split_closed(&mut splits, s(2)), Some(s(1)));
        assert!(splits.is_empty());
        let mut splits = vec![split()];
        assert_eq!(split_closed(&mut splits, s(3)), None);
        assert_eq!(splits, [split()]);
    }

    #[test]
    fn the_selected_tab_follows_its_session_to_the_other_half() {
        let mut tabs = ProjectTabs {
            selected: Some(Tab::Session(s(1))),
            new_open: false,
        };
        tabs.replaced(s(1), s(2));
        assert_eq!(tabs.selected, Some(Tab::Session(s(2))));
        let mut other = ProjectTabs {
            selected: Some(Tab::Session(s(3))),
            new_open: true,
        };
        other.replaced(s(1), s(2));
        assert_eq!(
            other,
            ProjectTabs {
                selected: Some(Tab::Session(s(3))),
                new_open: true
            }
        );
    }

    #[test]
    fn the_line_between_the_halves_stops_before_a_half_gets_too_small() {
        let share = |at, length| share_at(px(at), px(length), px(100.));
        assert_eq!(share(250., 1000.), 0.25);
        assert_eq!(share(30., 1000.), 0.1);
        assert_eq!(share(970., 1000.), 0.9);
        // The drag goes out of the tab.
        assert_eq!(share(-50., 1000.), 0.1);
        assert_eq!(share(1200., 1000.), 0.9);
        // Too small for two halves of the least size.
        assert_eq!(share(20., 150.), 0.5);
    }

    #[test]
    fn start_again_keeps_the_half_in_its_place_and_gives_it_the_focus() {
        let mut splits = [split()];
        split_restarted(&mut splits, s(1), s(5));
        assert_eq!(
            splits[0],
            Split {
                first: s(5),
                second_focused: false,
                ..split()
            }
        );
        split_restarted(&mut splits, s(2), s(6));
        assert_eq!(
            splits[0],
            Split {
                first: s(5),
                second: s(6),
                ..split()
            }
        );
    }

    #[test]
    fn the_terminate_question_names_the_running_sessions() {
        assert_eq!(terminate_question(&["fish"]), "Terminate “fish”?");
        assert_eq!(
            terminate_question(&["fish", "claude"]),
            "Terminate “fish” and “claude”?"
        );
    }

    #[test]
    fn a_shell_session_line_shows_the_shells_name_not_its_path() {
        assert_eq!(
            command_line(None, Path::new("/opt/homebrew/bin/fish")),
            "fish"
        );
        assert_eq!(command_line(None, Path::new("/")), "shell");
    }

    #[test]
    fn a_command_session_line_shows_its_command_not_its_name() {
        let resume = ShellCommand {
            name: "Penalties request X-Correlation-Id".into(),
            command: "claude --resume 0a-1".into(),
            icon: Some("claude".into()),
        };
        let fish = Path::new("/opt/homebrew/bin/fish");
        assert_eq!(command_line(Some(&resume), fish), "claude --resume 0a-1");
    }

    #[test]
    fn a_command_of_several_lines_shows_on_one_line() {
        let build = ShellCommand {
            name: "Build".into(),
            command: "cd app\n  just build\n".into(),
            icon: None,
        };
        assert_eq!(
            command_line(Some(&build), Path::new("/bin/zsh")),
            "cd app just build"
        );
    }
}
