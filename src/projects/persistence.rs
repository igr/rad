//! `projects.json`: the projects, the groups, the windows and the per-project state.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
/// A link to the file stays a link (the file it points to is written), and the file keeps its
/// permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let real = fs::canonicalize(path);
    let path = real.as_deref().unwrap_or(path);
    let permissions = fs::metadata(path).ok().map(|m| m.permissions());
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
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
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

/// Reads `projects.json`; a format 1 file becomes format 2. The result has no ids that name
/// nothing (see `ProjectStore::sanitize`).
pub fn load_projects(base: &Path) -> Result<ProjectStore, LoadError> {
    let bytes = match fs::read(projects_path(base)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(e) => return Err(LoadError::Io(e)),
    };
    let mut value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    let version = schema_version(&value)
        .ok_or_else(|| LoadError::Corrupt("missing schema_version".into()))?;
    if version > PROJECTS_SCHEMA_VERSION {
        return Err(LoadError::Unsupported {
            found: version,
            supported: PROJECTS_SCHEMA_VERSION,
        });
    }
    if version < 2 {
        migrate_v1(&mut value);
    }
    let mut store: ProjectStore =
        serde_json::from_value(value).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    store.sanitize();
    Ok(store)
}

/// Turns a format 1 file into format 2: its `open` and `ui` become the first window, and
/// `ui.projects` and `ui.review_base` move to the top as `project_ui` and `review_base`.
fn migrate_v1(value: &mut serde_json::Value) {
    let Some(map) = value.as_object_mut() else {
        return;
    };
    let open = map.remove("open").unwrap_or_else(|| serde_json::json!([]));
    let mut ui = map.remove("ui").unwrap_or_else(|| serde_json::json!({}));
    if let Some(ui) = ui.as_object_mut() {
        if let Some(projects) = ui.remove("projects") {
            map.insert("project_ui".into(), projects);
        }
        if let Some(base) = ui.remove("review_base") {
            map.insert("review_base".into(), base);
        }
    }
    map.insert(
        "windows".into(),
        serde_json::json!([{ "open": open, "ui": ui }]),
    );
    map.insert("schema_version".into(), PROJECTS_SCHEMA_VERSION.into());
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
    use crate::projects::model::{ProjectId, ProjectUi, SavedBounds, ViewKind, WindowState};

    #[test]
    fn write_atomic_writes_through_a_link_and_keeps_the_mode() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles").join("config.json");
        fs::create_dir_all(real.parent().unwrap()).unwrap();
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path().join("config.json");
        symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&real).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o600
        );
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
        let b = s.add_project("/tmp/b".into(), None);
        s.add_window(WindowState::default());
        s.add_window(WindowState::default());
        s.open_project(0, a);
        s.open_project(1, b);
        s.windows[0].ui.sidebar_width = 300.0;
        s.windows[0].views.insert(b, ViewKind::Terminal);
        s.windows[1].bounds = Some(SavedBounds {
            display: Some(uuid::Uuid::new_v4()),
            x: 120.0,
            y: 80.0,
            width: 1280.0,
            height: 820.0,
        });
        s.project_ui.insert(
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
    fn a_format_1_file_becomes_the_first_window() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (ProjectId::new(), ProjectId::new());
        fs::write(
            projects_path(dir.path()),
            format!(
                r#"{{"schema_version":1,
                "projects":[{{"id":"{a}","name":"a","root":"/p/a"}},{{"id":"{b}","name":"b","root":"/p/b"}}],
                "open":["{a}","{b}"],
                "ui":{{"active_view":"review","selected_project":"{b}","sidebar_width":300.0,
                       "review_base":{{"/w":"develop"}},
                       "projects":{{"{a}":{{"expanded_dirs":["src"]}}}}}}}}"#
            ),
        )
        .unwrap();
        let s = load_projects(dir.path()).unwrap();
        assert_eq!(s.schema_version, 2);
        assert_eq!(s.windows.len(), 1);
        let w = &s.windows[0];
        assert_eq!(w.open, vec![a, b]);
        assert_eq!(w.ui.active_view, ViewKind::Review);
        assert_eq!(w.ui.selected_project, Some(b));
        assert_eq!(w.ui.sidebar_width, 300.0);
        assert!(w.views.is_empty());
        assert_eq!(w.bounds, None);
        assert_eq!(s.review_base[Path::new("/w")], "develop");
        assert_eq!(s.project_ui[&a].expanded_dirs, vec![PathBuf::from("src")]);
        save_projects(dir.path(), &s).unwrap();
        let text: serde_json::Value =
            serde_json::from_slice(&fs::read(projects_path(dir.path())).unwrap()).unwrap();
        assert!(text.get("windows").is_some(), "{text}");
        assert!(
            text.get("open").is_none() && text.get("ui").is_none(),
            "{text}"
        );
        assert_eq!(text["schema_version"], 2);
    }

    #[test]
    fn an_old_projects_file_with_saved_commands_loads_and_drops_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ProjectStore::default();
        let a = s.add_project("/tmp/a".into(), None);
        save_projects(dir.path(), &s).unwrap();
        // A saved command as an earlier RAD wrote it.
        let path = projects_path(dir.path());
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["projects"][0]["launch_configs"] = serde_json::json!([{
            "id": "6f2c1d0e-9c3a-4b8e-8a51-0d3b5c2a7e11",
            "name": "Claude",
            "executable": "claude"
        }]);
        std::fs::write(&path, value.to_string()).unwrap();
        let loaded = load_projects(dir.path()).unwrap();
        assert_eq!(loaded.project(a).map(|p| p.name.as_str()), Some("a"));
        save_projects(dir.path(), &loaded).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("launch_configs"), "{text}");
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
        assert_eq!(s.windows.len(), 1);
        assert!(s.windows[0].open.is_empty());
        assert_eq!(s.windows[0].ui.selected_project, None);
    }
}
