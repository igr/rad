pub mod build_root;
pub mod launch;
#[cfg(test)]
mod live_tests;
pub mod position;
pub mod process;
pub mod settings;
pub mod transport;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use futures::channel::oneshot;
use gpui_kit::*;
use serde_json::{Value, json};

use crate::browse::document::{DocUri, file_uri};
use crate::projects::model::{Project, ProjectId, ProjectStore};
use crate::projects::shared::{FsChange, Projects, ProjectsEvent};
use build_root::{BuildRoot, build_root_for, cargo_root, is_build_file, node_root};
use position::{LineIndex, PositionEncoding};
use settings::LanguageSettings;
use transport::{Connection, Incoming, RpcError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Backend {
    Java,
    Kotlin,
    TypeScript,
    Rust,
}

impl Backend {
    const ALL: [Backend; 4] = [
        Backend::Java,
        Backend::Kotlin,
        Backend::TypeScript,
        Backend::Rust,
    ];

    pub fn for_uri(uri: &DocUri) -> Option<Self> {
        match uri.language() {
            "java" => Some(Backend::Java),
            "kotlin" => Some(Backend::Kotlin),
            "typescript" | "tsx" | "javascript" => Some(Backend::TypeScript),
            "rust" => Some(Backend::Rust),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Backend::Java => "Java (JDT LS)",
            Backend::Kotlin => "Kotlin LSP",
            Backend::TypeScript => "TypeScript 7",
            Backend::Rust => "rust-analyzer",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Backend::Java => "jdtls",
            Backend::Kotlin => "kotlin-lsp",
            Backend::TypeScript => "typescript",
            Backend::Rust => "rust-analyzer",
        }
    }

    /// Whether the server hears about changes of this file on disk.
    fn watches(self, path: &Path) -> bool {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        match self {
            Backend::Java | Backend::Kotlin => {
                is_build_file(path) || matches!(ext, "java" | "kt" | "kts")
            }
            Backend::TypeScript => {
                matches!(
                    ext,
                    "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs"
                ) || matches!(name, "package.json" | "tsconfig.json" | "jsconfig.json")
            }
            Backend::Rust => ext == "rs" || matches!(name, "Cargo.toml" | "Cargo.lock"),
        }
    }
}

/// The `languageId` that a server gets for the file. Java and Kotlin servers get their own, also
/// for a class file they returned.
fn language_id(backend: Backend, uri: &DocUri) -> &'static str {
    match backend {
        Backend::Java => "java",
        Backend::Kotlin => "kotlin",
        Backend::Rust => "rust",
        Backend::TypeScript => {
            let jsx = uri
                .path()
                .and_then(Path::extension)
                .is_some_and(|e| e.eq_ignore_ascii_case("jsx"));
            match uri.language() {
                "tsx" => "typescriptreact",
                "javascript" if jsx => "javascriptreact",
                other => other,
            }
        }
    }
}

