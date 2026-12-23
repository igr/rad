//! What all windows share: every project and group, each window's open projects and layout, Git
//! discovery, file watching, the login environment and saving.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::*;
use notify::{RecursiveMode, Watcher as _};

use super::model::{
    GroupId, Opened, Project, ProjectId, ProjectStore, UiState, ViewKind, WindowState,
};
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

    /// Drops the paths in the object stores and reflogs of these worktrees. Git's housekeeping
    /// (`git gc`, `git maintenance`, which a commit can start in the background) rewrites them
    /// for seconds at a time, and they alone change nothing that RAD shows.
    fn drop_housekeeping<'a>(&mut self, worktrees: impl IntoIterator<Item = &'a WorktreeInfo>) {
        let dirs: Vec<PathBuf> = worktrees
            .into_iter()
            .flat_map(|w| {
                [
                    w.common_dir.join("objects"),
                    w.common_dir.join("logs"),
                    w.git_dir.join("logs"),
                ]
            })
            .collect();
        let keep = |p: &PathBuf| !dirs.iter().any(|d| p.starts_with(d));
        self.paths.retain(keep);
        self.created.retain(keep);
    }

    fn is_empty(&self) -> bool {
        self.paths.is_empty() && !self.overflow
    }
}

/// A window's key while RAD runs. It is not saved: `projects.json` keeps the windows in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowKey(pub(super) u64);

#[derive(Clone, Debug)]
pub enum ProjectsEvent {
    /// The project list or the groups changed.
    ProjectsChanged,
    SelectionChanged(WindowKey),
    /// A project closed in the window: closed, removed, or its window was closed.
    ProjectClosed(WindowKey, ProjectId),
    DiscoveryChanged,
    FsChanged(Arc<FsChange>),
    /// Manual or focus refresh of the window: re-read disk and Git state. `manual`: the owner
    /// asked for it (⌘R, a Refresh button), so Review also fetches origin's branches.
    RefreshRequested {
        key: WindowKey,
        manual: bool,
    },
    /// The base branch of this worktree changed (Review in every window compares again).
    BaseChanged(PathBuf),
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

/// The indexes of the windows `keys` from back to front: first the windows that
/// `front_to_back` does not list (in their order), then the listed ones, the front one last.
fn window_order(keys: &[WindowKey], front_to_back: &[WindowKey]) -> Vec<usize> {
    let unlisted = (0..keys.len()).filter(|i| !front_to_back.contains(&keys[*i]));
    let listed = front_to_back
        .iter()
        .rev()
        .filter_map(|k| keys.iter().position(|key| key == k));
    unlisted.chain(listed).collect()
}

/// The app's one `Projects`.
pub struct AppProjects(pub Entity<Projects>);

impl Global for AppProjects {}

pub struct Projects {
    pub store: ProjectStore,
    /// `keys[i]` names `store.windows[i]`.
    keys: Vec<WindowKey>,
    next_key: u64,
    pub config_dir: PathBuf,
    /// Problems found while loading saved state. Shown once, never written back.
    notices: Vec<String>,
    /// Git discovery of every open project.
    pub runtime: HashMap<ProjectId, ProjectRuntime>,
    pub login_shell: PathBuf,
    pub login_env: Option<Arc<LoginEnvironment>>,
    save_task: Option<Task<()>>,
    /// `projects.json` could not be read: never write it in this run.
    save_blocked: bool,
    watcher: Option<notify::RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    /// Parents of missing project folders, watched without their subfolders.
    watched_parents: HashSet<PathBuf>,
    fs_tx: smol::channel::Sender<notify::Result<notify::Event>>,
    fs_overflow: Arc<AtomicBool>,
    _fs_task: Task<()>,
}

impl EventEmitter<ProjectsEvent> for Projects {}

impl Projects {
    /// Reads `projects.json` in `config_dir`, with one key for each saved window.
    pub fn load(config_dir: PathBuf, cx: &mut Context<Self>) -> Self {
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
        let windows = store.windows.len();
        let mut this = Self {
            store,
            keys: Vec::new(),
            next_key: 0,
            config_dir,
            notices,
            runtime: HashMap::new(),
            login_shell: platform::user_login_shell(),
            login_env: None,
            save_task: None,
            save_blocked,
            watcher: None,
            watched: HashSet::new(),
            watched_parents: HashSet::new(),
            fs_tx,
            fs_overflow,
            _fs_task: fs_task,
        };
        for _ in 0..windows {
            let key = this.new_key();
            this.keys.push(key);
        }
        this.ensure_watcher();
        this.open_changed(cx);
        this.save_now();
        this
    }

