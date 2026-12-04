//! Finds the Maven reactor or Gradle settings root that a source file belongs to.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuildKind {
    Maven,
    Gradle,
    /// `package.json`, `tsconfig.json` or `jsconfig.json`.
    Node,
    Cargo,
    /// No build file: plain sources.
    Plain,
}

impl BuildKind {
    pub fn label(self) -> &'static str {
        match self {
            BuildKind::Maven => "Maven",
            BuildKind::Gradle => "Gradle",
            BuildKind::Node => "Node",
            BuildKind::Cargo => "Cargo",
            BuildKind::Plain => "no build",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BuildRoot {
    pub root: PathBuf,
    pub kind: BuildKind,
}

impl BuildRoot {
    pub fn label(&self) -> String {
        let name = self
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string());
        format!("{name} ({})", self.kind.label())
    }
}

fn has_any(dir: &Path, names: &[&str]) -> bool {
    names.iter().any(|n| dir.join(n).is_file())
}

const GRADLE_SETTINGS: &[&str] = &["settings.gradle.kts", "settings.gradle"];
const GRADLE_BUILD: &[&str] = &["build.gradle.kts", "build.gradle"];

/// Ancestors of `start` (inclusive) that are inside `limit` (inclusive).
fn ancestors_within<'a>(start: &'a Path, limit: &'a Path) -> impl Iterator<Item = &'a Path> {
    start.ancestors().take_while(move |p| p.starts_with(limit))
}

/// `xml` without its `<!-- … -->` comments.
fn without_comments(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = &rest[start + "<!--".len()..];
        let Some(end) = rest.find("-->") else {
            return out;
        };
        rest = &rest[end + "-->".len()..];
    }
    out.push_str(rest);
    out
}

/// Does `parent/pom.xml` list `child` as a module?
fn pom_lists_module(parent: &Path, child: &Path) -> bool {
    let Ok(pom) = std::fs::read_to_string(parent.join("pom.xml")) else {
        return false;
    };
    let pom = without_comments(&pom);
    let child_real = child.canonicalize();
    let mut rest = pom.as_str();
    while let Some(start) = rest.find("<module>") {
        rest = &rest[start + "<module>".len()..];
        let Some(end) = rest.find("</module>") else {
            break;
        };
        let module = rest[..end].trim();
        rest = &rest[end..];
        let candidate = parent.join(module);
        let same = match (candidate.canonicalize(), &child_real) {
            (Ok(a), Ok(b)) => a == *b,
            _ => candidate == child,
        };
        if same {
            return true;
        }
    }
    false
}

/// Build root for a directory containing sources. `limit` bounds the upward search
/// (the Git worktree root, or the project root outside Git). `override_root` wins when it contains `start`.
pub fn build_root_for(
    start: &Path,
    limit: &Path,
    override_root: Option<&Path>,
) -> Option<BuildRoot> {
    if let Some(o) = override_root
        && start.starts_with(o)
    {
        let kind = if has_any(o, GRADLE_SETTINGS) || has_any(o, GRADLE_BUILD) {
            BuildKind::Gradle
        } else if o.join("pom.xml").is_file() {
            BuildKind::Maven
        } else {
            BuildKind::Plain
        };
        return Some(BuildRoot {
            root: o.to_path_buf(),
            kind,
        });
    }
    if let Some(dir) = ancestors_within(start, limit).find(|d| has_any(d, GRADLE_SETTINGS)) {
        return Some(BuildRoot {
            root: dir.to_path_buf(),
            kind: BuildKind::Gradle,
        });
    }
    if let Some(mut module) = ancestors_within(start, limit).find(|d| d.join("pom.xml").is_file()) {
        while let Some(parent) = module.parent() {
            if !parent.starts_with(limit)
                || !parent.join("pom.xml").is_file()
                || !pom_lists_module(parent, module)
            {
                break;
            }
            module = parent;
        }
        return Some(BuildRoot {
            root: module.to_path_buf(),
            kind: BuildKind::Maven,
        });
    }
    if let Some(dir) = ancestors_within(start, limit).find(|d| has_any(d, GRADLE_BUILD)) {
        return Some(BuildRoot {
            root: dir.to_path_buf(),
            kind: BuildKind::Gradle,
        });
    }
    None
}

