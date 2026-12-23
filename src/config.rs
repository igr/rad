//! `config.json` in the config folder: language servers, the theme, the code font and the
//! commit message command. Themes are JSON files: built-in ones, and more in `<config>/themes`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::{Hsla, rgba};
use gpui_libghostty::{TerminalColor, TerminalTheme};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::language::settings::LanguageSettings;
use crate::platform::tilde;
use crate::projects::persistence::write_atomic;
use crate::terminal::history::Agent;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppConfig {
    pub schema_version: u32,
    pub language_servers: LanguageSettings,
    /// The file name of the theme, without `.json`.
    pub theme: String,
    pub code_font: CodeFont,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<MessageCommand>,
    pub shell_commands: Vec<ShellCommand>,
    /// Browse's file tree: three top-level keys.
    #[serde(flatten)]
    pub tree: TreeOptions,
    /// Browse and Review draw each hex color, such as `#FFAE34`, on its own color.
    pub show_hex_colors: bool,
    /// Browse wraps long lines at the edge of the editor (View → Soft Wrap).
    pub soft_wrap: bool,
    /// Browse trims the spaces and tabs at the end of edited lines when it saves them.
    pub trim_edited_lines: bool,
    /// Each agent: shown or not, and its command.
    pub agents: Agents,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            language_servers: LanguageSettings::default(),
            theme: DEFAULT_THEME.into(),
            code_font: CodeFont::default(),
            commit_message: None,
            shell_commands: default_shell_commands(),
            tree: TreeOptions::default(),
            show_hex_colors: true,
            soft_wrap: false,
            trim_edited_lines: true,
            agents: Agents::default(),
        }
    }
}

/// The command that writes a commit message for Review's Generate button.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessageCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// The `commit_message` command of the current `config.json`.
pub struct CommitMessage(pub Option<MessageCommand>);

impl gpui_kit::Global for CommitMessage {}

/// A command the Terminal view starts in the login shell, after the built-in Terminal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShellCommand {
    pub name: String,
    /// What the shell runs, in the shell's own syntax.
    pub command: String,
    /// The name of an icon RAD ships (`assets/icons/<icon>.svg`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// The commands when `config.json` has no `shell_commands`: none. The agents are built in.
pub fn default_shell_commands() -> Vec<ShellCommand> {
    Vec::new()
}

/// The `shell_commands` of the current `config.json`.
pub struct ShellCommands(pub Vec<ShellCommand>);

impl gpui_kit::Global for ShellCommands {}

/// The settings of one agent, in `config.json` `agents`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentSettings {
    /// The Terminal view shows the agent's button, and its folder of past sessions.
    pub enabled: bool,
    /// What the login shell runs to start the agent; a resume adds its arguments after it.
    pub command: String,
}

impl AgentSettings {
    /// `command` without spaces around it; an empty one is the agent's own program.
    pub fn new(agent: Agent, enabled: bool, command: &str) -> Self {
        let command = command.trim();
        Self {
            enabled,
            command: if command.is_empty() {
                agent.program()
            } else {
                command
            }
            .into(),
        }
    }
}

/// The `agents` of the current `config.json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Agents {
    pub claude: AgentSettings,
    pub codex: AgentSettings,
    pub opencode: AgentSettings,
    pub antigravity: AgentSettings,
}

impl Default for Agents {
    fn default() -> Self {
        let on = |agent| AgentSettings::new(agent, true, "");
        Self {
            claude: on(Agent::Claude),
            codex: on(Agent::Codex),
            opencode: on(Agent::OpenCode),
            antigravity: on(Agent::Antigravity),
        }
    }
}

impl gpui_kit::Global for Agents {}

impl Agents {
    pub fn get(&self, agent: Agent) -> &AgentSettings {
        match agent {
            Agent::Claude => &self.claude,
            Agent::Codex => &self.codex,
            Agent::OpenCode => &self.opencode,
            Agent::Antigravity => &self.antigravity,
        }
    }

    pub fn get_mut(&mut self, agent: Agent) -> &mut AgentSettings {
        match agent {
            Agent::Claude => &mut self.claude,
            Agent::Codex => &mut self.codex,
            Agent::OpenCode => &mut self.opencode,
            Agent::Antigravity => &mut self.antigravity,
        }
    }

    /// The commands of the agents that are on. A `shell_commands` entry that runs one of them is
    /// not listed: the agent's own button runs it.
    pub fn built_in_commands(&self) -> Vec<&str> {
        Agent::ALL
            .into_iter()
            .map(|a| self.get(a))
            .filter(|s| s.enabled)
            .map(|s| s.command.as_str())
            .collect()
    }

    /// The agents that are on, in the order of `Agent::ALL`, each with the command that starts
    /// it: the New Session page shows a button for each.
    pub fn enabled_commands(&self) -> Vec<(Agent, ShellCommand)> {
        Agent::ALL
            .into_iter()
            .filter(|&a| self.get(a).enabled)
            .map(|a| (a, a.command(&self.get(a).command)))
            .collect()
    }
}

/// The agent settings in use; the defaults until a config is read.
pub fn agents(cx: &gpui_kit::App) -> Agents {
    cx.try_global::<Agents>().cloned().unwrap_or_default()
}

/// The key of `agent` in `agents`.
fn agent_key(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::OpenCode => "opencode",
        Agent::Antigravity => "antigravity",
    }
}

/// Reads `agents`: each agent and each of its settings on its own, so a mistake keeps the rest.
fn agents_from(value: Option<&Value>, notes: &mut Vec<String>) -> Agents {
    let mut agents = Agents::default();
    let section = match value {
        None | Some(Value::Null) => return agents,
        Some(Value::Object(section)) => section,
        Some(_) => {
            notes.push("config.json agents is not an object; using the defaults.".into());
            return agents;
        }
    };
    for agent in Agent::ALL {
        let key = agent_key(agent);
        let fields = match section.get(key) {
            None | Some(Value::Null) => continue,
            Some(Value::Object(fields)) => fields,
            Some(_) => {
                notes.push(format!(
                    "config.json agents.{key} is not an object; using the defaults."
                ));
                continue;
            }
        };
        let flag = |name: &str, default: bool, notes: &mut Vec<String>| match fields.get(name) {
            None | Some(Value::Null) => default,
            Some(Value::Bool(on)) => *on,
            Some(_) => {
                notes.push(format!(
                    "config.json agents.{key}.{name} is not true or false; using {default}."
                ));
                default
            }
        };
        let enabled = flag("enabled", true, notes);
        let command = match fields.get("command") {
            None | Some(Value::Null) => "",
            Some(Value::String(command)) => command.as_str(),
            Some(_) => {
                notes.push(format!(
                    "config.json agents.{key}.command is not text; using {}.",
                    agent.program()
                ));
                ""
            }
        };
        *agents.get_mut(agent) = AgentSettings::new(agent, enabled, command);
    }
    agents
}

/// Browse's file tree: compact rows, and whether it shows the build folders and hidden files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TreeOptions {
    /// A chain of folders that each hold only one folder shares one row (`src/main/java`).
    pub compact_folders: bool,
    /// The tree shows the build folders, such as `target` and `node_modules`.
    pub show_build_folders: bool,
    /// The tree shows the files and folders whose names start with a dot.
    pub show_hidden_files: bool,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            compact_folders: true,
            show_build_folders: true,
            show_hidden_files: true,
        }
    }
}

impl gpui_kit::Global for TreeOptions {}

/// The file tree options in use; the defaults until a config is read.
pub fn tree_options(cx: &gpui_kit::App) -> TreeOptions {
    cx.try_global::<TreeOptions>().copied().unwrap_or_default()
}

/// Whether Browse and Review draw each hex color on its own color.
pub struct ShowHexColors(pub bool);

impl gpui_kit::Global for ShowHexColors {}

/// Whether hex colors show; on until a config is read.
pub fn show_hex_colors(cx: &gpui_kit::App) -> bool {
    cx.try_global::<ShowHexColors>().is_none_or(|s| s.0)
}

/// Whether Browse wraps long lines at the edge of the editor.
pub struct SoftWrap(pub bool);

impl gpui_kit::Global for SoftWrap {}

/// Whether long lines wrap; off until a config is read.
pub fn soft_wrap(cx: &gpui_kit::App) -> bool {
    cx.try_global::<SoftWrap>().is_some_and(|s| s.0)
}

/// Whether Browse trims the spaces at the end of edited lines when it saves them.
pub struct TrimEditedLines(pub bool);

impl gpui_kit::Global for TrimEditedLines {}

/// Whether Browse trims edited lines; on until a config is read.
pub fn trim_edited_lines(cx: &gpui_kit::App) -> bool {
    cx.try_global::<TrimEditedLines>().is_none_or(|t| t.0)
}

pub const DEFAULT_THEME: &str = "default-light";

/// The themes that RAD ships, by file name.
pub const BUILT_IN_THEMES: [(&str, &str); 2] = [
    (
        "default-light",
        include_str!("../assets/themes/default-light.json"),
    ),
    (
        "default-dark",
        include_str!("../assets/themes/default-dark.json"),
    ),
];

const DEFAULT_CODE_FONT: &str = "Menlo";

/// The font of the Browse editor and the Review diff.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CodeFont {
    pub family: String,
    /// In pixels.
    pub size: f32,
}

impl Default for CodeFont {
    fn default() -> Self {
        Self {
            family: DEFAULT_CODE_FONT.into(),
            size: 13.,
        }
    }
}

impl gpui_kit::Global for CodeFont {}

/// The code font sizes that config.json and ⌘= ⌘- can give, in pixels.
const FONT_SIZES: std::ops::RangeInclusive<f32> = 6.0..=72.0;

/// ⌘= ⌘-: pixels added to the code font's size until RAD quits. ⌘0 sets it back to 0.
#[derive(Clone, Copy, Default)]
pub struct FontSizeChange(pub f32);

impl gpui_kit::Global for FontSizeChange {}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

/// Problems found in `config.json`, by where they apply.
#[derive(Debug, Default, PartialEq)]
pub struct Notes {
    /// The whole file was not used.
    pub file: Option<String>,
    pub language_servers: Option<String>,
    pub theme: Vec<String>,
    pub commit_message: Option<String>,
    pub shell_commands: Option<String>,
    pub tree: Vec<String>,
    pub editor: Vec<String>,
    /// The missing settings could not be written into the file.
    pub missing_settings: Option<String>,
    pub agents: Vec<String>,
}

