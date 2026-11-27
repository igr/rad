//! macOS process environment helpers.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The user's configured login shell from the password database, then `$SHELL`.
pub fn user_login_shell() -> PathBuf {
    // SAFETY: getpwuid returns a pointer into static storage or null; we copy the string at once.
    let from_passwd = unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_shell.is_null() {
            None
        } else {
            let shell = CStr::from_ptr((*pw).pw_shell)
                .to_string_lossy()
                .into_owned();
            (!shell.is_empty()).then(|| PathBuf::from(shell))
        }
    };
    from_passwd
        .or_else(|| std::env::var_os("SHELL").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/bin/zsh"))
}

/// Environment of a login shell, used to resolve executables when RAD was started from Finder.
#[derive(Clone, Debug, Default)]
pub struct LoginEnvironment {
    pub vars: BTreeMap<String, String>,
    pub error: Option<String>,
}

impl LoginEnvironment {
    pub fn path_dirs(&self) -> Vec<PathBuf> {
        let path = self
            .vars
            .get("PATH")
            .cloned()
            .or_else(|| std::env::var("PATH").ok())
            .unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into());
        std::env::split_paths(&path).collect()
    }

    pub fn path_var(&self) -> Option<&str> {
        self.vars.get("PATH").map(String::as_str)
    }
}

/// Runs `shell -l -c /usr/bin/env -0` with a timeout and parses the result.
pub fn resolve_login_environment(shell: &Path, timeout: Duration) -> LoginEnvironment {
    let child = Command::new(shell)
        .args(["-l", "-c", "/usr/bin/env -0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .current_dir(std::env::var_os("HOME").unwrap_or_else(|| "/".into()))
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            return LoginEnvironment {
                vars: BTreeMap::new(),
                error: Some(format!("cannot start {}: {e}", tilde(shell))),
            };
        }
    };
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut out) = stdout {
            let _ = std::io::Read::read_to_end(&mut out, &mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return LoginEnvironment {
                    vars: BTreeMap::new(),
                    error: Some(format!(
                        "{} did not report its environment within {}s",
                        tilde(shell),
                        timeout.as_secs()
                    )),
                };
            }
        }
    }
    let bytes = reader.join().unwrap_or_default();
    LoginEnvironment {
        vars: parse_env0(&bytes),
        error: None,
    }
}

pub fn parse_env0(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    for (ix, item) in bytes.split(|b| *b == 0).enumerate() {
        let item = String::from_utf8_lossy(item);
        // Shell startup output can only precede the first entry; later entries are taken whole,
        // so a multi-line value cannot smuggle in another variable.
        let item = if ix == 0 {
            item.rsplit('\n').next().unwrap_or_default().to_string()
        } else {
            item.into_owned()
        };
        if let Some((k, v)) = item.split_once('=')
            && !k.is_empty()
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            vars.insert(k.to_string(), v.to_string());
        }
    }
    vars
}

pub fn is_executable(path: &Path) -> bool {
    path.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Finds `name` the way a shell would. Names containing `/` are resolved against `cwd`.
pub fn find_executable(name: &str, dirs: &[PathBuf], cwd: &Path) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.contains('/') {
        let p = if Path::new(name).is_absolute() {
            PathBuf::from(name)
        } else {
            cwd.join(name)
        };
        return is_executable(&p).then_some(p);
    }
    dirs.iter()
        .map(|d| d.join(name))
        .find(|candidate| is_executable(candidate))
}

/// `path` for display, with the home folder shown as `~`.
pub fn tilde(path: &Path) -> String {
    match std::env::var_os("HOME") {
        Some(home) => tilde_in(path, Path::new(&home)),
        None => path.display().to_string(),
    }
}

fn tilde_in(path: &Path, home: &Path) -> String {
    // A home of "/" or "" would match every path.
    if home.parent().is_none() {
        return path.display().to_string();
    }
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_folder_is_shown_as_tilde() {
        let home = Path::new("/Users/me");
        let shown = |path: &str, home: &str| tilde_in(Path::new(path), Path::new(home));
        assert_eq!(tilde_in(Path::new("/Users/me/prj/rad"), home), "~/prj/rad");
        assert_eq!(tilde_in(home, home), "~");
        assert_eq!(shown("/Users/me/x", "/Users/me/"), "~/x");
        assert_eq!(shown("/Users/mel/x", "/Users/me"), "/Users/mel/x");
        assert_eq!(shown("/opt/tools", "/Users/me"), "/opt/tools");
        assert_eq!(shown("/Users/me/x", "/"), "/Users/me/x");
        assert_eq!(shown("/Users/me/x", ""), "/Users/me/x");
    }

    #[test]
    fn parses_env0_with_leading_noise_and_multiline_values() {
        let bytes = b"Welcome!\nPATH=/a:/b\0MULTI=line1\nline2\0=bad\0EMPTY=\0";
        let vars = parse_env0(bytes);
        assert_eq!(vars.get("PATH").map(String::as_str), Some("/a:/b"));
        assert_eq!(vars.get("EMPTY").map(String::as_str), Some(""));
        assert!(!vars.contains_key(""));
        assert_eq!(vars.get("MULTI").map(String::as_str), Some("line1\nline2"));
    }

    #[test]
    fn multi_line_values_cannot_inject_variables() {
        let bytes = b"motd line\nPATH=/good\0FOO=a\nPATH=/evil\0LAST=1\0";
        let vars = parse_env0(bytes);
        assert_eq!(vars.get("PATH").map(String::as_str), Some("/good"));
        assert_eq!(vars.get("FOO").map(String::as_str), Some("a\nPATH=/evil"));
        assert_eq!(vars.get("LAST").map(String::as_str), Some("1"));
    }

    #[test]
    fn finds_executables_in_dirs_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let tool = bin.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let plain = bin.join("plain");
        std::fs::write(&plain, "x").unwrap();
        let dirs = vec![PathBuf::from("/nonexistent"), bin.clone()];
        assert_eq!(
            find_executable("tool", &dirs, dir.path()),
            Some(tool.clone())
        );
        assert_eq!(find_executable("plain", &dirs, dir.path()), None);
        assert_eq!(
            find_executable("bin/tool", &[], dir.path()),
            Some(tool.clone())
        );
        assert_eq!(find_executable("", &dirs, dir.path()), None);
    }

    #[test]
    fn login_environment_reports_path() {
        let env = resolve_login_environment(Path::new("/bin/sh"), Duration::from_secs(10));
        assert!(env.error.is_none(), "{:?}", env.error);
        assert!(env.path_var().is_some());
    }

    /// Simulates a Finder launch: run with `env -i HOME=$HOME PATH=/usr/bin:/bin:/usr/sbin:/sbin`.
    #[test]
    #[ignore = "depends on the user's login shell and installed tools"]
    fn live_finder_environment_finds_user_tools() {
        let shell = user_login_shell();
        let env = resolve_login_environment(&shell, Duration::from_secs(20));
        assert!(env.error.is_none(), "{:?}", env.error);
        let dirs = env.path_dirs();
        for tool in ["claude", "jdtls", "git"] {
            let found = find_executable(tool, &dirs, Path::new("/"));
            println!("{tool}: {found:?}");
            assert!(
                found.is_some(),
                "{tool} not found through {} PATH",
                shell.display()
            );
        }
        println!("process PATH: {:?}", std::env::var("PATH"));
    }
}
