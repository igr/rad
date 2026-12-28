//! Read-only Git access through the installed `git` executable.

use std::ffi::OsStr;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};

use super::branch;
use super::model::Change;
use super::status::{self, GitPath, Status};

/// Bytes kept from one patch before it is reported as too large.
pub const PATCH_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorktreeInfo {
    /// Checkout root (`--show-toplevel`).
    pub root: PathBuf,
    /// This worktree's Git directory (`--absolute-git-dir`); a linked worktree has its own.
    pub git_dir: PathBuf,
    /// Shared Git directory (`--git-common-dir`).
    pub common_dir: PathBuf,
}

impl WorktreeInfo {
    pub fn is_linked(&self) -> bool {
        self.git_dir != self.common_dir
    }

    /// Short label: the checkout directory name.
    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string())
    }
}

/// The `git` found through the login shell's PATH (same as in the terminal). Until it is known,
/// `git` is looked up in RAD's own PATH.
static GIT_EXECUTABLE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The login shell's PATH, for the hooks and tools Git starts (`gpg`, `git-lfs`). After a Finder
/// launch RAD's own PATH has only the system folders.
static GIT_PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_git_executable(path: PathBuf) {
    let _ = GIT_EXECUTABLE.set(path);
}

pub fn set_git_path(path: String) {
    let _ = GIT_PATH.set(path);
}

fn command(cwd: &Path, literal_pathspecs: bool) -> Command {
    let exe = GIT_EXECUTABLE
        .get()
        .map(PathBuf::as_path)
        .unwrap_or(Path::new("git"));
    let mut cmd = Command::new(exe);
    if let Some(path) = GIT_PATH.get() {
        cmd.env("PATH", path);
    }
    cmd.current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_PAGER", "cat")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .arg("--no-pager");
    if literal_pathspecs {
        cmd.arg("--literal-pathspecs");
    }
    cmd.args([
        "-c",
        "core.quotePath=false",
        "-c",
        "color.ui=false",
        "-c",
        "diff.external=",
        "-c",
        "diff.noprefix=false",
        "-c",
        "diff.mnemonicPrefix=false",
        "-c",
        "diff.relative=false",
    ])
    .stdin(Stdio::null());
    cmd
}

pub struct GitOutput {
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub code: Option<i32>,
    pub truncated: bool,
}

impl GitOutput {
    /// Fails with Git's own message (stderr, or stdout when stderr is empty) unless Git exited
    /// with 0.
    pub fn ok(self) -> Result<Self> {
        if self.code != Some(0) {
            match self.stderr.trim() {
                "" => bail!("{}", self.text()),
                stderr => bail!("{stderr}"),
            }
        }
        Ok(self)
    }

    /// Stdout as text, trimmed.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }
}

/// Runs git, keeping at most `limit` bytes of stdout. Excess output is drained and flagged.
pub fn run(cwd: &Path, args: &[&OsStr], limit: usize) -> Result<GitOutput> {
    run_with(cwd, args, limit, None)
}

/// A private copy of a worktree's index. Porcelain `git diff` against the working files
/// refreshes stat data and writes the index it read, even with `GIT_OPTIONAL_LOCKS=0`. Given
/// this copy, it never writes (or locks) the repository's own index.
pub(crate) struct PrivateIndex {
    dir: PathBuf,
}

static PRIVATE_INDEX_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl PrivateIndex {
    pub(crate) fn copy_of(worktree: &Path) -> Result<Self> {
        let out = run(
            worktree,
            &[
                os("rev-parse"),
                os("--path-format=absolute"),
                os("--git-path"),
                os("index"),
            ],
            64 * 1024,
        )?
        .ok()
        .context("git rev-parse --git-path failed")?;
        let real = PathBuf::from(OsStr::from_bytes(out.stdout.trim_ascii_end()));
        let seq = PRIVATE_INDEX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("rad-index-{}-{seq}", std::process::id()));
        std::fs::create_dir(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let private = Self { dir };
        match copy_index(&real, &private.path()) {
            // No index yet (nothing staged in a new repository) reads as an empty one.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(anyhow!(e).context(format!("cannot copy {}", crate::platform::tilde(&real))))
            }
            _ => Ok(private),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("index")
    }

    /// A folder next to the copy for new Git objects, so a write such as `git add
    /// --intent-to-add` leaves `.git/objects` as it is.
    pub(crate) fn object_dir(&self) -> Result<PathBuf> {
        let dir = self.dir.join("objects");
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }
}

