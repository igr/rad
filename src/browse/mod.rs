pub mod document;
mod file_icons;
pub mod justfile;
pub mod outline;
pub mod quick_open;
pub mod search;
pub mod tree;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    clipboard::Clipboard,
    h_flex,
    input::{Editor, EditorState, Input, InputEvent, InputState},
    label::Label,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    notification::Notification,
    resizable::{h_resizable, resizable_panel},
    text::TextView,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::hex_colors::EditorColors;
use crate::app::layout::{FittedLayout, fit_sides, view_width};
use crate::app::picture::{
    PictureSource, Zoom, fit_scale, free_picture, picture_element, picture_size, zoom_buttons,
};
use crate::app::ui::{self, scroll_to_shown};
use crate::app::{
    BROWSE_CONTEXT, CloseFindInProject, CopyGitHubLink, CopyReference, FIND_IN_PROJECT_CONTEXT,
    FindInFile, FindNext, FindPrevious, FindReferences, FitPicture, GoToDefinition, GoToLine,
    LocateInTree, MoveTabLeft, MoveTabRight, MoveToTrash, NewFile, NewFolder, NextFile, NextTab,
    OpenInTerminal, OpenWithDefaultApp, PICTURE_CONTEXT, PreviousFile, PreviousTab,
    ReimportProject, ReplaceInFile, RestartLanguageServer, RunInTerminal, SaveFile,
    ShowLanguageLog, ToggleEditMode, ToggleOnlyChangedFiles, ToggleOutline, TogglePreview,
    ZoomInPicture, ZoomOutPicture, step_index,
};
use crate::config::TreeOptions;
use crate::language::position::{LineIndex, PositionEncoding};
use crate::language::{Backend, LanguageManager, LanguageStatus, NavResult, NavTarget};
use crate::platform::tilde;
use crate::projects::model::{ProjectId, ProjectUi, SavedDocument, ViewKind};
use crate::projects::session::{Discovery, Session, SessionEvent};
use crate::review::push::github_link;
use document::{Content, DocUri};
use outline::{OutlineItem, OutlineRow};
use quick_open::{LinePicker, QuickOpen};
use search::TextMatch;
use tree::FileTree;

/// Where to put the selection after a document opens.
#[derive(Clone, Debug)]
pub enum Reveal {
    Bytes(Range<usize>),
    /// Zero-based line.
    Line(usize),
    Lsp(lsp_types::Range, PositionEncoding),
}

pub struct DocEntry {
    pub content: Content,
    pub revision: u64,
    pub outline: Option<Arc<Vec<OutlineRow>>>,
}

struct Tab {
    uri: DocUri,
    editor: Entity<EditorState>,
    hex_colors: EditorColors,
    shown_revision: u64,
    pending: Option<Reveal>,
    /// A saved scroll position, set after `pending` once the text is shown.
    pending_scroll: Option<f64>,
    /// The tab shows the text. When off, an SVG shows its picture and a Markdown file its
    /// preview. A tab starts with the text, but an SVG file starts with its picture.
    source: bool,
    /// Edit mode (⌘E): the user can change the text. It is saved (⌘S, or when the editor loses
    /// focus).
    editing: bool,
    /// The text is not the file's text: it has unsaved changes. Only in edit mode.
    dirty: bool,
    /// The text the tab last took from its file: when it showed the file first, or again after a
    /// change on disk. Its own saves keep it. The lines that differ from it are the edited lines.
    loaded: Option<Arc<str>>,
    /// The preview tab (its name in italic): a single click in the tree shows its file here, and
    /// the next one replaces it. At most one per project.
    preview: bool,
    /// The zoom of a picture. A new tab starts at Fit; `projects.json` does not save it.
    zoom: Zoom,
    /// The recipes of a justfile, for its ▶ strip; empty for other files.
    recipes: Vec<justfile::Recipe>,
    run_marks: RunMarks,
    _sub: Subscription,
    /// For a justfile: draws Browse again when the editor scrolls, so the ▶ follow their lines.
    _observe: Option<Subscription>,
}

/// Where each recipe's line is in the ▶ strip (top and height) in the last frame; `None` while
/// the line is not laid out.
type RunMarks = Rc<RefCell<Vec<Option<(Pixels, Pixels)>>>>;

/// The width of a justfile's ▶ strip.
const RUN_STRIP: Pixels = px(14.);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeftMode {
    Files,
    Search,
}

struct SearchPanel {
    input: Entity<InputState>,
    case_sensitive: bool,
    regex: bool,
    results: Arc<Vec<TextMatch>>,
    status: String,
    cancel: Arc<AtomicBool>,
    _task: Option<Task<()>>,
    _sub: Subscription,
}

/// Results shown in the bottom panel: references or several definition targets.
pub struct ResultsPanel {
    kind: NavKind,
    pub title: String,
    pub groups: Vec<(DocUri, Vec<NavTarget>)>,
    pub note: Option<String>,
    /// The generation of the request still being worked on.
    pub pending: Option<u64>,
}

struct ProjectBrowse {
    tree: FileTree,
    tree_scroll: UniformListScrollHandle,
    /// The changed files and their folders: they show in place of `tree` while `only_changed` is on.
    changed: FileTree,
    changed_scroll: UniformListScrollHandle,
    only_changed: bool,
    tabs: Vec<Tab>,
    active: Option<usize>,
    /// Files shown in a tab, newest first, as paths from the project folder (for Go to File).
    recent: Vec<PathBuf>,
    left: LeftMode,
    search: Option<SearchPanel>,
    results: Option<ResultsPanel>,
    /// Increments on every navigation; late definition/reference replies for older values are dropped.
    nav_generation: u64,
    show_outline: bool,
    /// Git state of changed files, for their color in the tree.
    git: HashMap<PathBuf, tree::GitState>,
    /// A `git status` run is in flight; `git_pending` asks for one more after it.
    git_refreshing: bool,
    git_pending: bool,
    _git_task: Option<Task<()>>,
}

/// The options of the tree of changed files. A change in a hidden folder must not go unseen.
fn changed_options(options: TreeOptions) -> TreeOptions {
    TreeOptions {
        show_build_folders: true,
        show_hidden_files: true,
        ..options
    }
}

impl ProjectBrowse {
    fn new(tree: FileTree) -> Self {
        Self {
            changed: FileTree::new(tree.root.clone(), [], changed_options(tree.options)),
            changed_scroll: UniformListScrollHandle::new(),
            only_changed: false,
            tree,
            tree_scroll: UniformListScrollHandle::new(),
            tabs: Vec::new(),
            active: None,
            recent: Vec::new(),
            left: LeftMode::Files,
            search: None,
            results: None,
            nav_generation: 0,
            show_outline: true,
            git: HashMap::new(),
            git_refreshing: false,
            git_pending: false,
            _git_task: None,
        }
    }

    /// A click on the Definition or References button. On the button of the open panel it
    /// closes the panel and returns true; otherwise the click asks the language server.
    fn close_results_of(&mut self, kind: NavKind) -> bool {
        let open = self.results.as_ref().is_some_and(|r| r.kind == kind);
        if open {
            self.close_results();
        }
        open
    }

    /// Closes the results panel. A reply still on its way does not open it again.
    fn close_results(&mut self) {
        self.results = None;
        self.nav_generation += 1;
    }

    /// The tree whose rows show: all files, or only the changed ones.
    fn shown_tree(&self) -> &FileTree {
        if self.only_changed {
            &self.changed
        } else {
            &self.tree
        }
    }

    fn shown_tree_mut(&mut self) -> &mut FileTree {
        if self.only_changed {
            &mut self.changed
        } else {
            &mut self.tree
        }
    }

    fn shown_scroll(&self) -> &UniformListScrollHandle {
        if self.only_changed {
            &self.changed_scroll
        } else {
            &self.tree_scroll
        }
    }

    /// Whether the left side shows only the changed files. Find in Project covers them.
    fn shows_only_changed(&self) -> bool {
        self.only_changed && self.left == LeftMode::Files
    }

    /// Shows only the changed files, with all folders open, or all files again. Find in Project
    /// gives way to the tree.
    fn toggle_only_changed(&mut self) {
        self.only_changed = !self.shows_only_changed();
        self.left = LeftMode::Files;
        if self.only_changed {
            self.changed.open_all();
        }
    }

    /// The file of `uri` when the file tree can show it: only such a file can be located.
    fn tree_file<'a>(&self, uri: &'a DocUri) -> Option<&'a Path> {
        let DocUri::File(path) = uri else { return None };
        let shows = self.tree.shows_file(path) || (self.only_changed && self.changed.lists(path));
        shows.then_some(path)
    }

    /// Shows all files again when `path` is not a changed file, so that it has a row.
    fn show_all_for(&mut self, path: &Path) {
        self.only_changed &= self.changed.lists(path);
    }

    /// Shows `path` in the file tree. Find in Project gives way to the tree. The changed files do
    /// not wait for a file that is not one of them.
    fn locate(&mut self, path: &Path) {
        self.left = LeftMode::Files;
        if !self.only_changed || self.changed.lists(path) {
            self.shown_tree_mut().locate(path);
        }
    }

    /// Scrolls the file tree to the file being located, once its row shows.
    fn scroll_to_located(&mut self) {
        if let Some(ix) = self.shown_tree_mut().located_row() {
            self.shown_scroll()
                .scroll_to_item(ix, ScrollStrategy::Center);
        }
    }
}

/// The OK of a dialog whose field opens what Enter picks and closes the dialog itself. The field
/// lets Enter go on to the dialog, whose own OK would close it once more, later, and give the focus
/// back to what had it before the dialog, away from the file just opened.
fn field_takes_enter(_: &ClickEvent, _: &mut Window, _: &mut App) -> bool {
    false
}

pub struct BrowseView {
    session: Entity<Session>,
    pub language: Entity<LanguageManager>,
    docs: HashMap<DocUri, DocEntry>,
    projects: HashMap<ProjectId, ProjectBrowse>,
    loading: HashMap<DocUri, Task<()>>,
    /// The file that opens in edit mode (⌘E in Review), until it is loaded.
    edit_when_loaded: Option<DocUri>,
    focus: FocusHandle,
    /// The file tree, and the rest of the view.
    panels: FittedLayout,
    /// The editor and the outline, above the bottom bar.
    outline_panels: FittedLayout,
    /// The size of the active tab's picture area at the last paint, for the scale of Fit.
    picture_area: Rc<Cell<Size<Pixels>>>,
    /// The pictures drawn while their tab is open, to free once the tab closes or the file changes.
    drawn_pictures: Vec<PathBuf>,
    tab_scroll: ScrollHandle,
    /// A tab's right-click menu is open. The tabs have no tooltip meanwhile: GPUI would draw it
    /// over the menu.
    tab_menu_open: bool,
    /// The active tab that the row scrolled to last.
    scrolled_to: Option<((ProjectId, DocUri), Pixels)>,
    definition: DefinitionProbe,
    /// The Show popup's boxes while it is open; `None` while it is closed.
    show_draft: Option<TreeOptions>,
    _subscriptions: Vec<Subscription>,
}

/// Go to Definition asked ahead at the caret of the open file, so the Definition button shows
/// only where it leads to a definition.
#[derive(Default)]
struct DefinitionProbe {
    /// The file, the caret and the text of the last question.
    asked: Option<(DocUri, usize, Arc<str>)>,
    /// The answer to it: a definition that is not the declaration under the caret.
    leads: bool,
    _task: Option<Task<()>>,
}

/// The probe asks once the caret rests this long.
const DEFINITION_PROBE_DELAY: std::time::Duration = std::time::Duration::from_millis(300);

