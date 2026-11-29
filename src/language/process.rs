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

use crate::platform::peek_exit;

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

/// A running server process and the lock on its state directory. Dropping it KILLs the
/// process group, then reaps the leader, then releases the state lock.
#[derive(Debug)]
pub struct ServerProcess {
    pub child: Child,
    pub pgid: i32,
    _lock: StateLock,
}

impl ServerProcess {
    pub fn new(child: Child, lock: StateLock) -> Self {
        let pgid = child.id() as i32;
        if let Ok(mut g) = GROUPS.lock() {
            g.push(pgid);
        }
        Self {
            child,
            pgid,
            _lock: lock,
        }
    }

    /// Stops the whole process group: TERM, wait up to `grace` for the leader, then drop.
    /// Blocks for at most `grace`.
    pub fn terminate(self, grace: Duration) {
        // SAFETY: plain libc call on the process group this struct owns (leader not yet reaped).
        unsafe {
            libc::killpg(self.pgid, libc::SIGTERM);
        }
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline && peek_exit(self.pgid).is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        if group_exists(self.pgid) {
            // SAFETY: the leader is not reaped yet, so the id still names this group.
            unsafe {
                libc::killpg(self.pgid, libc::SIGKILL);
            }
        }
        // Forget the group before reaping: after the reap its id may be reused.
        if let Ok(mut g) = GROUPS.lock() {
            g.retain(|p| *p != self.pgid);
        }
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};

    /// A killed child of the shell stays a zombie until launchd reaps it, which can take a
    /// moment under load.
    fn group_is_gone(pgid: i32) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        while group_exists(pgid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        !group_exists(pgid)
    }

    /// Locks `base` again. Another test's child can hold a copy of the lock's descriptor for a
    /// moment between its fork and its exec, so this waits briefly.
    fn relock(base: &Path) -> PathBuf {
        StateLock::acquire(base, Duration::from_secs(1))
            .unwrap()
            .dir
    }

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
        assert!(group_is_gone(pgid), "processes of the group survived");
        // The lock was released: the same directory can be locked again.
        assert_eq!(relock(&dir.path().join("s")), dir.path().join("s"));
    }

    #[test]
    fn dropping_a_server_process_stops_it_and_frees_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("s");
        let lock = StateLock::acquire(&base, Duration::ZERO).unwrap();
        let server = ServerProcess::new(spawn_group("sleep 30"), lock);
        let pgid = server.pgid;
        drop(server);
        assert!(group_is_gone(pgid), "the server outlived its handle");
        assert_eq!(relock(&base), base);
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