/// Does a navigation target stay with the server that found it? A virtual document (a `jdt://`
/// class) does, and so does a file outside the server's root (the Rust standard library, a
/// `.d.ts` of the TypeScript install) when no other server takes it.
fn stays_with_server(target: &DocUri, root: &Path) -> bool {
    match target {
        DocUri::Virtual(_) => true,
        DocUri::File(path) => !path.starts_with(root),
        DocUri::Git { .. } => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerKey {
    pub backend: Backend,
    pub build: BuildRoot,
}

/// Why a project's files get no language server: its switch is off.
pub const SERVER_OFF: &str =
    "The language server is off for this project. Language → Language Server turns it on.";

#[derive(Clone, Debug, PartialEq)]
pub enum LanguageStatus {
    NotApplicable,
    NotStarted,
    Off,
    Starting(String),
    Ready(String),
    Failed(String),
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub struct NavTarget {
    pub uri: DocUri,
    pub range: lsp_types::Range,
    pub encoding: PositionEncoding,
    pub snippet: Option<String>,
    /// Build-root scope that produced the result.
    pub scope: Option<String>,
}

pub enum NavResult {
    Targets(Vec<NavTarget>),
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub enum LanguageEvent {
    VirtualDocument {
        uri: DocUri,
        result: Result<String, String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum ServerStatus {
    Starting,
    Running,
    Failed(String),
}

struct Server {
    key: ServerKey,
    status: ServerStatus,
    conn: Option<Arc<Connection>>,
    encoding: PositionEncoding,
    capabilities: Value,
    progress: HashMap<String, Progress>,
    service_ready: bool,
    process: Option<process::ServerProcess>,
    /// Kotlin LSP import phase from `intellij/workspaceImportState`.
    import_phase: Option<String>,
    /// Why the project did not import, by URI: the errors a server reports on a project folder
    /// or a build file (`import_error`). JDT LS still says it is ready after a failed import.
    import_errors: BTreeMap<String, String>,
    waiters: Vec<oneshot::Sender<Result<Arc<Connection>, String>>>,
    opened: HashMap<DocUri, (i32, u64)>,
    _task: Option<Task<()>>,
}

impl Server {
    fn new(key: ServerKey) -> Self {
        Server {
            key,
            status: ServerStatus::Starting,
            conn: None,
            encoding: PositionEncoding::Utf16,
            capabilities: Value::Null,
            progress: HashMap::new(),
            service_ready: false,
            process: None,
            import_phase: None,
            import_errors: BTreeMap::new(),
            waiters: Vec::new(),
            opened: HashMap::new(),
            _task: None,
        }
    }

    /// Messages leave out the backend name, except in `Ready`.
    fn status(&self) -> LanguageStatus {
        match &self.status {
            ServerStatus::Starting => LanguageStatus::Starting("starting…".into()),
            ServerStatus::Failed(e) => LanguageStatus::Failed(e.clone()),
            ServerStatus::Running => match self.progress.values().next() {
                Some(p) => LanguageStatus::Starting(format!("importing: {}", p.text())),
                None if self.key.backend == Backend::Java && !self.service_ready => {
                    LanguageStatus::Starting("importing…".into())
                }
                None if self.import_phase.as_deref() == Some("FAILED") => {
                    LanguageStatus::Failed("project import failed; see log, then Reimport".into())
                }
                None => match self.import_errors.values().next() {
                    Some(e) => LanguageStatus::Failed(format!("Project import failed:\n{e}")),
                    None => LanguageStatus::Ready(format!(
                        "{} · {}",
                        self.key.backend.name(),
                        self.key.build.label()
                    )),
                },
            },
        }
    }
}

/// One work-done progress (`$/progress`) of a server.
#[derive(Default)]
struct Progress {
    title: String,
    message: String,
    percentage: Option<u64>,
}

impl Progress {
    fn text(&self) -> String {
        let message = if self.message.is_empty() {
            String::new()
        } else {
            format!(" — {}", self.message)
        };
        let pct = self
            .percentage
            .map(|p| format!(" {p}%"))
            .unwrap_or_default();
        format!("{}{message}{pct}", self.title)
    }
}

/// What a `textDocument/publishDiagnostics` says about the project import. For a URI that is not
/// a Java or Kotlin source (a project folder, a build file): the URI and its first error, the
/// whole chain that ends with the cause, or `None` when it has no error now. `None` for a source
/// file, and for TypeScript and Rust: their errors are errors in the code.
fn import_error(backend: Backend, params: &Value) -> Option<(String, Option<String>)> {
    let uri = params.get("uri")?.as_str()?;
    if !matches!(backend, Backend::Java | Backend::Kotlin)
        || uri.ends_with(".java")
        || uri.ends_with(".kt")
    {
        return None;
    }
    let error = params
        .get("diagnostics")
        .and_then(Value::as_array)
        .and_then(|d| {
            d.iter()
                .find(|d| d.get("severity").and_then(Value::as_u64) == Some(1))
        })
        .and_then(|d| d.get("message")?.as_str())
        .map(|m| m.trim().to_string());
    Some((uri.to_string(), error))
}

/// Applies a `$/progress` notification. A field that `report` leaves out keeps its value.
fn apply_progress(progress: &mut HashMap<String, Progress>, params: &Value) {
    let token = params["token"].to_string();
    let value = &params["value"];
    match value["kind"].as_str() {
        Some("begin" | "report") => {
            let p = progress.entry(token).or_default();
            if let Some(title) = value["title"].as_str() {
                p.title = title.to_string();
            }
            if let Some(message) = value["message"].as_str() {
                p.message = message.to_string();
            }
            if let Some(pct) = value["percentage"].as_u64() {
                p.percentage = Some(pct);
            }
        }
        Some("end") => {
            progress.remove(&token);
        }
        _ => {}
    }
}

type ConnectionTask = Task<Result<Arc<Connection>, String>>;
type PositionRequest = (ServerKey, ConnectionTask, Value);

/// Which Browse views show each document. A document closes in its server when the last one
/// lets go, so a document that two windows show stays open while one of them closes it.
#[derive(Default)]
struct Viewers(HashMap<DocUri, HashSet<EntityId>>);

impl Viewers {
    fn show(&mut self, uri: &DocUri, viewer: EntityId) {
        self.0.entry(uri.clone()).or_default().insert(viewer);
    }

    /// Forgets that `viewer` shows `uri`; true when no viewer is left.
    fn hide(&mut self, uri: &DocUri, viewer: EntityId) -> bool {
        let Some(viewers) = self.0.get_mut(uri) else {
            return true;
        };
        viewers.remove(&viewer);
        if viewers.is_empty() {
            self.0.remove(uri);
            return true;
        }
        false
    }
}

/// The revision the servers see for a document's `text`: the same while the text stays, a new
/// one when it changes. Each Browse view counts its own revisions, so two windows' numbers could
/// match for different text; RAD gives the servers its own.
fn sync_revision(docs: &HashMap<DocUri, DocInfo>, next: &mut u64, uri: &DocUri, text: &str) -> u64 {
    match docs.get(uri) {
        Some(doc) if *doc.text == *text => doc.revision,
        _ => {
            *next += 1;
            *next
        }
    }
}

/// Documents RAD knows: text snapshot, revision and the server they belong to.
struct DocInfo {
    text: Arc<str>,
    revision: u64,
    key: Option<ServerKey>,
    /// The project's language server switch is off.
    off: bool,
}

pub struct LanguageManager {
    projects: Entity<Projects>,
    settings: LanguageSettings,
    settings_note: Option<String>,
    servers: HashMap<ServerKey, Server>,
    docs: HashMap<DocUri, DocInfo>,
    /// The last revision given to a document text (see `sync_revision`).
    next_revision: u64,
    viewers: Viewers,
    /// Which server returned a navigation target that no build root takes: a virtual document or
    /// a library file.
    target_owner: HashMap<DocUri, ServerKey>,
    log_dir: PathBuf,
    cache_dir: PathBuf,
    /// A server start waits for the login shell environment (PATH) to be known.
    env_pending: bool,
    /// Build roots whose server state is discarded on the next launch (Reimport).
    pending_wipe: HashSet<ServerKey>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<LanguageEvent> for LanguageManager {}

/// The app's one `LanguageManager`: every window's documents use its servers.
pub struct AppLanguage(pub Entity<LanguageManager>);

impl Global for AppLanguage {}

const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// Stops every language server RAD started (only their own process groups).
pub fn kill_all_server_groups() {
    process::kill_all_registered();
}

impl LanguageManager {
    pub fn new(projects: Entity<Projects>, cx: &mut Context<Self>) -> Self {
        let data_dir = crate::projects::persistence::data_dir();
        let config_dir = projects.read(cx).config_dir.clone();
        let (settings, settings_note) = LanguageSettings::load(&config_dir);
        let log_dir = data_dir.join("logs");
        let _ = std::fs::create_dir_all(&log_dir);
        let subs = vec![
            cx.observe(&projects, |this: &mut Self, projects, cx| {
                if this.env_pending && projects.read(cx).login_env.is_some() {
                    this.env_pending = false;
                    this.start_pending(cx);
                }
            }),
            // Once for all windows: file changes and closed projects.
            cx.subscribe(&projects, |this, _, ev: &ProjectsEvent, cx| match ev {
                ProjectsEvent::FsChanged(change) => this.files_changed(change, cx),
                ProjectsEvent::ProjectClosed(..) => this.project_closed(cx),
                _ => {}
            }),
        ];
        Self {
            projects,
            settings,
            settings_note,
            servers: HashMap::new(),
            docs: HashMap::new(),
            next_revision: 0,
            viewers: Viewers::default(),
            target_owner: HashMap::new(),
            log_dir,
            cache_dir: data_dir.join("cache"),
            env_pending: false,
            pending_wipe: HashSet::new(),
            _subscriptions: subs,
        }
    }

    /// Starts servers for open documents once the login environment is available.
    fn start_pending(&mut self, cx: &mut Context<Self>) {
        let uris: Vec<DocUri> = self
            .docs
            .keys()
            .filter(|u| matches!(u, DocUri::File(_)))
            .cloned()
            .collect();
        for uri in uris {
            self.attach_doc(&uri, cx);
        }
        cx.notify();
    }

    /// Finds and remembers the server of a known document, then starts it and syncs the document.
    fn attach_doc(&mut self, uri: &DocUri, cx: &mut Context<Self>) {
        let key = self.key_for(None, uri, cx);
        let off = matches!(&key, Err(e) if e == SERVER_OFF);
        let key = key.ok();
        if let Some(doc) = self.docs.get_mut(uri) {
            doc.key = key.clone();
            doc.off = off;
        }
        if let Some(key) = key {
            self.ensure_server(&key, cx);
            self.sync_doc(&key, uri);
        }
    }

    /// Changes the server settings in config.json (keeping what `change` leaves alone) and
    /// applies the result.
    pub fn update_settings(
        &mut self,
        change: impl FnOnce(&mut LanguageSettings),
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let config_dir = self.projects.read(cx).config_dir.clone();
        let settings =
            crate::config::update_language_servers(&config_dir, change).map_err(|e| {
                format!(
                    "Could not save {}: {e}",
                    crate::platform::tilde(&crate::config::config_path(&config_dir))
                )
            })?;
        self.apply_settings(Some(settings), None, cx);
        Ok(())
    }

    /// Takes settings read from config.json (`None`: keep the current ones) and the note about
    /// them. Running servers restart only when the settings changed.
    pub fn apply_settings(
        &mut self,
        settings: Option<LanguageSettings>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.settings_note = note;
        if let Some(settings) = settings.filter(|s| *s != self.settings) {
            let old = std::mem::replace(&mut self.settings, settings);
            let mut keys = servers_to_restart(&old, &self.settings, self.servers.keys());
            // A failed server gets another try with the new settings.
            for (key, s) in &self.servers {
                if matches!(s.status, ServerStatus::Failed(_)) && !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
            self.restart(keys, false, cx);
        }
        cx.notify();
    }

    pub fn log_path(&self) -> PathBuf {
        self.log_dir.clone()
    }

    /// The server key for a document opened in `project`. A document that no build root takes
    /// (a `jdt://` class, the Rust standard library) stays with the server that returned it.
    fn key_for(
        &self,
        project: Option<ProjectId>,
        uri: &DocUri,
        cx: &App,
    ) -> Result<ServerKey, String> {
        let backend = Backend::for_uri(uri).ok_or("No language service for this file type")?;
        let key = match uri {
            DocUri::Virtual(_) => Err(
                "This dependency source is not attached to a running language server.".to_string(),
            ),
            _ => self.build_key_for(backend, project, uri, cx),
        };
        key.or_else(|e| self.target_owner.get(uri).cloned().ok_or(e))
    }

    /// The server key from the build root of a file in `project`.
    fn build_key_for(
        &self,
        backend: Backend,
        project: Option<ProjectId>,
        uri: &DocUri,
        cx: &App,
    ) -> Result<ServerKey, String> {
        let path = uri
            .path()
            .ok_or("Git snapshots are not indexed by language services")?;
        let ws = self.projects.read(cx);
        let project = ws
            .store
            .serving_project(project, path)
            .ok_or("The file is outside every project")?;
        if !project.language_server {
            return Err(SERVER_OFF.into());
        }
        let limit = ws
            .worktree(project.id)
            .map(|w| w.root.clone())
            .filter(|w| path.starts_with(w))
            .unwrap_or_else(|| project.root.clone());
        let dir = path.parent().unwrap_or(path);
        let build = match backend {
            Backend::Java | Backend::Kotlin => build_root_for(dir, &limit, project.build_root_override.as_deref())
                .ok_or("No Maven or Gradle build was found for this file, so semantic navigation is unavailable. If the project belongs to a larger build, use Language → Set Build Root…")?,
            Backend::TypeScript => node_root(dir, &limit).ok_or(
                "The file is outside the project, so Definition and References are unavailable.",
            )?,
            Backend::Rust => cargo_root(dir, &limit).ok_or(
                "No Cargo.toml was found for this file, so Definition and References are unavailable.",
            )?,
        };
        Ok(ServerKey { backend, build })
    }

    pub fn status_for(&self, uri: &DocUri) -> LanguageStatus {
        if Backend::for_uri(uri).is_none() {
            return LanguageStatus::NotApplicable;
        }
        let key = match uri {
            DocUri::File(_) => self.docs.get(uri).and_then(|d| d.key.as_ref()),
            DocUri::Virtual(_) => self.target_owner.get(uri),
            DocUri::Git { .. } => None,
        };
        let off = matches!(uri, DocUri::File(_)) && self.docs.get(uri).is_some_and(|d| d.off);
        match key.and_then(|k| self.servers.get(k)) {
            None if off => LanguageStatus::Off,
            None if self.env_pending => {
                LanguageStatus::Starting("waiting for the shell environment…".into())
            }
            None => {
                if matches!(uri, DocUri::Git { .. }) {
                    return LanguageStatus::Unavailable("Snapshot: no semantic navigation".into());
                }
                match &self.settings_note {
                    Some(n) => LanguageStatus::Unavailable(n.clone()),
                    None => LanguageStatus::NotStarted,
                }
            }
            Some(s) => match s.status() {
                LanguageStatus::Starting(m) => {
                    LanguageStatus::Starting(format!("{} {m}", s.key.backend.name()))
                }
                other => other,
            },
        }
    }

    // ---- document synchronization

    /// `viewer` (a Browse view) shows the document with this text.
    pub fn document_changed(
        &mut self,
        uri: &DocUri,
        text: Arc<str>,
        viewer: EntityId,
        cx: &mut Context<Self>,
    ) {
        if Backend::for_uri(uri).is_none() {
            return;
        }
        self.viewers.show(uri, viewer);
        let revision = sync_revision(&self.docs, &mut self.next_revision, uri, &text);
        self.docs.insert(
            uri.clone(),
            DocInfo {
                text,
                revision,
                key: None,
                off: false,
            },
        );
        // Start the service lazily when a Java/Kotlin file is first shown.
        self.attach_doc(uri, cx);
        cx.notify();
    }

    /// `viewer` no longer shows the document; it closes when no window shows it.
    pub fn document_closed(&mut self, uri: &DocUri, viewer: EntityId, _cx: &mut Context<Self>) {
        if !self.viewers.hide(uri, viewer) {
            return;
        }
        self.docs.remove(uri);
        for s in self.servers.values_mut() {
            if s.opened.remove(uri).is_some()
                && let (Some(conn), Some(lsp)) = (&s.conn, uri.to_lsp())
            {
                let _ = conn.notify(
                    "textDocument/didClose",
                    json!({"textDocument": {"uri": lsp.as_str()}}),
                );
            }
        }
    }

    /// Sends didOpen/didChange so the server sees RAD's current snapshot.
    fn sync_doc(&mut self, key: &ServerKey, uri: &DocUri) {
        let Some(doc) = self.docs.get(uri) else {
            return;
        };
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        let Some(conn) = server.conn.clone() else {
            return;
        };
        if server.status != ServerStatus::Running {
            return;
        }
        let Some(lsp) = uri.to_lsp() else { return };
        match server.opened.get(uri).copied() {
            None => {
                let _ = conn.notify(
                    "textDocument/didOpen",
                    json!({"textDocument": {
                        "uri": lsp.as_str(),
                        "languageId": language_id(key.backend, uri),
                        "version": 1,
                        "text": &*doc.text,
                    }}),
                );
                server.opened.insert(uri.clone(), (1, doc.revision));
            }
            Some((version, revision)) if revision != doc.revision => {
                let version = version + 1;
                let _ = conn.notify(
                    "textDocument/didChange",
                    json!({
                        "textDocument": {"uri": lsp.as_str(), "version": version},
                        "contentChanges": [{"text": &*doc.text}],
                    }),
                );
                server.opened.insert(uri.clone(), (version, doc.revision));
            }
            _ => {}
        }
    }

    pub fn files_changed(&mut self, change: &FsChange, _cx: &mut Context<Self>) {
        if self.servers.values().all(|s| s.conn.is_none()) {
            return;
        }
        let events = watched_file_events(change);
        for server in self.servers.values_mut() {
            let Some(conn) = server.conn.clone() else {
                continue;
            };
            let changes: Vec<Value> = events
                .iter()
                .filter(|(p, _)| p.starts_with(&server.key.build.root))
                .filter(|(p, _)| server.key.backend.watches(p))
                .filter(|(p, _)| !server.opened.contains_key(&DocUri::File(p.to_path_buf())))
                .map(|(_, event)| event.clone())
                .collect();
            if !changes.is_empty() {
                let _ = conn.notify(
                    "workspace/didChangeWatchedFiles",
                    json!({"changes": changes}),
                );
            }
        }
    }

    // ---- server lifecycle

    fn ensure_server(&mut self, key: &ServerKey, cx: &mut Context<Self>) {
        if self.servers.contains_key(key) {
            return;
        }
        let Some(login) = self.projects.read(cx).login_env.clone() else {
            // Resolving executables needs the login shell's PATH (Finder launches lack it).
            self.env_pending = true;
            return;
        };
        let dirs = login.path_dirs();
        let mut server = Server::new(key.clone());
        // Locking the cache, finding Java (a process) and spawning happen off the UI thread.
        let cache = self.server_cache_dir(key);
        let settings = self.settings.clone();
        let log_dir = self.log_dir.clone();
        let wipe = self.pending_wipe.remove(key);
        let path_var = login.path_var().map(str::to_string);
        let k = key.clone();
        server._task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let k2 = k.clone();
                let launched = cx
                    .background_spawn(async move {
                        // Waits briefly for a restarting server to release the same state.
                        let lock = process::StateLock::acquire(&cache, Duration::from_secs(5))?;
                        if wipe {
                            lock.wipe()
                                .map_err(|e| format!("cannot reset the server state: {e}"))?;
                        }
                        let plan = launch::launch_plan(
                            &k2,
                            &settings,
                            &lock.dir,
                            &dirs,
                            path_var.as_deref(),
                        )?;
                        spawn_process(&log_dir, &k2, plan, lock)
                    })
                    .await;
                // When the server is gone, dropping `launched` stops its process.
                let started = this.update(cx, |this, cx| {
                    let server = this.servers.get_mut(&k)?;
                    match launched {
                        Ok((proc_, conn, rx, init_options)) => {
                            server.process = Some(proc_);
                            server.conn = Some(conn.clone());
                            let init = launch::initialize_params(&k, &init_options);
                            cx.notify();
                            Some((conn, rx, init))
                        }
                        Err(e) => {
                            server.status = ServerStatus::Failed(e.clone());
                            for w in server.waiters.drain(..) {
                                let _ = w.send(Err(e.clone()));
                            }
                            cx.notify();
                            None
                        }
                    }
                });
                if let Ok(Some((conn, rx, init))) = started {
                    Self::run_server(this, k, conn, rx, init, cx).await;
                }
            }),
        );
        self.servers.insert(key.clone(), server);
        cx.notify();
    }

    fn server_cache_dir(&self, key: &ServerKey) -> PathBuf {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.build.root.hash(&mut h);
        let name = key
            .build
            .root
            .file_name()
            .map(|n| {
                n.to_string_lossy()
                    .replace(|c: char| !c.is_ascii_alphanumeric(), "_")
            })
            .unwrap_or_default();
        self.cache_dir
            .join(key.backend.slug())
            .join(format!("{name}-{:016x}", h.finish()))
    }

    async fn run_server(
        this: WeakEntity<Self>,
        key: ServerKey,
        conn: Arc<Connection>,
        rx: smol::channel::Receiver<Incoming>,
        init_params: Value,
        cx: &mut AsyncApp,
    ) {
        let rx2 = rx.clone();
        let conn2 = conn.clone();
        let key2 = key.clone();
        let this2 = this.clone();
        // Serve server-to-client messages while initialize is in flight as well.
        let pump = cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(msg) = rx2.recv().await {
                let closed = matches!(msg, Incoming::Closed);
                if this2
                    .update(cx, |this, cx| this.handle_incoming(&key2, &conn2, msg, cx))
                    .is_err()
                    || closed
                {
                    break;
                }
            }
        });
        let result = timed_request(&conn, "initialize", init_params, cx)
            .await
            .map_err(|e| match e.as_str() {
                TIMED_OUT => {
                    "no answer in time; use Language → Restart Language Server".to_string()
                }
                _ => e,
            });
        let _ = this.update(cx, |this, cx| {
            let Some(server) = this.servers.get_mut(&key) else {
                return;
            };
            match result {
                Ok(v) => {
                    server.capabilities = v.get("capabilities").cloned().unwrap_or(Value::Null);
                    let enc: Option<lsp_types::PositionEncodingKind> = server
                        .capabilities
                        .get("positionEncoding")
                        .and_then(|e| serde_json::from_value(e.clone()).ok());
                    server.encoding = PositionEncoding::from_lsp(enc.as_ref());
                    let _ = conn.notify("initialized", json!({}));
                    if key.backend == Backend::Java {
                        let _ = conn.notify(
                            "workspace/didChangeConfiguration",
                            json!({"settings": launch::jdt_settings()}),
                        );
                    }
                    server.status = ServerStatus::Running;
                    for w in server.waiters.drain(..) {
                        let _ = w.send(Ok(conn.clone()));
                    }
                    let uris: Vec<DocUri> = this
                        .docs
                        .iter()
                        .filter(|(_, d)| d.key.as_ref() == Some(&key))
                        .map(|(u, _)| u.clone())
                        .collect();
                    for u in uris {
                        this.sync_doc(&key, &u);
                    }
                }
                Err(e) => {
                    server.status = ServerStatus::Failed(format!("initialize failed: {e}"));
                    for w in server.waiters.drain(..) {
                        let _ = w.send(Err(e.clone()));
                    }
                }
            }
            cx.notify();
        });
        pump.await;
    }

    fn handle_incoming(
        &mut self,
        key: &ServerKey,
        conn: &Arc<Connection>,
        msg: Incoming,
        cx: &mut Context<Self>,
    ) {
        let Some(server) = self.servers.get_mut(key) else {
            return;
        };
        if !server.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn)) {
            return; // message from a replaced process
        }
        match msg {
            Incoming::Notification { method, params } => match method.as_str() {
                "$/progress" => {
                    apply_progress(&mut server.progress, &params);
                    cx.notify();
                }
                "intellij/workspaceImportState" => {
                    server.import_phase = params
                        .get("phase")
                        .and_then(|p| p.as_str())
                        .map(str::to_string);
                    cx.notify();
                }
                "language/status" => {
                    let kind = params
                        .get("type")
                        .and_then(|t| t.as_str())
                        .unwrap_or_default();
                    if kind == "ServiceReady" || kind == "Started" {
                        server.service_ready = true;
                    }
                    cx.notify();
                }
                "textDocument/publishDiagnostics" => {
                    if let Some((uri, error)) = import_error(key.backend, &params) {
                        match error {
                            Some(e) => server.import_errors.insert(uri, e),
                            None => server.import_errors.remove(&uri),
                        };
                        cx.notify();
                    }
                }
                "window/logMessage"
                | "window/showMessage"
                | "language/eventNotification"
                | "intellij/importLog"
                | "intellij/workspaceImportStatus" => {}
                other => log::debug!("{}: ignored notification {other}", key.backend.name()),
            },
            Incoming::Request { id, method, params } => {
                let reply = match method.as_str() {
                    "workspace/configuration" => {
                        let state_dir = server.process.as_ref().map(|p| p.lock.dir.as_path());
                        Ok(launch::configuration_reply(
                            key.backend,
                            state_dir.unwrap_or(Path::new("")),
                            &params,
                        ))
                    }
                    "client/registerCapability"
                    | "client/unregisterCapability"
                    | "window/workDoneProgress/create"
                    | "window/showMessageRequest"
                    | "window/showDocument" => Ok(Value::Null),
                    "workspace/workspaceFolders" => {
                        let uri = file_uri(&key.build.root).map(|u| u.as_str().to_string());
                        Ok(json!([{"uri": uri, "name": key.build.label()}]))
                    }
                    // RAD is read-only: never apply edits requested by a server.
                    "workspace/applyEdit" => {
                        Ok(json!({"applied": false, "failureReason": "RAD is a read-only client"}))
                    }
                    _ => Err((-32601, format!("method not supported by RAD: {method}"))),
                };
                let _ = conn.respond(id, reply);
            }
            Incoming::Closed => {
                // Peek only: the leader stays unreaped until the group is stopped.
                let code = server
                    .process
                    .as_ref()
                    .and_then(|p| crate::platform::peek_exit(p.pgid))
                    .unwrap_or_else(|| "connection closed".into());
                let hint = server
                    .process
                    .as_ref()
                    .and_then(|p| launch::diagnose_exit(key.backend, &p.lock.dir))
                    .unwrap_or_else(|| "see the language server log, then Restart".into());
                server.status = ServerStatus::Failed(format!("the server exited ({code}): {hint}"));
                server.conn = None;
                server.opened.clear();
                for w in server.waiters.drain(..) {
                    let _ = w.send(Err("server exited".into()));
                }
                cx.notify();
            }
        }
    }

    /// Waits until the server for `key` is initialized.
    fn connection(
        &mut self,
        key: &ServerKey,
        cx: &mut Context<Self>,
    ) -> Task<Result<Arc<Connection>, String>> {
        self.ensure_server(key, cx);
        let Some(server) = self.servers.get_mut(key) else {
            return Task::ready(Err(if self.env_pending {
                "still reading your login shell environment; try again in a moment".into()
            } else {
                "no server".into()
            }));
        };
        match (&server.status, &server.conn) {
            (ServerStatus::Running, Some(conn)) => Task::ready(Ok(conn.clone())),
            (ServerStatus::Failed(e), _) => Task::ready(Err(e.clone())),
            _ => {
                let (tx, rx) = oneshot::channel();
                server.waiters.push(tx);
                let timer = cx.background_executor().timer(REQUEST_TIMEOUT);
                cx.background_spawn(async move {
                    futures::select! {
                        r = rx.fuse() => r.unwrap_or_else(|_| Err("server stopped".into())),
                        _ = timer.fuse() => Err("the language service did not start in time; see its log".into()),
                    }
                })
            }
        }
    }

    /// Stops a server. `wait` blocks until its process group is gone (app quit); otherwise the
    /// group is stopped on a helper thread and its state lock is released afterwards.
    fn stop_server(mut server: Server, wait: bool) {
        if let Some(conn) = server.conn.take() {
            let (_, _shutdown) = conn.request("shutdown", Value::Null);
            let _ = conn.notify("exit", Value::Null);
        }
        if let Some(p) = server.process.take() {
            if wait {
                p.terminate(Duration::from_millis(300));
            } else {
                std::thread::spawn(move || p.terminate(Duration::from_secs(1)));
            }
        }
        for w in server.waiters.drain(..) {
            let _ = w.send(Err("server stopped".into()));
        }
    }

    pub fn shutdown_all(&mut self, cx: &mut Context<Self>) {
        for (_, s) in self.servers.drain() {
            Self::stop_server(s, true);
        }
        self.target_owner.clear();
        cx.notify();
    }

    fn stop(&mut self, key: &ServerKey) {
        if let Some(s) = self.servers.remove(key) {
            Self::stop_server(s, false);
        }
    }

    fn restart(&mut self, keys: Vec<ServerKey>, wipe: bool, cx: &mut Context<Self>) {
        for key in keys {
            self.stop(&key);
            if wipe {
                // The next launch wipes the state after it holds the lock (old server gone).
                self.pending_wipe.insert(key.clone());
            }
            self.ensure_server(&key, cx);
        }
        cx.notify();
    }

    fn keys_for_project(&self, project: ProjectId, cx: &App) -> Vec<ServerKey> {
        let ws = self.projects.read(cx);
        let Some(p) = ws.store.project(project) else {
            return Vec::new();
        };
        self.servers
            .keys()
            .filter(|k| serves_project(&k.build.root, &p.root))
            .cloned()
            .collect()
    }

    pub fn restart_for_project(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        let keys = self.keys_for_project(project, cx);
        self.restart(keys, false, cx);
    }

    /// Applies a changed build root or language server switch: stops the project's servers that
    /// no other open project uses and attaches the open documents again.
    pub fn reconfigure_project(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        let ws = self.projects.read(cx);
        let keys = ws
            .store
            .project(project)
            .map(|p| servers_to_stop(p, &ws.store, self.servers.keys(), &self.docs))
            .unwrap_or_default();
        for key in keys {
            self.stop(&key);
        }
        // A dependency source of a stopped server must not start that server again.
        self.target_owner
            .retain(|_, k| self.servers.contains_key(k));
        self.start_pending(cx);
    }

    /// Re-imports by discarding the server's cache directory and starting again.
    pub fn reimport_for_project(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        let keys = self.keys_for_project(project, cx);
        self.restart(keys, true, cx);
    }

    /// Stops the servers that no project open in any window uses any more.
    pub fn project_closed(&mut self, cx: &mut Context<Self>) {
        let ws = self.projects.read(cx);
        let roots: Vec<PathBuf> = ws.store.all_open().map(|p| p.root.clone()).collect();
        let worktrees: Vec<PathBuf> = ws
            .store
            .all_open()
            .filter_map(|p| ws.worktree(p.id).map(|w| w.root.clone()))
            .collect();
        let unused: Vec<ServerKey> = self
            .servers
            .keys()
            .filter(|k| !server_in_use(&k.build.root, &roots, &worktrees))
            .cloned()
            .collect();
        for key in unused {
            self.stop(&key);
        }
        self.target_owner
            .retain(|_, k| self.servers.contains_key(k));
        cx.notify();
    }

    // ---- navigation requests

    fn position_request(
        &mut self,
        project: ProjectId,
        uri: &DocUri,
        text: Arc<str>,
        offset: usize,
        cx: &mut Context<Self>,
    ) -> Result<PositionRequest, String> {
        let key = self.key_for(Some(project), uri, cx)?;
        let lsp = uri
            .to_lsp()
            .ok_or("This document cannot be sent to a language server")?;
        if matches!(uri, DocUri::File(_)) {
            let revision = sync_revision(&self.docs, &mut self.next_revision, uri, &text);
            self.docs.insert(
                uri.clone(),
                DocInfo {
                    text: text.clone(),
                    revision,
                    key: Some(key.clone()),
                    off: false,
                },
            );
        }
        let conn = self.connection(&key, cx);
        self.sync_doc(&key, uri);
        let enc = self
            .servers
            .get(&key)
            .map(|s| s.encoding)
            .unwrap_or_default();
        let pos = LineIndex::new(&text).lsp_position(&text, offset, enc);
        let params = json!({"textDocument": {"uri": lsp.as_str()}, "position": pos});
        Ok((key, conn, params))
    }

    pub fn definition(
        &mut self,
        project: ProjectId,
        uri: &DocUri,
        text: Arc<str>,
        offset: usize,
        cx: &mut Context<Self>,
    ) -> Task<NavResult> {
        self.navigation(
            project,
            uri,
            text,
            offset,
            "textDocument/definition",
            true,
            cx,
        )
    }

    /// Go to Definition asked ahead for Browse's Definition button. Nobody reads its answer, so an
    /// empty one does not look for Kotlin sources to explain itself.
    pub fn probe_definition(
        &mut self,
        project: ProjectId,
        uri: &DocUri,
        text: Arc<str>,
        offset: usize,
        cx: &mut Context<Self>,
    ) -> Task<NavResult> {
        self.navigation(
            project,
            uri,
            text,
            offset,
            "textDocument/definition",
            false,
            cx,
        )
    }

    pub fn references(
        &mut self,
        project: ProjectId,
        uri: &DocUri,
        text: Arc<str>,
        offset: usize,
        cx: &mut Context<Self>,
    ) -> Task<NavResult> {
        self.navigation(
            project,
            uri,
            text,
            offset,
            "textDocument/references",
            true,
            cx,
        )
    }

    /// `explain`: an empty Java definition says when Kotlin sources may be the cause.
    #[allow(clippy::too_many_arguments)]
    fn navigation(
        &mut self,
        project: ProjectId,
        uri: &DocUri,
        text: Arc<str>,
        offset: usize,
        method: &'static str,
        explain: bool,
        cx: &mut Context<Self>,
    ) -> Task<NavResult> {
        let (key, conn, mut params) = match self.position_request(project, uri, text, offset, cx) {
            Ok(v) => v,
            Err(e) => return Task::ready(NavResult::Unavailable(e)),
        };
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration": false});
        }
        let open_texts: HashMap<PathBuf, Arc<str>> = self
            .docs
            .iter()
            .filter_map(|(u, d)| u.path().map(|p| (p.to_path_buf(), d.text.clone())))
            .collect();
        let scope = key.build.label();
        let this = cx.entity().downgrade();
        let is_java = key.backend == Backend::Java;
        let build_root = key.build.root.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            let conn = match conn.await {
                Ok(c) => c,
                Err(e) => return NavResult::Unavailable(format!("Language service unavailable: {e}")),
            };
            let mixed_hint = move || {
                if contains_kotlin_sources(&build_root) {
                    " This build also has Kotlin sources: JDT LS cannot resolve Kotlin declarations, so Java → Kotlin navigation is not supported. Navigate from the Kotlin file instead."
                } else {
                    ""
                }
            };
            // JDT answers references at an unresolved name with the enclosing method; only trust
            // references when a declaration resolves at the same position.
            if is_java && method == "textDocument/references" {
                let mut def_params = params.clone();
                if let Some(obj) = def_params.as_object_mut() {
                    obj.remove("context");
                }
                match timed_request(&conn, "textDocument/definition", def_params, cx).await {
                    Ok(v) if parse_locations(&v, PositionEncoding::Utf16, "").is_empty() => {
                        let hint = mixed_hint.clone();
                        let hint = cx.background_spawn(async move { hint() }).await;
                        return NavResult::Unavailable(format!(
                            "No declaration resolves at this position, so references are not shown.{hint}"
                        ));
                    }
                    Ok(_) => {}
                    Err(e) => return NavResult::Unavailable(e),
                }
            }
            let value = match timed_request(&conn, method, params, cx).await {
                Ok(v) => v,
                Err(e) => return NavResult::Unavailable(e),
            };
            let encoding = this
                .read_with(cx, |this: &Self, _| this.servers.get(&key).map(|s| s.encoding).unwrap_or_default())
                .unwrap_or_default();
            let mut targets = parse_locations(&value, encoding, &scope);
            if explain && targets.is_empty() && is_java && method == "textDocument/definition" {
                let hint = mixed_hint.clone();
                let hint = cx.background_spawn(async move { hint() }).await;
                if !hint.is_empty() {
                    return NavResult::Unavailable(format!("No definition found.{hint}"));
                }
            }
            let _ = this.update(cx, |this, _| {
                remember_owners(&mut this.target_owner, &this.servers, &key, &targets);
            });
            targets = cx
                .background_spawn(async move {
                    add_snippets(&mut targets, &open_texts);
                    targets
                })
                .await;
            NavResult::Targets(targets)
        })
    }

    /// Fetches the text of a server-provided virtual document (for example a `jdt://` class).
    pub fn request_virtual_document(&mut self, uri: DocUri, cx: &mut Context<Self>) {
        let Some(key) = self.target_owner.get(&uri).cloned() else {
            cx.emit(LanguageEvent::VirtualDocument {
                uri,
                result: Err("This dependency source is no longer attached to a running language server. Navigate to it again.".into()),
            });
            return;
        };
        let conn = self.connection(&key, cx);
        let caps = self
            .servers
            .get(&key)
            .map(|s| s.capabilities.clone())
            .unwrap_or_default();
        let Some(lsp) = uri.to_lsp() else { return };
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = async {
                let conn = conn.await?;
                let standard = caps.pointer("/workspace/textDocumentContent").is_some();
                if standard
                    && let Ok(v) =
                        timed_request(&conn, "workspace/textDocumentContent", json!({"uri": lsp.as_str()}), cx).await
                    && let Some(text) = v.get("text").and_then(|t| t.as_str())
                {
                    return Ok(text.to_string());
                }
                match timed_request(&conn, "java/classFileContents", json!({"uri": lsp.as_str()}), cx).await {
                    Ok(Value::String(s)) if !s.is_empty() => Ok(s),
                    Ok(_) => Err("The language server has no source for this class (no source attachment was found).".to_string()),
                    Err(e) => Err(format!("Could not load the dependency source: {e}")),
                }
            }
            .await;
            let _ = this.update(cx, |_, cx| cx.emit(LanguageEvent::VirtualDocument { uri, result }));
        })
        .detach();
    }
}

