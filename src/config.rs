//! `config.json` in the config folder: language servers, theme colors and the commit message
//! command.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::{Hsla, rgba};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::language::settings::LanguageSettings;
use crate::platform::tilde;
use crate::projects::persistence::write_atomic;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppConfig {
    pub schema_version: u32,
    pub language_servers: LanguageSettings,
    pub theme: ThemeConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<MessageCommand>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            language_servers: LanguageSettings::default(),
            theme: ThemeConfig::default(),
            commit_message: None,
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

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ThemeConfig {
    pub appearance: Appearance,
    pub code_font: CodeFont,
    pub light: Palette,
    pub dark: Palette,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            code_font: CodeFont::default(),
            light: Palette::defaults(false),
            dark: Palette::defaults(true),
        }
    }
}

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// Colors as `#rrggbb` or `#rrggbbaa`. `None`: the built-in default.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Palette {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects_background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects_active: Option<String>,
    /// The mark (●) of an open project in the Projects bar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects_open_mark: Option<String>,
    /// File tree names of new (untracked or added) files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_new: Option<String>,
    /// File tree names of changed files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_modified: Option<String>,
    /// File tree names of files with a merge conflict.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_conflict: Option<String>,
}

impl Palette {
    /// The built-in colors of the light or the dark appearance.
    pub fn defaults(dark: bool) -> Self {
        // Light: GitHub Primer's Git colors. Dark: JetBrains Darcula.
        let [background, active, open_mark, new, modified, conflict] = if dark {
            [
                "#3C3F41", "#4B6EAF", "#629755", "#629755", "#6897BB", "#D5756C",
            ]
        } else {
            [
                "#f3f4f6", "#dbeafe", "#16a34a", "#1A7F37", "#0969DA", "#CF222E",
            ]
        };
        Self {
            projects_background: Some(background.into()),
            projects_active: Some(active.into()),
            projects_open_mark: Some(open_mark.into()),
            git_new: Some(new.into()),
            git_modified: Some(modified.into()),
            git_conflict: Some(conflict.into()),
        }
    }
}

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
}

impl Notes {
    pub fn all(&self) -> Vec<String> {
        let mut all: Vec<String> = self
            .file
            .iter()
            .chain(&self.language_servers)
            .chain(&self.commit_message)
            .cloned()
            .collect();
        all.extend(self.theme.iter().cloned());
        all
    }
}

/// Reads `config.json`. A missing file is created: its language servers come from an old
/// `language-settings.json` in `dir` or `legacy` when there is one. A file RAD cannot read gives
/// the defaults and a note, and is never changed.
pub fn load(dir: &Path, legacy: &Path) -> (AppConfig, Notes) {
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
            Ok(value) => from_value(&value),
            Err(e) => unused(format!(
                "{} {e}; using defaults without changing it.",
                tilde(&path)
            )),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut config = AppConfig::default();
            if let Some(servers) = [dir, legacy]
                .iter()
                .find_map(|d| legacy_servers(&d.join("language-settings.json")))
            {
                config.language_servers = servers;
            }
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
    let theme = theme_from(value.get("theme"), &mut notes.theme);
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
    let config = AppConfig {
        schema_version: CONFIG_SCHEMA_VERSION,
        language_servers,
        theme,
        commit_message,
    };
    (config, notes)
}

fn theme_from(value: Option<&Value>, notes: &mut Vec<String>) -> ThemeConfig {
    let mut theme = ThemeConfig::default();
    let Some(value) = value else {
        return theme;
    };
    let Some(obj) = value.as_object() else {
        notes.push("config.json theme is not an object; using the defaults.".into());
        return theme;
    };
    if let Some(a) = obj.get("appearance") {
        match serde_json::from_value::<Appearance>(a.clone()) {
            Ok(a) => theme.appearance = a,
            Err(_) => notes.push(format!(
                "config.json theme.appearance: {a} is not \"system\", \"light\" or \"dark\"."
            )),
        }
    }
    match obj.get("code_font") {
        None => {}
        Some(Value::Object(f)) => theme.code_font = code_font_from(f, notes),
        Some(other) => notes.push(format!(
            "config.json theme.code_font: {other} is not an object; using the defaults."
        )),
    }
    for (side, palette) in [("light", &mut theme.light), ("dark", &mut theme.dark)] {
        match obj.get(side) {
            None => {}
            Some(Value::Object(p)) => *palette = palette_from(side, p, notes),
            Some(other) => notes.push(format!(
                "config.json theme.{side}: {other} is not an object; using the defaults."
            )),
        }
    }
    theme
}

