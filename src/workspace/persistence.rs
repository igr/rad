use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::model::{WORKSPACE_SCHEMA_VERSION, Workspace, WorkspaceId};

pub const APP_STATE_SCHEMA_VERSION: u32 = 1;

/// Where RAD keeps its config and workspaces: `RAD_CONFIG_DIR`, else `RAD_DATA_DIR` (one folder
/// for everything, so test runs never touch the user's config), else `~/.config/rad`.
pub fn config_dir() -> PathBuf {
    config_dir_from(
        std::env::var_os("RAD_CONFIG_DIR").map(PathBuf::from),
        std::env::var_os("RAD_DATA_DIR").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn config_dir_from(
    config: Option<PathBuf>,
    data: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    config.or(data).unwrap_or_else(|| {
        home.unwrap_or_else(|| PathBuf::from("/tmp"))
            .join(".config/rad")
    })
}

/// Copies workspaces and the last-workspace state from the old folder, once. The old files stay.
/// Returns a note for each file that could not be copied.
pub fn copy_legacy(old: &Path, new: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    if old == new {
        return notes;
    }
    let mut copy = |from: &Path, to: &Path| {
        let result = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::copy(from, to));
        if let Err(e) = result {
            notes.push(format!(
                "Could not copy {} to {}: {e}",
                crate::platform::tilde(from),
                crate::platform::tilde(to)
            ));
        }
    };
    if !workspaces_dir(new).exists()
        && let Ok(entries) = fs::read_dir(workspaces_dir(old))
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json") {
                copy(&path, &workspaces_dir(new).join(entry.file_name()));
            }
        }
    }
    if !app_state_path(new).exists() && app_state_path(old).exists() {
        copy(&app_state_path(old), &app_state_path(new));
    }
    notes
}

/// Where RAD keeps logs and language-server caches. `RAD_DATA_DIR` overrides the macOS default.
pub fn data_dir() -> PathBuf {
    data_dir_from(
        std::env::var_os("RAD_DATA_DIR").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn data_dir_from(data: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    data.unwrap_or_else(|| {
        home.unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("Library/Application Support/RAD")
    })
}

#[derive(Debug)]
pub enum LoadError {
    Missing,
    Io(io::Error),
    Corrupt(String),
    Unsupported { found: u32, supported: u32 },
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Missing => write!(f, "file does not exist"),
            LoadError::Io(e) => write!(f, "cannot read file: {e}"),
            LoadError::Corrupt(e) => write!(f, "file is not valid workspace data: {e}"),
            LoadError::Unsupported { found, supported } => write!(
                f,
                "workspace format version {found} is newer than this RAD supports ({supported})"
            ),
        }
    }
}

impl std::error::Error for LoadError {}

