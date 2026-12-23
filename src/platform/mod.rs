//! macOS process environment helpers.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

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
    let mut command = Command::new(shell);
    command
        .args(["-l", "-c", "/usr/bin/env -0"])
        .current_dir(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
    match environment_of(command, timeout) {
        Ok(vars) => LoginEnvironment { vars, error: None },
        Err(error) => LoginEnvironment {
            vars: BTreeMap::new(),
            error: Some(error),
        },
    }
}

/// Runs `command`, which prints an environment as `env -0` does, with a timeout, and parses it.
pub fn environment_of(
    mut command: Command,
    timeout: Duration,
) -> Result<BTreeMap<String, String>, String> {
    let program = tilde(Path::new(command.get_program()));
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    let out = read_all(child.stdout.take());
    match wait_group(&mut child, timeout, &AtomicBool::new(false)) {
        Ok(Some(_)) => Ok(parse_env0(&out.bytes(Duration::from_millis(500)))),
        _ => Err(format!(
            "{program} did not report its environment within {}s",
            timeout.as_secs()
        )),
    }
}

/// Waits up to `limit` for `child`, the leader of its own process group, to end, or until `stop`
/// is set. It is watched without reaping it, so the group id stays its own until the group is
/// stopped. Then stops what is left of the group and reaps `child`. `None`: the time ran out or
/// `stop` was set.
pub fn wait_group(
    child: &mut Child,
    limit: Duration,
    stop: &AtomicBool,
) -> std::io::Result<Option<ExitStatus>> {
    let pid = child.id() as i32;
    let deadline = Instant::now() + limit;
    let mut cut_short = false;
    while peek_exit(pid).is_none() {
        if Instant::now() >= deadline || stop.load(Ordering::Relaxed) {
            cut_short = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // When cut short the whole group; otherwise helpers that outlive the command.
    unsafe { libc::killpg(pid, libc::SIGKILL) };
    let status = child.wait()?;
    Ok((!cut_short).then_some(status))
}

/// A pipe read in its own thread, so a process that keeps it open cannot block RAD.
pub struct Reader {
    buf: Arc<Mutex<Vec<u8>>>,
    thread: std::thread::JoinHandle<()>,
}

pub fn read_all(pipe: Option<impl Read + Send + 'static>) -> Reader {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let sink = buf.clone();
    let thread = std::thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return;
        };
        let mut chunk = [0u8; 64 * 1024];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => sink.lock().unwrap().extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });
    Reader { buf, thread }
}

impl Reader {
    /// What was read. Waits up to `grace` for the end of the output.
    pub fn bytes(self, grace: Duration) -> Vec<u8> {
        let end = Instant::now() + grace;
        while !self.thread.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::mem::take(&mut *self.buf.lock().unwrap())
    }

    /// What was read, trimmed. Waits up to `grace` for the end of the output.
    pub fn text(self, grace: Duration) -> String {
        String::from_utf8_lossy(&self.bytes(grace))
            .trim()
            .to_string()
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
            && is_env_name(k)
        {
            vars.insert(k.to_string(), v.to_string());
        }
    }
    vars
}

/// An environment variable name: ASCII letters, digits and `_`.
pub fn is_env_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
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

