//! Review: read-only staged, unstaged, untracked and conflicted changes grouped by worktree.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    diff::{Diff, DiffEvent, DiffFile, DiffLineRange, DiffMode, DiffSide, DiffState},
    h_flex,
    label::Label,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::git::{self, Category, PATCH_LIMIT, WorktreeInfo};
use super::model::{Change, ChangeKind, changes};
use super::status::{BranchInfo, GitPath};
use crate::app::ToggleDiffLayout;
use crate::browse::document::{DocUri, GitRev};
use crate::browse::{BrowseView, Reveal};
use crate::workspace::model::{ProjectId, ViewKind};
use crate::workspace::session::{Discovery, SessionEvent, WorkspaceSession};

#[derive(Clone)]
enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

struct WorktreeReview {
    info: WorktreeInfo,
    projects: Vec<ProjectId>,
    status: Load<(BranchInfo, Vec<Change>)>,
    generation: u64,
    refreshing: bool,
    /// Another refresh was requested while one was running.
    pending: bool,
    _task: Option<Task<()>>,
}

/// Identity of the selected row: worktree, category and raw path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReviewSelection {
    pub worktree: PathBuf,
    pub category: Category,
    pub path: GitPath,
}

enum Preview {
    None,
    Loading,
    Diff,
    TooLarge,
    Metadata(Vec<String>),
    Failed(String),
}

pub struct ReviewView {
    session: Entity<WorkspaceSession>,
    browse: Entity<BrowseView>,
    worktrees: Vec<WorktreeReview>,
    selection: Option<ReviewSelection>,
    selected_change: Option<Change>,
    preview: Preview,
    preview_generation: u64,
    diff: Entity<DiffState>,
    /// Last line the user picked in the diff (side, 1-based line).
    picked: Option<DiffLineRange>,
    shown: bool,
    stale: bool,
    _preview_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ReviewView {
    pub fn new(
        session: Entity<WorkspaceSession>,
        browse: Entity<BrowseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let split = session.read(cx).workspace.ui.review_split;
        let diff = cx.new(|cx| {
            DiffState::new(Vec::<DiffFile>::new(), cx).with_mode(if split {
                DiffMode::Split
            } else {
                DiffMode::Unified
            })
        });
        let subs = vec![
            cx.subscribe_in(&session, window, |this, _, ev: &SessionEvent, _, cx| {
                this.on_session_event(ev, cx)
            }),
            cx.subscribe(&diff, |this, _, ev: &DiffEvent, cx| match ev {
                DiffEvent::SelectionChanged(range) => {
                    this.picked = range.clone();
                    cx.notify();
                }
                DiffEvent::SelectionEnded(range) => {
                    this.picked = Some(range.clone());
                    cx.notify();
                }
                _ => {}
            }),
            cx.observe(&diff, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            session,
            browse,
            worktrees: Vec::new(),
            selection: None,
            selected_change: None,
            preview: Preview::None,
            preview_generation: 0,
            diff,
            picked: None,
            shown: false,
            stale: true,
            _preview_task: None,
            _subscriptions: subs,
        };
        this.sync_worktrees(cx);
        this
    }

    pub fn on_shown(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.shown = true;
        if self.stale {
            self.refresh_all(cx);
        }
    }

    fn on_session_event(&mut self, ev: &SessionEvent, cx: &mut Context<Self>) {
        match ev {
            SessionEvent::ProjectsChanged
            | SessionEvent::ProjectRemoved(_)
            | SessionEvent::DiscoveryChanged => {
                self.sync_worktrees(cx);
            }
            SessionEvent::FsChanged(change) => {
                let touched: Vec<usize> = self
                    .worktrees
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| {
                        change.touches(&w.info.root)
                            || change.touches(&w.info.git_dir)
                            || change.touches(&w.info.common_dir)
                    })
                    .map(|(i, _)| i)
                    .collect();
                for i in touched {
                    self.refresh(i, cx);
                }
            }
            SessionEvent::RefreshRequested => self.refresh_all(cx),
            SessionEvent::SelectionChanged => cx.notify(),
            SessionEvent::WorkspaceRenamed => {}
        }
    }

    /// Rebuilds the deduplicated list of worktrees from project discovery results.
    fn sync_worktrees(&mut self, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let mut wanted: Vec<(WorktreeInfo, Vec<ProjectId>)> = Vec::new();
        for project in &ws.workspace.projects {
            if let Some(rt) = ws.runtime.get(&project.id)
                && let Discovery::Git(info) = &rt.discovery
            {
                match wanted.iter_mut().find(|(w, _)| w.root == info.root) {
                    Some((_, ids)) => ids.push(project.id),
                    None => wanted.push((info.clone(), vec![project.id])),
                }
            }
        }
        let mut old: HashMap<PathBuf, WorktreeReview> = self
            .worktrees
            .drain(..)
            .map(|w| (w.info.root.clone(), w))
            .collect();
        let mut new_ones = Vec::new();
        for (info, projects) in wanted {
            match old.remove(&info.root) {
                Some(mut w) => {
                    w.projects = projects;
                    w.info = info;
                    self.worktrees.push(w);
                }
                None => {
                    new_ones.push(self.worktrees.len());
                    self.worktrees.push(WorktreeReview {
                        info,
                        projects,
                        status: Load::Loading,
                        generation: 0,
                        refreshing: false,
                        pending: false,
                        _task: None,
                    });
                }
            }
        }
        if let Some(sel) = &self.selection
            && !self.worktrees.iter().any(|w| w.info.root == sel.worktree)
        {
            self.clear_selection(cx);
        }
        for i in new_ones {
            self.refresh(i, cx);
        }
        cx.notify();
    }

    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        self.stale = false;
        for i in 0..self.worktrees.len() {
            self.refresh(i, cx);
        }
    }

