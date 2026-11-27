//! The one-time move from workspace files (`workspaces/*.json`) to `projects.json`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::model::{Project, ProjectStore, UiState, by_name, id_type};
use super::persistence::LoadError;

const WORKSPACE_SCHEMA_VERSION: u32 = 1;
const APP_STATE_SCHEMA_VERSION: u32 = 1;

id_type!(WorkspaceId);

/// A workspace file as older RAD versions wrote it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LegacyWorkspace {
    pub schema_version: u32,
    pub id: WorkspaceId,
    pub name: String,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub ui: UiState,
}

pub fn workspaces_dir(base: &Path) -> PathBuf {
    base.join("workspaces")
}

pub fn load_workspace(path: &Path) -> Result<LegacyWorkspace, LoadError> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(e) => return Err(LoadError::Io(e)),
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    let version = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| LoadError::Corrupt("missing schema_version".into()))?
        as u32;
    if version > WORKSPACE_SCHEMA_VERSION {
        return Err(LoadError::Unsupported {
            found: version,
            supported: WORKSPACE_SCHEMA_VERSION,
        });
    }
    let value = migrate(value, version)?;
    serde_json::from_value(value).map_err(|e| LoadError::Corrupt(e.to_string()))
}

fn migrate(value: serde_json::Value, version: u32) -> Result<serde_json::Value, LoadError> {
    match version {
        WORKSPACE_SCHEMA_VERSION => Ok(value),
        other => Err(LoadError::Corrupt(format!(
            "unknown schema_version {other}"
        ))),
    }
}

#[derive(Clone, Debug)]
pub struct WorkspaceEntry {
    pub name: String,
    pub path: PathBuf,
}

/// Lists readable workspace files. Unreadable files are reported separately and never rewritten.
pub fn list_workspaces(base: &Path) -> (Vec<WorkspaceEntry>, Vec<(PathBuf, LoadError)>) {
    let mut ok = Vec::new();
    let mut failed = Vec::new();
    let Ok(read_dir) = fs::read_dir(workspaces_dir(base)) else {
        return (ok, failed);
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let is_json = path.extension().is_some_and(|e| e == "json");
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if !is_json || hidden {
            continue;
        }
        match load_workspace(&path) {
            Ok(ws) => ok.push(WorkspaceEntry {
                name: ws.name,
                path,
            }),
            Err(e) => failed.push((path, e)),
        }
    }
    ok.sort_by_key(|e| e.name.to_lowercase());
    (ok, failed)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    pub schema_version: u32,
    #[serde(default)]
    pub last_workspace: Option<WorkspaceId>,
}

pub fn app_state_path(base: &Path) -> PathBuf {
    base.join("app-state.json")
}

pub fn load_app_state(base: &Path) -> AppState {
    fs::read(app_state_path(base))
        .ok()
        .and_then(|b| serde_json::from_slice::<AppState>(&b).ok())
        .filter(|s| s.schema_version <= APP_STATE_SCHEMA_VERSION)
        .unwrap_or(AppState {
            schema_version: APP_STATE_SCHEMA_VERSION,
            last_workspace: None,
        })
}

