//! Review's Generate button: the diff of the checked files, and the owner's command that turns
//! it into a commit message.

use std::ffi::OsStr;
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};

use super::branch;
use super::git::{self, GitOutput, PATCH_FLAGS, PrivateIndex, os};
use super::status::GitPath;
use crate::config::MessageCommand;
use crate::platform::{LoginEnvironment, expand_home, find_executable, read_all, wait_group};

pub const DIFF_LIMIT: usize = 200 * 1024;
pub const TIME_LIMIT: Duration = Duration::from_secs(120);
/// Files a diff takes at most: their names go on Git's command line, which holds about 1 MiB.
const FILE_LIMIT: usize = 2000;

/// The checked files as Commit would commit them: each as it is on disk against HEAD (the empty
/// tree before the first commit). Reads with a private copy of the index, and the one write it
/// needs goes to a private object folder: `.git` stays as it is.
pub fn checked_diff(worktree: &Path, paths: &[GitPath], limit: usize) -> Result<String> {
    check_file_count(paths)?;
    let index = PrivateIndex::copy_of(worktree)?;
    let names: Vec<&OsStr> = paths.iter().map(|p| OsStr::from_bytes(&p.0)).collect();
    // New files show only when the index knows them. A path on neither the disk nor the index
    // would make `git add` fail.
    let on_disk: Vec<&OsStr> = names
        .iter()
        .copied()
        .filter(|n| worktree.join(n).symlink_metadata().is_ok())
        .collect();
    if !on_disk.is_empty() {
        let mut args = vec![os("add"), os("--intent-to-add"), os("--")];
        args.extend(on_disk);
        let objects = index.object_dir()?;
        git::run_with_objects(worktree, &args, 64 * 1024, &index, &objects)?.ok()?;
    }
    let base = branch::last_commit(worktree)?;
    let mut args = vec![os("diff")];
    args.extend(PATCH_FLAGS.map(os));
    args.extend([OsStr::new(&base), os("--")]);
    args.extend(names);
    let out = git::run_with(worktree, &args, limit, Some(&index))?.ok()?;
    Ok(diff_text(out))
}

/// Review's Copy Diff of rows between two commits: the files at `paths` (with `None` all of them)
/// from `base` to `head`, as Review shows them.
pub fn range_diff(
    worktree: &Path,
    base: &str,
    head: &str,
    paths: Option<&[GitPath]>,
    limit: usize,
) -> Result<String> {
    let mut args = vec![os("diff")];
    args.extend(PATCH_FLAGS.map(os));
    args.extend([OsStr::new(base), OsStr::new(head)]);
    if let Some(paths) = paths {
        check_file_count(paths)?;
        args.push(os("--"));
        args.extend(paths.iter().map(|p| OsStr::from_bytes(&p.0)));
    }
    Ok(diff_text(git::run(worktree, &args, limit)?.ok()?))
}

fn check_file_count(paths: &[GitPath]) -> Result<()> {
    if paths.len() > FILE_LIMIT {
        bail!("RAD reads the diff of at most {FILE_LIMIT} files at a time. Pick fewer files.");
    }
    Ok(())
}

/// The diff that Git printed. One over the limit ends with a note.
fn diff_text(out: GitOutput) -> String {
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.truncated {
        text.push_str("\n[RAD: the rest of the diff was cut]\n");
    }
    text
}

