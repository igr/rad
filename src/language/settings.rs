//! User-configurable language server commands, stored next to workspace metadata.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::platform;
use crate::workspace::persistence::write_atomic;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerCommand {
    /// Executable path or name looked up in the login shell's PATH.
    #[serde(default)]
    pub command: String,
    /// Extra arguments. VCR adds the arguments it needs (state directories, stdio) itself.
    #[serde(default)]
    pub args: Vec<String>,
    /// JDK used to run the server (sets JAVA_HOME). Independent of the project's JDK.
    #[serde(default)]
    pub java_home: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LanguageSettings {
    pub schema_version: u32,
    #[serde(default)]
    pub java: ServerCommand,
    #[serde(default)]
    pub kotlin: ServerCommand,
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            java: ServerCommand {
                command: "jdtls".into(),
                args: Vec::new(),
                java_home: None,
            },
            kotlin: ServerCommand {
                command: "kotlin-lsp".into(),
                args: Vec::new(),
                java_home: None,
            },
        }
    }
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("language-settings.json")
}

impl LanguageSettings {
    /// Loads settings, writing defaults when the file does not exist yet.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let path = settings_path(data_dir);
        match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(s) if s.schema_version <= 1 => (s, None),
                Ok(s) => (
                    Self::default(),
                    Some(format!(
                        "{} uses format {}, newer than supported; using defaults without changing it.",
                        path.display(),
                        s.schema_version
                    )),
                ),
                Err(e) => (
                    Self::default(),
                    Some(format!(
                        "{} is invalid ({e}); using defaults without changing it.",
                        path.display()
                    )),
                ),
            },
            Err(_) => {
                let s = Self::default();
                let _ = s.save(data_dir);
                (s, None)
            }
        }
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        write_atomic(&settings_path(data_dir), &json)
    }
}

/// Resolves a configured command to an executable path, or explains why it is missing.
pub fn resolve(cmd: &ServerCommand, dirs: &[PathBuf]) -> Result<PathBuf, String> {
    if cmd.command.trim().is_empty() {
        return Err("No command configured".into());
    }
    let expanded = if let Some(rest) = cmd.command.strip_prefix("~/") {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(rest).display().to_string())
            .unwrap_or_else(|| cmd.command.clone())
    } else {
        cmd.command.clone()
    };
    platform::find_executable(&expanded, dirs, Path::new("/"))
        .ok_or_else(|| format!("“{}” was not found", cmd.command))
}
