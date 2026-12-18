//! Projects, groups and the windows with their open projects: what `projects.json` holds.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Format 2 keeps one `WindowState` per window; format 1 had one `open` list and one `ui`.
pub const PROJECTS_SCHEMA_VERSION: u32 = 2;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

id_type!(ProjectId);
id_type!(GroupId);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    #[default]
    Browse,
    Terminal,
    Review,
}

/// A named folder in the Projects bar. Groups hold projects, not other groups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    #[serde(default)]
    pub folded: bool,
    /// The projects in the order set by dragging. Members that are not listed follow, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<ProjectId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub root: PathBuf,
    /// Optional Maven/Gradle import root chosen by the user.
    #[serde(default)]
    pub build_root_override: Option<PathBuf>,
    /// Whether RAD starts language servers for the project's files.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub language_server: bool,
    /// The group that holds the project; `None` means no group.
    #[serde(default)]
    pub group: Option<GroupId>,
}

impl Project {
    pub fn new(name: impl Into<String>, root: PathBuf) -> Self {
        Self {
            id: ProjectId::new(),
            name: name.into(),
            root,
            build_root_override: None,
            language_server: true,
            group: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
/// One window's view, selection and layout.
pub struct UiState {
    #[serde(default)]
    pub active_view: ViewKind,
    #[serde(default)]
    pub selected_project: Option<ProjectId>,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
    /// The Projects bar is shown.
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
    #[serde(default = "default_outline_width")]
    pub outline_width: f32,
    #[serde(default = "default_file_panel_width")]
    pub file_panel_width: f32,
    #[serde(default = "default_review_list_width")]
    pub review_list_width: f32,
    #[serde(default)]
    pub review_split: bool,
    #[serde(default)]
    pub review_mode: ReviewMode,
    /// Review's Tree panel is open.
    #[serde(default)]
    pub review_tree: bool,
    #[serde(default = "default_review_tree_width")]
    pub review_tree_width: f32,
}

/// What Review compares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewMode {
    /// Changed, untracked and conflicted files.
    #[default]
    Uncommitted,
    /// Merge base with the base branch → HEAD. `branch_all` was the removed Branch + uncommitted.
    #[serde(alias = "branch_all")]
    BranchCommits,
}

fn default_sidebar_width() -> f32 {
    UiState::DEFAULT.sidebar_width
}
fn default_true() -> bool {
    true
}
fn is_true(on: &bool) -> bool {
    *on
}
fn default_outline_width() -> f32 {
    UiState::DEFAULT.outline_width
}
fn default_file_panel_width() -> f32 {
    UiState::DEFAULT.file_panel_width
}
fn default_review_list_width() -> f32 {
    UiState::DEFAULT.review_list_width
}
fn default_review_tree_width() -> f32 {
    UiState::DEFAULT.review_tree_width
}

impl UiState {
    pub const DEFAULT: UiState = UiState {
        active_view: ViewKind::Browse,
        selected_project: None,
        sidebar_width: 220.,
        sidebar_visible: true,
        outline_width: 240.,
        file_panel_width: 260.,
        review_list_width: 320.,
        review_split: false,
        review_mode: ReviewMode::Uncommitted,
        review_tree: false,
        review_tree_width: 360.,
    };

    /// Opens or closes Review's Tree.
    pub fn toggle_review_tree(&mut self) {
        self.review_tree = !self.review_tree;
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A window's place, relative to the top-left corner of its display.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedBounds {
    /// The display's UUID; `None` when it was not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<Uuid>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// One window: its open projects (in the order they were opened), its view and layout, and its
/// place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    #[serde(default)]
    pub open: Vec<ProjectId>,
    #[serde(default)]
    pub ui: UiState,
    /// The view that each project had when another one was selected here. The selected project has
    /// `ui.active_view`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub views: BTreeMap<ProjectId, ViewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<SavedBounds>,
}

impl WindowState {
    /// A new window with `open` open and the first of them selected. It shows Browse and the
    /// Projects bar; the widths and Review's options come from `layout`.
    pub fn new(layout: Option<&UiState>, open: Vec<ProjectId>) -> Self {
        let ui = UiState {
            active_view: ViewKind::Browse,
            selected_project: open.first().copied(),
            sidebar_visible: true,
            ..layout.cloned().unwrap_or_default()
        };
        Self {
            open,
            ui,
            views: BTreeMap::new(),
            bounds: None,
        }
    }

    /// Selects a project and goes to the view that it had last in this window. A project that is
    /// new here takes the view that shows.
    fn select(&mut self, project: Option<ProjectId>) {
        if self.ui.selected_project == project {
            return;
        }
        if let Some(left) = self.ui.selected_project {
            self.views.insert(left, self.ui.active_view);
        }
        self.ui.selected_project = project;
        if let Some(view) = project.and_then(|id| self.views.get(&id)) {
            self.ui.active_view = *view;
        }
    }

    /// A selection outside the open projects moves to the first open project.
    fn fix_selection(&mut self) {
        if !self
            .ui
            .selected_project
            .is_some_and(|s| self.open.contains(&s))
        {
            self.select(self.open.first().copied());
        }
    }
}

/// What `ProjectStore::open_project` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    /// The project is open in this window now, and selected.
    Here,
    /// Another window (this index) has the project open and keeps it.
    Elsewhere(usize),
    /// No such project or window.
    Unknown,
}

/// Per-project UI state restored on reopen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectUi {
    #[serde(default)]
    pub open_documents: Vec<SavedDocument>,
    #[serde(default)]
    pub active_document: Option<usize>,
    #[serde(default)]
    pub expanded_dirs: Vec<PathBuf>,
}

/// A document position that survives restarts. `uri` is a file URI or a backend virtual URI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedDocument {
    pub uri: String,
    #[serde(default)]
    pub cursor_offset: usize,
    #[serde(default)]
    pub scroll_y: f64,
    /// The preview tab of Browse; a single click in the tree replaces its file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preview: bool,
}