impl Notes {
    pub fn all(&self) -> Vec<String> {
        let mut all: Vec<String> = self
            .file
            .iter()
            .chain(&self.language_servers)
            .chain(&self.commit_message)
            .chain(&self.shell_commands)
            .chain(&self.missing_settings)
            .cloned()
            .collect();
        all.extend(self.theme.iter().cloned());
        all.extend(self.tree.iter().cloned());
        all.extend(self.editor.iter().cloned());
        all.extend(self.agents.iter().cloned());
        all
    }
}

/// Reads `config.json`. A missing file is created with the defaults, and a missing setting is
/// added with the value in use. A file RAD cannot read gives the defaults and a note, and is never
/// changed.
pub fn load(dir: &Path) -> (AppConfig, Notes) {
    let path = config_path(dir);
    let unused = |text: String| {
        let notes = Notes {
            file: Some(text),
            ..Notes::default()
        };
        (AppConfig::default(), notes)
    };
    match fs::read(&path) {
        Ok(bytes) => match read_value(&bytes) {
            Ok(value) => {
                let (config, mut notes) = from_value(&value);
                notes.missing_settings = add_missing(&path, value, &config).err().map(|e| {
                    format!(
                        "Could not add the missing settings to {}: {e}",
                        tilde(&path)
                    )
                });
                (config, notes)
            }
            Err(e) => unused(format!(
                "{} {e}; using defaults without changing it.",
                tilde(&path)
            )),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let config = AppConfig::default();
            let file = serde_json::to_vec_pretty(&config)
                .map_err(io::Error::other)
                .and_then(|json| write_atomic(&path, &json))
                .err()
                .map(|e| format!("Could not write {}: {e}", tilde(&path)));
            let notes = Notes {
                file,
                ..Notes::default()
            };
            (config, notes)
        }
        Err(e) => unused(format!(
            "Could not read {}: {e}; using defaults.",
            tilde(&path)
        )),
    }
}

/// Adds the settings that the file lacks with the values in `config`, also keys missing inside
/// an object; the rest stays as written. Writes only when it added something, and never into a
/// read-only file: its owner keeps it as it is.
fn add_missing(path: &Path, mut file: Value, config: &AppConfig) -> io::Result<()> {
    if fs::metadata(path)?.permissions().readonly() {
        return Ok(());
    }
    let in_use = serde_json::to_value(config).map_err(io::Error::other)?;
    if add_keys(&mut file, &in_use) {
        let json = serde_json::to_vec_pretty(&file).map_err(io::Error::other)?;
        write_atomic(path, &json)?;
    }
    Ok(())
}

/// Adds the keys of `from` that `to` lacks, at the end, and goes into objects both have. Lists
/// and other values stay. True when a key was added.
fn add_keys(to: &mut Value, from: &Value) -> bool {
    let (Value::Object(to), Value::Object(from)) = (to, from) else {
        return false;
    };
    let mut added = false;
    for (key, value) in from {
        match to.get_mut(key) {
            Some(present) => added |= add_keys(present, value),
            None => {
                to.insert(key.clone(), value.clone());
                added = true;
            }
        }
    }
    added
}

/// Changes the `language_servers` section and returns it as saved. Only that section is
/// replaced; the rest of the file stays as written. Fails, without writing, when the file exists
/// but RAD cannot read it.
pub fn update_language_servers(
    dir: &Path,
    change: impl FnOnce(&mut LanguageSettings),
) -> io::Result<LanguageSettings> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    let mut servers: LanguageSettings = value
        .get("language_servers")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    change(&mut servers);
    value["language_servers"] = serde_json::to_value(&servers).map_err(io::Error::other)?;
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)?;
    Ok(servers)
}

/// The file as JSON for an update; the defaults when it is missing. A file RAD cannot read is an
/// error, so it is never overwritten.
fn current_value(path: &Path) -> io::Result<Value> {
    match fs::read(path) {
        Ok(bytes) => read_value(&bytes)
            .map_err(|e| io::Error::other(format!("{} {e}; it was not changed", tilde(path)))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            serde_json::to_value(AppConfig::default()).map_err(io::Error::other)
        }
        Err(e) => Err(e),
    }
}

/// A JSON object in a format this RAD supports.
fn read_value(bytes: &[u8]) -> Result<Value, String> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("is not valid JSON ({e})"))?;
    let version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(CONFIG_SCHEMA_VERSION as u64);
    if version > CONFIG_SCHEMA_VERSION as u64 {
        return Err(format!(
            "uses format {version}, newer than this RAD supports"
        ));
    }
    if !value.is_object() {
        return Err("is not a JSON object".into());
    }
    Ok(value)
}

/// Reads each section on its own: a mistake in one keeps the others.
fn from_value(value: &Value) -> (AppConfig, Notes) {
    let mut notes = Notes::default();
    let language_servers = match value.get("language_servers") {
        None => LanguageSettings::default(),
        Some(v) => serde_json::from_value(v.clone()).unwrap_or_else(|e| {
            notes.language_servers = Some(format!(
                "config.json language_servers is invalid ({e}); using the defaults."
            ));
            LanguageSettings::default()
        }),
    };
    let (theme, code_font) = theme_and_font_from(value, &mut notes.theme);
    let mut off = |reason: String| {
        notes.commit_message = Some(format!(
            "config.json commit_message is invalid ({reason}); Generate is off."
        ));
        None
    };
    let commit_message = match value.get("commit_message") {
        None | Some(Value::Null) => None,
        Some(v) => match serde_json::from_value::<MessageCommand>(v.clone()) {
            Ok(c) if !c.command.trim().is_empty() => Some(c),
            Ok(_) => off("the command is empty".into()),
            Err(e) => off(e.to_string()),
        },
    };
    let shell_commands = shell_commands_from(value.get("shell_commands"), &mut notes);
    let tree = TreeOptions {
        compact_folders: flag(value, "compact_folders", &mut notes.tree),
        show_build_folders: flag(value, "show_build_folders", &mut notes.tree),
        show_hidden_files: flag(value, "show_hidden_files", &mut notes.tree),
    };
    let show_hex_colors = flag(value, "show_hex_colors", &mut notes.editor);
    let soft_wrap = flag_or(value, "soft_wrap", false, &mut notes.editor);
    let trim_edited_lines = flag(value, "trim_edited_lines", &mut notes.editor);
    let agents = agents_from(value.get("agents"), &mut notes.agents);
    let config = AppConfig {
        schema_version: CONFIG_SCHEMA_VERSION,
        language_servers,
        theme,
        code_font,
        commit_message,
        shell_commands,
        tree,
        show_hex_colors,
        soft_wrap,
        trim_edited_lines,
        agents,
    };
    (config, notes)
}

/// A setting that is on or off: on when it is missing, and on with a note when it is not true
/// or false.
fn flag(value: &Value, key: &str, notes: &mut Vec<String>) -> bool {
    flag_or(value, key, true, notes)
}

/// The flag `key`, or `default` when it is not there or not true or false.
fn flag_or(value: &Value, key: &str, default: bool, notes: &mut Vec<String>) -> bool {
    match value.get(key) {
        None | Some(Value::Null) => default,
        Some(Value::Bool(on)) => *on,
        Some(_) => {
            notes.push(format!(
                "config.json {key} is not true or false; using {default}."
            ));
            default
        }
    }
}

/// The `shell_commands` list. An entry without a name or a command is left out with a note.
fn shell_commands_from(value: Option<&Value>, notes: &mut Notes) -> Vec<ShellCommand> {
    let entries = match value {
        None | Some(Value::Null) => return default_shell_commands(),
        Some(Value::Array(entries)) => entries,
        Some(_) => {
            notes.shell_commands =
                Some("config.json shell_commands is not a list; it is left out.".into());
            return default_shell_commands();
        }
    };
    let mut commands = Vec::new();
    for entry in entries {
        match serde_json::from_value::<ShellCommand>(entry.clone()) {
            Ok(c) if !c.name.trim().is_empty() && !c.command.trim().is_empty() => commands.push(c),
            _ => {
                notes.shell_commands = Some(
                    "config.json shell_commands: an entry needs a name and a command; it is left \
                     out."
                        .into(),
                )
            }
        }
    }
    commands
}

/// The theme name and the code font. An old `theme` object (with `appearance`, colors and
/// `code_font`) picks the default theme of its appearance and keeps its code font.
fn theme_and_font_from(value: &Value, notes: &mut Vec<String>) -> (String, CodeFont) {
    let mut old_font = None;
    let theme = match value.get("theme") {
        None | Some(Value::Null) => DEFAULT_THEME.into(),
        Some(Value::String(s)) => match theme_name(s) {
            Some(name) => name,
            None => {
                notes.push(format!(
                    "config.json theme: \"{s}\" is not a theme file name; using {DEFAULT_THEME}."
                ));
                DEFAULT_THEME.into()
            }
        },
        Some(Value::Object(old)) => {
            old_font = old.get("code_font");
            match old.get("appearance").and_then(Value::as_str) {
                Some("dark") => "default-dark".into(),
                _ => DEFAULT_THEME.into(),
            }
        }
        Some(other) => {
            notes.push(format!(
                "config.json theme: {other} is not a theme file name; using {DEFAULT_THEME}."
            ));
            DEFAULT_THEME.into()
        }
    };
    let font = match value.get("code_font").or(old_font) {
        None | Some(Value::Null) => CodeFont::default(),
        Some(Value::Object(f)) => code_font_from(f, notes),
        Some(other) => {
            notes.push(format!(
                "config.json code_font: {other} is not an object; using the defaults."
            ));
            CodeFont::default()
        }
    };
    (theme, font)
}

/// `name` without `.json`, when it is a plain file name.
fn theme_name(name: &str) -> Option<String> {
    let name = name.trim();
    let name = name.strip_suffix(".json").unwrap_or(name);
    let plain = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\']);
    plain.then(|| name.into())
}