fn palette_from(side: &str, p: &Map<String, Value>, notes: &mut Vec<String>) -> Palette {
    let mut read = |key: &str| match p.get(key) {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(other) => {
            notes.push(format!(
                "config.json theme.{side}.{key}: {other} is not a color; using the default."
            ));
            None
        }
    };
    Palette {
        projects_background: read("projects_background").flatten(),
        projects_active: read("projects_active").flatten(),
        projects_open_mark: read("projects_open_mark").flatten(),
        git_new: read("git_new").flatten(),
        git_modified: read("git_modified").flatten(),
        git_conflict: read("git_conflict").flatten(),
    }
}

fn code_font_from(f: &Map<String, Value>, notes: &mut Vec<String>) -> CodeFont {
    let mut font = CodeFont::default();
    match f.get("family") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if !s.trim().is_empty() => font.family = s.trim().into(),
        Some(other) => notes.push(format!(
            "config.json theme.code_font.family: {other} is not a font name; using {}.",
            font.family
        )),
    }
    match f.get("size") {
        None | Some(Value::Null) => {}
        Some(v) => match v.as_f64().map(|s| s as f32) {
            Some(size) if (6.0..=72.0).contains(&size) => font.size = size,
            _ => notes.push(format!(
                "config.json theme.code_font.size: {v} is not a size from 6 to 72; using {}.",
                font.size
            )),
        },
    }
    font
}

/// Gives the code font to the kit's monospace font, which the Browse editor and the Review diff
/// use. GPUI cannot lay out text in a font that is not installed: such a family uses Menlo and
/// gives a note.
pub fn apply_code_font(font: &CodeFont, cx: &mut gpui_kit::App) -> Option<String> {
    use gpui_kit::component::{ActiveTheme as _, Theme};
    let (family, note) = if font.family == DEFAULT_CODE_FONT {
        (font.family.clone(), None)
    } else {
        family_to_use(&font.family, installed_fonts(cx))
    };
    let size = gpui_kit::px(font.size);
    let theme = cx.theme();
    if theme.mono_font_family.as_ref() != family || theme.mono_font_size != size {
        Theme::update(cx, |t| {
            t.mono_font_family = family.into();
            t.mono_font_size = size;
        });
    }
    note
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
                "config.json theme.code_font.family: \"{wanted}\" is not installed; using \
                 {DEFAULT_CODE_FONT}. After you install a font, restart RAD."
            )),
        ),
    }
}

fn legacy_servers(path: &Path) -> Option<LanguageSettings> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub projects_background: Hsla,
    pub projects_active: Hsla,
    pub projects_open_mark: Hsla,
    pub git_new: Hsla,
    pub git_modified: Hsla,
    pub git_conflict: Hsla,
}

/// The colors of one appearance. A bad value uses that key's default and gives a note.
pub fn resolve(palette: &Palette, dark: bool) -> (Colors, Vec<String>) {
    let defaults = Palette::defaults(dark);
    let mut notes = Vec::new();
    let mut color = |key: &str, value: Option<&String>, default: Option<&String>| {
        let default = default.map(|d| parse_color(d).expect("valid default"));
        match value.map(|v| parse_color(v)) {
            Some(Ok(c)) => Some(c),
            Some(Err(e)) => {
                let side = if dark { "dark" } else { "light" };
                notes.push(format!("config.json theme.{side}.{key}: {e}"));
                default
            }
            None => default,
        }
    };
    let projects_background = color(
        "projects_background",
        palette.projects_background.as_ref(),
        defaults.projects_background.as_ref(),
    );
    let projects_active = color(
        "projects_active",
        palette.projects_active.as_ref(),
        defaults.projects_active.as_ref(),
    );
    let projects_open_mark = color(
        "projects_open_mark",
        palette.projects_open_mark.as_ref(),
        defaults.projects_open_mark.as_ref(),
    );
    let mut key = |key: &str, value: &Option<String>, default: &Option<String>| {
        color(key, value.as_ref(), default.as_ref()).expect("default exists")
    };
    let git_new = key("git_new", &palette.git_new, &defaults.git_new);
    let git_modified = key(
        "git_modified",
        &palette.git_modified,
        &defaults.git_modified,
    );
    let git_conflict = key(
        "git_conflict",
        &palette.git_conflict,
        &defaults.git_conflict,
    );
    let colors = Colors {
        projects_background: projects_background.expect("default exists"),
        projects_active: projects_active.expect("default exists"),
        projects_open_mark: projects_open_mark.expect("default exists"),
        git_new,
        git_modified,
        git_conflict,
    };
    (colors, notes)
}

