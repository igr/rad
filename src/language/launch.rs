//! How RAD starts each language server, kept free of UI code so it can be tested headless.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use super::build_root::BuildRoot;
use super::settings::{LanguageSettings, ServerCommand, resolve};
use super::{Backend, ServerKey};
use crate::browse::document::file_uri;

/// Minimum Java runtime for the pinned JDT LS (1.63 needs Java 25).
pub const JDT_MIN_JAVA: u32 = 25;

/// Major version from a JDK home's `release` file.
pub fn java_major(home: &Path) -> Option<u32> {
    let release = std::fs::read_to_string(home.join("release")).ok()?;
    let line = release.lines().find(|l| l.starts_with("JAVA_VERSION="))?;
    let v = line.trim_start_matches("JAVA_VERSION=").trim_matches('"');
    let first = v.split(['.', '-', '+']).next()?;
    let major: u32 = first.parse().ok()?;
    // Old style "1.8.0" means 8.
    if major == 1 {
        v.split('.').nth(1)?.parse().ok()
    } else {
        Some(major)
    }
}

/// Finds an installed JDK with at least `min` as its major version.
pub fn find_java_home(min: u32) -> Option<PathBuf> {
    let out = Command::new("/usr/libexec/java_home")
        .args(["-v", &format!("{min}+")])
        .output()
        .ok()?;
    let home = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    // java_home falls back to any JDK when none matches, so check the version.
    (out.status.success() && java_major(&home).is_some_and(|m| m >= min)).then_some(home)
}

/// Everything needed to start one server process.
#[derive(Debug)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, OsString)>,
    pub cwd: PathBuf,
    pub init_options: Value,
    /// Where the server keeps its own state (outside the user's project).
    pub state_dir: PathBuf,
}

impl LaunchPlan {
    pub fn command(&self) -> Command {
        let mut c = Command::new(&self.program);
        c.args(&self.args).current_dir(&self.cwd);
        for (k, v) in &self.env {
            c.env(k, v);
        }
        c
    }
}

pub(super) fn command_for(settings: &LanguageSettings, backend: Backend) -> &ServerCommand {
    match backend {
        Backend::Java => &settings.java,
        Backend::Kotlin => &settings.kotlin,
        Backend::TypeScript => &settings.typescript,
        Backend::Rust => &settings.rust,
    }
}

/// Builds the launch for `key`. `state_dir` is a locked, per-build-root directory.
pub fn launch_plan(
    key: &ServerKey,
    settings: &LanguageSettings,
    state_dir: &Path,
    path_dirs: &[PathBuf],
    login_path: Option<&str>,
) -> Result<LaunchPlan, String> {
    let cmd = command_for(settings, key.backend);
    let program = resolve(cmd, path_dirs).map_err(|e| {
        format!(
            "{} executable: {e}. Choose the executable in Language Settings.",
            key.backend.name()
        )
    })?;
    let mut args: Vec<OsString> = Vec::new();
    let mut env: Vec<(String, OsString)> = Vec::new();
    if let Some(path) = login_path {
        env.push(("PATH".into(), path.into()));
    }
    let init_options = match key.backend {
        Backend::Java => {
            let java_home = match &cmd.java_home {
                Some(h) => h.clone(),
                None => find_java_home(JDT_MIN_JAVA).ok_or_else(|| {
                    format!(
                        "JDT LS needs Java {JDT_MIN_JAVA} or newer to run, and none was found. Install one, or set its home in Language Settings."
                    )
                })?,
            };
            match java_major(&java_home) {
                Some(m) if m >= JDT_MIN_JAVA => {}
                Some(m) => {
                    return Err(format!(
                        "JDT LS needs Java {JDT_MIN_JAVA} or newer to run; {} is Java {m}.",
                        crate::platform::tilde(&java_home)
                    ));
                }
                None => {
                    return Err(format!(
                        "{} is not a JDK home.",
                        crate::platform::tilde(&java_home)
                    ));
                }
            }
            env.push(("JAVA_HOME".into(), java_home.into_os_string()));
            // Also through the JVM itself, in case the chosen launcher ignores --jvm-arg.
            let mut opts = std::env::var("JDK_JAVA_OPTIONS").unwrap_or_default();
            if !opts.is_empty() {
                opts.push(' ');
            }
            opts.push_str("-Djava.import.generatesMetadataFilesAtProjectRoot=false");
            env.push(("JDK_JAVA_OPTIONS".into(), opts.into()));
            // Keep .project/.classpath/.settings out of the user's project (JVM property only).
            args.push("--jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false".into());
            args.extend(cmd.args.iter().map(OsString::from));
            args.push("-configuration".into());
            args.push(state_dir.join("config").into_os_string());
            args.push("-data".into());
            args.push(state_dir.join("data").into_os_string());
            jdt_init_options(&key.build)
        }
        Backend::Kotlin => {
            if let Some(h) = &cmd.java_home {
                env.push(("JAVA_HOME".into(), h.clone().into_os_string()));
            }
            args.push("--stdio".into());
            let mut system = OsString::from("--system-path=");
            system.push(state_dir.join("system"));
            args.push(system);
            args.extend(cmd.args.iter().map(OsString::from));
            json!({"indexDir": state_dir.join("index").display().to_string()})
        }
        Backend::TypeScript => {
            args.push("--lsp".into());
            args.push("--stdio".into());
            args.extend(cmd.args.iter().map(OsString::from));
            json!({})
        }
        Backend::Rust => {
            args.extend(cmd.args.iter().map(OsString::from));
            rust_analyzer_settings(state_dir)
        }
    };
    Ok(LaunchPlan {
        program,
        args,
        env,
        cwd: key.build.root.clone(),
        init_options,
        state_dir: state_dir.to_path_buf(),
    })
}

