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

/// Kit component icons plus the extra Lucide icons RAD uses.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