/// Copies the index without `std::fs::copy`, which clones it: macOS reports a clone as a change of
/// the file itself, and RAD reads a repository again when its index changes. The copy keeps the
/// time of the index, because Git compares it with the times of the files.
fn copy_index(index: &Path, copy: &Path) -> std::io::Result<()> {
    let mut index = std::fs::File::open(index)?;
    let mut copy = std::fs::File::create(copy)?;
    std::io::copy(&mut index, &mut copy)?;
    copy.set_modified(index.metadata()?.modified()?)
}

impl Drop for PrivateIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// [`run`] with the index replaced by `index`.
pub(crate) fn run_with(
    cwd: &Path,
    args: &[&OsStr],
    limit: usize,
    index: Option<&PrivateIndex>,
) -> Result<GitOutput> {
    run_env(cwd, args, limit, index, None, true)
}

/// [`run`] without `--literal-pathspecs`, for a command that gives Git's own pathspec magic to
/// the commands it starts: `git stash push --include-untracked` removes the new files with
/// `git clean :/`, and a literal `:/` matches no file.
pub fn run_with_magic_pathspecs(cwd: &Path, args: &[&OsStr], limit: usize) -> Result<GitOutput> {
    run_env(cwd, args, limit, None, None, false)
}

/// [`run_with`] where new objects go to `objects` (no alternates), not to `.git/objects`.
pub(crate) fn run_with_objects(
    cwd: &Path,
    args: &[&OsStr],
    limit: usize,
    index: &PrivateIndex,
    objects: &Path,
) -> Result<GitOutput> {
    run_env(cwd, args, limit, Some(index), Some(objects), true)
}

fn run_env(
    cwd: &Path,
    args: &[&OsStr],
    limit: usize,
    index: Option<&PrivateIndex>,
    objects: Option<&Path>,
    literal_pathspecs: bool,
) -> Result<GitOutput> {
    let mut cmd = command(cwd, literal_pathspecs);
    if let Some(objects) = objects {
        cmd.env("GIT_OBJECT_DIRECTORY", objects)
            .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES");
    }
    if let Some(index) = index {
        // A split index would make Git write a new shared index file into the Git directory.
        cmd.env("GIT_INDEX_FILE", index.path())
            .args(["-c", "core.splitIndex=false"]);
    }
    let mut child = cmd
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot start git; is it installed?")?;
    let mut stderr_pipe = child.stderr.take().expect("piped stderr");
    let stderr_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr_pipe.read_to_string(&mut s);
        s
    });
    let mut stdout = Vec::new();
    let mut truncated = false;
    let mut failed = None;
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = match out.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            };
            if stdout.len() < limit {
                let take = n.min(limit - stdout.len());
                stdout.extend_from_slice(&buf[..take]);
                truncated |= take < n;
            } else {
                truncated = true;
            }
        }
    }
    let status = child.wait()?;
    let stderr = stderr_thread.join().unwrap_or_default();
    if let Some(e) = failed {
        return Err(e.into());
    }
    Ok(GitOutput {
        stdout,
        stderr,
        code: status.code(),
        truncated,
    })
}

pub(crate) fn os(s: &str) -> &OsStr {
    OsStr::new(s)
}

/// Flags of every patch Review shows, so all views render the same way.
pub(crate) const PATCH_FLAGS: [&str; 7] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--find-renames",
    "--submodule=short",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// Finds the Git worktree containing `path`. `Ok(None)` means "not inside a Git checkout".