/// Builds the project store from the old workspace files, with notes for the user.
/// `None` when there is nothing to move. The old files are never changed.
pub fn migrate_workspaces(base: &Path) -> Option<(ProjectStore, Vec<String>)> {
    let (entries, failed) = list_workspaces(base);
    if entries.is_empty() && failed.is_empty() {
        return None;
    }
    let unreadable = |path: &Path, e: &dyn std::fmt::Display| {
        format!(
            "Could not read {}: {e}. It was left unchanged.",
            crate::platform::tilde(path)
        )
    };
    let mut notes: Vec<String> = failed.iter().map(|(p, e)| unreadable(p, e)).collect();
    let mut workspaces = Vec::new();
    for entry in entries {
        match load_workspace(&entry.path) {
            Ok(ws) => workspaces.push(ws),
            Err(e) => notes.push(unreadable(&entry.path, &e)),
        }
    }
    // The last open workspace first (its copies are the main ones), then the others by name.
    workspaces.sort_by(|a, b| by_name(&a.name, &b.name));
    let last_id = load_app_state(base).last_workspace;
    let last = workspaces.iter().position(|w| Some(w.id) == last_id);
    if let Some(ix) = last {
        let ws = workspaces.remove(ix);
        workspaces.insert(0, ws);
    }

    let mut store = ProjectStore::default();
    let mut build_roots: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    let mut review_base = BTreeMap::new();
    for ws in workspaces.iter().skip(usize::from(last.is_some())) {
        review_base.extend(ws.ui.review_base.clone());
    }
    for ws in &workspaces {
        let group = store
            .new_group(&ws.name)
            .or_else(|| store.new_group("Unnamed"));
        for old in &ws.projects {
            if let Some(br) = &old.build_root_override {
                build_roots
                    .entry(old.root.clone())
                    .or_default()
                    .push(br.clone());
            }
            if let Some(main) = store.projects.iter_mut().find(|p| p.root == old.root) {
                for c in &old.launch_configs {
                    let known = main.launch_configs.iter().any(|m| {
                        m.id == c.id
                            || (m.name == c.name
                                && m.executable == c.executable
                                && m.args == c.args
                                && m.cwd == c.cwd
                                && m.env == c.env)
                    });
                    if !known {
                        main.launch_configs.push(c.clone());
                    }
                }
                continue;
            }
            store.projects.push(Project {
                id: old.id,
                name: old.name.clone(),
                root: old.root.clone(),
                build_root_override: None,
                launch_configs: old.launch_configs.clone(),
                group,
            });
            if let Some(ui) = ws.ui.projects.get(&old.id) {
                store.ui.projects.insert(old.id, ui.clone());
            }
        }
    }
    for p in &mut store.projects {
        let Some(roots) = build_roots.get(&p.root) else {
            continue;
        };
        p.build_root_override = roots.first().cloned();
        if roots.iter().any(|r| *r != roots[0]) {
            notes.push(format!(
                "{}: the old workspaces had different build roots; RAD kept {}.",
                p.name,
                crate::platform::tilde(&roots[0])
            ));
        }
    }
    if last.is_some() {
        let ws = &workspaces[0];
        let projects = std::mem::take(&mut store.ui.projects);
        store.ui = ws.ui.clone();
        store.ui.projects = projects;
        review_base.extend(ws.ui.review_base.clone());
        store.open = ws.projects.iter().map(|p| p.id).collect();
    }
    store.ui.review_base = review_base;
    store.sanitize();
    Some((store, notes))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Map, Value, json};
    use uuid::Uuid;

    use super::*;
    use crate::projects::model::{ProjectId, ViewKind};
    use crate::projects::persistence::write_atomic;

    #[test]
    fn newer_schema_is_rejected_and_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspaces/future.json");
        let content = br#"{"schema_version": 99, "id": "x", "name": "future"}"#;
        write_atomic(&path, content).unwrap();
        match load_workspace(&path) {
            Err(LoadError::Unsupported { found: 99, .. }) => {}
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read(&path).unwrap(), content);
        let (list, failed) = list_workspaces(dir.path());
        assert!(list.is_empty());
        assert_eq!(failed.len(), 1);
    }

    #[test]
    fn corrupt_and_missing_files_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspaces/bad.json");
        write_atomic(&path, b"{ not json").unwrap();
        assert!(matches!(load_workspace(&path), Err(LoadError::Corrupt(_))));
        assert!(matches!(
            load_workspace(&dir.path().join("nope.json")),
            Err(LoadError::Missing)
        ));
    }

    #[test]
    fn app_state_defaults_when_missing_or_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, None);
        let id = WorkspaceId::new();
        let state = format!(r#"{{"schema_version":1,"last_workspace":"{id}"}}"#);
        write_atomic(&app_state_path(dir.path()), state.as_bytes()).unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, Some(id));
        write_atomic(&app_state_path(dir.path()), br#"{"schema_version": 7}"#).unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, None);
    }

    fn uuid() -> String {
        Uuid::new_v4().to_string()
    }

    fn pid(id: &str) -> ProjectId {
        ProjectId(Uuid::parse_str(id).unwrap())
    }

    fn tabs(id: &str, dir: &str) -> Value {
        let mut m = Map::new();
        m.insert(id.into(), json!({ "expanded_dirs": [dir] }));
        Value::Object(m)
    }

    fn write_ws(base: &Path, id: &str, name: &str, projects: Value, ui: Value) {
        let dir = base.join("workspaces");
        fs::create_dir_all(&dir).unwrap();
        let ws =
            json!({ "schema_version": 1, "id": id, "name": name, "projects": projects, "ui": ui });
        fs::write(dir.join(format!("{id}.json")), ws.to_string()).unwrap();
    }

    fn write_last(base: &Path, id: &str) {
        let state = json!({ "schema_version": 1, "last_workspace": id });
        fs::write(base.join("app-state.json"), state.to_string()).unwrap();
    }

    #[test]
    fn each_workspace_becomes_a_group_and_the_last_one_is_open() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path();
        let (work, exp) = (uuid(), uuid());
        let (rad, pet, notes) = (uuid(), uuid(), uuid());
        let mut ui =
            json!({ "selected_project": pet, "active_view": "review", "sidebar_width": 300.0 });
        ui["projects"] = tabs(&rad, "src");
        write_ws(
            b,
            &work,
            "Work",
            json!([
                { "id": rad, "name": "rad", "root": "/p/rad",
                  "launch_configs": [{ "id": uuid(), "name": "Claude", "executable": "claude" }] },
                { "id": pet, "name": "pet", "root": "/p/pet" }
            ]),
            ui,
        );
        write_ws(
            b,
            &exp,
            "Experiments",
            json!([{ "id": notes, "name": "notes", "root": "/p/notes" }]),
            json!({}),
        );
        write_last(b, &work);

        let (s, out) = migrate_workspaces(b).unwrap();
        assert!(out.is_empty(), "{out:?}");
        let group_of = |id: &str| {
            let g = s.project(pid(id)).and_then(|p| p.group)?;
            s.group(g).map(|g| g.name.clone())
        };
        assert_eq!(group_of(&rad).as_deref(), Some("Work"));
        assert_eq!(group_of(&pet).as_deref(), Some("Work"));
        assert_eq!(group_of(&notes).as_deref(), Some("Experiments"));
        assert_eq!(s.groups.len(), 2);
        assert_eq!(s.open, vec![pid(&rad), pid(&pet)]);
        assert_eq!(s.ui.selected_project, Some(pid(&pet)));
        assert_eq!(s.ui.active_view, ViewKind::Review);
        assert_eq!(s.ui.sidebar_width, 300.0);
        assert_eq!(
            s.project(pid(&rad)).unwrap().launch_configs[0].name,
            "Claude"
        );
        assert_eq!(
            s.ui.projects[&pid(&rad)].expanded_dirs,
            vec![PathBuf::from("src")]
        );
    }

    #[test]
    fn a_folder_in_two_workspaces_becomes_one_project() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path();
        let (work, alpha, beta) = (uuid(), uuid(), uuid());
        let (r1, r2, r3) = (uuid(), uuid(), uuid());
        let claude = uuid();
        write_ws(
            b,
            &work,
            "Work",
            json!([{ "id": r1, "name": "rad", "root": "/p/rad",
                     "launch_configs": [{ "id": claude, "name": "Claude", "executable": "claude" }] }]),
            json!({ "projects": tabs(&r1, "T1") }),
        );
        write_ws(
            b,
            &alpha,
            "Alpha",
            json!([{ "id": r2, "name": "rad", "root": "/p/rad", "build_root_override": "/p/rad/a",
                     "launch_configs": [
                         { "id": uuid(), "name": "Claude", "executable": "claude" },
                         { "id": uuid(), "name": "Shell", "executable": "zsh" }
                     ] }]),
            json!({ "projects": tabs(&r2, "T2") }),
        );
        write_ws(
            b,
            &beta,
            "Beta",
            json!([{ "id": r3, "name": "rad", "root": "/p/rad", "build_root_override": "/p/rad/b" }]),
            json!({}),
        );
        write_last(b, &work);

        let (s, out) = migrate_workspaces(b).unwrap();
        assert_eq!(s.projects.len(), 1);
        let p = &s.projects[0];
        assert_eq!(p.id, pid(&r1));
        assert_eq!(s.group(p.group.unwrap()).unwrap().name, "Work");
        let names: Vec<&str> = p.launch_configs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Claude", "Shell"]);
        assert_eq!(p.launch_configs[0].id.to_string(), claude);
        assert_eq!(p.build_root_override, Some(PathBuf::from("/p/rad/a")));
        assert_eq!(s.ui.projects.len(), 1);
        assert_eq!(
            s.ui.projects[&pid(&r1)].expanded_dirs,
            vec![PathBuf::from("T1")]
        );
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("rad"), "{out:?}");
    }

    #[test]
    fn saved_commands_that_differ_in_folder_or_environment_are_both_kept() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path();
        let (work, other) = (uuid(), uuid());
        write_ws(
            b,
            &work,
            "Work",
            json!([{ "id": uuid(), "name": "rad", "root": "/p/rad",
                     "launch_configs": [{ "id": uuid(), "name": "Claude", "executable": "claude" }] }]),
            json!({}),
        );
        write_ws(
            b,
            &other,
            "Other",
            json!([{ "id": uuid(), "name": "rad", "root": "/p/rad",
                     "launch_configs": [
                         { "id": uuid(), "name": "Claude", "executable": "claude", "cwd": "sub" },
                         { "id": uuid(), "name": "Claude", "executable": "claude", "env": { "A": "1" } }
                     ] }]),
            json!({}),
        );
        write_last(b, &work);
        let (s, _) = migrate_workspaces(b).unwrap();
        assert_eq!(s.projects[0].launch_configs.len(), 3);
    }

    #[test]
    fn unreadable_workspace_files_are_skipped_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path();
        write_ws(
            b,
            &uuid(),
            "Good",
            json!([{ "id": uuid(), "name": "g", "root": "/p/g" }]),
            json!({}),
        );
        fs::write(b.join("workspaces/bad.json"), "{ x").unwrap();
        fs::write(
            b.join("workspaces/future.json"),
            r#"{"schema_version": 99, "id": "x", "name": "f"}"#,
        )
        .unwrap();

        let (s, out) = migrate_workspaces(b).unwrap();
        assert_eq!(s.projects.len(), 1);
        assert!(s.open.is_empty(), "no last workspace: nothing is open");
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(fs::read(b.join("workspaces/bad.json")).unwrap(), b"{ x");
    }

    #[test]
    fn nothing_to_move_without_workspace_files() {
        let dir = tempfile::tempdir().unwrap();
        assert!(migrate_workspaces(dir.path()).is_none());
        fs::create_dir_all(dir.path().join("workspaces")).unwrap();
        assert!(migrate_workspaces(dir.path()).is_none());
    }
}