pub fn jdt_settings() -> Value {
    json!({
        "java": {
            "autobuild": {"enabled": false},
            "import": {
                "generatesMetadataFilesAtProjectRoot": false,
                "maven": {"enabled": true},
                "gradle": {"enabled": true, "wrapper": {"enabled": true}},
                "exclusions": ["**/node_modules/**", "**/.metadata/**", "**/archetype-resources/**", "**/META-INF/maven/**"]
            },
            "configuration": {"updateBuildConfiguration": "automatic"},
            "maven": {"downloadSources": true},
            "eclipse": {"downloadSources": true},
            "references": {"includeDecompiledSources": true},
            "format": {"enabled": false},
            "signatureHelp": {"enabled": false},
            "completion": {"enabled": false}
        }
    })
}

/// rust-analyzer's settings: it builds into the server's state directory in RAD's cache, not into
/// the project's `target/`, and runs no `cargo check` on save, because RAD shows no diagnostics.
pub fn rust_analyzer_settings(state_dir: &Path) -> Value {
    json!({"cargo": {"targetDir": state_dir.join("target")}, "checkOnSave": false})
}

/// The answer to `workspace/configuration`: RAD's JDT settings for the `java` sections, and
/// rust-analyzer's settings for its own section.
pub fn configuration_reply(backend: Backend, state_dir: &Path, params: &Value) -> Value {
    let settings = jdt_settings();
    params["items"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|item| match (backend, item["section"].as_str()) {
            (Backend::Java, Some(section)) if section == "java" || section.starts_with("java.") => {
                settings
                    .pointer(&format!("/{}", section.replace('.', "/")))
                    .cloned()
                    .unwrap_or(Value::Null)
            }
            (Backend::Rust, Some("rust-analyzer")) => rust_analyzer_settings(state_dir),
            _ => Value::Null,
        })
        .collect()
}

fn jdt_init_options(build: &BuildRoot) -> Value {
    let root_uri = file_uri(&build.root).map(|u| u.as_str().to_string());
    json!({
        "bundles": [],
        "workspaceFolders": [root_uri],
        "settings": jdt_settings(),
        "extendedClientCapabilities": {
            "classFileContentsSupport": true,
            "shouldLanguageServerExitOnShutdown": true,
            "progressReportProvider": false
        },
    })
}

