//! `projects.json`: the projects, the groups, the open projects and the UI state.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::legacy::{app_state_path, workspaces_dir};
use super::model::{PROJECTS_SCHEMA_VERSION, ProjectStore};

/// Where RAD keeps its config and the project list: `RAD_CONFIG_DIR`, else `RAD_DATA_DIR` (one folder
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

/// Copies the old workspace files and app state from the old folder, once (they are moved into
/// `projects.json` later). The old files stay.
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
            LoadError::Corrupt(e) => write!(f, "file is not valid project data: {e}"),
            LoadError::Unsupported { found, supported } => write!(
                f,
                "format version {found} is newer than this RAD supports ({supported})"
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

pub fn projects_path(base: &Path) -> PathBuf {
    base.join("projects.json")
}

/// Reads `projects.json`. The result has no ids that name nothing (see `ProjectStore::sanitize`).
pub fn load_projects(base: &Path) -> Result<ProjectStore, LoadError> {
    let bytes = match fs::read(projects_path(base)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(e) => return Err(LoadError::Io(e)),
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    let version = schema_version(&value)
        .ok_or_else(|| LoadError::Corrupt("missing schema_version".into()))?;
    if version > PROJECTS_SCHEMA_VERSION {
        return Err(LoadError::Unsupported {
            found: version,
            supported: PROJECTS_SCHEMA_VERSION,
        });
    }
    let mut store: ProjectStore =
        serde_json::from_value(value).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    store.sanitize();
    Ok(store)
}

fn schema_version(value: &serde_json::Value) -> Option<u32> {
    let v = value.get("schema_version")?.as_u64()?;
    Some(u32::try_from(v).unwrap_or(u32::MAX))
}

/// Writes `projects.json`, unless the file on disk is one this RAD cannot read: then it fails
/// and the file stays as it is.
pub fn save_projects(base: &Path, store: &ProjectStore) -> io::Result<()> {
    let path = projects_path(base);
    if let Ok(bytes) = fs::read(&path) {
        let readable = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| schema_version(&v))
            .is_some_and(|v| v <= PROJECTS_SCHEMA_VERSION);
        if !readable {
            return Err(io::Error::other(format!(
                "{} is not a project list this RAD can read; it was left unchanged",
                crate::platform::tilde(&path)
            )));
        }
    }
    let json = serde_json::to_vec_pretty(store).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::model::{LaunchConfig, ProjectId, ProjectUi};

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
    fn failed_atomic_write_keeps_previous_content() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ProjectStore::default();
        s.add_project("/tmp/a".into(), None);
        save_projects(dir.path(), &s).unwrap();
        // A leftover temp file from an interrupted write must not affect loading.
        fs::write(dir.path().join(".projects.json.tmp-1-1"), b"{ trunc").unwrap();
        assert_eq!(load_projects(dir.path()).unwrap(), s);
        // Writing into a path whose parent is a file fails and leaves the original intact.
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"file").unwrap();
        assert!(write_atomic(&blocker.join("x.json"), b"{}").is_err());
        assert_eq!(load_projects(dir.path()).unwrap(), s);
    }

    #[test]
    fn projects_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ProjectStore::default();
        let g = s.new_group("Work").unwrap();
        let a = s.add_project("/tmp/with space/a".into(), Some(g));
        s.add_project("/tmp/b".into(), None);
        s.project_mut(a)
            .unwrap()
            .launch_configs
            .push(LaunchConfig::new(
                "Claude",
                "claude",
                vec!["--verbose".into()],
            ));
        s.open_project(a);
        s.ui.sidebar_width = 300.0;
        s.ui.projects.insert(
            a,
            ProjectUi {
                expanded_dirs: vec!["src".into()],
                ..ProjectUi::default()
            },
        );
        save_projects(dir.path(), &s).unwrap();
        assert_eq!(load_projects(dir.path()).unwrap(), s);
    }

    #[test]
    fn unreadable_projects_file_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [
            &b"{ not json"[..],
            br#"{"schema_version": 99, "projects": []}"#,
        ] {
            fs::write(projects_path(dir.path()), bad).unwrap();
            assert!(matches!(
                load_projects(dir.path()),
                Err(LoadError::Corrupt(_) | LoadError::Unsupported { .. })
            ));
            assert!(save_projects(dir.path(), &ProjectStore::default()).is_err());
            assert_eq!(fs::read(projects_path(dir.path())).unwrap(), bad);
        }
    }

    #[test]
    fn load_sanitizes_stale_ids() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(load_projects(dir.path()), Err(LoadError::Missing)));
        let ghost = ProjectId::new();
        fs::write(
            projects_path(dir.path()),
            format!(
                r#"{{"schema_version":1,"open":["{ghost}"],"ui":{{"selected_project":"{ghost}"}}}}"#
            ),
        )
        .unwrap();
        let s = load_projects(dir.path()).unwrap();
        assert!(s.open.is_empty());
        assert_eq!(s.ui.selected_project, None);
    }
}
