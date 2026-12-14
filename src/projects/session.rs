//! A window's view of the projects: its own open projects, selection and layout, and the list
//! that all windows share. The state itself lives in `Projects`.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;

use super::model::{GroupId, Project, ProjectId, ProjectStore, SavedBounds, UiState, ViewKind};
pub use super::shared::{Discovery, FsChange, ProjectRuntime};
use super::shared::{Projects, ProjectsEvent, WindowKey};
use crate::platform::LoginEnvironment;
use crate::review::git::WorktreeInfo;

#[derive(Clone, Debug)]
pub enum SessionEvent {
    ProjectsChanged,
    SelectionChanged,
    /// An open project of this window closed (also when it was removed).
    ProjectClosed(ProjectId),
    DiscoveryChanged,
    FsChanged(Arc<FsChange>),
    /// Manual or focus refresh: re-read disk and Git state. `manual`: the owner asked for it.
    RefreshRequested {
        manual: bool,
    },
    /// The base branch of this worktree changed.
    BaseChanged(PathBuf),
}

/// The event that window `key` gets for `ev`: the events of this window and the shared ones. A
/// note (for example a failed save) is not one of them: it shows once, in the front window.
fn event_for(key: WindowKey, ev: &ProjectsEvent) -> Option<SessionEvent> {
    Some(match ev {
        ProjectsEvent::ProjectsChanged => SessionEvent::ProjectsChanged,
        ProjectsEvent::SelectionChanged(k) if *k == key => SessionEvent::SelectionChanged,
        ProjectsEvent::ProjectClosed(k, id) if *k == key => SessionEvent::ProjectClosed(*id),
        ProjectsEvent::DiscoveryChanged => SessionEvent::DiscoveryChanged,
        ProjectsEvent::FsChanged(change) => SessionEvent::FsChanged(change.clone()),
        ProjectsEvent::RefreshRequested { key: k, manual } if *k == key => {
            SessionEvent::RefreshRequested { manual: *manual }
        }
        ProjectsEvent::BaseChanged(worktree) => SessionEvent::BaseChanged(worktree.clone()),
        ProjectsEvent::SelectionChanged(_)
        | ProjectsEvent::ProjectClosed(..)
        | ProjectsEvent::RefreshRequested { .. }
        | ProjectsEvent::Notice(_) => return None,
    })
}

pub struct Session {
    pub projects: Entity<Projects>,
    pub key: WindowKey,
    pub config_dir: PathBuf,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SessionEvent> for Session {}

impl Session {
    pub fn new(projects: Entity<Projects>, key: WindowKey, cx: &mut Context<Self>) -> Self {
        let config_dir = projects.read(cx).config_dir.clone();
        let subs = vec![
            cx.observe(&projects, |_, _, cx| cx.notify()),
            cx.subscribe(&projects, |this, _, ev: &ProjectsEvent, cx| {
                if let Some(ev) = event_for(this.key, ev) {
                    cx.emit(ev);
                }
            }),
        ];
        Self {
            projects,
            key,
            config_dir,
            _subscriptions: subs,
        }
    }

    // ---- reads