/// Every project, the groups, the windows and the per-project state that all windows share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectStore {
    pub schema_version: u32,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// The windows, from back to front. A project is open in at most one of them.
    #[serde(default)]
    pub windows: Vec<WindowState>,
    /// Base branch per worktree root. No entry means `main`, then `master`.
    #[serde(default)]
    pub review_base: BTreeMap<PathBuf, String>,
    /// Saved tabs and folders of each project, restored when it opens again.
    #[serde(default)]
    pub project_ui: BTreeMap<ProjectId, ProjectUi>,
}

impl Default for ProjectStore {
    fn default() -> Self {
        Self {
            schema_version: PROJECTS_SCHEMA_VERSION,
            projects: Vec::new(),
            groups: Vec::new(),
            windows: Vec::new(),
            review_base: BTreeMap::new(),
            project_ui: BTreeMap::new(),
        }
    }
}

impl ProjectStore {
    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: ProjectId) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The group that holds the project.
    pub fn group_of(&self, project: ProjectId) -> Option<GroupId> {
        self.project(project).and_then(|p| p.group)
    }

    /// Sets the base branch of a worktree; empty text goes back to the default (`main`, then
    /// `master`). Returns whether the base changed.
    pub fn set_review_base(&mut self, worktree: &Path, text: &str) -> bool {
        if text.is_empty() {
            self.review_base.remove(worktree).is_some()
        } else if self.review_base.get(worktree).map(String::as_str) == Some(text) {
            false
        } else {
            self.review_base
                .insert(worktree.to_path_buf(), text.to_string());
            true
        }
    }

    /// The window that has the project open.
    pub fn window_of(&self, id: ProjectId) -> Option<usize> {
        self.windows.iter().position(|w| w.open.contains(&id))
    }

    pub fn is_open_in(&self, w: usize, id: ProjectId) -> bool {
        self.windows.get(w).is_some_and(|w| w.open.contains(&id))
    }

    /// The open projects of window `w`, in the order they were opened.
    pub fn open_projects(&self, w: usize) -> impl Iterator<Item = &Project> {
        self.windows
            .get(w)
            .into_iter()
            .flat_map(|w| w.open.iter())
            .filter_map(|id| self.project(*id))
    }

    /// The open projects of every window.
    pub fn all_open(&self) -> impl Iterator<Item = &Project> {
        self.windows
            .iter()
            .flat_map(|w| w.open.iter())
            .filter_map(|id| self.project(*id))
    }

    /// The project whose settings serve `path` in the view of `view`: the innermost open project
    /// that holds the path, else `view`.
    pub fn serving_project(&self, view: Option<ProjectId>, path: &Path) -> Option<&Project> {
        self.all_open()
            .filter(|p| path.starts_with(&p.root))
            .max_by_key(|p| p.root.components().count())
            .or_else(|| view.and_then(|id| self.project(id)))
    }

    pub fn sorted_groups(&self) -> Vec<&Group> {
        let mut groups: Vec<&Group> = self.groups.iter().collect();
        groups.sort_by(|a, b| by_name(&a.name, &b.name));
        groups
    }

    /// The projects of `group` (`None`: the projects in no group), sorted by name.
    pub fn projects_in(&self, group: Option<GroupId>) -> Vec<&Project> {
        let order: &[ProjectId] = group
            .and_then(|g| self.group(g))
            .map_or(&[], |g| g.order.as_slice());
        let place = |p: &Project| order.iter().position(|id| *id == p.id);
        let mut projects: Vec<&Project> =
            self.projects.iter().filter(|p| p.group == group).collect();
        // The dragged order first, then the members it does not list, by name.
        projects.sort_by(|a, b| match (place(a), place(b)) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => by_name(&a.name, &b.name),
        });
        projects
    }

    /// Adds a project for `root` and returns its id. A known root keeps its project and group.
    pub fn add_project(&mut self, root: PathBuf, group: Option<GroupId>) -> ProjectId {
        if let Some(existing) = self.projects.iter().find(|p| p.root == root) {
            return existing.id;
        }
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let mut project = Project::new(name, root);
        project.group = group;
        let id = project.id;
        self.projects.push(project);
        self.join_order(id, group);
        id
    }

    /// Closes the project in its window and removes RAD's record of it. Never touches files on
    /// disk.
    pub fn remove_project(&mut self, id: ProjectId) -> Option<Project> {
        if let Some(w) = self.window_of(id) {
            self.close_project(w, id);
        }
        let ix = self.projects.iter().position(|p| p.id == id)?;
        self.project_ui.remove(&id);
        for w in &mut self.windows {
            w.views.remove(&id);
        }
        self.drop_from_order(id);
        Some(self.projects.remove(ix))
    }

    /// Takes the project out of its group's dragged order.
    fn drop_from_order(&mut self, id: ProjectId) {
        if let Some(group) = self.group_of(id)
            && let Some(g) = self.groups.iter_mut().find(|g| g.id == group)
        {
            g.order.retain(|o| *o != id);
        }
    }

    /// Puts a project that joins `group` at the end of the group's dragged order. A group
    /// without one stays in name order.
    fn join_order(&mut self, id: ProjectId, group: Option<GroupId>) {
        if let Some(g) = group.and_then(|group| self.groups.iter_mut().find(|g| g.id == group))
            && !g.order.is_empty()
            && !g.order.contains(&id)
        {
            g.order.push(id);
        }
    }

    /// Opens the project in window `w` (at the end of its open list) and selects it there,
    /// unless another window has it open.
    pub fn open_project(&mut self, w: usize, id: ProjectId) -> Opened {
        if self.project(id).is_none() || w >= self.windows.len() {
            return Opened::Unknown;
        }
        match self.window_of(id) {
            Some(other) if other != w => return Opened::Elsewhere(other),
            Some(_) => {}
            None => self.windows[w].open.push(id),
        }
        self.windows[w].select(Some(id));
        Opened::Here
    }

    /// Selects a project that is open in window `w`. Returns whether the selection changed.
    pub fn select_project(&mut self, w: usize, id: ProjectId) -> bool {
        if !self.is_open_in(w, id) || self.windows[w].ui.selected_project == Some(id) {
            return false;
        }
        self.windows[w].select(Some(id));
        true
    }

    /// Closes the project in window `w`. A selection on it moves to the next open project of the
    /// window, else the previous.
    pub fn close_project(&mut self, w: usize, id: ProjectId) -> bool {
        let Some(window) = self.windows.get_mut(w) else {
            return false;
        };
        let Some(ix) = window.open.iter().position(|o| *o == id) else {
            return false;
        };
        window.open.remove(ix);
        if window.ui.selected_project == Some(id) {
            let next = window
                .open
                .get(ix)
                .or_else(|| ix.checked_sub(1).and_then(|i| window.open.get(i)))
                .copied();
            window.select(next);
        }
        true
    }

    /// Opens in window `w` the group's projects that no window has open, in the group's order,
    /// and returns them. Selects the group's first project that is open in `w`, unless the
    /// selected project is already in the group.
    pub fn open_group(&mut self, w: usize, group: GroupId) -> Vec<ProjectId> {
        if self.group(group).is_none() || w >= self.windows.len() {
            return Vec::new();
        }
        let members = ids_of(self.projects_in(Some(group)));
        let opened: Vec<ProjectId> = members
            .iter()
            .copied()
            .filter(|id| self.window_of(*id).is_none())
            .collect();
        let window = &mut self.windows[w];
        window.open.extend(&opened);
        let inside = window
            .ui
            .selected_project
            .is_some_and(|s| members.contains(&s));
        if !inside && let Some(first) = members.iter().find(|id| window.open.contains(id)) {
            window.select(Some(*first));
        }
        opened
    }

    /// Adds a window and returns its index. It keeps only known projects that no other window
    /// has open.
    pub fn add_window(&mut self, mut window: WindowState) -> usize {
        let mut seen = HashSet::new();
        window.open.retain(|id| {
            self.project(*id).is_some() && self.window_of(*id).is_none() && seen.insert(*id)
        });
        window.fix_selection();
        self.windows.push(window);
        self.windows.len() - 1
    }

    /// Removes window `w`; its projects are then closed.
    pub fn remove_window(&mut self, w: usize) -> Option<WindowState> {
        (w < self.windows.len()).then(|| self.windows.remove(w))
    }

    pub fn new_group(&mut self, name: &str) -> Option<GroupId> {
        let name = group_name(name)?;
        let id = GroupId::new();
        self.groups.push(Group {
            id,
            name: name.to_string(),
            folded: false,
            order: Vec::new(),
        });
        Some(id)
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> bool {
        match (
            self.groups.iter_mut().find(|g| g.id == id),
            group_name(name),
        ) {
            (Some(g), Some(name)) => {
                g.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    /// Deletes the group. Its projects stay and move to no group.
    pub fn delete_group(&mut self, id: GroupId) -> bool {
        let Some(ix) = self.groups.iter().position(|g| g.id == id) else {
            return false;
        };
        self.groups.remove(ix);
        for p in &mut self.projects {
            if p.group == Some(id) {
                p.group = None;
            }
        }
        true
    }

    pub fn move_to_group(&mut self, project: ProjectId, group: Option<GroupId>) -> bool {
        if group.is_some_and(|g| self.group(g).is_none()) || self.project(project).is_none() {
            return false;
        }
        if self.group_of(project) != group {
            self.drop_from_order(project);
            self.join_order(project, group);
        }
        if let Some(p) = self.project_mut(project) {
            p.group = group;
        }
        true
    }

    /// Moves `dragged` to the place of `target`: into the target's group, before the target (or
    /// after it, when it moves down inside the same group). A target in no group takes `dragged`
    /// out of its group.
    pub fn move_to_place_of(&mut self, dragged: ProjectId, target: ProjectId) -> bool {
        if dragged == target || self.project(dragged).is_none() {
            return false;
        }
        let Some(group) = self.project(target).map(|p| p.group) else {
            return false;
        };
        let Some(group) = group else {
            return self.move_to_group(dragged, None);
        };
        let mut order = ids_of(self.projects_in(Some(group)));
        let Some(to) = order.iter().position(|id| *id == target) else {
            return false;
        };
        // Inserting at the target's index puts `dragged` before a target it came from below,
        // and after a target it came from above.
        order.retain(|id| *id != dragged);
        order.insert(to, dragged);
        self.move_to_group(dragged, Some(group));
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == group) {
            g.order = order;
        }
        true
    }

    pub fn set_folded(&mut self, id: GroupId, folded: bool) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.folded = folded;
        }
    }

    /// Drops ids that name nothing (after a hand edit or an old file), keeps each project open in
    /// one window only (the first that lists it), and keeps each window's selection open.
    pub fn sanitize(&mut self) {
        let known: HashSet<ProjectId> = self.projects.iter().map(|p| p.id).collect();
        let mut seen = HashSet::new();
        for w in &mut self.windows {
            w.open.retain(|id| known.contains(id) && seen.insert(*id));
            w.fix_selection();
            w.views.retain(|id, _| known.contains(id));
        }
        self.project_ui.retain(|id, _| known.contains(id));
        let groups: HashSet<GroupId> = self.groups.iter().map(|g| g.id).collect();
        for p in &mut self.projects {
            if p.group.is_some_and(|g| !groups.contains(&g)) {
                p.group = None;
            }
        }
        let member_of: std::collections::HashMap<ProjectId, Option<GroupId>> =
            self.projects.iter().map(|p| (p.id, p.group)).collect();
        for g in &mut self.groups {
            let mut seen = HashSet::new();
            g.order
                .retain(|id| member_of.get(id) == Some(&Some(g.id)) && seen.insert(*id));
        }
    }
}

