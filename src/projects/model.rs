//! Projects, groups and the open projects: what `projects.json` holds.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PROJECTS_SCHEMA_VERSION: u32 = 1;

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
id_type!(LaunchConfigId);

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
    #[serde(default)]
    pub launch_configs: Vec<LaunchConfig>,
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
            launch_configs: Vec::new(),
            group: None,
        }
    }
}

/// A saved way to start a terminal program. Contains no secrets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaunchConfig {
    pub id: LaunchConfigId,
    pub name: String,
    /// Executable name or path; `~/` is the home folder.
    pub executable: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Initial directory. `None` means the project root.
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    /// Explicit non-secret environment overrides.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

impl LaunchConfig {
    pub fn new(name: impl Into<String>, executable: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            id: LaunchConfigId::new(),
            name: name.into(),
            executable: executable.into(),
            args,
            cwd: None,
            env: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
/// Window layout, view settings and the saved state of each project.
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
    /// Base branch per worktree root. No entry means `main`, then `master`.
    #[serde(default)]
    pub review_base: BTreeMap<PathBuf, String>,
    #[serde(default)]
    pub projects: BTreeMap<ProjectId, ProjectUi>,
}

/// What Review compares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewMode {
    /// Staged, unstaged, untracked and conflicted changes.
    #[default]
    Uncommitted,
    /// Merge base with the base branch → HEAD. `branch_all` was the removed Branch + uncommitted.
    #[serde(alias = "branch_all")]
    BranchCommits,
}

fn default_sidebar_width() -> f32 {
    220.
}
fn default_true() -> bool {
    true
}
fn default_outline_width() -> f32 {
    240.
}
fn default_file_panel_width() -> f32 {
    260.
}
fn default_review_list_width() -> f32 {
    320.
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            active_view: ViewKind::Browse,
            selected_project: None,
            sidebar_width: default_sidebar_width(),
            sidebar_visible: true,
            outline_width: default_outline_width(),
            file_panel_width: default_file_panel_width(),
            review_list_width: default_review_list_width(),
            review_split: false,
            review_mode: ReviewMode::Uncommitted,
            review_base: BTreeMap::new(),
            projects: BTreeMap::new(),
        }
    }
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
}

/// Every project, the groups, the open projects and the UI state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectStore {
    pub schema_version: u32,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Open projects, in the order they were opened.
    #[serde(default)]
    pub open: Vec<ProjectId>,
    #[serde(default)]
    pub ui: UiState,
}