    /// The projects, groups and per-project state that all windows share.
    pub fn store<'a>(&self, cx: &'a App) -> &'a ProjectStore {
        &self.projects.read(cx).store
    }

    /// This window's view and layout.
    pub fn ui<'a>(&self, cx: &'a App) -> &'a UiState {
        self.projects.read(cx).ui(self.key)
    }

    /// This window's open projects, in the order they were opened.
    pub fn open<'a>(&self, cx: &'a App) -> &'a [ProjectId] {
        self.projects.read(cx).open(self.key)
    }

    /// Open in this window.
    pub fn is_open(&self, id: ProjectId, cx: &App) -> bool {
        self.open(cx).contains(&id)
    }

    pub fn open_projects<'a>(&self, cx: &'a App) -> impl Iterator<Item = &'a Project> + use<'a> {
        self.projects.read(cx).open_projects(self.key)
    }

    /// The window that has the project open (this one or another).
    pub fn window_of(&self, id: ProjectId, cx: &App) -> Option<WindowKey> {
        self.projects.read(cx).window_of(id)
    }

    pub fn selected_project(&self, cx: &App) -> Option<ProjectId> {
        self.ui(cx).selected_project
    }

    pub fn worktree<'a>(&self, id: ProjectId, cx: &'a App) -> Option<&'a WorktreeInfo> {
        self.projects.read(cx).worktree(id)
    }

    pub fn runtime<'a>(&self, id: ProjectId, cx: &'a App) -> Option<&'a ProjectRuntime> {
        self.projects.read(cx).runtime.get(&id)
    }

    pub fn login_shell(&self, cx: &App) -> PathBuf {
        self.projects.read(cx).login_shell.clone()
    }

    pub fn login_env(&self, cx: &App) -> Option<Arc<LoginEnvironment>> {
        self.projects.read(cx).login_env.clone()
    }

    // ---- changes of this window

    /// Changes this window's view or layout; it is saved later.
    pub fn update_ui(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut UiState)) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.update_window(key, cx, |w| f(&mut w.ui)));
    }

    pub fn select_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.select_project(key, id, cx));
    }

    pub fn set_active_view(&mut self, view: ViewKind, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.set_active_view(key, view, cx));
    }

    /// Opens and selects the project here. Returns the other window when that one has it open.
    pub fn open_project(&mut self, id: ProjectId, cx: &mut Context<Self>) -> Option<WindowKey> {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.open_project(key, id, cx))
    }

    pub fn open_group(&mut self, group: GroupId, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.open_group(key, group, cx));
    }

    /// Closes the project here. Callers must stop its terminal sessions first.
    pub fn close_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.close_project(key, id, cx));
    }

    /// Keeps the window's place, to open it there again.
    pub fn set_bounds(&mut self, bounds: SavedBounds, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects.update(cx, |p, cx| {
            p.update_window(key, cx, |w| w.bounds = Some(bounds))
        });
    }

    pub fn request_refresh(&mut self, manual: bool, cx: &mut Context<Self>) {
        let key = self.key;
        self.projects
            .update(cx, |p, cx| p.request_refresh(key, manual, cx));
    }

    // ---- changes that all windows share

    /// Changes the shared per-project state (saved tabs, base branches); it is saved later.
    pub fn update_store(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ProjectStore)) {
        self.projects.update(cx, |p, cx| p.update_store(cx, f));
    }

    /// Sets the base branch of a worktree; Review in every window compares again.
    pub fn set_review_base(&mut self, worktree: PathBuf, text: &str, cx: &mut Context<Self>) {
        self.projects
            .update(cx, |p, cx| p.set_review_base(worktree, text, cx));
    }

    /// Removes RAD's record of the project. Callers must stop its terminal sessions first.
    pub fn remove_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        self.projects.update(cx, |p, cx| p.remove_project(id, cx));
    }

    pub fn new_group(&mut self, name: String, cx: &mut Context<Self>) {
        self.projects.update(cx, |p, cx| p.new_group(name, cx));
    }

    pub fn rename_group(&mut self, id: GroupId, name: String, cx: &mut Context<Self>) {
        self.projects
            .update(cx, |p, cx| p.rename_group(id, name, cx));
    }

    pub fn delete_group(&mut self, id: GroupId, cx: &mut Context<Self>) {
        self.projects.update(cx, |p, cx| p.delete_group(id, cx));
    }

    pub fn move_to_group(
        &mut self,
        project: ProjectId,
        group: Option<GroupId>,
        cx: &mut Context<Self>,
    ) {
        self.projects
            .update(cx, |p, cx| p.move_to_group(project, group, cx));
    }

    pub fn move_to_place_of(
        &mut self,
        dragged: ProjectId,
        target: ProjectId,
        cx: &mut Context<Self>,
    ) {
        self.projects
            .update(cx, |p, cx| p.move_to_place_of(dragged, target, cx));
    }

    pub fn set_folded(&mut self, id: GroupId, folded: bool, cx: &mut Context<Self>) {
        self.projects
            .update(cx, |p, cx| p.set_folded(id, folded, cx));
    }

    pub fn set_build_root_override(
        &mut self,
        id: ProjectId,
        root: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.projects
            .update(cx, |p, cx| p.set_build_root_override(id, root, cx));
    }

    pub fn set_language_server(&mut self, id: ProjectId, on: bool, cx: &mut Context<Self>) {
        self.projects
            .update(cx, |p, cx| p.set_language_server(id, on, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_window_gets_its_own_events_and_the_shared_ones() {
        let (mine, other) = (WindowKey(1), WindowKey(2));
        let id = ProjectId::new();
        let got = |ev: ProjectsEvent| event_for(mine, &ev).map(|e| format!("{e:?}"));
        assert_eq!(
            got(ProjectsEvent::SelectionChanged(mine)).as_deref(),
            Some("SelectionChanged")
        );
        assert_eq!(got(ProjectsEvent::SelectionChanged(other)), None);
        assert_eq!(
            got(ProjectsEvent::ProjectClosed(mine, id)),
            Some(format!("ProjectClosed({id:?})"))
        );
        assert_eq!(got(ProjectsEvent::ProjectClosed(other, id)), None);
        for manual in [true, false] {
            assert_eq!(
                got(ProjectsEvent::RefreshRequested { key: mine, manual }),
                Some(format!("RefreshRequested {{ manual: {manual} }}"))
            );
            assert_eq!(
                got(ProjectsEvent::RefreshRequested { key: other, manual }),
                None
            );
        }
        for shared in [
            ProjectsEvent::ProjectsChanged,
            ProjectsEvent::DiscoveryChanged,
            ProjectsEvent::FsChanged(Arc::new(FsChange::default())),
            ProjectsEvent::BaseChanged(PathBuf::from("/w")),
        ] {
            assert!(got(shared.clone()).is_some(), "{shared:?}");
        }
        // A note (for example a failed save) shows once, in the front window, not in each.
        assert_eq!(got(ProjectsEvent::Notice("x".into())), None);
    }
}