/// The theme the views draw with, built from `config.json`.
pub struct UiTheme {
    pub appearance: Appearance,
    pub light: Colors,
    pub dark: Colors,
}

impl gpui_kit::Global for UiTheme {}

impl UiTheme {
    pub fn new(theme: &ThemeConfig) -> (Self, Vec<String>) {
        let (light, mut notes) = resolve(&theme.light, false);
        let (dark, dark_notes) = resolve(&theme.dark, true);
        notes.extend(dark_notes);
        let ui = Self {
            appearance: theme.appearance,
            light,
            dark,
        };
        (ui, notes)
    }
}

/// The colors of the current appearance.
pub fn colors(cx: &gpui_kit::App) -> Colors {
    use gpui_kit::component::ActiveTheme as _;
    let theme = cx.global::<UiTheme>();
    if cx.theme().is_dark() {
        theme.dark
    } else {
        theme.light
    }
}

/// Colors drawn over a file-tree row and over the Projects bar.
#[derive(Clone, Copy, Debug)]
pub struct RowColors {
    pub selected: Hsla,
    pub selected_border: Hsla,
    pub hover: Hsla,
    pub projects_hover: Hsla,
}

/// Selection uses the kit's list selection (tinted, with a border), hover a faint overlay of the
/// text color.
pub fn row_colors(kit: &gpui_kit::component::ThemeColor, colors: &Colors) -> RowColors {
    RowColors {
        selected: kit.list_active,
        selected_border: kit.list_active_border,
        hover: kit.foreground.opacity(0.06),
        projects_hover: colors.projects_active.opacity(0.5),
    }
}

/// Hover colors that RAD gives the kit's light theme: `[accent, hover]`. Ghost buttons and menu
/// items hover in the accent; default buttons hover in `hover`. The kit's own colors hardly differ
/// from RAD's backgrounds. (Darcula brings its own.)
fn light_hover_colors() -> [&'static str; 2] {
    ["#e5e5e5", "#d4d4d4"]
}

/// The kit's themes RAD uses: its light theme with visible hover colors, and Darcula as the dark
/// theme. Later appearance changes use them too.
pub fn install_kit_themes(cx: &mut gpui_kit::App) {
    use gpui_kit::component::{Theme, ThemeConfig};
    use std::rc::Rc;
    let theme = Theme::global_mut(cx);
    let [accent, hover] = light_hover_colors();
    let mut light = (*theme.light_theme).clone();
    light.colors.accent = Some(accent.into());
    light.colors.secondary_hover = Some(hover.into());
    light.colors.button_hover = Some(hover.into());
    light.colors.button_secondary_hover = Some(hover.into());
    theme.light_theme = Rc::new(light);
    match serde_json::from_str::<ThemeConfig>(DARCULA) {
        Ok(darcula) => theme.dark_theme = Rc::new(darcula),
        Err(e) => log::error!("the Darcula theme does not parse: {e}"),
    }
    let mode = theme.mode;
    Theme::change(mode, None, cx);
}

/// RAD's dark appearance: JetBrains' Darcula palette, as a theme of the UI kit.
pub const DARCULA: &str = include_str!("../assets/themes/darcula.json");

/// Sets `theme.appearance` in `config.json` and keeps everything else as written. Fails, without
/// writing, when the file exists but RAD cannot read it.
pub fn update_appearance(dir: &Path, appearance: Appearance) -> io::Result<()> {
    let path = config_path(dir);
    let mut value = current_value(&path)?;
    match value.get_mut("theme") {
        Some(Value::Object(theme)) => {
            theme.insert(
                "appearance".into(),
                serde_json::to_value(appearance).map_err(io::Error::other)?,
            );
        }
        Some(_) => {
            return Err(io::Error::other(format!(
                "{} theme is not an object; it was not changed",
                tilde(&path)
            )));
        }
        None => value["theme"] = serde_json::json!({ "appearance": appearance }),
    }
    let json = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(&path, &json)
}