type Launched = (
    process::ServerProcess,
    Arc<Connection>,
    smol::channel::Receiver<Incoming>,
    Value,
);

/// Starts the server process in its own process group, with stderr in RAD's log directory.
/// Also returns the plan's initialization options.
fn spawn_process(
    log_dir: &Path,
    key: &ServerKey,
    plan: launch::LaunchPlan,
    lock: process::StateLock,
) -> Result<Launched, String> {
    // One log per backend and build root: <backend>-<root>.log
    let log_file = log_dir.join(format!(
        "{}-{}.log",
        key.backend.slug(),
        plan.state_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let stderr = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file)
        .map_err(|e| format!("cannot open log {}: {e}", crate::platform::tilde(&log_file)))?;
    let mut command = plan.command();
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr))
        .process_group(0);
    log::info!(
        "starting {} {:?} for {}",
        plan.program.display(),
        plan.args,
        key.build.root.display()
    );
    let mut child = command.spawn().map_err(|e| {
        format!(
            "cannot start {}: {e}",
            crate::platform::tilde(&plan.program)
        )
    })?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    // Registered at once, so every quit path can stop it even if the UI side never sees it.
    let proc_ = process::ServerProcess::new(child, lock);
    let (tx, rx) = smol::channel::unbounded();
    let conn = Connection::start(stdout, stdin, tx);
    Ok((proc_, conn, rx, plan.init_options))
}