    fn refresh(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(w) = self.worktrees.get_mut(ix) else {
            return;
        };
        if w.refreshing {
            // Coalesce: run once more after the current `git status` finishes.
            w.pending = true;
            return;
        }
        w.generation += 1;
        w.refreshing = true;
        let generation = w.generation;
        let root = w.info.root.clone();
        w._task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let r = root.clone();
                let result = cx
                    .background_spawn(async move {
                        git::status(&r).map(|s| (s.branch.clone(), changes(&s)))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let Some(w) = this.worktrees.iter_mut().find(|w| w.info.root == root) else {
                        return;
                    };
                    if w.generation != generation {
                        return; // a newer refresh is running
                    }
                    w.refreshing = false;
                    w.status = match result {
                        Ok(v) => Load::Ready(v),
                        Err(e) => Load::Failed(format!("{e:#}")),
                    };
                    let again = std::mem::take(&mut w.pending);
                    this.revalidate_selection(cx);
                    if again
                        && let Some(ix) = this.worktrees.iter().position(|w| w.info.root == root)
                    {
                        this.refresh(ix, cx);
                    }
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// After a status refresh: keep the selection when it still exists, reload its patch.
    fn revalidate_selection(&mut self, cx: &mut Context<Self>) {
        let Some(sel) = self.selection.clone() else {
            return;
        };
        let Some(w) = self.worktrees.iter().find(|w| w.info.root == sel.worktree) else {
            return;
        };
        let Load::Ready((_, list)) = &w.status else {
            return;
        };
        match list
            .iter()
            .find(|c| c.category == sel.category && c.path == sel.path)
        {
            Some(change) => {
                let change = change.clone();
                self.load_preview(sel, change, cx);
            }
            None => {
                self.preview = Preview::Metadata(vec![
                    "This change is no longer present.".into(),
                    "It was committed, staged differently, reverted, or the file was removed."
                        .into(),
                ]);
                self.selected_change = None;
                self.diff
                    .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
                cx.notify();
            }
        }
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        self.selected_change = None;
        self.preview = Preview::None;
        self.preview_generation += 1;
        self.diff
            .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
    }

    fn select(&mut self, worktree: PathBuf, change: Change, cx: &mut Context<Self>) {
        let sel = ReviewSelection {
            worktree,
            category: change.category,
            path: change.path.clone(),
        };
        if self.selection.as_ref() != Some(&sel) {
            self.picked = None;
        }
        self.selection = Some(sel.clone());
        self.load_preview(sel, change, cx);
    }

    fn load_preview(&mut self, sel: ReviewSelection, change: Change, cx: &mut Context<Self>) {
        self.preview_generation += 1;
        let generation = self.preview_generation;
        self.selected_change = Some(change.clone());
        if matches!(change.kind, ChangeKind::Unmerged { .. }) {
            self.preview = Preview::Metadata(vec![
                format!("Unmerged path ({}).", change.kind.describe()),
                "Git has conflict stages for this file. Resolve the conflict in the Terminal (for example with your editor or `git mergetool`), then stage the result.".into(),
                "VCR shows conflicts read-only and has no merge editor.".into(),
            ]);
            self.diff
                .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
            cx.notify();
            return;
        }
        if matches!(
            self.preview,
            Preview::None | Preview::Failed(_) | Preview::Metadata(_)
        ) {
            self.preview = Preview::Loading;
        }
        let worktree = sel.worktree.clone();
        self._preview_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let c = change.clone();
                let result = cx
                    .background_spawn(async move {
                        git::patch(
                            &worktree,
                            c.category,
                            &c.path,
                            c.orig_path.as_ref(),
                            PATCH_LIMIT,
                        )
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    // Drop replies for an older selection, category, worktree or refresh.
                    if this.preview_generation != generation
                        || this.selection.as_ref() != Some(&sel)
                    {
                        return;
                    }
                    match result {
                        Err(e) => {
                            this.preview = Preview::Failed(format!("{e:#}"));
                            this.diff
                                .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
                        }
                        Ok(p) if p.too_large => {
                            this.preview = Preview::TooLarge;
                            this.diff
                                .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
                        }
                        Ok(p) => match DiffFile::parse(&p.text) {
                            Ok(files) if !files.is_empty() => {
                                this.preview = Preview::Diff;
                                this.diff.update(cx, |d, cx| d.set_files(files, cx));
                            }
                            Ok(_) => {
                                this.preview = Preview::Metadata(vec![
                                    "Git reports this path as changed but produced no patch."
                                        .into(),
                                    format!("Change: {}", change.kind.describe()),
                                ]);
                                this.diff
                                    .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
                            }
                            Err(e) => {
                                let mut lines = vec![
                                    format!("This change cannot be shown as a diff ({e:?})."),
                                    format!("Change: {}", change.kind.describe()),
                                ];
                                lines.extend(p.text.lines().take(40).map(str::to_string));
                                this.preview = Preview::Metadata(lines);
                                this.diff
                                    .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
                            }
                        },
                    }
                    cx.notify();
                });
            },
        ));
        cx.notify();
    }