    /// Runs the login shell in the background, for its environment (PATH).
    pub fn read_login_env(&mut self, cx: &mut Context<Self>) {
        let shell = self.login_shell.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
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
        })
        .detach();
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
            let alive = this
                .update(cx, |this, cx| this.apply_fs_change(change, cx))
                .is_ok();
            if !alive {
                break;
            }
        }
    }

    fn apply_fs_change(&mut self, mut change: FsChange, cx: &mut Context<Self>) {
        change.drop_housekeeping(self.runtime.values().filter_map(|rt| match &rt.discovery {
            Discovery::Git(info) => Some(info),
            _ => None,
        }));
        if change.is_empty() {
            return;
        }
        // A project root that appears or disappears changes its runtime state.
        let mut rediscover = Vec::new();
        for project in self.store.all_open() {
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
        cx.emit(ProjectsEvent::FsChanged(Arc::new(change)));
    }

    /// The UI tests stop the file watcher: GPUI's test scheduler does not allow its thread.
    #[cfg(test)]
    pub fn stop_watching(&mut self) {
        self.watcher = None;
        self.watched.clear();
        self.watched_parents.clear();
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

    /// Watches the roots and Git metadata directories of the projects open in any window.
    fn sync_watches(&mut self) {
        let mut wanted = HashSet::new();
        let mut missing = Vec::new();
        for project in self.store.all_open() {
            if project.root.is_dir() {
                wanted.insert(project.root.clone());
            } else if project.root.parent().is_some_and(Path::is_dir) {
                missing.push(project.root.clone());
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
        let (wanted, parents) = watch_sets(wanted, &missing);
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        // All stops first: a folder can go from one set to the other.
        let stopped = self.watched.difference(&wanted);
        for old in stopped.chain(self.watched_parents.difference(&parents)) {
            let _ = watcher.unwatch(old);
        }
        let started = wanted
            .difference(&self.watched)
            .map(|p| (p, RecursiveMode::Recursive));
        let parents_started = parents
            .difference(&self.watched_parents)
            .map(|p| (p, RecursiveMode::NonRecursive));
        for (new, mode) in started.chain(parents_started) {
            if let Err(e) = watcher.watch(new, mode) {
                log::warn!("cannot watch {}: {e}", new.display());
            }
        }
        self.watched = wanted;
        self.watched_parents = parents;
    }

    /// After an open list changed: discovers the projects that are newly open in any window,
    /// drops the state of projects that no window has open, and watches the open ones.
    fn open_changed(&mut self, cx: &mut Context<Self>) {
        let open: HashSet<ProjectId> = self.store.all_open().map(|p| p.id).collect();
        self.runtime.retain(|id, _| open.contains(id));
        for id in open {
            if !self.runtime.contains_key(&id) {
                self.discover(id, cx);
            }
        }
        self.sync_watches();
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
            cx.emit(ProjectsEvent::DiscoveryChanged);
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
                cx.emit(ProjectsEvent::DiscoveryChanged);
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

    // ---- windows

    fn index(&self, key: WindowKey) -> Option<usize> {
        self.keys.iter().position(|k| *k == key)
    }

    fn new_key(&mut self) -> WindowKey {
        self.next_key += 1;
        WindowKey(self.next_key)
    }

    /// The keys of the windows, from back to front.
    pub fn window_keys(&self) -> Vec<WindowKey> {
        self.keys.clone()
    }

    /// The problems found while loading; empty after the first call.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Adds a window (see `ProjectStore::add_window`) and returns its key.
    pub fn add_window(&mut self, window: WindowState, cx: &mut Context<Self>) -> WindowKey {
        self.store.add_window(window);
        let key = self.new_key();
        self.keys.push(key);
        self.changed(cx);
        key
    }

    /// Forgets a closed window: its projects close.
    pub fn forget_window(&mut self, key: WindowKey, cx: &mut Context<Self>) {
        let Some(w) = self.index(key) else {
            return;
        };
        self.keys.remove(w);
        if let Some(window) = self.store.remove_window(w) {
            for id in window.open {
                cx.emit(ProjectsEvent::ProjectClosed(key, id));
            }
        }
        self.changed(cx);
    }

    pub fn window(&self, key: WindowKey) -> Option<&WindowState> {
        self.index(key).map(|w| &self.store.windows[w])
    }

    /// The window's view and layout (the defaults for a window that is gone).
    pub fn ui(&self, key: WindowKey) -> &UiState {
        self.window(key).map_or(&UiState::DEFAULT, |w| &w.ui)
    }

    /// The window's open projects, in the order they were opened.
    pub fn open(&self, key: WindowKey) -> &[ProjectId] {
        self.window(key).map_or(&[], |w| w.open.as_slice())
    }

    /// The window's open projects, in the order they were opened.
    pub fn open_projects(&self, key: WindowKey) -> impl Iterator<Item = &Project> {
        self.store
            .open_projects(self.index(key).unwrap_or(usize::MAX))
    }

    /// The window that has the project open.
    pub fn window_of(&self, id: ProjectId) -> Option<WindowKey> {
        self.store.window_of(id).map(|w| self.keys[w])
    }

    /// Changes the window's layout or place, and saves it later.
    pub fn update_window(
        &mut self,
        key: WindowKey,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut WindowState),
    ) {
        if let Some(w) = self.index(key) {
            f(&mut self.store.windows[w]);
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    /// Changes the state that all windows share (saved tabs, base branches), and saves it later.
    pub fn update_store(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ProjectStore)) {
        f(&mut self.store);
        self.mark_dirty(cx);
        cx.notify();
    }

    /// Sets the base branch of a worktree (see `ProjectStore::set_review_base`).
    pub fn set_review_base(&mut self, worktree: PathBuf, text: &str, cx: &mut Context<Self>) {
        if self.store.set_review_base(&worktree, text) {
            self.mark_dirty(cx);
            cx.emit(ProjectsEvent::BaseChanged(worktree));
        }
    }

    /// Puts the windows in their order on screen, before the save at quit.
    pub fn order_windows(&mut self, front_to_back: &[WindowKey]) {
        let order = window_order(&self.keys, front_to_back);
        let mut windows: Vec<Option<WindowState>> = std::mem::take(&mut self.store.windows)
            .into_iter()
            .map(Some)
            .collect();
        let keys = std::mem::take(&mut self.keys);
        for i in order {
            if let Some(window) = windows[i].take() {
                self.store.windows.push(window);
                self.keys.push(keys[i]);
            }
        }
    }

    pub fn select_project(&mut self, key: WindowKey, id: ProjectId, cx: &mut Context<Self>) {
        let Some(w) = self.index(key) else {
            return;
        };
        if self.store.select_project(w, id) {
            self.mark_dirty(cx);
            cx.emit(ProjectsEvent::SelectionChanged(key));
            cx.notify();
        }
    }

    pub fn set_active_view(&mut self, key: WindowKey, view: ViewKind, cx: &mut Context<Self>) {
        let Some(w) = self.index(key) else {
            return;
        };
        let ui = &mut self.store.windows[w].ui;
        if ui.active_view != view {
            ui.active_view = view;
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    /// Opens and selects the project in the window. Returns the other window when that one has
    /// the project open; nothing changes then.
    pub fn open_project(
        &mut self,
        key: WindowKey,
        id: ProjectId,
        cx: &mut Context<Self>,
    ) -> Option<WindowKey> {
        let w = self.index(key)?;
        match self.store.open_project(w, id) {
            Opened::Here => {
                cx.emit(ProjectsEvent::SelectionChanged(key));
                self.changed(cx);
                None
            }
            Opened::Elsewhere(other) => Some(self.keys[other]),
            Opened::Unknown => None,
        }
    }

    /// Opens in the window the group's projects that no window has open.
    pub fn open_group(&mut self, key: WindowKey, group: GroupId, cx: &mut Context<Self>) {
        let Some(w) = self.index(key) else {
            return;
        };
        let before = self.store.windows[w].ui.selected_project;
        let opened = self.store.open_group(w, group);
        if !opened.is_empty() || before != self.store.windows[w].ui.selected_project {
            cx.emit(ProjectsEvent::SelectionChanged(key));
            self.changed(cx);
        }
    }

    /// Closes the project in the window. Callers must stop its terminal sessions first.
    pub fn close_project(&mut self, key: WindowKey, id: ProjectId, cx: &mut Context<Self>) {
        let Some(w) = self.index(key) else {
            return;
        };
        if self.store.close_project(w, id) {
            cx.emit(ProjectsEvent::ProjectClosed(key, id));
            cx.emit(ProjectsEvent::SelectionChanged(key));
            self.changed(cx);
        }
    }

    /// Adds each folder (a known folder keeps its project and group) and opens it in the window,
    /// unless another window has it open. Returns such a window when no folder opened here.
    pub fn add_projects(
        &mut self,
        key: WindowKey,
        roots: Vec<PathBuf>,
        group: Option<GroupId>,
        cx: &mut Context<Self>,
    ) -> Option<WindowKey> {
        let w = self.index(key)?;
        if roots.is_empty() {
            return None;
        }
        let (mut here, mut elsewhere) = (false, None);
        for root in roots {
            let root = root.canonicalize().unwrap_or(root);
            let id = self.store.add_project(root, group);
            match self.store.open_project(w, id) {
                Opened::Here => here = true,
                Opened::Elsewhere(other) => elsewhere = Some(self.keys[other]),
                Opened::Unknown => {}
            }
        }
        if here {
            cx.emit(ProjectsEvent::SelectionChanged(key));
        }
        self.changed(cx);
        if here { None } else { elsewhere }
    }

    /// Removes RAD's record of the project. Callers must stop its terminal sessions first.
    pub fn remove_project(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let owner = self.window_of(id);
        if self.store.remove_project(id).is_some() {
            if let Some(key) = owner {
                cx.emit(ProjectsEvent::ProjectClosed(key, id));
                cx.emit(ProjectsEvent::SelectionChanged(key));
            }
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

    /// After a change of the project list, the groups or an open list.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.open_changed(cx);
        self.mark_dirty(cx);
        cx.emit(ProjectsEvent::ProjectsChanged);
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

    pub fn set_language_server(&mut self, id: ProjectId, on: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.store.project_mut(id) {
            p.language_server = on;
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    /// Re-reads Git state of the window's open projects and asks its views to refresh.
    pub fn request_refresh(&mut self, key: WindowKey, manual: bool, cx: &mut Context<Self>) {
        for id in self.open(key).to_vec() {
            self.discover(id, cx);
        }
        cx.emit(ProjectsEvent::RefreshRequested { key, manual });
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
                        cx.emit(ProjectsEvent::Notice(format!(
                            "Saving the project list failed: {e}"
                        )));
                    });
                }
            }),
        );
    }

    /// Writes synchronously (used on quit and when the last window closes).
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

/// What to watch: the folders of `wanted` with their subfolders, none under another; and for each
/// root of `missing`, its parent without subfolders, where the root comes back, unless a watched
/// folder holds that parent already.
fn watch_sets(
    wanted: HashSet<PathBuf>,
    missing: &[PathBuf],
) -> (HashSet<PathBuf>, HashSet<PathBuf>) {
    let mut sorted: Vec<PathBuf> = wanted.into_iter().collect();
    sorted.sort();
    let mut minimal: Vec<PathBuf> = Vec::new();
    for p in sorted {
        if !minimal.iter().any(|m| p.starts_with(m)) {
            minimal.push(p);
        }
    }
    let parents = missing
        .iter()
        .filter_map(|root| root.parent())
        .filter(|parent| !minimal.iter().any(|m| parent.starts_with(m)))
        .map(Path::to_path_buf)
        .collect();
    (minimal.into_iter().collect(), parents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use notify::event::{CreateKind, EventKind, RemoveKind};

    #[test]
    fn a_missing_root_has_its_parent_watched_without_subfolders() {
        let set = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<HashSet<_>>();
        // Roots and Git folders, none under another.
        let (all, parents) = watch_sets(set(&["/p/a", "/p/a/.git", "/p/b"]), &[]);
        assert_eq!(all, set(&["/p/a", "/p/b"]));
        assert!(parents.is_empty());
        // A missing root: its parent, where the root comes back.
        let (all, parents) = watch_sets(set(&["/p/a"]), &[PathBuf::from("/q/gone")]);
        assert_eq!(all, set(&["/p/a"]));
        assert_eq!(parents, set(&["/q"]));
        // Not when a watched folder holds the parent with its subfolders.
        let (_, parents) = watch_sets(set(&["/p/a"]), &[PathBuf::from("/p/a/sub/gone")]);
        assert!(parents.is_empty());
    }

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

    #[test]
    fn windows_are_saved_back_to_front_with_unknown_ones_first() {
        let [a, b, c] = [WindowKey(1), WindowKey(2), WindowKey(3)];
        assert_eq!(window_order(&[a, b, c], &[b, a]), vec![2, 0, 1]);
        assert_eq!(window_order(&[a, b, c], &[]), vec![0, 1, 2]);
        assert_eq!(window_order(&[a, b], &[WindowKey(9), a]), vec![1, 0]);
    }

    fn worktree(root: &str, git_dir: &str, common_dir: &str) -> WorktreeInfo {
        WorktreeInfo {
            root: root.into(),
            git_dir: git_dir.into(),
            common_dir: common_dir.into(),
        }
    }

    fn change_of(paths: &[&str]) -> FsChange {
        FsChange {
            paths: paths.iter().map(PathBuf::from).collect(),
            ..FsChange::default()
        }
    }

    #[test]
    fn git_housekeeping_alone_is_no_change() {
        let mut change = change_of(&[
            "/r/.git/objects/pack/tmp_pack_x",
            "/r/.git/objects/ab/cdef",
            "/r/.git/logs/refs/heads/main",
        ]);
        change.drop_housekeeping(&[worktree("/r", "/r/.git", "/r/.git")]);
        assert!(change.is_empty(), "{change:?}");
    }

    #[test]
    fn refs_the_index_and_files_still_count_next_to_housekeeping() {
        let mut change = change_of(&[
            "/r/.git/index",
            "/r/.git/objects/ab/cdef",
            "/r/.git/refs/heads/main",
            "/r/src/main.rs",
        ]);
        change.drop_housekeeping(&[worktree("/r", "/r/.git", "/r/.git")]);
        assert_eq!(
            change.paths,
            ["/r/.git/index", "/r/.git/refs/heads/main", "/r/src/main.rs"].map(PathBuf::from)
        );
        assert!(!change.is_empty());
    }

    #[test]
    fn a_linked_worktree_drops_the_shared_objects_and_its_own_reflog() {
        let mut change = change_of(&[
            "/r/.git/objects/ab/cdef",
            "/r/.git/worktrees/w/HEAD",
            "/r/.git/worktrees/w/logs/HEAD",
        ]);
        change.drop_housekeeping(&[worktree("/w", "/r/.git/worktrees/w", "/r/.git")]);
        assert_eq!(change.paths, [PathBuf::from("/r/.git/worktrees/w/HEAD")]);
    }

    #[test]
    fn an_overflow_is_never_dropped() {
        let mut change = change_of(&["/r/.git/objects/ab/cdef"]);
        change.overflow = true;
        change.drop_housekeeping(&[worktree("/r", "/r/.git", "/r/.git")]);
        assert!(!change.is_empty());
    }
}
