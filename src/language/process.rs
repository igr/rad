//! Ownership of language-server processes and their state-directory locks.
//!
//! A server runs as the leader of its own process group. RAD signals only that group, and it
//! reaps the leader only after the final group kill: an unreaped leader keeps the group id from
//! being reused, so a signal can never reach an unrelated program.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

/// Exclusive `flock` on a server state directory. Dropping it releases the lock.
#[derive(Debug)]
pub struct StateLock {
    _file: File,
    pub dir: PathBuf,
}

fn try_lock(dir: &Path) -> Result<Option<StateLock>, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot create {}: {e}", crate::platform::tilde(dir)))?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(".rad-lock"))
        .map_err(|e| e.to_string())?;
    // SAFETY: flock on a file descriptor we own.
    let ok = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    Ok(ok.then(|| StateLock {
        _file: file,
        dir: dir.to_path_buf(),
    }))
}

impl StateLock {
    /// Locks `base`, waiting up to `wait` (a restarting server releases it shortly).
    /// If another RAD instance keeps it, a sibling directory is used instead.
    pub fn acquire(base: &Path, wait: Duration) -> Result<StateLock, String> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(lock) = try_lock(base)? {
                return Ok(lock);
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        for n in 1..8 {
            let dir = PathBuf::from(format!("{}-{n}", base.display()));
            if let Some(lock) = try_lock(&dir)? {
                return Ok(lock);
            }
        }
        Err("all language server state directories are in use by other RAD instances".into())
    }

    /// Deletes everything in the locked directory except the lock file (re-import).
    pub fn wipe(&self) -> std::io::Result<()> {
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            if entry.file_name() == ".rad-lock" {
                continue;
            }
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                std::fs::remove_dir_all(&path)?;
            } else {
                std::fs::remove_file(&path)?;
            }
        }
        Ok(())
    }
}

/// True while the leader has exited but was not reaped, or is still running.
fn group_exists(pgid: i32) -> bool {
    // SAFETY: signal 0 only checks for existence.
    unsafe { libc::killpg(pgid, 0) == 0 }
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

/// Process groups of running servers whose leaders are not reaped yet. Only these may be
/// signalled at app exit.
static GROUPS: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// Kills every registered server group (used on app quit, where waiting is not possible).
pub fn kill_all_registered() {
    let groups = GROUPS
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    for pgid in groups {
        // SAFETY: registered leaders are unreaped, so these ids still name RAD's groups.
        unsafe {
            libc::killpg(pgid, libc::SIGKILL);
        }
    }
}

/// A running server process and the lock on its state directory.
#[derive(Debug)]
pub struct ServerProcess {
    pub child: Child,
    pub pgid: i32,
    pub lock: StateLock,
}

impl ServerProcess {
    pub fn new(child: Child, lock: StateLock) -> Self {
        let pgid = child.id() as i32;
        if let Ok(mut g) = GROUPS.lock() {
            g.push(pgid);
        }
        Self { child, pgid, lock }
    }

    /// Stops the whole process group: TERM, wait up to `grace` for the leader, then KILL the
    /// group, then reap the leader. Releases the state lock last. Blocks for at most `grace`.
    pub fn terminate(mut self, grace: Duration) {
        // SAFETY: plain libc calls on the process group this struct owns (leader not yet reaped).
        unsafe {
            libc::killpg(self.pgid, libc::SIGTERM);
        }
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline && peek_exit(self.pgid).is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
        if group_exists(self.pgid) {
            unsafe {
                libc::killpg(self.pgid, libc::SIGKILL);
            }
        }
        // Forget the group before reaping: after the reap its id may be reused.
        if let Ok(mut g) = GROUPS.lock() {
            g.retain(|p| *p != self.pgid);
        }
        let _ = self.child.wait();
        drop(self.lock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};

    fn spawn_group(script: &str) -> Child {
        Command::new("/bin/sh")
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap()
    }

    #[test]
    fn lock_is_released_on_drop_and_waits_briefly() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("state");
        let first = StateLock::acquire(&base, Duration::ZERO).unwrap();
        assert_eq!(first.dir, base);
        // While held, a second acquirer falls back to a sibling after the wait.
        let second = StateLock::acquire(&base, Duration::from_millis(100)).unwrap();
        assert_ne!(second.dir, base);
        drop(second);
        // Released by another thread shortly: the waiter gets the same directory.
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(first);
        });
        let again = StateLock::acquire(&base, Duration::from_secs(5)).unwrap();
        assert_eq!(again.dir, base);
        releaser.join().unwrap();
        std::fs::write(base.join("index.db"), b"x").unwrap();
        std::fs::create_dir_all(base.join("system/log")).unwrap();
        again.wipe().unwrap();
        let left: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from(".rad-lock")]);
    }

    #[test]
    fn terminate_stops_the_whole_group_even_when_term_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let lock = StateLock::acquire(&dir.path().join("s"), Duration::ZERO).unwrap();
        // The leader ignores TERM and has a background child in the same group.
        let child = spawn_group("trap '' TERM; sleep 30 & sleep 30; wait");
        let server = ServerProcess::new(child, lock);
        let pgid = server.pgid;
        std::thread::sleep(Duration::from_millis(200));
        assert!(group_exists(pgid));
        let started = Instant::now();
        server.terminate(Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(!group_exists(pgid), "processes of the group survived");
        // The lock was released: the same directory can be locked again at once.
        assert_eq!(
            StateLock::acquire(&dir.path().join("s"), Duration::ZERO)
                .unwrap()
                .dir,
            dir.path().join("s")
        );
    }

    #[test]
    fn crashed_leader_is_peeked_without_reaping() {
        let mut child = spawn_group("exit 3");
        let pid = child.id() as i32;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut status = None;
        while status.is_none() && Instant::now() < deadline {
            status = peek_exit(pid);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(status.as_deref(), Some("exit status 3"));
        // Peeking twice works and does not reap: the zombie keeps its pid (and group id) reserved
        // until RAD reaps it after the final group kill.
        assert_eq!(peek_exit(pid).as_deref(), Some("exit status 3"));
        assert_eq!(child.wait().unwrap().code(), Some(3));
        assert_eq!(peek_exit(pid), None);
    }
}