    fn toggle_layout(&mut self, _: &ToggleDiffLayout, _: &mut Window, cx: &mut Context<Self>) {
        let split = self.diff.read(cx).mode() == DiffMode::Unified;
        self.diff.update(cx, |d, cx| {
            d.set_mode(
                if split {
                    DiffMode::Split
                } else {
                    DiffMode::Unified
                },
                cx,
            )
        });
        self.session.update(cx, |s, cx| {
            s.workspace.ui.review_split = split;
            s.mark_dirty(cx);
        });
    }

    /// Opens the picked line in Browse. Index and HEAD sides open read-only snapshots, so an
    /// old-side line number is never applied to the current working file.
    fn open_in_browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sel), Some(change)) = (self.selection.clone(), self.selected_change.clone())
        else {
            return;
        };
        let picked = self.picked.clone();
        let side = picked
            .as_ref()
            .map(|p| p.side())
            .unwrap_or(DiffSide::Modified);
        let line = picked.as_ref().map(|p| p.start().saturating_sub(1));
        let project = self
            .worktrees
            .iter()
            .find(|w| w.info.root == sel.worktree)
            .and_then(|w| {
                let selected = self.session.read(cx).selected_project();
                w.projects
                    .iter()
                    .copied()
                    .find(|p| Some(*p) == selected)
                    .or_else(|| w.projects.first().copied())
            });
        let Some(project) = project else { return };
        let original_path = change
            .orig_path
            .clone()
            .unwrap_or_else(|| change.path.clone());
        let uri = match (change.category, side) {
            (
                Category::Unstaged | Category::Untracked | Category::Conflicted,
                DiffSide::Modified,
            ) => DocUri::File(sel.worktree.join(change.path.as_path())),
            (Category::Staged, DiffSide::Modified) => DocUri::Git {
                worktree: sel.worktree.clone(),
                rev: GitRev::Index,
                path: change.path.clone(),
            },
            (Category::Staged, DiffSide::Original) => DocUri::Git {
                worktree: sel.worktree.clone(),
                rev: GitRev::Head,
                path: original_path,
            },
            (_, DiffSide::Original) => DocUri::Git {
                worktree: sel.worktree.clone(),
                rev: GitRev::Index,
                path: original_path,
            },
        };
        let reveal = line.map(Reveal::Line);
        self.browse.update(cx, |b, cx| {
            b.open_location(project, uri, reveal, window, cx)
        });
        self.session
            .update(cx, |s, cx| s.set_active_view(ViewKind::Browse, cx));
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.session.read(cx);
        let only_selected = ws.workspace.ui.review_selected_project_only;
        let selected_project = ws.selected_project();
        let mut col = v_flex().gap_1().p_1();
        let not_git: Vec<String> = ws
            .workspace
            .projects
            .iter()
            .filter(|p| {
                matches!(
                    ws.runtime.get(&p.id).map(|r| &r.discovery),
                    Some(Discovery::NotGit)
                )
            })
            .map(|p| p.name.clone())
            .collect();
        let visible: Vec<&WorktreeReview> = self
            .worktrees
            .iter()
            .filter(|w| !only_selected || selected_project.is_some_and(|p| w.projects.contains(&p)))
            .collect();
        if visible.is_empty() {
            col = col.child(
                Label::new(if self.worktrees.is_empty() {
                    "No Git worktrees in this workspace."
                } else {
                    "The selected project is not in a Git worktree."
                })
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .p_2(),
            );
        }
        for w in visible {
            let names: Vec<String> = w
                .projects
                .iter()
                .filter_map(|id| ws.workspace.project(*id).map(|p| p.name.clone()))
                .collect();
            let branch = match &w.status {
                Load::Ready((b, _)) => match (&b.head, b.is_unborn()) {
                    (_, true) => format!("{} (no commits yet)", b.head.clone().unwrap_or_default()),
                    (Some(h), _) => h.clone(),
                    (None, _) => "detached HEAD".into(),
                },
                _ => String::new(),
            };
            col = col.child(
                v_flex()
                    .px_2()
                    .pt_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(Icon::new(gpui_kit::assets::IconName::FolderGit2).small())
                            .child(Label::new(w.info.name()).font_semibold().text_sm())
                            .when(w.info.is_linked(), |h| {
                                h.child(
                                    Label::new("linked worktree")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                )
                            })
                            .child(
                                Label::new(branch)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .when(w.refreshing, |h| {
                                h.child(
                                    Label::new("refreshing…")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                )
                            }),
                    )
                    .child(
                        Label::new(format!(
                            "{}  ·  projects: {}",
                            w.info.root.display(),
                            names.join(", ")
                        ))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .truncate(),
                    ),
            );
            match &w.status {
                Load::Loading => {
                    col = col.child(Label::new("Reading Git status…").text_xs().px_3())
                }
                Load::Failed(e) => {
                    let ix = self
                        .worktrees
                        .iter()
                        .position(|x| x.info.root == w.info.root)
                        .unwrap_or(0);
                    col = col.child(
                        h_flex()
                            .gap_2()
                            .px_3()
                            .child(
                                Label::new(format!("Git status failed: {e}"))
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .flex_1(),
                            )
                            .child(
                                Button::new(("retry", ix)).xsmall().label("Retry").on_click(
                                    cx.listener(move |this, _, _, cx| this.refresh(ix, cx)),
                                ),
                            ),
                    );
                }
                Load::Ready((_, list)) if list.is_empty() => {
                    col = col.child(
                        Label::new("No local changes.")
                            .text_xs()
                            .px_3()
                            .text_color(cx.theme().muted_foreground),
                    );
                }
                Load::Ready((_, list)) => {
                    for category in [
                        Category::Conflicted,
                        Category::Staged,
                        Category::Unstaged,
                        Category::Untracked,
                    ] {
                        let items: Vec<&Change> =
                            list.iter().filter(|c| c.category == category).collect();
                        if items.is_empty() {
                            continue;
                        }
                        let (left, right) = category.sides();
                        col = col.child(
                            h_flex()
                                .px_3()
                                .pt_1()
                                .gap_1()
                                .child(
                                    Label::new(format!("{} ({})", category.label(), items.len()))
                                        .text_xs()
                                        .font_semibold(),
                                )
                                .child(
                                    Label::new(format!("{left} → {right}"))
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                ),
                        );
                        for change in items {
                            let sel = ReviewSelection {
                                worktree: w.info.root.clone(),
                                category,
                                path: change.path.clone(),
                            };
                            let is_selected = self.selection.as_ref() == Some(&sel);
                            let label = match &change.orig_path {
                                Some(o) => format!("{} → {}", o.display(), change.path.display()),
                                None => change.path.display(),
                            };
                            let root = w.info.root.clone();
                            let c = change.clone();
                            let row_id = SharedString::from(format!(
                                "{}|{:?}|{}",
                                w.info.root.display(),
                                category,
                                change.path.display()
                            ));
                            col = col.child(
                                h_flex()
                                    .id(row_id)
                                    .gap_2()
                                    .px_3()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .when(is_selected, |d| d.bg(cx.theme().accent))
                                    .hover(|d| d.bg(cx.theme().accent.opacity(0.6)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select(root.clone(), c.clone(), cx)
                                    }))
                                    .child(
                                        Label::new(change.kind.letter())
                                            .text_xs()
                                            .font_family("Menlo")
                                            .text_color(match change.kind {
                                                ChangeKind::Added | ChangeKind::Untracked => {
                                                    cx.theme().success
                                                }
                                                ChangeKind::Deleted => cx.theme().danger,
                                                ChangeKind::Unmerged { .. } => cx.theme().warning,
                                                _ => cx.theme().info,
                                            }),
                                    )
                                    .child(Label::new(label).text_sm().truncate().flex_1())
                                    .when_some(change.mode_change.clone(), |h, (a, b)| {
                                        h.child(
                                            Label::new(format!("{a}→{b}"))
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground),
                                        )
                                    }),
                            );
                        }
                    }
                }
            }
        }
        if !not_git.is_empty() && !only_selected {
            col = col.child(
                Label::new(format!(
                    "Not in Git (Browse and Terminal still work): {}",
                    not_git.join(", ")
                ))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .p_2(),
            );
        }
        div()
            .id("review-list")
            .size_full()
            .overflow_y_scroll()
            .child(col)
            .into_any_element()
    }

    fn render_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(sel), change) = (self.selection.as_ref(), self.selected_change.as_ref()) else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Select a change to see its diff.")
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element();
        };
        let (left, right) = sel.category.sides();
        let wt_name = sel
            .worktree
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let picked = self.picked.as_ref().map(|p| {
            format!(
                "{} line {}",
                match p.side() {
                    DiffSide::Original => left,
                    DiffSide::Modified => right,
                },
                p.start()
            )
        });
        let split = self.diff.read(cx).mode() == DiffMode::Split;
        let header = h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Label::new(format!("{wt_name}: {}", sel.path.display())).text_sm().font_semibold().truncate())
            .child(Label::new(format!("{}  ({left} → {right})", sel.category.label())).text_xs().text_color(cx.theme().muted_foreground))
            .when_some(change.and_then(|c| c.submodule_note.clone()), |h, n| h.child(Label::new(n).text_xs()))
            .child(div().flex_1())
            .when_some(picked, |h, p| h.child(Label::new(p).text_xs().text_color(cx.theme().muted_foreground)))
            .child(
                Button::new("open-in-browse")
                    .xsmall()
                    .label("Open in Browse")
                    .tooltip("Open the picked line (or file) in Browse. HEAD and index sides open read-only snapshots.")
                    .on_click(cx.listener(|this, _, window, cx| this.open_in_browse(window, cx))),
            )
            .child(
                Button::new("toggle-split")
                    .xsmall()
                    .ghost()
                    .label(if split { "Unified" } else { "Split" })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_layout(&ToggleDiffLayout, window, cx))),
            );
        let body: AnyElement = match &self.preview {
            Preview::None => div().into_any_element(),
            Preview::Loading => Label::new("Loading diff…").p_3().into_any_element(),
            Preview::Diff => Diff::new(&self.diff).size_full().into_any_element(),
            Preview::TooLarge => v_flex()
                .p_3()
                .gap_1()
                .child(Label::new(format!(
                    "This diff is larger than {} MB and is not shown. No partial diff is displayed.",
                    PATCH_LIMIT / (1024 * 1024)
                )))
                .child(Label::new("Use Open in Browse to read the file, or run git diff in the Terminal.").text_sm())
                .into_any_element(),
            Preview::Metadata(lines) => {
                let mut col = v_flex().p_3().gap_1();
                for (i, l) in lines.iter().enumerate() {
                    col = col.child(if i < 3 { Label::new(l.clone()).text_sm() } else { Label::new(l.clone()).text_xs().font_family("Menlo") });
                }
                div().id("meta").size_full().overflow_y_scroll().child(col).into_any_element()
            }
            Preview::Failed(e) => Label::new(format!("Could not load the diff: {e}")).p_3().text_color(cx.theme().danger).into_any_element(),
        };
        v_flex()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