const NODE_FILES: &[&str] = &["package.json", "tsconfig.json", "jsconfig.json"];

/// The root of a TypeScript server: the outermost folder from `start` up to `limit` with
/// `package.json`, `tsconfig.json` or `jsconfig.json`, so a monorepo gets one server; else `limit`.
/// `None` for a folder outside `limit`, such as the `lib` folder of the TypeScript install.
pub fn node_root(start: &Path, limit: &Path) -> Option<BuildRoot> {
    if !start.starts_with(limit) {
        return None;
    }
    let (root, kind) = match ancestors_within(start, limit)
        .filter(|d| has_any(d, NODE_FILES))
        .last()
    {
        Some(dir) => (dir, BuildKind::Node),
        None => (limit, BuildKind::Plain),
    };
    Some(BuildRoot {
        root: root.to_path_buf(),
        kind,
    })
}

/// The root of rust-analyzer, as Cargo finds it: the nearest folder from `start` up to `limit`
/// whose `Cargo.toml` makes a workspace; else the nearest folder with `Cargo.toml`.
pub fn cargo_root(start: &Path, limit: &Path) -> Option<BuildRoot> {
    let crates: Vec<&Path> = ancestors_within(start, limit)
        .filter(|d| d.join("Cargo.toml").is_file())
        .collect();
    let root = crates.iter().find(|d| is_workspace(d)).or(crates.first())?;
    Some(BuildRoot {
        root: root.to_path_buf(),
        kind: BuildKind::Cargo,
    })
}

fn is_workspace(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|text| {
        text.lines()
            .map(str::trim)
            .any(|l| l == "[workspace]" || l.starts_with("[workspace."))
    })
}