/// Sets its flag when dropped. The Generate task holds it, so a Commit that drops the task stops
/// the command.
pub struct StopOnDrop(pub Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Runs the owner's command in `worktree` with `diff` on stdin and returns what it prints. It
/// gets the login shell's environment, `RAD_WORKTREE` and `RAD_FILES`. When the command ends,
/// after `time_limit`, or when `stop` is set, what is left of its process group is stopped.
pub fn generate(
    command: &MessageCommand,
    env: &LoginEnvironment,
    worktree: &Path,
    files: &[GitPath],
    diff: &str,
    time_limit: Duration,
    stop: &AtomicBool,
) -> Result<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let program = program(&command.command, env, home.as_deref(), worktree)?;
    let mut cmd = Command::new(&program);
    cmd.args(&command.args).current_dir(worktree);
    if !env.vars.is_empty() {
        cmd.env_clear().envs(&env.vars);
    }
    let names: Vec<String> = files.iter().map(GitPath::display).collect();
    cmd.env("RAD_WORKTREE", worktree)
        .env("RAD_FILES", names.join("\n"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("Cannot start {}", program.display()))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let input = diff.as_bytes().to_vec();
    // From its own thread: a command that does not read cannot block RAD.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    drop(writer);
    let out = read_all(child.stdout.take());
    let err = read_all(child.stderr.take());
    let Some(status) = wait_group(&mut child, time_limit, stop)? else {
        if stop.load(Ordering::Relaxed) {
            bail!("Generate was stopped.");
        }
        bail!(
            "The commit message command did not finish within {} s.",
            time_limit.as_secs()
        );
    };
    // A process that left the group can still hold the pipes: wait only a moment for them.
    let grace = Duration::from_millis(500);
    let (stdout, stderr) = (out.text(grace), err.text(grace));
    if !status.success() {
        if stderr.is_empty() {
            let code = status.code().map_or("?".into(), |c| c.to_string());
            bail!("The commit message command exited with status {code}.");
        }
        bail!("{stderr}");
    }
    if stdout.is_empty() {
        bail!("The commit message command printed nothing.");
    }
    Ok(stdout)
}

/// The program to run: `~/` is the home folder; a name without `/` is looked up on the login
/// shell's `PATH`. A relative path is refused: it would run a file of the reviewed repository.
fn program(
    command: &str,
    env: &LoginEnvironment,
    home: Option<&Path>,
    worktree: &Path,
) -> Result<PathBuf> {
    let command = command.trim();
    let expanded = expand_home(command, home);
    if expanded.contains('/') && !Path::new(&expanded).is_absolute() {
        bail!(
            "The commit message command must be an absolute path (\"~/\" works) or a name on \
             your PATH, not \"{command}\"."
        );
    }
    find_executable(&expanded, &env.path_dirs(), worktree)
        .with_context(|| format!("Cannot find the commit message command \"{command}\"."))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::config::MessageCommand;
    use crate::platform::LoginEnvironment;
    use crate::review::commit::tests::{empty_repo, git_ok, p, repo};

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Waits up to 2 s for `pid` to be gone.
    fn gone(pid: i32) -> bool {
        (0..100).any(|_| {
            let alive = unsafe { libc::kill(pid, 0) } == 0;
            if alive {
                std::thread::sleep(Duration::from_millis(20));
            }
            !alive
        })
    }

    fn read_pid(path: &Path) -> i32 {
        fs::read_to_string(path).unwrap().trim().parse().unwrap()
    }

    /// Every file under `.git/objects` with its modification time.
    fn objects(root: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, std::time::SystemTime)>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    let modified = fs::metadata(&path).unwrap().modified().unwrap();
                    out.push((path, modified));
                }
            }
        }
        let mut out = Vec::new();
        walk(&root.join(".git/objects"), &mut out);
        out.sort();
        out
    }

    fn command(path: &Path) -> MessageCommand {
        MessageCommand {
            command: path.to_str().unwrap().into(),
            args: vec![],
        }
    }

    #[test]
    fn the_diff_shows_the_checked_files_as_they_would_be_committed() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        fs::write(root.join("n.txt"), "brand new\n").unwrap();
        fs::remove_file(root.join("b.txt")).unwrap();
        git_ok(&root, &["rm", "-q", "x.txt"]); // a staged deletion
        fs::write(root.join("c.txt"), "c changed\n").unwrap(); // not checked
        let index = fs::read(root.join(".git/index")).unwrap();
        let before = objects(&root);
        let paths = [p("a.txt"), p("n.txt"), p("b.txt"), p("x.txt")];
        let diff = checked_diff(&root, &paths, DIFF_LIMIT).unwrap();
        assert!(diff.contains("+a changed"), "{diff}");
        assert!(
            diff.contains("+++ b/n.txt") && diff.contains("+brand new"),
            "{diff}"
        );
        assert!(
            diff.contains("--- a/b.txt") && diff.contains("--- a/x.txt"),
            "{diff}"
        );
        assert!(!diff.contains("c.txt"), "{diff}");
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(objects(&root), before, "Generate wrote into .git/objects");
    }

    #[test]
    fn an_unborn_repository_diffs_against_the_empty_tree() {
        let (_dir, root) = empty_repo();
        fs::write(root.join("f.txt"), "first\n").unwrap();
        let diff = checked_diff(&root, &[p("f.txt")], DIFF_LIMIT).unwrap();
        assert!(diff.contains("+first"), "{diff}");
    }

    #[test]
    fn more_files_than_the_limit_are_refused() {
        let (_dir, root) = repo();
        let paths: Vec<GitPath> = (0..=FILE_LIMIT).map(|i| p(&format!("f{i}.txt"))).collect();
        let e = checked_diff(&root, &paths, DIFF_LIMIT)
            .unwrap_err()
            .to_string();
        assert!(e.contains("at most"), "{e}");
        let head = git_ok(&root, &["rev-parse", "HEAD"]);
        let e = range_diff(&root, head.trim(), head.trim(), Some(&paths), DIFF_LIMIT)
            .unwrap_err()
            .to_string();
        assert!(e.contains("at most"), "{e}");
    }

    #[test]
    fn the_diff_between_two_commits_has_the_asked_files_or_all() {
        let (_dir, root) = repo();
        let base = git_ok(&root, &["rev-parse", "HEAD"]).trim().to_string();
        fs::write(root.join("a.txt"), "a changed\n").unwrap();
        git_ok(&root, &["mv", "b.txt", "b2.txt"]);
        git_ok(&root, &["commit", "-qam", "change"]);
        let head = git_ok(&root, &["rev-parse", "HEAD"]).trim().to_string();
        let all = range_diff(&root, &base, &head, None, DIFF_LIMIT).unwrap();
        assert!(all.contains("+a changed"), "{all}");
        assert!(all.contains("rename from b.txt"), "{all}");
        let renamed = [p("b2.txt"), p("b.txt")];
        let one = range_diff(&root, &base, &head, Some(&renamed), DIFF_LIMIT).unwrap();
        assert!(one.contains("rename to b2.txt"), "{one}");
        assert!(!one.contains("a changed"), "{one}");
        let cut = range_diff(&root, &base, &head, None, 100).unwrap();
        assert!(
            cut.ends_with("[RAD: the rest of the diff was cut]\n"),
            "{cut}"
        );
    }

    #[test]
    fn a_big_diff_is_cut_with_a_note() {
        let (_dir, root) = repo();
        fs::write(root.join("a.txt"), "x".repeat(10_000)).unwrap();
        let diff = checked_diff(&root, &[p("a.txt")], 1000).unwrap();
        assert!(diff.len() < 1100, "{}", diff.len());
        assert!(
            diff.ends_with("[RAD: the rest of the diff was cut]\n"),
            "{diff}"
        );
    }

    #[test]
    fn the_command_reads_the_diff_and_prints_the_message() {
        let (dir, root) = repo();
        let s = script(
            dir.path(),
            "m.sh",
            r#"printf 'Lines: %s\n\nIn %s: %s\n' "$(wc -l | tr -d ' ')" "$(basename "$(pwd -P)")" "$RAD_FILES""#,
        );
        let diff = "+line\n".repeat(200_000);
        let files = [p("a.txt"), p("b.txt")];
        let env = LoginEnvironment::default();
        let out = generate(
            &command(&s),
            &env,
            &root,
            &files,
            &diff,
            TIME_LIMIT,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out, "Lines: 200000\n\nIn repo: a.txt\nb.txt");
    }

    #[test]
    fn a_failing_or_silent_command_is_an_error() {
        let (dir, root) = repo();
        let run = |name: &str, body: &str| {
            let s = script(dir.path(), name, body);
            let env = LoginEnvironment::default();
            generate(
                &command(&s),
                &env,
                &root,
                &[p("a.txt")],
                "diff",
                TIME_LIMIT,
                &AtomicBool::new(false),
            )
            .unwrap_err()
            .to_string()
        };
        let e = run("fail.sh", "echo 'no key' >&2; exit 3");
        assert!(e.contains("no key"), "{e}");
        let e = run("quiet.sh", "exit 4");
        assert!(e.contains("exited with status 4"), "{e}");
        let e = run("silent.sh", "true");
        assert!(e.contains("printed nothing"), "{e}");
    }

    #[test]
    fn a_command_that_runs_too_long_is_stopped() {
        let (dir, root) = repo();
        let pid_file = dir.path().join("child.pid");
        let body = format!("sleep 30 & echo $! > '{}'; wait", pid_file.display());
        let s = script(dir.path(), "slow.sh", &body);
        let start = Instant::now();
        let env = LoginEnvironment::default();
        // A new script takes up to about 0.4 s to start on macOS.
        let limit = Duration::from_secs(2);
        let e = generate(
            &command(&s),
            &env,
            &root,
            &[p("a.txt")],
            "diff",
            limit,
            &AtomicBool::new(false),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("did not finish"), "{e}");
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(gone(read_pid(&pid_file)), "the sleep child still runs");
    }

    #[test]
    fn a_dropped_stop_guard_stops_the_command_and_its_group() {
        let (dir, root) = repo();
        let pid_file = dir.path().join("child.pid");
        let body = format!("sleep 8 & echo $! > '{}'; wait", pid_file.display());
        let s = script(dir.path(), "slow.sh", &body);
        let stop = Arc::new(AtomicBool::new(false));
        let guard = StopOnDrop(stop.clone());
        let run = std::thread::spawn(move || {
            let env = LoginEnvironment::default();
            generate(
                &command(&s),
                &env,
                &root,
                &[p("a.txt")],
                "diff",
                TIME_LIMIT,
                &stop,
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pid_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let start = Instant::now();
        drop(guard);
        let e = run.join().unwrap().unwrap_err().to_string();
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
        assert!(e.contains("stopped"), "{e}");
        assert!(gone(read_pid(&pid_file)), "the sleep child still runs");
    }

    #[test]
    fn a_command_that_leaves_a_process_behind_returns_at_once() {
        let (dir, root) = repo();
        let pid_file = dir.path().join("helper.pid");
        let body = format!("sleep 10 & echo $! > '{}'; echo msg", pid_file.display());
        let s = script(dir.path(), "leaves.sh", &body);
        let start = Instant::now();
        let env = LoginEnvironment::default();
        let out = generate(
            &command(&s),
            &env,
            &root,
            &[p("a.txt")],
            "diff",
            TIME_LIMIT,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out, "msg");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        assert!(gone(read_pid(&pid_file)), "the helper still runs");
    }

    #[test]
    fn the_codex_script_prints_the_message_or_a_short_error() {
        let (dir, root) = repo();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        // A stand-in for codex: a long banner on stderr, then the message into the -o file.
        script(
            &bin,
            "codex",
            r#"out=""
while [ $# -gt 0 ]; do case "$1" in -o) out="$2"; shift 2;; *) shift;; esac; done
i=0; while [ $i -lt 20 ]; do echo "banner line $i" >&2; i=$((i+1)); done
cat > /dev/null
if [ -n "${FAKE_CODEX_FAIL:-}" ]; then echo "ERROR: boom" >&2; exit 1; fi
printf 'Fix the thing

- detail
' > "$out""#,
        );
        let codex_script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/commit-message-codex.sh");
        let mut env = LoginEnvironment::default();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        env.vars.insert("PATH".into(), path);
        let run = |env: &LoginEnvironment| {
            generate(
                &command(&codex_script),
                env,
                &root,
                &[p("a.txt")],
                "diff",
                TIME_LIMIT,
                &AtomicBool::new(false),
            )
        };
        assert_eq!(run(&env).unwrap(), "Fix the thing\n\n- detail");
        env.vars.insert("FAKE_CODEX_FAIL".into(), "1".into());
        let err = run(&env).unwrap_err().to_string();
        assert!(err.contains("ERROR: boom"), "{err}");
        assert!(err.lines().count() <= 8, "{err}");
    }

    #[test]
    fn the_command_is_found_with_a_tilde_or_on_the_login_path() {
        let (dir, root) = repo();
        let home = dir.path().join("home");
        fs::create_dir_all(home.join("bin")).unwrap();
        let m = script(&home.join("bin"), "m.sh", "true");
        let found = program(
            "~/bin/m.sh",
            &LoginEnvironment::default(),
            Some(&home),
            &root,
        );
        assert_eq!(found.unwrap(), m);
        let tools = dir.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        let tool = script(&tools, "tool", "true");
        let mut env = LoginEnvironment::default();
        env.vars
            .insert("PATH".into(), tools.to_str().unwrap().into());
        assert_eq!(program("tool", &env, None, &root).unwrap(), tool);
        let e = program("missing-tool", &env, None, &root)
            .unwrap_err()
            .to_string();
        assert!(e.contains("Cannot find"), "{e}");
        // A relative path would run a file from the reviewed repository.
        fs::create_dir_all(root.join("scripts")).unwrap();
        script(&root.join("scripts"), "x.sh", "true");
        let e = program("scripts/x.sh", &env, None, &root)
            .unwrap_err()
            .to_string();
        assert!(e.contains("absolute"), "{e}");
    }
}