impl Render for ReviewView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.session.read(cx).workspace.ui.clone();
        let session = self.session.clone();
        let selected_name = ui
            .selected_project
            .and_then(|id| self.session.read(cx).workspace.project(id))
            .map(|p| p.name.clone());
        let selected_worktree = ui
            .selected_project
            .and_then(|id| self.session.read(cx).worktree(id).map(|w| w.name()));
        let filter_label = match (selected_name, selected_worktree) {
            (Some(p), Some(w)) => format!("Only worktree of {p} ({w}, whole worktree)"),
            (Some(p), None) => format!("Only {p} (not in Git)"),
            _ => "Only selected project".into(),
        };
        let only = ui.review_selected_project_only;
        v_flex()
            .size_full()
            .on_action(cx.listener(Self::toggle_layout))
            .child(
                h_flex()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("filter-all")
                            .xsmall()
                            .label("All worktrees")
                            .when(!only, |b| b.primary())
                            .when(only, |b| b.ghost())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.session.update(cx, |s, cx| {
                                    s.workspace.ui.review_selected_project_only = false;
                                    s.mark_dirty(cx);
                                });
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("filter-selected")
                            .xsmall()
                            .label(filter_label)
                            .when(only, |b| b.primary())
                            .when(!only, |b| b.ghost())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.session.update(cx, |s, cx| {
                                    s.workspace.ui.review_selected_project_only = true;
                                    s.mark_dirty(cx);
                                });
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("review-refresh")
                            .xsmall()
                            .ghost()
                            .icon(Icon::new(gpui_kit::assets::IconName::RefreshCw))
                            .label("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_all(cx))),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    h_resizable("review-layout")
                        .on_resize(move |state, _, cx| {
                            if let Some(w) = state.read(cx).sizes().first().copied() {
                                session.update(cx, |s, cx| {
                                    s.workspace.ui.review_list_width = f32::from(w);
                                    s.mark_dirty(cx);
                                });
                            }
                        })
                        .child(
                            resizable_panel()
                                .size(px(ui.review_list_width))
                                .size_range(px(220.)..px(700.))
                                .child(
                                    div()
                                        .size_full()
                                        .border_r_1()
                                        .border_color(cx.theme().border)
                                        .child(self.render_list(cx)),
                                ),
                        )
                        .child(resizable_panel().child(self.render_preview(cx))),
                ),
            )
    }
}
