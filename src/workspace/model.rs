use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const WORKSPACE_SCHEMA_VERSION: u32 = 1;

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

id_type!(WorkspaceId);
id_type!(ProjectId);
id_type!(LaunchConfigId);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    #[default]
    Browse,
    Terminal,
    Review,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub schema_version: u32,
    pub id: WorkspaceId,
    pub name: String,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub ui: WorkspaceUi,
}

impl Workspace {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema_version: WORKSPACE_SCHEMA_VERSION,
            id: WorkspaceId::new(),
            name: name.into(),
            projects: Vec::new(),
            ui: WorkspaceUi::default(),
        }
    }

    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    #[cfg(test)]
    pub fn project_mut(&mut self, id: ProjectId) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    /// Adds a project for `root`. Returns the existing id when the same root is already present.
    pub fn add_project(&mut self, root: PathBuf) -> ProjectId {
        if let Some(existing) = self.projects.iter().find(|p| p.root == root) {
            return existing.id;
        }
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let project = Project::new(name, root);
        let id = project.id;
        self.projects.push(project);
        if self.ui.selected_project.is_none() {
            self.ui.selected_project = Some(id);
        }
        id
    }

    /// Removes VCR metadata for a project. Never touches files on disk.
    pub fn remove_project(&mut self, id: ProjectId) -> Option<Project> {
        let ix = self.projects.iter().position(|p| p.id == id)?;
        let removed = self.projects.remove(ix);
        self.ui.projects.remove(&id);
        if self.ui.selected_project == Some(id) {
            self.ui.selected_project = self.projects.first().map(|p| p.id);
        }
        Some(removed)
    }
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
}

impl Project {
    pub fn new(name: impl Into<String>, root: PathBuf) -> Self {
        Self {
            id: ProjectId::new(),
            name: name.into(),
            root,
            build_root_override: None,
            launch_configs: Vec::new(),
        }
    }
}

/// A saved way to start a terminal program. Contains no secrets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaunchConfig {
    pub id: LaunchConfigId,
    pub name: String,
    /// Executable name or absolute path. Empty means the user's login shell.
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
pub struct WorkspaceUi {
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
    pub review_selected_project_only: bool,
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
    /// Merge base with the base branch → HEAD.
    BranchCommits,
    /// Merge base with the base branch → working files.
    BranchAll,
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

impl Default for WorkspaceUi {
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
            review_selected_project_only: false,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_project_deduplicates_by_root_and_selects_first() {
        let mut ws = Workspace::new("w");
        let a = ws.add_project(PathBuf::from("/tmp/a"));
        let again = ws.add_project(PathBuf::from("/tmp/a"));
        let b = ws.add_project(PathBuf::from("/tmp/b"));
        assert_eq!(a, again);
        assert_ne!(a, b);
        assert_eq!(ws.projects.len(), 2);
        assert_eq!(ws.ui.selected_project, Some(a));
        assert_eq!(ws.project(b).unwrap().name, "b");
    }

    #[test]
    fn remove_project_moves_selection_and_drops_ui_state() {
        let mut ws = Workspace::new("w");
        let a = ws.add_project(PathBuf::from("/tmp/a"));
        let b = ws.add_project(PathBuf::from("/tmp/b"));
        ws.ui.projects.insert(a, ProjectUi::default());
        assert!(ws.remove_project(a).is_some());
        assert_eq!(ws.ui.selected_project, Some(b));
        assert!(!ws.ui.projects.contains_key(&a));
        assert!(ws.remove_project(a).is_none());
    }

    #[test]
    fn sidebar_visible_defaults_to_true() {
        let old = r#"{"schema_version":1,"id":"6f1c2a52-6c0e-4d2f-9a4f-0a1b2c3d4e5f","name":"w","ui":{"sidebar_width":200.0}}"#;
        let mut ws: Workspace = serde_json::from_str(old).unwrap();
        assert!(ws.ui.sidebar_visible);
        assert_eq!(ws.ui.sidebar_width, 200.0);
        ws.ui.sidebar_visible = false;
        let back: Workspace = serde_json::from_str(&serde_json::to_string(&ws).unwrap()).unwrap();
        assert!(!back.ui.sidebar_visible);
        assert_eq!(back.ui.sidebar_width, 200.0);
    }

    #[test]
    fn review_mode_and_bases_default_and_round_trip() {
        let old = r#"{"schema_version":1,"id":"6f1c2a52-6c0e-4d2f-9a4f-0a1b2c3d4e5f","name":"w","ui":{"active_view":"review"}}"#;
        let mut ws: Workspace = serde_json::from_str(old).unwrap();
        assert_eq!(ws.ui.review_mode, ReviewMode::Uncommitted);
        assert!(ws.ui.review_base.is_empty());

        ws.ui.review_mode = ReviewMode::BranchAll;
        ws.ui
            .review_base
            .insert(PathBuf::from("/w/a"), "origin/main".into());
        ws.ui
            .review_base
            .insert(PathBuf::from("/w/b"), "develop".into());
        let json = serde_json::to_string(&ws).unwrap();
        assert!(json.contains(r#""review_mode":"branch_all""#), "{json}");
        let back: Workspace = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ws);
        assert_eq!(
            back.ui.review_base[std::path::Path::new("/w/a")],
            "origin/main"
        );
    }
}
