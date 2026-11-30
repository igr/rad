//! Window-owned project state and long-lived services.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::*;
use notify::{RecursiveMode, Watcher as _};

use super::model::{GroupId, ProjectId, ProjectStore, ViewKind};
use super::persistence::{self, LoadError};
use crate::platform::{self, LoginEnvironment};
use crate::review::git::{self, WorktreeInfo};

#[derive(Clone, Debug, PartialEq)]
pub enum Discovery {
    Pending,
    NotGit,
    Git(WorktreeInfo),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ProjectRuntime {
    pub exists: bool,
    pub discovery: Discovery,
    /// The branch checked out in the project's worktree (a short commit id when none is).
    pub branch: Option<String>,
    /// Increments per discovery run; older results are ignored.
    generation: u64,
}

impl Default for ProjectRuntime {
    fn default() -> Self {
        Self {
            exists: true,
            discovery: Discovery::Pending,
            branch: None,
            generation: 0,
        }
    }
}

/// Coalesced filesystem changes for one refresh round.
#[derive(Clone, Debug, Default)]
pub struct FsChange {
    pub paths: Vec<PathBuf>,
    /// Paths reported as created (others are modified, removed or unknown).
    pub created: Vec<PathBuf>,
    /// Some events were dropped; consumers should re-read everything they show.
    pub overflow: bool,
}

type FsEvent = notify::Result<notify::Event>;

/// Adds one watcher event to a pending change.
fn absorb(ev: FsEvent, change: &mut FsChange) {
    match ev {
        Ok(ev) => {
            if ev.need_rescan() {
                change.overflow = true;
            }
            if let notify::EventKind::Create(_) = ev.kind {
                change.created.extend(ev.paths.iter().cloned());
            }
            change.paths.extend(ev.paths);
        }
        Err(_) => change.overflow = true,
    }
}

/// Watcher callback side: never blocks; a dropped event raises the overflow flag.
fn forward_event(tx: &smol::channel::Sender<FsEvent>, overflowed: &AtomicBool, ev: FsEvent) {
    if tx.try_send(ev).is_err() {
        overflowed.store(true, Ordering::SeqCst);
    }
}

impl FsChange {
    pub fn touches(&self, root: &Path) -> bool {
        self.overflow || self.paths.iter().any(|p| p.starts_with(root))
    }
}

#[derive(Clone, Debug)]
pub enum SessionEvent {
    ProjectsChanged,
    SelectionChanged,
    /// An open project closed (also when it was removed).
    ProjectClosed(ProjectId),
    DiscoveryChanged,
    FsChanged(Arc<FsChange>),
    /// Manual or focus refresh: re-read disk and Git state.
    RefreshRequested,
    /// A problem the user should see now (for example a failed save).
    Notice(String),
}

static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Serializes writes; holds the sequence number of the newest snapshot on disk.
static LAST_WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

fn next_save_seq() -> u64 {
    SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

/// Writes a snapshot of the project list unless a newer snapshot was already written.
fn write_snapshot(config_dir: &Path, store: &ProjectStore, seq: u64) -> std::io::Result<()> {
    let mut last = LAST_WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    if seq < *last {
        return Ok(());
    }
    persistence::save_projects(config_dir, store)?;
    *last = seq;
    Ok(())
}

pub struct Session {
    pub store: ProjectStore,
    pub config_dir: PathBuf,
    /// Problems found while loading saved state. Shown once, never written back.
    pub notices: Vec<String>,
    pub runtime: HashMap<ProjectId, ProjectRuntime>,
    pub login_shell: PathBuf,
    pub login_env: Option<Arc<LoginEnvironment>>,
    save_task: Option<Task<()>>,
    /// `projects.json` could not be read: never write it in this run.
    save_blocked: bool,
    watcher: Option<notify::RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    fs_tx: smol::channel::Sender<notify::Result<notify::Event>>,
    fs_overflow: Arc<AtomicBool>,
    _fs_task: Task<()>,
    _env_task: Task<()>,
}

impl EventEmitter<SessionEvent> for Session {}

impl Session {
    /// Reads `projects.json`.
    pub fn load(cx: &mut Context<Self>) -> Self {
        let config_dir = persistence::config_dir();
        let mut notices = Vec::new();
        let mut save_blocked = false;
        let store = match persistence::load_projects(&config_dir) {
            Ok(store) => store,
            Err(LoadError::Missing) => ProjectStore::default(),
            Err(e) => {
                notices.push(format!(
                    "{}: {e}. RAD did not change it; changes in this run are not saved.",
                    platform::tilde(&persistence::projects_path(&config_dir))
                ));
                save_blocked = true;
                ProjectStore::default()
            }
        };
        let (fs_tx, fs_rx) = smol::channel::bounded(4096);
        let fs_overflow = Arc::new(AtomicBool::new(false));
        let overflowed = fs_overflow.clone();
        let fs_task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            Self::run_fs_events(this, fs_rx, overflowed, cx).await;
        });
        let login_shell = platform::user_login_shell();
        let shell = login_shell.clone();
        let env_task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let env = cx
                .background_spawn(async move {
                    platform::resolve_login_environment(&shell, Duration::from_secs(15))
                })
                .await;
            if let Some(err) = &env.error {
                log::warn!("login environment: {err}");
            }
            if let Some(git) = platform::find_executable("git", &env.path_dirs(), Path::new("/")) {
                log::info!("using {}", git.display());
                git::set_git_executable(git);
            }
            if let Some(path) = env.path_var() {
                git::set_git_path(path.to_string());
            }
            let _ = this.update(cx, |this, cx| {
                this.login_env = Some(Arc::new(env));
                cx.notify();
            });
        });
        let mut this = Self {
            store,
            config_dir,
            notices,
            runtime: HashMap::new(),
            login_shell,
            login_env: None,
            save_task: None,
            save_blocked,
            watcher: None,
            watched: HashSet::new(),
            fs_tx,
            fs_overflow,
            _fs_task: fs_task,
            _env_task: env_task,
        };
        this.ensure_watcher();
        for id in this.store.open.clone() {
            this.discover(id, cx);
        }
        this.save_now();
        this
    }

    async fn run_fs_events(
        this: WeakEntity<Self>,
        rx: smol::channel::Receiver<notify::Result<notify::Event>>,
        overflowed: Arc<AtomicBool>,
        cx: &mut AsyncApp,
    ) {
        while let Ok(first) = rx.recv().await {
            let mut change = FsChange::default();
            absorb(first, &mut change);
            // Coalesce bursts from atomic saves, builds and Git operations.
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            while let Ok(ev) = rx.try_recv() {
                absorb(ev, &mut change);
            }
            if overflowed.swap(false, Ordering::SeqCst) {
                change.overflow = true;
            }
            change.paths.sort();
            change.paths.dedup();
            let change = Arc::new(change);
            let alive = this
                .update(cx, |this, cx| this.apply_fs_change(change, cx))
                .is_ok();
            if !alive {
                break;
            }
        }
    }

    fn apply_fs_change(&mut self, change: Arc<FsChange>, cx: &mut Context<Self>) {
        // A project root that appears or disappears changes its runtime state.
        let mut rediscover = Vec::new();
        for project in self.store.open_projects() {
            let exists = project.root.is_dir();
            let rt = self.runtime.entry(project.id).or_default();
            if rt.exists != exists {
                rt.exists = exists;
                rediscover.push(project.id);
            }
        }
        for id in rediscover {
            self.discover(id, cx);
        }
        // A checkout changes `HEAD` in the watched Git folder: read the branches again.
        let mut branch_changed = false;
        for rt in self.runtime.values_mut() {
            if let Discovery::Git(info) = &rt.discovery {
                let branch = git::head_branch(&info.git_dir);
                if rt.branch != branch {
                    rt.branch = branch;
                    branch_changed = true;
                }
            }
        }
        if branch_changed {
            cx.notify();
        }
        cx.emit(SessionEvent::FsChanged(change));
    }

    fn ensure_watcher(&mut self) {
        if self.watcher.is_some() {
            return;
        }
        let tx = self.fs_tx.clone();
        let overflowed = self.fs_overflow.clone();
        // Dropping events is acceptable only because the consumer is told to rescan.
        match notify::recommended_watcher(move |ev| forward_event(&tx, &overflowed, ev)) {
            Ok(w) => self.watcher = Some(w),
            Err(e) => self.notices.push(format!(
                "File change notifications are unavailable: {e}. Use Refresh."
            )),
        }
    }

    /// Watches project roots and Git metadata directories.
    fn sync_watches(&mut self) {
        let mut wanted = HashSet::new();
        for project in self.store.open_projects() {
            if project.root.is_dir() {
                wanted.insert(project.root.clone());
            }
            if let Some(ProjectRuntime {
                discovery: Discovery::Git(info),
                ..
            }) = self.runtime.get(&project.id)
            {
                wanted.insert(info.git_dir.clone());
                wanted.insert(info.common_dir.clone());
            }
        }
        // Avoid watching a path already covered by a watched ancestor.
        let mut sorted: Vec<PathBuf> = wanted.into_iter().collect();
        sorted.sort();
        let mut minimal: Vec<PathBuf> = Vec::new();
        for p in sorted {
            if !minimal.iter().any(|m| p.starts_with(m)) {
                minimal.push(p);
            }
        }
        let wanted: HashSet<PathBuf> = minimal.into_iter().collect();
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        for old in self.watched.difference(&wanted) {
            let _ = watcher.unwatch(old);
        }
        for new in wanted.difference(&self.watched) {
            if let Err(e) = watcher.watch(new, RecursiveMode::Recursive) {
                log::warn!("cannot watch {}: {e}", new.display());
            }
        }
        self.watched = wanted;
    }

    pub fn discover(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let Some(project) = self.store.project(id) else {
            return;
        };
        let root = project.root.clone();
        let exists = root.is_dir();
        let rt = self.runtime.entry(id).or_default();
        rt.exists = exists;
        if !exists {
            rt.discovery = Discovery::Failed("Folder is missing".into());
            self.sync_watches();
            cx.emit(SessionEvent::DiscoveryChanged);
            cx.notify();
            return;
        }
        // Keep the previous result while re-checking, so views do not drop a known worktree.
        if matches!(rt.discovery, Discovery::Failed(_)) {
            rt.discovery = Discovery::Pending;
        }
        rt.generation += 1;
        let generation = rt.generation;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_spawn(async move {
                    git::discover(&root).map(|found| {
                        found.map(|info| {
                            let branch = git::head_branch(&info.git_dir);
                            (info, branch)
                        })
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(rt) = this.runtime.get_mut(&id) else {
                    return;
                };
                if rt.generation != generation {
                    return; // a newer discovery run owns the result
                }
                let (discovery, branch) = match result {
                    Ok(Some((info, branch))) => (Discovery::Git(info), branch),
                    Ok(None) => (Discovery::NotGit, None),
                    Err(e) => (Discovery::Failed(format!("{e:#}")), None),
                };
                if rt.branch != branch {
                    rt.branch = branch;
                    cx.notify();
                }
                if rt.discovery == discovery {
                    return;
                }
                rt.discovery = discovery;
                this.sync_watches();
                cx.emit(SessionEvent::DiscoveryChanged);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn worktree(&self, id: ProjectId) -> Option<&WorktreeInfo> {
        match &self.runtime.get(&id)?.discovery {
            Discovery::Git(info) => Some(info),
            _ => None,
        }
    }

    pub fn selected_project(&self) -> Option<ProjectId> {
        self.store.ui.selected_project
    }

    pub fn select_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        if self.store.ui.selected_project != Some(id) && self.store.is_open(id) {
            self.store.ui.selected_project = Some(id);
            self.mark_dirty(cx);
            cx.emit(SessionEvent::SelectionChanged);
            cx.notify();
        }
    }

    pub fn set_active_view(&mut self, view: ViewKind, cx: &mut Context<Self>) {
        if self.store.ui.active_view != view {
            self.store.ui.active_view = view;
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    /// Adds each folder (a known folder keeps its project and group), opens it, and selects the
    /// last one.
    pub fn add_projects(
        &mut self,
        roots: Vec<PathBuf>,
        group: Option<GroupId>,
        cx: &mut Context<Self>,
    ) {
        if roots.is_empty() {
            return;
        }
        for root in roots {
            let root = root.canonicalize().unwrap_or(root);
            let id = self.store.add_project(root, group);
            self.open_quietly(id, cx);
        }
        cx.emit(SessionEvent::SelectionChanged);
        self.changed(cx);
    }

    /// Opens and selects the project.
    pub fn open_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        if self.open_quietly(id, cx) {
            cx.emit(SessionEvent::SelectionChanged);
            self.changed(cx);
        }
    }

    /// Opens the group's closed projects (see `ProjectStore::open_group`).
    pub fn open_group(&mut self, group: GroupId, cx: &mut Context<Self>) {
        let before = self.store.ui.selected_project;
        let opened = self.store.open_group(group);
        for id in &opened {
            self.discover(*id, cx);
        }
        if !opened.is_empty() || before != self.store.ui.selected_project {
            cx.emit(SessionEvent::SelectionChanged);
            self.changed(cx);
        }
    }

    /// Closes the project. Callers must stop its terminal sessions first.
    pub fn close_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        if self.store.close_project(id) {
            self.runtime.remove(&id);
            cx.emit(SessionEvent::ProjectClosed(id));
            cx.emit(SessionEvent::SelectionChanged);
            self.changed(cx);
        }
    }

    /// Removes RAD's record of the project. Callers must stop owned sessions first.
    pub fn remove_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let was_open = self.store.is_open(id);
        if self.store.remove_project(id).is_some() {
            self.runtime.remove(&id);
            if was_open {
                cx.emit(SessionEvent::ProjectClosed(id));
            }
            cx.emit(SessionEvent::SelectionChanged);
            self.changed(cx);
        }
    }

    pub fn new_group(&mut self, name: String, cx: &mut Context<Self>) {
        if self.store.new_group(&name).is_some() {
            self.changed(cx);
        }
    }

    pub fn rename_group(&mut self, id: GroupId, name: String, cx: &mut Context<Self>) {
        if self.store.rename_group(id, &name) {
            self.changed(cx);
        }
    }

    pub fn delete_group(&mut self, id: GroupId, cx: &mut Context<Self>) {
        if self.store.delete_group(id) {
            self.changed(cx);
        }
    }

    pub fn move_to_group(
        &mut self,
        project: ProjectId,
        group: Option<GroupId>,
        cx: &mut Context<Self>,
    ) {
        if self.store.move_to_group(project, group) {
            self.changed(cx);
        }
    }

    /// Drag and drop on a project row (see `ProjectStore::move_to_place_of`).
    pub fn move_to_place_of(
        &mut self,
        dragged: ProjectId,
        target: ProjectId,
        cx: &mut Context<Self>,
    ) {
        if self.store.move_to_place_of(dragged, target) {
            self.changed(cx);
        }
    }

    pub fn set_folded(&mut self, id: GroupId, folded: bool, cx: &mut Context<Self>) {
        self.store.set_folded(id, folded);
        self.mark_dirty(cx);
        cx.notify();
    }

    /// Opens and selects without events; starts discovery for a project that was closed.
    fn open_quietly(&mut self, id: ProjectId, cx: &mut Context<Self>) -> bool {
        let was_open = self.store.is_open(id);
        if !self.store.open_project(id) {
            return false;
        }
        if !was_open {
            self.discover(id, cx);
        }
        true
    }

    /// After a change of the project list or the groups.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.sync_watches();
        self.mark_dirty(cx);
        cx.emit(SessionEvent::ProjectsChanged);
        cx.notify();
    }

    /// Sets or clears the Maven/Gradle import root used for a project's language services.
    pub fn set_build_root_override(
        &mut self,
        id: ProjectId,
        root: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.store.project_mut(id) {
            p.build_root_override = root;
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    pub fn request_refresh(&mut self, cx: &mut Context<Self>) {
        for id in self.store.open.clone() {
            self.discover(id, cx);
        }
        cx.emit(SessionEvent::RefreshRequested);
    }

    /// Schedules a debounced save.
    pub fn mark_dirty(&mut self, cx: &mut Context<Self>) {
        if self.save_blocked {
            return;
        }
        self.save_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                // Snapshot on the UI thread; write (with fsync) in the background.
                let Ok((config_dir, store, seq)) = this.update(cx, |this, _| {
                    (this.config_dir.clone(), this.store.clone(), next_save_seq())
                }) else {
                    return;
                };
                let result = cx
                    .background_spawn(async move { write_snapshot(&config_dir, &store, seq) })
                    .await;
                if let Err(e) = result {
                    let _ = this.update(cx, |_, cx| {
                        cx.emit(SessionEvent::Notice(format!(
                            "Saving the project list failed: {e}"
                        )));
                    });
                }
            }),
        );
    }

    /// Writes synchronously (used on quit).
    pub fn save_now(&mut self) {
        self.save_task = None;
        if self.save_blocked {
            return;
        }
        if let Err(e) = write_snapshot(&self.config_dir, &self.store, next_save_seq()) {
            log::error!("saving the project list failed: {e}");
            self.notices
                .push(format!("Saving the project list failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use notify::event::{CreateKind, EventKind, RemoveKind};

    #[test]
    fn absorb_keeps_kinds_and_flags_overflow() {
        let mut change = FsChange::default();
        absorb(
            Ok(notify::Event::new(EventKind::Create(CreateKind::File))
                .add_path("/p/New.kt".into())),
            &mut change,
        );
        absorb(
            Ok(notify::Event::new(EventKind::Remove(RemoveKind::File))
                .add_path("/p/Old.kt".into())),
            &mut change,
        );
        assert_eq!(change.created, vec![PathBuf::from("/p/New.kt")]);
        assert_eq!(change.paths.len(), 2);
        assert!(!change.overflow);
        absorb(Err(notify::Error::generic("x")), &mut change);
        assert!(change.overflow);
    }

    #[test]
    fn an_older_snapshot_never_replaces_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut newer = ProjectStore::default();
        newer.add_project("/p/newer".into(), None);
        let seq = next_save_seq();
        write_snapshot(dir.path(), &newer, seq).unwrap();
        write_snapshot(dir.path(), &ProjectStore::default(), seq - 1).unwrap();
        assert_eq!(persistence::load_projects(dir.path()).unwrap(), newer);
    }

    #[test]
    fn a_full_queue_is_reported_as_overflow() {
        let flag = std::sync::atomic::AtomicBool::new(false);
        let (tx, rx) = smol::channel::bounded(1);
        forward_event(&tx, &flag, Ok(notify::Event::new(EventKind::Any)));
        forward_event(&tx, &flag, Ok(notify::Event::new(EventKind::Any)));
        assert!(
            flag.load(std::sync::atomic::Ordering::SeqCst),
            "dropped events must be flagged"
        );
        assert_eq!(rx.len(), 1);
    }
}