/// The branch checked out in a worktree, from its `HEAD` file: the branch name, or the first 7
/// characters of the commit id when no branch is checked out.
pub fn head_branch(git_dir: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: ") {
        Some(name) => Some(name.strip_prefix("refs/heads/").unwrap_or(name).to_string()),
        None => (head.len() >= 7 && head.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| head[..7].to_string()),
    }
}

pub fn discover(path: &Path) -> Result<Option<WorktreeInfo>> {
    if !path.is_dir() {
        bail!("{} is not a directory", crate::platform::tilde(path));
    }
    let out = run(
        path,
        &[
            os("rev-parse"),
            os("--path-format=absolute"),
            os("--show-toplevel"),
            os("--absolute-git-dir"),
            os("--git-common-dir"),
        ],
        64 * 1024,
    )?;
    if out.code != Some(0) {
        if out.stderr.contains("not a git repository") {
            return Ok(None);
        }
        if out.stderr.contains("must be run in a work tree") {
            return Ok(None);
        }
        bail!("git rev-parse failed: {}", out.stderr.trim());
    }
    let mut lines = out.stdout.split(|b| *b == b'\n');
    let mut next = |what: &str| -> Result<PathBuf> {
        let line = lines
            .next()
            .filter(|l| !l.is_empty())
            .ok_or_else(|| anyhow!("git rev-parse did not report {what}"))?;
        Ok(PathBuf::from(OsStr::from_bytes(line)))
    };
    Ok(Some(WorktreeInfo {
        root: next("the worktree root")?,
        git_dir: next("the git directory")?,
        common_dir: next("the common git directory")?,
    }))
}

pub fn status(worktree: &Path) -> Result<Status> {
    let out = run(
        worktree,
        &[
            os("status"),
            os("--porcelain=v2"),
            os("-z"),
            os("--branch"),
            os("--untracked-files=all"),
            os("--ignore-submodules=none"),
        ],
        64 * 1024 * 1024,
    )?
    .ok()
    .context("git status failed")?;
    if out.truncated {
        bail!("git status output exceeded 64 MB");
    }
    Ok(status::parse(&out.stdout)?)
}

/// Fills in the lines that each of the Changes adds and deletes since the last commit (`git diff
/// --numstat`). Untracked and conflicted files get none, and so does every file when Git fails.
pub fn count_lines(worktree: &Path, list: &mut [Change]) {
    if !list.iter().any(|c| c.category == Category::Changes) {
        return;
    }
    let Ok(lines) = lines_since_last_commit(worktree) else {
        return;
    };
    for change in list.iter_mut().filter(|c| c.category == Category::Changes) {
        change.lines = lines.get(&change.path).copied();
    }
}

fn lines_since_last_commit(
    worktree: &Path,
) -> Result<std::collections::HashMap<GitPath, (u32, u32)>> {
    let base = branch::last_commit(worktree)?;
    let args = [
        os("diff"),
        os("--numstat"),
        os("-z"),
        os("--no-ext-diff"),
        os("--no-textconv"),
        os("--find-renames"),
        os(&base),
    ];
    let index = PrivateIndex::copy_of(worktree)?;
    let out = run_with(worktree, &args, 64 * 1024 * 1024, Some(&index))?.ok()?;
    Ok(numstat(&out.stdout))
}

/// Lines added and deleted per path, from `git diff --numstat -z`. Binary files have none.
pub fn numstat(out: &[u8]) -> std::collections::HashMap<GitPath, (u32, u32)> {
    let mut fields = out.split(|b| *b == 0);
    let mut lines = std::collections::HashMap::new();
    while let Some(record) = fields.next() {
        lines.extend(numstat_record(record, &mut fields));
    }
    lines
}