impl BrowseView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = cx.global::<crate::language::AppLanguage>().0.clone();
        let subs = vec![
            cx.subscribe_in(
                &session,
                window,
                |this, _, ev: &SessionEvent, window, cx| this.on_session_event(ev, window, cx),
            ),
            cx.observe(&language, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &language,
                window,
                |this, _, ev: &crate::language::LanguageEvent, window, cx| {
                    this.on_language_event(ev, window, cx)
                },
            ),
        ];
        Self {
            session,
            language,
            docs: HashMap::new(),
            projects: HashMap::new(),
            loading: HashMap::new(),
            edit_when_loaded: None,
            focus: cx.focus_handle(),
            panels: FittedLayout::default(),
            outline_panels: FittedLayout::default(),
            picture_area: Rc::default(),
            drawn_pictures: Vec::new(),
            tab_scroll: ScrollHandle::new(),
            tab_menu_open: false,
            scrolled_to: None,
            definition: DefinitionProbe::default(),
            show_draft: None,
            _subscriptions: subs,
        }
    }

    /// The window closes: its documents no longer keep their language servers busy.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        let viewer = cx.entity_id();
        for uri in self.docs.keys() {
            self.language
                .update(cx, |l, cx| l.document_closed(uri, viewer, cx));
        }
        self.projects.clear();
        self.docs.clear();
        self.loading.clear();
    }

    /// Gives the file tree options to every project's file tree, which reads its open folders
    /// again.
    pub fn set_tree_options(&mut self, options: TreeOptions, cx: &mut Context<Self>) {
        for p in self.projects.values_mut() {
            p.tree.set_options(options);
            p.tree.invalidate(&[], true);
            p.changed.set_options(changed_options(options));
        }
        self.load_tree_dirs(cx);
        cx.notify();
    }

    /// The Show button at the left end of the top row, and its popup: what the file tree shows.
    /// The boxes change a draft; Apply saves it, and a click outside drops it.
    fn render_show(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let on_open = view.clone();
        gpui_kit::component::popover::Popover::new("browse-show")
            .trigger(
                ui::line_button("browse-show-button")
                    .icon(Icon::new(gpui_kit::assets::IconName::Funnel))
                    .tooltip("Show in the file tree"),
            )
            .open(self.show_draft.is_some())
            .on_open_change(move |open, _, cx| {
                let _ = on_open.update(cx, |this, cx| {
                    this.show_draft = open.then(|| crate::config::tree_options(cx));
                    cx.notify();
                });
            })
            .content(move |_, _, cx| {
                let draft = view
                    .upgrade()
                    .and_then(|v| v.read(cx).show_draft)
                    .unwrap_or_default();
                let check = |id: &'static str,
                             label: &'static str,
                             on: bool,
                             set: fn(&mut TreeOptions, bool)| {
                    let view = view.clone();
                    Checkbox::new(id)
                        .label(label)
                        .checked(on)
                        .on_click(move |on, _, cx| {
                            let on = *on;
                            let _ = view.update(cx, |this, cx| {
                                if let Some(draft) = this.show_draft.as_mut() {
                                    set(draft, on);
                                }
                                cx.notify();
                            });
                        })
                };
                let apply = view.clone();
                v_flex()
                    .gap_2()
                    .child(check(
                        "show-build-folders",
                        "Build folders",
                        draft.show_build_folders,
                        |d, on| d.show_build_folders = on,
                    ))
                    .child(check(
                        "show-hidden-files",
                        "Hidden files",
                        draft.show_hidden_files,
                        |d, on| d.show_hidden_files = on,
                    ))
                    .child(check(
                        "show-compact-folders",
                        "Compact folders",
                        draft.compact_folders,
                        |d, on| d.compact_folders = on,
                    ))
                    .child(
                        h_flex().justify_end().child(
                            Button::new("show-apply")
                                .small()
                                .ghost()
                                .icon(IconName::Check)
                                .label("Apply")
                                .on_click(move |_, window, cx| {
                                    let _ =
                                        apply.update(cx, |this, cx| this.apply_show(window, cx));
                                }),
                        ),
                    )
            })
    }

    /// Apply in the Show popup: saves the boxes in `config.json`, every window's file tree
    /// follows, and the popup closes.
    fn apply_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.show_draft.take() else {
            return;
        };
        let dir = self.session.read(cx).config_dir.clone();
        crate::app::save_tree_options(&dir, options, window, cx);
        cx.notify();
    }

    fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if let Some(p) = self.projects.get_mut(&id) {
            p.show_outline = !p.show_outline;
        }
        cx.notify();
    }

    /// The button next to Show, and View → Toggle Only Changed Files.
    fn toggle_only_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        let Some(p) = self.projects.get_mut(&id) else {
            return;
        };
        let searching = p.left == LeftMode::Search;
        p.toggle_only_changed();
        if searching {
            self.focus_main(window, cx);
        }
        cx.notify();
    }

    fn selected(&self, cx: &App) -> Option<ProjectId> {
        self.session.read(cx).selected_project(cx)
    }

    fn on_session_event(&mut self, ev: &SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            SessionEvent::ProjectClosed(id) => {
                self.save_all(Some(&[*id]), window, cx);
                // Release the project's documents, so a reopen reads them from disk again.
                if let Some(closed) = self.projects.remove(id) {
                    let closed: Vec<DocUri> = closed.tabs.iter().map(|t| t.uri.clone()).collect();
                    let shown: Vec<DocUri> = self
                        .projects
                        .values()
                        .flat_map(|p| p.tabs.iter().map(|t| t.uri.clone()))
                        .collect();
                    let viewer = cx.entity_id();
                    for uri in released_uris(&closed, &shown) {
                        self.docs.remove(&uri);
                        self.loading.remove(&uri);
                        self.language
                            .update(cx, |l, cx| l.document_closed(&uri, viewer, cx));
                    }
                }
            }
            SessionEvent::FsChanged(change) => {
                let change = change.clone();
                for p in self.projects.values_mut() {
                    let all = change.overflow;
                    if p.tree.invalidate(&change.paths, all) {
                        cx.notify();
                    }
                }
                let affected: Vec<DocUri> = self
                    .docs
                    .keys()
                    .filter(|u| match u {
                        DocUri::File(p) => change.overflow || change.paths.iter().any(|c| c == p),
                        _ => false,
                    })
                    .cloned()
                    .collect();
                for uri in affected {
                    self.load_doc(uri, window, cx);
                }
                self.load_tree_dirs(cx);
                let ws = self.session.read(cx);
                let touched: Vec<ProjectId> = self
                    .projects
                    .keys()
                    .copied()
                    .filter(|id| {
                        ws.worktree(*id, cx).is_some_and(|w| {
                            change.touches(&w.root)
                                || change.touches(&w.git_dir)
                                || change.touches(&w.common_dir)
                        })
                    })
                    .collect();
                for id in touched {
                    self.refresh_git(id, cx);
                }
            }
            SessionEvent::RefreshRequested { .. } => {
                for p in self.projects.values_mut() {
                    p.tree.invalidate(&[], true);
                }
                let uris: Vec<DocUri> = self
                    .docs
                    .keys()
                    .filter(|u| matches!(u, DocUri::File(_)))
                    .cloned()
                    .collect();
                for uri in uris {
                    self.load_doc(uri, window, cx);
                }
                self.load_tree_dirs(cx);
                let ids: Vec<ProjectId> = self.projects.keys().copied().collect();
                for id in ids {
                    self.refresh_git(id, cx);
                }
            }
            SessionEvent::SelectionChanged
            | SessionEvent::ProjectsChanged
            | SessionEvent::DiscoveryChanged => {
                self.ensure_project(window, cx);
                if let Some(id) = self.selected(cx) {
                    self.refresh_git(id, cx);
                }
            }
            SessionEvent::BaseChanged(_) => {}
        }
        cx.notify();
    }

    /// Reads `git status` of the project's worktree in the background, for the tree's colors and
    /// the tree of changed files.
    fn refresh_git(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let worktree = self
            .session
            .read(cx)
            .worktree(id, cx)
            .map(|w| w.root.clone());
        let Some(p) = self.projects.get_mut(&id) else {
            return;
        };
        let Some(worktree) = worktree else {
            if p.only_changed || !p.git.is_empty() {
                p.only_changed = false;
                p.git.clear();
                cx.notify();
            }
            return;
        };
        if p.git_refreshing {
            p.git_pending = true;
            return;
        }
        p.git_refreshing = true;
        let root = p.tree.root.clone();
        p._git_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let read = cx
                    .background_spawn(async move {
                        crate::review::git::status(&worktree).map(|s| {
                            let states = tree::git_states(&s, &worktree);
                            let changed = tree::changed_dirs(&root, &states);
                            (states, changed)
                        })
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let Some(p) = this.projects.get_mut(&id) else {
                        return;
                    };
                    p.git_refreshing = false;
                    let mut redraw = p.only_changed;
                    match read {
                        Ok((states, changed)) => {
                            p.changed.set_changed(changed);
                            redraw |= p.git != states;
                            p.git = states;
                        }
                        Err(e) => {
                            let root = p.tree.root.clone();
                            p.changed.finish_loading(root, Err(format!("{e:#}")));
                        }
                    }
                    if redraw {
                        cx.notify();
                    }
                    if std::mem::take(&mut p.git_pending) {
                        this.refresh_git(id, cx);
                    }
                });
            }),
        );
    }

    fn on_language_event(
        &mut self,
        ev: &crate::language::LanguageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            crate::language::LanguageEvent::VirtualDocument { uri, result } => {
                let content = match result {
                    Ok(text) => Content::Text(Arc::from(text.as_str())),
                    Err(e) => Content::Unsupported(e.clone()),
                };
                self.set_doc_content(uri.clone(), content, window, cx);
            }
        }
    }

    /// Creates per-project state for the selected project and restores its saved tabs.
    fn ensure_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if self.projects.contains_key(&id) {
            self.load_tree_dirs(cx);
            return;
        }
        let ws = self.session.read(cx);
        let Some(project) = ws.store(cx).project(id) else {
            return;
        };
        let saved = ws
            .store(cx)
            .project_ui
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let tree = FileTree::new(
            project.root.clone(),
            saved.expanded_dirs.clone(),
            crate::config::tree_options(cx),
        );
        self.projects.insert(id, ProjectBrowse::new(tree));
        for doc in &saved.open_documents {
            if let Some(uri) = DocUri::from_persisted(&doc.uri) {
                self.open_tab(
                    id,
                    uri,
                    Some(Reveal::Bytes(doc.cursor_offset..doc.cursor_offset)),
                    false,
                    window,
                    cx,
                );
                let Some(p) = self.projects.get_mut(&id) else {
                    continue;
                };
                // At most one preview tab, also when projects.json has more.
                let preview = doc.preview && !p.tabs.iter().any(|t| t.preview);
                if let Some(tab) = p.active.and_then(|ix| p.tabs.get_mut(ix)) {
                    tab.preview |= preview;
                    // A document another tab already loaded shows at once.
                    if tab.pending.is_none() {
                        let y = doc.scroll_y;
                        tab.editor.update(cx, |e, cx| e.set_scroll_y_f64(y, cx));
                    } else {
                        tab.pending_scroll = Some(doc.scroll_y);
                    }
                }
            }
        }
        if let Some(active) = saved.active_document
            && let Some(p) = self.projects.get_mut(&id)
            && active < p.tabs.len()
        {
            p.active = Some(active);
        }
        self.load_tree_dirs(cx);
    }

    fn load_tree_dirs(&mut self, cx: &mut Context<Self>) {
        for (id, p) in self.projects.iter_mut() {
            for dir in p.tree.dirs_to_load() {
                p.tree.start_loading(&dir);
                let id = *id;
                cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    let d = dir.clone();
                    let result = cx.background_spawn(async move { tree::list_dir(&d) }).await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(p) = this.projects.get_mut(&id) {
                            p.tree.finish_loading(dir, result);
                            this.load_tree_dirs(cx);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
    }

    pub fn save_ui(&mut self, cx: &mut Context<Self>) {
        let mut states = Vec::new();
        for (id, p) in &self.projects {
            let saved: Vec<Option<SavedDocument>> = p
                .tabs
                .iter()
                .map(|t| {
                    let uri = t.uri.to_persisted()?;
                    // A tab whose text is not loaded yet keeps the position it is waiting to reveal.
                    if t.shown_revision == 0 {
                        let cursor_offset = match &t.pending {
                            Some(Reveal::Bytes(r)) => r.start,
                            _ => 0,
                        };
                        return Some(SavedDocument {
                            uri,
                            cursor_offset,
                            scroll_y: t.pending_scroll.unwrap_or(0.0),
                            preview: t.preview,
                        });
                    }
                    let editor = t.editor.read(cx);
                    Some(SavedDocument {
                        uri,
                        cursor_offset: editor.cursor(),
                        scroll_y: editor.scroll_y_f64(),
                        preview: t.preview,
                    })
                })
                .collect();
            let active_document = saved_active(&saved, p.active);
            states.push((
                *id,
                ProjectUi {
                    open_documents: saved.into_iter().flatten().collect(),
                    active_document,
                    expanded_dirs: p.tree.expanded_relative(),
                },
            ));
        }
        self.session.update(cx, |s, cx| {
            s.update_store(cx, |store| {
                for (id, ui) in states {
                    if store.project(id).is_some() {
                        store.project_ui.insert(id, ui);
                    }
                }
            })
        });
    }

    pub fn focus_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_project(window, cx);
        if let Some(tab) = self.active_tab(cx) {
            tab.editor.update(cx, |e, cx| e.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    /// Whether `uri` is a file outside the folder and Git checkout of the project `id`, such as a
    /// crate's source that Go to Definition opened.
    fn outside_project(&self, id: ProjectId, uri: &DocUri, cx: &App) -> bool {
        let DocUri::File(path) = uri else {
            return false;
        };
        let session = self.session.read(cx);
        let Some(project) = session.store(cx).project(id) else {
            return false;
        };
        let checkout = match session.runtime(id, cx).map(|r| &r.discovery) {
            Some(Discovery::Git(info)) => Some(info.root.as_path()),
            _ => None,
        };
        document::outside_project(path, &project.root, checkout)
    }

    fn active_tab(&self, cx: &App) -> Option<&Tab> {
        let p = self.projects.get(&self.selected(cx)?)?;
        p.tabs.get(p.active?)
    }

    fn active_tab_mut(&mut self, cx: &App) -> Option<&mut Tab> {
        let id = self.selected(cx)?;
        let p = self.projects.get_mut(&id)?;
        p.tabs.get_mut(p.active?)
    }

    /// Opens `uri` in `project`, optionally revealing a location.
    pub fn open_location(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        reveal: Option<Reveal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_location_as(project, uri, reveal, false, window, cx);
    }

    /// `open_location` in edit mode (⌘E in Review), also when the file has to load first.
    pub fn open_for_edit(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        reveal: Option<Reveal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_location(project, uri.clone(), reveal, window, cx);
        self.edit_when_loaded = Some(uri);
        self.edit_if_loaded(window, cx);
    }

    /// Starts the edit mode that `open_for_edit` asked for, once the file is loaded and while its
    /// tab is the active one.
    fn edit_if_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(uri) = &self.edit_when_loaded else {
            return;
        };
        let loading = |d: &DocEntry| matches!(d.content, Content::Loading);
        if self.docs.get(uri).is_some_and(loading) {
            return;
        }
        let active = self.active_tab(cx).is_some_and(|t| t.uri == *uri);
        self.edit_when_loaded = None;
        if active {
            self.start_edit(window, cx);
        }
    }

    /// A single click on a file in the tree: shows it in the preview tab.
    fn open_preview(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_location_as(project, uri, None, true, window, cx);
    }

    /// `open_location`; with `preview` the file goes into the preview tab.
    fn open_location_as(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        reveal: Option<Reveal>,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.read(cx).selected_project(cx) != Some(project) {
            self.session
                .update(cx, |s, cx| s.select_project(project, cx));
        }
        self.ensure_project(window, cx);
        self.open_tab(project, uri, reveal, preview, window, cx);
        self.focus_main(window, cx);
        self.save_ui(cx);
    }

    fn open_tab(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        reveal: Option<Reveal>,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_when_loaded = None;
        let Some(p) = self.projects.get_mut(&project) else {
            return;
        };
        p.nav_generation += 1;
        if let DocUri::File(path) = &uri
            && path.starts_with(&p.tree.root)
        {
            p.tree.reveal(path);
            p.changed.reveal(path);
        }
        let place = {
            let tabs: Vec<(&DocUri, bool)> = p.tabs.iter().map(|t| (&t.uri, t.preview)).collect();
            tab_place(&tabs, &uri, preview)
        };
        let mut replaced = None;
        let ix = match place {
            TabPlace::Shown(ix) => ix,
            TabPlace::Preview(ix) => {
                let old = std::mem::replace(&mut p.tabs[ix], new_tab(&uri, true, window, cx));
                replaced = Some(old.uri);
                ix
            }
            TabPlace::New => {
                p.tabs.push(new_tab(&uri, preview, window, cx));
                p.tabs.len() - 1
            }
        };
        p.active = Some(ix);
        touch_recent(&mut p.recent, &p.tree.root, &uri);
        if reveal.as_ref().is_some_and(reveals_text) {
            p.tabs[ix].source = true;
        }
        p.tabs[ix].pending = reveal;
        p.tabs[ix].pending_scroll = None;
        if !self.docs.contains_key(&uri) {
            self.docs.insert(
                uri.clone(),
                DocEntry {
                    content: Content::Loading,
                    revision: 0,
                    outline: None,
                },
            );
            self.load_doc(uri.clone(), window, cx);
        } else {
            self.sync_tabs(&uri, window, cx);
        }
        if let Some(old) = replaced {
            self.release_doc(&old, cx);
        }
        self.load_tree_dirs(cx);
        cx.notify();
    }

    fn load_doc(&mut self, uri: DocUri, window: &mut Window, cx: &mut Context<Self>) {
        let read: Box<dyn FnOnce() -> Content + Send> = match &uri {
            DocUri::File(path) => {
                let path = path.clone();
                Box::new(move || document::read_file(&path))
            }
            DocUri::Git { worktree, blob, .. } => {
                let (worktree, blob) = (worktree.clone(), blob.clone());
                Box::new(move || document::read_blob(&worktree, &blob))
            }
            DocUri::Virtual(_) => {
                self.language
                    .update(cx, |l, cx| l.request_virtual_document(uri.clone(), cx));
                return;
            }
        };
        let u = uri.clone();
        let task = cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let content = cx.background_spawn(async move { read() }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.loading.remove(&u);
                    this.set_doc_content(u, content, window, cx);
                });
            },
        );
        self.loading.insert(uri, task);
    }

    fn set_doc_content(
        &mut self,
        uri: DocUri,
        content: Content,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.docs.get_mut(&uri) else {
            return;
        };
        let changed = document::content_changed(&entry.content, &content);
        if changed || entry.revision == 0 {
            entry.content = content;
            entry.revision += 1;
            // GPUI keeps a drawn picture by its path, so a changed file must be read again.
            if let DocUri::File(path) = &uri
                && document::is_image(path)
            {
                if let Some(ix) = self.drawn_pictures.iter().position(|p| p == path) {
                    self.drawn_pictures.swap_remove(ix);
                    free_picture(&PictureSource::File(path.clone()), window, cx);
                } else {
                    ImageSource::from(path.clone()).remove_asset(cx);
                }
            }
            if entry.content.text().is_none() {
                entry.outline = None;
            }
            if let (Some(text), DocUri::File(_)) = (entry.content.text().cloned(), &uri) {
                let viewer = cx.entity_id();
                self.language
                    .update(cx, |l, cx| l.document_changed(&uri, text, viewer, cx));
            }
            self.compute_outline(uri.clone(), cx);
        }
        self.sync_tabs(&uri, window, cx);
        self.edit_if_loaded(window, cx);
        cx.notify();
    }

    fn compute_outline(&mut self, uri: DocUri, cx: &mut Context<Self>) {
        let Some(entry) = self.docs.get(&uri) else {
            return;
        };
        let language = uri.language();
        let Some(text) = entry.content.text().cloned() else {
            return;
        };
        if !outline::supports(language) {
            return;
        }
        let revision = entry.revision;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let rows = cx
                .background_spawn(async move {
                    OutlineItem::flatten(&outline::outline(language, &text).unwrap_or_default())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(e) = this.docs.get_mut(&uri)
                    && e.revision == revision
                {
                    e.outline = Some(Arc::new(rows));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Pushes the current snapshot into every tab showing `uri`, keeping selection and scroll.
    fn sync_tabs(&mut self, uri: &DocUri, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.docs.get(uri) else {
            return;
        };
        let revision = entry.revision;
        let text = entry.content.text().cloned();
        let selected = self.selected(cx);
        for (id, p) in self.projects.iter_mut() {
            let active = p.active.filter(|_| selected == Some(*id));
            for (ix, tab) in p.tabs.iter_mut().enumerate().filter(|(_, t)| &t.uri == uri) {
                // A change on disk does not replace unsaved changes.
                if tab.shown_revision != revision && !tab.dirty {
                    // Without text (the file is gone, for example) there is nothing to edit.
                    tab.editing &= text.is_some();
                    show_text(tab, text.as_ref(), revision, window, cx);
                }
                if let (Some(reveal), Some(text)) = (tab.pending.clone(), text.as_ref()) {
                    tab.pending = None;
                    let shown = shown_text(tab, text, cx);
                    apply_reveal(&tab.editor, &shown, &reveal, cx);
                    if let Some(y) = tab.pending_scroll.take() {
                        tab.editor.update(cx, |e, cx| e.set_scroll_y_f64(y, cx));
                    }
                    if active == Some(ix) {
                        tab.editor.update(cx, |e, cx| e.focus(window, cx));
                    }
                }
            }
        }
    }

    /// Shows tab `ix` of `project` (a click on the tab).
    fn activate_tab(
        &mut self,
        project: ProjectId,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.projects.get_mut(&project) {
            p.active = Some(ix);
            p.nav_generation += 1;
            if let Some(t) = p.tabs.get(ix) {
                touch_recent(&mut p.recent, &p.tree.root, &t.uri);
            }
        }
        self.save_ui(cx);
        self.focus_main(window, cx);
        cx.notify();
    }

    /// Tab `ix` of `project` stops being the preview tab (a double click on it).
    fn keep_tab(&mut self, project: ProjectId, ix: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self
            .projects
            .get_mut(&project)
            .and_then(|p| p.tabs.get_mut(ix))
            && tab.preview
        {
            tab.preview = false;
            self.save_ui(cx);
            cx.notify();
        }
    }

    /// A double click on a file in the tree: its tab stays.
    fn keep_file(
        &mut self,
        project: ProjectId,
        uri: DocUri,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self
            .projects
            .get(&project)
            .and_then(|p| p.tabs.iter().position(|t| t.uri == uri));
        match shown {
            Some(ix) => self.keep_tab(project, ix, cx),
            None => self.open_location(project, uri, None, window, cx),
        }
    }

    /// ⇧⌘[ ⇧⌘]: shows the tab before or after the active one.
    fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if let Some(ix) = self
            .projects
            .get(&id)
            .and_then(|p| step_index(p.active, p.tabs.len(), forward))
        {
            self.activate_tab(id, ix, window, cx);
        }
    }

    /// Moves tab `from` of `project` to the place of tab `to` (see [`move_tab`]). The bar scrolls
    /// to the active tab again when it is out of view. Returns whether the tab moved.
    fn move_tab_to(
        &mut self,
        project: ProjectId,
        from: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(p) = self.projects.get_mut(&project) else {
            return false;
        };
        if !move_tab(&mut p.tabs, &mut p.active, from, to, |t| &mut t.preview) {
            return false;
        }
        self.scrolled_to = None;
        self.save_ui(cx);
        cx.notify();
        true
    }

    /// ⌥⇧⌘[ ⌥⇧⌘]: moves the active tab one place to the left or the right. Nothing at an end.
    fn move_active_tab(&mut self, right: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        let Some(from) = self.projects.get(&id).and_then(|p| p.active) else {
            return;
        };
        let to = if right {
            Some(from + 1)
        } else {
            from.checked_sub(1)
        };
        if let Some(to) = to {
            self.move_tab_to(id, from, to, cx);
        }
    }

    /// A drop of `dragged` on tab `to` of `project`, or after the last tab (`None`): the dragged
    /// tab moves to that place and shows, also when it does not move.
    fn drop_tab(
        &mut self,
        project: ProjectId,
        dragged: &DraggedTab,
        to: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if dragged.project != project {
            return;
        }
        let Some(p) = self.projects.get(&project) else {
            return;
        };
        let Some(from) = p.tabs.iter().position(|t| t.uri == dragged.uri) else {
            return;
        };
        let Some(to) = drop_place(from, to, p.tabs.len()) else {
            return;
        };
        self.move_tab_to(project, from, to, cx);
        self.activate_tab(project, to, window, cx);
    }

    /// ⌃⌘↑ ⌃⌘↓: shows the file before or after the active tab's file in the file tree, as a click
    /// on its row does. The tree scrolls only when that row is out of view.
    fn step_file(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        let Some(p) = self.projects.get(&id) else {
            return;
        };
        let rows = p.shown_tree().rows();
        let current = match p.active.and_then(|ix| p.tabs.get(ix)).map(|t| &t.uri) {
            Some(DocUri::File(path)) => Some(path.as_path()),
            _ => None,
        };
        let Some(path) = tree::step_file(&rows, current, forward) else {
            return;
        };
        let row = rows.iter().position(|r| r.entry.path == path);
        self.open_preview(id, DocUri::File(path), window, cx);
        if let (Some(p), Some(ix)) = (self.projects.get_mut(&id), row) {
            p.shown_scroll().scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    /// The file tree's Move to Trash: asks, then moves `path` to the Trash.
    fn ask_move_to_trash(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
        let (title, text) = trash_question(&name, is_dir);
        crate::app::confirm(
            title,
            text,
            "Move to Trash",
            move |this, window, cx| this.move_to_trash(&path, window, cx),
            window,
            cx,
        );
    }

    /// New File… and New Folder… of the file tree: asks for the name of a file, or of a folder
    /// (`is_dir`), in `folder`. A new file opens in edit mode.
    fn ask_new_entry(
        &mut self,
        folder: PathBuf,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.selected(cx) else { return };
        let Some(root) = self.projects.get(&id).map(|p| p.tree.root.clone()) else {
            return;
        };
        // The folder from the project's folder on, as `rad/src`.
        let shown = root.parent().and_then(|top| folder.strip_prefix(top).ok());
        let shown = shown.unwrap_or(&folder).display();
        let kind = if is_dir { "Folder" } else { "File" };
        crate::app::name_dialog(
            format!("New {kind} in {shown}"),
            "Create",
            String::new(),
            move |name, this, window, cx| match tree::create_entry(&folder, &name, is_dir) {
                Ok(path) => this.entry_created(id, &folder, path, is_dir, window, cx),
                Err(note) => window.push_notification(Notification::error(note), cx),
            },
            window,
            cx,
        );
    }

    /// Shows the new file or folder `path` in the tree, without waiting for the file watcher, and
    /// opens a new file in edit mode.
    fn entry_created(
        &mut self,
        id: ProjectId,
        folder: &Path,
        path: PathBuf,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let made: Vec<PathBuf> = path
            .ancestors()
            .take_while(|a| *a != folder)
            .map(Path::to_path_buf)
            .collect();
        if let Some(p) = self.projects.get_mut(&id) {
            p.tree.invalidate(&made, false);
        }
        self.locate(id, &path, cx);
        if !is_dir {
            self.open_for_edit(id, DocUri::File(path), None, window, cx);
        }
    }

    /// Moves `path` to the Trash and closes the tabs of its files, or shows macOS's reason.
    fn move_to_trash(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(reason) = crate::platform::move_to_trash(path) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let note = format!("Could not move {name} to the Trash: {reason}");
            window.push_notification(Notification::error(note), cx);
            return;
        }
        let ids: Vec<ProjectId> = self.projects.keys().copied().collect();
        for id in ids {
            let close = self.projects.get(&id).map_or_else(Vec::new, |p| {
                let uris: Vec<&DocUri> = p.tabs.iter().map(|t| &t.uri).collect();
                tabs_under(&uris, path)
            });
            for ix in close {
                self.close_tab(id, ix, cx);
            }
        }
    }

    /// The user changed the text of `editor`: is it still the file's text?
    fn text_changed(&mut self, editor: &Entity<EditorState>, cx: &mut Context<Self>) {
        let Some(tab) = tab_of(&mut self.projects, editor) else {
            return;
        };
        let state = editor.read(cx);
        let saved = self.docs.get(&tab.uri).and_then(|d| d.content.text());
        tab.dirty = tab.editing && !saved.is_some_and(|t| *state.text() == **t);
        let text = state.value();
        // A justfile's ▶ follow its recipes while they change.
        let is_just = matches!(&tab.uri, DocUri::File(path) if justfile::is_justfile(path));
        if tab.editing && is_just {
            tab.recipes = justfile::recipes(&text);
        }
        tab.hex_colors.show(&text, cx);
    }

    /// View → Show Hex Colors changed: every tab shows its hex colors or plain text.
    pub fn hex_colors_changed(&mut self, cx: &mut Context<Self>) {
        for tab in self.projects.values().flat_map(|p| &p.tabs) {
            tab.hex_colors.show(&tab.editor.read(cx).value(), cx);
        }
    }

    /// View → Soft Wrap changed: every tab wraps its long lines, or not.
    pub fn soft_wrap_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrap = crate::config::soft_wrap(cx);
        for tab in self.projects.values().flat_map(|p| &p.tabs) {
            tab.editor
                .update(cx, |e, cx| e.set_soft_wrap(wrap, window, cx));
        }
    }

    /// ⌘E: the active tab's file becomes editable, or read-only again after its changes are
    /// saved.
    fn toggle_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab(cx) else {
            return;
        };
        let editor = tab.editor.clone();
        if tab.editing {
            if self.save_tab(&editor, false, window, cx)
                && let Some(tab) = tab_of(&mut self.projects, &editor)
            {
                tab.editing = false;
            }
            cx.notify();
            return;
        }
        self.start_edit(window, cx);
    }

    /// Edit mode for the active tab, or a note that says why its file cannot be edited.
    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab(cx) else {
            return;
        };
        let editor = tab.editor.clone();
        let refusal = match self.docs.get(&tab.uri) {
            Some(entry) => {
                let outside =
                    (self.selected(cx)).is_some_and(|id| self.outside_project(id, &tab.uri, cx));
                document::edit_refusal(&tab.uri, &entry.content, outside)
            }
            None => Some("The file is still loading."),
        };
        if let Some(reason) = refusal {
            window.push_notification(Notification::error(reason), cx);
            return;
        }
        if let Some(tab) = tab_of(&mut self.projects, &editor) {
            tab.editing = true;
            tab.preview = false;
            // An SVG picture or a Markdown preview shows the text.
            tab.source = true;
        }
        editor.update(cx, |e, cx| e.focus(window, cx));
        self.save_ui(cx);
        cx.notify();
    }

    /// ⌘F, and ⌥⌘F with `replace`: opens the find bar of the active tab. For Replace, a tab in
    /// view mode goes to edit mode first, as ⌘E does; when the file cannot be edited, the bar
    /// opens without its Replace row.
    fn open_find_bar(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if replace && self.active_tab(cx).is_some_and(|t| !t.editing) {
            self.toggle_edit(window, cx);
        }
        let Some(tab) = self.active_tab_mut(cx) else {
            return;
        };
        // Find searches the text, so a Markdown preview or an SVG picture shows it.
        tab.source = true;
        let writable = replace && tab.editing;
        let editor = tab.editor.clone();
        editor.update(cx, |e, cx| {
            // Edit mode makes the editor writable only when it renders next; the Replace row
            // opens only in a writable editor.
            if writable {
                e.set_readonly(false, cx);
            }
            e.focus(window, cx);
            e.open_search(replace, cx);
        });
        cx.notify();
    }

    /// ⌘S: writes the text of the active tab into its file, when it has unsaved changes.
    fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.active_tab(cx).map(|t| t.editor.clone()) {
            self.save_tab(&editor, true, window, cx);
        }
    }

    /// Writes the text of the tab of `editor` into its file when it is in edit mode and the text
    /// differs from the file's. First, unless `trim_edited_lines` is off, it removes the spaces at
    /// the end of the edited lines; the cursor's line keeps them while `editing_goes_on`. A tab
    /// without unsaved changes trims only while its file holds the text RAD last read or wrote.
    /// False when the file could not be written; a note says why.
    fn save_tab(
        &mut self,
        editor: &Entity<EditorState>,
        editing_goes_on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let trim = crate::config::trim_edited_lines(cx);
        let Some(tab) = tab_of(&mut self.projects, editor) else {
            return true;
        };
        let DocUri::File(path) = &tab.uri else {
            return true;
        };
        if !tab.editing {
            return true;
        }
        let saved = self
            .docs
            .get(&tab.uri)
            .and_then(|d| d.content.text())
            .cloned();
        if trim && let Some(loaded) = &tab.loaded {
            let language = tab.uri.language();
            let cuts = spaces_to_trim_in(editor.read(cx), loaded, editing_goes_on, language);
            // Without unsaved changes, only the trim writes the file: not over a change on disk
            // that RAD has not read yet.
            let unchanged = || {
                saved
                    .as_deref()
                    .is_some_and(|s| document::file_holds(path, s))
            };
            if !cuts.is_empty() && (tab.dirty || unchanged()) {
                editor.update(cx, |e, cx| trim_editor(e, &cuts, window, cx));
            }
        }
        if saved.is_some_and(|s| *editor.read(cx).text() == *s) {
            return true;
        }
        // A trim changes the text before its Change event updates `dirty`.
        tab.dirty = true;
        let text: Arc<str> = Arc::from(editor.read(cx).value().as_ref());
        if let Err(e) = document::save_file(path, &text) {
            let note = format!("Could not save {}: {e}", tab.uri.file_name());
            window.push_notification(Notification::error(note), cx);
            return false;
        }
        let uri = tab.uri.clone();
        // The saved text is the document's text now, and other tabs of the file show it. This tab
        // still has unsaved changes here, so the update passes it by and it keeps its undo
        // history. The file watcher reads the same text later and changes nothing.
        self.set_doc_content(uri.clone(), Content::Text(text), window, cx);
        let revision = self.docs.get(&uri).map_or(0, |d| d.revision);
        if let Some(tab) = tab_of(&mut self.projects, editor) {
            tab.shown_revision = revision;
        }
        self.text_changed(editor, cx);
        cx.notify();
        true
    }

    /// Saves every tab with unsaved changes: of `projects`, or of all. False when a file could not
    /// be written; a note says which.
    pub fn save_all(
        &mut self,
        projects: Option<&[ProjectId]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let editors: Vec<_> = self
            .projects
            .iter()
            .filter(|(id, _)| projects.is_none_or(|ids| ids.contains(id)))
            .flat_map(|(_, p)| &p.tabs)
            .filter(|t| t.editing)
            .map(|t| t.editor.clone())
            .collect();
        let mut saved = true;
        for editor in editors {
            saved &= self.save_tab(&editor, false, window, cx);
        }
        saved
    }

    /// Jumps (Definition, References, the Outline) do not run while the active tab has unsaved
    /// changes; a note says so.
    fn jump_blocked(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(name) = self
            .active_tab(cx)
            .filter(|t| t.dirty)
            .map(|t| t.uri.file_name())
        else {
            return false;
        };
        let note = format!("Save “{name}” first (⌘S): RAD does not jump in unsaved text.");
        window.push_notification(Notification::error(note), cx);
        true
    }

    /// ⌘W: closes the active editor tab of the selected project.
    pub fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if let Some(ix) = self.projects.get(&id).and_then(|p| p.active) {
            self.request_close_tab(id, ix, window, cx);
        }
    }

    /// Closes tab `ix` of `project` after its unsaved changes are saved.
    fn request_close_tab(
        &mut self,
        project: ProjectId,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self
            .projects
            .get(&project)
            .and_then(|p| p.tabs.get(ix))
            .map(|t| t.editor.clone())
        else {
            return;
        };
        if self.save_tab(&editor, false, window, cx) {
            self.close_tab(project, ix, cx);
        }
    }

    /// Close Other Tabs (`keep`) and Close All Tabs (`None`) of a tab's menu. Each tab saves its
    /// changes first; a tab that cannot save stays open. The kept tab becomes the active one.
    fn close_tabs(
        &mut self,
        project: ProjectId,
        keep: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.projects.get(&project) else {
            return;
        };
        let kept = keep.and_then(|ix| p.tabs.get(ix)).map(|t| t.editor.clone());
        // From the last tab, so the places of the tabs still to close do not change.
        for ix in (0..p.tabs.len()).rev().filter(|&ix| Some(ix) != keep) {
            self.request_close_tab(project, ix, window, cx);
        }
        let kept = self.projects.get(&project).and_then(|p| {
            let kept = kept?;
            p.tabs.iter().position(|t| t.editor == kept)
        });
        if let Some(ix) = kept {
            self.activate_tab(project, ix, window, cx);
        }
    }

    fn close_tab(&mut self, project: ProjectId, ix: usize, cx: &mut Context<Self>) {
        let Some(p) = self.projects.get_mut(&project) else {
            return;
        };
        if ix >= p.tabs.len() {
            return;
        }
        let tab = p.tabs.remove(ix);
        p.active = match p.active {
            Some(a) if a > ix => Some(a - 1),
            Some(a) if a == ix => {
                if p.tabs.is_empty() {
                    None
                } else {
                    Some(ix.min(p.tabs.len() - 1))
                }
            }
            other => other,
        };
        self.release_doc(&tab.uri, cx);
        self.save_ui(cx);
        cx.notify();
    }

    /// Forgets the document of `uri` once no tab shows it.
    fn release_doc(&mut self, uri: &DocUri, cx: &mut Context<Self>) {
        let still_open = self
            .projects
            .values()
            .any(|p| p.tabs.iter().any(|t| &t.uri == uri));
        if !still_open {
            self.docs.remove(uri);
            self.loading.remove(uri);
            let viewer = cx.entity_id();
            self.language
                .update(cx, |l, cx| l.document_closed(uri, viewer, cx));
        }
    }

    pub fn quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        let Some(root) = self
            .session
            .read(cx)
            .store(cx)
            .project(id)
            .map(|p| p.root.clone())
        else {
            return;
        };
        let (recent, active) = self
            .projects
            .get(&id)
            .map(|p| {
                let active = match p.active.and_then(|ix| p.tabs.get(ix)).map(|t| &t.uri) {
                    Some(DocUri::File(path)) => {
                        path.strip_prefix(&root).ok().map(Path::to_path_buf)
                    }
                    _ => None,
                };
                (p.recent.clone(), active)
            })
            .unwrap_or_default();
        let view = cx.entity().downgrade();
        let qo = cx.new(|cx| QuickOpen::new(root, id, view, recent, active, window, cx));
        let field = qo.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title("Go to File")
                .w(px(640.))
                .child(qo.clone())
                .on_ok(field_takes_enter)
        });
        field.update(cx, |q, cx| q.focus(window, cx));
    }

    /// Shows `path` in the file tree: the folders above it open, its row is selected, and the
    /// tree scrolls to it once those folders are read.
    fn locate(&mut self, project: ProjectId, path: &Path, cx: &mut Context<Self>) {
        let Some(p) = self.projects.get_mut(&project) else {
            return;
        };
        if !path.starts_with(&p.tree.root) {
            return;
        }
        p.locate(path);
        self.load_tree_dirs(cx);
        self.save_ui(cx);
        cx.notify();
    }

    /// The file of the active tab of `project`, when the file tree shows it.
    fn active_tree_file(&self, project: ProjectId) -> Option<&Path> {
        let p = self.projects.get(&project)?;
        p.tree_file(&p.tabs.get(p.active?)?.uri)
    }

    /// The Locate buttons and Navigate → Locate in Project Tree: shows the file of the active tab
    /// in the file tree, an unchanged file among all files.
    fn locate_active(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        let Some(path) = self.active_tree_file(id).map(Path::to_path_buf) else {
            return;
        };
        if let Some(p) = self.projects.get_mut(&id) {
            p.show_all_for(&path);
        }
        self.locate(id, &path, cx);
    }

    /// The picture file that the active tab of `id` shows, with the tab.
    fn active_picture(&self, id: ProjectId) -> Option<(&Tab, &Path)> {
        let p = self.projects.get(&id)?;
        let tab = p.tabs.get(p.active?)?;
        let entry = self.docs.get(&tab.uri)?;
        match &tab.uri {
            DocUri::File(path) if document::shows_image(&tab.uri, &entry.content, tab.source) => {
                Some((tab, path))
            }
            _ => None,
        }
    }

    /// The scale that Fit uses for the picture at `path`, from the size of its area at the last
    /// paint.
    fn picture_fit(&self, path: &Path, window: &mut Window, cx: &mut App) -> f32 {
        let source = PictureSource::File(path.to_path_buf());
        picture_size(&source, document::is_svg(path), window, cx)
            .map_or(1., |natural| fit_scale(self.picture_area.get(), natural))
    }

    /// Gives the active tab's picture the zoom that `change` makes of its zoom and the scale of
    /// Fit. `None` (at 10% or 1600%) changes nothing.
    fn zoom_picture(
        &mut self,
        change: impl FnOnce(Zoom, f32) -> Option<Zoom>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.selected(cx) else { return };
        let Some((zoom, path)) = self
            .active_picture(id)
            .map(|(tab, path)| (tab.zoom, path.to_path_buf()))
        else {
            return;
        };
        let fit = self.picture_fit(&path, window, cx);
        if let Some(zoom) = change(zoom, fit) {
            self.set_picture_zoom(id, zoom, cx);
        }
    }

    fn set_picture_zoom(&mut self, id: ProjectId, zoom: Zoom, cx: &mut Context<Self>) {
        if let Some(p) = self.projects.get_mut(&id)
            && let Some(tab) = p.active.and_then(|ix| p.tabs.get_mut(ix))
        {
            tab.zoom = zoom;
            cx.notify();
        }
    }

    /// ⌘L: asks for a line, or a line and column, of the active tab and shows it.
    fn go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.selected(cx) else {
            return;
        };
        let Some(tab) = self.active_tab(cx) else {
            return;
        };
        let uri = tab.uri.clone();
        let text: Arc<str> = Arc::from(tab.editor.read(cx).value().as_ref());
        let view = cx.entity().downgrade();
        let picker = cx.new(|cx| LinePicker::new(project, uri, text, view, window, cx));
        let field = picker.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title("Go to Line")
                .w(px(360.))
                .child(picker.clone())
                .on_ok(field_takes_enter)
        });
        field.update(cx, |p, cx| p.focus(window, cx));
    }

    pub fn find_in_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_project(window, cx);
        let Some(id) = self.selected(cx) else { return };
        let Some(p) = self.projects.get_mut(&id) else {
            return;
        };
        p.left = LeftMode::Search;
        if p.search.is_none() {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder("Search text in project"));
            let sub = cx.subscribe_in(&input, window, move |this, _, ev: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.run_text_search(id, cx);
                }
            });
            p.search = Some(SearchPanel {
                input,
                case_sensitive: false,
                regex: false,
                results: Arc::default(),
                status: "Type a query and press Enter.".into(),
                cancel: Arc::new(AtomicBool::new(false)),
                _task: None,
                _sub: sub,
            });
        }
        if let Some(s) = &p.search {
            let input = s.input.clone();
            input.update(cx, |i, cx| i.focus(window, cx));
        }
        cx.notify();
    }

    /// The Find in Project… button: the open panel closes, as with Esc and the X; otherwise the
    /// panel opens, as with ⌘⇧F.
    fn toggle_find_in_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self
            .selected(cx)
            .and_then(|id| self.projects.get(&id))
            .is_some_and(|p| p.left == LeftMode::Search);
        if open {
            self.close_find_in_project(window, cx);
        } else {
            self.find_in_project(window, cx);
        }
    }

    /// Esc or the X in Find in Project: the file tree comes back, and the editor gets the keys.
    fn close_find_in_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if let Some(p) = self.projects.get_mut(&id) {
            p.left = LeftMode::Files;
        }
        self.focus_main(window, cx);
        cx.notify();
    }

    fn run_text_search(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        let Some(root) = self
            .session
            .read(cx)
            .store(cx)
            .project(project)
            .map(|p| p.root.clone())
        else {
            return;
        };
        let Some(s) = self
            .projects
            .get_mut(&project)
            .and_then(|p| p.search.as_mut())
        else {
            return;
        };
        let query = s.input.read(cx).value().to_string();
        s.cancel.store(true, Ordering::Relaxed);
        s.cancel = Arc::new(AtomicBool::new(false));
        s._task = None;
        s.results = Arc::default();
        if query.is_empty() {
            s.status = "Type a query and press Enter.".into();
            cx.notify();
            return;
        }
        let re = match search::build_regex(&query, s.case_sensitive, s.regex) {
            Ok(re) => re,
            Err(e) => {
                s.status = format!("Invalid pattern: {e}");
                cx.notify();
                return;
            }
        };
        s.status = "Searching…".into();
        let cancel = s.cancel.clone();
        s._task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let outcome = cx
                    .background_spawn(async move { search::text_search(&root, &re, &cancel) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let Some(s) = this
                        .projects
                        .get_mut(&project)
                        .and_then(|p| p.search.as_mut())
                    else {
                        return;
                    };
                    if outcome.cancelled {
                        return;
                    }
                    s.status = if outcome.truncated {
                        format!(
                            "Showing the first {} matches (limit reached) in {} files searched.",
                            outcome.matches.len(),
                            outcome.files_searched
                        )
                    } else {
                        format!(
                            "{} matches in {} files searched.",
                            outcome.matches.len(),
                            outcome.files_searched
                        )
                    };
                    s.results = Arc::new(outcome.matches);
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    // ---- language actions

    fn cursor_request(&self, cx: &App) -> Option<(ProjectId, DocUri, Arc<str>, usize, u64)> {
        let id = self.selected(cx)?;
        let p = self.projects.get(&id)?;
        let tab = p.tabs.get(p.active?)?;
        let entry = self.docs.get(&tab.uri)?;
        let text = shown_text(tab, entry.content.text()?, cx);
        let offset = tab.editor.read(cx).cursor();
        Some((id, tab.uri.clone(), text, offset, p.nav_generation))
    }

    /// A ⌘-click in the editor goes to the definition of the name under it. A ⌘-drag that
    /// selected text does not.
    fn definition_click(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at_cursor = self
            .active_tab(cx)
            .is_some_and(|t| t.editor.read(cx).selected_range().is_empty());
        if is_definition_click(ev.button, ev.modifiers, ev.click_count) && at_cursor {
            self.request_nav(NavKind::Definitions, window, cx);
        }
    }

    /// The Definition and References buttons: the button of the open panel closes it; otherwise
    /// a click asks the language server, as ⌘B and ⌘U do.
    fn click_nav(&mut self, kind: NavKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected(cx) else { return };
        if self
            .projects
            .get_mut(&id)
            .is_some_and(|p| p.close_results_of(kind))
        {
            cx.notify();
        } else {
            self.request_nav(kind, window, cx);
        }
    }

    fn request_nav(&mut self, kind: NavKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.jump_blocked(window, cx) {
            return;
        }
        let Some(request) = self.cursor_request(cx) else {
            return;
        };
        let (project, uri, text, offset, _) = request.clone();
        let task = self.language.update(cx, |l, cx| match kind {
            NavKind::Definitions => l.definition(project, &uri, text, offset, cx),
            NavKind::References => l.references(project, &uri, text, offset, cx),
        });
        self.handle_nav_task(kind, task, request, window, cx);
    }

    /// Asks a ready language server for the definition at the caret once the caret rests. Until
    /// the answer comes, the button keeps the last answer in the same file. Each frame calls it,
    /// so it skips text with unsaved changes, which it would have to copy.
    fn probe_definition(&mut self, cx: &mut Context<Self>) {
        let request = self
            .active_tab(cx)
            .is_some_and(|t| {
                !t.dirty
                    && matches!(
                        self.language.read(cx).status_for(&t.uri),
                        LanguageStatus::Ready(_)
                    )
            })
            .then(|| self.cursor_request(cx))
            .flatten();
        let Some((project, uri, text, caret, _)) = request else {
            self.definition = DefinitionProbe::default();
            return;
        };
        if let Some((u, c, t)) = &self.definition.asked
            && *u == uri
            && *c == caret
            && Arc::ptr_eq(t, &text)
        {
            return;
        }
        if self
            .definition
            .asked
            .as_ref()
            .is_none_or(|(u, ..)| *u != uri)
        {
            self.definition.leads = false;
        }
        self.definition.asked = Some((uri.clone(), caret, text.clone()));
        self.definition._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEFINITION_PROBE_DELAY).await;
            let Ok(task) = this.update(cx, |this, cx| {
                this.language.update(cx, |l, cx| {
                    l.probe_definition(project, &uri, text.clone(), caret, cx)
                })
            }) else {
                return;
            };
            let leads = leads_to_definition(&uri, &text, caret, &task.await);
            let _ = this.update(cx, |this, cx| {
                this.definition.leads = leads;
                cx.notify();
            });
        }));
    }

    /// `request`: the project, the document, its text, the caret and the generation of the request.
    fn handle_nav_task(
        &mut self,
        kind: NavKind,
        task: Task<NavResult>,
        request: (ProjectId, DocUri, Arc<str>, usize, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (project, doc, doc_text, caret, generation) = request;
        let title = kind.title();
        if let Some(p) = self.projects.get_mut(&project) {
            p.results = Some(ResultsPanel {
                kind,
                title: format!("{title}: working…"),
                groups: Vec::new(),
                note: None,
                pending: Some(generation),
            });
        }
        cx.notify();
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = task.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let Some(p) = this.projects.get_mut(&project) else {
                        return;
                    };
                    let ws = this.session.read(cx);
                    let same_project = ws.selected_project(cx) == Some(project);
                    let browse_visible = ws.ui(cx).active_view == ViewKind::Browse;
                    let action = nav_reply_action(
                        generation,
                        p.nav_generation,
                        same_project,
                        browse_visible,
                    );
                    if action == NavReplyAction::Drop {
                        // The user navigated in this project meanwhile; this reply is obsolete.
                        log::info!(
                            "dropping stale {title} reply (generation {generation} != {})",
                            p.nav_generation
                        );
                        if p.results
                            .as_ref()
                            .is_some_and(|r| r.pending == Some(generation))
                        {
                            p.results = None;
                            cx.notify();
                        }
                        return;
                    }
                    match result {
                        NavResult::Targets(targets)
                            if kind == NavKind::Definitions
                                && targets.len() == 1
                                && action == NavReplyAction::Navigate =>
                        {
                            p.results = None;
                            let t = targets.into_iter().next().unwrap();
                            if caret_on_target(&doc, &doc_text, caret, &t) {
                                // On a declaration, as in IntelliJ: show its references.
                                this.request_nav(NavKind::References, window, cx);
                                return;
                            }
                            this.open_location(
                                project,
                                t.uri.clone(),
                                Some(Reveal::Lsp(t.range, t.encoding)),
                                window,
                                cx,
                            );
                        }
                        NavResult::Targets(targets) => {
                            let mut groups: Vec<(DocUri, Vec<NavTarget>)> = Vec::new();
                            for t in targets {
                                match groups.iter_mut().find(|(u, _)| *u == t.uri) {
                                    Some((_, v)) => v.push(t),
                                    None => groups.push((t.uri.clone(), vec![t])),
                                }
                            }
                            let count: usize = groups.iter().map(|g| g.1.len()).sum();
                            p.results = Some(ResultsPanel {
                                kind,
                                title: format!("{title}: {count} in {} files", groups.len()),
                                note: if count == 0 {
                                    Some("No results.".into())
                                } else {
                                    None
                                },
                                groups,
                                pending: None,
                            });
                        }
                        NavResult::Unavailable(reason) => {
                            p.results = Some(ResultsPanel {
                                kind,
                                title: title.to_string(),
                                groups: Vec::new(),
                                note: Some(reason),
                                pending: None,
                            });
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    fn reveal_in_active(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.jump_blocked(window, cx) {
            return;
        }
        let Some(id) = self.selected(cx) else { return };
        if let Some(p) = self.projects.get_mut(&id) {
            p.nav_generation += 1;
        }
        let Some(tab) = self.active_tab(cx) else {
            return;
        };
        let Some(text) = self
            .docs
            .get(&tab.uri)
            .and_then(|d| d.content.text().cloned())
        else {
            return;
        };
        let editor = tab.editor.clone();
        // The outline points into the text, so a Markdown preview shows the text.
        if let Some(tab) = self.active_tab_mut(cx) {
            tab.source = true;
        }
        apply_reveal(&editor, &text, &Reveal::Bytes(range), cx);
        editor.update(cx, |e, cx| e.focus(window, cx));
        cx.notify();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavKind {
    Definitions,
    References,
}

impl NavKind {
    fn title(self) -> &'static str {
        match self {
            NavKind::Definitions => "Definitions",
            NavKind::References => "References",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavReplyAction {
    /// Jump to the single target.
    Navigate,
    /// Keep the result in the project's results panel; do not move focus or switch project.
    ShowInPanel,
    /// The user navigated in the project after asking; discard the reply.
    Drop,
}

/// Decides what a late definition/references reply may do.
pub fn nav_reply_action(
    request_generation: u64,
    current_generation: u64,
    same_project: bool,
    browse_visible: bool,
) -> NavReplyAction {
    if request_generation != current_generation {
        NavReplyAction::Drop
    } else if same_project && browse_visible {
        NavReplyAction::Navigate
    } else {
        NavReplyAction::ShowInPanel
    }
}

/// The ▶ strip before a justfile's line numbers: a button on each recipe line that is laid out.
/// It comes after the editor, so its canvas reads the editor's layout of this frame; when the
/// lines moved (a scroll, a resize, new text), it keeps their places and asks for one more frame.
fn run_strip(tab: &Tab, root: &Path, path: &Path, browse: WeakEntity<BrowseView>, cx: &App) -> Div {
    let marks = tab.run_marks.borrow().clone();
    let muted = cx.theme().muted_foreground;
    let hover = cx.theme().accent.opacity(0.6);
    let buttons = tab.recipes.iter().enumerate().filter_map(|(i, recipe)| {
        let (top, height) = marks.get(i).copied().flatten()?;
        let command = justfile::run_command(root, path, &recipe.name)?;
        let tip = SharedString::from(format!("Run just {}", recipe.name));
        let (browse, editor) = (browse.clone(), tab.editor.clone());
        Some(
            div()
                .id(("run-recipe", i))
                .absolute()
                .top(top)
                .left_0()
                .w(RUN_STRIP)
                .h(height)
                .flex()
                .items_center()
                .justify_center()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .hover(move |d| d.bg(hover))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .child(Icon::new(IconName::Play).xsmall().text_color(muted))
                .on_click(move |_, window, cx| {
                    // just reads the file on disk, so unsaved changes are saved first.
                    let saved = browse
                        .update(cx, |b, cx| b.save_tab(&editor, true, window, cx))
                        .unwrap_or(true);
                    if saved {
                        let command = command.clone();
                        window.dispatch_action(Box::new(RunInTerminal { command }), cx)
                    }
                }),
        )
    });
    let editor = tab.editor.clone();
    let ranges: Vec<Range<usize>> = tab.recipes.iter().map(|r| r.range.clone()).collect();
    let store = tab.run_marks.clone();
    div()
        .absolute()
        .top_0()
        .left_0()
        .bottom_0()
        .w(RUN_STRIP)
        .overflow_hidden()
        .children(buttons)
        .child(
            canvas(
                move |bounds, window, cx| {
                    let editor = editor.read(cx);
                    let fresh: Vec<_> = ranges
                        .iter()
                        .map(|r| {
                            editor
                                .range_to_bounds(r)
                                .map(|b| (b.origin.y - bounds.origin.y, b.size.height))
                        })
                        .collect();
                    if *store.borrow() != fresh {
                        *store.borrow_mut() = fresh;
                        // A redraw asked for while this frame is drawn would be dropped.
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
}

/// Shows `text` (none: no text), revision `revision` of the tab's document, in `tab`, and keeps it
/// as the text the tab loaded. Once the tab showed text, its selection and scroll position stay.
fn show_text(
    tab: &mut Tab,
    text: Option<&Arc<str>>,
    revision: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let keep_place = tab.shown_revision != 0;
    let shown = text.map_or("", |t| t.as_ref());
    tab.editor.update(cx, |e, cx| {
        let selection = e.selected_range();
        let scroll = e.scroll_offset();
        e.set_value(SharedString::from(shown.to_string()), window, cx);
        if keep_place {
            e.set_selected_range(selection, cx);
            e.set_scroll_offset(scroll, cx);
        }
    });
    tab.hex_colors.show(shown, cx);
    tab.recipes = recipes_of(&tab.uri, shown);
    tab.shown_revision = revision;
    tab.loaded = text.cloned();
}

/// The spaces and tabs at the end of the lines of `editor` that differ from `loaded`. The cursor's
/// line keeps them while `editing_goes_on`.
fn spaces_to_trim_in(
    editor: &EditorState,
    loaded: &str,
    editing_goes_on: bool,
    language: &str,
) -> Vec<Range<usize>> {
    if *editor.text() == *loaded {
        return Vec::new();
    }
    let keep = editing_goes_on.then(|| editor.cursor());
    document::spaces_to_trim(loaded, &editor.value(), keep, language)
}

/// Removes `cuts` from the text of `editor` as one undo step. The selection and the scroll
/// position stay.
fn trim_editor(
    editor: &mut EditorState,
    cuts: &[Range<usize>],
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    let selection = editor.selected_range();
    let scroll = editor.scroll_offset();
    editor.replace_all(document::cut_ranges(&editor.value(), cuts), window, cx);
    let after = |offset| document::offset_after_cuts(offset, cuts);
    editor.set_selected_range(after(selection.start)..after(selection.end), cx);
    editor.set_scroll_offset(scroll, cx);
}

/// The tab whose editor is `editor`.
fn tab_of<'a>(
    projects: &'a mut HashMap<ProjectId, ProjectBrowse>,
    editor: &Entity<EditorState>,
) -> Option<&'a mut Tab> {
    projects
        .values_mut()
        .flat_map(|p| p.tabs.iter_mut())
        .find(|t| &t.editor == editor)
}

/// The text `tab` shows: the document's `text`, or the editor's own while it has unsaved changes.
fn shown_text(tab: &Tab, text: &Arc<str>, cx: &App) -> Arc<str> {
    if tab.dirty {
        Arc::from(tab.editor.read(cx).value().as_ref())
    } else {
        text.clone()
    }
}

/// The recipes of a justfile, for its ▶ strip; none for other files.
fn recipes_of(uri: &DocUri, text: &str) -> Vec<justfile::Recipe> {
    match uri {
        DocUri::File(path) if justfile::is_justfile(path) => justfile::recipes(text),
        _ => Vec::new(),
    }
}

/// Selects `reveal` in the editor, converting line and protocol positions with the snapshot text.
/// The editor clips the range to its text and to character boundaries.
fn apply_reveal(editor: &Entity<EditorState>, text: &str, reveal: &Reveal, cx: &mut App) {
    let range = match reveal {
        Reveal::Bytes(r) => r.clone(),
        Reveal::Line(line) => {
            let start = LineIndex::new(text).line_start(*line);
            start..start
        }
        Reveal::Lsp(r, enc) => {
            let index = LineIndex::new(text);
            index.lsp_offset(text, r.start, *enc)..index.lsp_offset(text, r.end, *enc)
        }
    };
    editor.update(cx, |e, cx| e.set_selected_range(range, cx));
}

/// ⌘B on a declaration: the definition found is in the document `uri` and holds the caret.
fn caret_on_target(uri: &DocUri, text: &str, caret: usize, target: &NavTarget) -> bool {
    if target.uri != *uri {
        return false;
    }
    let index = LineIndex::new(text);
    let start = index.lsp_offset(text, target.range.start, target.encoding);
    let end = index.lsp_offset(text, target.range.end, target.encoding);
    (start..=end).contains(&caret)
}

/// Go to Definition's answer at `caret` leads to a definition: there is one, and it is not the
/// declaration that holds the caret (there Definition shows its references).
fn leads_to_definition(uri: &DocUri, text: &str, caret: usize, result: &NavResult) -> bool {
    match result {
        NavResult::Targets(targets) => match targets.as_slice() {
            [] => false,
            [one] => !caret_on_target(uri, text, caret, one),
            _ => true,
        },
        NavResult::Unavailable(_) => false,
    }
}

/// Go to File lists at most this many recent files.
const RECENT_FILES: usize = 50;

/// Puts the file that `uri` shows at the front of the recent files (paths from the project folder
/// `root`). Files outside the folder, and other documents, change nothing.
fn touch_recent(recent: &mut Vec<PathBuf>, root: &Path, uri: &DocUri) {
    let DocUri::File(path) = uri else { return };
    let Ok(rel) = path.strip_prefix(root) else {
        return;
    };
    recent.retain(|r| r != rel);
    recent.insert(0, rel.to_path_buf());
    recent.truncate(RECENT_FILES);
}

/// The first and the last line of `selection` in `text`, from 1; `None` for a caret only. A
/// selection that ends at the start of a line does not take that line.
fn selected_lines(text: &str, selection: Range<usize>) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let start = selection.start.min(selection.end).min(bytes.len());
    let end = selection.start.max(selection.end).min(bytes.len());
    if start == end {
        return None;
    }
    let line = |offset: usize| bytes[..offset].iter().filter(|b| **b == b'\n').count() + 1;
    let last = if bytes[end - 1] == b'\n' {
        end - 1
    } else {
        end
    };
    Some((line(start), line(last.max(start))))
}

/// The reference to a file for a terminal or an AI prompt: its path from the project folder (where
/// terminals start), with the selected `lines` (`docs/Foo.md:23-34`; one line: `docs/Foo.md:23`).
/// A file outside the project gets its absolute path.
fn copy_reference(path: &Path, root: &Path, lines: Option<(usize, usize)>) -> String {
    let path = path
        .strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string();
    match lines {
        None => path,
        Some((first, last)) if first == last => format!("{path}:{first}"),
        Some((first, last)) => format!("{path}:{first}-{last}"),
    }
}

/// A Markdown file formatted (Preview) in the editor area. It takes the editor's focus, as a
/// picture does.
fn markdown_view(uri: &DocUri, text: Arc<str>, focus: &FocusHandle) -> AnyElement {
    let mut view = TextView::markdown(ElementId::Name(format!("preview {uri:?}").into()), text);
    // A picture of a file on disk loads from the file's folder. A web picture does not show:
    // RAD has no HTTP client.
    if let DocUri::File(path) = uri {
        let dir = path.parent().unwrap_or(path).to_path_buf();
        view = view.image_source(move |url| match document::local_picture(&dir, url) {
            Some(file) => file.into(),
            None => data_url_picture(url).map_or_else(|| url.clone().into(), ImageSource::Image),
        });
    }
    div()
        .track_focus(focus)
        .flex_1()
        .min_h_0()
        .child(view.scrollable(true).size_full().px_4().py_2())
        .into_any_element()
}

/// The picture inside a `data:` URL. RAD decodes it, because `image_source` replaces the
/// preview's own decoding.
fn data_url_picture(url: &str) -> Option<Arc<Image>> {
    let data = data_url::DataUrl::process(url).ok()?;
    let mime = data.mime_type();
    let format = ImageFormat::from_mime_type(&format!("{}/{}", mime.type_, mime.subtype))?;
    let (bytes, _) = data.decode_to_vec().ok()?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// The value and the preview of a dragged editor tab. `ix` is the tab's place when the drag
/// started, for the mark on the tab under the mouse; a drop finds the tab by `uri`.
#[derive(Clone)]
struct DraggedTab {
    project: ProjectId,
    uri: DocUri,
    ix: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::drag_preview(self.title.clone(), cx)
    }
}

/// The value and the preview of a file or folder dragged from the tree. Out of the window, macOS
/// gets the file itself: Finder copies it, and a terminal pastes its path.
#[derive(Clone)]
struct DraggedFile {
    path: PathBuf,
    is_dir: bool,
}

impl DraggedFile {
    fn payload(&self) -> ExternalDragPayload {
        ExternalDragPayload::Files(FileDragPaths::new([(self.path.clone(), self.is_dir)]))
    }
}

impl Render for DraggedFile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.path.file_name().unwrap_or_default();
        ui::drag_preview(name.to_string_lossy().into_owned(), cx)
    }
}

/// Where a file opens among the tabs.
#[derive(Debug, PartialEq, Eq)]
enum TabPlace {
    /// The tab that already shows the file.
    Shown(usize),
    /// The preview tab, which the file replaces.
    Preview(usize),
    /// A new tab at the end.
    New,
}

/// Where `uri` opens among `tabs` (each tab's file and preview flag, in order). With `preview`
/// (a single click in the tree) it replaces the file of the preview tab.
fn tab_place(tabs: &[(&DocUri, bool)], uri: &DocUri, preview: bool) -> TabPlace {
    if let Some(ix) = tabs.iter().position(|(u, _)| *u == uri) {
        return TabPlace::Shown(ix);
    }
    match tabs.iter().position(|(_, p)| *p) {
        Some(ix) if preview => TabPlace::Preview(ix),
        _ => TabPlace::New,
    }
}

/// Moves the tab at `from` to the place of the tab at `to`: after it when it moves right, before
/// it when it moves left. `active` stays on the tab it showed, and a moved preview tab is kept
/// (`preview` gives a tab's flag). False, with no change, when an index is out of range or the two
/// are the same.
fn move_tab<T>(
    tabs: &mut Vec<T>,
    active: &mut Option<usize>,
    from: usize,
    to: usize,
    preview: impl FnOnce(&mut T) -> &mut bool,
) -> bool {
    if from == to || from >= tabs.len() || to >= tabs.len() {
        return false;
    }
    let tab = tabs.remove(from);
    tabs.insert(to, tab);
    *active = active.map(|a| {
        if a == from {
            to
        } else if from < a && a <= to {
            a - 1
        } else if to <= a && a < from {
            a + 1
        } else {
            a
        }
    });
    *preview(&mut tabs[to]) = false;
    true
}

/// The place of the tab at `from` after a drop on the tab at `to`, or after the last tab
/// (`None`), among `count` tabs. The tab shows there, as after a click, also when the drop does
/// not move it. `None` when an index is out of range.
fn drop_place(from: usize, to: Option<usize>, count: usize) -> Option<usize> {
    let to = to.or(count.checked_sub(1))?;
    (from < count && to < count).then_some(to)
}

/// The name on the tab of `uri`, and the icon of a snapshot's side, which the tab shows in
/// brackets after the name.
fn tab_title(uri: &DocUri) -> (String, Option<gpui_kit::assets::IconName>) {
    use document::GitRev;
    use gpui_kit::assets::IconName;
    match uri {
        DocUri::Git { rev, path, .. } => {
            let icon = match rev {
                GitRev::Head => IconName::MapPin,
                GitRev::Base => IconName::GitFork,
                GitRev::Commit => IconName::GitCommitHorizontal,
                GitRev::Parent => IconName::UndoDot,
            };
            (path.file_name(), Some(icon))
        }
        other => (other.file_name(), None),
    }
}

/// The tooltip of the tab of `uri`. A snapshot spells out its side in brackets, and names its
/// worktree.
fn tab_tooltip(uri: &DocUri) -> String {
    use document::GitRev;
    match uri {
        DocUri::File(path) => tilde(path),
        DocUri::Git {
            worktree,
            rev,
            path,
            ..
        } => {
            let side = match rev {
                GitRev::Head => "HEAD, the last commit",
                GitRev::Base => "base, where the branch started",
                GitRev::Commit => "commit",
                GitRev::Parent => "parent commit",
            };
            format!("{} [{side}] in {}", path.display(), tilde(worktree))
        }
        DocUri::Virtual(s) => s.clone(),
    }
}

/// The title and the text of the dialog of Move to Trash.
fn trash_question(name: &str, is_dir: bool) -> (String, &'static str) {
    let text = if is_dir {
        "The folder and everything in it go to the Trash. You can get them back from there."
    } else {
        "You can get it back from the Trash."
    };
    (format!("Move “{name}” to the Trash?"), text)
}

/// The indexes of the tabs of the file `path` or of the files in the folder `path`, from the
/// last to the first. Git snapshots are not files on disk, so their tabs stay.
fn tabs_under(uris: &[&DocUri], path: &Path) -> Vec<usize> {
    uris.iter()
        .enumerate()
        .rev()
        .filter(|(_, uri)| matches!(uri, DocUri::File(f) if f.starts_with(path)))
        .map(|(ix, _)| ix)
        .collect()
}

/// A tab for `uri`, read-only, with an empty editor until its text is loaded.
fn new_tab(uri: &DocUri, preview: bool, window: &mut Window, cx: &mut Context<BrowseView>) -> Tab {
    let language = uri.language();
    let wrap = crate::config::soft_wrap(cx);
    let editor = cx.new(|cx| {
        EditorState::new(window, cx)
            .language(language)
            .line_number(true)
            .searchable(true)
            .soft_wrap(wrap)
    });
    let hex_colors = editor.update(cx, |e, cx| {
        e.set_readonly(true, cx);
        EditorColors::new(e, cx)
    });
    let sub = cx.subscribe_in(&editor, window, |this, editor, ev, window, cx| {
        match ev {
            InputEvent::Change => {
                this.text_changed(editor, cx);
                // A change without the focus, such as a replace from the find bar, gets no Blur.
                if !editor.read(cx).focus_handle(cx).is_focused(window) {
                    this.save_tab(editor, true, window, cx);
                }
            }
            // Unsaved text lasts only while the editor has focus. It loses focus also when another
            // tab, view or app comes to the front.
            InputEvent::Blur => {
                this.save_tab(editor, true, window, cx);
            }
            _ => {}
        }
        cx.notify()
    });
    let observe = matches!(uri, DocUri::File(path) if justfile::is_justfile(path))
        .then(|| cx.observe(&editor, |_, _, cx| cx.notify()));
    Tab {
        uri: uri.clone(),
        editor,
        hex_colors,
        shown_revision: 0,
        pending: None,
        pending_scroll: None,
        source: !matches!(uri, DocUri::File(path) if document::is_svg(path)),
        editing: false,
        dirty: false,
        loaded: None,
        preview,
        zoom: Zoom::Fit,
        recipes: Vec::new(),
        run_marks: Rc::default(),
        _sub: sub,
        _observe: observe,
    }
}

/// Whether opening at `reveal` points into the text (a search match, a line, a definition), so an
/// SVG opens as its source. Back and Forward bring an empty selection, which does not.
fn reveals_text(reveal: &Reveal) -> bool {
    match reveal {
        Reveal::Bytes(range) => !range.is_empty(),
        Reveal::Line(_) | Reveal::Lsp(..) => true,
    }
}

/// The height of a result row (Find References, Definition): a list row, higher when a line of
/// the code font needs more room.
fn result_row_height(code_font_size: Pixels) -> Pixels {
    px((f32::from(code_font_size) * 1.5)
        .ceil()
        .max(ui::LIST_ROW_HEIGHT))
}

/// The place of the `active` tab among the saved tabs; `None` when it is not saved.
fn saved_active<T>(tabs: &[Option<T>], active: Option<usize>) -> Option<usize> {
    let active = active.filter(|&a| tabs.get(a).is_some_and(Option::is_some))?;
    Some(tabs[..active].iter().filter(|t| t.is_some()).count())
}

/// The documents of a closed project that no remaining tab shows, each once.
fn released_uris(closed: &[DocUri], still_shown: &[DocUri]) -> Vec<DocUri> {
    let mut released: Vec<DocUri> = Vec::new();
    for uri in closed {
        if !still_shown.contains(uri) && !released.contains(uri) {
            released.push(uri.clone());
        }
    }
    released
}

/// Makes `button` a Locate button: it shows the file of the active tab in the file tree.
fn locate_button(button: Button, cx: &Context<BrowseView>) -> Button {
    button
        .icon(Icon::new(gpui_kit::assets::IconName::Crosshair))
        .tooltip("Locate in the project tree")
        .on_click(cx.listener(|this, _, _, cx| this.locate_active(cx)))
}

/// `path` relative to `root`; another path in full, with `~` for the home folder.
fn path_label(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.display().to_string(),
        Err(_) => tilde(path),
    }
}

/// New File… and New Folder… of the file tree's menus, for `folder`.
fn new_entry_items(menu: PopupMenu, folder: &Path) -> PopupMenu {
    let new_file = Box::new(NewFile {
        folder: folder.to_path_buf(),
    });
    let new_folder = Box::new(NewFolder {
        folder: folder.to_path_buf(),
    });
    menu.menu("New File…", new_file)
        .menu("New Folder…", new_folder)
}

/// The chevron and the icon at the start of a file tree row. `dark`: the theme is dark.
fn tree_row_icons(
    row: &tree::Row,
    dark: bool,
) -> (Option<gpui_kit::assets::IconName>, Option<RowIcon>) {
    use gpui_kit::assets::IconName::{ChevronDown, ChevronRight, File, Folder};
    if row.note.is_some() {
        (None, None)
    } else if !row.entry.is_dir {
        let icon = file_icons::file_icon(&row.entry.name, dark);
        (None, Some(icon.map_or(RowIcon::Kit(File), RowIcon::Asset)))
    } else {
        let chevron = if row.expanded {
            ChevronDown
        } else {
            ChevronRight
        };
        let folder = crate::app::assets::rad_icon("folder", dark);
        (
            Some(chevron),
            Some(folder.map_or(RowIcon::Kit(Folder), RowIcon::Asset)),
        )
    }
}

/// The icon of a file tree row: a kit icon, or an SVG file of RAD's assets in its own colors.
#[derive(Clone, Debug, PartialEq)]
enum RowIcon {
    Kit(gpui_kit::assets::IconName),
    Asset(SharedString),
}

impl BrowseView {
    fn render_tree(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = self.projects.get(&id) else {
            return div().into_any_element();
        };
        let rows = p.shown_tree().rows();
        let muted = cx.theme().muted_foreground;
        if p.only_changed && rows.is_empty() {
            let note = Label::new("No changed files.").text_xs().text_color(muted);
            return ui::list_line("no-changed-files")
                .child(note)
                .into_any_element();
        }
        let root = p.tree.root.clone();
        let selected = p.shown_tree().selected.clone();
        let dark = cx.theme().mode.is_dark();
        let view = cx.entity().downgrade();
        let danger = cx.theme().danger;
        let colors = crate::config::colors(cx);
        let row_colors = crate::config::row_colors(cx.theme());
        let git: Vec<Option<Hsla>> = rows
            .iter()
            .map(|r| {
                p.git.get(&r.entry.path).map(|s| match s {
                    tree::GitState::New => colors.git_new,
                    tree::GitState::Modified => colors.git_modified,
                    tree::GitState::Conflict => colors.git_conflict,
                })
            })
            .collect();
        let area_root = root.clone();
        let list = uniform_list("file-tree", rows.len(), move |range, _, cx| {
            range
                .map(|ix| {
                    let row = rows[ix].clone();
                    let view = view.clone();
                    let path = row.entry.path.clone();
                    let is_dir = row.entry.is_dir;
                    let is_selected = selected.as_ref() == Some(&path);
                    let (chevron, icon) = tree_row_icons(&row, dark);
                    let menu_path = row.target.clone();
                    let dragged = DraggedFile {
                        path: row.target.clone(),
                        is_dir,
                    };
                    let el = ui::list_row(("tree-row", ix), is_selected, row_colors, cx)
                        .test_support()
                        .pl(ui::indent(row.depth))
                        // Rows without a chevron keep its space, so icons and names line up.
                        .child(div().flex_none().size_3().when_some(chevron, |d, c| {
                            d.child(Icon::new(c).xsmall().text_color(muted))
                        }))
                        .when_some(icon, |d, i| match i {
                            RowIcon::Kit(name) => d.child(Icon::new(name).xsmall()),
                            RowIcon::Asset(path) => d.child(img(path).flex_none().size_3()),
                        })
                        .child(match &row.note {
                            Some(n) => Label::new(n.clone())
                                .text_xs()
                                .text_color(if n.starts_with("Cannot") {
                                    danger
                                } else {
                                    muted
                                })
                                .into_any_element(),
                            None => Label::new(row.entry.name.clone())
                                .text_sm()
                                .truncate()
                                .when_some(git[ix], |l, c| l.text_color(c))
                                .into_any_element(),
                        })
                        .when(row.note.is_none(), |d| {
                            d.on_click(move |ev: &ClickEvent, window, cx| {
                                let path = path.clone();
                                let _ = view.update(cx, |this, cx| {
                                    let Some(id) = this.selected(cx) else { return };
                                    if is_dir {
                                        if let Some(p) = this.projects.get_mut(&id) {
                                            let tree = p.shown_tree_mut();
                                            tree.toggle(&path);
                                            tree.selected = Some(path);
                                        }
                                        this.load_tree_dirs(cx);
                                        this.save_ui(cx);
                                        cx.notify();
                                    } else if ev.click_count() == 1 {
                                        this.open_preview(id, DocUri::File(path), window, cx);
                                    } else {
                                        this.keep_file(id, DocUri::File(path), window, cx);
                                    }
                                });
                            })
                            .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                            .external_drag_payload(|d: &DraggedFile, _, _| Some(d.payload()))
                        });
                    if row.note.is_some() {
                        return el.into_any_element();
                    }
                    let copied = copy_reference(&menu_path, &root, None);
                    // New File…, New Folder… and Open in Terminal of a file are for its folder.
                    let folder = match menu_path.parent() {
                        Some(parent) if !is_dir => parent.to_path_buf(),
                        _ => menu_path.clone(),
                    };
                    el.context_menu(move |menu, _, _| {
                        let menu = new_entry_items(menu, &folder).separator();
                        crate::app::path_items(menu, &menu_path, copied.clone())
                            .when(!is_dir, |menu| {
                                let path = menu_path.clone();
                                menu.menu(
                                    "Open with Default App",
                                    Box::new(OpenWithDefaultApp { path }),
                                )
                            })
                            .menu(
                                "Open in Terminal",
                                Box::new(OpenInTerminal {
                                    folder: folder.clone(),
                                }),
                            )
                            .separator()
                            .menu(
                                "Move to Trash",
                                Box::new(MoveToTrash {
                                    path: menu_path.clone(),
                                }),
                            )
                    })
                    .into_any_element()
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(p.shown_scroll())
        .size_full();
        // The empty part below the rows has the items of the project's folder.
        div()
            .id("file-tree-area")
            .size_full()
            .child(list)
            .context_menu(move |menu, _, _| {
                let terminal = Box::new(OpenInTerminal {
                    folder: area_root.clone(),
                });
                new_entry_items(menu, &area_root)
                    .separator()
                    .menu("Open in Terminal", terminal)
            })
            .into_any_element()
    }

    fn render_search(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let Some(s) = self.projects.get(&id).and_then(|p| p.search.as_ref()) else {
            return div().into_any_element();
        };
        let root = self
            .session
            .read(cx)
            .store(cx)
            .project(id)
            .map(|p| p.root.clone())
            .unwrap_or_default();
        let results = s.results.clone();
        let view = cx.entity().downgrade();
        let muted = cx.theme().muted_foreground;
        let rows = crate::config::row_colors(cx.theme());
        v_flex()
            .size_full()
            .gap_1()
            .p_1()
            .child(Input::new(&s.input).small().cleanable(true))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        ui::toggle_button("case", s.case_sensitive)
                            .label("Aa")
                            .tooltip("Match case")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) =
                                    this.projects.get_mut(&id).and_then(|p| p.search.as_mut())
                                {
                                    s.case_sensitive = !s.case_sensitive;
                                }
                                this.run_text_search(id, cx);
                            })),
                    )
                    .child(
                        ui::toggle_button("regex", s.regex)
                            .label(".*")
                            .tooltip("Regular expression")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) =
                                    this.projects.get_mut(&id).and_then(|p| p.search.as_mut())
                                {
                                    s.regex = !s.regex;
                                }
                                this.run_text_search(id, cx);
                            })),
                    )
                    .child(
                        Label::new(s.status.clone())
                            .text_xs()
                            .text_color(muted)
                            .flex_1()
                            .truncate(),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    uniform_list("search-results", results.len(), move |range, _, cx| {
                        range
                            .map(|ix| {
                                let m = results[ix].clone();
                                let rel = path_label(&m.path, &root);
                                let view = view.clone();
                                ui::two_line_row(("search-row", ix), false, rows, cx)
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                Label::new(format!("{}:{}", rel, m.line + 1))
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .truncate(),
                                            )
                                            .child(
                                                Label::new(m.line_text.trim().to_string())
                                                    .text_sm()
                                                    .truncate(),
                                            ),
                                    )
                                    .on_click(move |_, window, cx| {
                                        let m = m.clone();
                                        let _ = view.update(cx, |this, cx| {
                                            if let Some(id) = this.selected(cx) {
                                                this.open_location(
                                                    id,
                                                    DocUri::File(m.path.clone()),
                                                    Some(Reveal::Bytes(m.offset..m.offset + m.len)),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        });
                                    })
                            })
                            .collect::<Vec<_>>()
                    })
                    .size_full(),
                ),
            )
            .into_any_element()
    }

    fn render_left(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let mode = self
            .projects
            .get(&id)
            .map(|p| p.left)
            .unwrap_or(LeftMode::Files);
        let searching = mode == LeftMode::Search;
        // No right border: the divider next to it draws that line.
        v_flex()
            .size_full()
            .when(searching, |v| {
                v.key_context(FIND_IN_PROJECT_CONTEXT).child(
                    ui::panel_title("Find in Project", cx).child(
                        ui::close_button("close-search")
                            .tooltip("Back to Files (Esc)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_find_in_project(window, cx)
                            })),
                    ),
                )
            })
            .child(div().flex_1().min_h_0().child(match mode {
                LeftMode::Files => self.render_tree(id, cx),
                LeftMode::Search => self.render_search(id, cx),
            }))
            .into_any_element()
    }

    fn render_tabs(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = self.projects.get(&id) else {
            return div().into_any_element();
        };
        let mut bar = ui::tab_bar(cx)
            .id("tabs")
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        let count = p.tabs.len();
        for (ix, tab) in p.tabs.iter().enumerate() {
            let active = p.active == Some(ix);
            let missing = matches!(
                self.docs.get(&tab.uri).map(|d| &d.content),
                Some(Content::Missing)
            );
            let (title, icon) = tab_title(&tab.uri);
            let tooltip = tab_tooltip(&tab.uri);
            let dragged = DraggedTab {
                project: id,
                uri: tab.uri.clone(),
                ix,
                title: title.clone().into(),
            };
            let view = cx.entity().downgrade();
            let menu = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
                let _ = view.update(cx, |this, cx| {
                    this.tab_menu_open = true;
                    cx.notify();
                });
                let closed = view.clone();
                cx.subscribe_self(move |_, _: &DismissEvent, cx| {
                    let _ = closed.update(cx, |this, cx| {
                        this.tab_menu_open = false;
                        cx.notify();
                    });
                })
                .detach();
                type Close =
                    fn(&mut BrowseView, ProjectId, usize, &mut Window, &mut Context<BrowseView>);
                let item = |label: &'static str, close: Close| {
                    let view = view.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| close(this, id, ix, window, cx));
                    })
                };
                menu.item(item("Close Tab", |this, id, ix, window, cx| {
                    this.request_close_tab(id, ix, window, cx)
                }))
                .item(
                    item("Close Other Tabs", |this, id, ix, window, cx| {
                        this.close_tabs(id, Some(ix), window, cx)
                    })
                    .disabled(count == 1),
                )
                .item(item("Close All Tabs", |this, id, _, window, cx| {
                    this.close_tabs(id, None, window, cx)
                }))
            };
            bar = bar.child(
                ui::tab(("tab", ix), active, cx)
                    .test_support()
                    .when(!self.tab_menu_open, |t| {
                        t.tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tooltip.clone())
                                .build(window, cx)
                        })
                    })
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        this.activate_tab(id, ix, window, cx);
                        if ev.click_count() >= 2 {
                            this.keep_tab(id, ix, cx);
                        }
                    }))
                    // A drop puts the dragged tab in this tab's place.
                    .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<DraggedTab>(move |s, d, _, cx| ui::drop_mark(s, ix.cmp(&d.ix), cx))
                    .on_drop(cx.listener(move |this, d: &DraggedTab, window, cx| {
                        cx.stop_propagation();
                        this.drop_tab(id, d, Some(ix), window, cx)
                    }))
                    .child(
                        ui::tab_label(title, active, cx)
                            // Edit mode (⌘E).
                            .when(tab.editing, |l| l.font_bold())
                            .when(tab.preview, |l| l.italic())
                            .when(missing, |l| l.line_through()),
                    )
                    // A snapshot's side, in brackets.
                    .when_some(icon, |d, icon| {
                        let muted = cx.theme().muted_foreground;
                        d.child(
                            h_flex()
                                .child(ui::tab_label("[", active, cx))
                                .child(
                                    Icon::new(icon)
                                        .xsmall()
                                        .when(!active, |i| i.text_color(muted)),
                                )
                                .child(ui::tab_label("]", active, cx)),
                        )
                    })
                    // Unsaved changes.
                    .when(tab.dirty, |d| d.child(Label::new("●").text_xs()))
                    .child(ui::close_button(("close-tab", ix)).on_click(cx.listener(
                        move |this, _, window, cx| {
                            // The tab under the button must not take the click too: it
                            // would select the closed tab's place.
                            cx.stop_propagation();
                            this.request_close_tab(id, ix, window, cx)
                        },
                    )))
                    .context_menu(menu),
            );
        }
        // A drop on the empty part of the bar moves the tab to the end.
        bar.child(
            div()
                .id("tabs-end")
                .flex_grow_1()
                .min_w(px(24.))
                .h_full()
                .drag_over::<DraggedTab>(move |s, d, _, cx| {
                    if d.ix + 1 < count {
                        s.bg(cx.theme().drop_target)
                    } else {
                        s
                    }
                })
                .on_drop(cx.listener(move |this, d: &DraggedTab, window, cx| {
                    cx.stop_propagation();
                    this.drop_tab(id, d, None, window, cx)
                })),
        )
        .into_any_element()
    }

    /// Whether `tab` of the project `id` has a reference (see [`Self::tab_reference`]), without
    /// making it.
    fn has_reference(&self, id: ProjectId, tab: &Tab, cx: &App) -> bool {
        let content = self.docs.get(&tab.uri).map(|d| &d.content);
        document::has_reference(&tab.uri, content, self.outside_project(id, &tab.uri, cx))
    }

    /// The file of `tab` and its selected lines (see [`selected_lines`]). Only files on disk in
    /// the project have them.
    fn tab_lines<'a>(
        &self,
        project: ProjectId,
        tab: &'a Tab,
        cx: &App,
    ) -> Option<(&'a Path, Option<(usize, usize)>)> {
        let DocUri::File(path) = &tab.uri else {
            return None;
        };
        if self.outside_project(project, &tab.uri, cx) {
            return None;
        }
        let content = &self.docs.get(&tab.uri)?.content;
        if matches!(content, Content::Image { .. }) {
            return Some((path, None));
        }
        let selection = tab.editor.read(cx).selected_range();
        let text = shown_text(tab, content.text()?, cx);
        Some((path, selected_lines(&text, selection)))
    }

    /// The reference to the file of `tab` and its selected lines (see [`copy_reference`]).
    fn tab_reference(&self, project: ProjectId, tab: &Tab, cx: &App) -> Option<String> {
        let (path, lines) = self.tab_lines(project, tab, cx)?;
        let root = &self.session.read(cx).store(cx).project(project)?.root;
        Some(copy_reference(path, root, lines))
    }

    /// Edit → Copy Path (⌥⌘C): copies the reference of the active tab.
    fn copy_active_reference(&mut self, cx: &mut Context<Self>) {
        if let Some(reference) = self
            .selected(cx)
            .and_then(|id| Some((id, self.projects.get(&id)?)))
            .and_then(|(id, p)| self.tab_reference(id, p.tabs.get(p.active?)?, cx))
        {
            cx.write_to_clipboard(ClipboardItem::new_string(reference));
        }
    }

    /// Edit → Copy GitHub Link: copies the GitHub link of the active tab's file in the last commit,
    /// with the selected lines (see [`github_link`]).
    fn copy_github_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.selected(cx).zip(self.active_tab(cx));
        let Some((path, lines)) = active.and_then(|(id, tab)| self.tab_lines(id, tab, cx)) else {
            return;
        };
        let path = path.to_path_buf();
        cx.spawn_in(window, async move |_, cx: &mut AsyncWindowContext| {
            let link = cx
                .background_spawn(async move { github_link(&path, lines) })
                .await;
            let _ = cx.update(|window, cx| match link {
                Ok(link) => cx.write_to_clipboard(ClipboardItem::new_string(link)),
                Err(e) => {
                    let note = format!("Could not copy the GitHub link: {e:#}.");
                    window.push_notification(Notification::error(note), cx);
                }
            });
        })
        .detach();
    }

    fn render_editor(
        &self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(p) = self.projects.get(&id) else {
            return div().into_any_element();
        };
        let Some(tab) = p.active.and_then(|ix| p.tabs.get(ix)) else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_1()
                .child(Label::new("No file open").text_color(cx.theme().muted_foreground))
                .child(
                    Label::new("Choose a file in the tree, or press ⌘K to go to a file.")
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element();
        };
        let entry = self.docs.get(&tab.uri);
        // Unsaved changes stay in view, also when the file is gone.
        let message = entry
            .and_then(|e| e.content.describe())
            .filter(|_| !tab.dirty);
        let default_app = entry
            .and_then(|e| document::default_app_path(&tab.uri, &e.content))
            .map(Path::to_path_buf);
        let disk_changed = tab.dirty && entry.is_some_and(|e| e.revision != tab.shown_revision);
        // A picture or a message stands in for the editor, so it takes the editor's focus: Browse's
        // keys keep working, and ⇧⌘[ ⇧⌘] can leave the tab.
        let focus = tab.editor.read(cx).focus_handle(cx);
        let lossy = matches!(entry.map(|e| &e.content), Some(Content::LossyText { .. }));
        let picture = match (&tab.uri, entry) {
            (DocUri::File(path), Some(e))
                if document::shows_image(&tab.uri, &e.content, tab.source) =>
            {
                Some(path.clone())
            }
            _ => None,
        };
        let svg = matches!(&tab.uri, DocUri::File(path) if document::is_svg(path))
            && entry.is_some_and(|e| e.content.text().is_some());
        let preview =
            !tab.source && entry.is_some_and(|e| document::has_preview(&tab.uri, &e.content));
        // Go to Definition and Find References ask the file's language server.
        let navigable = Backend::for_uri(&tab.uri).is_some();
        let natural = picture
            .as_ref()
            .and_then(|path| picture_size(&PictureSource::File(path.clone()), svg, window, cx));
        let picture_info = natural.and_then(|natural| {
            let bytes = match &entry?.content {
                Content::Image { size, .. } => *size,
                content => content.text().map_or(0, |t| t.len() as u64),
            };
            let pixels = |p: Pixels| f32::from(p).round() as u32;
            Some(document::image_info(
                pixels(natural.width),
                pixels(natural.height),
                bytes,
            ))
        });
        let header = match &tab.uri {
            DocUri::File(path) => match self.session.read(cx).store(cx).project(id) {
                Some(p) => path_label(path, &p.root),
                None => tilde(path),
            },
            DocUri::Git {
                rev,
                path,
                worktree,
                blob,
            } => format!(
                "{} — read-only {} snapshot {} from {}",
                path.display(),
                match rev {
                    document::GitRev::Head => "HEAD",
                    document::GitRev::Base => "merge base",
                    document::GitRev::Commit => "commit",
                    document::GitRev::Parent => "parent commit",
                },
                &blob[..blob.len().min(10)],
                tilde(worktree)
            ),
            DocUri::Virtual(s) => format!(
                "{} — read-only dependency source",
                document::percent_decode(s)
            ),
        };
        let reference = self.tab_reference(id, tab, cx);
        // A justfile gets a ▶ strip before the line numbers.
        let run_target = match &tab.uri {
            DocUri::File(path) if justfile::is_justfile(path) => self
                .session
                .read(cx)
                .store(cx)
                .project(id)
                .map(|project| (project.root.clone(), path.clone())),
            _ => None,
        };
        let locatable = p.tree_file(&tab.uri).is_some();
        let zoom = picture
            .as_ref()
            .map(|path| (tab.zoom, self.picture_fit(path, window, cx)));
        let mut col = v_flex().size_full().child(
            ui::header_line(cx)
                .when(locatable, |h| {
                    h.child(locate_button(ui::line_button("locate"), cx))
                })
                .child(
                    Label::new(header)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .flex_1()
                        .truncate(),
                )
                .when(lossy, |h| {
                    h.child(
                        Label::new("Not valid UTF-8: shown with replacement characters")
                            .text_xs()
                            .text_color(cx.theme().warning),
                    )
                })
                .when(disk_changed, |h| {
                    h.child(
                        Label::new("The file on disk changed. Saving replaces it.")
                            .text_xs()
                            .text_color(cx.theme().warning),
                    )
                })
                .when_some(picture_info, |h, info| {
                    h.child(
                        Label::new(info)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                })
                .when_some(zoom, |h, (zoom, fit)| {
                    let set = cx.listener(move |this, zoom: &Zoom, _, cx| {
                        this.set_picture_zoom(id, *zoom, cx)
                    });
                    h.child(zoom_buttons(
                        "picture-zoom",
                        zoom,
                        fit,
                        move |zoom, window, cx| set(&zoom, window, cx),
                    ))
                })
                .when(svg, |h| {
                    let (label, tooltip) = if tab.source {
                        ("Image", "Show the picture (⇧⌘V)")
                    } else {
                        ("Source", "Show the SVG source (⇧⌘V)")
                    };
                    h.child(
                        ui::line_button("svg-source")
                            .label(label)
                            .tooltip(tooltip)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.toggle_source(id, cx)),
                            ),
                    )
                }),
        );
        if let Some(path) = picture {
            let element = ElementId::Name(format!("picture {}", path.display()).into());
            return col
                .child(
                    div()
                        .track_focus(&focus)
                        .key_context(PICTURE_CONTEXT)
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .child(picture_element(
                            element,
                            PictureSource::File(path),
                            natural,
                            tab.zoom,
                            self.picture_area.clone(),
                            cx,
                        )),
                )
                .into_any_element();
        }
        if preview && let Some(text) = entry.and_then(|e| e.content.text()) {
            return col
                .child(markdown_view(&tab.uri, shown_text(tab, text, cx), &focus))
                .into_any_element();
        }
        col = match message {
            Some(m) => col.child(
                v_flex()
                    .track_focus(&focus)
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(Label::new(m).text_color(cx.theme().muted_foreground))
                    .when_some(default_app, |el, path| {
                        el.child(
                            Button::new("open-default-app")
                                .small()
                                .label("Open with Default App")
                                .on_click(move |_, window, cx| {
                                    window.dispatch_action(
                                        Box::new(OpenWithDefaultApp { path: path.clone() }),
                                        cx,
                                    )
                                }),
                        )
                    }),
            ),
            None => {
                let editing = tab.editing;
                let editor = Editor::new(&tab.editor)
                    .readonly(!editing)
                    .bordered(false)
                    .context_menu({
                        let editor = tab.editor.clone();
                        let can_reference = reference.is_some();
                        move |menu, _, cx| {
                            let nothing_selected = editor.read(cx).selected_range().is_empty();
                            let menu = if editing {
                                menu.menu_with_disabled(
                                    "Cut",
                                    nothing_selected,
                                    Box::new(gpui_kit::component::input::Cut),
                                )
                                .menu("Paste", Box::new(gpui_kit::component::input::Paste))
                                .separator()
                            } else {
                                menu
                            };
                            let menu = menu
                                .menu_with_disabled(
                                    "Copy Path",
                                    !can_reference,
                                    Box::new(CopyReference),
                                )
                                .menu_with_disabled(
                                    "Copy GitHub Link",
                                    !can_reference,
                                    Box::new(CopyGitHubLink),
                                )
                                .separator();
                            let menu = if navigable {
                                menu.menu("Go to Definition", Box::new(GoToDefinition))
                                    .menu("Find References", Box::new(FindReferences))
                                    .separator()
                            } else {
                                menu
                            };
                            menu.menu_with_disabled(
                                "Copy",
                                nothing_selected,
                                Box::new(gpui_kit::component::input::Copy),
                            )
                            .menu(
                                "Select All",
                                Box::new(gpui_kit::component::input::SelectAll),
                            )
                        }
                    })
                    .size_full();
                // A ⌘-click: on mouse down the editor puts the text cursor at the click; on mouse
                // up RAD goes to the definition from there, as ⌘B does.
                let editor = div()
                    .size_full()
                    .when(navigable, |d| {
                        d.capture_any_mouse_up(cx.listener(
                            |this, ev: &MouseUpEvent, window, cx| {
                                this.definition_click(ev, window, cx)
                            },
                        ))
                    })
                    .child(editor);
                let container = div().flex_1().min_h_0();
                col.child(match run_target {
                    Some((root, path)) => container
                        .relative()
                        .pl(RUN_STRIP)
                        .child(editor)
                        .child(run_strip(tab, &root, &path, cx.entity().downgrade(), cx)),
                    None => container.child(editor),
                })
            }
        };
        col.into_any_element()
    }

    /// Find Next (⌘G) and Find Previous (⇧⌘G): the next or the previous match of the search in the
    /// active tab, also while the text has the focus. A closed find bar opens with the last search.
    fn find_again(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab_mut(cx) else {
            return;
        };
        // Find searches the text, so a Markdown preview or an SVG picture shows it.
        tab.source = true;
        let editor = tab.editor.clone();
        editor.update(cx, |e, cx| {
            if !e.search_session().open {
                e.focus(window, cx);
                e.open_search(false, cx);
            }
            if forward {
                e.next_search_match(cx);
            } else {
                e.previous_search_match(cx);
            }
        });
        cx.notify();
    }

    /// Switches the active tab between its text and an SVG's picture or a Markdown preview.
    fn toggle_source(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        if let Some(p) = self.projects.get_mut(&project)
            && let Some(tab) = p.active.and_then(|ix| p.tabs.get_mut(ix))
        {
            tab.source = !tab.source;
            cx.notify();
        }
    }

    /// The bar at the bottom of the editor column, also under the results panel and the outline:
    /// Locate and the language server's state on the left; Edit or View and Copy Path on the
    /// right.
    fn render_bottom_bar(&self, id: ProjectId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.projects.get(&id)?;
        let tab = p.active.and_then(|ix| p.tabs.get(ix))?;
        let locatable = p.tree_file(&tab.uri).is_some();
        let lang = self.language.read(cx).status_for(&tab.uri);
        let reference = self.tab_reference(id, tab, cx);
        let edit = document::edit_button_label(
            tab.editing,
            &tab.uri,
            self.docs.get(&tab.uri).map(|e| &e.content),
            self.outside_project(id, &tab.uri, cx),
        );
        let label = Backend::for_uri(&tab.uri).and_then(|b| language_label(&lang, b.name()));
        let failed = matches!(
            lang,
            LanguageStatus::Failed(_) | LanguageStatus::Unavailable(_)
        );
        Some(
            ui::bottom_bar(cx)
                .when(locatable, |bar| {
                    bar.child(
                        div()
                            .flex_none()
                            .child(locate_button(ui::bar_button("locate-bar"), cx).label("Locate")),
                    )
                    // A line, so "Locate" and the language server's state do not read as one phrase.
                    .when(label.is_some(), |bar| bar.child(ui::bar_divider(cx)))
                })
                .children(
                    label
                        .clone()
                        .map(|(text, message)| render_language_status(&lang, text, message, cx)),
                )
                // A long message shortens itself; Details… keeps its width.
                .when(failed, |bar| {
                    bar.children(label.map(|(text, message)| {
                        div().flex_none().child(language_details(text, message))
                    }))
                })
                .child(div().flex_1())
                .when_some(edit, |bar, edit| {
                    let editing = tab.editing;
                    bar.child(
                        div().flex_none().child(
                            ui::bar_button("toggle-edit")
                                .icon(Icon::new(if editing {
                                    gpui_kit::assets::IconName::BookOpen
                                } else {
                                    gpui_kit::assets::IconName::Pencil
                                }))
                                .label(edit)
                                .tooltip(if editing {
                                    "Save the changes and make this file read-only (⌘E)"
                                } else {
                                    "Edit this file (⌘E)"
                                })
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.toggle_edit(window, cx)),
                                ),
                        ),
                    )
                })
                .when_some(reference, |bar, reference| {
                    bar.child(
                        div().flex_none().child(
                            Clipboard::new("copy-reference")
                                .small()
                                .label("Copy Path")
                                .tooltip(format!(
                                    "Copy {reference}: the path and the selected lines, for a terminal or an AI prompt"
                                ))
                                .value(reference),
                        ),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_outline(&self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let tab = self
            .projects
            .get(&id)
            .and_then(|p| p.active.and_then(|ix| p.tabs.get(ix)));
        let entry = tab.and_then(|t| self.docs.get(&t.uri));
        let mut col = v_flex()
            .size_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(ui::panel_title("Outline", cx));
        // Browse shows the outline only for a file whose language has one.
        let Some(e) = entry else {
            return col.into_any_element();
        };
        let rows = match &e.outline {
            None => {
                let parsing = matches!(e.content, Content::Loading) || e.content.text().is_some();
                let note = if parsing { "Parsing…" } else { "No outline" };
                return col
                    .child(Label::new(note).text_xs().px_2())
                    .into_any_element();
            }
            Some(rows) => rows.clone(),
        };
        if rows.is_empty() {
            col = col.child(Label::new("No declarations found.").text_xs().px_2());
            return col.into_any_element();
        }
        let view = cx.entity().downgrade();
        let row_colors = crate::config::row_colors(cx.theme());
        let muted = cx.theme().muted_foreground;
        col.child(
            div().flex_1().min_h_0().child(
                uniform_list("outline", rows.len(), move |range, _, cx| {
                    range
                        .map(|ix| {
                            let row = &rows[ix];
                            let view = view.clone();
                            let sel = row.selection.clone();
                            ui::list_row(("outline-row", ix), false, row_colors, cx)
                                .pl(ui::indent(row.depth))
                                .when(!row.kind.label().is_empty(), |d| {
                                    d.child(
                                        Label::new(row.kind.label()).text_xs().text_color(muted),
                                    )
                                })
                                .child(Label::new(row.name.clone()).text_sm())
                                .child(
                                    Label::new(row.detail.clone())
                                        .text_xs()
                                        .text_color(muted)
                                        .truncate(),
                                )
                                .on_click(move |_, window, cx| {
                                    let sel = sel.clone();
                                    let _ = view.update(cx, |this, cx| {
                                        this.reveal_in_active(sel, window, cx)
                                    });
                                })
                        })
                        .collect::<Vec<_>>()
                })
                .size_full(),
            ),
        )
        .into_any_element()
    }

    fn render_results(&self, id: ProjectId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.projects.get(&id)?;
        let r = p.results.as_ref()?;
        let root = self
            .session
            .read(cx)
            .store(cx)
            .project(id)
            .map(|p| p.root.clone())
            .unwrap_or_default();
        let mut rows: Vec<(Option<DocUri>, String, Option<NavTarget>)> = Vec::new();
        for (uri, targets) in &r.groups {
            let label = match uri {
                DocUri::File(path) => path_label(path, &root),
                other => other.file_name(),
            };
            let scope = targets
                .first()
                .and_then(|t| t.scope.clone())
                .map(|s| format!("  ·  {s}"))
                .unwrap_or_default();
            rows.push((None, format!("{label}{scope}"), None));
            for t in targets {
                rows.push((
                    Some(uri.clone()),
                    format!(
                        "{:>5}  {}",
                        t.range.start.line + 1,
                        t.snippet.clone().unwrap_or_default().trim()
                    ),
                    Some(t.clone()),
                ));
            }
        }
        let view = cx.entity().downgrade();
        let row_colors = crate::config::row_colors(cx.theme());
        let muted = cx.theme().muted_foreground;
        let mono = cx.theme().mono_font_family.clone();
        let mono_size = cx.theme().mono_font_size;
        let row_height = result_row_height(mono_size);
        Some(
            v_flex()
                .h(px(220.))
                .border_t_1()
                .border_color(cx.theme().border)
                .child(ui::panel_title(&r.title, cx).child(
                    ui::close_button("close-results").on_click(cx.listener(
                        move |this, _, _, cx| {
                            if let Some(p) = this.projects.get_mut(&id) {
                                p.close_results();
                            }
                            cx.notify();
                        },
                    )),
                ))
                .when_some(r.note.clone(), |d, n| {
                    d.child(Label::new(n).text_sm().px_2().py_1())
                })
                .child(
                    div().flex_1().min_h_0().child(
                        uniform_list("results", rows.len(), move |range, _, cx| {
                            range
                                .map(|ix| {
                                    let (uri, text, target) = rows[ix].clone();
                                    let view = view.clone();
                                    let is_header = target.is_none();
                                    // A file's name is not a place to go to.
                                    let row = if is_header {
                                        ui::list_line(("result-row", ix))
                                    } else {
                                        ui::list_row(("result-row", ix), false, row_colors, cx)
                                            .pl_4()
                                    };
                                    row.h(row_height)
                                        .child(
                                            Label::new(text)
                                                .text_xs()
                                                .truncate()
                                                .when(is_header, |l| l.font_semibold())
                                                .when(!is_header, |l| {
                                                    l.font_family(mono.clone())
                                                        .text_size(mono_size)
                                                        .text_color(muted)
                                                }),
                                        )
                                        .when_some(uri.zip(target), |d, (uri, t)| {
                                            d.on_click(move |_, window, cx| {
                                                let (uri, t) = (uri.clone(), t.clone());
                                                let _ = view.update(cx, |this, cx| {
                                                    if let Some(id) = this.selected(cx) {
                                                        this.open_location(
                                                            id,
                                                            uri,
                                                            Some(Reveal::Lsp(t.range, t.encoding)),
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                });
                                            })
                                        })
                                })
                                .collect::<Vec<_>>()
                        })
                        .size_full(),
                    ),
                )
                .into_any_element(),
        )
    }
}

/// The bottom bar's language text: the server and its state, with the whole message on hover.
fn render_language_status(
    status: &LanguageStatus,
    text: String,
    message: String,
    cx: &App,
) -> AnyElement {
    let color = match status {
        LanguageStatus::Ready(_) => cx.theme().success,
        LanguageStatus::Failed(_) => cx.theme().danger,
        LanguageStatus::Unavailable(_) => cx.theme().warning,
        _ => cx.theme().muted_foreground,
    };
    div()
        .id("language-status")
        .min_w_0()
        .child(Label::new(text).text_xs().text_color(color).truncate())
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(message.clone()).build(window, cx)
        })
        .into_any_element()
}

/// Details… next to a failed language server: a popup above it with the whole error, Copy,
/// Settings… and Restart.
fn language_details(title: String, message: String) -> impl IntoElement {
    gpui_kit::component::popover::Popover::new("language-details")
        .anchor(Anchor::BottomLeft)
        .trigger(
            ui::bar_button("language-details-button")
                .icon(Icon::new(IconName::CircleAlert))
                .label("Details…"),
        )
        .content(move |_, _, cx| {
            // Settings… and Restart close the popup first, as a menu item does.
            let popover = cx.entity();
            let command = |id: &'static str,
                           icon: IconName,
                           label: &'static str,
                           action: fn() -> Box<dyn Action>| {
                let popover = popover.clone();
                Button::new(id)
                    .small()
                    .icon(Icon::new(icon))
                    .label(label)
                    .on_click(move |_, window, cx| {
                        popover.update(cx, |p, cx| p.dismiss(window, cx));
                        window.dispatch_action(action(), cx);
                    })
            };
            v_flex()
                .gap_2()
                .max_w(px(560.))
                .child(Label::new(title.clone()).text_sm().font_semibold())
                .child(Label::new(message.clone()).text_sm())
                .child(
                    h_flex()
                        .gap_1()
                        .justify_end()
                        .child(
                            Clipboard::new("copy-language-error")
                                .small()
                                .label("Copy")
                                .value(message.clone()),
                        )
                        .child(command(
                            "language-settings",
                            IconName::Settings,
                            "Settings…",
                            || Box::new(crate::app::OpenLanguageSettings),
                        ))
                        .child(command(
                            "language-restart",
                            IconName::RotateCw,
                            "Restart",
                            || Box::new(RestartLanguageServer),
                        )),
                )
        })
}

/// Whether a click in the editor goes to the definition of the name under it: one click of the
/// left button with ⌘ and no other modifier (⌥ and ⇧ clicks add cursors or extend the selection).
fn is_definition_click(button: MouseButton, modifiers: Modifiers, click_count: usize) -> bool {
    button == MouseButton::Left
        && click_count == 1
        && modifiers.platform
        && !(modifiers.alt || modifiers.shift || modifiers.control || modifiers.function)
}

/// The bottom bar's language text, "<server> <state>", and its tooltip, the whole message.
/// While the server starts, the state is its message (an import's progress); once it failed,
/// just "failed": the error is in Details…. `None` for a file without a language server.
fn language_label(status: &LanguageStatus, server: &str) -> Option<(String, String)> {
    let (state, message) = match status {
        LanguageStatus::NotApplicable => return None,
        LanguageStatus::NotStarted => ("idle".to_string(), "Language service: idle".to_string()),
        LanguageStatus::Off => ("off".to_string(), crate::language::SERVER_OFF.to_string()),
        LanguageStatus::Starting(m) => (
            m.strip_prefix(server)
                .map_or(m.as_str(), str::trim_start)
                .to_string(),
            m.clone(),
        ),
        LanguageStatus::Ready(r) => ("ready".to_string(), format!("{r}: ready")),
        LanguageStatus::Failed(e) => ("failed".to_string(), e.clone()),
        LanguageStatus::Unavailable(e) => ("unavailable".to_string(), e.clone()),
    };
    Some((format!("{server} {state}"), message))
}

impl Render for BrowseView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self
            .selected(cx)
            .is_some_and(|id| !self.projects.contains_key(&id))
        {
            self.ensure_project(window, cx);
        }
        self.probe_definition(cx);
        let projects = &self.projects;
        let closed = self.drawn_pictures.extract_if(.., |path| {
            !projects
                .values()
                .flat_map(|p| &p.tabs)
                .any(|tab| matches!(&tab.uri, DocUri::File(p) if *p == *path))
        });
        for path in closed {
            free_picture(&PictureSource::File(path), window, cx);
        }
        let Some(id) = self.selected(cx) else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .key_context(BROWSE_CONTEXT)
                .track_focus(&self.focus)
                .child(
                    Label::new("No open project. Open one in the Projects bar.")
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element();
        };
        let exists = self
            .session
            .read(cx)
            .runtime(id, cx)
            .map(|r| r.exists)
            .unwrap_or(true);
        if !exists {
            let root = self
                .session
                .read(cx)
                .store(cx)
                .project(id)
                .map(|p| tilde(&p.root))
                .unwrap_or_default();
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .key_context(BROWSE_CONTEXT)
                .track_focus(&self.focus)
                .child(
                    Label::new(format!("The project folder is missing: {root}"))
                        .text_color(cx.theme().danger),
                )
                .child(Label::new("Restore the folder, or remove the project from RAD.").text_sm())
                .into_any_element();
        }
        // Here, so the row is counted in the rows that this frame draws.
        if let Some(p) = self.projects.get_mut(&id) {
            p.scroll_to_located();
        }
        let can_copy_reference =
            (self.active_tab(cx)).is_some_and(|t| self.has_reference(id, t, cx));
        let can_locate = self.active_tree_file(id).is_some();
        let shows_picture = self.active_picture(id).is_some();
        let ui = self.session.read(cx).ui(cx);
        let (file_panel_width, outline_width) = (ui.file_panel_width, ui.outline_width);
        let available = view_width(
            f32::from(window.viewport_size().width),
            ui.sidebar_visible,
            ui.sidebar_width,
        );
        // Outline and Preview show only for a file that has them.
        let active = self.active_tab(cx);
        let has_outline = active.is_some_and(|t| outline::supports(t.uri.language()));
        let markdown = active.is_some_and(|t| {
            self.docs
                .get(&t.uri)
                .is_some_and(|e| document::has_preview(&t.uri, &e.content))
        });
        let preview = markdown && active.is_some_and(|t| !t.source);
        // Definition and References ask the file's language server.
        let navigable = active.is_some_and(|t| Backend::for_uri(&t.uri).is_some());
        let open_results = self
            .projects
            .get(&id)
            .and_then(|p| p.results.as_ref())
            .map(|r| r.kind);
        let other_view = active.is_some_and(|t| {
            self.docs
                .get(&t.uri)
                .is_some_and(|e| document::has_other_view(&t.uri, &e.content))
        });
        let show_outline = has_outline
            && self
                .projects
                .get(&id)
                .map(|p| p.show_outline)
                .unwrap_or(true);
        // In a narrow window the file tree and the outline give up width, so the editor keeps
        // room.
        let mut sides = vec![(file_panel_width, 160.)];
        if show_outline {
            sides.push((outline_width, 140.));
        }
        let searching = self
            .projects
            .get(&id)
            .is_some_and(|p| p.left == LeftMode::Search);
        let only_changed = (self.projects.get(&id)).is_some_and(ProjectBrowse::shows_only_changed);
        let in_git = self.session.read(cx).worktree(id, cx).is_some();
        let fits = fit_sides(available, &sides);
        let (files_fit, outline_fit) = (fits[0], fits.get(1).copied());
        let state = self.panels.state(&fits[..1], cx);
        let outline_state = self.outline_panels.state(&fits[1..], cx);
        // `render_editor` draws the active tab's picture.
        if let Some(path) = self.active_picture(id).map(|(_, path)| path.to_path_buf())
            && !self.drawn_pictures.contains(&path)
        {
            self.drawn_pictures.push(path);
        }
        if let Some(p) = self.projects.get(&id)
            && let Some(ix) = p.active
            && let Some(tab) = p.tabs.get(ix)
            && scroll_to_shown(
                &mut self.scrolled_to,
                (id, tab.uri.clone()),
                window.viewport_size().width,
            )
        {
            self.tab_scroll.scroll_to_item(ix);
        }
        let center = v_flex()
            .size_full()
            .min_w_0()
            .child(self.render_tabs(id, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_editor(id, window, cx)),
            )
            .children(self.render_results(id, cx));
        // A drag saves the widths both side panels have after it, also in a narrow window:
        // saving only the dragged one would fit the other again and move it.
        let editor_and_outline = match outline_fit {
            Some(fit) => {
                let session = self.session.clone();
                h_resizable("browse-outline-layout")
                    .with_state(&outline_state)
                    .on_resize(move |state, _, cx| {
                        let sizes = state.read(cx).sizes().clone();
                        session.update(cx, |s, cx| {
                            s.update_ui(cx, |ui| {
                                ui.file_panel_width = files_fit.width;
                                if let Some(w) = sizes.get(1) {
                                    ui.outline_width = f32::from(*w);
                                }
                            })
                        });
                    })
                    .child(resizable_panel().child(center))
                    .child(
                        resizable_panel()
                            .size(px(outline_width))
                            .size_range(fit.range(140.0..520.0))
                            .fixed()
                            .child(ui::side_panel(cx).child(self.render_outline(id, cx))),
                    )
                    .into_any_element()
            }
            None => center.into_any_element(),
        };
        let session = self.session.clone();
        let layout = h_resizable("browse-layout")
            .with_state(&state)
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                session.update(cx, |s, cx| {
                    s.update_ui(cx, |ui| {
                        if let Some(w) = sizes.first() {
                            ui.file_panel_width = f32::from(*w);
                        }
                        if let Some(fit) = outline_fit {
                            ui.outline_width = fit.width;
                        }
                    })
                });
            })
            .child(
                resizable_panel()
                    .size(px(file_panel_width))
                    .size_range(files_fit.range(160.0..600.0))
                    .fixed()
                    .child(ui::side_panel(cx).child(self.render_left(id, cx))),
            )
            // The outline ends above the bottom bar, which runs under the editor and the outline.
            .child(
                resizable_panel().child(
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .child(div().flex_1().min_h_0().child(editor_and_outline))
                        .children(self.render_bottom_bar(id, cx)),
                ),
            );
        let top_row = ui::top_row(cx)
            .child(self.render_show(cx))
            .child(
                ui::toggle_button("only-changed-files", only_changed)
                    .icon(Icon::new(gpui_kit::assets::IconName::FileDiff))
                    .tooltip("Show only the changed files")
                    .disabled(!in_git)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_only_changed(window, cx)),
                    ),
            )
            .child(
                ui::line_button("go-to-file")
                    .icon(IconName::Search)
                    .label("Go to File…")
                    .tooltip("Go to File (⌘K)")
                    .on_click(cx.listener(|this, _, window, cx| this.quick_open(window, cx))),
            )
            .child(
                ui::toggle_button("find-in-project", searching)
                    .icon(Icon::new(gpui_kit::assets::IconName::TextSearch))
                    .label("Find in Project…")
                    .tooltip("Find in Project (⌘⇧F)")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_find_in_project(window, cx)),
                    ),
            )
            .child(div().flex_1())
            .when(markdown, |row| {
                row.child(
                    ui::toggle_button("browse-preview", preview)
                        .icon(IconName::Eye)
                        .label("Preview")
                        .tooltip(if preview {
                            "Show the Markdown source (⇧⌘V)"
                        } else {
                            "Show the formatted Markdown (⇧⌘V)"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_source(id, cx))),
                )
            })
            // Definition and References open and close the results panel, as Outline does its own.
            .when(navigable, |row| {
                let definitions = open_results == Some(NavKind::Definitions);
                let references = open_results == Some(NavKind::References);
                // Only where it leads to a definition; while its panel is open, also to close it.
                row.when(definitions || self.definition.leads, |row| {
                    row.child(
                        ui::toggle_button("definition", definitions)
                            .icon(Icon::new(gpui_kit::assets::IconName::LocateFixed))
                            .label("Definition")
                            .tooltip("Go to Definition (⌘B)")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.click_nav(NavKind::Definitions, w, cx)
                            })),
                    )
                })
                .child(
                    ui::toggle_button("references", references)
                        .icon(Icon::new(gpui_kit::assets::IconName::Waypoints))
                        .label("References")
                        .tooltip("Find References (⌘U)")
                        .on_click(
                            cx.listener(|this, _, w, cx| {
                                this.click_nav(NavKind::References, w, cx)
                            }),
                        ),
                )
            })
            .when(has_outline, |row| {
                row.child(
                    ui::toggle_button("browse-outline", show_outline)
                        .icon(Icon::new(gpui_kit::assets::IconName::ListTree))
                        .label("Outline")
                        .tooltip("Show the file's outline (⌘O)")
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_outline(cx))),
                )
            });
        v_flex()
            .size_full()
            .key_context(BROWSE_CONTEXT)
            .track_focus(&self.focus)
            // Only a tab that has a reference handles it, so Edit → Copy Path is off on
            // dependency sources, files outside the project and Git snapshots.
            .when(can_copy_reference, |d| {
                d.on_action(
                    cx.listener(|this, _: &CopyReference, _, cx| this.copy_active_reference(cx)),
                )
                .on_action(cx.listener(|this, _: &CopyGitHubLink, window, cx| {
                    this.copy_github_link(window, cx)
                }))
            })
            // Only a file of the project has a row in the tree; for others the menu item is grey.
            .when(can_locate, |d| {
                d.on_action(cx.listener(|this, _: &LocateInTree, _, cx| this.locate_active(cx)))
            })
            .when(shows_picture, |d| {
                d.on_action(cx.listener(|this, _: &ZoomInPicture, window, cx| {
                    this.zoom_picture(Zoom::zoom_in, window, cx)
                }))
                .on_action(cx.listener(|this, _: &ZoomOutPicture, window, cx| {
                    this.zoom_picture(Zoom::zoom_out, window, cx)
                }))
                .on_action(cx.listener(|this, _: &FitPicture, window, cx| {
                    this.zoom_picture(|_, _| Some(Zoom::Fit), window, cx)
                }))
            })
            .on_action(cx.listener(|this, _: &GoToDefinition, window, cx| {
                this.request_nav(NavKind::Definitions, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &FindNext, window, cx| this.find_again(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FindPrevious, window, cx| {
                    this.find_again(false, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &FindInFile, window, cx| {
                    this.open_find_bar(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ReplaceInFile, window, cx| {
                this.open_find_bar(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FindReferences, window, cx| {
                this.request_nav(NavKind::References, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseFindInProject, window, cx| {
                this.close_find_in_project(window, cx)
            }))
            // Without Git, View → Toggle Only Changed Files is off.
            .when(in_git, |d| {
                d.on_action(cx.listener(|this, _: &ToggleOnlyChangedFiles, window, cx| {
                    this.toggle_only_changed(window, cx)
                }))
            })
            // Only a file that has an outline handles it, so View → Toggle Outline is off for
            // the others.
            .when(has_outline, |d| {
                d.on_action(cx.listener(|this, _: &ToggleOutline, _, cx| this.toggle_outline(cx)))
            })
            // The same for Toggle Preview: a Markdown preview or an SVG picture.
            .when(other_view, |d| {
                d.on_action(cx.listener(|this, _: &TogglePreview, _, cx| {
                    if let Some(id) = this.selected(cx) {
                        this.toggle_source(id, cx);
                    }
                }))
            })
            .on_action(
                cx.listener(|this, _: &ToggleEditMode, window, cx| this.toggle_edit(window, cx)),
            )
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| this.save_active(window, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.step_tab(false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step_tab(true, window, cx)))
            .on_action(cx.listener(|this, _: &MoveTabLeft, _, cx| this.move_active_tab(false, cx)))
            .on_action(cx.listener(|this, _: &MoveTabRight, _, cx| this.move_active_tab(true, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousFile, window, cx| this.step_file(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NextFile, window, cx| this.step_file(true, window, cx)),
            )
            .on_action(cx.listener(|this, a: &MoveToTrash, window, cx| {
                this.ask_move_to_trash(a.path.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, a: &NewFile, window, cx| {
                this.ask_new_entry(a.folder.clone(), false, window, cx)
            }))
            .on_action(cx.listener(|this, a: &NewFolder, window, cx| {
                this.ask_new_entry(a.folder.clone(), true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &GoToLine, window, cx| this.go_to_line(window, cx)))
            .on_action(cx.listener(move |this, _: &RestartLanguageServer, _, cx| {
                this.language
                    .update(cx, |l, cx| l.restart_for_project(id, cx));
            }))
            .on_action(cx.listener(move |this, _: &ReimportProject, _, cx| {
                this.language
                    .update(cx, |l, cx| l.reimport_for_project(id, cx));
            }))
            .on_action(cx.listener(move |this, _: &ShowLanguageLog, window, cx| {
                let log = this.language.read(cx).log_path();
                window.push_notification(
                    Notification::success(format!("Language server logs: {}", tilde(&log))),
                    cx,
                );
                cx.open_url(&format!("file://{}", log.display()));
            }))
            .child(top_row)
            .child(div().flex_1().min_h_0().child(layout))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::tree::{Entry, FileTree, GitState, Row, changed_dirs, list_dir};
    use super::{
        DocUri, DraggedFile, LeftMode, NavKind, NavReplyAction, ProjectBrowse, RECENT_FILES,
        ResultsPanel, Reveal, RowIcon, TabPlace, caret_on_target, copy_reference, data_url_picture,
        drop_place, is_definition_click, language_label, leads_to_definition, move_tab,
        nav_reply_action, released_uris, result_row_height, reveals_text, saved_active,
        selected_lines, tab_place, tab_title, tab_tooltip, tabs_under, touch_recent,
        trash_question, tree_row_icons,
    };
    use crate::config::TreeOptions;
    use crate::language::position::PositionEncoding;
    use crate::language::{LanguageStatus, NavResult, NavTarget};
    use gpui_kit::assets::IconName::{
        ChevronDown, ChevronRight, File, GitCommitHorizontal, GitFork, MapPin, UndoDot,
    };
    use gpui_kit::{ExternalDragPayload, FileDragPaths, Modifiers, MouseButton, px};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_file_dragged_out_of_the_window_is_the_file_itself() {
        let folder = PathBuf::from("/Users/me/src");
        let dragged = DraggedFile {
            path: folder.clone(),
            is_dir: true,
        };
        assert_eq!(
            dragged.payload(),
            ExternalDragPayload::Files(FileDragPaths::new([(folder, true)]))
        );
    }

    #[test]
    fn a_definition_at_the_caret_means_the_caret_is_on_the_declaration() {
        let text = "class A {\n  void run() {}\n}\n";
        let here = DocUri::File(PathBuf::from("/p/A.java"));
        let target = |uri: &DocUri| NavTarget {
            uri: uri.clone(),
            range: lsp_types::Range::new(
                lsp_types::Position::new(1, 7),
                lsp_types::Position::new(1, 10),
            ),
            encoding: PositionEncoding::Utf16,
            snippet: None,
            scope: None,
        };
        let run = text.find("run").unwrap();
        assert!(caret_on_target(&here, text, run, &target(&here)));
        assert!(caret_on_target(&here, text, run + 3, &target(&here)));
        assert!(!caret_on_target(&here, text, 0, &target(&here)));
        let other = DocUri::File(PathBuf::from("/p/B.java"));
        assert!(!caret_on_target(&here, text, run, &target(&other)));
    }

    #[test]
    fn definition_leads_somewhere_only_from_a_name_that_is_not_its_declaration() {
        let text = "class A {\n  void run() {}\n}\n";
        let here = DocUri::File(PathBuf::from("/p/A.java"));
        let other = DocUri::File(PathBuf::from("/p/B.java"));
        let target = |uri: &DocUri| NavTarget {
            uri: uri.clone(),
            range: lsp_types::Range::new(
                lsp_types::Position::new(1, 7),
                lsp_types::Position::new(1, 10),
            ),
            encoding: PositionEncoding::Utf16,
            snippet: None,
            scope: None,
        };
        let run = text.find("run").unwrap();
        let leads = |caret, result: NavResult| leads_to_definition(&here, text, caret, &result);
        assert!(!leads(run, NavResult::Targets(vec![target(&here)])));
        assert!(leads(0, NavResult::Targets(vec![target(&here)])));
        assert!(leads(run, NavResult::Targets(vec![target(&other)])));
        assert!(leads(
            run,
            NavResult::Targets(vec![target(&here), target(&other)])
        ));
        assert!(!leads(run, NavResult::Targets(Vec::new())));
        assert!(!leads(run, NavResult::Unavailable("starting".into())));
    }

    /// A project with an unchanged `a.txt`, and the changed files `b.txt`, `src/c.rs` and
    /// `.ci/x.yml`. Its file tree hides the names that start with a dot.
    fn project_with_changes() -> (tempfile::TempDir, ProjectBrowse) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mut states = HashMap::new();
        for file in ["a.txt", "b.txt", "src/c.rs", ".ci/x.yml"] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            if file != "a.txt" {
                states.insert(path, GitState::Modified);
            }
        }
        let options = TreeOptions {
            show_hidden_files: false,
            ..TreeOptions::default()
        };
        let mut p = ProjectBrowse::new(FileTree::new(root.clone(), [], options));
        p.tree.finish_loading(root.clone(), list_dir(&root));
        p.changed.set_changed(changed_dirs(&root, &states));
        (dir, p)
    }

    /// The names in the rows of the file tree.
    fn tree_names(p: &ProjectBrowse) -> Vec<String> {
        (p.shown_tree().rows().into_iter())
            .map(|r| r.entry.name)
            .collect()
    }

    #[test]
    fn the_file_tree_shows_only_changed_files_and_comes_back_as_it_was() {
        let (_dir, mut p) = project_with_changes();
        assert_eq!(tree_names(&p), ["src", "a.txt", "b.txt"]);
        p.toggle_only_changed();
        assert!(p.shows_only_changed());
        // A change shows also when the tree hides its folder.
        assert_eq!(tree_names(&p), [".ci", "x.yml", "src", "c.rs", "b.txt"]);
        p.toggle_only_changed();
        assert!(!p.shows_only_changed());
        assert_eq!(tree_names(&p), ["src", "a.txt", "b.txt"]);
    }

    #[test]
    fn only_changed_files_show_in_place_of_find_in_project() {
        let (_dir, mut p) = project_with_changes();
        p.left = LeftMode::Search;
        p.toggle_only_changed();
        assert!(p.left == LeftMode::Files && p.shows_only_changed());
        // Find in Project covers the tree, so the next click shows the changed files again.
        p.left = LeftMode::Search;
        assert!(!p.shows_only_changed());
        p.toggle_only_changed();
        assert!(p.shows_only_changed());
    }

    #[test]
    fn go_to_file_keeps_only_the_changed_files() {
        let (dir, mut p) = project_with_changes();
        p.toggle_only_changed();
        p.locate(&dir.path().join("src/c.rs"));
        assert_eq!(p.changed.located_row(), Some(3));
        p.left = LeftMode::Search;
        let unchanged = dir.path().join("docs/d.md");
        std::fs::create_dir_all(unchanged.parent().unwrap()).unwrap();
        std::fs::write(&unchanged, "").unwrap();
        p.locate(&unchanged);
        assert!(p.shows_only_changed());
        assert_eq!(p.changed.located_row(), None);
        // The tree does not jump to the file when it changes later.
        let states = HashMap::from([(unchanged, GitState::Modified)]);
        p.changed.set_changed(changed_dirs(dir.path(), &states));
        assert_eq!(p.changed.located_row(), None);
    }

    #[test]
    fn a_file_that_the_tree_hides_can_be_located_among_the_changed_files() {
        let (dir, mut p) = project_with_changes();
        let hidden = DocUri::File(dir.path().join(".ci/x.yml"));
        assert_eq!(p.tree_file(&hidden), None);
        p.toggle_only_changed();
        assert!(p.tree_file(&hidden).is_some());
    }

    #[test]
    fn locate_shows_an_unchanged_file_among_all_files() {
        let (dir, mut p) = project_with_changes();
        p.toggle_only_changed();
        p.show_all_for(&dir.path().join("src/c.rs"));
        assert!(p.shows_only_changed());
        let unchanged = dir.path().join("a.txt");
        p.show_all_for(&unchanged);
        assert!(!p.shows_only_changed());
        p.locate(&unchanged);
        assert_eq!(p.tree.located_row(), Some(1));
    }

    #[test]
    fn a_second_click_on_definition_or_references_closes_its_panel() {
        let mut p = ProjectBrowse::new(FileTree::new(
            PathBuf::from("/p"),
            Vec::new(),
            TreeOptions::default(),
        ));
        // Without a panel, a click asks the language server.
        assert!(!p.close_results_of(NavKind::References));
        let asked = p.nav_generation;
        p.results = Some(ResultsPanel {
            kind: NavKind::References,
            title: "References: working…".into(),
            groups: Vec::new(),
            note: None,
            pending: Some(asked),
        });
        // The other button asks too; its reply takes the panel.
        assert!(!p.close_results_of(NavKind::Definitions));
        assert!(p.results.is_some());
        assert!(p.close_results_of(NavKind::References));
        assert!(p.results.is_none());
        // The reply on its way does not open the panel again.
        assert_eq!(
            nav_reply_action(asked, p.nav_generation, true, true),
            NavReplyAction::Drop
        );
    }

    #[test]
    fn a_shown_file_goes_to_the_front_of_the_recent_files() {
        let root = Path::new("/p");
        let mut recent = Vec::new();
        for name in ["a.rs", "b.rs", "a.rs"] {
            touch_recent(&mut recent, root, &DocUri::File(root.join(name)));
        }
        assert_eq!(recent, ["a.rs", "b.rs"].map(PathBuf::from));
        // Only files in the project folder.
        touch_recent(&mut recent, root, &DocUri::File(PathBuf::from("/q/c.rs")));
        assert_eq!(recent, ["a.rs", "b.rs"].map(PathBuf::from));
        for i in 0..RECENT_FILES + 5 {
            touch_recent(
                &mut recent,
                root,
                &DocUri::File(root.join(format!("{i}.rs"))),
            );
        }
        assert_eq!(recent.len(), RECENT_FILES);
        assert_eq!(recent[0], PathBuf::from(format!("{}.rs", RECENT_FILES + 4)));
    }

    #[test]
    fn a_file_with_a_tab_shows_that_tab() {
        let (a, b) = (DocUri::File("/p/a".into()), DocUri::File("/p/b".into()));
        let tabs = [(&a, false), (&b, true)];
        assert_eq!(tab_place(&tabs, &b, true), TabPlace::Shown(1));
        assert_eq!(tab_place(&tabs, &a, true), TabPlace::Shown(0));
        assert_eq!(tab_place(&tabs, &b, false), TabPlace::Shown(1));
    }

    #[test]
    fn a_single_click_reuses_the_preview_tab() {
        let (a, b, c) = (
            DocUri::File("/p/a".into()),
            DocUri::File("/p/b".into()),
            DocUri::File("/p/c".into()),
        );
        assert_eq!(
            tab_place(&[(&a, false), (&b, true)], &c, true),
            TabPlace::Preview(1)
        );
    }

    #[test]
    fn a_single_click_without_a_preview_tab_adds_one() {
        let (a, c) = (DocUri::File("/p/a".into()), DocUri::File("/p/c".into()));
        assert_eq!(tab_place(&[(&a, false)], &c, true), TabPlace::New);
        assert_eq!(tab_place(&[], &c, true), TabPlace::New);
    }

    #[test]
    fn other_ways_to_open_never_take_the_preview_tab() {
        let (a, b, c) = (
            DocUri::File("/p/a".into()),
            DocUri::File("/p/b".into()),
            DocUri::File("/p/c".into()),
        );
        assert_eq!(
            tab_place(&[(&a, false), (&b, true)], &c, false),
            TabPlace::New
        );
    }

    fn flag(tab: &mut (char, bool)) -> &mut bool {
        &mut tab.1
    }

    fn names(tabs: &[(char, bool)]) -> String {
        tabs.iter().map(|(n, _)| *n).collect()
    }

    #[test]
    fn the_active_tab_stays_on_its_tab_when_a_tab_moves() {
        let tabs = || vec![('a', false), ('b', false), ('c', false), ('d', false)];
        // To the right, a tab lands after the tab at `to`.
        for (active, after) in [(0, 2), (1, 0), (2, 1), (3, 3)] {
            let (mut t, mut a) = (tabs(), Some(active));
            assert!(move_tab(&mut t, &mut a, 0, 2, flag));
            assert_eq!(names(&t), "bcad");
            assert_eq!(a, Some(after), "active {active}");
        }
        // To the left, before it.
        for (active, after) in [(3, 1), (1, 2), (2, 3), (0, 0)] {
            let (mut t, mut a) = (tabs(), Some(active));
            assert!(move_tab(&mut t, &mut a, 3, 1, flag));
            assert_eq!(names(&t), "adbc");
            assert_eq!(a, Some(after), "active {active}");
        }
        let (mut t, mut a) = (tabs(), None);
        assert!(move_tab(&mut t, &mut a, 1, 2, flag));
        assert_eq!(a, None);
    }

    #[test]
    fn a_move_out_of_range_or_onto_itself_changes_nothing() {
        let mut t = vec![('a', true), ('b', false)];
        let mut a = Some(1);
        for (from, to) in [(0, 0), (1, 1), (2, 0), (0, 2)] {
            assert!(!move_tab(&mut t, &mut a, from, to, flag), "{from} to {to}");
        }
        assert_eq!(t, [('a', true), ('b', false)]);
        assert_eq!(a, Some(1));
        assert!(!move_tab(&mut Vec::new(), &mut None, 0, 0, flag));
    }

    #[test]
    fn a_moved_preview_tab_is_kept_and_the_other_tabs_keep_their_flag() {
        let mut t = vec![('a', false), ('b', true), ('c', false)];
        assert!(move_tab(&mut t, &mut None, 1, 2, flag));
        assert_eq!(t, [('a', false), ('c', false), ('b', false)]);
        let mut t = vec![('a', true), ('b', false), ('c', false)];
        assert!(move_tab(&mut t, &mut None, 2, 0, flag));
        assert_eq!(t, [('c', false), ('a', true), ('b', false)]);
    }

    #[test]
    fn a_drop_on_the_dragged_tab_itself_shows_it_as_a_click_does() {
        assert_eq!(drop_place(1, Some(1), 3), Some(1));
        // After the last tab, which the dragged tab already is.
        assert_eq!(drop_place(2, None, 3), Some(2));
        assert_eq!(drop_place(0, None, 3), Some(2));
        // A tab that closed while the drag went on.
        assert_eq!(drop_place(0, Some(3), 3), None);
        assert_eq!(drop_place(0, None, 0), None);
    }

    #[test]
    fn each_snapshot_tab_shows_its_side_as_an_icon_and_spells_it_out_in_the_tooltip() {
        use super::document::GitRev;
        let snapshot = |rev| DocUri::Git {
            worktree: PathBuf::from("/p"),
            rev,
            path: crate::review::status::GitPath(b"src/a.rs".to_vec()),
            blob: "abc".into(),
        };
        for (rev, icon, side) in [
            (GitRev::Head, MapPin, "HEAD, the last commit"),
            (GitRev::Base, GitFork, "base, where the branch started"),
            (GitRev::Commit, GitCommitHorizontal, "commit"),
            (GitRev::Parent, UndoDot, "parent commit"),
        ] {
            assert_eq!(
                tab_title(&snapshot(rev)),
                ("a.rs".to_string(), Some(icon)),
                "{rev:?}"
            );
            assert_eq!(
                tab_tooltip(&snapshot(rev)),
                format!("src/a.rs [{side}] in /p")
            );
        }
        let file = DocUri::File(PathBuf::from("/p/src/a.rs"));
        assert_eq!(tab_title(&file), ("a.rs".to_string(), None));
        assert_eq!(tab_tooltip(&file), "/p/src/a.rs");
    }

    #[test]
    fn the_trash_question_names_the_file_or_folder() {
        assert_eq!(
            trash_question("ž file.txt", false),
            (
                "Move “ž file.txt” to the Trash?".to_string(),
                "You can get it back from the Trash."
            )
        );
        assert_eq!(
            trash_question("src", true),
            (
                "Move “src” to the Trash?".to_string(),
                "The folder and everything in it go to the Trash. You can get them back from there."
            )
        );
    }

    #[test]
    fn only_the_tabs_of_the_trashed_path_close() {
        let file = |p: &str| DocUri::File(PathBuf::from(p));
        let (a, b, c, d) = (
            file("/p/src/a.rs"),
            file("/p/src/x/b.rs"),
            file("/p/src2/c.rs"),
            file("/p/d.rs"),
        );
        let snapshot = DocUri::Git {
            worktree: PathBuf::from("/p"),
            rev: super::document::GitRev::Head,
            path: crate::review::status::GitPath(b"src/a.rs".to_vec()),
            blob: "abc".into(),
        };
        let uris = [&a, &snapshot, &b, &c, &d];
        // From the last to the first, so that each close keeps the next index right.
        assert_eq!(tabs_under(&uris, Path::new("/p/src")), vec![2, 0]);
        assert_eq!(tabs_under(&uris, Path::new("/p/d.rs")), vec![4]);
        assert_eq!(tabs_under(&uris, Path::new("/p/sr")), Vec::<usize>::new());
    }

    #[test]
    fn only_a_target_in_the_text_opens_an_svg_as_its_source() {
        assert!(reveals_text(&Reveal::Bytes(3..9)));
        assert!(reveals_text(&Reveal::Line(4)));
        assert!(reveals_text(&Reveal::Lsp(
            lsp_types::Range::default(),
            PositionEncoding::Utf16
        )));
        assert!(!reveals_text(&Reveal::Bytes(0..0)));
        assert!(!reveals_text(&Reveal::Bytes(5..5)));
    }

    #[test]
    fn only_one_command_click_goes_to_the_definition() {
        let cmd = Modifiers {
            platform: true,
            ..Default::default()
        };
        assert!(is_definition_click(MouseButton::Left, cmd, 1));
        assert!(!is_definition_click(
            MouseButton::Left,
            Modifiers::default(),
            1
        ));
        assert!(!is_definition_click(MouseButton::Right, cmd, 1));
        assert!(!is_definition_click(MouseButton::Left, cmd, 2));
        for other in [
            Modifiers { alt: true, ..cmd },
            Modifiers { shift: true, ..cmd },
            Modifiers {
                control: true,
                ..cmd
            },
        ] {
            assert!(!is_definition_click(MouseButton::Left, other, 1));
        }
    }

    fn file(name: &str) -> Row {
        Row {
            depth: 1,
            entry: Entry {
                name: name.into(),
                path: PathBuf::from("/p").join(name),
                is_dir: false,
            },
            target: PathBuf::from("/p").join(name),
            expanded: false,
            note: None,
        }
    }

    #[test]
    fn the_language_text_is_the_server_and_its_messages() {
        let text = |s: LanguageStatus| language_label(&s, "Java (JDT LS)").map(|(t, _)| t);
        assert_eq!(text(LanguageStatus::NotApplicable), None);
        let cases = [
            (LanguageStatus::NotStarted, "Java (JDT LS) idle"),
            (
                LanguageStatus::Starting("Java (JDT LS) starting…".into()),
                "Java (JDT LS) starting…",
            ),
            (
                LanguageStatus::Starting("Java (JDT LS) importing: Maven 40%".into()),
                "Java (JDT LS) importing: Maven 40%",
            ),
            (
                LanguageStatus::Starting("waiting for the shell environment…".into()),
                "Java (JDT LS) waiting for the shell environment…",
            ),
            (
                LanguageStatus::Ready("Java (JDT LS) · Maven".into()),
                "Java (JDT LS) ready",
            ),
            // The error itself is in Details….
            (
                LanguageStatus::Failed("exit 1".into()),
                "Java (JDT LS) failed",
            ),
            (
                LanguageStatus::Unavailable("Snapshot: no semantic navigation".into()),
                "Java (JDT LS) unavailable",
            ),
        ];
        for (status, expected) in cases {
            assert_eq!(text(status).as_deref(), Some(expected));
        }
    }

    #[test]
    fn the_language_tooltip_keeps_the_whole_message() {
        let tip = |s: LanguageStatus| language_label(&s, "Java (JDT LS)").map(|(_, t)| t);
        assert_eq!(
            tip(LanguageStatus::Starting(
                "Java (JDT LS) importing: Maven 40%".into()
            ))
            .as_deref(),
            Some("Java (JDT LS) importing: Maven 40%")
        );
        assert_eq!(
            tip(LanguageStatus::Ready("Java (JDT LS) · Maven".into())).as_deref(),
            Some("Java (JDT LS) · Maven: ready")
        );
        assert_eq!(
            tip(LanguageStatus::Failed("exit 1".into())).as_deref(),
            Some("exit 1")
        );
    }

    #[test]
    fn the_bar_says_when_the_language_server_is_off() {
        assert_eq!(
            language_label(&LanguageStatus::Off, "rust-analyzer"),
            Some((
                "rust-analyzer off".to_string(),
                crate::language::SERVER_OFF.to_string()
            ))
        );
    }

    #[test]
    fn files_show_the_icon_of_their_extension() {
        let asset = |p: &str| (None, Some(RowIcon::Asset(p.to_string().into())));
        assert_eq!(
            tree_row_icons(&file("README.md"), true),
            asset("rad/icons/markdown.svg")
        );
        assert_eq!(
            tree_row_icons(&file("Cargo.toml"), false),
            asset("rad/icons/toml_light.svg")
        );
        for other in ["md", ".md", "Makefile"] {
            assert_eq!(
                tree_row_icons(&file(other), true),
                (None, Some(RowIcon::Kit(File))),
                "{other}"
            );
        }
    }

    #[test]
    fn a_copied_reference_has_the_path_from_the_project_and_the_selected_lines() {
        let root = PathBuf::from("/p");
        let file = root.join("docs/Foo.md");
        let text = "a\nbb\nccc\nd";
        let r = |range: std::ops::Range<usize>| {
            copy_reference(&file, &root, selected_lines(text, range))
        };
        assert_eq!(r(3..3), "docs/Foo.md", "a cursor only");
        assert_eq!(r(2..4), "docs/Foo.md:2", "inside one line");
        assert_eq!(r(3..8), "docs/Foo.md:2-3");
        assert_eq!(r(2..9), "docs/Foo.md:2-3", "ends at the start of line 4");
        assert_eq!(r(0..text.len()), "docs/Foo.md:1-4");
        let backwards = std::ops::Range { start: 8, end: 3 };
        assert_eq!(r(backwards), "docs/Foo.md:2-3", "backwards");
        assert_eq!(r(4..99), "docs/Foo.md:2-4", "past the end");
        let other = PathBuf::from("/elsewhere/Bar.md");
        assert_eq!(
            copy_reference(&other, &root, selected_lines(text, 0..1)),
            "/elsewhere/Bar.md:1"
        );
    }

    #[test]
    fn result_rows_are_list_rows_that_grow_with_the_code_font() {
        assert_eq!(result_row_height(px(13.)), px(24.));
        assert_eq!(result_row_height(px(17.)), px(26.));
        assert_eq!(result_row_height(px(30.)), px(45.));
    }

    fn row(is_dir: bool, expanded: bool, note: Option<&str>) -> Row {
        Row {
            depth: 1,
            entry: Entry {
                name: "src".into(),
                path: PathBuf::from("/p/src"),
                is_dir,
            },
            target: PathBuf::from("/p/src"),
            expanded,
            note: note.map(Into::into),
        }
    }

    #[test]
    fn closing_a_project_releases_the_documents_no_other_project_shows() {
        let a = DocUri::File("/p/a/A.java".into());
        let b = DocUri::File("/p/b/B.java".into());
        let shared = DocUri::File("/shared/S.java".into());
        let released = released_uris(&[a.clone(), shared.clone(), a.clone()], &[shared, b]);
        assert_eq!(released, vec![a]);
    }

    #[test]
    fn snapshot_tabs_do_not_shift_the_saved_active_tab() {
        // The first tab is a Git snapshot, which is not saved.
        let tabs = [None, Some("B"), Some("C")];
        assert_eq!(saved_active(&tabs, Some(1)), Some(0));
        assert_eq!(saved_active(&tabs, Some(2)), Some(1));
        assert_eq!(saved_active(&tabs, Some(0)), None);
        assert_eq!(saved_active(&tabs, Some(3)), None);
        assert_eq!(saved_active(&tabs, None), None);
    }

    #[test]
    fn folders_show_their_state_with_a_chevron_and_keep_one_icon() {
        let folder = || Some(RowIcon::Asset("rad/icons/folder.svg".into()));
        for dark in [true, false] {
            assert_eq!(
                tree_row_icons(&row(true, false, None), dark),
                (Some(ChevronRight), folder())
            );
            assert_eq!(
                tree_row_icons(&row(true, true, None), dark),
                (Some(ChevronDown), folder())
            );
        }
        assert_eq!(
            tree_row_icons(&row(false, false, None), true),
            (None, Some(RowIcon::Kit(File)))
        );
        assert_eq!(
            tree_row_icons(&row(false, false, Some("Loading…")), true),
            (None, None)
        );
    }

    #[test]
    fn late_navigation_replies_never_take_over_another_context() {
        assert_eq!(nav_reply_action(3, 3, true, true), NavReplyAction::Navigate);
        // Another project was selected, or Browse is hidden: keep the result, do not jump.
        assert_eq!(
            nav_reply_action(3, 3, false, true),
            NavReplyAction::ShowInPanel
        );
        assert_eq!(
            nav_reply_action(3, 3, true, false),
            NavReplyAction::ShowInPanel
        );
        // The user navigated inside the project after asking.
        assert_eq!(nav_reply_action(3, 4, true, true), NavReplyAction::Drop);
        assert_eq!(nav_reply_action(3, 4, false, false), NavReplyAction::Drop);
    }

    #[test]
    fn only_a_file_in_the_project_folder_can_be_located_in_the_tree() {
        let tree = FileTree::new(PathBuf::from("/p"), Vec::new(), TreeOptions::default());
        let p = ProjectBrowse::new(tree);
        let inside = DocUri::file("/p/src/a.rs");
        assert_eq!(p.tree_file(&inside), Some(Path::new("/p/src/a.rs")));
        assert_eq!(p.tree_file(&DocUri::file("/other/a.rs")), None);
        assert_eq!(p.tree_file(&DocUri::Virtual("jdt://x".into())), None);
    }

    #[test]
    fn a_file_the_tree_hides_cannot_be_located() {
        let options = TreeOptions {
            show_build_folders: false,
            ..TreeOptions::default()
        };
        let p = ProjectBrowse::new(FileTree::new(PathBuf::from("/p"), Vec::new(), options));
        let shown = DocUri::file("/p/src/a.rs");
        assert_eq!(p.tree_file(&shown), Some(Path::new("/p/src/a.rs")));
        assert_eq!(p.tree_file(&DocUri::file("/p/target/a.rs")), None);
    }

    #[test]
    fn a_data_url_picture_is_decoded() {
        let picture = data_url_picture("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(picture.format(), gpui_kit::ImageFormat::Png);
        assert_eq!(picture.bytes(), b"\x89PNG\r\n\x1a\n");
        assert!(data_url_picture("data:text/plain;base64,aGk=").is_none());
        assert!(data_url_picture("https://example.com/a.png").is_none());
    }
}
