use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Archive,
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
        Package,
        Sparkles
    ]
);

/// RAD's own icons (`assets/icons`), drawn in their own colors.
pub const MARKDOWN_ICON: &str = "rad/icons/markdown.svg";

const RAD_FILES: &[(&str, &[u8])] = &[(
    MARKDOWN_ICON,
    include_bytes!("../../assets/icons/markdown.svg"),
)];

/// Kit component icons, the extra Lucide icons RAD uses, and RAD's own icons.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = RAD_FILES.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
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
            RAD_FILES
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rad_icons_load_from_the_app_assets() {
        let bytes = AppAssets.load(MARKDOWN_ICON).unwrap().unwrap();
        assert!(bytes.starts_with(b"<svg"));
        let listed = AppAssets.list("rad/icons").unwrap();
        assert!(listed.iter().any(|p| p == MARKDOWN_ICON), "{listed:?}");
    }
}