fn code_font_from(f: &Map<String, Value>, notes: &mut Vec<String>) -> CodeFont {
    let mut font = CodeFont::default();
    match f.get("family") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if !s.trim().is_empty() => font.family = s.trim().into(),
        Some(other) => notes.push(format!(
            "config.json code_font.family: {other} is not a font name; using {}.",
            font.family
        )),
    }
    match f.get("size") {
        None | Some(Value::Null) => {}
        Some(v) => match v.as_f64().map(|s| s as f32) {
            Some(size) if FONT_SIZES.contains(&size) => font.size = size,
            _ => notes.push(format!(
                "config.json code_font.size: {v} is not a size from 6 to 72; using {}.",
                font.size
            )),
        },
    }
    font
}

/// Gives the code font to the kit's monospace font, which the Browse editor and the Review diff
/// use, with the size change of ⌘= ⌘-. GPUI cannot lay out text in a font that is not installed:
/// such a family uses Menlo and gives a note.
pub fn apply_code_font(font: &CodeFont, cx: &mut gpui_kit::App) -> Option<String> {
    use gpui_kit::component::{ActiveTheme as _, Theme};
    cx.set_global(font.clone());
    let (family, note) = if font.family == DEFAULT_CODE_FONT {
        (font.family.clone(), None)
    } else {
        family_to_use(&font.family, installed_fonts(cx))
    };
    let change = cx.try_global::<FontSizeChange>().map_or(0., |c| c.0);
    let size = gpui_kit::px((font.size + change).clamp(*FONT_SIZES.start(), *FONT_SIZES.end()));
    let theme = cx.theme();
    if theme.mono_font_family.as_ref() != family || theme.mono_font_size != size {
        Theme::update(cx, |t| {
            t.mono_font_family = family.into();
            t.mono_font_size = size;
        });
    }
    note
}

/// ⌘= and ⌘- (`by` 1 or -1) make the code font bigger or smaller; ⌘0 (`None`) gives it the size
/// from config.json again.
pub fn change_font_size(by: Option<f32>, cx: &mut gpui_kit::App) {
    let font = cx.try_global::<CodeFont>().cloned().unwrap_or_default();
    let change = match by {
        Some(by) => {
            let change = cx.try_global::<FontSizeChange>().map_or(0., |c| c.0);
            step_font_change(font.size, change, by)
        }
        None => 0.,
    };
    cx.set_global(FontSizeChange(change));
    apply_code_font(&font, cx);
}

/// The size change after a step `by`, kept so that `size` with the change stays from 6 to 72.
fn step_font_change(size: f32, change: f32, by: f32) -> f32 {
    (size + change + by).clamp(*FONT_SIZES.start(), *FONT_SIZES.end()) - size
}

/// The font families of this Mac, listed once: listing takes about 100 ms.
fn installed_fonts(cx: &gpui_kit::App) -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| cx.text_system().all_font_names())
}

/// `wanted` as it is installed (the case can differ); else Menlo and a note.
fn family_to_use(wanted: &str, installed: &[String]) -> (String, Option<String>) {
    match installed.iter().find(|n| n.eq_ignore_ascii_case(wanted)) {
        Some(name) => (name.clone(), None),
        None => (
            DEFAULT_CODE_FONT.into(),
            Some(format!(
                "config.json code_font.family: \"{wanted}\" is not installed; using \
                 {DEFAULT_CODE_FONT}. After you install a font, restart RAD."
            )),
        ),
    }
}

/// RAD's own colors, from the `rad` object of a theme file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub projects_background: Hsla,
    pub projects_active: Hsla,
    pub projects_open_mark: Hsla,
    /// The side panels: Browse files and outline, the Review list, the Terminal sessions.
    pub panel_background: Hsla,
    pub git_new: Hsla,
    pub git_modified: Hsla,
    pub git_conflict: Hsla,
    /// The badges of the Review Tree, and their text: a branch name, HEAD, and the base.
    pub branch_badge: Hsla,
    pub branch_badge_foreground: Hsla,
    pub head_badge: Hsla,
    pub head_badge_foreground: Hsla,
    pub base_badge: Hsla,
    pub base_badge_foreground: Hsla,
    /// The badge of a tag in the Review Tree, and its text.
    pub tag_badge: Hsla,
    pub tag_badge_foreground: Hsla,
}

const COLOR_KEYS: [&str; 15] = [
    "projects_background",
    "projects_active",
    "projects_open_mark",
    "panel_background",
    "git_new",
    "git_modified",
    "git_conflict",
    "branch_badge",
    "branch_badge_foreground",
    "head_badge",
    "head_badge_foreground",
    "base_badge",
    "base_badge_foreground",
    "tag_badge",
    "tag_badge_foreground",
];

pub fn themes_dir(dir: &Path) -> PathBuf {
    dir.join("themes")
}

/// The theme file names: the built-in ones, then the `.json` files in `<config>/themes`.
pub fn theme_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = BUILT_IN_THEMES.iter().map(|(n, _)| n.to_string()).collect();
    let mut own: Vec<String> = fs::read_dir(themes_dir(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let stem = path.file_stem()?.to_str()?;
            (path.extension()? == "json").then(|| stem.to_string())
        })
        .filter_map(|n| theme_name(&n))
        .filter(|n| !names.contains(n))
        .collect();
    own.sort();
    names.extend(own);
    names
}

/// A theme file: a theme of the UI kit, with RAD's colors in its `rad` object.
pub struct UiTheme {
    pub name: String,
    /// The file text, to see a change.
    pub source: String,
    pub kit: std::rc::Rc<gpui_kit::component::ThemeConfig>,
    pub colors: Colors,
    /// The terminal colors; `None`: Ghostty's own.
    pub terminal: Option<TerminalTheme>,
    /// The theme file names that the View → Theme menu lists.
    pub names: Vec<String>,
}

impl gpui_kit::Global for UiTheme {}

impl UiTheme {
    /// Reads `<config>/themes/<name>.json`, else the built-in theme `name`. A theme that is
    /// missing or cannot be read uses the default theme and gives a note.
    pub fn load(dir: &Path, name: &str) -> (Self, Vec<String>) {
        let names = theme_names(dir);
        let path = themes_dir(dir).join(format!("{name}.json"));
        let source = match fs::read_to_string(&path) {
            Ok(text) => Ok((text, tilde(&path))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => built_in(name)
                .map(|t| (t.to_string(), format!("the theme {name}")))
                .ok_or_else(|| {
                    format!(
                        "config.json theme: there is no theme \"{name}\" (no {}); using \
                         {DEFAULT_THEME}.",
                        tilde(&path)
                    )
                }),
            Err(e) => Err(format!(
                "Could not read {}: {e}; using {DEFAULT_THEME}.",
                tilde(&path)
            )),
        };
        let parsed = source.and_then(|(text, label)| {
            parse_theme(&text)
                .map(|(parsed, notes)| (text, parsed, notes))
                .map_err(|e| format!("{label} {e}; using {DEFAULT_THEME}."))
        });
        match parsed {
            Ok((source, parsed, notes)) => {
                let theme = Self::new(name, source, parsed, names);
                (theme, notes)
            }
            Err(note) => {
                let (mut theme, _) = Self::built_in(DEFAULT_THEME);
                theme.names = names;
                (theme, vec![note])
            }
        }
    }

    fn built_in(name: &str) -> (Self, Vec<String>) {
        let source = built_in(name).expect("a built-in theme");
        let (parsed, notes) = parse_theme(source).expect("built-in themes parse");
        (Self::new(name, source.into(), parsed, Vec::new()), notes)
    }

    fn new(name: &str, source: String, parsed: ParsedTheme, names: Vec<String>) -> Self {
        Self {
            name: name.into(),
            source,
            kit: std::rc::Rc::new(parsed.kit),
            colors: parsed.colors,
            terminal: parsed.terminal,
            names,
        }
    }
}

struct ParsedTheme {
    kit: gpui_kit::component::ThemeConfig,
    colors: Colors,
    terminal: Option<TerminalTheme>,
}

fn built_in(name: &str) -> Option<&'static str> {
    BUILT_IN_THEMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// The UI kit's theme, RAD's colors and the terminal colors. A missing or bad color uses the one
/// of the default theme of the same mode; a bad one gives a note.
fn parse_theme(text: &str) -> Result<(ParsedTheme, Vec<String>), String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("is not valid JSON ({e})"))?;
    if !value.is_object() {
        return Err("is not a JSON object".into());
    }
    let kit: gpui_kit::component::ThemeConfig =
        serde_json::from_value(value.clone()).map_err(|e| format!("is not a theme ({e})"))?;
    let defaults = if kit.mode.is_dark() {
        default_colors("default-dark")
    } else {
        default_colors(DEFAULT_THEME)
    };
    let mut notes = Vec::new();
    let rad = value.get("rad").and_then(Value::as_object);
    let mut color = |i: usize| {
        let key = COLOR_KEYS[i];
        match rad.and_then(|r| r.get(key)) {
            None | Some(Value::Null) => defaults[i],
            Some(v) => match v
                .as_str()
                .ok_or_else(|| format!("{v} is not a color"))
                .and_then(parse_color)
            {
                Ok(c) => c,
                Err(e) => {
                    notes.push(format!("Theme {}: rad.{key}: {e}", kit.name));
                    defaults[i]
                }
            },
        }
    };
    let colors = Colors {
        projects_background: color(0),
        projects_active: color(1),
        projects_open_mark: color(2),
        panel_background: color(3),
        git_new: color(4),
        git_modified: color(5),
        git_conflict: color(6),
        branch_badge: color(7),
        branch_badge_foreground: color(8),
        head_badge: color(9),
        head_badge_foreground: color(10),
        base_badge: color(11),
        base_badge_foreground: color(12),
        tag_badge: color(13),
        tag_badge_foreground: color(14),
    };
    let terminal = match rad.and_then(|r| r.get("terminal")) {
        None | Some(Value::Null) => None,
        Some(t) => terminal_colors(t)
            .map_err(|e| {
                notes.push(format!(
                    "Theme {}: rad.terminal: {e}; the terminal uses its own colors.",
                    kit.name
                ))
            })
            .ok(),
    };
    let parsed = ParsedTheme {
        kit,
        colors,
        terminal,
    };
    Ok((parsed, notes))
}