/// Writes `bytes` to `path` so that readers see either the old or the new content, never a mix.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?
        .to_string_lossy();
    let tmp = dir.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        if let Ok(dir_file) = File::open(dir) {
            let _ = dir_file.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn workspaces_dir(base: &Path) -> PathBuf {
    base.join("workspaces")
}

pub fn workspace_path(base: &Path, id: WorkspaceId) -> PathBuf {
    workspaces_dir(base).join(format!("{id}.json"))
}

pub fn save_workspace(base: &Path, workspace: &Workspace) -> io::Result<PathBuf> {
    let path = workspace_path(base, workspace.id);
    let json = serde_json::to_vec_pretty(workspace).map_err(io::Error::other)?;
    write_atomic(&path, &json)?;
    Ok(path)
}

pub fn load_workspace(path: &Path) -> Result<Workspace, LoadError> {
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
    pub id: WorkspaceId,
    pub name: String,
    pub path: PathBuf,
}

/// Lists readable workspaces. Unreadable files are reported separately and never rewritten.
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
                id: ws.id,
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

/// Saves app state unless the existing file was written by a newer RAD (then it is left alone).
pub fn save_app_state(base: &Path, state: &AppState) -> io::Result<()> {
    let path = app_state_path(base);
    if let Ok(bytes) = fs::read(&path)
        && let Ok(existing) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && existing
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .is_some_and(|v| v > APP_STATE_SCHEMA_VERSION as u64)
    {
        return Ok(());
    }
    let json = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::model::{LaunchConfig, ProjectUi, SavedDocument, ViewKind};

    fn sample() -> Workspace {
        let mut ws = Workspace::new("Sample ✓");
        let p = ws.add_project(PathBuf::from("/tmp/with space/proj"));
        ws.project_mut(p)
            .unwrap()
            .launch_configs
            .push(LaunchConfig::new(
                "Claude",
                "claude",
                vec!["--verbose".into()],
            ));
        ws.ui.active_view = ViewKind::Review;
        ws.ui.projects.insert(
            p,
            ProjectUi {
                open_documents: vec![SavedDocument {
                    uri: "file:///tmp/with%20space/proj/A.java".into(),
                    cursor_offset: 42,
                    scroll_y: 120.5,
                }],
                active_document: Some(0),
                expanded_dirs: vec![PathBuf::from("src")],
            },
        );
        ws
    }

    #[test]
    fn config_dir_prefers_overrides() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            config_dir_from(p("/c"), p("/d"), p("/h")),
            PathBuf::from("/c")
        );
        assert_eq!(config_dir_from(None, p("/d"), p("/h")), PathBuf::from("/d"));
        assert_eq!(
            config_dir_from(None, None, p("/h")),
            PathBuf::from("/h/.config/rad")
        );
    }

    #[test]
    fn data_dir_prefers_the_override() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(data_dir_from(p("/d"), p("/h")), PathBuf::from("/d"));
        assert_eq!(
            data_dir_from(None, p("/h")),
            PathBuf::from("/h/Library/Application Support/RAD")
        );
    }

    #[test]
    fn legacy_files_are_copied_once() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        fs::create_dir_all(old.join("workspaces")).unwrap();
        fs::write(old.join("workspaces/a.json"), "{\"a\":1}").unwrap();
        fs::write(old.join("app-state.json"), "{\"s\":1}").unwrap();

        assert!(copy_legacy(&old, &new).is_empty());
        assert_eq!(
            fs::read(new.join("workspaces/a.json")).unwrap(),
            b"{\"a\":1}"
        );
        assert_eq!(fs::read(new.join("app-state.json")).unwrap(), b"{\"s\":1}");
        assert!(old.join("workspaces/a.json").exists());

        fs::write(new.join("workspaces/a.json"), "edited").unwrap();
        copy_legacy(&old, &new);
        assert_eq!(fs::read(new.join("workspaces/a.json")).unwrap(), b"edited");

        assert!(copy_legacy(&old, &old).is_empty());
        assert_eq!(
            fs::read(old.join("workspaces/a.json")).unwrap(),
            b"{\"a\":1}"
        );
    }

    #[test]
    fn workspace_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let ws = sample();
        let path = save_workspace(dir.path(), &ws).unwrap();
        assert_eq!(load_workspace(&path).unwrap(), ws);
        let (list, failed) = list_workspaces(dir.path());
        assert!(failed.is_empty());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, ws.id);
    }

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
    fn failed_atomic_write_keeps_previous_content() {
        let dir = tempfile::tempdir().unwrap();
        let ws = sample();
        let path = save_workspace(dir.path(), &ws).unwrap();
        // A leftover temp file from an interrupted write must not affect loading or listing.
        fs::write(
            dir.path().join("workspaces/.partial.json.tmp-1-1"),
            b"{ trunc",
        )
        .unwrap();
        assert_eq!(load_workspace(&path).unwrap(), ws);
        assert_eq!(list_workspaces(dir.path()).0.len(), 1);
        // Writing into a path whose parent is a file fails and leaves the original intact.
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"file").unwrap();
        assert!(write_atomic(&blocker.join("x.json"), b"{}").is_err());
        assert_eq!(load_workspace(&path).unwrap(), ws);
    }

    #[test]
    fn newer_app_state_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let future = br#"{"schema_version": 99, "last_workspace": null, "new_field": 1}"#;
        write_atomic(&app_state_path(dir.path()), future).unwrap();
        let state = AppState {
            schema_version: APP_STATE_SCHEMA_VERSION,
            last_workspace: Some(WorkspaceId::new()),
        };
        save_app_state(dir.path(), &state).unwrap();
        assert_eq!(fs::read(app_state_path(dir.path())).unwrap(), future);
    }

    #[test]
    fn app_state_defaults_when_missing_or_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, None);
        let id = WorkspaceId::new();
        save_app_state(
            dir.path(),
            &AppState {
                schema_version: APP_STATE_SCHEMA_VERSION,
                last_workspace: Some(id),
            },
        )
        .unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, Some(id));
        write_atomic(&app_state_path(dir.path()), br#"{"schema_version": 7}"#).unwrap();
        assert_eq!(load_app_state(dir.path()).last_workspace, None);
    }
}
