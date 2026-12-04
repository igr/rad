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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_home: Option<PathBuf>,
}

impl ServerCommand {
    fn named(command: &str) -> Self {
        Self {
            command: command.into(),
            ..Self::default()
        }
    }
}

/// A language without an entry in the file gets its server from `default()`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageSettings {
    pub java: ServerCommand,
    pub kotlin: ServerCommand,
    pub typescript: ServerCommand,
    pub rust: ServerCommand,
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
            java: ServerCommand::named("jdtls"),
            kotlin: ServerCommand::named("kotlin-lsp"),
            typescript: ServerCommand::named("tsc"),
            rust: ServerCommand::named("rust-analyzer"),
        }
    }
}

impl LanguageSettings {
    pub fn load(config_dir: &Path) -> (Self, Option<String>) {
        let (config, notes) = config::load(config_dir);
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
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let expanded = platform::expand_home(&cmd.command, home.as_deref());
    platform::find_executable(&expanded, dirs, Path::new("/")).ok_or_else(|| {
        format!(
            "“{}” was not found",
            platform::tilde(Path::new(&cmd.command))
        )
    })
}