/// `background`, `foreground` and a `palette` of 16 colors, each `#rrggbb`.
fn terminal_colors(value: &Value) -> Result<TerminalTheme, String> {
    let color = |key: &str, v: Option<&Value>| {
        let s = v
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{key} is missing or not a color"))?;
        let [r, g, b] = parse_rgb(s).map_err(|e| format!("{key}: {e}"))?;
        Ok::<_, String>(TerminalColor::new(r, g, b))
    };
    let background = color("background", value.get("background"))?;
    let foreground = color("foreground", value.get("foreground"))?;
    let list = value
        .get("palette")
        .and_then(Value::as_array)
        .filter(|p| p.len() == 16)
        .ok_or("palette is not a list of 16 colors")?;
    let mut palette = [TerminalColor::new(0, 0, 0); 16];
    for (i, v) in list.iter().enumerate() {
        palette[i] = color(&format!("palette[{i}]"), Some(v))?;
    }
    Ok(TerminalTheme::new(background, foreground, palette))
}

/// The `rad` colors of a built-in theme.
fn default_colors(name: &str) -> [Hsla; 15] {
    let value: Value = serde_json::from_str(built_in(name).expect("a built-in theme"))
        .expect("built-in themes parse");
    COLOR_KEYS.map(|key| {
        let s = value["rad"][key]
            .as_str()
            .expect("built-in themes have every color");
        parse_color(s).expect("built-in colors are valid")
    })
}

/// The colors of the current theme.
pub fn colors(cx: &gpui_kit::App) -> Colors {
    cx.global::<UiTheme>().colors
}

/// Gives the theme to the UI kit: its colors, its syntax colors and its light or dark mode.
pub fn apply_theme(theme: &UiTheme, cx: &mut gpui_kit::App) {
    use gpui_kit::component::Theme;
    let kit = theme.kit.clone();
    Theme::update(cx, |t| t.apply_config(&kit));
}

/// Colors drawn over a selected row and a row under the mouse.
#[derive(Clone, Copy, Debug)]
pub struct RowColors {
    pub selected: Hsla,
    pub selected_border: Hsla,
    pub hover: Hsla,
}

/// The rows of every list: selection uses the kit's list selection (tinted, with a border), hover
/// a faint overlay of the text color.
pub fn row_colors(kit: &gpui_kit::component::ThemeColor) -> RowColors {
    RowColors {
        selected: kit.list_active,
        selected_border: kit.list_active_border,
        hover: kit.foreground.opacity(0.06),
    }
}

/// The rows of the Projects bar, which has its own background: the current project has
/// `projects_active`, without a border.
pub fn projects_row_colors(colors: &Colors) -> RowColors {
    RowColors {
        selected: colors.projects_active,
        selected_border: colors.projects_active,
        hover: colors.projects_active.opacity(0.5),
    }
}

/// Sets `theme` in `config.json` and keeps everything else as written. The code font of an old
/// `theme` object moves to `code_font`. Fails, without writing, when the file exists but RAD
/// cannot read it.
pub fn update_theme(dir: &Path, name: &str) -> io::Result<()> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    let old_font = value.get("theme").and_then(|t| t.get("code_font")).cloned();
    if let Some(font) = old_font
        && value.get("code_font").is_none()
    {
        value["code_font"] = font;
    }
    value["theme"] = Value::String(name.into());
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

/// Agent Settings: saves `agents` and keeps the rest of `config.json`.
pub fn update_agents(dir: &Path, agents: &Agents) -> io::Result<()> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    value["agents"] = serde_json::to_value(agents).map_err(io::Error::other)?;
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

/// Browse's Show popup and View → Compact Folders: saves the file tree options and keeps the
/// rest of `config.json`.
pub fn update_tree_options(dir: &Path, options: &TreeOptions) -> io::Result<()> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    value["compact_folders"] = options.compact_folders.into();
    value["show_build_folders"] = options.show_build_folders.into();
    value["show_hidden_files"] = options.show_hidden_files.into();
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

/// View → Show Hex Colors.
pub fn update_show_hex_colors(dir: &Path, on: bool) -> io::Result<()> {
    update_flag(dir, "show_hex_colors", on)
}

/// View → Soft Wrap.
pub fn update_soft_wrap(dir: &Path, on: bool) -> io::Result<()> {
    update_flag(dir, "soft_wrap", on)
}

/// Edit → Trim Trailing Spaces on Save.
pub fn update_trim_edited_lines(dir: &Path, on: bool) -> io::Result<()> {
    update_flag(dir, "trim_edited_lines", on)
}

/// Saves the setting `key` and keeps the rest of `config.json`.
fn update_flag(dir: &Path, key: &str, on: bool) -> io::Result<()> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    value[key] = on.into();
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

/// Parses an opaque `#rrggbb`.
fn parse_rgb(s: &str) -> Result<[u8; 3], String> {
    let hex = s
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("\"{s}\" is not a color; use #rrggbb"))?;
    let [_, r, g, b] = u32::from_str_radix(hex, 16)
        .map_err(|e| e.to_string())?
        .to_be_bytes();
    Ok([r, g, b])
}

