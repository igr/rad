//! User-configurable language server commands: the `language_servers` section of `config.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;
use crate::platform;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerCommand {
    /// Executable path or name looked up in the login shell's PATH.
    #[serde(default)]
    pub command: String,
    /// Extra arguments. RAD adds the arguments it needs (state directories, stdio) itself.
    #[serde(default)]
    pub args: Vec<String>,
    /// JDK used to run the server (sets JAVA_HOME). Independent of the project's JDK.
    #[serde(default)]
    pub java_home: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LanguageSettings {
    #[serde(default)]
    pub java: ServerCommand,
    #[serde(default)]
    pub kotlin: ServerCommand,
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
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

pub fn settings_path(config_dir: &Path) -> PathBuf {
    config::config_path(config_dir)
}

impl LanguageSettings {
    pub fn load(config_dir: &Path) -> (Self, Option<String>) {
        let (config, notes) = config::load(config_dir, config_dir);
        (
            config.language_servers,
            notes.file.or(notes.language_servers),
        )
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
    platform::find_executable(&expanded, dirs, Path::new("/")).ok_or_else(|| {
        format!(
            "“{}” was not found",
            platform::tilde(Path::new(&cmd.command))
        )
    })
}