/// Follows the system, or fixes light or dark.
pub fn apply_appearance(
    appearance: Appearance,
    window: Option<&mut gpui_kit::Window>,
    cx: &mut gpui_kit::App,
) {
    use gpui_kit::component::{Theme, ThemeMode};
    match appearance {
        Appearance::System => Theme::sync_system_appearance(window, cx),
        Appearance::Light => Theme::change(ThemeMode::Light, window, cx),
        Appearance::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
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

    #[test]
    fn missing_config_is_written_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(notes, Notes::default());
        assert_eq!(config, AppConfig::default());
        let written = from_value(&read_value(&fs::read(config_path(dir.path())).unwrap()).unwrap());
        assert_eq!(written, (AppConfig::default(), Notes::default()));
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(text.contains("\"projects_active\": \"#dbeafe\""), "{text}");
        assert!(text.contains("\"appearance\": \"system\""), "{text}");
    }

    #[test]
    fn legacy_language_settings_become_config() {
        let dir = tempfile::tempdir().unwrap();
        let (new, old) = (dir.path().join("new"), dir.path().join("old"));
        fs::create_dir_all(&old).unwrap();
        fs::write(
            old.join("language-settings.json"),
            r#"{"schema_version":1,"java":{"command":"/opt/jdtls"},"kotlin":{"command":"kls"}}"#,
        )
        .unwrap();
        let (config, notes) = load(&new, &old);
        assert_eq!(notes, Notes::default());
        assert_eq!(config.language_servers.java.command, "/opt/jdtls");
        assert_eq!(config.language_servers.kotlin.command, "kls");
        assert_eq!(config.theme, ThemeConfig::default());
        assert!(config_path(&new).exists());
        assert!(old.join("language-settings.json").exists());
    }

    #[test]
    fn invalid_config_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [&b"{ not json"[..], br#"{"schema_version": 99}"#] {
            fs::write(config_path(dir.path()), bad).unwrap();
            let (config, notes) = load(dir.path(), dir.path());
            assert_eq!(config, AppConfig::default());
            assert!(
                notes
                    .file
                    .is_some_and(|n| n.contains("without changing it"))
            );
            assert!(update_language_servers(dir.path(), |s| s.java.command = "x".into()).is_err());
            assert_eq!(fs::read(config_path(dir.path())).unwrap(), bad);
        }
    }

    #[test]
    fn saving_language_servers_keeps_the_theme() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"schema_version":1,"theme":{"appearance":"dark","light":{"projects_active":"#ff0000"}}}"##,
        )
        .unwrap();
        update_language_servers(dir.path(), |s| s.java.command = "/opt/jdtls".into()).unwrap();
        let (config, _) = load(dir.path(), dir.path());
        assert_eq!(config.language_servers.java.command, "/opt/jdtls");
        assert_eq!(config.theme.appearance, Appearance::Dark);
        assert_eq!(
            config.theme.light.projects_active.as_deref(),
            Some("#ff0000")
        );
        assert_eq!(config.theme.light.projects_background, None);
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

    #[test]
    fn selection_and_hover_stay_visible_on_file_rows_and_the_projects_bar() {
        use gpui_kit::component::ThemeColor;
        for (kit, dark) in [(ThemeColor::light(), false), (ThemeColor::dark(), true)] {
            let (colors, _) = resolve(&Palette::defaults(dark), dark);
            let rows = row_colors(&kit, &colors);
            let row = gpui_kit::Rgba::from(kit.background);
            assert!(visible_on(rows.selected, row), "selection, dark={dark}");
            assert!(visible_on(rows.hover, row), "hover, dark={dark}");
            let bar = gpui_kit::Rgba::from(colors.projects_background);
            assert!(
                visible_on(colors.projects_active, bar),
                "active project, dark={dark}"
            );
            assert!(
                visible_on(rows.projects_hover, bar),
                "project hover, dark={dark}"
            );
        }
    }

    #[test]
    fn open_projects_get_a_green_mark_that_the_theme_can_change() {
        for dark in [false, true] {
            let (colors, notes) = resolve(&Palette::defaults(dark), dark);
            assert!(notes.is_empty(), "{notes:?}");
            let mark = colors.projects_open_mark;
            assert!(
                (0.25..0.45).contains(&mark.h),
                "green hue, dark={dark}: {mark:?}"
            );
            let bar = gpui_kit::Rgba::from(colors.projects_background);
            assert!(visible_on(mark, bar), "visible on the bar, dark={dark}");
        }
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"theme":{"light":{"projects_open_mark":"#ff0000"}}}"##,
        )
        .unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(notes, Notes::default());
        let (light, _) = resolve(&config.theme.light, false);
        assert_eq!(light.projects_open_mark, parse_color("#ff0000").unwrap());
    }

    #[test]
    fn buttons_and_menus_get_a_visible_hover() {
        let bg = |s: &str| gpui_kit::Rgba::from(parse_color(s).unwrap());
        let [accent, hover] = light_hover_colors();
        // Light: the window, and the Projects bar.
        for base in ["#ffffff", "#f3f4f6"] {
            assert!(
                visible_on(parse_color(accent).unwrap(), bg(base)),
                "light ghost on {base}"
            );
        }
        // A default button's own color (the kit's neutral-200).
        assert!(
            visible_on(parse_color(hover).unwrap(), bg("#e5e5e5")),
            "light default"
        );
    }

    #[test]
    fn git_colors_are_green_blue_and_red_and_the_theme_can_change() {
        let hue = |c: Hsla| c.h * 360.;
        for (dark, list) in [(false, "#ffffff"), (true, "#2b2b2b")] {
            let (c, notes) = resolve(&Palette::defaults(dark), dark);
            assert!(notes.is_empty(), "{notes:?}");
            let bg = gpui_kit::Rgba::from(parse_color(list).unwrap());
            assert!(
                (90.0..150.0).contains(&hue(c.git_new)),
                "new is green, dark={dark}"
            );
            assert!(
                (190.0..230.0).contains(&hue(c.git_modified)),
                "modified is blue, dark={dark}"
            );
            assert!(
                hue(c.git_conflict) < 15. || hue(c.git_conflict) > 345.,
                "conflict is red"
            );
            for (name, color) in [
                ("new", c.git_new),
                ("modified", c.git_modified),
                ("conflict", c.git_conflict),
            ] {
                assert!(
                    visible_on(color, bg),
                    "{name} visible on the file list, dark={dark}"
                );
            }
        }
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"theme":{"dark":{"git_modified":"#ff00ff"}}}"##,
        )
        .unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(notes, Notes::default());
        let (dark, _) = resolve(&config.theme.dark, true);
        assert_eq!(dark.git_modified, parse_color("#ff00ff").unwrap());
    }

    #[test]
    fn darcula_is_the_dark_theme() {
        let config: gpui_kit::component::ThemeConfig = serde_json::from_str(DARCULA).unwrap();
        assert_eq!(config.name.as_ref(), "Darcula");
        let raw: serde_json::Value = serde_json::from_str(DARCULA).unwrap();
        assert_eq!(raw["mode"], "dark");
        // JetBrains' Darcula: panels, content, text, keywords and strings.
        assert_eq!(raw["colors"]["background"], "#2B2B2B");
        assert_eq!(raw["colors"]["title_bar.background"], "#3C3F41");
        assert_eq!(raw["colors"]["foreground"], "#BBBBBB");
        assert_eq!(raw["highlight"]["editor.background"], "#2B2B2B");
        assert_eq!(raw["highlight"]["editor.foreground"], "#A9B7C6");
        assert_eq!(raw["highlight"]["syntax"]["keyword"]["color"], "#CC7832");
        assert_eq!(raw["highlight"]["syntax"]["string"]["color"], "#6A8759");
        // A ghost button hovers in the accent at half strength: visible on panels and content.
        let ghost = parse_color(raw["colors"]["accent.background"].as_str().unwrap())
            .unwrap()
            .opacity(0.5);
        for base in ["#3C3F41", "#2B2B2B"] {
            let bg = gpui_kit::Rgba::from(parse_color(base).unwrap());
            assert!(visible_on(ghost, bg), "ghost hover on {base}");
        }
    }

    #[test]
    fn update_appearance_changes_only_the_appearance() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"$comment":"mine","language_servers":{"kotlin":{"command":"kls","args":["-X"]}},"theme":{"appearance":"system","dark":{"git_new":"#00ff00"}}}"##,
        )
        .unwrap();
        update_appearance(dir.path(), Appearance::Dark).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(raw["theme"]["appearance"], "dark");
        assert_eq!(raw["theme"]["dark"]["git_new"], "#00ff00");
        assert_eq!(raw["$comment"], "mine");
        assert_eq!(raw["language_servers"]["kotlin"]["args"][0], "-X");
        let bad = b"{ not json";
        fs::write(config_path(dir.path()), bad).unwrap();
        assert!(update_appearance(dir.path(), Appearance::Light).is_err());
        assert_eq!(fs::read(config_path(dir.path())).unwrap(), bad);
    }

    #[test]
    fn a_wrong_type_in_theme_keeps_the_language_servers() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"language_servers":{"kotlin":{"command":"/my/kls"}},
                "theme":{"appearance":"Dark","light":{"projects_active":"#ff0000","projects_background":7}}}"##,
        )
        .unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(notes.file, None);
        assert_eq!(notes.language_servers, None);
        assert_eq!(config.language_servers.kotlin.command, "/my/kls");
        assert_eq!(config.theme.appearance, Appearance::System);
        assert_eq!(
            config.theme.light.projects_active.as_deref(),
            Some("#ff0000")
        );
        assert_eq!(config.theme.light.projects_background, None);
        let all = notes.theme.join("\n");
        for key in ["appearance", "projects_background"] {
            assert!(all.contains(key), "{key} missing in: {all}");
        }
    }

    #[test]
    fn old_file_list_stripe_entries_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"theme":{"light":{"file_list_stripe":false},"dark":{"file_list_stripe":"#ffffff0d"}}}"##,
        )
        .unwrap();
        let (_, notes) = load(dir.path(), dir.path());
        assert_eq!(notes, Notes::default());
    }

    #[test]
    fn saving_server_fields_keeps_args_and_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            config_path(dir.path()),
            r##"{"$comment":"mine","language_servers":{"kotlin":{"command":"old","args":["-Xmx4G"]}},
                "theme":{"light":{"projects_active":false}}}"##,
        )
        .unwrap();
        let saved =
            update_language_servers(dir.path(), |s| s.kotlin.command = "new".into()).unwrap();
        assert_eq!(saved.kotlin.command, "new");
        assert_eq!(saved.kotlin.args, ["-Xmx4G"]);
        let raw: serde_json::Value =
            serde_json::from_slice(&fs::read(config_path(dir.path())).unwrap()).unwrap();
        assert_eq!(raw["$comment"], "mine");
        assert_eq!(raw["language_servers"]["kotlin"]["args"][0], "-Xmx4G");
        assert_eq!(raw["theme"]["light"]["projects_active"], false);
    }

    #[test]
    fn bad_colors_fall_back_per_key() {
        let color = |s: &str| parse_color(s).unwrap();
        let p = Palette {
            projects_background: Some("#zzzzzz".into()),
            projects_active: None,
            projects_open_mark: None,
            git_new: None,
            git_modified: None,
            git_conflict: None,
        };
        let (c, notes) = resolve(&p, false);
        assert_eq!(c.projects_background, color("#f3f4f6"));
        assert_eq!(c.projects_active, color("#dbeafe"));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("projects_background"), "{notes:?}");

        let (c, notes) = resolve(&Palette::default(), true);
        assert!(notes.is_empty());
        assert_eq!(c.projects_active, color("#4B6EAF"));

        let mine = Palette {
            projects_active: Some("#ff000080".into()),
            ..Palette::default()
        };
        assert_eq!(resolve(&mine, true).0.projects_active, color("#ff000080"));
    }

    #[test]
    fn the_code_font_comes_from_the_theme() {
        let menlo = CodeFont {
            family: "Menlo".into(),
            size: 13.,
        };
        assert_eq!(CodeFont::default(), menlo);
        let dir = tempfile::tempdir().unwrap();
        let (config, _) = load(dir.path(), dir.path());
        assert_eq!(config.theme.code_font, menlo);
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(text.contains("\"family\": \"Menlo\""), "{text}");
        fs::write(
            config_path(dir.path()),
            r#"{"theme":{"code_font":{"family":" JetBrains Mono ","size":14.5}}}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path(), dir.path());
        assert_eq!(notes, Notes::default());
        let mine = CodeFont {
            family: "JetBrains Mono".into(),
            size: 14.5,
        };
        assert_eq!(config.theme.code_font, mine);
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
            let file = format!(r#"{{"theme":{{"code_font":{json}}}}}"#);
            fs::write(config_path(dir.path()), file).unwrap();
            let (config, notes) = load(dir.path(), dir.path());
            let font = CodeFont {
                family: family.into(),
                size: 13.,
            };
            assert_eq!(config.theme.code_font, font, "{json}");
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
        let (config, _) = load(dir.path(), dir.path());
        assert_eq!(config.commit_message, None);
        let text = fs::read_to_string(config_path(dir.path())).unwrap();
        assert!(!text.contains("commit_message"), "{text}");
        fs::write(
            config_path(dir.path()),
            r#"{"commit_message":{"command":"~/bin/m.sh","args":["-q"]}}"#,
        )
        .unwrap();
        let (config, notes) = load(dir.path(), dir.path());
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
            let (config, notes) = load(dir.path(), dir.path());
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