const TIMED_OUT: &str =
    "The language service did not answer in time (it may still be importing). Try again.";

async fn timed_request(
    conn: &Arc<Connection>,
    method: &str,
    params: Value,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let (id, rx) = conn.request(method, params);
    let timer = cx.background_executor().timer(REQUEST_TIMEOUT);
    futures::select! {
        r = rx.fuse() => r.unwrap_or(Err(RpcError::Disconnected)).map_err(|e| format!("Request failed: {e}")),
        _ = timer.fuse() => {
            conn.cancel(id);
            Err(TIMED_OUT.into())
        }
    }
}

/// True when a build root has Kotlin sources (bounded search, build output skipped).
pub fn contains_kotlin_sources(root: &Path) -> bool {
    ignore::WalkBuilder::new(root)
        .max_depth(Some(8))
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.depth() > 0
                && crate::browse::search::DEFAULT_EXCLUDED_DIRS.contains(&name.as_ref()))
        })
        .build()
        .flatten()
        .any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x == "kt" || x == "kts")
                && e.file_name() != "build.gradle.kts"
                && e.file_name() != "settings.gradle.kts"
        })
}

/// Accepts Location, Location[], LocationLink[] or null.
pub fn parse_locations(value: &Value, encoding: PositionEncoding, scope: &str) -> Vec<NavTarget> {
    let items: Vec<Value> = match value {
        Value::Null => Vec::new(),
        Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    };
    let mut out = Vec::new();
    for item in items {
        let (uri, range) = if let Some(target) = item.get("targetUri") {
            let range = item
                .get("targetSelectionRange")
                .or_else(|| item.get("targetRange"));
            (target.clone(), range.cloned())
        } else {
            (
                item.get("uri").cloned().unwrap_or(Value::Null),
                item.get("range").cloned(),
            )
        };
        let (Some(uri), Some(range)) = (
            uri.as_str().and_then(|s| s.parse::<lsp_types::Uri>().ok()),
            range.and_then(|r| serde_json::from_value::<lsp_types::Range>(r).ok()),
        ) else {
            continue;
        };
        out.push(NavTarget {
            uri: DocUri::from_lsp(&uri),
            range,
            encoding,
            snippet: None,
            scope: Some(scope.to_string()),
        });
    }
    out.sort_by(|a, b| {
        a.uri
            .cmp(&b.uri)
            .then(a.range.start.line.cmp(&b.range.start.line))
            .then(a.range.start.character.cmp(&b.range.start.character))
    });
    out.dedup_by(|a, b| a.uri == b.uri && a.range == b.range);
    out
}