/// Files whose change requires a build re-import.
pub fn is_build_file(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some(
            "pom.xml"
                | "build.gradle"
                | "build.gradle.kts"
                | "settings.gradle"
                | "settings.gradle.kts"
                | "gradle.properties"
                | "libs.versions.toml"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(p: &Path, content: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    #[test]
    fn maven_reactor_climbs_through_listed_modules_only() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        touch(
            &r.join("pom.xml"),
            "<project><modules><module>core</module><!-- <module>legacy</module> --><module>util lib</module></modules></project>",
        );
        touch(&r.join("core/pom.xml"), "<project/>");
        touch(&r.join("util lib/pom.xml"), "<project/>");
        touch(&r.join("standalone/pom.xml"), "<project/>");
        touch(&r.join("legacy/pom.xml"), "<project/>");
        let src = r.join("core/src/main/java/p");
        fs::create_dir_all(&src).unwrap();
        assert_eq!(
            build_root_for(&src, r, None),
            Some(BuildRoot {
                root: r.to_path_buf(),
                kind: BuildKind::Maven
            })
        );
        assert_eq!(
            build_root_for(&r.join("util lib"), r, None).unwrap().root,
            r
        );
        // Not listed as a module (or only in a comment): separate import boundary.
        assert_eq!(
            build_root_for(&r.join("standalone"), r, None).unwrap().root,
            r.join("standalone")
        );
        assert_eq!(
            build_root_for(&r.join("legacy"), r, None).unwrap().root,
            r.join("legacy")
        );
        // The limit stops the climb.
        assert_eq!(
            build_root_for(&src, &r.join("core"), None).unwrap().root,
            r.join("core")
        );
    }

    #[test]
    fn gradle_settings_root_wins_and_override_applies() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        touch(&r.join("settings.gradle.kts"), "include(\"app\", \"lib\")");
        touch(&r.join("app/build.gradle.kts"), "");
        let src = r.join("app/src/main/kotlin");
        fs::create_dir_all(&src).unwrap();
        let found = build_root_for(&src, r, None).unwrap();
        assert_eq!(
            found,
            BuildRoot {
                root: r.to_path_buf(),
                kind: BuildKind::Gradle
            }
        );
        assert_eq!(
            found.label(),
            format!("{} (Gradle)", r.file_name().unwrap().to_string_lossy())
        );
        let o = r.join("app");
        assert_eq!(build_root_for(&src, r, Some(&o)).unwrap().root, o);
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(build_root_for(plain.path(), plain.path(), None), None);
        assert!(is_build_file(Path::new("/x/pom.xml")));
        assert!(!is_build_file(Path::new("/x/A.java")));
    }

    #[test]
    fn typescript_uses_the_outermost_package_folder_or_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        touch(&p.join("package.json"), "{}");
        touch(&p.join("web/package.json"), "{}");
        touch(&p.join("web/tsconfig.json"), "{}");
        touch(&p.join("web/src/a.ts"), "");
        let root = |root: &Path, kind| {
            Some(BuildRoot {
                root: root.to_path_buf(),
                kind,
            })
        };
        assert_eq!(node_root(&p.join("web/src"), p), root(p, BuildKind::Node));
        let other = tempfile::tempdir().unwrap();
        let q = other.path();
        touch(&q.join("src/a.ts"), "");
        assert_eq!(node_root(&q.join("src"), q), root(q, BuildKind::Plain));
        touch(&q.join("jsconfig.json"), "{}");
        assert_eq!(node_root(&q.join("src"), q), root(q, BuildKind::Node));
    }

    #[test]
    fn a_typescript_file_outside_the_project_gets_no_root() {
        // lib.dom.d.ts in the TypeScript install, reached by Definition on `console.log`.
        let project = tempfile::tempdir().unwrap();
        touch(&project.path().join("package.json"), "{}");
        let install = tempfile::tempdir().unwrap();
        touch(&install.path().join("lib/lib.dom.d.ts"), "");
        assert_eq!(node_root(&install.path().join("lib"), project.path()), None);
    }

    #[test]
    fn a_crate_with_its_own_workspace_inside_another_workspace_is_its_own_root() {
        // `cargo fuzz init` writes `[workspace] members = ["."]` into fuzz/Cargo.toml.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        touch(
            &p.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        );
        touch(
            &p.join("fuzz/Cargo.toml"),
            "[package]\nname = \"a-fuzz\"\n\n[workspace]\nmembers = [\".\"]\n",
        );
        touch(&p.join("fuzz/fuzz_targets/t.rs"), "");
        assert_eq!(
            cargo_root(&p.join("fuzz/fuzz_targets"), p),
            Some(BuildRoot {
                root: p.join("fuzz"),
                kind: BuildKind::Cargo,
            })
        );
    }

    #[test]
    fn rust_uses_the_cargo_workspace_or_the_nearest_crate() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        touch(
            &p.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        );
        touch(&p.join("crates/a/Cargo.toml"), "[package]\nname = \"a\"\n");
        touch(&p.join("crates/a/src/lib.rs"), "");
        let cargo = |root: &Path| {
            Some(BuildRoot {
                root: root.to_path_buf(),
                kind: BuildKind::Cargo,
            })
        };
        assert_eq!(cargo_root(&p.join("crates/a/src"), p), cargo(p));
        // A `[workspace.…]` table alone also makes a workspace.
        touch(
            &p.join("Cargo.toml"),
            "[workspace.dependencies]\nserde = \"1\"\n",
        );
        assert_eq!(cargo_root(&p.join("crates/a/src"), p), cargo(p));
        let other = tempfile::tempdir().unwrap();
        let q = other.path();
        touch(&q.join("crates/b/Cargo.toml"), "[package]\nname = \"b\"\n");
        touch(&q.join("crates/b/src/lib.rs"), "");
        assert_eq!(
            cargo_root(&q.join("crates/b/src"), q),
            cargo(&q.join("crates/b"))
        );
        assert_eq!(cargo_root(&q.join("docs"), q), None);
    }
}