/// `s` with a leading `~/` replaced by the home folder.
pub fn expand_home(s: &str, home: Option<&Path>) -> String {
    match (s.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
        _ => s.to_string(),
    }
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

/// Exit status of a child without reaping it (`waitid` with `WNOWAIT`).
pub fn peek_exit(pid: i32) -> Option<String> {
    // SAFETY: zeroed siginfo_t is a valid out parameter for waitid.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let rc = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    // si_pid stays 0 when the child has not exited yet.
    if rc != 0 || info.si_pid == 0 {
        return None;
    }
    let status = info.si_status;
    Some(match info.si_code {
        libc::CLD_EXITED => format!("exit status {status}"),
        libc::CLD_KILLED | libc::CLD_DUMPED => format!("killed by signal {status}"),
        _ => "exited".into(),
    })
}

/// The text of an `NSString`, which can be nil.
///
/// # Safety
/// `text` is nil or a live `NSString`.
pub unsafe fn ns_text(text: *mut AnyObject) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: `text` is an `NSString`; its UTF-8 lives while the string does.
    let utf8: *const std::ffi::c_char = unsafe { msg_send![text, UTF8String] };
    (!utf8.is_null()).then(|| {
        unsafe { CStr::from_ptr(utf8) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Moves `path` to the macOS Trash (`-[NSFileManager trashItemAtURL:resultingItemURL:error:]`).
/// A symbolic link moves as a link. The error is macOS's reason.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt as _;

    let bytes = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // Not `is_dir`, which follows a link: a folder URL of a link could move the folder it points to.
    let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: the arguments match the selectors, and the objects live in this pool.
        unsafe {
            let url: *mut AnyObject = msg_send![
                class!(NSURL),
                fileURLWithFileSystemRepresentation: bytes.as_ptr(),
                isDirectory: is_dir,
                relativeToURL: std::ptr::null_mut::<AnyObject>()
            ];
            let manager: *mut AnyObject = msg_send![class!(NSFileManager), defaultManager];
            let mut error: *mut AnyObject = std::ptr::null_mut();
            let moved: bool = msg_send![
                manager,
                trashItemAtURL: url,
                resultingItemURL: std::ptr::null_mut::<*mut AnyObject>(),
                error: &mut error
            ];
            if moved {
                return Ok(());
            }
            let reason = if error.is_null() {
                None
            } else {
                ns_text(msg_send![error, localizedFailureReason])
                    .or_else(|| ns_text(msg_send![error, localizedDescription]))
            };
            Err(reason.unwrap_or_else(|| "macOS gave no reason".into()))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_to_trash_gives_the_reason_of_macos() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("ž file.txt");
        let reason = move_to_trash(&missing).unwrap_err();
        assert_ne!(reason, "macOS gave no reason");
        // The popup names the file before the reason.
        assert!(!reason.contains("ž file.txt"), "{reason}");
    }

    #[test]
    fn a_missing_string_of_macos_has_no_text() {
        // SAFETY: nil is allowed.
        assert_eq!(unsafe { ns_text(std::ptr::null_mut()) }, None);
    }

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
    fn a_leading_tilde_is_the_home_folder() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(expand_home("~/bin/tool", home), "/Users/me/bin/tool");
        assert_eq!(expand_home("~/bin/tool", None), "~/bin/tool");
        for kept in ["tool", "/opt/tool", "bin/tool", "~other/tool", "~"] {
            assert_eq!(expand_home(kept, home), kept);
        }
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
        let dirs = vec![PathBuf::from("/nonexistent"), bin];
        assert_eq!(
            find_executable("tool", &dirs, dir.path()),
            Some(tool.clone())
        );
        assert_eq!(find_executable("plain", &dirs, dir.path()), None);
        assert_eq!(find_executable("bin/tool", &[], dir.path()), Some(tool));
        assert_eq!(find_executable("", &dirs, dir.path()), None);
    }

    #[test]
    fn login_environment_reports_path() {
        let env = resolve_login_environment(Path::new("/bin/sh"), Duration::from_secs(10));
        assert!(env.error.is_none(), "{:?}", env.error);
        assert!(env.path_var().is_some());
    }

    #[test]
    fn a_background_child_that_keeps_stdout_open_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("child.pid");
        let shell = dir.path().join("shell");
        let script = format!(
            "#!/bin/sh\nsleep 30 &\necho $! > '{}'\n/usr/bin/env -0\n",
            pid_file.display()
        );
        std::fs::write(&shell, script).unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let start = std::time::Instant::now();
        let env = resolve_login_environment(&shell, Duration::from_secs(10));
        assert!(env.error.is_none(), "{:?}", env.error);
        assert!(env.path_var().is_some());
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let gone = (0..100).any(|_| {
            let alive = unsafe { libc::kill(pid, 0) } == 0;
            if alive {
                std::thread::sleep(Duration::from_millis(20));
            }
            !alive
        });
        assert!(gone, "the background child still runs");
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