/// One `--numstat -z` record: its path and its lines added and deleted. A rename's record has
/// no path; its old and new paths come in the next two fields. `None` for a binary file.
pub(crate) fn numstat_record<'a>(
    record: &'a [u8],
    fields: &mut impl Iterator<Item = &'a [u8]>,
) -> Option<(GitPath, (u32, u32))> {
    let mut parts = record.splitn(3, |b| *b == b'\t');
    let (added, deleted, path) = (parts.next()?, parts.next()?, parts.next()?);
    let path = if path.is_empty() {
        fields.nth(1)?
    } else {
        path
    };
    let count = |n: &[u8]| std::str::from_utf8(n).ok()?.parse().ok();
    Some((GitPath(path.to_vec()), (count(added)?, count(deleted)?)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Conflicted,
    /// The last commit → the file on disk, staged or not.
    Changes,
    Untracked,
    /// Merge base with the base branch → HEAD.
    BranchCommits,
    /// One commit against its first parent (Review's Tree).
    Commit,
    /// One branch against its merge base with the base branch (Review's branch list).
    Branch,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Conflicted => "Conflicts",
            Category::Changes => "Changes",
            Category::Untracked => "Untracked",
            Category::BranchCommits => "Branch commits",
            Category::Commit => "Commit",
            Category::Branch => "Branch",
        }
    }

    /// What the two sides of this comparison are.
    pub fn sides(self) -> (&'static str, &'static str) {
        match self {
            Category::Conflicted => ("Index stages", "Working file"),
            Category::Changes => ("HEAD", "Working file"),
            Category::Untracked => ("Empty", "Working file"),
            Category::BranchCommits => ("Base", "HEAD"),
            Category::Commit => ("Parent", "Commit"),
            Category::Branch => ("Base", "Branch"),
        }
    }
}

pub struct Patch {
    pub text: String,
    /// The patch was larger than [`PATCH_LIMIT`]; `text` is empty.
    pub too_large: bool,
}

/// Gets the patch for one changed path in one comparison category.
pub fn patch(
    worktree: &Path,
    category: Category,
    path: &GitPath,
    orig_path: Option<&GitPath>,
    limit: usize,
) -> Result<Patch> {
    let common = PATCH_FLAGS.map(os);
    let base;
    let mut args: Vec<&OsStr> = Vec::new();
    match category {
        Category::BranchCommits | Category::Commit | Category::Branch => {
            bail!("branch and commit rows need their two commits")
        }
        Category::Changes => {
            base = branch::last_commit(worktree)?;
            args.push(os("diff"));
            args.extend(common);
            args.push(os(&base));
            args.push(os("--"));
            args.push(path.as_path().as_os_str());
            if let Some(orig) = orig_path {
                args.push(orig.as_path().as_os_str());
            }
        }
        Category::Conflicted => {
            args.push(os("diff"));
            args.extend(common);
            args.push(os("--"));
            args.push(path.as_path().as_os_str());
        }
        Category::Untracked => {
            args.push(os("diff"));
            args.push(os("--no-index"));
            args.extend(common);
            args.push(os("--"));
            args.push(os("/dev/null"));
            args.push(path.as_path().as_os_str());
        }
    }
    let index = match category {
        Category::Changes | Category::Conflicted => Some(PrivateIndex::copy_of(worktree)?),
        _ => None,
    };
    run_patch(
        worktree,
        &args,
        category == Category::Untracked,
        limit,
        index.as_ref(),
    )
}

/// Runs a `git diff` for one patch. A `--no-index` diff exits 1 when the files differ.
pub(crate) fn run_patch(
    worktree: &Path,
    args: &[&OsStr],
    no_index: bool,
    limit: usize,
    index: Option<&PrivateIndex>,
) -> Result<Patch> {
    let out = run_with(worktree, args, limit, index)?;
    let ok = if no_index {
        matches!(out.code, Some(0) | Some(1))
    } else {
        out.code == Some(0)
    };
    if !ok {
        bail!("git diff failed: {}", out.stderr.trim());
    }
    if out.truncated {
        return Ok(Patch {
            text: String::new(),
            too_large: true,
        });
    }
    Ok(Patch {
        text: String::from_utf8_lossy(&out.stdout).into_owned(),
        too_large: false,
    })
}