impl Default for ProjectStore {
    fn default() -> Self {
        Self {
            schema_version: PROJECTS_SCHEMA_VERSION,
            projects: Vec::new(),
            groups: Vec::new(),
            open: Vec::new(),
            ui: UiState::default(),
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

    pub fn is_open(&self, id: ProjectId) -> bool {
        self.open.contains(&id)
    }

    /// The open projects, in the order they were opened.
    pub fn open_projects(&self) -> impl Iterator<Item = &Project> {
        self.open.iter().filter_map(|id| self.project(*id))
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

    /// Closes the project and removes RAD's record of it. Never touches files on disk.
    pub fn remove_project(&mut self, id: ProjectId) -> Option<Project> {
        self.close_project(id);
        let ix = self.projects.iter().position(|p| p.id == id)?;
        self.ui.projects.remove(&id);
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

    /// Opens the project (at the end of the open list) and selects it.
    pub fn open_project(&mut self, id: ProjectId) -> bool {
        if self.project(id).is_none() {
            return false;
        }
        if !self.is_open(id) {
            self.open.push(id);
        }
        self.ui.selected_project = Some(id);
        true
    }

    /// Closes the project. A selection on it moves to the next open project, else the previous.
    pub fn close_project(&mut self, id: ProjectId) -> bool {
        let Some(ix) = self.open.iter().position(|o| *o == id) else {
            return false;
        };
        self.open.remove(ix);
        if self.ui.selected_project == Some(id) {
            self.ui.selected_project = self
                .open
                .get(ix)
                .or_else(|| ix.checked_sub(1).and_then(|i| self.open.get(i)))
                .copied();
        }
        true
    }

    /// Opens the group's closed projects in name order and returns them. Selects the group's
    /// first project, unless the selected project is already in the group.
    pub fn open_group(&mut self, group: GroupId) -> Vec<ProjectId> {
        if self.group(group).is_none() {
            return Vec::new();
        }
        let members = ids_of(self.projects_in(Some(group)));
        let opened: Vec<ProjectId> = members
            .iter()
            .copied()
            .filter(|id| !self.is_open(*id))
            .collect();
        self.open.extend(&opened);
        let inside = self
            .ui
            .selected_project
            .is_some_and(|s| members.contains(&s));
        if !inside && let Some(first) = members.first() {
            self.ui.selected_project = Some(*first);
        }
        opened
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

    /// Drops ids that name nothing (after a hand edit or an old file) and keeps the selection open.
    pub fn sanitize(&mut self) {
        let known: HashSet<ProjectId> = self.projects.iter().map(|p| p.id).collect();
        let mut seen = HashSet::new();
        self.open
            .retain(|id| known.contains(id) && seen.insert(*id));
        self.ui.projects.retain(|id, _| known.contains(id));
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
        if !self
            .ui
            .selected_project
            .is_some_and(|s| self.open.contains(&s))
        {
            self.ui.selected_project = self.open.first().copied();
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
    fn review_mode_and_bases_default_and_round_trip() {
        let mut ui: UiState = serde_json::from_str(r#"{"active_view":"review"}"#).unwrap();
        assert_eq!(ui.review_mode, ReviewMode::Uncommitted);
        assert!(ui.review_base.is_empty());
        ui.review_mode = ReviewMode::BranchCommits;
        ui.review_base
            .insert(PathBuf::from("/w/a"), "origin/main".into());
        ui.review_base
            .insert(PathBuf::from("/w/b"), "develop".into());
        let json = serde_json::to_string(&ui).unwrap();
        assert!(json.contains(r#""review_mode":"branch_commits""#), "{json}");
        let back: UiState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ui);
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
        assert!(!s.is_open(a));
    }

    #[test]
    fn closing_the_selected_project_selects_the_next_open_one() {
        let mut s = ProjectStore::default();
        let [a, b, c] = ["a", "b", "c"].map(|n| s.add_project(format!("/p/{n}").into(), None));
        for id in [a, b, c] {
            assert!(s.open_project(id));
        }
        assert_eq!(s.ui.selected_project, Some(c));
        s.ui.selected_project = Some(b);
        assert!(s.close_project(b));
        assert_eq!(s.ui.selected_project, Some(c));
        assert!(s.close_project(a));
        assert_eq!(
            s.ui.selected_project,
            Some(c),
            "closing another project keeps the selection"
        );
        assert!(s.close_project(c));
        assert_eq!(s.ui.selected_project, None);
        assert!(!s.close_project(c));
        assert_eq!(s.projects.len(), 3);
    }

    #[test]
    fn open_group_opens_by_name_and_selects_the_first_unless_the_selection_is_inside() {
        let mut s = ProjectStore::default();
        let g = s.new_group("Work").unwrap();
        let x = s.add_project("/p/x".into(), None);
        let z = s.add_project("/p/zeta".into(), Some(g));
        let a = s.add_project("/p/Alpha".into(), Some(g));
        s.open_project(x);
        assert_eq!(s.open_group(g), vec![a, z]);
        assert_eq!(s.open, vec![x, a, z]);
        assert_eq!(s.ui.selected_project, Some(a));
        s.ui.selected_project = Some(z);
        s.close_project(a);
        assert_eq!(s.open_group(g), vec![a]);
        assert_eq!(s.ui.selected_project, Some(z));
    }

    #[test]
    fn remove_project_closes_it_and_drops_its_saved_state() {
        let mut s = ProjectStore::default();
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        s.open_project(a);
        s.open_project(b);
        s.ui.projects.insert(b, ProjectUi::default());
        assert!(s.remove_project(b).is_some());
        assert_eq!(s.open, vec![a]);
        assert_eq!(s.ui.selected_project, Some(a));
        assert!(s.project(b).is_none() && !s.ui.projects.contains_key(&b));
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
        let mut s = ProjectStore::default();
        let a = s.add_project("/p/a".into(), None);
        let b = s.add_project("/p/b".into(), None);
        let ghost = ProjectId::new();
        s.project_mut(b).unwrap().group = Some(GroupId::new());
        s.open = vec![ghost, a, a];
        s.ui.selected_project = Some(b);
        s.ui.projects.insert(ghost, ProjectUi::default());
        s.sanitize();
        assert_eq!(s.open, vec![a]);
        assert_eq!(s.project(b).unwrap().group, None);
        assert_eq!(s.ui.selected_project, Some(a));
        assert!(!s.ui.projects.contains_key(&ghost));
    }
}