/// The group name in `text`, trimmed; `None` when it is empty or only white space.
pub fn group_name(text: &str) -> Option<&str> {
    let name = text.trim();
    (!name.is_empty()).then_some(name)
}

/// Case-insensitive name order; equal names fall back to the exact name.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn ids_of(projects: Vec<&Project>) -> Vec<ProjectId> {
    projects.iter().map(|p| p.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: Vec<&Project>) -> Vec<ProjectId> {
        ids_of(v)
    }

    /// A store with `n` empty windows.
    fn with_windows(n: usize) -> ProjectStore {
        ProjectStore {
            windows: vec![WindowState::default(); n],
            ..ProjectStore::default()
        }
    }

    fn selected(s: &ProjectStore, w: usize) -> Option<ProjectId> {
        s.windows[w].ui.selected_project
    }

    fn view(s: &ProjectStore, w: usize) -> ViewKind {
        s.windows[w].ui.active_view
    }

    #[test]
    fn sidebar_visible_defaults_to_true() {
        let mut ui: UiState = serde_json::from_str(r#"{"sidebar_width":200.0}"#).unwrap();
        assert!(ui.sidebar_visible);
        assert_eq!(ui.sidebar_width, 200.0);
        ui.sidebar_visible = false;
        let back: UiState = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
        assert!(!back.sidebar_visible);
        assert_eq!(back.sidebar_width, 200.0);
    }

    #[test]
    fn the_tree_toggle_and_width_are_saved() {
        let mut ui: UiState = serde_json::from_str(r#"{"active_view":"review"}"#).unwrap();
        assert!(!ui.review_tree);
        assert_eq!(ui.review_tree_width, 360.0);
        ui.review_tree = true;
        ui.review_tree_width = 420.0;
        let back: UiState = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
        assert!(back.review_tree);
        assert_eq!(back.review_tree_width, 420.0);
    }

    #[test]
    fn a_saved_terminal_list_width_still_loads() {
        // The Terminal view had a list of sessions, with its width, until 2026-12-07.
        let ui: UiState =
            serde_json::from_str(r#"{"active_view":"terminal","terminal_list_width":320.0}"#)
                .unwrap();
        assert_eq!(ui.active_view, ViewKind::Terminal);
        let json = serde_json::to_string(&ui).unwrap();
        assert!(!json.contains("terminal_list_width"), "{json}");
    }

    #[test]
    fn a_saved_origin_panel_still_loads() {
        let mut ui: UiState = serde_json::from_str(
            r#"{"active_view":"review","review_tree":false,"review_origin":true}"#,
        )
        .unwrap();
        assert!(!ui.review_tree);
        ui.toggle_review_tree();
        assert!(ui.review_tree);
        let json = serde_json::to_string(&ui).unwrap();
        assert!(!json.contains("review_origin"), "{json}");
    }

    #[test]
    fn review_mode_defaults_and_round_trips() {
        let mut ui: UiState = serde_json::from_str(r#"{"active_view":"review"}"#).unwrap();
        assert_eq!(ui.review_mode, ReviewMode::Uncommitted);
        ui.review_mode = ReviewMode::BranchCommits;
        let json = serde_json::to_string(&ui).unwrap();
        assert!(json.contains(r#""review_mode":"branch_commits""#), "{json}");
        let back: UiState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ui);
    }

    #[test]
    fn a_base_branch_change_reports_only_a_real_change() {
        let mut s = ProjectStore::default();
        let w = std::path::Path::new("/w/a");
        assert!(s.set_review_base(w, "develop"));
        assert!(!s.set_review_base(w, "develop"), "the same base again");
        assert_eq!(s.review_base[w], "develop");
        assert!(
            s.set_review_base(w, ""),
            "empty text goes back to the default"
        );
        assert!(!s.review_base.contains_key(w));
        assert!(!s.set_review_base(w, ""));
    }

    #[test]
    fn base_branches_are_shared_and_round_trip() {
        let mut s = ProjectStore::default();
        assert!(s.review_base.is_empty());
        s.review_base
            .insert(PathBuf::from("/w/a"), "origin/main".into());
        s.review_base
            .insert(PathBuf::from("/w/b"), "develop".into());
        let back: ProjectStore = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(
            back.review_base[std::path::Path::new("/w/a")],
            "origin/main"
        );
    }

    #[test]
    fn the_removed_branch_and_uncommitted_mode_loads_as_branch_commits() {
        let ui: UiState = serde_json::from_str(r#"{"review_mode":"branch_all"}"#).unwrap();
        assert_eq!(ui.review_mode, ReviewMode::BranchCommits);
    }

    #[test]
    fn the_removed_review_filter_is_dropped_from_old_files() {
        let ui: UiState =
            serde_json::from_str(r#"{"review_selected_project_only":false}"#).unwrap();
        let json = serde_json::to_string(&ui).unwrap();
        assert!(!json.contains("review_selected_project_only"), "{json}");
    }

    #[test]
    fn add_project_dedupes_by_root_and_keeps_the_group() {
        let mut s = ProjectStore::default();
        let g = s.new_group("Work").unwrap();
        let a = s.add_project("/p/rad".into(), Some(g));
        assert_eq!(s.add_project("/p/rad".into(), None), a);
        assert_eq!(s.projects.len(), 1);
        assert_eq!(s.project(a).unwrap().group, Some(g));
        assert_eq!(s.project(a).unwrap().name, "rad");
        assert_eq!(s.window_of(a), None);
    }

    #[test]
    fn closing_the_selected_project_selects_the_next_open_one() {
        let mut s = with_windows(1);
        let [a, b, c] = ["a", "b", "c"].map(|n| s.add_project(format!("/p/{n}").into(), None));
        for id in [a, b, c] {
            assert_eq!(s.open_project(0, id), Opened::Here);
        }
        assert_eq!(selected(&s, 0), Some(c));
        s.windows[0].ui.selected_project = Some(b);
        assert!(s.close_project(0, b));
        assert_eq!(selected(&s, 0), Some(c));
        assert!(s.close_project(0, a));
        assert_eq!(
            selected(&s, 0),
            Some(c),
            "closing another project keeps the selection"
        );
        assert!(s.close_project(0, c));
        assert_eq!(selected(&s, 0), None);
        assert!(!s.close_project(0, c));
        assert_eq!(s.projects.len(), 3);
    }

    #[test]
    fn each_project_keeps_its_view_in_a_window() {
        let mut s = with_windows(2);
        let [a, b, c] = ["a", "b", "c"].map(|n| s.add_project(format!("/p/{n}").into(), None));
        s.open_project(0, a);
        s.windows[0].ui.active_view = ViewKind::Review;
        s.open_project(0, b);
        assert_eq!(
            view(&s, 0),
            ViewKind::Review,
            "new here: the view that shows"
        );
        s.windows[0].ui.active_view = ViewKind::Terminal;
        assert!(s.select_project(0, a));
        assert_eq!(view(&s, 0), ViewKind::Review);
        assert!(s.select_project(0, b));
        assert_eq!(view(&s, 0), ViewKind::Terminal);
        assert!(!s.select_project(0, b), "selected already");
        assert!(!s.select_project(0, c), "not open here");
        assert_eq!(
            (selected(&s, 0), view(&s, 0)),
            (Some(b), ViewKind::Terminal)
        );
        assert_eq!(view(&s, 1), ViewKind::Browse, "the other window");
    }

    #[test]
    fn a_closed_project_opens_again_in_its_view() {
        let mut s = with_windows(2);
        let g = s.new_group("Work").unwrap();
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), Some(g));
        s.open_project(0, a);
        s.open_project(0, b);
        s.windows[0].ui.active_view = ViewKind::Terminal;
        s.close_project(0, b);
        assert_eq!((selected(&s, 0), view(&s, 0)), (Some(a), ViewKind::Browse));
        s.open_project(0, b);
        assert_eq!(view(&s, 0), ViewKind::Terminal);
        s.close_project(0, b);
        s.open_group(0, g);
        assert_eq!(
            (selected(&s, 0), view(&s, 0)),
            (Some(b), ViewKind::Terminal)
        );
        s.close_project(0, b);
        s.open_project(1, b);
        assert_eq!(view(&s, 1), ViewKind::Browse, "new in this window");
    }

    #[test]
    fn a_removed_project_leaves_no_view() {
        let mut s = with_windows(2);
        let [a, b] = ["a", "b"].map(|n| s.add_project(format!("/p/{n}").into(), None));
        for w in [1, 0] {
            s.open_project(w, a);
            s.open_project(w, b);
            assert!(s.select_project(w, a));
            assert!(s.windows[w].views.contains_key(&b));
            s.close_project(w, b);
            s.close_project(w, a);
        }
        s.remove_project(b);
        assert!(s.windows.iter().all(|w| !w.views.contains_key(&b)));
        assert!(s.windows.iter().all(|w| w.views.contains_key(&a)));
        s.windows[0]
            .views
            .insert(ProjectId::new(), ViewKind::Review);
        s.sanitize();
        assert_eq!(s.windows[0].views.keys().collect::<Vec<_>>(), [&a]);
    }

    #[test]
    fn open_group_opens_by_name_and_selects_the_first_unless_the_selection_is_inside() {
        let mut s = with_windows(1);
        let g = s.new_group("Work").unwrap();
        let x = s.add_project("/p/x".into(), None);
        let z = s.add_project("/p/zeta".into(), Some(g));
        let a = s.add_project("/p/Alpha".into(), Some(g));
        s.open_project(0, x);
        assert_eq!(s.open_group(0, g), vec![a, z]);
        assert_eq!(s.windows[0].open, vec![x, a, z]);
        assert_eq!(selected(&s, 0), Some(a));
        s.windows[0].ui.selected_project = Some(z);
        s.close_project(0, a);
        assert_eq!(s.open_group(0, g), vec![a]);
        assert_eq!(selected(&s, 0), Some(z));
    }

    #[test]
    fn remove_project_closes_it_and_drops_its_saved_state() {
        let mut s = with_windows(1);
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.open_project(0, a);
        s.open_project(0, b);
        s.project_ui.insert(b, ProjectUi::default());
        assert!(s.remove_project(b).is_some());
        assert_eq!(s.windows[0].open, vec![a]);
        assert_eq!(selected(&s, 0), Some(a));
        assert!(s.project(b).is_none() && !s.project_ui.contains_key(&b));
    }

    #[test]
    fn groups_sort_by_name_and_deleting_one_keeps_its_projects() {
        let mut s = ProjectStore::default();
        let w = s.new_group("work").unwrap();
        let e = s.new_group("Experiments").unwrap();
        assert!(s.new_group("   ").is_none());
        assert_eq!(
            s.sorted_groups().iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![e, w]
        );
        let b = s.add_project("/p/beta".into(), Some(w));
        let a = s.add_project("/p/Alpha".into(), Some(w));
        let n = s.add_project("/p/notes".into(), None);
        assert_eq!(ids(s.projects_in(Some(w))), vec![a, b]);
        assert!(s.rename_group(w, "  Job ") && s.group(w).unwrap().name == "Job");
        assert!(s.delete_group(w) && s.group(w).is_none());
        assert_eq!(ids(s.projects_in(None)), vec![a, b, n]);
    }

    #[test]
    fn blank_group_names_are_refused() {
        assert_eq!(group_name("  Work "), Some("Work"));
        for blank in ["", "   ", "\t\n", "\u{a0}\u{3000}"] {
            assert_eq!(group_name(blank), None, "{blank:?}");
        }
        let mut s = ProjectStore::default();
        assert!(s.new_group("\t").is_none());
        let g = s.new_group("Work").unwrap();
        assert!(!s.rename_group(g, "  "));
        assert_eq!(s.group(g).unwrap().name, "Work");
    }

    #[test]
    fn move_to_group_changes_the_group_and_refuses_unknown_ids() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let p = s.add_project("/p/p".into(), None);
        assert!(s.move_to_group(p, Some(g)) && s.project(p).unwrap().group == Some(g));
        assert!(s.move_to_group(p, None) && s.project(p).unwrap().group.is_none());
        assert!(!s.move_to_group(p, Some(GroupId::new())));
        assert!(!s.move_to_group(ProjectId::new(), None));
    }

    #[test]
    fn a_drop_on_a_project_row_moves_into_that_rows_group() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let a = s.add_project("/p/a".into(), Some(g));
        let b = s.add_project("/p/b".into(), Some(g));
        let n = s.add_project("/p/n".into(), None);
        assert!(s.move_to_group(b, s.group_of(a)));
        assert_eq!(
            s.group_of(b),
            Some(g),
            "a drop on a sibling keeps the group"
        );
        assert!(s.move_to_group(n, s.group_of(a)));
        assert_eq!(s.group_of(n), Some(g));
        assert!(s.move_to_group(a, s.group_of(a)));
        assert_eq!(s.group_of(a), Some(g), "a drop on itself changes nothing");
    }

    #[test]
    fn dragging_a_project_onto_another_in_its_group_takes_that_place() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let a = s.add_project("/p/Alpha".into(), Some(g));
        let b = s.add_project("/p/beta".into(), Some(g));
        let c = s.add_project("/p/gamma".into(), Some(g));
        assert_eq!(
            ids(s.projects_in(Some(g))),
            vec![a, b, c],
            "by name until reordered"
        );
        assert!(s.move_to_place_of(c, a));
        assert_eq!(
            ids(s.projects_in(Some(g))),
            vec![c, a, b],
            "up: before the target"
        );
        assert!(s.move_to_place_of(c, b));
        assert_eq!(
            ids(s.projects_in(Some(g))),
            vec![a, b, c],
            "down: after the target"
        );
        assert!(!s.move_to_place_of(b, b));
        assert_eq!(ids(s.projects_in(Some(g))), vec![a, b, c]);
    }

    #[test]
    fn a_project_dropped_on_a_row_of_another_group_joins_it_there() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let a = s.add_project("/p/a".into(), Some(g));
        let b = s.add_project("/p/b".into(), Some(g));
        let x = s.add_project("/p/x".into(), None);
        assert!(s.move_to_place_of(x, b));
        assert_eq!(ids(s.projects_in(Some(g))), vec![a, x, b]);
        assert_eq!(s.group_of(x), Some(g));
        let n = s.add_project("/p/n".into(), None);
        assert!(
            s.move_to_place_of(x, n),
            "a target in no group takes it out"
        );
        assert_eq!(s.group_of(x), None);
        assert_eq!(ids(s.projects_in(Some(g))), vec![a, b]);
    }

    #[test]
    fn a_project_that_joins_a_reordered_group_goes_to_the_end_and_the_order_is_saved() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let b = s.add_project("/p/b".into(), Some(g));
        let c = s.add_project("/p/c".into(), Some(g));
        assert!(s.move_to_place_of(c, b));
        let a = s.add_project("/p/a".into(), None);
        assert!(s.move_to_group(a, Some(g)));
        assert_eq!(ids(s.projects_in(Some(g))), vec![c, b, a]);
        // Later joiners go after it, also when their names sort first.
        let z = s.add_project("/p/0".into(), None);
        assert!(s.move_to_group(z, Some(g)));
        let added = s.add_project("/p/00".into(), Some(g));
        assert_eq!(ids(s.projects_in(Some(g))), vec![c, b, a, z, added]);
        let back: ProjectStore = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(ids(back.projects_in(Some(g))), vec![c, b, a, z, added]);
    }

    #[test]
    fn a_group_that_was_never_reordered_stays_in_name_order() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let b = s.add_project("/p/b".into(), Some(g));
        let a = s.add_project("/p/a".into(), None);
        assert!(s.move_to_group(a, Some(g)));
        assert_eq!(ids(s.projects_in(Some(g))), vec![a, b]);
        assert!(s.groups[0].order.is_empty());
    }

    #[test]
    fn sanitize_drops_stale_ids_from_a_group_order() {
        let mut s = ProjectStore::default();
        let g = s.new_group("G").unwrap();
        let a = s.add_project("/p/a".into(), Some(g));
        let b = s.add_project("/p/b".into(), None);
        s.groups[0].order = vec![ProjectId::new(), b, a, a];
        s.sanitize();
        assert_eq!(s.groups[0].order, vec![a]);
    }

    #[test]
    fn sanitize_drops_stale_ids_and_fixes_the_selection() {
        let mut s = with_windows(1);
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        let ghost = ProjectId::new();
        s.project_mut(b).unwrap().group = Some(GroupId::new());
        s.windows[0].open = vec![ghost, a, a];
        s.windows[0].ui.selected_project = Some(b);
        s.project_ui.insert(ghost, ProjectUi::default());
        s.sanitize();
        assert_eq!(s.windows[0].open, vec![a]);
        assert_eq!(s.project(b).unwrap().group, None);
        assert_eq!(selected(&s, 0), Some(a));
        assert!(!s.project_ui.contains_key(&ghost));
    }

    #[test]
    fn a_project_open_in_another_window_stays_there() {
        let mut s = with_windows(2);
        let a = s.add_project("/p/a".into(), None);
        assert_eq!(s.open_project(0, a), Opened::Here);
        assert_eq!(s.open_project(1, a), Opened::Elsewhere(0));
        assert_eq!(s.windows[0].open, vec![a]);
        assert!(s.windows[1].open.is_empty());
        assert_eq!(selected(&s, 1), None);
        assert_eq!(s.window_of(a), Some(0));
        assert!(s.is_open_in(0, a) && !s.is_open_in(1, a));
        assert_eq!(s.open_project(0, ProjectId::new()), Opened::Unknown);
        assert_eq!(s.open_project(2, a), Opened::Unknown);
    }

    #[test]
    fn open_group_skips_projects_open_elsewhere_and_selects_one_open_here() {
        let mut s = with_windows(2);
        let g = s.new_group("Work").unwrap();
        let a = s.add_project("/p/a".into(), Some(g));
        let b = s.add_project("/p/b".into(), Some(g));
        s.open_project(0, b);
        assert_eq!(s.open_group(1, g), vec![a]);
        assert_eq!(s.windows[1].open, vec![a]);
        assert_eq!(selected(&s, 1), Some(a));
        assert_eq!(s.windows[0].open, vec![b]);
        assert_eq!(s.window_of(b), Some(0));
    }

    #[test]
    fn remove_project_closes_it_in_the_window_that_has_it() {
        let mut s = with_windows(2);
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.open_project(1, a);
        s.open_project(1, b);
        s.project_ui.insert(b, ProjectUi::default());
        assert!(s.remove_project(b).is_some());
        assert_eq!(s.windows[1].open, vec![a]);
        assert_eq!(selected(&s, 1), Some(a));
        assert!(s.windows[0].open.is_empty());
        assert!(!s.project_ui.contains_key(&b));
    }

    #[test]
    fn sanitize_keeps_a_project_only_in_the_first_window_that_lists_it() {
        let mut s = ProjectStore::default();
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.windows = vec![
            WindowState {
                open: vec![a],
                ..WindowState::default()
            },
            WindowState {
                open: vec![a, b],
                ui: UiState {
                    selected_project: Some(a),
                    ..UiState::DEFAULT
                },
                ..WindowState::default()
            },
        ];
        s.sanitize();
        assert_eq!(s.windows[0].open, vec![a]);
        assert_eq!(s.windows[1].open, vec![b]);
        assert_eq!(selected(&s, 1), Some(b));
    }

    #[test]
    fn a_new_window_takes_the_layout_but_shows_browse_and_the_projects_bar() {
        let a = ProjectId::new();
        let layout = UiState {
            active_view: ViewKind::Review,
            selected_project: Some(ProjectId::new()),
            sidebar_width: 300.,
            sidebar_visible: false,
            outline_width: 200.,
            file_panel_width: 400.,
            review_list_width: 500.,
            review_split: true,
            review_mode: ReviewMode::BranchCommits,
            review_tree: true,
            review_tree_width: 420.,
        };
        let w = WindowState::new(Some(&layout), vec![a]);
        assert_eq!(w.open, vec![a]);
        assert_eq!(
            w.ui,
            UiState {
                active_view: ViewKind::Browse,
                selected_project: Some(a),
                sidebar_visible: true,
                ..layout
            }
        );
        assert_eq!(w.bounds, None);
        let empty = WindowState::new(None, Vec::new());
        assert!(empty.open.is_empty());
        assert_eq!(empty.ui, UiState::DEFAULT);
    }

    #[test]
    fn add_window_drops_projects_open_elsewhere_and_remove_window_closes_its_projects() {
        let mut s = with_windows(1);
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.open_project(0, a);
        let w = s.add_window(WindowState::new(None, vec![a, b, ProjectId::new(), b]));
        assert_eq!(w, 1);
        assert_eq!(s.windows[1].open, vec![b]);
        assert_eq!(selected(&s, 1), Some(b));
        assert!(s.remove_window(1).is_some());
        assert_eq!(s.window_of(b), None);
        assert_eq!(s.window_of(a), Some(0));
        assert!(s.remove_window(5).is_none());
    }

    #[test]
    fn all_open_lists_the_open_projects_of_every_window() {
        let mut s = with_windows(2);
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.add_project("/p/c".into(), None);
        s.open_project(0, a);
        s.open_project(1, b);
        assert_eq!(s.all_open().map(|p| p.id).collect::<Vec<_>>(), vec![a, b]);
        assert_eq!(
            s.open_projects(1).map(|p| p.id).collect::<Vec<_>>(),
            vec![b]
        );
        assert_eq!(s.open_projects(7).count(), 0);
    }

    #[test]
    fn a_saved_preview_tab_keeps_its_flag() {
        let doc = SavedDocument {
            uri: "file:///p/a.rs".into(),
            cursor_offset: 0,
            scroll_y: 0.0,
            preview: true,
        };
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.contains("\"preview\":true"), "{json}");
        assert_eq!(serde_json::from_str::<SavedDocument>(&json).unwrap(), doc);
    }

    #[test]
    fn a_kept_tab_is_saved_without_the_flag() {
        let doc = SavedDocument {
            uri: "file:///p/a.rs".into(),
            cursor_offset: 0,
            scroll_y: 0.0,
            preview: false,
        };
        assert!(!serde_json::to_string(&doc).unwrap().contains("preview"));
    }

    #[test]
    fn an_old_saved_tab_reads_as_kept() {
        let doc: SavedDocument = serde_json::from_str(r#"{"uri":"file:///p/a.rs"}"#).unwrap();
        assert!(!doc.preview);
    }

    #[test]
    fn a_project_with_the_language_server_off_keeps_it() {
        let mut project = Project::new("gart", PathBuf::from("/p/gart"));
        project.language_server = false;
        let json = serde_json::to_string(&project).unwrap();
        assert!(json.contains("\"language_server\":false"), "{json}");
        assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    }

    #[test]
    fn a_file_belongs_to_the_innermost_open_project_that_holds_it() {
        for outer_first in [true, false] {
            let mut s = with_windows(1);
            let outer = s.add_project("/w".into(), None);
            let inner = s.add_project("/w/gart".into(), None);
            let order = if outer_first {
                [outer, inner]
            } else {
                [inner, outer]
            };
            for id in order {
                assert_eq!(s.open_project(0, id), Opened::Here);
            }
            let holder = |s: &ProjectStore, path: &str| {
                s.serving_project(None, Path::new(path)).map(|p| p.id)
            };
            assert_eq!(
                holder(&s, "/w/gart/src/main.rs"),
                Some(inner),
                "outer first: {outer_first}"
            );
            assert_eq!(holder(&s, "/w/gart2/src/main.rs"), Some(outer));
            assert_eq!(holder(&s, "/w/src/lib.rs"), Some(outer));
            assert_eq!(holder(&s, "/other/src/lib.rs"), None);
            assert!(s.close_project(0, inner));
            assert_eq!(
                holder(&s, "/w/gart/src/main.rs"),
                Some(outer),
                "closed projects hold nothing"
            );
        }
    }

    #[test]
    fn the_innermost_open_project_serves_a_file_in_every_view() {
        let mut s = with_windows(1);
        let outer = s.add_project("/w".into(), None);
        let inner = s.add_project("/w/gart".into(), None);
        for id in [outer, inner] {
            assert_eq!(s.open_project(0, id), Opened::Here);
        }
        let serving = |view: Option<ProjectId>, path: &str| {
            s.serving_project(view, Path::new(path)).map(|p| p.id)
        };
        assert_eq!(serving(Some(outer), "/w/gart/src/main.rs"), Some(inner));
        assert_eq!(serving(Some(inner), "/w/src/lib.rs"), Some(outer));
        assert_eq!(
            serving(Some(inner), "/rust/alloc/src/string.rs"),
            Some(inner)
        );
        assert_eq!(serving(None, "/rust/alloc/src/string.rs"), None);
    }

    #[test]
    fn a_project_with_the_language_server_on_is_saved_without_the_switch() {
        let project = Project::new("gart", PathBuf::from("/p/gart"));
        assert!(project.language_server);
        let json = serde_json::to_string(&project).unwrap();
        assert!(!json.contains("language_server"), "{json}");
        assert!(
            serde_json::from_str::<Project>(&json)
                .unwrap()
                .language_server
        );
    }
}