/// The size in bytes of the blob `blob` (`git cat-file -s`).
pub fn blob_size(worktree: &Path, blob: &str) -> Result<u64> {
    let out = run(worktree, &[os("cat-file"), os("-s"), os(blob)], 64)?
        .ok()
        .context("git cat-file failed")?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .context("git cat-file gave no size")
}

/// Reads a blob at `rev:path` (e.g. `HEAD:src/A.java` or `:src/A.java` for the index).
pub fn show_blob(worktree: &Path, spec: &[u8], limit: usize) -> Result<Vec<u8>> {
    let out = run(worktree, &[os("show"), OsStr::from_bytes(spec)], limit)?
        .ok()
        .context("git show failed")?;
    if out.truncated {
        bail!("file is larger than {} bytes", limit);
    }
    Ok(out.stdout)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::review::model::{ChangeKind, changes};

    #[test]
    fn numstat_reads_counts_and_renames_and_skips_binary_files() {
        let mut out = Vec::new();
        for field in [
            "3\t1\tsrc/a b.txt",
            "-\t-\tlogo.png",
            "2\t0\t",
            "old name.txt",
            "new name.txt",
            "0\t4\ttab\there.txt",
        ] {
            out.extend_from_slice(field.as_bytes());
            out.push(0);
        }
        out.extend_from_slice(b"1\t1\tcaf\xE9.txt\0");
        let lines = numstat(&out);
        let get = |p: &[u8]| lines.get(&GitPath(p.to_vec())).copied();
        assert_eq!(get(b"src/a b.txt"), Some((3, 1)));
        assert_eq!(get(b"new name.txt"), Some((2, 0)));
        assert_eq!(get(b"tab\there.txt"), Some((0, 4)));
        assert_eq!(get(b"caf\xE9.txt"), Some((1, 1)));
        assert_eq!(get(b"logo.png"), None);
        assert_eq!(get(b"old name.txt"), None);
        assert_eq!(lines.len(), 4);
    }

    /// macOS reports a clone of a file as a change of the file itself. RAD watches the index, so
    /// after each read it would read again.
    #[test]
    fn private_copies_of_the_index_are_no_changes_of_it() {
        use crate::review::commit::tests::{git_ok, repo};
        use notify::{RecursiveMode, Watcher as _};
        use std::time::Duration;
        let (_dir, root) = repo();
        let index = root.join(".git/index");
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(tx).unwrap();
        watcher.watch(&root, RecursiveMode::Recursive).unwrap();
        let changes = |wait| {
            let rx = &rx;
            std::iter::from_fn(move || rx.recv_timeout(wait).ok())
                .filter(|e| e.as_ref().unwrap().paths.contains(&index))
        };
        std::fs::write(root.join("a.txt"), "staged\n").unwrap();
        git_ok(&root, &["add", "a.txt"]);
        assert!(changes(Duration::from_secs(10)).next().is_some());
        let copies = 10;
        for _ in 0..copies {
            PrivateIndex::copy_of(&root).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
        // `git add` can make a second one.
        let seen = changes(Duration::from_millis(500)).count();
        assert!(seen < copies / 2, "{seen} changes");
    }

    /// Git looks into a file that changed in the second in which the index was written. A copy of
    /// the index with a later time would hide an edit of the same size made in that second.
    #[test]
    fn an_edit_in_the_second_of_git_add_shows() {
        use crate::review::commit::tests::{git_ok, repo};
        let (_dir, root) = repo();
        let (file, index) = (root.join("a.txt"), root.join(".git/index"));
        let second =
            |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let written = |p: &Path| second(p.metadata().unwrap().modified().unwrap());
        loop {
            std::fs::write(&file, "one\n").unwrap();
            git_ok(&root, &["add", "a.txt"]);
            std::fs::write(&file, "two\n").unwrap();
            if written(&file) == written(&index) {
                break;
            }
        }
        while second(std::time::SystemTime::now()) == written(&index) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let path = GitPath(b"a.txt".to_vec());
        let patch = patch(&root, Category::Changes, &path, None, PATCH_LIMIT).unwrap();
        assert!(patch.text.contains("+two"), "{}", patch.text);
    }

    #[test]
    fn a_tracked_file_has_one_row_whether_it_is_staged_or_not() {
        use crate::review::commit::tests::{git_ok, repo};
        let (_dir, root) = repo();
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        write("link.txt", "a file\n");
        git_ok(&root, &["add", "link.txt"]);
        git_ok(&root, &["commit", "-qm", "link"]);
        std::fs::remove_file(root.join("link.txt")).unwrap();
        std::os::unix::fs::symlink("a.txt", root.join("link.txt")).unwrap();
        for (name, staged, on_disk) in [
            ("a.txt", "a staged\n", "a on disk\n"),
            ("new.txt", "new\n", "new\nmore\n"),
        ] {
            write(name, staged);
            git_ok(&root, &["add", name]);
            write(name, on_disk);
        }
        std::fs::remove_file(root.join("b.txt")).unwrap();
        git_ok(&root, &["rm", "-q", "c.txt"]);
        git_ok(&root, &["mv", "x.txt", "moved.txt"]);
        for name in ["intent.txt", "added then deleted.txt", "untracked.txt"] {
            write(name, &format!("{name}\n"));
        }
        git_ok(&root, &["add", "--intent-to-add", "intent.txt"]);
        git_ok(&root, &["add", "added then deleted.txt"]);
        std::fs::remove_file(root.join("added then deleted.txt")).unwrap();
        let rows = |root: &Path| -> Vec<String> {
            changes(&status(root).unwrap())
                .iter()
                .map(|c| {
                    let old = c.orig_path.as_ref().map(|o| format!("{} → ", o.display()));
                    format!(
                        "{} {} {}{}",
                        c.category.label(),
                        c.kind.letter(),
                        old.unwrap_or_default(),
                        c.path.display()
                    )
                })
                .collect()
        };
        assert_eq!(
            rows(&root),
            [
                "Changes M a.txt",
                "Changes D added then deleted.txt",
                "Changes D b.txt",
                "Changes D c.txt",
                "Changes A intent.txt",
                "Changes T link.txt",
                "Changes R x.txt → moved.txt",
                "Changes A new.txt",
                "Untracked U untracked.txt",
            ]
        );
        // The new name of a rename is gone too: only the old file's deletion is left.
        std::fs::remove_file(root.join("moved.txt")).unwrap();
        assert!(rows(&root).contains(&"Changes D x.txt → moved.txt".to_string()));
    }

    #[test]
    fn count_lines_counts_from_the_last_commit_to_the_disk() {
        use crate::review::commit::tests::{git_ok, repo};
        let (_dir, root) = repo();
        std::fs::write(root.join("a.txt"), "a base\none\ntwo\n").unwrap();
        std::fs::write(root.join("b.txt"), "b changed\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        git_ok(&root, &["add", "b.txt", "new.txt"]);
        std::fs::write(root.join("b.txt"), "").unwrap();
        std::fs::write(root.join("untracked.txt"), "u\n").unwrap();
        let mut list = changes(&status(&root).unwrap());
        count_lines(&root, &mut list);
        let lines: Vec<_> = list.iter().map(|c| (c.path.display(), c.lines)).collect();
        let row = |path: &str, lines| (path.to_string(), lines);
        assert_eq!(
            lines,
            [
                row("a.txt", Some((2, 0))),
                row("b.txt", Some((0, 1))),
                row("new.txt", Some((1, 0))),
                row("untracked.txt", None),
            ]
        );
    }

    pub(crate) fn make_fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("fx");
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/make-git-fixture.sh");
        let out = Command::new("/bin/sh")
            .arg(&script)
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let target = target.canonicalize().unwrap();
        (dir, target)
    }

    #[test]
    fn the_branch_comes_from_the_worktrees_head() {
        let (_dir, fx) = make_fixture();
        let main = discover(&fx.join("repo")).unwrap().unwrap();
        assert_eq!(head_branch(&main.git_dir).as_deref(), Some("main"));
        let linked = discover(&fx.join("repo-linked")).unwrap().unwrap();
        assert_eq!(head_branch(&linked.git_dir).as_deref(), Some("feature"));
        let unborn = discover(&fx.join("unborn")).unwrap().unwrap();
        assert_eq!(head_branch(&unborn.git_dir).as_deref(), Some("main"));
        let dir = tempfile::tempdir().unwrap();
        let head = |text: &str| {
            std::fs::write(dir.path().join("HEAD"), text).unwrap();
            head_branch(dir.path())
        };
        assert_eq!(
            head("ref: refs/heads/feature/x\n").as_deref(),
            Some("feature/x")
        );
        let sha = "0123456789abcdef0123456789abcdef01234567\n";
        assert_eq!(
            head(sha).as_deref(),
            Some("0123456"),
            "detached: a short id"
        );
        assert_eq!(head_branch(&dir.path().join("nothing")), None);
    }

    #[test]
    fn discovery_distinguishes_main_linked_and_non_git_dirs() {
        let (_dir, fx) = make_fixture();
        let main = discover(&fx.join("repo/src")).unwrap().unwrap();
        assert_eq!(main.root, fx.join("repo"));
        assert!(!main.is_linked());
        let linked = discover(&fx.join("repo-linked")).unwrap().unwrap();
        assert_eq!(linked.root, fx.join("repo-linked"));
        assert!(linked.is_linked());
        assert_eq!(linked.common_dir, main.common_dir);
        assert_ne!(linked.git_dir, main.git_dir);
        assert!(fx.join("repo-linked/.git").is_file());
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(discover(plain.path()).unwrap(), None);
    }

    fn find<'a>(
        list: &'a [crate::review::model::Change],
        category: Category,
        path: &str,
    ) -> &'a crate::review::model::Change {
        list.iter()
            .find(|c| c.category == category && c.path.display() == path)
            .unwrap_or_else(|| panic!("missing {category:?} {path}"))
    }

    #[test]
    fn fixture_changes_match_git_categories_and_patches() {
        let (_dir, fx) = make_fixture();
        let repo = fx.join("repo");
        let st = status(&repo).unwrap();
        let list = changes(&st);

        // The patch of a partially staged file has both of its edits.
        let path = GitPath(b"src/partial.txt".to_vec());
        let partial = patch(&repo, Category::Changes, &path, None, PATCH_LIMIT)
            .unwrap()
            .text;
        assert!(partial.contains("-line 1\n+line 1 staged"), "{partial}");
        assert!(partial.contains("-line 5\n+line 5 unstaged"), "{partial}");

        assert_eq!(
            find(&list, Category::Changes, "src/added.txt").kind,
            ChangeKind::Added
        );
        assert_eq!(
            find(&list, Category::Changes, "src/delete-staged.txt").kind,
            ChangeKind::Deleted
        );
        assert_eq!(
            find(&list, Category::Changes, "src/delete-unstaged.txt").kind,
            ChangeKind::Deleted
        );
        assert_eq!(
            find(&list, Category::Changes, "run.sh").kind,
            ChangeKind::ModeChanged
        );
        assert_eq!(
            find(&list, Category::Changes, "libs/sub").kind,
            ChangeKind::Submodule
        );

        let renamed = find(&list, Category::Changes, "src/new name.txt");
        assert!(matches!(renamed.kind, ChangeKind::Renamed { .. }));
        assert_eq!(
            renamed.orig_path.as_ref().unwrap().display(),
            "src/old name.txt"
        );
        let rename_patch = patch(
            &repo,
            Category::Changes,
            &renamed.path,
            renamed.orig_path.as_ref(),
            PATCH_LIMIT,
        )
        .unwrap()
        .text;
        assert!(
            rename_patch.contains("rename from src/old name.txt"),
            "{rename_patch}"
        );
        assert!(rename_patch.contains("+gamma CHANGED"));

        let mode_patch = patch(
            &repo,
            Category::Changes,
            &GitPath(b"run.sh".to_vec()),
            None,
            PATCH_LIMIT,
        )
        .unwrap()
        .text;
        assert!(mode_patch.contains("old mode 100644") && mode_patch.contains("new mode 100755"));

        let binary = patch(
            &repo,
            Category::Changes,
            &GitPath(b"docs/image.bin".to_vec()),
            None,
            PATCH_LIMIT,
        )
        .unwrap()
        .text;
        assert!(binary.contains("Binary files"), "{binary}");

        for p in ["notes.txt", "new dir/nested/deep file.txt", "tab\tname.txt"] {
            assert_eq!(
                find(&list, Category::Untracked, p).kind,
                ChangeKind::Untracked
            );
        }
        let untracked = patch(
            &repo,
            Category::Untracked,
            &GitPath(b"new dir/nested/deep file.txt".to_vec()),
            None,
            PATCH_LIMIT,
        )
        .unwrap()
        .text;
        assert!(
            untracked.contains("new file mode") && untracked.contains("+deep"),
            "{untracked}"
        );

        // Size limit is reported instead of a partial patch.
        let tiny = patch(&repo, Category::Changes, &path, None, 10).unwrap();
        assert!(tiny.too_large && tiny.text.is_empty());

        // The old side carries the blob id of the last commit's content.
        let partial = find(&list, Category::Changes, "src/partial.txt");
        let old = partial.old_blob.as_ref().unwrap();
        assert_eq!(
            String::from_utf8(show_blob(&repo, old.as_bytes(), 1 << 20).unwrap()).unwrap(),
            "line 1\nline 2\nline 3\nline 4\nline 5\n"
        );
        assert_eq!(partial.new_blob, None, "the new side is the file on disk");
        let added = find(&list, Category::Changes, "src/added.txt");
        assert_eq!(added.old_blob, None, "an added file has no old content");
        assert_eq!(
            find(&list, Category::Changes, "libs/sub").old_blob,
            None,
            "submodule ids are commits"
        );
    }

    #[test]
    fn unborn_branch_and_conflicts() {
        let (_dir, fx) = make_fixture();
        let unborn = status(&fx.join("unborn")).unwrap();
        assert!(unborn.branch.is_unborn());
        let list = changes(&unborn);
        assert_eq!(
            find(&list, Category::Changes, "staged.txt").kind,
            ChangeKind::Added
        );
        find(&list, Category::Untracked, "untracked.txt");
        let staged = patch(
            &fx.join("unborn"),
            Category::Changes,
            &GitPath(b"staged.txt".to_vec()),
            None,
            PATCH_LIMIT,
        )
        .unwrap()
        .text;
        assert!(staged.contains("+first file"), "{staged}");

        let conflict = status(&fx.join("conflict")).unwrap();
        let list = changes(&conflict);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].category, Category::Conflicted);
        assert!(matches!(list[0].kind, ChangeKind::Unmerged { .. }));
    }
}

#[cfg(test)]
mod diff_parse_tests {
    use super::tests::make_fixture;
    use super::*;
    use crate::review::model::{ChangeKind, changes};
    use gpui_kit::component::diff::DiffFile;

    #[test]
    fn kit_diff_parses_every_fixture_patch_shape_except_conflicts() {
        let (_dir, fx) = make_fixture();
        for repo in ["repo", "repo-linked", "unborn", "conflict"] {
            let root = fx.join(repo);
            for change in changes(&status(&root).unwrap()) {
                let p = patch(
                    &root,
                    change.category,
                    &change.path,
                    change.orig_path.as_ref(),
                    PATCH_LIMIT,
                )
                .unwrap();
                let parsed = DiffFile::parse(&p.text);
                if matches!(change.kind, ChangeKind::Unmerged { .. }) {
                    assert!(parsed.is_err(), "combined diff unexpectedly parsed");
                    continue;
                }
                let files =
                    parsed.unwrap_or_else(|e| panic!("{repo} {}: {e:?}", change.path.display()));
                assert_eq!(files.len(), 1, "{repo} {}", change.path.display());
                if change.path.display() == "docs/image.bin" {
                    assert!(files[0].is_binary());
                }
            }
        }
    }
}
