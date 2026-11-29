//! Finds the Maven reactor or Gradle settings root that a source file belongs to.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuildKind {
    Maven,
    Gradle,
    /// No build file: plain sources.
    Plain,
}

impl BuildKind {
    pub fn label(self) -> &'static str {
        match self {
            BuildKind::Maven => "Maven",
            BuildKind::Gradle => "Gradle",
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
}