/// Parses `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(s: &str) -> Result<Hsla, String> {
    let hex = s
        .strip_prefix('#')
        .filter(|h| matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("\"{s}\" is not a color; use #rrggbb or #rrggbbaa"))?;
    let value = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    Ok(rgba(if hex.len() == 6 {
        value << 8 | 0xff
    } else {
        value
    })
    .into())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write_theme(dir: &Path, name: &str, text: &str) {
        fs::create_dir_all(themes_dir(dir)).unwrap();
        fs::write(themes_dir(dir).join(format!("{name}.json")), text).unwrap();
    }

    #[test]
    fn a_font_size_step_stays_from_6_to_72() {
        assert_eq!(step_font_change(13., 0., 1.), 1.);
        assert_eq!(step_font_change(13., 2., -1.), 1.);
        // The size stops at the limits, and the first step back makes it smaller again.
        assert_eq!(step_font_change(13., 59., 1.), 59.);
        assert_eq!(step_font_change(13., 59., -1.), 58.);
        assert_eq!(step_font_change(7., -1., -1.), -1.);
        assert_eq!(step_font_change(7., -1., 1.), 0.);
    }

    fn built_in_colors(name: &str) -> Colors {
        let (theme, notes) = UiTheme::built_in(name);
        assert!(notes.is_empty(), "{notes:?}");
        theme.colors
    }

    #[test]
    fn missing_config_is_written_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        assert_eq!(config, AppConfig::default());
        let written = from_value(&read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap());
        assert_eq!(written, (AppConfig::default(), Notes::default()));
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(text.contains("\"theme\": \"default-light\""), "{text}");
        assert!(!text.contains("projects_active"), "{text}");
    }

    #[test]
    fn the_tree_settings_are_on_unless_the_file_says_false() {
        let all = |on| TreeOptions {
            compact_folders: on,
            show_build_folders: on,
            show_hidden_files: on,
        };
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).0.tree, all(true));
        let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        for key in ["compact_folders", "show_build_folders", "show_hidden_files"] {
            assert_eq!(written[key], true, "{key}");
        }
        let off = r#"{"compact_folders": false, "show_build_folders": false,
            "show_hidden_files": false}"#;
        fs::write(config_path(dir.path()), off).unwrap();
        assert_eq!(load(dir.path()).0.tree, all(false));
        // A wrong value: a note and true for that key; the other keys still apply.
        let wrong = r#"{"compact_folders": false, "show_hidden_files": "no",
            "theme": "default-dark"}"#;
        fs::write(config_path(dir.path()), wrong).unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(
            config.tree,
            TreeOptions {
                compact_folders: false,
                ..all(true)
            }
        );
        assert_eq!(config.theme, "default-dark");
        assert_eq!(
            notes.tree,
            ["config.json show_hidden_files is not true or false; using true."]
        );
        assert!(notes.all().contains(&notes.tree[0]));
    }

    #[test]
    fn trim_edited_lines_is_on_unless_the_file_says_false() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).0.trim_edited_lines);
        let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(written["trim_edited_lines"], true);
        fs::write(config_path(dir.path()), r#"{"trim_edited_lines": false}"#).unwrap();
        assert!(!load(dir.path()).0.trim_edited_lines);
        fs::write(config_path(dir.path()), r#"{"trim_edited_lines": "no"}"#).unwrap();
        let (config, notes) = load(dir.path());
        assert!(config.trim_edited_lines);
        assert_eq!(
            notes.editor,
            ["config.json trim_edited_lines is not true or false; using true."]
        );
        assert!(notes.all().contains(&notes.editor[0]));
    }

    #[test]
    fn hex_colors_show_unless_the_file_says_false() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path()).0.show_hex_colors);
        let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(written["show_hex_colors"], true);
        fs::write(config_path(dir.path()), r#"{"show_hex_colors": false}"#).unwrap();
        assert!(!load(dir.path()).0.show_hex_colors);
        fs::write(config_path(dir.path()), r#"{"show_hex_colors": 0}"#).unwrap();
        let (config, notes) = load(dir.path());
        assert!(config.show_hex_colors);
        assert_eq!(
            notes.editor,
            ["config.json show_hex_colors is not true or false; using true."]
        );
    }

    #[test]
    fn soft_wrap_is_off_unless_the_file_says_true() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!load(dir.path()).0.soft_wrap);
        let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(written["soft_wrap"], false);
        fs::write(config_path(dir.path()), r#"{"soft_wrap": true}"#).unwrap();
        assert!(load(dir.path()).0.soft_wrap);
        fs::write(config_path(dir.path()), r#"{"soft_wrap": "yes"}"#).unwrap();
        let (config, notes) = load(dir.path());
        assert!(!config.soft_wrap);
        assert_eq!(
            notes.editor,
            ["config.json soft_wrap is not true or false; using false."]
        );
        update_soft_wrap(dir.path(), true).unwrap();
        assert!(load(dir.path()).0.soft_wrap);
    }

    #[test]
    fn saving_the_tree_settings_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"{"theme": "default-dark", "shell_commands": []}"#;
        fs::write(config_path(dir.path()), file).unwrap();
        let options = TreeOptions {
            compact_folders: false,
            show_build_folders: false,
            show_hidden_files: true,
        };
        update_tree_options(dir.path(), &options).unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.tree, options);
        assert_eq!(config.theme, "default-dark");
        assert!(config.shell_commands.is_empty());
    }

    #[test]
    fn saving_the_trim_setting_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"{"theme": "default-dark", "show_hidden_files": false}"#;
        fs::write(config_path(dir.path()), file).unwrap();
        update_trim_edited_lines(dir.path(), false).unwrap();
        let (config, _) = load(dir.path());
        assert!(!config.trim_edited_lines);
        assert_eq!(config.theme, "default-dark");
        assert!(!config.tree.show_hidden_files);
        update_trim_edited_lines(dir.path(), true).unwrap();
        assert!(load(dir.path()).0.trim_edited_lines);
    }

    #[test]
    fn saving_the_hex_color_setting_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"{"theme": "default-dark", "trim_edited_lines": false}"#;
        fs::write(config_path(dir.path()), file).unwrap();
        update_show_hex_colors(dir.path(), false).unwrap();
        let (config, _) = load(dir.path());
        assert!(!config.show_hex_colors);
        assert_eq!(config.theme, "default-dark");
        assert!(!config.trim_edited_lines);
        update_show_hex_colors(dir.path(), true).unwrap();
        assert!(load(dir.path()).0.show_hex_colors);
    }

    #[test]
    fn shell_commands_are_empty_by_default() {
        assert!(default_shell_commands().is_empty());
        for value in [
            serde_json::json!({}),
            serde_json::json!({ "shell_commands": null }),
        ] {
            let (config, notes) = from_value(&value);
            assert!(config.shell_commands.is_empty(), "{value}");
            assert_eq!(notes, Notes::default(), "{value}");
        }
        let dir = tempfile::tempdir().unwrap();
        load(dir.path());
        let written = read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(written["shell_commands"], serde_json::json!([]));
    }

    fn settings(enabled: bool, command: &str) -> AgentSettings {
        AgentSettings {
            enabled,
            command: command.into(),
        }
    }

    #[test]
    fn enabled_commands_list_the_agents_that_are_on_in_order() {
        let mut agents = Agents::default();
        agents.codex.enabled = false;
        agents.claude = AgentSettings::new(Agent::Claude, true, "clauded");
        assert_eq!(
            agents.enabled_commands(),
            vec![
                (Agent::Claude, Agent::Claude.command("clauded")),
                (Agent::OpenCode, Agent::OpenCode.command("opencode")),
                (Agent::Antigravity, Agent::Antigravity.command("agy")),
            ]
        );
    }

    #[test]
    fn agents_are_on_with_their_own_commands() {
        let (config, notes) = from_value(&serde_json::json!({}));
        assert_eq!(config.agents, Agents::default());
        assert_eq!(config.agents.claude, settings(true, "claude"));
        assert_eq!(config.agents.codex, settings(true, "codex"));
        assert_eq!(config.agents.opencode, settings(true, "opencode"));
        assert_eq!(notes, Notes::default());
        assert_eq!(
            serde_json::to_value(Agents::default()).unwrap()["claude"],
            serde_json::json!({"enabled": true, "command": "claude"})
        );
        assert_eq!(
            serde_json::to_value(Agents::default()).unwrap()["opencode"],
            serde_json::json!({"enabled": true, "command": "opencode"})
        );
    }

    #[test]
    fn agents_read_each_setting_and_note_bad_values() {
        let (config, notes) = from_value(&serde_json::json!({"agents": {
            "claude": {"enabled": false, "command": " clauded ", "hooks": true},
            "codex": {"enabled": "no", "command": 5},
            "opencode": 3
        }}));
        assert_eq!(config.agents.claude, settings(false, "clauded"));
        assert_eq!(config.agents.codex, settings(true, "codex"));
        assert_eq!(config.agents.opencode, settings(true, "opencode"));
        assert_eq!(
            notes.agents,
            [
                "config.json agents.codex.enabled is not true or false; using true.",
                "config.json agents.codex.command is not text; using codex.",
                "config.json agents.opencode is not an object; using the defaults.",
            ]
        );
        assert!(notes.all().contains(&notes.agents[0]));
        let (config, notes) = from_value(&serde_json::json!({"agents": []}));
        assert_eq!(config.agents, Agents::default());
        assert_eq!(
            notes.agents,
            ["config.json agents is not an object; using the defaults."]
        );
    }

    #[test]
    fn an_old_hooks_key_is_ignored() {
        let (config, notes) = from_value(&serde_json::json!({"agents": {
            "claude": {"hooks": true},
            "codex": {"hooks": "yes"},
            "opencode": {"hooks": true}
        }}));
        assert_eq!(config.agents, Agents::default());
        assert_eq!(notes, Notes::default());
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(
            &path,
            r#"{"theme": "default-dark", "agents": {"claude": {"enabled": true, "command": "claude", "hooks": true}}}"#,
        )
        .unwrap();
        load(dir.path());
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["agents"]["claude"]["hooks"], true);
        update_agents(dir.path(), &Agents::default()).unwrap();
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            written["agents"]["claude"],
            serde_json::json!({"enabled": true, "command": "claude"})
        );
    }

    #[test]
    fn an_empty_command_is_the_agents_own() {
        let (config, notes) =
            from_value(&serde_json::json!({"agents": {"claude": {"command": "  "}}}));
        assert_eq!(config.agents.claude.command, "claude");
        assert_eq!(notes, Notes::default());
        assert_eq!(AgentSettings::new(Agent::Codex, true, "").command, "codex");
        assert_eq!(
            AgentSettings::new(Agent::OpenCode, true, " oc "),
            settings(true, "oc")
        );
    }

    #[test]
    fn antigravity_is_on_with_agy() {
        let defaults = Agents::default();
        assert_eq!(defaults.antigravity, settings(true, "agy"));
        let (config, notes) = from_value(&serde_json::json!({"agents": {
            "antigravity": {"enabled": false, "command": " agy2 "}
        }}));
        assert_eq!(config.agents.antigravity, settings(false, "agy2"));
        assert_eq!(notes, Notes::default());
        let (config, notes) = from_value(&serde_json::json!({"agents": {
            "antigravity": {"enabled": "yes", "command": 5}
        }}));
        assert_eq!(config.agents.antigravity, settings(true, "agy"));
        assert_eq!(
            notes.agents,
            [
                "config.json agents.antigravity.enabled is not true or false; using true.",
                "config.json agents.antigravity.command is not text; using agy.",
            ]
        );
        let entry = |name: &str, command: &str| ShellCommand {
            name: name.into(),
            command: command.into(),
            icon: None,
        };
        let config = [entry("Agy", "agy"), entry("Continue", "agy -c")];
        let extra = |agents: &Agents| {
            crate::terminal::history::extra_commands(&config, &agents.built_in_commands())
        };
        assert_eq!(extra(&defaults), [config[1].clone()]);
        let mut off = Agents::default();
        off.antigravity.enabled = false;
        assert_eq!(extra(&off), config);
    }

    #[test]
    fn an_agents_section_without_antigravity_gets_it_added() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(
            &path,
            r#"{"agents": {"claude": {"enabled": false, "command": "claude"}}}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        assert!(!config.agents.claude.enabled);
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["agents"]["claude"]["enabled"], false);
        assert_eq!(
            written["agents"]["antigravity"],
            serde_json::json!({"enabled": true, "command": "agy"})
        );
        let keys: Vec<&str> = written["agents"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.last(), Some(&"antigravity"));
    }

    #[test]
    fn an_agent_that_is_off_does_not_hide_an_entry_with_its_command() {
        let mut agents = Agents::default();
        agents.claude.enabled = false;
        let entry = |name: &str, command: &str| ShellCommand {
            name: name.into(),
            command: command.into(),
            icon: None,
        };
        let config = [entry("Mine", "claude"), entry("Codex too", "codex")];
        assert_eq!(
            crate::terminal::history::extra_commands(&config, &agents.built_in_commands()),
            [config[0].clone()]
        );
    }

    #[test]
    fn the_old_show_keys_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, r#"{"show_claude": false, "show_codex": "no"}"#).unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(config.agents, Agents::default());
        assert_eq!(notes, Notes::default());
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["show_claude"], false);
        assert_eq!(written["show_codex"], "no");
        assert_eq!(
            written["agents"],
            serde_json::to_value(Agents::default()).unwrap()
        );
    }

    #[test]
    fn update_agents_writes_the_section_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, r#"{"theme": "default-dark", "show_codex": false}"#).unwrap();
        let mut agents = Agents::default();
        agents.get_mut(Agent::Claude).command = "clauded".into();
        agents.get_mut(Agent::Codex).enabled = false;
        update_agents(dir.path(), &agents).unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.agents, agents);
        assert_eq!(config.theme, "default-dark");
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["show_codex"], false);
    }

    #[test]
    fn update_agents_refuses_a_file_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, "{ not json").unwrap();
        assert!(update_agents(dir.path(), &Agents::default()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn bad_shell_commands_are_left_out_with_a_note() {
        let (config, notes) = from_value(&serde_json::json!({ "shell_commands": [
            { "name": "A", "command": "a" },
            { "name": " ", "command": "b" },
            { "name": "C" },
            7
        ] }));
        assert_eq!(
            config.shell_commands,
            [ShellCommand {
                name: "A".into(),
                command: "a".into(),
                icon: None
            }]
        );
        assert!(
            notes
                .shell_commands
                .as_deref()
                .is_some_and(|n| n.contains("shell_commands")),
            "{notes:?}"
        );
        let (config, notes) = from_value(&serde_json::json!({ "shell_commands": "claude" }));
        assert_eq!(config.shell_commands, default_shell_commands());
        assert!(notes.shell_commands.is_some());
        assert!(notes.all().iter().any(|n| n.contains("shell_commands")));
    }

    #[test]
    fn missing_settings_are_added_with_the_values_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, r#"{"theme": "default-dark", "mine": 1}"#).unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        assert_eq!(config.theme, "default-dark");
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        let keys: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "theme",
                "mine",
                "schema_version",
                "language_servers",
                "code_font",
                "shell_commands",
                "compact_folders",
                "show_build_folders",
                "show_hidden_files",
                "show_hex_colors",
                "soft_wrap",
                "trim_edited_lines",
                "agents"
            ]
        );
        assert_eq!(
            written["agents"]["claude"],
            serde_json::json!({"enabled": true, "command": "claude"})
        );
        assert_eq!(
            written["agents"]["opencode"],
            serde_json::json!({"enabled": true, "command": "opencode"})
        );
        assert_eq!(
            written["agents"]["antigravity"],
            serde_json::json!({"enabled": true, "command": "agy"})
        );
        assert_eq!(written["mine"], 1);
        assert_eq!(
            written["shell_commands"],
            serde_json::to_value(default_shell_commands()).unwrap()
        );
        assert_eq!(written["compact_folders"], true);
        assert_eq!(written["show_build_folders"], true);
        assert_eq!(written["show_hidden_files"], true);
        assert!(written.get("commit_message").is_none());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\n  \"theme\": \"default-dark\""), "{text}");
        // RAD uses what it used before.
        assert_eq!(load(dir.path()), (config, Notes::default()));
    }

    #[test]
    fn a_file_with_every_setting_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        let one_line = serde_json::to_string(&AppConfig::default()).unwrap();
        fs::write(&path, &one_line).unwrap();
        load(dir.path());
        assert_eq!(fs::read_to_string(&path).unwrap(), one_line);
    }

    #[test]
    fn missing_keys_inside_a_setting_are_added_and_wrong_values_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        // RAD drops the entry without a command, so the list in use differs from the file's.
        let shell =
            serde_json::json!([{"name": "Bad"}, {"name": "Tests", "command": "cargo test"}]);
        let file = serde_json::json!({
            "language_servers": {"java": {"command": "my-jdtls"}},
            "code_font": {"family": 12},
            "shell_commands": shell,
            "compact_folders": "yes"
        });
        fs::write(&path, file.to_string()).unwrap();
        let (config, notes) = load(dir.path());
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            written["language_servers"]["java"],
            serde_json::json!({"command": "my-jdtls", "args": []})
        );
        assert_eq!(
            written["language_servers"]["kotlin"],
            serde_json::to_value(&config.language_servers.kotlin).unwrap()
        );
        assert_eq!(
            written["code_font"],
            serde_json::json!({"family": 12, "size": 13.0})
        );
        assert_eq!(written["shell_commands"], shell);
        assert_eq!(written["compact_folders"], "yes");
        assert!(!notes.tree.is_empty() && !notes.theme.is_empty());
        assert!(notes.shell_commands.is_some());
        assert_eq!(config.shell_commands.len(), 1);
        assert_eq!(load(dir.path()).1, notes);
    }

    #[test]
    fn a_language_without_an_entry_gets_its_default_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        let file = serde_json::json!({"language_servers": {"java": {"command": "my-jdtls"}}});
        fs::write(&path, file.to_string()).unwrap();
        let (config, _) = load(dir.path());
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(config.language_servers.kotlin.command, "kotlin-lsp");
        assert_eq!(config.language_servers.typescript.command, "tsc");
        assert_eq!(config.language_servers.rust.command, "rust-analyzer");
        let servers = &written["language_servers"];
        let entry = |command: &str| serde_json::json!({"command": command, "args": []});
        assert_eq!(servers["typescript"], entry("tsc"));
        assert_eq!(servers["rust"], entry("rust-analyzer"));
        assert_eq!(servers["java"], entry("my-jdtls"));
    }

    #[test]
    fn an_old_theme_objects_font_becomes_code_font() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        let old = serde_json::json!({"appearance": "dark", "code_font": {"family": "Monaco", "size": 15}});
        fs::write(&path, serde_json::json!({ "theme": old }).to_string()).unwrap();
        let (config, _) = load(dir.path());
        let written = read_value(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["theme"], old);
        assert_eq!(
            written["code_font"],
            serde_json::json!({"family": "Monaco", "size": 15.0})
        );
        assert_eq!(load(dir.path()).0, config);
    }

    #[test]
    fn a_read_only_config_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, r#"{"theme": "default-dark"}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(config.theme, "default-dark");
        assert_eq!(notes, Notes::default());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"theme": "default-dark"}"#
        );
    }

    #[test]
    fn a_failed_write_of_missing_settings_gives_a_note() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        fs::write(&path, r#"{"theme": "default-dark"}"#).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let (config, notes) = load(dir.path());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(config.theme, "default-dark");
        let note = notes.missing_settings.clone().unwrap_or_default();
        assert!(
            note.starts_with("Could not add the missing settings to "),
            "{note}"
        );
        assert!(notes.all().contains(&note));
        assert!(notes.file.is_none());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"theme": "default-dark"}"#
        );
    }

    #[test]
    fn invalid_config_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [&b"{ not json"[..], br#"{"schema_version": 99}"#] {
            fs::write(config_path(dir.path()), bad).unwrap();
            let (config, notes) = load(dir.path());
            assert_eq!(config, AppConfig::default());
            assert!(
                notes
                    .file
                    .is_some_and(|n| n.contains("without changing it"))
            );
            assert!(update_language_servers(dir.path(), |s| s.java.command = "x".into()).is_err());
            assert!(update_theme(dir.path(), "default-dark").is_err());
            assert_eq!(fs::read(config_path(dir.path())).unwrap(), bad);
        }
    }

    #[test]
    fn saving_language_servers_keeps_the_theme() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r#"{"schema_version":1,"theme":"default-dark"}"#,
        )
        .unwrap();
        update_language_servers(dir.path(), |s| s.java.command = "/opt/jdtls".into()).unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.language_servers.java.command, "/opt/jdtls");
        assert_eq!(config.theme, "default-dark");
    }

    #[test]
    fn the_theme_is_a_file_name() {
        let dir = tempfile::tempdir().unwrap();
        for (theme, name) in [
            ("default-dark", "default-dark"),
            (" default-dark.json ", "default-dark"),
            ("mine", "mine"),
        ] {
            let file = serde_json::json!({ "theme": theme }).to_string();
            fs::write(config_path(dir.path()), file).unwrap();
            let (config, notes) = load(dir.path());
            assert_eq!(notes, Notes::default(), "{theme}");
            assert_eq!(config.theme, name, "{theme}");
        }
        for bad in [r#""../x""#, r#""""#, "7", r#"["default-dark"]"#] {
            fs::write(config_path(dir.path()), format!(r#"{{"theme":{bad}}}"#)).unwrap();
            let (config, notes) = load(dir.path());
            assert_eq!(config.theme, DEFAULT_THEME, "{bad}");
            assert_eq!(notes.theme.len(), 1, "{bad}: {:?}", notes.theme);
        }
    }

    #[test]
    fn an_old_theme_object_picks_the_default_theme_of_its_appearance() {
        let dir = tempfile::tempdir().unwrap();
        for (appearance, name) in [
            ("dark", "default-dark"),
            ("light", "default-light"),
            ("system", "default-light"),
        ] {
            let file = format!(
                r##"{{"theme":{{"appearance":"{appearance}","code_font":{{"family":"Fira Code"}},
                    "light":{{"projects_active":"#ff0000","file_list_stripe":false}},
                    "dark":{{"git_new":7}}}}}}"##
            );
            fs::write(config_path(dir.path()), file).unwrap();
            let (config, notes) = load(dir.path());
            assert_eq!(notes, Notes::default(), "{appearance}");
            assert_eq!(config.theme, name, "{appearance}");
            assert_eq!(config.code_font.family, "Fira Code", "{appearance}");
        }
    }

    #[test]
    fn choosing_a_theme_changes_only_the_theme() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"$comment":"mine","language_servers":{"kotlin":{"command":"kls","args":["-X"]}},"theme":{"appearance":"system","code_font":{"family":"Fira Code"},"dark":{"git_new":"#00ff00"}}}"##,
        )
        .unwrap();
        update_theme(dir.path(), "default-dark").unwrap();
        let raw: Value =
            serde_json::from_slice(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(raw["theme"], "default-dark");
        assert_eq!(raw["code_font"]["family"], "Fira Code");
        assert_eq!(raw["$comment"], "mine");
        assert_eq!(raw["language_servers"]["kotlin"]["args"][0], "-X");
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        assert_eq!(config.code_font.family, "Fira Code");
        update_theme(dir.path(), "default-light").unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.theme, "default-light");
    }

    #[test]
    fn a_wrong_type_in_theme_keeps_the_language_servers() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r#"{"language_servers":{"kotlin":{"command":"/my/kls"}},"theme":7}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes.file, None);
        assert_eq!(notes.language_servers, None);
        assert_eq!(config.language_servers.kotlin.command, "/my/kls");
        assert_eq!(config.theme, DEFAULT_THEME);
        assert!(notes.theme.iter().any(|n| n.contains("theme")), "{notes:?}");
    }

    #[test]
    fn saving_server_fields_keeps_args_and_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"$comment":"mine","language_servers":{"kotlin":{"command":"old","args":["-Xmx4G"]}},
                "theme":"mine"}"##,
        )
        .unwrap();
        let saved =
            update_language_servers(dir.path(), |s| s.kotlin.command = "new".into()).unwrap();
        assert_eq!(saved.kotlin.command, "new");
        assert_eq!(saved.kotlin.args, ["-Xmx4G"]);
        let raw: Value =
            serde_json::from_slice(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(raw["$comment"], "mine");
        assert_eq!(raw["language_servers"]["kotlin"]["args"][0], "-Xmx4G");
        assert_eq!(raw["theme"], "mine");
    }

    #[test]
    fn the_built_in_themes_parse_and_have_their_mode() {
        for (name, dark) in [("default-light", false), ("default-dark", true)] {
            let dir = tempfile::tempdir().unwrap();
            let (theme, notes) = UiTheme::load(dir.path(), name);
            assert!(notes.is_empty(), "{notes:?}");
            assert_eq!(theme.name, name);
            assert_eq!(theme.kit.mode.is_dark(), dark, "{name}");
            assert!(theme.kit.highlight.is_some(), "{name} has syntax colors");
            let raw: Value = serde_json::from_str(&theme.source).unwrap();
            for key in COLOR_KEYS {
                assert!(raw["rad"][key].is_string(), "{name}: {key}");
            }
        }
    }

    #[test]
    fn theme_files_in_the_config_folder_are_listed_and_win() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(theme_names(dir.path()), ["default-light", "default-dark"]);
        write_theme(dir.path(), "zebra", r#"{"name":"Zebra","mode":"dark"}"#);
        write_theme(dir.path(), "apple", r#"{"name":"Apple"}"#);
        write_theme(
            dir.path(),
            "default-dark",
            r##"{"name":"Mine","mode":"dark","rad":{"git_new":"#00ff00"}}"##,
        );
        fs::write(themes_dir(dir.path()).join("notes.txt"), "x").unwrap();
        assert_eq!(
            theme_names(dir.path()),
            ["default-light", "default-dark", "apple", "zebra"]
        );
        let (theme, notes) = UiTheme::load(dir.path(), "default-dark");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(theme.kit.name.as_ref(), "Mine");
        assert_eq!(theme.colors.git_new, parse_color("#00ff00").unwrap());
        let dark = built_in_colors("default-dark");
        assert_eq!(theme.colors.git_modified, dark.git_modified);
        let (zebra, _) = UiTheme::load(dir.path(), "zebra");
        assert_eq!(zebra.colors, dark);
        let (apple, _) = UiTheme::load(dir.path(), "apple");
        assert_eq!(apple.colors, built_in_colors("default-light"));
        assert_eq!(apple.names.len(), 4);
    }

    #[test]
    fn a_missing_or_broken_theme_uses_the_default_theme() {
        let dir = tempfile::tempdir().unwrap();
        write_theme(dir.path(), "broken", "{ not json");
        write_theme(dir.path(), "list", "[]");
        for (name, text) in [
            ("nope", "no theme \"nope\""),
            ("broken", "is not valid JSON"),
            ("list", "is not a JSON object"),
        ] {
            let (theme, notes) = UiTheme::load(dir.path(), name);
            assert_eq!(theme.name, DEFAULT_THEME, "{name}");
            assert_eq!(theme.colors, built_in_colors(DEFAULT_THEME), "{name}");
            assert_eq!(notes.len(), 1, "{name}: {notes:?}");
            assert!(notes[0].contains(text), "{name}: {notes:?}");
            assert_eq!(theme.names.len(), 4, "{name}");
        }
    }

    #[test]
    fn bad_theme_colors_fall_back_per_key() {
        let dir = tempfile::tempdir().unwrap();
        write_theme(
            dir.path(),
            "mine",
            r##"{"name":"Mine","rad":{"projects_background":"#zzzzzz","git_new":7,"projects_active":"#ff000080","git_conflict":null}}"##,
        );
        let (theme, notes) = UiTheme::load(dir.path(), "mine");
        let light = built_in_colors("default-light");
        assert_eq!(theme.colors.projects_background, light.projects_background);
        assert_eq!(theme.colors.git_new, light.git_new);
        assert_eq!(theme.colors.git_conflict, light.git_conflict);
        assert_eq!(
            theme.colors.projects_active,
            parse_color("#ff000080").unwrap()
        );
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].contains("projects_background"), "{notes:?}");
        assert!(notes[1].contains("git_new"), "{notes:?}");
    }

    /// `top` painted over the opaque `bottom`.
    fn over(top: Hsla, bottom: gpui_kit::Rgba) -> gpui_kit::Rgba {
        let t = gpui_kit::Rgba::from(top);
        let mix = |a: f32, b: f32| a * t.a + b * (1. - t.a);
        gpui_kit::Rgba {
            r: mix(t.r, bottom.r),
            g: mix(t.g, bottom.g),
            b: mix(t.b, bottom.b),
            a: 1.,
        }
    }

    fn visible_on(top: Hsla, bottom: gpui_kit::Rgba) -> bool {
        let c = over(top, bottom);
        [c.r - bottom.r, c.g - bottom.g, c.b - bottom.b]
            .iter()
            .any(|d| d.abs() >= 0.03)
    }

    fn theme_color(name: &str, key: &str) -> Hsla {
        let raw: Value = serde_json::from_str(built_in(name).unwrap()).unwrap();
        parse_color(raw["colors"][key].as_str().unwrap()).unwrap()
    }

    /// The UI kit's theme after it applied a built-in theme.
    fn kit_theme(name: &str) -> gpui_kit::component::Theme {
        let (theme, notes) = UiTheme::built_in(name);
        assert!(notes.is_empty(), "{notes:?}");
        let mut kit = gpui_kit::component::Theme::default();
        kit.apply_config(&theme.kit);
        kit
    }

    fn rgb(c: TerminalColor) -> Hsla {
        rgba(u32::from_be_bytes([c.r, c.g, c.b, 0xff])).into()
    }

    #[test]
    fn selection_and_hover_stay_visible_on_every_list_and_the_projects_bar() {
        for name in ["default-light", "default-dark"] {
            let kit = kit_theme(name);
            let colors = built_in_colors(name);
            let rows = row_colors(&kit);
            // Side panels, the New Session page and Go to File.
            for (place, under) in [
                ("panel", colors.panel_background),
                ("view", kit.background),
                ("dialog", kit.popover),
            ] {
                let under = gpui_kit::Rgba::from(under);
                assert!(
                    visible_on(rows.selected, under),
                    "selection, {place}, {name}"
                );
                assert!(visible_on(rows.hover, under), "hover, {place}, {name}");
            }
            let projects = projects_row_colors(&colors);
            let bar = gpui_kit::Rgba::from(colors.projects_background);
            assert!(visible_on(projects.selected, bar), "active project, {name}");
            assert!(visible_on(projects.hover, bar), "project hover, {name}");
        }
    }

    #[test]
    fn current_state_shows_on_the_title_bar_and_review_with_readable_text() {
        for name in ["default-light", "default-dark"] {
            let kit = kit_theme(name);
            let current = built_in_colors(name).projects_active;
            for (place, under) in [("title bar", kit.title_bar), ("Review", kit.background)] {
                let under = gpui_kit::Rgba::from(under);
                assert!(visible_on(current, under), "{place}, {name}");
            }
            let text = contrast(kit.foreground, current);
            assert!(text >= 4.5, "text, {name}: {text}");
        }
    }

    #[test]
    fn the_dark_center_is_darker_than_the_panels_around_it() {
        let kit = kit_theme("default-dark");
        let colors = built_in_colors("default-dark");
        let (theme, _) = UiTheme::built_in("default-dark");
        // The editor, the diff (on the kit's background) and the terminal.
        let center = kit.highlight_theme.style.editor_background.unwrap();
        assert_eq!(kit.background, center);
        assert_eq!(rgb(theme.terminal.unwrap().background), center);
        for (name, around) in [
            ("side panels", colors.panel_background),
            ("Projects bar", colors.projects_background),
            ("title bar", kit.title_bar),
        ] {
            assert!(
                around.l - center.l >= 0.04,
                "{name}: {around:?} vs {center:?}"
            );
        }
    }

    #[test]
    fn open_projects_get_a_green_mark() {
        for name in ["default-light", "default-dark"] {
            let colors = built_in_colors(name);
            let mark = colors.projects_open_mark;
            assert!(
                (0.25..0.45).contains(&mark.h),
                "green hue, {name}: {mark:?}"
            );
            let bar = gpui_kit::Rgba::from(colors.projects_background);
            assert!(visible_on(mark, bar), "visible on the bar, {name}");
        }
    }

    #[test]
    fn buttons_and_menus_get_a_visible_hover() {
        let bg = |s: &str| gpui_kit::Rgba::from(parse_color(s).unwrap());
        let accent = theme_color("default-light", "accent.background");
        // Light: the window, and the Projects bar.
        for base in ["#ffffff", "#f3f4f6"] {
            assert!(visible_on(accent, bg(base)), "light ghost on {base}");
        }
        // A default button's own color (the kit's neutral-200).
        for key in [
            "button.hover.background",
            "secondary.hover.background",
            "button.secondary.hover.background",
        ] {
            let hover = theme_color("default-light", key);
            assert!(visible_on(hover, bg("#e5e5e5")), "light {key}");
        }
        // Dark: a ghost button hovers in the accent at half strength, on panels and the center.
        let ghost = theme_color("default-dark", "accent.background").opacity(0.5);
        for base in ["#26282C", "#191A1C"] {
            assert!(visible_on(ghost, bg(base)), "dark ghost hover on {base}");
        }
    }

    /// The WCAG contrast ratio of two colors.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let luminance = |c: Hsla| {
            let c = gpui_kit::Rgba::from(c);
            let lin = |v: f32| {
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
        };
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn tree_badges_are_green_red_and_yellow_with_readable_text() {
        // The hue in degrees from -180 to 180, so that red is one range.
        let hue = |c: Hsla| {
            let h = c.h * 360.;
            if h > 180. { h - 360. } else { h }
        };
        for name in ["default-light", "default-dark"] {
            let c = built_in_colors(name);
            let panel = gpui_kit::Rgba::from(c.panel_background);
            for (badge, bg, fg, hues) in [
                (
                    "branch",
                    c.branch_badge,
                    c.branch_badge_foreground,
                    90.0..160.0,
                ),
                ("HEAD", c.head_badge, c.head_badge_foreground, -15.0..15.0),
                ("base", c.base_badge, c.base_badge_foreground, 40.0..65.0),
            ] {
                let hue = hue(bg);
                assert!(hues.contains(&hue), "{badge} hue, {name}: {hue}");
                let text = contrast(fg, bg);
                assert!(text >= 4.5, "{badge} text, {name}: {text}");
                assert!(visible_on(bg, panel), "{badge} on the Tree, {name}");
            }
        }
    }

    #[test]
    fn tag_badges_are_grey_and_show_on_a_selected_row() {
        for name in ["default-light", "default-dark"] {
            let c = built_in_colors(name);
            let (bg, fg) = (c.tag_badge, c.tag_badge_foreground);
            assert!(bg.s < 0.15, "grey, {name}: {bg:?}");
            let text = contrast(fg, bg);
            assert!(text >= 4.5, "tag text, {name}: {text}");
            // A Tree row, a selected one, and the commit's details.
            let block = c
                .panel_background
                .blend(kit_theme(name).foreground.opacity(0.04));
            for (under, color) in [
                ("the Tree", c.panel_background),
                ("a selected row", theme_color(name, "accent.background")),
                ("the commit's details", block),
            ] {
                let under_rgb = gpui_kit::Rgba::from(color);
                assert!(visible_on(bg, under_rgb), "tag on {under}, {name}");
            }
        }
    }

    #[test]
    fn selected_text_shows_in_the_editor_the_panels_and_the_commits_details() {
        for name in ["default-light", "default-dark"] {
            let kit = kit_theme(name);
            let c = built_in_colors(name);
            let block = c.panel_background.blend(kit.foreground.opacity(0.04));
            for (under, color) in [
                ("the editor", kit.background),
                ("a panel", c.panel_background),
                ("the commit's details", block),
            ] {
                let shown = Hsla::from(over(kit.selection, gpui_kit::Rgba::from(color)));
                let ratio = contrast(shown, color);
                assert!(ratio >= 1.25, "selection on {under}, {name}: {ratio}");
            }
            // The kit draws it as it is, and the text must stay readable through it.
            let opacity = kit.selection.a;
            assert!((opacity - 0.3).abs() < 0.01, "selection, {name}: {opacity}");
        }
    }

    #[test]
    fn git_colors_are_green_blue_and_red() {
        let hue = |c: Hsla| c.h * 360.;
        for name in ["default-light", "default-dark"] {
            let c = built_in_colors(name);
            let bg = gpui_kit::Rgba::from(c.panel_background);
            assert!(
                (90.0..150.0).contains(&hue(c.git_new)),
                "new is green, {name}"
            );
            assert!(
                (190.0..230.0).contains(&hue(c.git_modified)),
                "modified is blue, {name}"
            );
            assert!(
                hue(c.git_conflict) < 15. || hue(c.git_conflict) > 345.,
                "conflict is red, {name}"
            );
            for (key, color) in [
                ("new", c.git_new),
                ("modified", c.git_modified),
                ("conflict", c.git_conflict),
            ] {
                assert!(
                    visible_on(color, bg),
                    "{key} visible on the file tree, {name}"
                );
            }
        }
    }

    #[test]
    fn default_dark_follows_intellij_islands_dark() {
        let raw: Value = serde_json::from_str(built_in("default-dark").unwrap()).unwrap();
        assert_eq!(raw["mode"], "dark");
        // JetBrains' Islands Dark: islands, the main window, text and the brand blue.
        assert_eq!(raw["colors"]["background"], "#191A1C");
        assert_eq!(raw["colors"]["title_bar.background"], "#26282C");
        assert_eq!(raw["colors"]["foreground"], "#D1D3D9");
        assert_eq!(raw["colors"]["primary.background"], "#3871E1");
        assert_eq!(raw["rad"]["panel_background"], "#26282C");
        // Its editor scheme.
        assert_eq!(raw["highlight"]["editor.background"], "#191A1C");
        assert_eq!(raw["highlight"]["editor.foreground"], "#BCBEC4");
        for (token, color) in [
            ("keyword", "#CF8E6D"),
            ("string", "#6AAB73"),
            ("number", "#2AACB8"),
            ("function", "#56A8F5"),
            ("comment", "#7A7E85"),
            ("attribute", "#B3AE60"),
        ] {
            assert_eq!(raw["highlight"]["syntax"][token]["color"], color, "{token}");
        }
    }

    #[test]
    fn built_in_themes_use_only_keys_the_kit_knows() {
        for (name, text) in BUILT_IN_THEMES {
            let raw: Value = serde_json::from_str(text).unwrap();
            let kit: gpui_kit::component::ThemeConfig = serde_json::from_str(text).unwrap();
            let known = serde_json::to_value(&kit).unwrap();
            for section in ["colors", "highlight"] {
                for key in raw[section].as_object().unwrap().keys() {
                    assert!(known[section].get(key).is_some(), "{name}: {section}.{key}");
                }
            }
            for key in raw["highlight"]["syntax"].as_object().unwrap().keys() {
                assert!(
                    known["highlight"]["syntax"].get(key).is_some(),
                    "{name}: highlight.syntax.{key}"
                );
            }
        }
    }

    #[test]
    fn terminal_colors_come_from_the_theme() {
        let (dark, _) = UiTheme::built_in("default-dark");
        let terminal = dark.terminal.expect("default-dark has terminal colors");
        assert_eq!(terminal.background, TerminalColor::new(0x19, 0x1A, 0x1C));
        assert_eq!(terminal.foreground, TerminalColor::new(0xBC, 0xBE, 0xC4));
        assert_eq!(terminal.palette[1], TerminalColor::new(0xF0, 0x52, 0x4F));
        let (light, _) = UiTheme::built_in("default-light");
        assert_eq!(light.terminal, None, "Ghostty's own colors");

        let dir = tempfile::tempdir().unwrap();
        let palette = |n: usize, last: &str| {
            let mut p = vec!["\"#000000\""; n];
            if let Some(l) = p.last_mut() {
                *l = last;
            }
            p.join(",")
        };
        let ok = format!(
            r##"{{"background":"#101010","foreground":"#eeeeee","palette":[{}]}}"##,
            palette(16, "\"#ffffff\"")
        );
        write_theme(
            dir.path(),
            "mine",
            &format!(r#"{{"name":"Mine","mode":"dark","rad":{{"terminal":{ok}}}}}"#),
        );
        let (mine, notes) = UiTheme::load(dir.path(), "mine");
        assert!(notes.is_empty(), "{notes:?}");
        let t = mine.terminal.unwrap();
        assert_eq!(t.background, TerminalColor::new(0x10, 0x10, 0x10));
        assert_eq!(t.palette[15], TerminalColor::new(0xff, 0xff, 0xff));
        for (terminal, problem) in [
            (
                format!(
                    r##"{{"foreground":"#eeeeee","palette":[{}]}}"##,
                    palette(16, "\"#000000\"")
                ),
                "background",
            ),
            (
                format!(
                    r##"{{"background":"#12345","foreground":"#eeeeee","palette":[{}]}}"##,
                    palette(16, "\"#000000\"")
                ),
                "background",
            ),
            (
                format!(
                    r##"{{"background":"#101010","foreground":"#eeeeee","palette":[{}]}}"##,
                    palette(15, "\"#000000\"")
                ),
                "palette",
            ),
            (
                format!(
                    r##"{{"background":"#101010","foreground":"#eeeeee","palette":[{}]}}"##,
                    palette(16, "\"#00000080\"")
                ),
                "palette[15]",
            ),
            ("7".to_string(), "background"),
        ] {
            write_theme(
                dir.path(),
                "bad",
                &format!(r#"{{"name":"Bad","rad":{{"terminal":{terminal}}}}}"#),
            );
            let (bad, notes) = UiTheme::load(dir.path(), "bad");
            assert_eq!(bad.terminal, None, "{terminal}");
            assert_eq!(notes.len(), 1, "{terminal}: {notes:?}");
            assert!(notes[0].contains(problem), "{terminal}: {notes:?}");
            assert_eq!(bad.colors, built_in_colors("default-light"), "{terminal}");
        }
    }

    #[test]
    fn the_code_font_is_read_from_config() {
        let menlo = CodeFont {
            family: "Menlo".into(),
            size: 13.,
        };
        assert_eq!(CodeFont::default(), menlo);
        let dir = tempfile::tempdir().unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.code_font, menlo);
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(text.contains("\"family\": \"Menlo\""), "{text}");
        fs::write(
            config_path(dir.path()),
            r#"{"code_font":{"family":" JetBrains Mono ","size":14.5}}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        let mine = CodeFont {
            family: "JetBrains Mono".into(),
            size: 14.5,
        };
        assert_eq!(config.code_font, mine);
    }

    #[test]
    fn bad_code_font_values_fall_back_per_key() {
        let dir = tempfile::tempdir().unwrap();
        for (json, family, keys) in [
            (
                r#"{"family":"  ","size":200}"#,
                "Menlo",
                &["family", "size"][..],
            ),
            (
                r#"{"family":"Fira Code","size":"big"}"#,
                "Fira Code",
                &["size"][..],
            ),
            (r#"{"family":7,"size":4}"#, "Menlo", &["family", "size"][..]),
            (r#""Menlo""#, "Menlo", &["code_font"][..]),
        ] {
            let file = format!(r#"{{"code_font":{json}}}"#);
            fs::write(config_path(dir.path()), file).unwrap();
            let (config, notes) = load(dir.path());
            let font = CodeFont {
                family: family.into(),
                size: 13.,
            };
            assert_eq!(config.code_font, font, "{json}");
            assert_eq!(notes.theme.len(), keys.len(), "{json}: {:?}", notes.theme);
            for key in keys {
                assert!(
                    notes.theme.iter().any(|n| n.contains(key)),
                    "{json}: {:?}",
                    notes.theme
                );
            }
        }
    }

    #[test]
    fn a_code_font_that_is_not_installed_uses_menlo() {
        let installed = ["Menlo".to_string(), "JetBrains Mono".to_string()];
        for wanted in ["JetBrains Mono", "jetbrains mono"] {
            assert_eq!(
                family_to_use(wanted, &installed),
                ("JetBrains Mono".to_string(), None)
            );
        }
        let (family, note) = family_to_use("Fira Code", &installed);
        assert_eq!(family, "Menlo");
        assert!(note.is_some_and(|n| n.contains("\"Fira Code\" is not installed")));
    }

    #[test]
    fn the_commit_message_command_is_optional_and_read_from_config() {
        let dir = tempfile::tempdir().unwrap();
        let (config, _) = load(dir.path());
        assert_eq!(config.commit_message, None);
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(!text.contains("commit_message"), "{text}");
        fs::write(
            config_path(dir.path()),
            r#"{"commit_message":{"command":"~/bin/m.sh","args":["-q"]}}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path());
        assert_eq!(notes, Notes::default());
        assert_eq!(
            config.commit_message,
            Some(MessageCommand {
                command: "~/bin/m.sh".into(),
                args: vec!["-q".into()]
            })
        );
        for bad in [
            r#"{"commit_message":{"args":[]}}"#,
            r#"{"commit_message":{"command":"  "}}"#,
            r#"{"commit_message":"codex"}"#,
        ] {
            fs::write(config_path(dir.path()), bad).unwrap();
            let (config, notes) = load(dir.path());
            assert_eq!(config.commit_message, None, "{bad}");
            assert!(
                notes
                    .commit_message
                    .as_ref()
                    .is_some_and(|n| n.contains("commit_message")),
                "{bad}: {notes:?}"
            );
            assert_eq!(notes.file, None, "{bad}");
        }
    }

    #[test]
    fn colors_parse_six_and_eight_digit_hex() {
        assert_eq!(parse_color("#dbeafe").unwrap(), rgba(0xdbeafeff).into());
        assert_eq!(parse_color("#DBEAFE").unwrap(), rgba(0xdbeafeff).into());
        assert_eq!(parse_color("#0000000a").unwrap(), rgba(0x0000000a).into());
        for bad in ["dbeafe", "#abc", "#gggggg", "", "#dbeafe0"] {
            assert!(parse_color(bad).is_err(), "{bad}");
        }
    }
}
