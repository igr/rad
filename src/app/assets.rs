use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Folder,
        FolderGit2,
        FolderX,
        File,
        FileCode,
        FileDiff,
        FileText,
        FileX,
        SquareTerminal,
        Terminal,
        GitCompare,
        GitBranch,
        GitBranchPlus,
        GitGraph,
        GitMergeConflict,
        RefreshCw,
        ListTree,
        Trash,
        Play,
        CircleStop,
        CircleAlert,
        LoaderCircle,
        Columns2,
        Rows2,
        ArrowLeft,
        ArrowRight,
        Braces,
        Box,
        Hash,
        Code,
        Layers,
        X,
        Settings,
        TextSearch,
        FileSearch,
        CirclePlus,
        FolderPlus,
        LayersPlus,
        GitCommitHorizontal,
        ArrowUpFromLine,
        ArrowDownToLine,
        GitPullRequestArrow,
        GitPullRequest,
        Pencil,
        ArrowBigUpDash,
        Package,
        Sparkles,
        RotateCcwClock,
        Cloud,
        LocateFixed,
        Waypoints,
        Crosshair
    ]
);

/// RAD's own icons: the files in `assets/icons`, loaded as `rad/icons/<file>`.
#[derive(rust_embed::RustEmbed)]
#[folder = "assets/icons"]
pub struct RadIcons;

pub const RAD_ICONS: &str = "rad/icons/";

/// The path of icon `<name>` when RAD ships it (`.svg`, else `.png`). A light theme takes
/// `<name>_light` when there is one.
pub fn rad_icon(name: &str, dark: bool) -> Option<SharedString> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let light = (!dark).then(|| format!("{name}_light"));
    light
        .iter()
        .map(String::as_str)
        .chain([name])
        .flat_map(|base| ["svg", "png"].map(|ext| format!("{base}.{ext}")))
        .find(|file| RadIcons::get(file).is_some())
        .map(|file| format!("{RAD_ICONS}{file}").into())
}

/// The app icon at 192 px (from `assets/rad-icon.png`), for the About dialog.
pub const APP_ICON: &str = "rad/icons/app-icon.png";

/// Kit component icons, the extra Lucide icons RAD uses, and RAD's own icons.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(file) = path.strip_prefix(RAD_ICONS).and_then(RadIcons::get) {
            return Ok(Some(file.data));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.extend(
            RadIcons::iter()
                .map(|f| format!("{RAD_ICONS}{f}"))
                .filter(|p| p.starts_with(path))
                .map(SharedString::from),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::IconName;

    #[test]
    fn rad_icons_load_from_the_app_assets() {
        let markdown = "rad/icons/markdown.svg";
        let bytes = AppAssets.load(markdown).unwrap().unwrap();
        assert!(bytes.starts_with(b"<svg"));
        let listed = AppAssets.list("rad/icons").unwrap();
        assert!(listed.iter().any(|p| p == markdown), "{listed:?}");
        assert!(!matches!(
            AppAssets.load("rad/icons/no-such.svg"),
            Ok(Some(_))
        ));
    }

    #[test]
    fn rad_icons_are_found_by_name() {
        let icon = |name, dark| rad_icon(name, dark).map(|p| p.to_string());
        assert_eq!(
            icon("claude", true).as_deref(),
            Some("rad/icons/claude.svg")
        );
        assert_eq!(
            icon("claude", false).as_deref(),
            Some("rad/icons/claude.svg")
        );
        assert_eq!(icon("codex", true).as_deref(), Some("rad/icons/codex.png"));
        assert_eq!(
            icon("codex", false).as_deref(),
            Some("rad/icons/codex_light.png")
        );
        assert_eq!(
            icon("opencode", true).as_deref(),
            Some("rad/icons/opencode.svg")
        );
        assert_eq!(
            icon("opencode", false).as_deref(),
            Some("rad/icons/opencode_light.svg")
        );
        assert_eq!(icon("agy", true).as_deref(), Some("rad/icons/agy.svg"));
        assert_eq!(icon("agy", false).as_deref(), Some("rad/icons/agy.svg"));
        for missing in ["nosuch", "../claude", "", "icons/claude"] {
            assert_eq!(icon(missing, true), None, "{missing}");
            assert_eq!(icon(missing, false), None, "{missing}");
        }
    }

    #[test]
    fn every_kit_icon_that_rad_names_loads() {
        fn read_sources(dir: &std::path::Path, out: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    read_sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let mut src = String::new();
        read_sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut src,
        );
        let named = |icon: &&IconName| {
            let name = format!("IconName::{icon:?}");
            src.match_indices(&name)
                .any(|(i, _)| !src[i + name.len()..].starts_with(char::is_alphanumeric))
        };
        let missing: Vec<_> = IconName::ALL
            .iter()
            .filter(named)
            .filter(|icon| !matches!(AppAssets.load(&icon.path()), Ok(Some(_))))
            .collect();
        assert!(missing.is_empty(), "add to ExtraIcons: {missing:?}");
    }

    #[test]
    fn the_about_dialog_icon_is_a_small_png() {
        let bytes = AppAssets.load(APP_ICON).unwrap().unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        assert!(bytes.len() < 200 * 1024, "{} bytes", bytes.len());
    }
}