fn add_snippets(targets: &mut [NavTarget], open: &HashMap<PathBuf, Arc<str>>) {
    let mut cache: HashMap<PathBuf, Option<Arc<str>>> = HashMap::new();
    for t in targets.iter_mut() {
        let Some(path) = t.uri.path().map(Path::to_path_buf) else {
            continue;
        };
        let text = cache
            .entry(path.clone())
            .or_insert_with(|| {
                open.get(&path)
                    .cloned()
                    .or_else(|| std::fs::read_to_string(&path).ok().map(Arc::from))
            })
            .clone();
        if let Some(text) = text {
            let index = LineIndex::new(&text);
            let line = t.range.start.line as usize;
            if line < index.line_count() {
                let r = index.line_range(&text, line);
                t.snippet = Some(text[r].chars().take(200).collect());
            }
        }
    }
}

/// Whether a server for `build_root` serves documents of the project at `project_root`.
/// Other projects in the same Git worktree keep their servers.
fn serves_project(build_root: &Path, project_root: &Path) -> bool {
    build_root.starts_with(project_root) || project_root.starts_with(build_root)
}

/// A server stays while its build root is inside, or holds, an open project's root, or is inside
/// the Git worktree of an open project.
fn server_in_use(build_root: &Path, roots: &[PathBuf], worktrees: &[PathBuf]) -> bool {
    roots
        .iter()
        .any(|r| build_root.starts_with(r) || r.starts_with(build_root))
        || worktrees.iter().any(|w| build_root.starts_with(w))
}