pub fn initialize_params(key: &ServerKey, init_options: &Value) -> Value {
    let root_uri = file_uri(&key.build.root).map(|u| u.as_str().to_string());
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": "RAD", "version": env!("CARGO_PKG_VERSION")},
        "rootUri": root_uri,
        "rootPath": key.build.root.display().to_string(),
        "workspaceFolders": [{"uri": root_uri, "name": key.build.label()}],
        "initializationOptions": init_options,
        "capabilities": {
            "general": {"positionEncodings": ["utf-16"]},
            "workspace": {
                "configuration": true,
                "workspaceFolders": true,
                "applyEdit": false,
                "didChangeWatchedFiles": {"dynamicRegistration": false},
            },
            "textDocument": {
                "synchronization": {"dynamicRegistration": false, "didSave": false, "willSave": false},
                "definition": {"linkSupport": true},
                "references": {},
                "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                "publishDiagnostics": {},
            },
            "window": {"workDoneProgress": true, "showMessage": {}},
        },
    })
}

/// Explains an early server exit from the files it left behind.
pub fn diagnose_exit(backend: Backend, state_dir: &Path) -> Option<String> {
    match backend {
        Backend::Java => {
            let config = state_dir.join("config");
            let mut logs: Vec<PathBuf> = std::fs::read_dir(&config)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "log"))
                .collect();
            logs.sort();
            let text = std::fs::read_to_string(logs.last()?).ok()?;
            if text.contains("osgi.ee") && text.contains("JavaSE") {
                return Some(format!(
                    "JDT LS could not start on this Java runtime; it needs Java {JDT_MIN_JAVA} or newer. Log: {}",
                    crate::platform::tilde(logs.last()?)
                ));
            }
            None
        }
        Backend::Kotlin => {
            let log = state_dir.join("system/log/intellij-server.log");
            let text = std::fs::read_to_string(&log).ok()?;
            if text.contains("Another language server already uses the instance directory") {
                return Some("Another Kotlin LSP already uses this state directory.".into());
            }
            None
        }
        Backend::TypeScript => {
            Some("it needs TypeScript 7 or newer: npm install -g typescript".into())
        }
        Backend::Rust => {
            Some("if it is rustup's proxy, install it: rustup component add rust-analyzer".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::build_root::BuildKind;

    fn key(backend: Backend, root: &Path) -> ServerKey {
        ServerKey {
            backend,
            build: BuildRoot {
                root: root.to_path_buf(),
                kind: BuildKind::Maven,
            },
        }
    }

    #[test]
    fn java_major_reads_release_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("release"), "JAVA_VERSION=\"25.0.2\"\n").unwrap();
        assert_eq!(java_major(dir.path()), Some(25));
        std::fs::write(dir.path().join("release"), "JAVA_VERSION=\"1.8.0_462\"\n").unwrap();
        assert_eq!(java_major(dir.path()), Some(8));
        assert_eq!(java_major(&dir.path().join("missing")), None);
    }

    #[test]
    fn jdt_launch_keeps_state_outside_the_project_and_checks_java() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let exe = bin.join("jdtls");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let old = dir.path().join("jdk17");
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("release"), "JAVA_VERSION=\"17.0.1\"\n").unwrap();
        let new = dir.path().join("jdk25");
        std::fs::create_dir(&new).unwrap();
        std::fs::write(new.join("release"), "JAVA_VERSION=\"25.0.2\"\n").unwrap();
        let project = dir.path().join("project");
        let state = dir.path().join("state");
        let mut settings = LanguageSettings::default();
        settings.java.java_home = Some(old);
        let err = launch_plan(
            &key(Backend::Java, &project),
            &settings,
            &state,
            std::slice::from_ref(&bin),
            None,
        )
        .unwrap_err();
        assert!(err.contains("Java 25"), "{err}");
        settings.java.java_home = Some(new.clone());
        let plan = launch_plan(
            &key(Backend::Java, &project),
            &settings,
            &state,
            &[bin],
            Some("/usr/bin"),
        )
        .unwrap();
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args[0],
            "--jvm-arg=-Djava.import.generatesMetadataFilesAtProjectRoot=false"
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "-data" && Path::new(&w[1]).starts_with(&state))
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "-configuration" && Path::new(&w[1]).starts_with(&state))
        );
        assert!(
            plan.env
                .iter()
                .any(|(k, v)| k == "JAVA_HOME" && Path::new(v) == new)
        );
        // Backstop for launchers that ignore --jvm-arg: the JVM reads JDK_JAVA_OPTIONS itself.
        assert!(plan.env.iter().any(|(k, v)| {
            k == "JDK_JAVA_OPTIONS"
                && v.to_string_lossy()
                    .contains("-Djava.import.generatesMetadataFilesAtProjectRoot=false")
        }));
        assert_eq!(
            plan.init_options["settings"]["java"]["autobuild"]["enabled"],
            false
        );
        assert_eq!(
            plan.init_options["extendedClientCapabilities"]["classFileContentsSupport"],
            true
        );
    }

    #[test]
    fn kotlin_launch_moves_index_and_system_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("intellij-server");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let mut settings = LanguageSettings::default();
        settings.kotlin.command = exe.display().to_string();
        let state = dir.path().join("state");
        let plan = launch_plan(
            &key(Backend::Kotlin, dir.path()),
            &settings,
            &state,
            &[],
            None,
        )
        .unwrap();
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[0], "--stdio");
        assert_eq!(
            args[1],
            format!("--system-path={}", state.join("system").display())
        );
        assert_eq!(
            plan.init_options["indexDir"],
            state.join("index").display().to_string()
        );
        let missing = LanguageSettings::default();
        assert!(
            launch_plan(
                &key(Backend::Kotlin, dir.path()),
                &missing,
                &state,
                &[],
                None
            )
            .is_err()
        );
    }

    #[test]
    fn configuration_reply_answers_java_sections_for_jdt_only() {
        let params = json!({"items": [
            {"section": "java"},
            {"section": "java.import.gradle"},
            {"section": "java.nope"},
            {"section": "kotlin"},
            {}
        ]});
        let java = jdt_settings()["java"].clone();
        let state = Path::new("/state");
        assert_eq!(
            configuration_reply(Backend::Java, state, &params),
            json!([java, java["import"]["gradle"], null, null, null])
        );
        assert_eq!(
            configuration_reply(Backend::Kotlin, state, &params),
            json!([null, null, null, null, null])
        );
        assert_eq!(
            configuration_reply(Backend::Java, state, &json!({})),
            json!([])
        );
    }

    fn fake_server(dir: &Path, name: &str) -> String {
        let exe = dir.join(name);
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        exe.display().to_string()
    }

    #[test]
    fn typescript_starts_as_a_language_server_over_stdio() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = LanguageSettings::default();
        settings.typescript.command = fake_server(dir.path(), "tsc");
        settings.typescript.args = vec!["--extra".into()];
        let state = dir.path().join("state");
        let key = key(Backend::TypeScript, dir.path());
        let plan = launch_plan(&key, &settings, &state, &[], None).unwrap();
        assert_eq!(
            plan.args,
            ["--lsp", "--stdio", "--extra"].map(OsString::from)
        );
        assert_eq!(plan.init_options, json!({}));
        assert_eq!(plan.cwd, dir.path());
    }

    #[test]
    fn rust_analyzer_builds_into_rads_cache_and_does_not_check_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = LanguageSettings::default();
        settings.rust.command = fake_server(dir.path(), "rust-analyzer");
        let state = dir.path().join("state");
        let key = key(Backend::Rust, dir.path());
        let plan = launch_plan(&key, &settings, &state, &[], None).unwrap();
        assert!(plan.args.is_empty());
        let expected = json!({"cargo": {"targetDir": state.join("target")}, "checkOnSave": false});
        assert_eq!(plan.init_options, expected);
        let params = json!({"items": [{"section": "rust-analyzer"}, {"section": "java"}]});
        assert_eq!(
            configuration_reply(Backend::Rust, &state, &params),
            json!([expected, null])
        );
    }

    #[test]
    fn an_early_exit_says_how_to_install_the_server() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            diagnose_exit(Backend::TypeScript, dir.path()).as_deref(),
            Some("it needs TypeScript 7 or newer: npm install -g typescript")
        );
        assert_eq!(
            diagnose_exit(Backend::Rust, dir.path()).as_deref(),
            Some("if it is rustup's proxy, install it: rustup component add rust-analyzer")
        );
    }

    #[test]
    fn diagnoses_jdt_java_version_failure() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(
            dir.path().join("config/1795.log"),
            "!MESSAGE Unresolved requirement: Require-Capability: osgi.ee; filter:=\"(&(osgi.ee=JavaSE)(version=25))\"",
        )
        .unwrap();
        assert!(
            diagnose_exit(Backend::Java, dir.path())
                .unwrap()
                .contains("Java 25")
        );
        assert!(diagnose_exit(Backend::Kotlin, dir.path()).is_none());
    }
}