/// `workspace/didChangeWatchedFiles` events for the files in `change` that a server watches.
fn watched_file_events(change: &FsChange) -> Vec<(&Path, Value)> {
    let created: HashSet<&Path> = change.created.iter().map(PathBuf::as_path).collect();
    change
        .paths
        .iter()
        .filter(|p| Backend::ALL.iter().any(|b| b.watches(p)))
        .filter_map(|p| {
            let uri = file_uri(p)?;
            // 1 = Created, 2 = Changed, 3 = Deleted.
            let kind = if !p.exists() {
                3
            } else if created.contains(p.as_path()) {
                1
            } else {
                2
            };
            Some((p.as_path(), json!({"uri": uri.as_str(), "type": kind})))
        })
        .collect()
}

/// Servers whose backend runs with a different command under `new`.
/// Remembers the server of `key` as the owner of the targets that stay with it, while it runs: a
/// reply that comes after the server stopped must not start it again.
fn remember_owners(
    owners: &mut HashMap<DocUri, ServerKey>,
    servers: &HashMap<ServerKey, Server>,
    key: &ServerKey,
    targets: &[NavTarget],
) {
    if !servers.contains_key(key) {
        return;
    }
    for t in targets {
        if stays_with_server(&t.uri, &key.build.root) {
            owners.insert(t.uri.clone(), key.clone());
        }
    }
}

/// The servers to stop when the build root or the switch of `project` changes: those inside or
/// around its folder, except the ones another open project uses, because the build root is in
/// that project's folder or a file of that project uses the server.
fn servers_to_stop<'a>(
    project: &Project,
    store: &ProjectStore,
    keys: impl IntoIterator<Item = &'a ServerKey>,
    docs: &HashMap<DocUri, DocInfo>,
) -> Vec<ServerKey> {
    let other = |path: &Path| {
        store
            .serving_project(None, path)
            .is_some_and(|p| p.id != project.id)
    };
    let used_elsewhere = |k: &ServerKey| {
        other(&k.build.root)
            || docs
                .iter()
                .any(|(uri, d)| d.key.as_ref() == Some(k) && uri.path().is_some_and(other))
    };
    keys.into_iter()
        .filter(|k| serves_project(&k.build.root, &project.root) && !used_elsewhere(k))
        .cloned()
        .collect()
}

fn servers_to_restart<'a>(
    old: &LanguageSettings,
    new: &LanguageSettings,
    keys: impl IntoIterator<Item = &'a ServerKey>,
) -> Vec<ServerKey> {
    keys.into_iter()
        .filter(|k| launch::command_for(old, k.backend) != launch::command_for(new, k.backend))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` also exports a `test` macro; use the standard one.
    use core::prelude::v1::test;

    /// What the servers see after a window shows `text`: the revision RAD gives it.
    fn shown(docs: &mut HashMap<DocUri, DocInfo>, next: &mut u64, uri: &DocUri, text: &str) -> u64 {
        let revision = sync_revision(docs, next, uri, text);
        docs.insert(
            uri.clone(),
            DocInfo {
                text: Arc::from(text),
                revision,
                key: None,
                off: false,
            },
        );
        revision
    }

    #[test]
    fn the_servers_see_a_new_revision_whenever_the_text_changes() {
        // Two windows count their own revisions, so RAD gives the servers its own: a window's
        // number cannot match an older one for different text.
        let uri = DocUri::File(PathBuf::from("/p/X.java"));
        let (mut docs, mut next) = (HashMap::new(), 0);
        let first = shown(&mut docs, &mut next, &uri, "a");
        assert_eq!(shown(&mut docs, &mut next, &uri, "a"), first, "same text");
        let second = shown(&mut docs, &mut next, &uri, "b");
        assert_ne!(second, first);
        let third = shown(&mut docs, &mut next, &uri, "a");
        assert!(
            third != first && third != second,
            "text that comes back is a change"
        );
    }

    #[test]
    fn a_document_two_windows_show_stays_open_until_both_let_go() {
        let uri = DocUri::File(PathBuf::from("/p/A.java"));
        let (one, two) = (EntityId::from(1u64), EntityId::from(2u64));
        let mut viewers = Viewers::default();
        viewers.show(&uri, one);
        viewers.show(&uri, two);
        assert!(!viewers.hide(&uri, one));
        assert!(!viewers.hide(&uri, one));
        assert!(viewers.hide(&uri, two));
        assert!(viewers.hide(&uri, two), "a document nobody shows closes");
    }

    #[test]
    fn a_server_stays_while_an_open_project_shares_its_worktree() {
        let roots = vec![PathBuf::from("/w/b")];
        let worktrees = vec![PathBuf::from("/w")];
        assert!(server_in_use(Path::new("/w/a"), &roots, &worktrees));
        assert!(!server_in_use(Path::new("/x/a"), &roots, &worktrees));
        assert!(server_in_use(Path::new("/w/b/sub"), &roots, &[]));
    }

    #[test]
    fn restart_reaches_only_the_projects_own_servers() {
        let java = Path::new("/r/fixtures/java-maven");
        // A server below the project, and one for a build root above it (Gradle settings root).
        assert!(serves_project(
            Path::new("/r/fixtures/java-maven/core"),
            java
        ));
        assert!(serves_project(Path::new("/r/fixtures"), java));
        // Another project in the same Git worktree (/r) keeps its server.
        assert!(!serves_project(
            Path::new("/r/fixtures/kotlin-gradle"),
            java
        ));
        assert!(!serves_project(Path::new("/r/fixtures/java-maven-2"), java));
    }

    #[test]
    fn progress_follows_begin_report_and_end() {
        let mut progress = HashMap::new();
        let text = |p: &HashMap<String, Progress>| p.values().next().map(Progress::text);
        let send = |p: &mut HashMap<String, Progress>, value: Value| {
            apply_progress(p, &json!({"token": 7, "value": value}))
        };
        send(
            &mut progress,
            json!({"kind": "begin", "title": "Importing", "percentage": 0}),
        );
        assert_eq!(text(&progress).as_deref(), Some("Importing 0%"));
        send(
            &mut progress,
            json!({"kind": "report", "message": "3/10", "percentage": 30}),
        );
        assert_eq!(text(&progress).as_deref(), Some("Importing — 3/10 30%"));
        send(&mut progress, json!({"kind": "report", "percentage": 60}));
        assert_eq!(text(&progress).as_deref(), Some("Importing — 3/10 60%"));
        send(&mut progress, json!({"kind": "end"}));
        assert!(progress.is_empty());
    }

    #[test]
    fn server_status_shows_failed_imports_and_unready_jdt() {
        let mut kotlin = Server::new(key(Backend::Kotlin));
        assert!(matches!(kotlin.status(), LanguageStatus::Starting(_)));
        kotlin.status = ServerStatus::Running;
        assert!(matches!(kotlin.status(), LanguageStatus::Ready(_)));
        kotlin.import_phase = Some("FAILED".into());
        assert!(matches!(kotlin.status(), LanguageStatus::Failed(_)));
        let mut java = Server::new(key(Backend::Java));
        java.status = ServerStatus::Running;
        assert!(matches!(java.status(), LanguageStatus::Starting(_)));
        java.service_ready = true;
        assert!(matches!(java.status(), LanguageStatus::Ready(_)));
        // JDT LS says it is ready after a failed Gradle import too.
        java.import_errors.insert(
            "file:///p".into(),
            "Gradle properties 'x' are not set.".into(),
        );
        assert_eq!(
            java.status(),
            LanguageStatus::Failed(
                "Project import failed:\nGradle properties 'x' are not set.".into()
            )
        );
        java.import_errors.clear();
        assert!(matches!(java.status(), LanguageStatus::Ready(_)));
    }

    #[test]
    fn import_errors_come_from_errors_on_a_project_folder_or_build_file() {
        let diagnostics = |uri: &str, items: Value| json!({"uri": uri, "diagnostics": items});
        let error = |message: &str| json!({"severity": 1, "message": message});
        // JDT LS on a Gradle build that throws: the whole chain, which ends with the cause.
        let chain = "The supplied phased action failed with an exception.\nA problem occurred evaluating root project 'p'.\nGradle properties 'x' & 'y' are not set.\n";
        assert_eq!(
            import_error(
                Backend::Java,
                &diagnostics("file:///w/p", json!([error(chain)]))
            ),
            Some(("file:///w/p".to_string(), Some(chain.trim().to_string())))
        );
        assert_eq!(
            import_error(
                Backend::Java,
                &diagnostics(
                    "file:///w/p/pom.xml",
                    json!([error("Missing artifact a:b:1")])
                )
            ),
            Some((
                "file:///w/p/pom.xml".to_string(),
                Some("Missing artifact a:b:1".to_string())
            ))
        );
        // No error now, or only a warning: the import error is gone.
        assert_eq!(
            import_error(Backend::Java, &diagnostics("file:///w/p", json!([]))),
            Some(("file:///w/p".to_string(), None))
        );
        assert_eq!(
            import_error(
                Backend::Java,
                &diagnostics("file:///w/p", json!([{"severity": 2, "message": "w"}]))
            ),
            Some(("file:///w/p".to_string(), None))
        );
        // Errors in sources are not about the import.
        for source in ["file:///w/p/A.java", "file:///w/p/B.kt"] {
            assert_eq!(
                import_error(Backend::Java, &diagnostics(source, json!([error("x")]))),
                None
            );
        }
    }

    fn key(backend: Backend) -> ServerKey {
        ServerKey {
            backend,
            build: BuildRoot {
                root: PathBuf::from("/p"),
                kind: build_root::BuildKind::Gradle,
            },
        }
    }

    fn cargo_key(root: &str) -> ServerKey {
        ServerKey {
            backend: Backend::Rust,
            build: BuildRoot {
                root: PathBuf::from(root),
                kind: build_root::BuildKind::Cargo,
            },
        }
    }

    #[test]
    fn a_reply_that_comes_after_its_server_stopped_remembers_no_owner() {
        let key = cargo_key("/p");
        let target = NavTarget {
            uri: DocUri::file("/rust/alloc/src/string.rs"),
            range: Default::default(),
            encoding: PositionEncoding::Utf16,
            snippet: None,
            scope: None,
        };
        let targets = std::slice::from_ref(&target);
        let mut owners = HashMap::new();
        remember_owners(&mut owners, &HashMap::new(), &key, targets);
        assert!(owners.is_empty(), "{owners:?}");
        let servers = HashMap::from([(key.clone(), Server::new(key.clone()))]);
        remember_owners(&mut owners, &servers, &key, targets);
        assert_eq!(owners.get(&target.uri), Some(&key));
    }

    #[test]
    fn a_project_change_stops_only_the_servers_no_other_open_project_uses() {
        use crate::projects::model::WindowState;
        let mut s = ProjectStore {
            windows: vec![WindowState::default()],
            ..ProjectStore::default()
        };
        let ids = ["/w", "/w/gart", "/x/a", "/x/b"].map(|r| s.add_project(r.into(), None));
        for id in ids {
            s.open_project(0, id);
        }
        let [outer, inner, a, b] = ids;
        let (w, gart, x) = (cargo_key("/w"), cargo_key("/w/gart"), cargo_key("/x"));
        let keys = [w.clone(), gart.clone(), x.clone()];
        let mut docs = HashMap::new();
        docs.insert(
            DocUri::file("/x/b/src/main.rs"),
            DocInfo {
                text: "".into(),
                revision: 1,
                key: Some(x.clone()),
                off: false,
            },
        );
        let stop = |id| servers_to_stop(s.project(id).unwrap(), &s, &keys, &docs);
        assert_eq!(stop(outer), vec![w], "the inner project's server stays");
        assert_eq!(stop(inner), vec![gart], "the outer project's server stays");
        assert!(stop(a).is_empty(), "a file of b uses the shared build root");
        assert_eq!(stop(b), vec![x], "no file of another project uses it");
    }

    #[test]
    fn a_settings_change_restarts_only_the_servers_of_that_backend() {
        let keys = [key(Backend::Java), key(Backend::Kotlin)];
        let old = LanguageSettings::default();
        let mut new = old.clone();
        new.kotlin.java_home = Some(PathBuf::from("/jdk"));
        assert_eq!(
            servers_to_restart(&old, &new, &keys),
            vec![key(Backend::Kotlin)]
        );
        new.java.command = "/opt/jdtls".into();
        assert_eq!(servers_to_restart(&old, &new, &keys), keys);
        assert!(servers_to_restart(&old, &old, &keys).is_empty());
    }

    #[test]
    fn watched_file_events_follow_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let created = dir.path().join("New.java");
        let changed = dir.path().join("Old.kt");
        let gone = dir.path().join("Gone.java");
        std::fs::write(&created, "").unwrap();
        std::fs::write(&changed, "").unwrap();
        let change = FsChange {
            paths: vec![
                created.clone(),
                changed.clone(),
                gone.clone(),
                dir.path().join("README.md"),
            ],
            // Created and deleted again within one batch: gone now.
            created: vec![created.clone(), gone.clone()],
            overflow: false,
        };
        let kinds: Vec<(&Path, i64)> = watched_file_events(&change)
            .iter()
            .map(|(p, e)| (*p, e["type"].as_i64().unwrap()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (created.as_path(), 1),
                (changed.as_path(), 2),
                (gone.as_path(), 3)
            ]
        );
    }

    fn file(name: &str) -> DocUri {
        DocUri::File(PathBuf::from(format!("/p/{name}")))
    }

    #[test]
    fn typescript_javascript_and_rust_files_have_a_server() {
        for name in ["a.ts", "a.tsx", "a.jsx", "a.mjs"] {
            assert_eq!(
                Backend::for_uri(&file(name)),
                Some(Backend::TypeScript),
                "{name}"
            );
        }
        assert_eq!(Backend::for_uri(&file("main.rs")), Some(Backend::Rust));
        assert_eq!(Backend::for_uri(&file("a.py")), None);
        assert_eq!(Backend::for_uri(&file("README.md")), None);
    }

    #[test]
    fn each_file_kind_opens_with_its_language_id() {
        for (name, id) in [
            ("A.java", "java"),
            ("a.kt", "kotlin"),
            ("a.ts", "typescript"),
            ("a.mts", "typescript"),
            ("a.tsx", "typescriptreact"),
            ("a.js", "javascript"),
            ("a.cjs", "javascript"),
            ("a.jsx", "javascriptreact"),
            ("main.rs", "rust"),
        ] {
            let uri = file(name);
            let backend = Backend::for_uri(&uri).unwrap();
            assert_eq!(language_id(backend, &uri), id, "{name}");
        }
    }

    #[test]
    fn a_class_from_the_kotlin_server_keeps_the_kotlin_language_id() {
        let class = DocUri::Virtual("kls://library/kotlin/collections/CollectionsKt.class".into());
        assert_eq!(language_id(Backend::Kotlin, &class), "kotlin");
        assert_eq!(language_id(Backend::Java, &class), "java");
    }

    #[test]
    fn errors_in_typescript_and_rust_files_are_not_import_errors() {
        let error = |uri: &str| json!({"uri": uri, "diagnostics": [{"severity": 1, "message": "Syntax Error: expected R_PAREN"}]});
        // rust-analyzer while the owner types `fn half( {`.
        assert_eq!(
            import_error(Backend::Rust, &error("file:///w/p/src/main.rs")),
            None
        );
        assert_eq!(
            import_error(Backend::Rust, &error("file:///w/p/Cargo.toml")),
            None
        );
        assert_eq!(
            import_error(Backend::TypeScript, &error("file:///w/p/a.ts")),
            None
        );
    }

    #[test]
    fn library_files_stay_with_the_server_that_found_them() {
        let root = Path::new("/w/p");
        let class = DocUri::Virtual("jdt://contents/rt.jar/java.lang/String.class".into());
        assert!(stays_with_server(&class, root));
        // Definition on `Vec::new`: the standard library of the Rust toolchain.
        let std =
            "/Users/me/.rustup/toolchains/stable/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs";
        assert!(stays_with_server(&DocUri::File(PathBuf::from(std)), root));
        assert!(!stays_with_server(
            &DocUri::File(PathBuf::from("/w/p/src/main.rs")),
            root
        ));
    }

    #[test]
    fn each_server_hears_about_its_own_files() {
        let watches = |backend: Backend, path: &str| backend.watches(Path::new(path));
        assert!(watches(Backend::Java, "/p/A.java") && watches(Backend::Java, "/p/pom.xml"));
        for path in [
            "/p/a.tsx",
            "/p/package.json",
            "/p/tsconfig.json",
            "/p/jsconfig.json",
        ] {
            assert!(watches(Backend::TypeScript, path), "{path}");
        }
        for path in ["/p/src/main.rs", "/p/Cargo.toml", "/p/Cargo.lock"] {
            assert!(watches(Backend::Rust, path), "{path}");
        }
        assert!(!watches(Backend::TypeScript, "/p/A.java"));
        assert!(!watches(Backend::Rust, "/p/a.ts"));
        assert!(!watches(Backend::Java, "/p/main.rs"));
    }

    #[test]
    fn a_changed_typescript_or_rust_command_restarts_only_that_server() {
        let keys = [
            key(Backend::Java),
            key(Backend::TypeScript),
            key(Backend::Rust),
        ];
        let old = LanguageSettings::default();
        let mut new = old.clone();
        new.rust.command = "/opt/rust-analyzer".into();
        assert_eq!(
            servers_to_restart(&old, &new, &keys),
            vec![key(Backend::Rust)]
        );
        let mut new = old.clone();
        new.typescript.command = "/opt/tsc".into();
        assert_eq!(
            servers_to_restart(&old, &new, &keys),
            vec![key(Backend::TypeScript)]
        );
    }

    #[test]
    fn parses_every_definition_result_shape() {
        let loc = json!({"uri": "file:///p/A.java", "range": {"start": {"line": 3, "character": 4}, "end": {"line": 3, "character": 9}}});
        let link = json!({
            "targetUri": "jdt://contents/x.jar/p/B.class?=a",
            "targetRange": {"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 1}},
            "targetSelectionRange": {"start": {"line": 2, "character": 13}, "end": {"line": 2, "character": 14}}
        });
        let single = parse_locations(&loc, PositionEncoding::Utf16, "s");
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].uri, DocUri::file("/p/A.java"));
        assert_eq!(single[0].range.start.line, 3);
        let many = parse_locations(&json!([loc.clone(), loc]), PositionEncoding::Utf16, "s");
        assert_eq!(many.len(), 1, "duplicates removed");
        let links = parse_locations(&json!([link]), PositionEncoding::Utf16, "s");
        assert_eq!(links[0].range.start.character, 13);
        assert!(matches!(links[0].uri, DocUri::Virtual(_)));
        assert!(parse_locations(&Value::Null, PositionEncoding::Utf16, "s").is_empty());
        assert!(parse_locations(&json!([{"bogus": 1}]), PositionEncoding::Utf16, "s").is_empty());
    }

    #[test]
    fn snippets_come_from_open_text_before_disk() {
        let mut targets = parse_locations(
            &json!({"uri": "file:///nonexistent/A.java", "range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 1}}}),
            PositionEncoding::Utf16,
            "s",
        );
        let mut open = HashMap::new();
        open.insert(
            PathBuf::from("/nonexistent/A.java"),
            Arc::from("first\r\n  second line\r\n"),
        );
        add_snippets(&mut targets, &open);
        assert_eq!(targets[0].snippet.as_deref(), Some("  second line"));
    }
}
