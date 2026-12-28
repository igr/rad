//! Review: changed, untracked and conflicted files grouped by worktree, and Commit of the files
//! the owner checks.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui_kit::assets::IconName;
use gpui_kit::base::{ElementExt as _, SelectableText};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, StyledExt as _,
    WindowExt as _,
    button::Button,
    checkbox::Checkbox,
    diff::{Diff, DiffEvent, DiffFile, DiffLineRange, DiffMode, DiffSide, DiffState},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    label::Label,
    list as kit_list,
    native_menu::NativeMenu,
    notification::Notification,
    resizable::{h_resizable, resizable_panel},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::branch::{self, BranchOutcome, DEFAULT_BASES};
use super::checks::{Checks, can_check, checkable, pick};
use super::commit;
use super::discard;
use super::git::{self, Category, PATCH_LIMIT, WorktreeInfo};
use super::history::{
    self, CheckoutTarget, CommitChanges, CommitDetails, HISTORY_LIMIT, HistoryOutcome, RefKind,
    TreeCommit, TreeLine, TreePick,
};
use super::message;
use super::model::{Change, ChangeKind, changes};
use super::push::{self, BranchLists, BranchTip};
use super::status::{BranchInfo, GitPath};
use crate::app::hex_colors::{DiffColor, diff_colors, diff_highlights};
use crate::app::layout::{FittedLayout, SIDE_MIN, fit_sides, view_width};
use crate::app::picture::{
    PictureSource, Zoom, fit_scale, free_picture, picture_element, picture_size, zoom_buttons,
};
use crate::app::ui::{self, fit_labels, small_button_width};
use crate::app::{
    CommitChecked, CopyPath, CreatePullRequest, FitPicture, ForcePushBranch, NewOrCheckout,
    NextChange, OpenInBrowse, PICTURE_CONTEXT, PreviousChange, PullBranch, PushBranch,
    REVIEW_CONTEXT, RevealInFinder, ShowBranchCommits, ShowUncommitted, ToggleDiffLayout,
    ToggleEditMode, ToggleTree, UpdateBranch, ZoomInPicture, ZoomOutPicture,
};
use crate::browse::document::{DocUri, GitRev, image_format, is_image, is_svg};
use crate::browse::{BrowseView, Reveal};
use crate::config::CommitMessage;
use crate::projects::model::{ProjectId, ReviewMode, ViewKind};
use crate::projects::session::{Discovery, Session, SessionEvent};

#[derive(Clone)]
enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    fn from_result(result: anyhow::Result<T>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(e) => Self::Failed(format!("{e:#}")),
        }
    }
}

impl Load<BranchOutcome> {
    /// The merge base and the tip of a loaded comparison, for a row's patch.
    fn range(&self) -> Option<(String, String)> {
        match self {
            Load::Ready(BranchOutcome::Ready(d)) => Some((d.merge_base.clone(), d.head.clone())),
            _ => None,
        }
    }

    /// The rows of the comparison; none when it gave a note or failed. `None` while it loads.
    fn rows(&self) -> Option<&[Change]> {
        match self {
            Load::Loading => None,
            Load::Ready(BranchOutcome::Ready(d)) => Some(&d.changes[..]),
            Load::Ready(BranchOutcome::Note(_)) | Load::Failed(_) => Some(&[]),
        }
    }
}

impl Load<CommitChanges> {
    /// The files of a commit; none when reading them failed. `None` while it loads.
    fn rows(&self) -> Option<&[Change]> {
        match self {
            Load::Loading => None,
            Load::Ready(c) => Some(&c.changes[..]),
            Load::Failed(_) => Some(&[]),
        }
    }
}

/// Review's Tree: the history of the shown worktree, or of its picked branch.
struct TreeState {
    worktree: PathBuf,
    pick: TreePick,
    history: Load<HistoryOutcome>,
    /// A read is running; `again` asks for one more after it (a rebase or fetch changes the Git
    /// folders many times).
    reading: bool,
    again: bool,
    _task: Option<Task<()>>,
}

/// The commit the list shows after a click in the Tree.
struct ShownCommit {
    worktree: PathBuf,
    id: String,
    changes: Load<CommitChanges>,
    details: Load<CommitDetails>,
    /// The commit details show the whole message, not only its first lines.
    message_expanded: bool,
    /// × closed the commit details; a click on the commit in the Tree opens them again.
    details_closed: bool,
    _task: Option<Task<()>>,
}

impl ShownCommit {
    /// The parent and the commit, for a row's patch.
    fn range(&self) -> Option<(String, String)> {
        match &self.changes {
            Load::Ready(c) => Some((c.parent.clone(), self.id.clone())),
            _ => None,
        }
    }
}

/// The branch the list shows after a click in the branch list: what it changed since the base.
struct ShownBranch {
    worktree: PathBuf,
    /// The full ref name, such as `refs/heads/main`.
    name: String,
    diff: Load<BranchOutcome>,
    /// A read is running; `again` asks for one more after it (the base or the Git folders changed
    /// meanwhile).
    reading: bool,
    again: bool,
    _task: Option<Task<()>>,
}

/// Tree menu: Branch commits compares against this commit from now on.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct UseAsBase {
    worktree: PathBuf,
    id: String,
}

/// Tree menu and branch list menu: copies a commit id or a branch name.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct CopyText {
    text: String,
}

/// Branch list menu: the Tree shows the graph of this branch, a full ref name.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct ShowInTree {
    name: String,
}

/// Branch list menu: checks out the branch `name` of `worktree` and takes the uncommitted changes
/// along.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct SwitchBranch {
    worktree: PathBuf,
    name: String,
}

/// Branch list menu: brings the local branch `name` of `worktree` up to date with the remote
/// branch it follows, without a checkout.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct FastForwardBranch {
    worktree: PathBuf,
    name: String,
}

/// Branch list menu: deletes the local branch `name` of `worktree`, after a dialog.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct DeleteBranch {
    worktree: PathBuf,
    name: String,
}

/// Tree menu: copies the commit's whole message.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct CopyCommitMessage {
    worktree: PathBuf,
    id: String,
}

/// Tree menu: opens the commit's page on GitHub.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct OpenOnGitHub {
    url: String,
}

/// List menu: opens the row's file in Browse, as a click on the row and Open in Browse do, or with
/// `edit` as a click on the row and ⌘E do.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct OpenRowInBrowse {
    worktree: PathBuf,
    change: Change,
    edit: bool,
}

/// List menu: Add to Git of an Untracked row's files; `None` for all of them.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct AddRows {
    worktree: PathBuf,
    paths: Option<Vec<GitPath>>,
}

/// List menu: Discard of a row's files; `None` for all of the category.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct DiscardRows {
    worktree: PathBuf,
    category: Category,
    paths: Option<Vec<GitPath>>,
}

/// List menu: Copy Diff of a row's files; `None` for all of the category.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
pub(crate) struct CopyDiff {
    pub(crate) worktree: PathBuf,
    pub(crate) category: Category,
    pub(crate) paths: Option<Vec<GitPath>>,
}

/// Copy Diff copies at most this much; the rest is cut with a note.
const COPY_LIMIT: usize = 16 * 1024 * 1024;

/// Copy Diff of a list row's files (`None`: the whole category). A conflict has none: RAD shows
/// no diff of one.
fn copy_diff(worktree: &Path, category: Category, paths: Option<Vec<GitPath>>) -> Option<CopyDiff> {
    (category != Category::Conflicted).then(|| CopyDiff {
        worktree: worktree.to_path_buf(),
        category,
        paths,
    })
}

/// List menu: Add to .gitignore of an Untracked file.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct IgnoreFile {
    worktree: PathBuf,
    path: GitPath,
}

/// The menu item that adds the files of a list row of `category` to Git. `group`: the row of the
/// whole category.
fn add_label(category: Category, group: bool) -> Option<&'static str> {
    (category == Category::Untracked).then_some(if group {
        "Add All to Git"
    } else {
        "Add to Git"
    })
}

/// The menu item that discards the files of a list row of `category`. `group`: the row of the
/// whole category.
fn discard_label(category: Category, group: bool) -> Option<&'static str> {
    Some(match (category, group) {
        (Category::Changes, false) => "Discard Changes",
        (Category::Untracked, false) => "Discard",
        (Category::Changes | Category::Untracked, true) => "Discard All",
        _ => return None,
    })
}

/// The branches of the Tree's branch list for the shown worktree, while the Tree is open.
struct BranchesState {
    worktree: PathBuf,
    lists: Load<Arc<BranchLists>>,
    /// Why the last fetch failed.
    fetch_error: Option<String>,
    _read: Option<Task<()>>,
}

/// A row of the Tree's branch list.
#[derive(Clone)]
struct PickRow {
    pick: TreePick,
    /// What the search matches: `main` or `origin/main`.
    title: SharedString,
    /// The name the row shows: without `origin/`.
    name: SharedString,
    subject: SharedString,
    when: SharedString,
    /// The row has a HEAD pill and the name in a branch's pill, as the Tree's badges.
    checked_out: bool,
    /// The remote branch that the local branch follows: `origin/main`.
    upstream: Option<SharedString>,
}

/// A group of the branch list: Local or Origin.
struct BranchGroup {
    name: &'static str,
    rows: Vec<PickRow>,
}

/// What the branch list shows of its groups.
#[derive(Default)]
struct BranchSections {
    open: Vec<BranchSection>,
    /// The collapsed groups after the last open one.
    after: Vec<&'static str>,
}

/// An open group with rows.
struct BranchSection {
    /// The collapsed groups just before this one, then this one.
    headers: Vec<&'static str>,
    rows: Vec<PickRow>,
}

impl PickRow {
    /// Two lines: the name and the age, or `buttons` in place of the age, then the subject and, for
    /// what the Tree shows, a check. The kit's own check would take its width from the names of all
    /// rows. All rows have one height, as the kit's list needs.
    fn render(&self, picked: bool, buttons: Option<AnyElement>, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = crate::config::colors(cx);
        let muted = theme.muted_foreground;
        let pill = |l: Label, bg, fg| l.px_1().rounded(theme.radius).bg(bg).text_color(fg);
        let name = Label::new(self.name.clone()).text_sm().min_w_0().truncate();
        let name = if self.checked_out {
            h_flex()
                .gap_1()
                .min_w_0()
                .child(pill(
                    Label::new("HEAD").text_sm().flex_none(),
                    colors.head_badge,
                    colors.head_badge_foreground,
                ))
                .child(pill(
                    name,
                    colors.branch_badge,
                    colors.branch_badge_foreground,
                ))
                .into_any_element()
        } else {
            name.into_any_element()
        };
        v_flex()
            .h(rems(2.5))
            .justify_center()
            .child(h_flex().gap_2().child(name).child(div().flex_1()).child(
                buttons.unwrap_or_else(|| {
                    let when = Label::new(self.when.clone()).text_xs().text_color(muted);
                    when.flex_none().into_any_element()
                }),
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Label::new(self.subject.clone())
                            .text_xs()
                            .text_color(muted)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .when(picked, |h| {
                        h.child(Icon::new(IconName::Check).small().text_color(muted))
                    }),
            )
    }
}

/// The rows of the Tree's branch list, or of the Base Branch dialog, in their groups, as the
/// search and the collapsed groups leave them. A row goes across the list's width, the Tree's pick
/// or the base has a check, and a group's name is on a tint: a click on it collapses or opens the
/// group.
struct BranchRows {
    groups: Vec<BranchGroup>,
    /// What was typed: new rows come in matching it.
    query: String,
    /// The names of the collapsed groups.
    collapsed: HashSet<&'static str>,
    shown: BranchSections,
    /// What the Tree shows, or the base.
    pick: TreePick,
    /// What shows in place of the rows while the branches are read, or why that failed. The search
    /// field stays on screen, so it keeps the focus that Branches gives it.
    note: Option<SharedString>,
    /// Review, which shows the right-click menu of a row.
    view: WeakEntity<ReviewView>,
    /// In a dialog: the row for what was typed. A dialog's rows have no menu and no double click.
    typed: Option<TypedRow>,
    /// The row with the list's cursor, and the row under the pointer.
    selected: Option<IndexPath>,
    hovered: Option<IndexPath>,
    /// For the buttons of a row: the worktree of the rows, its checked-out branch, and whether a
    /// Git action runs.
    worktree: Option<PathBuf>,
    current: Option<String>,
    busy: bool,
}

/// The last group of a dialog's branch list, for what was typed; `None` when that gets no row.
type TypedRow = fn(&[BranchGroup], &str) -> Option<BranchSection>;

/// A dialog with the branches as Branches lists them and a row for what was typed. A click or Enter
/// on a row closes it. Base Branch and New/Checkout differ only in these parts.
struct BranchDialog<T> {
    title: &'static str,
    placeholder: &'static str,
    typed: TypedRow,
    /// What a row stands for.
    choice: fn(&BranchRows, IndexPath) -> Option<T>,
    /// What is done with the choice in the worktree.
    run: fn(&mut ReviewView, PathBuf, T, &mut Window, &mut Context<ReviewView>),
}

impl BranchRows {
    fn new(groups: Vec<BranchGroup>, view: WeakEntity<ReviewView>) -> Self {
        let mut rows = Self {
            groups: Vec::new(),
            query: String::new(),
            collapsed: HashSet::new(),
            shown: BranchSections::default(),
            pick: TreePick::HeadAndLocal,
            note: None,
            view,
            typed: None,
            selected: None,
            hovered: None,
            worktree: None,
            current: None,
            busy: false,
        };
        rows.set_rows(groups);
        rows
    }

    /// New rows, matching what was typed.
    fn set_rows(&mut self, groups: Vec<BranchGroup>) {
        self.groups = groups;
        self.sync_shown();
    }

    fn sync_shown(&mut self) {
        self.shown = branch_sections(&self.groups, &self.query, &self.collapsed);
        if let Some(typed) = self.typed {
            self.shown.open.extend(typed(&self.groups, &self.query));
        }
    }

    /// Collapses the group `name`, or opens it.
    fn toggle(&mut self, name: &'static str) {
        if !self.collapsed.remove(name) {
            self.collapsed.insert(name);
        }
        self.sync_shown();
    }

    fn row(&self, ix: IndexPath) -> Option<&PickRow> {
        self.shown.open.get(ix.section)?.rows.get(ix.row)
    }

    fn position(&self, pick: &TreePick) -> Option<IndexPath> {
        self.shown.open.iter().enumerate().find_map(|(section, s)| {
            let row = s.rows.iter().position(|r| r.pick == *pick)?;
            Some(IndexPath::default().section(section).row(row))
        })
    }

    fn pick_at(&self, ix: IndexPath) -> Option<TreePick> {
        self.row(ix).map(|r| r.pick.clone())
    }

    /// The branch that is the base: the saved one, else `main`, then `master`. A saved tag or
    /// commit has no row.
    fn base_pick(&self, saved: Option<&str>) -> Option<TreePick> {
        let named = |name: &str| {
            let row = all_rows(&self.groups).find(|r| r.title == name)?;
            Some(row.pick.clone())
        };
        match saved {
            Some(base) => named(base),
            None => DEFAULT_BASES.into_iter().find_map(named),
        }
    }

    /// The base to save for a row; empty for the default one.
    fn base_at(&self, ix: IndexPath) -> Option<String> {
        let row = self.row(ix)?;
        let default = self.base_pick(None).as_ref() == Some(&row.pick);
        Some(if default {
            String::new()
        } else {
            row.title.to_string()
        })
    }

    /// What the New/Checkout dialog does for a row: checks out its branch, or creates the typed one.
    fn checkout_at(&self, ix: IndexPath) -> Option<RemoteAction> {
        let row = self.row(ix)?;
        let name = row.name.to_string();
        let listed = all_rows(&self.groups).any(|r| r.pick == row.pick);
        Some(if listed {
            RemoteAction::Checkout(CheckoutTarget::Branch(name))
        } else {
            RemoteAction::NewBranch(name)
        })
    }

    /// Where the cursor starts: on the first match of what was typed, or, with nothing typed, on
    /// the row of `pick`.
    fn cursor(&self, pick: &TreePick) -> Option<IndexPath> {
        if self.query.is_empty() {
            self.position(pick)
        } else {
            Some(IndexPath::default())
        }
    }

    /// Checkout, Switch and Update of the row `ix` while it has the cursor or is under the pointer,
    /// as its menu has them. The rows of the checked-out branch keep their age, as none of the
    /// three does anything there, and a dialog's rows have no buttons.
    fn buttons_at(&self, ix: IndexPath) -> Vec<BranchItem> {
        let at = |row: Option<IndexPath>| row.is_some_and(|row| row.eq_row(ix));
        let shown = self.typed.is_none() && (at(self.selected) || at(self.hovered));
        let row = self.row(ix).filter(|_| shown);
        let Some((row, target)) = row.and_then(|r| Some((r, branch_target(&r.pick)?))) else {
            return Vec::new();
        };
        let current = self.current.as_deref();
        if current == Some(target.name.as_str()) {
            return Vec::new();
        }
        let items = branch_items(&target, current, self.busy, false, row.upstream.is_some());
        let button = |i: &BranchItem| {
            matches!(
                i,
                BranchItem::Checkout { .. } | BranchItem::Switch { .. } | BranchItem::Update { .. }
            )
        };
        items.into_iter().filter(button).collect()
    }

    /// The buttons of `items` on `row`, with the names of the menu's items as tooltips; `None`
    /// without items, so that the row keeps its age. A click runs the item's action, as the menu
    /// does, and does not pick the row.
    fn render_buttons(&self, row: &PickRow, items: &[BranchItem]) -> Option<AnyElement> {
        let target = branch_target(&row.pick).filter(|_| !items.is_empty())?;
        let worktree = self.worktree.as_ref()?;
        let buttons = items.iter().filter_map(|&item| {
            let (kind, off) = match item {
                BranchItem::Checkout { off } => ("checkout", off),
                BranchItem::Switch { off } => ("switch", off),
                BranchItem::Update { off } => ("update", off),
                _ => return None,
            };
            let upstream = row.upstream.as_deref();
            let (label, icon, action) = branch_command(item, &target, worktree, upstream)?;
            let view = self.view.clone();
            let button = ui::line_button(SharedString::from(format!("{kind}-{}", row.title)))
                .icon(Icon::new(icon))
                .tooltip(label)
                .disabled(off)
                .on_click(move |_, window, cx| {
                    let action = action.boxed_clone();
                    let _ = view.update(cx, |this, cx| this.run_branch_action(action, window, cx));
                });
            Some(button)
        });
        let buttons = h_flex()
            .id("branch-buttons")
            .flex_none()
            .gap_0p5()
            .children(buttons)
            .on_click(|_, _, cx| cx.stop_propagation());
        Some(buttons.into_any_element())
    }

    /// The lines with the names of `groups`. While something is typed, matches show in collapsed
    /// groups too, so the lines have no arrow and take no click.
    fn headers(
        &self,
        groups: &[&'static str],
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> Option<Div> {
        if groups.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let searching = !self.query.is_empty();
        let lines = groups.iter().map(|&name| {
            let arrow = if self.collapsed.contains(name) {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            };
            h_flex()
                .id(name)
                .w_full()
                .px_3()
                .py_0p5()
                .gap_1()
                .bg(theme.foreground.opacity(0.06))
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(Icon::new(arrow).xsmall().when(searching, |i| i.invisible()))
                .child(name)
                .when(!searching, |h| {
                    h.on_click(cx.listener(move |list, _, window, cx| {
                        let cursor = list.selected_index();
                        let cursor = cursor.and_then(|ix| list.delegate().pick_at(ix));
                        list.delegate_mut().toggle(name);
                        let ix = cursor.and_then(|pick| list.delegate().position(&pick));
                        list.set_selected_index(ix, window, cx);
                        cx.notify();
                    }))
                })
        });
        Some(v_flex().w_full().children(lines))
    }
}

impl kit_list::ListDelegate for BranchRows {
    type Item = kit_list::ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        _: &mut Context<kit_list::ListState<Self>>,
    ) -> Task<()> {
        self.query = query.to_string();
        self.hovered = None;
        self.sync_shown();
        Task::ready(())
    }

    fn sections_count(&self, _: &App) -> usize {
        self.shown.open.len()
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        self.shown.open.get(section).map_or(0, |s| s.rows.len())
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> Option<kit_list::ListItem> {
        let row = self.row(ix)?;
        let (view, pick) = (self.view.clone(), row.pick.clone());
        let (shown, double) = (self.view.clone(), row.pick.clone());
        let picked = row.pick == self.pick;
        let buttons = self.render_buttons(row, &self.buttons_at(ix));
        let item = kit_list::ListItem::new(SharedString::from(format!("branch-{}", row.title)))
            .confirmed(picked)
            .child(row.render(picked, buttons, cx));
        if self.typed.is_some() {
            return Some(item);
        }
        let item = item
            .on_hover(cx.listener(move |list, hovered: &bool, _, cx| {
                let rows = list.delegate_mut();
                if *hovered {
                    rows.hovered = Some(ix);
                } else if rows.hovered == Some(ix) {
                    rows.hovered = None;
                } else {
                    return;
                }
                cx.notify();
            }))
            // The first click picks the row. The second one stops here: the list would pick it
            // again.
            .on_click(move |ev, window, cx| {
                if ev.click_count() == 2 {
                    cx.stop_propagation();
                    let _ =
                        shown.update(cx, |this, cx| this.show_in_tree(double.clone(), window, cx));
                }
            })
            .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                cx.stop_propagation();
                let _ = view.update(cx, |this, cx| {
                    this.show_branch_menu(&pick, ev.position, window, cx)
                });
            });
        Some(item)
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> Option<impl IntoElement> {
        self.headers(&self.shown.open.get(section)?.headers, cx)
    }

    /// The collapsed groups after the last open one.
    fn render_section_footer(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let last = section + 1 == self.shown.open.len();
        self.headers(if last { &self.shown.after } else { &[] }, cx)
    }

    /// All groups are collapsed, or nothing matches what was typed.
    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> impl IntoElement {
        self.headers(&self.shown.after, cx).unwrap_or_else(|| {
            h_flex()
                .size_full()
                .justify_center()
                .text_color(cx.theme().muted_foreground.opacity(0.6))
                .child(Icon::new(IconName::Inbox).size_12())
        })
    }

    fn loading(&self, _: &App) -> bool {
        self.note.is_some()
    }

    fn render_loading(
        &mut self,
        _: &mut Window,
        cx: &mut Context<kit_list::ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .p_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .children(self.note.clone())
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<kit_list::ListState<Self>>,
    ) {
        self.selected = ix;
    }
}

/// Puts the branch list's cursor on the first match of what was typed, or on the row of `pick`.
/// Without such a row, the list has no cursor and is at its top.
fn place_branch_cursor(
    list: &mut kit_list::ListState<BranchRows>,
    pick: &TreePick,
    window: &mut Window,
    cx: &mut Context<kit_list::ListState<BranchRows>>,
) {
    let ix = list.delegate().cursor(pick);
    list.set_selected_index(ix, window, cx);
    list.scroll_to_item(ix.unwrap_or_default(), ScrollStrategy::Top, window, cx);
}

/// What the right panel shows after a click on Tree (`branches` false) or Branches, from what it
/// shows: `Some(false)` the graph, `Some(true)` the branch list, `None` nothing (closed). A button
/// opens the panel on its own view, switches to it, or closes the panel when it shows it already.
fn panel_after(shown: Option<bool>, branches: bool) -> Option<bool> {
    (shown != Some(branches)).then_some(branches)
}

/// What the branch list shows in place of its rows: that the branches are read, or why that
/// failed; `None` once they are read. `lists`: the branches of the Tree's worktree, if any.
fn branch_note(lists: Option<&Load<Arc<BranchLists>>>) -> Option<SharedString> {
    match lists {
        Some(Load::Ready(_)) => None,
        Some(Load::Failed(e)) => Some(format!("Reading the branches failed: {e}").into()),
        Some(Load::Loading) | None => Some("Reading the branches…".into()),
    }
}

/// The pick as the Tree's line names it: `main`, `origin/main`, or All local branches.
fn pick_title(pick: &TreePick) -> String {
    match pick {
        TreePick::HeadAndLocal => "All local branches".to_string(),
        TreePick::Branch(r) => r
            .strip_prefix("refs/heads/")
            .or_else(|| r.strip_prefix("refs/remotes/"))
            .unwrap_or(r)
            .to_string(),
    }
}

/// The branch list's groups: the local branches, then origin's.
fn picker_groups(
    local: &[BranchTip],
    origin: &[BranchTip],
    checked_out: Option<&str>,
) -> Vec<BranchGroup> {
    let row = |pick, title: String, tip: &BranchTip, checked_out| PickRow {
        pick,
        title: title.into(),
        name: tip.name.clone().into(),
        subject: tip.subject.clone().into(),
        when: tip.when.clone().into(),
        checked_out,
        upstream: tip.upstream.clone().map(Into::into),
    };
    let local = local.iter().map(|t| {
        let head = checked_out == Some(t.name.as_str());
        row(TreePick::local(&t.name), t.name.clone(), t, head)
    });
    let mut groups = vec![BranchGroup {
        name: "Local",
        rows: local.collect(),
    }];
    if !origin.is_empty() {
        let origin = origin.iter().map(|t| {
            row(
                TreePick::origin(&t.name),
                format!("origin/{}", t.name),
                t,
                false,
            )
        });
        groups.push(BranchGroup {
            name: "Origin",
            rows: origin.collect(),
        });
    }
    groups
}

/// What the branch list shows of `groups`: the rows that match `query`, without the groups in
/// `collapsed` while nothing is typed. The kit draws no header for a group without rows, so the
/// name of a collapsed group goes with the next open group, or after the last one.
fn branch_sections(
    groups: &[BranchGroup],
    query: &str,
    collapsed: &HashSet<&'static str>,
) -> BranchSections {
    let query = query.to_lowercase();
    let mut shown = BranchSections::default();
    for g in groups {
        let matches = |r: &&PickRow| r.title.to_lowercase().contains(&query);
        let rows: Vec<_> = g.rows.iter().filter(matches).cloned().collect();
        if rows.is_empty() {
            continue;
        }
        shown.after.push(g.name);
        if !query.is_empty() || !collapsed.contains(g.name) {
            let headers = std::mem::take(&mut shown.after);
            shown.open.push(BranchSection { headers, rows });
        }
    }
    shown
}

fn all_rows(groups: &[BranchGroup]) -> impl Iterator<Item = &PickRow> {
    groups.iter().flat_map(|g| &g.rows)
}

/// In Base Branch, what was typed may be a tag or a commit. A listed branch and text that cannot be
/// a base get no row of their own.
fn typed_base(groups: &[BranchGroup], query: &str) -> Option<BranchSection> {
    if all_rows(groups).any(|r| r.title == query) || branch::check_base(query).is_err() {
        return None;
    }
    Some(typed_section("Tag or commit", query, "Use as the base"))
}

/// In New/Checkout, what was typed may be the name of a new branch. A name that a listed branch has
/// gets no row of its own. Git says which names it does not allow.
fn typed_branch(groups: &[BranchGroup], query: &str) -> Option<BranchSection> {
    let listed = all_rows(groups).any(|r| r.title == query || r.name == query);
    if listed || query.is_empty() {
        return None;
    }
    Some(typed_section(
        "New branch",
        query,
        "Create at the checked-out commit. Uncommitted changes stay in the files.",
    ))
}

/// The group `header` with one row, which names what was typed and what the row does.
fn typed_section(header: &'static str, query: &str, what: &'static str) -> BranchSection {
    let typed = SharedString::from(query.to_string());
    BranchSection {
        headers: vec![header],
        rows: vec![PickRow {
            pick: TreePick::Branch(query.to_string()),
            title: typed.clone(),
            name: typed,
            subject: what.into(),
            when: "".into(),
            checked_out: false,
            upstream: None,
        }],
    }
}

/// Whether the picker still lists `pick`: a branch that a fetch removed is no longer listed.
fn listed(pick: &TreePick, lists: &BranchLists) -> bool {
    *pick == TreePick::HeadAndLocal
        || lists
            .local
            .iter()
            .any(|t| TreePick::local(&t.name) == *pick)
        || lists
            .origin
            .iter()
            .any(|t| TreePick::origin(&t.name) == *pick)
}

/// The branch of a row of the branch list, for its right-click menu.
#[derive(Clone, Debug, PartialEq)]
struct BranchTarget {
    /// The full ref name, as the Tree's pick has it.
    full: String,
    /// As the list names it: `main`, or `origin/main`.
    title: String,
    /// Without `origin/`: what Checkout and Delete Branch take.
    name: String,
    /// A local branch, not one of origin's.
    local: bool,
}

/// The branch of `pick`; `None` for HEAD and the local branches.
fn branch_target(pick: &TreePick) -> Option<BranchTarget> {
    let TreePick::Branch(full) = pick else {
        return None;
    };
    let (name, local) = match full.strip_prefix("refs/heads/") {
        Some(name) => (name, true),
        None => (full.strip_prefix("refs/remotes/origin/")?, false),
    };
    Some(BranchTarget {
        full: full.clone(),
        title: pick_title(pick),
        name: name.to_string(),
        local,
    })
}

/// An item of the right-click menu of a branch row.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BranchItem {
    Checkout { off: bool },
    Switch { off: bool },
    Update { off: bool },
    ShowInTree,
    UseAsBase,
    CopyName,
    OpenOnGitHub,
    Separator,
    Delete { off: bool },
}

/// The right-click menu of a branch row, in its order; its Checkout, Switch and Update are also the
/// row's buttons. `current`: the checked-out branch; `busy`:
/// a Git action runs; `github`: origin is on GitHub; `upstream`: the local branch follows a remote
/// branch. Checkout, Switch, Update and Delete Branch are off for the checked-out branch and while
/// a Git action runs, and Update also without a remote branch. Only origin's branches have a page on
/// GitHub, and only local branches can be updated and deleted: deleting origin's would delete it
/// for everyone.
fn branch_items(
    target: &BranchTarget,
    current: Option<&str>,
    busy: bool,
    github: bool,
    upstream: bool,
) -> Vec<BranchItem> {
    let off = busy || current == Some(target.name.as_str());
    let mut items = vec![
        BranchItem::Checkout { off },
        BranchItem::Switch { off },
        BranchItem::Separator,
    ];
    if target.local {
        items.push(BranchItem::Update {
            off: off || !upstream,
        });
    }
    items.extend([
        BranchItem::ShowInTree,
        BranchItem::UseAsBase,
        BranchItem::CopyName,
    ]);
    if target.local {
        items.extend([BranchItem::Separator, BranchItem::Delete { off }]);
    } else if github {
        items.push(BranchItem::OpenOnGitHub);
    }
    items
}

/// The name, icon and action of Checkout, Switch and Update for the branch `target` of
/// `worktree`, in its menu and on its row; `None` for the other items. `upstream`: the remote branch
/// that the local branch follows.
fn branch_command(
    item: BranchItem,
    target: &BranchTarget,
    worktree: &Path,
    upstream: Option<&str>,
) -> Option<(String, IconName, Box<dyn Action>)> {
    let (worktree, name) = (worktree.to_path_buf(), target.name.clone());
    match item {
        BranchItem::Checkout { .. } => {
            let target = CheckoutTarget::Branch(name);
            let (label, icon) = (checkout_label(&target), checkout_icon(&target));
            Some((label, icon, Box::new(CheckoutRef { target })))
        }
        BranchItem::Switch { .. } => {
            let label = format!("Switch to {name}");
            let switch = SwitchBranch { worktree, name };
            Some((label, IconName::ArrowRightLeft, Box::new(switch)))
        }
        BranchItem::Update { .. } => {
            let label = match upstream {
                Some(upstream) => format!("Update from {upstream}"),
                None => "Update from Upstream".to_string(),
            };
            let update = FastForwardBranch { worktree, name };
            Some((label, IconName::CloudDownload, Box::new(update)))
        }
        _ => None,
    }
}

/// What the Delete Branch dialog says: how many commits only the branch `name` has (`own`), which
/// go with it.
fn delete_note(name: &str, own: usize) -> String {
    match own {
        0 => format!(
            "No commit is lost: all commits of {name} are also on another branch or under a tag."
        ),
        1 => format!("1 commit is only on {name}. Deleting the branch loses it."),
        n => format!("{n} commits are only on {name}. Deleting the branch loses them."),
    }
}

/// The Tree's menu and the commit details: check out a branch or a tag.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = review, no_json)]
struct CheckoutRef {
    target: CheckoutTarget,
}

struct WorktreeReview {
    info: WorktreeInfo,
    projects: Vec<ProjectId>,
    status: Load<(BranchInfo, Arc<[Change]>)>,
    /// The branch comparison of the current mode; not computed in Uncommitted mode.
    branch: Load<BranchOutcome>,
    /// Origin's GitHub page, such as `https://github.com/owner/repo`.
    github: Option<String>,
    refreshing: bool,
    /// Another refresh was requested while one was running.
    pending: bool,
    _task: Option<Task<()>>,
    /// What Review showed of it when another project was selected, to show it again.
    kept: Option<Shown>,
}

impl WorktreeReview {
    /// Review shows only the worktree of the selected project.
    fn shown_for(&self, selected: Option<ProjectId>) -> bool {
        selected.is_some_and(|p| self.projects.contains(&p))
    }

    /// The loaded rows that `category` belongs to. `None` while they are loading.
    fn list_for(&self, category: Category) -> Option<&[Change]> {
        if !is_branch(category) {
            return match &self.status {
                Load::Ready((_, list)) => Some(&list[..]),
                _ => None,
            };
        }
        self.branch.rows()
    }
}

/// A ref name as a badge, in the colors of its kind (the Tree and the commit details). A branch
/// of origin is only outlined, in the color of a branch. Every badge has a border, so all are
/// as high.
fn ref_badge(
    name: String,
    kind: RefKind,
    theme: &gpui_kit::component::Theme,
    colors: &crate::config::Colors,
) -> Div {
    let badge = div()
        .px_1()
        .rounded(theme.radius)
        .border_1()
        .text_xs()
        .truncate();
    let (bg, fg) = match kind {
        RefKind::Head => (colors.head_badge, colors.head_badge_foreground),
        RefKind::Branch => (colors.branch_badge, colors.branch_badge_foreground),
        RefKind::Remote => {
            return badge
                .border_color(colors.branch_badge)
                .text_color(theme.foreground)
                .child(name);
        }
        RefKind::Tag => (colors.tag_badge, colors.tag_badge_foreground),
    };
    badge.border_color(bg).bg(bg).text_color(fg).child(name)
}

/// The text of a Checkout menu item or button.
fn checkout_label(target: &CheckoutTarget) -> String {
    match target {
        CheckoutTarget::Branch(name) => format!("Checkout {name}"),
        CheckoutTarget::Tag(name) => format!("Checkout Tag {name}"),
    }
}

/// The icon of a Checkout menu item: a branch, or a tag.
fn checkout_icon(target: &CheckoutTarget) -> IconName {
    match target {
        CheckoutTarget::Branch(_) => IconName::GitBranch,
        CheckoutTarget::Tag(_) => IconName::Tag,
    }
}

/// The row of the change that ↓ (`forward`) or ↑ selects: the next or the previous one, or with no
/// change selected the first or the last one. `None` at either end.
fn step_change(rows: &[Row], forward: bool) -> Option<usize> {
    let changes: Vec<(usize, bool)> = rows
        .iter()
        .enumerate()
        .filter_map(|(ix, row)| match row {
            Row::Change { selected, .. } => Some((ix, *selected)),
            _ => None,
        })
        .collect();
    let at = changes.iter().position(|(_, selected)| *selected);
    let next = match (at, forward) {
        (None, true) => 0,
        (None, false) => changes.len().checked_sub(1)?,
        (Some(at), true) => at + 1,
        (Some(at), false) => at.checked_sub(1)?,
    };
    changes.get(next).map(|(ix, _)| *ix)
}

fn is_branch(category: Category) -> bool {
    category == Category::BranchCommits
}

/// Rows of a commit of the Tree or of a branch of the branch list, which are read apart from the
/// status.
fn is_snapshot(category: Category) -> bool {
    matches!(category, Category::Commit | Category::Branch)
}

/// A worktree that is selected again shows its commit again (`None`: its branch, or the mode's
/// rows), but not when the Tree was closed meanwhile, or when the commit was still being read: the
/// result of that read is lost.
fn shows_again(commit: Option<&ShownCommit>, tree_open: bool) -> bool {
    tree_open && commit.is_none_or(|c| c.changes.rows().is_some())
}

/// Rows of a comparison between two commits (Branch commits, a commit of the Tree, a branch of the
/// branch list): their patch needs the two ids.
fn two_commits(category: Category) -> bool {
    matches!(
        category,
        Category::BranchCommits | Category::Commit | Category::Branch
    )
}

/// The lines of a commit message that the commit details show while it is collapsed.
const MESSAGE_LINES: usize = 6;

/// What the commit details show of a commit message, and the label of the button that expands or
/// collapses it. A message of up to `MESSAGE_LINES + 1` lines shows whole and has no button: the
/// button would take the line it saves.
fn message_view(message: &str, expanded: bool) -> (String, Option<String>) {
    let hidden = message.lines().count().saturating_sub(MESSAGE_LINES);
    if hidden < 2 {
        return (message.to_string(), None);
    }
    if expanded {
        return (message.to_string(), Some("Show less".into()));
    }
    let first = message.lines().take(MESSAGE_LINES).collect::<Vec<_>>();
    (first.join("\n"), Some(format!("Show {hidden} more lines")))
}

/// What the Commit button shows while it commits.
const COMMITTING: &str = "Committing…";

/// What the failure dialog of Use the last commit's message calls the action.
const LAST_MESSAGE: &str = "Reading the last commit's message";

/// The text of the popup of an action that worked, with the name of its worktree first.
fn done_note(name: &str, text: &str) -> String {
    format!("{name}: {text}")
}

/// The title of the failure dialog of `what` in the worktree `name`.
fn failure_title(what: &str, name: &str) -> String {
    format!("{what} failed in {name}")
}

/// The popup of an action on the worktree `name` that worked, or the failure dialog of `what`.
fn report(
    what: &str,
    name: &str,
    result: anyhow::Result<String>,
    window: &mut Window,
    cx: &mut App,
) {
    match result {
        Ok(text) => window.push_notification(Notification::success(done_note(name, &text)), cx),
        Err(e) => show_failure(failure_title(what, name), format!("{e:#}"), window, cx),
    }
}

/// The dialog of an action that failed: a red cross before the title, and the whole output of
/// Git or of the command. The last lines say what failed, so a long output opens at its end.
fn show_failure(title: String, text: String, window: &mut Window, cx: &mut App) {
    let title = SharedString::from(title);
    let scroll = ScrollHandle::new();
    scroll.scroll_to_bottom();
    window.open_alert_dialog(cx, move |alert, window, cx| {
        // At most half the window high, so only this text scrolls, not the dialog's body around
        // it.
        let max_h = window.viewport_size().height / 2.;
        alert
            .icon(Icon::new(IconName::CircleX).text_color(cx.theme().danger))
            .title(title.clone())
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("failure-output")
                            .max_h(max_h)
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .child(
                                Label::new(text.clone())
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .vertical_scrollbar(&scroll),
            )
    });
}

/// A write runs in Review (Commit, Discard…): the menus' write items are off meanwhile.
fn writing(view: &WeakEntity<ReviewView>, cx: &App) -> bool {
    view.upgrade().is_some_and(|v| v.read(cx).writing.is_some())
}

/// Adds the items that add the files of a list row to Git (`add_label`) and that discard them
/// (`discard_label`). `paths`: the row's files; `None` for the whole category.
fn write_items(
    mut menu: NativeMenu,
    worktree: &Path,
    category: Category,
    paths: Option<Vec<GitPath>>,
    off: bool,
) -> NativeMenu {
    if let Some(label) = add_label(category, paths.is_none()) {
        let action = AddRows {
            worktree: worktree.to_path_buf(),
            paths: paths.clone(),
        };
        menu = menu.menu_with_disabled(label, off, Box::new(action));
    }
    let Some(label) = discard_label(category, paths.is_none()) else {
        return menu;
    };
    let action = DiscardRows {
        worktree: worktree.to_path_buf(),
        category,
        paths,
    };
    menu.menu_with_disabled(label, off, Box::new(action))
}

/// Copy Path (`text`, the path from the worktree), Copy Diff (`diff`) and Reveal in Finder of
/// `full`, which is off when nothing is there.
fn copy_and_reveal(
    menu: NativeMenu,
    text: String,
    diff: Option<CopyDiff>,
    full: PathBuf,
) -> NativeMenu {
    let gone = full.symlink_metadata().is_err();
    let menu = menu.menu("Copy Path", Box::new(CopyPath { text }));
    let menu = match diff {
        Some(diff) => menu.menu("Copy Diff", Box::new(diff)),
        None => menu,
    };
    menu.menu_with_disabled(
        "Reveal in Finder",
        gone,
        Box::new(RevealInFinder { path: full }),
    )
}

/// Shows the menu of a row of Review's list. Its items go to the focused element, so Review takes
/// the focus first.
fn show_row_menu(
    view: &WeakEntity<ReviewView>,
    menu: NativeMenu,
    ev: &MouseDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    cx.stop_propagation();
    let _ = view.update(cx, |this, cx| this.focus.focus(window, cx));
    menu.show(ev.position, window, cx);
}

fn files(n: usize) -> String {
    if n == 1 {
        "1 file".into()
    } else {
        format!("{n} files")
    }
}

/// Why Generate is off, for its tooltip: no command in config.json, or no checked file.
fn generate_tooltip(configured: bool, some_checked: bool) -> Option<&'static str> {
    if !configured {
        Some("Set commit_message in config.json (see docs/setup.md)")
    } else if !some_checked {
        Some("Check the files to describe first")
    } else {
        None
    }
}

/// A base as Review shows it: a full commit id (from Use as Base) reads better short.
fn base_name(base: &str) -> &str {
    let full_id = base.len() >= 40 && base.bytes().all(|b| b.is_ascii_hexdigit());
    if full_id { &base[..7] } else { base }
}

fn commits_since(n: usize, base: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} commit{s} since {}", base_name(base))
}

/// What the list shows in place of the rows of a comparison with the base, and in which tone:
/// that it is read, why there is none, or that nothing changed. `None`: it has rows.
fn comparison_note(branch: &Load<BranchOutcome>) -> Option<(String, Tone)> {
    match branch {
        Load::Loading => Some(("Reading branch…".into(), Tone::Muted)),
        Load::Failed(e) => Some((format!("Branch comparison failed: {e}"), Tone::Danger)),
        Load::Ready(BranchOutcome::Note(text)) => Some((text.clone(), Tone::Warning)),
        Load::Ready(BranchOutcome::Ready(d)) if d.changes.is_empty() => {
            let what = if d.commits == 0 { "commits" } else { "changes" };
            let text = format!("No {what} since {}.", base_name(&d.base));
            Some((text, Tone::Muted))
        }
        Load::Ready(BranchOutcome::Ready(_)) => None,
    }
}

/// What a finished read of the shown branch does: (its result shows, one more read runs). The
/// result of a read that compared with an old base does not show. One more read runs when the Git
/// folders changed meanwhile (`again`), and for a new base.
fn after_read(same_base: bool, again: bool) -> (bool, bool) {
    (same_base, again || !same_base)
}

/// The badge of the branch that the list shows: its name as the branch list has it, in the
/// colors of a local branch or of a remote's.
fn branch_badge(name: &str) -> (String, RefKind) {
    let kind = if name.starts_with("refs/heads/") {
        RefKind::Branch
    } else {
        RefKind::Remote
    };
    (pick_title(&TreePick::Branch(name.to_string())), kind)
}

/// The base button of Review's top row.
#[derive(Debug, PartialEq)]
struct BaseButton {
    label: String,
    tooltip: String,
    /// No base to compare with, or the comparison failed: the button shows a warning.
    problem: bool,
}

fn base_button(branch: &Load<BranchOutcome>) -> BaseButton {
    let button = |label: &str, tooltip: String, problem| BaseButton {
        label: label.into(),
        tooltip,
        problem,
    };
    match branch {
        Load::Loading => button("base…", "Reading the branch…".into(), false),
        Load::Ready(BranchOutcome::Ready(d)) => BaseButton {
            label: format!("base: {}", base_name(&d.base)),
            tooltip: format!(
                "{}. Click to change the base.",
                commits_since(d.commits, &d.base)
            ),
            problem: false,
        },
        Load::Ready(BranchOutcome::Note(text)) => button("Choose base…", text.clone(), true),
        Load::Failed(e) => button(
            "Choose base…",
            format!("Branch comparison failed: {e}"),
            true,
        ),
    }
}

/// The checked-out branch of a worktree as Review shows it; empty while its status loads.
fn branch_text(w: &WorktreeReview) -> String {
    match &w.status {
        Load::Ready((b, _)) => match (&b.head, b.is_unborn()) {
            (_, true) => format!("{} (no commits yet)", b.head.clone().unwrap_or_default()),
            (Some(h), _) => h.clone(),
            (None, _) => "detached HEAD".into(),
        },
        _ => String::new(),
    }
}

/// Identity of the selected row: worktree, category and raw path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReviewSelection {
    pub worktree: PathBuf,
    pub category: Category,
    pub path: GitPath,
}

/// The row of `list` that `sel` selects. A file that moved to another group, such as from
/// Untracked to Changes after `git add`, is still the selected one.
fn selected_row<'a>(list: &'a [Change], sel: &ReviewSelection) -> Option<&'a Change> {
    let same_path = |c: &&Change| c.path == sel.path;
    list.iter()
        .find(|c| c.category == sel.category && same_path(c))
        .or_else(|| list.iter().find(same_path))
}

/// Rows shown per category before a "more" note (keeps huge untracked trees usable).
const MAX_ROWS_PER_CATEGORY: usize = 2000;

/// A row of a category's tree of changes.
#[derive(Clone, Debug, PartialEq)]
enum TreeItem {
    /// A folder: its path from the worktree, the name its row shows (with Compact Folders, a
    /// chain of single folders), its depth, and the indexes of the changes under it.
    Folder {
        path: String,
        name: String,
        depth: usize,
        changes: Vec<usize>,
    },
    /// The change at `index` of the list.
    Change { index: usize, depth: usize },
}

/// The left padding of a tree row at `depth`.
fn tree_indent(depth: usize) -> Pixels {
    px(16. + ui::INDENT * depth as f32)
}

/// The key of a whole group in the collapsed folders: the root of its tree.
const GROUP: &str = "";

/// The folders of a path, and the name that its row shows. A repository inside this one keeps the
/// `/` at its end.
fn split_name(path: &str) -> (&str, &str) {
    let name = path.strip_suffix('/').unwrap_or(path);
    path.split_at(name.rfind('/').map_or(0, |at| at + 1))
}

/// `paths` (a change's index and its path) as a tree: folders first, then files, each by name.
/// With `compact`, a folder whose only child is a folder shares its row, as in Browse. What is
/// under a collapsed folder is left out, and all of it when `GROUP` is collapsed.
fn change_tree(
    paths: &[(usize, String)],
    compact: bool,
    collapsed: &dyn Fn(&str) -> bool,
) -> Vec<TreeItem> {
    #[derive(Default)]
    struct Dir<'a> {
        dirs: std::collections::BTreeMap<&'a str, Dir<'a>>,
        files: Vec<(&'a str, usize)>,
    }
    fn under(dir: &Dir, out: &mut Vec<usize>) {
        for sub in dir.dirs.values() {
            under(sub, out);
        }
        out.extend(dir.files.iter().map(|&(_, index)| index));
    }
    fn by_name<T>(items: &mut [(&str, T)]) {
        items.sort_by(|a, b| (a.0.to_lowercase(), a.0).cmp(&(b.0.to_lowercase(), b.0)));
    }
    fn emit(
        dir: &Dir,
        prefix: &str,
        depth: usize,
        compact: bool,
        collapsed: &dyn Fn(&str) -> bool,
        out: &mut Vec<TreeItem>,
    ) {
        let mut dirs: Vec<(&str, &Dir)> = dir.dirs.iter().map(|(n, d)| (*n, d)).collect();
        by_name(&mut dirs);
        for (name, mut sub) in dirs {
            let mut name = name.to_string();
            while compact && sub.files.is_empty() && sub.dirs.len() == 1 {
                let (child, next) = sub.dirs.iter().next().expect("one folder");
                name = format!("{name}/{child}");
                sub = next;
            }
            let path = format!("{prefix}{name}");
            let mut changes = Vec::new();
            under(sub, &mut changes);
            changes.sort_unstable();
            let open = !collapsed(&path);
            out.push(TreeItem::Folder {
                path: path.clone(),
                name,
                depth,
                changes,
            });
            if open {
                emit(sub, &format!("{path}/"), depth + 1, compact, collapsed, out);
            }
        }
        let mut files = dir.files.clone();
        by_name(&mut files);
        out.extend(
            files
                .into_iter()
                .map(|(_, index)| TreeItem::Change { index, depth }),
        );
    }
    let mut root = Dir::default();
    for (index, path) in paths {
        let (folders, file) = split_name(path);
        let mut dir = &mut root;
        for part in folders.split('/').filter(|p| !p.is_empty()) {
            dir = dir.dirs.entry(part).or_default();
        }
        dir.files.push((file, *index));
    }
    let mut out = Vec::new();
    if !collapsed(GROUP) {
        emit(&root, "", 0, compact, collapsed, &mut out);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tone {
    Muted,
    Danger,
    Warning,
}

#[derive(Clone)]
enum Row {
    Worktree {
        name: String,
        linked: bool,
        refreshing: bool,
    },
    Note {
        text: String,
        tone: Tone,
        retry: Option<PathBuf>,
    },
    /// The header of a category; a click collapses or expands the category.
    Category {
        category: Category,
        count: usize,
        worktree: PathBuf,
        collapsed: bool,
        /// The checkbox of a checkable category: all checked, and some checked.
        check: Option<(bool, bool)>,
    },
    /// A folder of a category's tree (`TreeItem::Folder`); a click collapses or expands it.
    Folder {
        worktree: PathBuf,
        category: Category,
        path: String,
        name: String,
        depth: usize,
        collapsed: bool,
        /// The checkbox of a checkable category: all its files checked, and some checked.
        check: Option<(bool, bool)>,
        /// The files under the folder, at any depth.
        files: Vec<GitPath>,
    },
    /// The change at `index` in `list`, at `depth` in its category's tree.
    Change {
        worktree: PathBuf,
        list: Arc<[Change]>,
        index: usize,
        depth: usize,
        selected: bool,
        checked: Option<bool>,
    },
}

enum Loaded {
    Failed(String),
    TooLarge,
    Patch {
        text: String,
        files: Result<Vec<DiffFile>, String>,
        hex_colors: Vec<DiffColor>,
    },
    /// The old and the new side of a picture change; a side without content is `None`.
    Pictures([Option<Result<Arc<Image>, String>>; 2]),
}

/// What Open in Browse opens for one side of a row. Snapshot sides open the exact blob the diff
/// compared, never today's file.
fn browse_target(worktree: &std::path::Path, change: &Change, side: DiffSide) -> Option<DocUri> {
    let snapshot = |rev, path: &GitPath, blob: &Option<String>| {
        blob.clone().map(|blob| DocUri::Git {
            worktree: worktree.to_path_buf(),
            rev,
            path: path.clone(),
            blob,
        })
    };
    match side {
        DiffSide::Modified if change.kind == ChangeKind::Deleted => None,
        DiffSide::Modified => match change.category {
            Category::BranchCommits => snapshot(GitRev::Head, &change.path, &change.new_blob),
            Category::Commit | Category::Branch => {
                snapshot(GitRev::Commit, &change.path, &change.new_blob)
            }
            Category::Changes | Category::Untracked | Category::Conflicted => {
                Some(DocUri::File(worktree.join(change.path.as_path())))
            }
        },
        DiffSide::Original => {
            let rev = match change.category {
                Category::Changes | Category::Untracked | Category::Conflicted => GitRev::Head,
                Category::BranchCommits | Category::Branch => GitRev::Base,
                Category::Commit => GitRev::Parent,
            };
            let path = change.orig_path.as_ref().unwrap_or(&change.path);
            snapshot(rev, path, &change.old_blob)
        }
    }
}

/// The file on disk of a list row, which ⌘E and Edit in Browse open; `None` when no file is there.
fn file_on_disk(worktree: &Path, change: &Change) -> Option<PathBuf> {
    Some(worktree.join(change.path.as_path())).filter(|p| p.is_file())
}

/// Whether the line numbers of `side` are those of the file on disk: the side is that file, or the
/// HEAD version of a file that is not among the `uncommitted` changes (`None`: not known yet).
fn fits_disk(change: &Change, side: DiffSide, uncommitted: Option<&[Change]>) -> bool {
    side == DiffSide::Modified
        && match change.category {
            Category::Changes | Category::Untracked | Category::Conflicted => true,
            Category::BranchCommits => {
                uncommitted.is_some_and(|list| list.iter().all(|c| c.path != change.path))
            }
            Category::Commit | Category::Branch => false,
        }
}

/// Whether the diff shows the kit's file headers (path, line counts and a button that collapses
/// the file). Review shows one file, and the line above the diff names it, so only a patch in more
/// parts gets them, such as a file that became a symlink.
fn file_headers(files: &[DiffFile]) -> bool {
    files.len() > 1
}

/// Review reads a side of a picture change up to this size.
const PICTURE_LIMIT: u64 = 32 * 1024 * 1024;
const PICTURE_TOO_LARGE: &str = "This picture is larger than 32 MB and is not shown.";

/// A change that Review shows as its old and new picture. An SVG is text too, so it keeps its diff.
fn shows_as_pictures(path: &Path) -> bool {
    is_image(path) && !is_svg(path)
}

/// The old and the new side of a picture change, as Open in Browse finds them. A side without
/// content (the old side of an added file, the new side of a deleted one) is `None`.
fn picture_targets(worktree: &Path, change: &Change) -> [Option<DocUri>; 2] {
    [DiffSide::Original, DiffSide::Modified].map(|side| browse_target(worktree, change, side))
}

/// The bytes of one side of a picture change: a working file or a Git blob, at most `limit`.
fn read_side(worktree: &Path, uri: &DocUri, limit: u64) -> Result<Vec<u8>, String> {
    let fits = |size: u64| {
        if size > limit {
            Err(PICTURE_TOO_LARGE.to_string())
        } else {
            Ok(size)
        }
    };
    match uri {
        DocUri::File(path) => {
            fits(std::fs::metadata(path).map_err(|e| e.to_string())?.len())?;
            std::fs::read(path).map_err(|e| e.to_string())
        }
        DocUri::Git { blob, .. } => {
            let size = fits(git::blob_size(worktree, blob).map_err(|e| format!("{e:#}"))?)?;
            git::show_blob(worktree, blob.as_bytes(), size as usize + 1)
                .map_err(|e| format!("{e:#}"))
        }
        DocUri::Virtual(_) => Err("This side has no file.".into()),
    }
}

/// The line over a picture: its side, and its size once it is decoded, as "Index · 64 × 64".
fn picture_label(side: &str, size: Option<(u32, u32)>) -> String {
    match size {
        Some((width, height)) => format!("{side} · {width} × {height}"),
        None => side.to_string(),
    }
}

/// The pictures of `old` that `new` does not show again, for GPUI to drop from its cache.
fn stale_pictures(old: &[Arc<Image>], new: &[Arc<Image>]) -> Vec<Arc<Image>> {
    old.iter()
        .filter(|o| new.iter().all(|n| n.id() != o.id()))
        .cloned()
        .collect()
}

/// One side of a picture change, for GPUI to decode as it draws. The format comes from the side's
/// own path, so a picture renamed from .jpg to .png shows on both sides.
fn load_picture(worktree: &Path, uri: &DocUri) -> Result<Arc<Image>, String> {
    let path = match uri {
        DocUri::File(path) => Some(path.as_path()),
        DocUri::Git { path, .. } => Some(path.as_path()),
        DocUri::Virtual(_) => None,
    };
    let format = path
        .and_then(image_format)
        .ok_or("This picture cannot be shown.")?;
    let bytes = read_side(worktree, uri, PICTURE_LIMIT)?;
    Ok(Arc::new(Image::from_bytes(format, bytes)))
}

/// True when `text` is the patch already shown for the file of `sel`, also after the file moved to
/// another group.
fn same_patch(
    shown: Option<&(ReviewSelection, String)>,
    sel: &ReviewSelection,
    text: &str,
) -> bool {
    shown.is_some_and(|(s, t)| s.worktree == sel.worktree && s.path == sel.path && t == text)
}

enum Preview {
    None,
    Loading,
    Diff,
    TooLarge,
    Metadata(Vec<String>),
    Failed(String),
    /// The old and the new picture of a picture change; a side without content is `None`.
    Pictures([Option<PictureSide>; 2]),
}

impl Preview {
    /// The pictures that show, old first.
    fn pictures(&self) -> Vec<Arc<Image>> {
        match self {
            Preview::Pictures(sides) => sides
                .iter()
                .flatten()
                .filter_map(|s| s.picture.as_ref().ok().cloned())
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// One side of a picture change: its name from `Category::sides`, and its picture or why it does
/// not show.
struct PictureSide {
    side: &'static str,
    picture: Result<Arc<Image>, String>,
}

/// Review's actions on the remote and on branches: the bottom row's, Checkout of the Tree, the
/// commit details and the branch list, and Delete Branch of the branch list. One runs at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RemoteAction {
    Pull,
    /// Brings the base branch up to date and rebases the branch onto it.
    Update,
    Push,
    ForcePush,
    /// Checks out a branch, or a tag with a detached HEAD.
    Checkout(CheckoutTarget),
    /// Checks out a branch and takes the uncommitted changes along, in a stash.
    Switch(String),
    /// Creates a branch of this name at the checked-out commit and switches to it.
    NewBranch(String),
    /// Brings a local branch that is not checked out up to date with the remote branch it
    /// follows.
    FastForward(String),
    /// Deletes the local branch `name`, merged or not. `own` commits are only on it and go with
    /// it.
    DeleteBranch {
        name: String,
        own: usize,
    },
}

impl RemoteAction {
    fn label(&self) -> &'static str {
        match self {
            Self::Pull => "Pull",
            Self::Update => "Update",
            Self::Push => "Push",
            Self::ForcePush => "Force Push",
            Self::Checkout(_) => "Checkout",
            Self::Switch(_) => "Switch",
            Self::NewBranch(_) => "New Branch",
            Self::FastForward(_) => "Update Branch",
            Self::DeleteBranch { .. } => "Delete Branch",
        }
    }

    /// The popup of this action stays until it is closed. A delete that loses commits names the
    /// commit the branch was at, and that id is the way back to them.
    fn keeps_popup(&self) -> bool {
        matches!(self, Self::DeleteBranch { own, .. } if *own > 0)
    }

    /// The button's label (Checkout: the branch's age) while the action runs.
    fn running(&self) -> &'static str {
        match self {
            Self::Pull => "Pulling…",
            Self::Update => "Updating…",
            Self::Push => "Pushing…",
            Self::ForcePush => "Force Pushing…",
            Self::Checkout(_) => "Checking out…",
            Self::Switch(_) => "Switching…",
            Self::NewBranch(_) => "Creating…",
            Self::FastForward(_) => "Updating…",
            Self::DeleteBranch { .. } => "Deleting…",
        }
    }

    /// Whether this action's button in the bottom bar is also the one of `running`: New/Checkout
    /// has one for New Branch, Checkout and Switch.
    fn same_button(&self, running: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(running)
            || matches!(
                (self, running),
                (Self::NewBranch(_), Self::Checkout(_) | Self::Switch(_))
            )
    }

    /// The text of this action's button in the bottom bar, while `running` runs. New/Checkout opens
    /// a dialog first, so its button ends with "…". Pull and Push count the commits they would
    /// move, from the branch's commits `ahead_behind` its upstream.
    fn button_label(
        &self,
        running: Option<&Self>,
        ahead_behind: Option<(u32, u32)>,
    ) -> SharedString {
        match (self, running, ahead_behind.unwrap_or_default()) {
            (_, Some(r), _) if self.same_button(r) => r.running().into(),
            (Self::NewBranch(_), ..) => "New/Checkout…".into(),
            (Self::Pull, _, (_, behind)) if behind > 0 => format!("Pull ↓{behind}").into(),
            (Self::Push, _, (ahead, _)) if ahead > 0 => format!("Push ↑{ahead}").into(),
            _ => self.label().into(),
        }
    }

    /// What is left of the button's label in a narrow bar: the count of Pull or Push, or "…"
    /// while the action runs.
    fn short_label(
        &self,
        running: Option<&Self>,
        ahead_behind: Option<(u32, u32)>,
    ) -> Option<SharedString> {
        match (self, running, ahead_behind.unwrap_or_default()) {
            (_, Some(r), _) if self.same_button(r) => Some("…".into()),
            (Self::Pull, _, (_, behind)) if behind > 0 => Some(format!("↓{behind}").into()),
            (Self::Push, _, (ahead, _)) if ahead > 0 => Some(format!("↑{ahead}").into()),
            _ => None,
        }
    }
}

/// Copies the whole message of a commit, which Git reads in the background.
fn copy_message(a: &CopyCommitMessage, cx: &mut App) {
    let (worktree, id) = (a.worktree.clone(), a.id.clone());
    cx.spawn(async move |cx: &mut AsyncApp| {
        let details = cx
            .background_spawn(async move { history::commit_details(&worktree, &id) })
            .await;
        match details {
            Ok(d) => cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(d.message))),
            Err(e) => log::warn!("Copy Message: {e:#}"),
        }
    })
    .detach();
}

/// The branch on origin that a pull request would come from: the upstream `origin/<name>`,
/// unless it is the base branch.
fn pull_request_branch<'a>(upstream: Option<&'a str>, base: Option<&str>) -> Option<&'a str> {
    let name = upstream?.strip_prefix("origin/")?;
    let base = base.map(|b| b.strip_prefix("origin/").unwrap_or(b));
    (base != Some(name) && !DEFAULT_BASES.contains(&name)).then_some(name)
}

/// What Review shows of a worktree: the open file with its place in the diff, and the commit or
/// branch whose files the list shows.
struct Shown {
    /// `None` while the selected project is not in a Git worktree.
    worktree: Option<PathBuf>,
    selection: Option<ReviewSelection>,
    selected_change: Option<Change>,
    preview: Preview,
    diff: Entity<DiffState>,
    /// The diff's size in the last frame.
    diff_size: Rc<Cell<Size<Pixels>>>,
    /// Selection and raw patch currently shown, to avoid resetting the view on refresh.
    patch: Option<(ReviewSelection, String)>,
    /// The hex colors in the lines of the patch.
    hex_colors: Vec<DiffColor>,
    /// Last line the user picked in the diff (side, 1-based line).
    picked: Option<DiffLineRange>,
    /// The zoom of a picture change's pictures: Fit for a new selection, kept on a refresh.
    picture_zoom: Zoom,
    /// The list of changes, which ↓ and ↑ keep in view.
    list_scroll: UniformListScrollHandle,
    /// The commit the list shows instead of the mode's rows.
    commit: Option<ShownCommit>,
    /// The branch the list shows instead of the mode's rows; never together with a commit.
    branch: Option<ShownBranch>,
    _preview_task: Option<Task<()>>,
    _diff_events: [Subscription; 2],
}

impl Shown {
    fn new(worktree: Option<PathBuf>, mode: DiffMode, cx: &mut Context<ReviewView>) -> Self {
        let diff = cx.new(|cx| DiffState::new(Vec::<DiffFile>::new(), cx).with_mode(mode));
        let _diff_events = [
            cx.subscribe(&diff, |this, diff, ev: &DiffEvent, cx| {
                let picked = match ev {
                    DiffEvent::SelectionChanged(range) => range.clone(),
                    DiffEvent::SelectionEnded(range) => Some(range.clone()),
                    _ => return,
                };
                // The kit drops the picked line of a diff that leaves the screen; a worktree that
                // is not shown keeps it.
                if this.shown.diff == diff {
                    this.shown.picked = picked;
                    cx.notify();
                }
            }),
            cx.observe(&diff, |_, _, cx| cx.notify()),
        ];
        Self {
            worktree,
            selection: None,
            selected_change: None,
            preview: Preview::None,
            diff,
            diff_size: Rc::default(),
            patch: None,
            hex_colors: Vec::new(),
            picked: None,
            picture_zoom: Zoom::Fit,
            list_scroll: UniformListScrollHandle::new(),
            commit: None,
            branch: None,
            _preview_task: None,
            _diff_events,
        }
    }
}

fn diff_mode(split: bool) -> DiffMode {
    if split {
        DiffMode::Split
    } else {
        DiffMode::Unified
    }
}

pub struct ReviewView {
    session: Entity<Session>,
    browse: Entity<BrowseView>,
    worktrees: Vec<WorktreeReview>,
    shown: Shown,
    /// The size of a picture's area in the last frame, for the scale of Fit.
    picture_area: Rc<Cell<Size<Pixels>>>,
    /// The pictures take the keyboard focus on a click, so ⌘= ⌘+ ⌘− ⌘0 zoom them.
    picture_focus: FocusHandle,
    /// The pictures of the last frame, to free once they no longer show.
    drawn_pictures: Vec<Arc<Image>>,
    focus: FocusHandle,
    checks: Checks,
    /// Folders of the change trees that are collapsed, by worktree, category and folder path;
    /// `GROUP` for a whole category.
    collapsed: HashSet<(PathBuf, Category, String)>,
    /// The commit message per worktree, in memory only.
    messages: HashMap<PathBuf, (Entity<TextareaState>, Subscription)>,
    /// The worktrees whose Commit changes the last commit (the Amend check box).
    amend: HashSet<PathBuf>,
    /// The worktree that a write runs on (Commit or an item of the list menu), and the write's
    /// text, which the Commit button shows while it commits.
    writing: Option<(PathBuf, &'static str)>,
    /// The list, and the rest of the view.
    panels: FittedLayout,
    /// The diff and the Tree, above the bottom bar.
    tree_panels: FittedLayout,
    _write_task: Option<Task<()>>,
    /// The worktree whose commit message the `commit_message` command is writing.
    generating: Option<PathBuf>,
    _generate_task: Option<Task<()>>,
    /// Redraws the open Tree, so that its ages keep up with the clock.
    _age_tick: Option<Task<()>>,
    /// The Tree, while it is open.
    tree: Option<TreeState>,
    /// The Tree's rows: a commit takes two lines, a graph-only line one.
    tree_list: ListState,
    /// The branches of the Tree's branch list, while the Tree is open.
    branches: Option<BranchesState>,
    /// The worktree for which a `git fetch` runs.
    fetching: Option<PathBuf>,
    _fetch: Option<Task<()>>,
    /// What the Tree shows per worktree, until RAD quits; a worktree without one shows HEAD and
    /// the local branches.
    picks: HashMap<PathBuf, TreePick>,
    /// The Tree's branch list, in place of the graph while the Branches button is on.
    branch_list: Entity<kit_list::ListState<BranchRows>>,
    /// The Branches button is on.
    branches_shown: bool,
    /// Branches opened the list before the branches were read, so the rows for its cursor were not
    /// there yet: the cursor goes to the pick when they come in.
    branch_cursor_pending: bool,
    /// The lists and the checked-out branch that the branch list's rows were built from.
    branch_rows_built: Option<(Arc<BranchLists>, Option<String>)>,
    /// The Pull, Push, Force Push or Checkout that runs, and its worktree.
    remote_action: Option<(RemoteAction, PathBuf)>,
    _remote_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ReviewView {
    pub fn new(
        session: Entity<Session>,
        browse: Entity<BrowseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mode = diff_mode(session.read(cx).ui(cx).review_split);
        let view = cx.weak_entity();
        let branch_list = cx.new(|cx| {
            kit_list::ListState::new(BranchRows::new(Vec::new(), view), window, cx).searchable(true)
        });
        let subs = vec![
            cx.subscribe_in(&session, window, |this, _, ev: &SessionEvent, _, cx| {
                this.on_session_event(ev, cx)
            }),
            cx.subscribe_in(
                &branch_list,
                window,
                |this, list, ev: &kit_list::ListEvent, window, cx| match ev {
                    // The list stays: Tree or Esc shows the pick's graph.
                    kit_list::ListEvent::Confirm(ix) => {
                        if let Some(pick) = list.read(cx).delegate().pick_at(*ix) {
                            this.pick_branch(pick, cx);
                        }
                    }
                    kit_list::ListEvent::Cancel => this.show_branches(false, window, cx),
                    kit_list::ListEvent::Select(_) => {}
                },
            ),
        ];
        let mut this = Self {
            session,
            browse,
            worktrees: Vec::new(),
            shown: Shown::new(None, mode, cx),
            picture_area: Rc::default(),
            picture_focus: cx.focus_handle(),
            drawn_pictures: Vec::new(),
            focus: cx.focus_handle(),
            checks: Checks::default(),
            collapsed: HashSet::new(),
            messages: HashMap::new(),
            amend: HashSet::new(),
            writing: None,
            panels: FittedLayout::default(),
            tree_panels: FittedLayout::default(),
            _write_task: None,
            generating: None,
            _generate_task: None,
            _age_tick: None,
            tree: None,
            tree_list: ListState::new(0, ListAlignment::Top, px(300.)),
            branches: None,
            fetching: None,
            _fetch: None,
            picks: HashMap::new(),
            branch_list,
            branches_shown: false,
            branch_cursor_pending: false,
            branch_rows_built: None,
            remote_action: None,
            _remote_task: None,
            _subscriptions: subs,
        };
        this.sync_worktrees(cx);
        this
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    fn on_session_event(&mut self, ev: &SessionEvent, cx: &mut Context<Self>) {
        match ev {
            SessionEvent::ProjectsChanged
            | SessionEvent::ProjectClosed(_)
            | SessionEvent::DiscoveryChanged => {
                self.sync_worktrees(cx);
            }
            SessionEvent::FsChanged(change) => {
                let touched: Vec<PathBuf> = self
                    .worktrees
                    .iter()
                    .filter(|w| {
                        change.touches(&w.info.root)
                            || change.touches(&w.info.git_dir)
                            || change.touches(&w.info.common_dir)
                    })
                    .map(|w| w.info.root.clone())
                    .collect();
                // A commit, a checkout or a fetch changes the Git folders: read the Tree or
                // the picker's branches again.
                let git_changed = |worktree: &PathBuf| {
                    self.worktrees.iter().any(|w| {
                        w.info.root == *worktree
                            && (change.touches(&w.info.git_dir)
                                || change.touches(&w.info.common_dir))
                    })
                };
                let tree_changed = self.tree.as_ref().is_some_and(|t| git_changed(&t.worktree));
                let branches_changed = self
                    .branches
                    .as_ref()
                    .is_some_and(|b| git_changed(&b.worktree));
                let shown_changed = self
                    .shown
                    .branch
                    .as_ref()
                    .is_some_and(|b| git_changed(&b.worktree));
                for root in touched {
                    self.refresh(&root, cx);
                }
                if tree_changed {
                    self.load_tree(cx);
                }
                if branches_changed {
                    self.load_branches(cx);
                }
                if shown_changed {
                    self.reload_shown_branch(cx);
                }
            }
            SessionEvent::RefreshRequested { manual } => {
                self.refresh_all(cx);
                if *manual {
                    self.fetch_origin(cx);
                }
            }
            SessionEvent::SelectionChanged => {
                self.sync_shown(cx);
                self.sync_tree(cx);
                self.sync_branches(cx);
                cx.notify();
            }
            SessionEvent::BaseChanged(worktree) => self.base_changed(worktree, cx),
        }
    }

    /// Rebuilds the deduplicated list of worktrees from project discovery results.
    fn sync_worktrees(&mut self, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let mut wanted: Vec<(WorktreeInfo, Vec<ProjectId>)> = Vec::new();
        for project in ws.open_projects(cx) {
            if let Some(rt) = ws.runtime(project.id, cx)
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
                    new_ones.push(info.root.clone());
                    self.worktrees.push(WorktreeReview {
                        info,
                        projects,
                        status: Load::Loading,
                        branch: Load::Loading,
                        github: None,
                        refreshing: false,
                        pending: false,
                        _task: None,
                        kept: None,
                    });
                }
            }
        }
        self.sync_shown(cx);
        for root in new_ones {
            self.refresh(&root, cx);
        }
        self.sync_tree(cx);
        self.sync_branches(cx);
        cx.notify();
    }

    /// Review follows the selected project. The worktree that is left keeps what Review showed of it
    /// until its project closes, and Review shows it again when the project is selected.
    fn sync_shown(&mut self, cx: &mut Context<Self>) {
        let worktree = self.shown_worktree(cx);
        if self.shown.worktree == worktree {
            return;
        }
        let ui = self.session.read(cx).ui(cx);
        let (mode, tree_open) = (diff_mode(ui.review_split), ui.review_tree);
        let kept = self
            .worktrees
            .iter_mut()
            .find(|w| Some(&w.info.root) == worktree.as_ref())
            .and_then(|w| w.kept.take());
        let next = kept.unwrap_or_else(|| Shown::new(worktree, mode, cx));
        let left = std::mem::replace(&mut self.shown, next);
        if let Some(w) = self
            .worktrees
            .iter_mut()
            .find(|w| Some(&w.info.root) == left.worktree.as_ref())
        {
            w.kept = Some(left);
        }
        let picked = self.shown.picked.clone();
        self.shown.diff.update(cx, |d, cx| {
            d.set_mode(mode, cx);
            d.set_selected_lines(picked, cx);
        });
        if !shows_again(self.shown.commit.as_ref(), tree_open) {
            self.leave_shown(cx);
        }
        // The result of a read that still ran is lost, and the files can have changed meanwhile.
        if let Some(b) = &mut self.shown.branch {
            b.reading = false;
        }
        self.reload_shown_branch(cx);
        self.revalidate_selection(cx);
    }

    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        let roots: Vec<PathBuf> = self.worktrees.iter().map(|w| w.info.root.clone()).collect();
        for root in roots {
            self.refresh(&root, cx);
        }
        if self.tree.is_some() {
            self.load_tree(cx);
        }
        if self.branches.is_some() {
            self.load_branches(cx);
        }
        self.reload_shown_branch(cx);
    }

    fn refresh(&mut self, root: &std::path::Path, cx: &mut Context<Self>) {
        let ws = self.session.read(cx);
        let mode = ws.ui(cx).review_mode;
        let base = ws.store(cx).review_base.get(root).cloned();
        let Some(w) = self.worktrees.iter_mut().find(|w| w.info.root == root) else {
            return;
        };
        if w.refreshing {
            // Coalesce: run once more after the current `git status` finishes.
            w.pending = true;
            return;
        }
        w.refreshing = true;
        let root = w.info.root.clone();
        w._task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let (r, b) = (root.clone(), base.clone());
                let result = cx
                    .background_spawn(async move {
                        let status = git::status(&r)?;
                        let mut list = changes(&status);
                        git::count_lines(&r, &mut list);
                        let list: Arc<[Change]> = list.into();
                        let branch = (mode == ReviewMode::BranchCommits).then(|| {
                            branch::branch_diff(&r, b.as_deref()).map_err(|e| format!("{e:#}"))
                        });
                        anyhow::Ok((status.branch, list, branch, push::origin_web_url(&r)))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let ws = this.session.read(cx);
                    // A mode or base change during the run makes its branch result stale.
                    let current = ws.ui(cx).review_mode == mode
                        && ws.store(cx).review_base.get(&root) == base.as_ref();
                    let Some(w) = this.worktrees.iter_mut().find(|w| w.info.root == root) else {
                        return;
                    };
                    w.refreshing = false;
                    match result {
                        Ok((info, list, branch, github)) => {
                            this.checks.retain_listed(&root, &list);
                            w.status = Load::Ready((info, list));
                            w.github = github;
                            if let Some(branch) = branch.filter(|_| current) {
                                w.branch = match branch {
                                    Ok(outcome) => Load::Ready(outcome),
                                    Err(e) => Load::Failed(e),
                                };
                            }
                        }
                        Err(e) => w.status = Load::Failed(format!("{e:#}")),
                    }
                    let again = std::mem::take(&mut w.pending);
                    let status_row =
                        |s: &ReviewSelection| s.worktree == root && !is_snapshot(s.category);
                    if this.shown.selection.as_ref().is_some_and(status_row) {
                        this.revalidate_selection(cx);
                    }
                    if again {
                        this.refresh(&root, cx);
                    }
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// After the rows were read again (the status, or a shown branch), or their worktree shows
    /// again: keep the selection when it still exists, reload its patch.
    fn revalidate_selection(&mut self, cx: &mut Context<Self>) {
        let Some(sel) = self.shown.selection.clone() else {
            return;
        };
        let list = match sel.category {
            Category::Commit => self.shown.commit.as_ref().and_then(|c| c.changes.rows()),
            Category::Branch => self.shown.branch.as_ref().and_then(|b| b.diff.rows()),
            _ => self
                .worktrees
                .iter()
                .find(|w| w.info.root == sel.worktree)
                .and_then(|w| w.list_for(sel.category)),
        };
        let Some(list) = list else {
            return;
        };
        match selected_row(list, &sel) {
            Some(change) => {
                let change = change.clone();
                let sel = ReviewSelection {
                    category: change.category,
                    ..sel
                };
                self.shown.selection = Some(sel.clone());
                self.load_preview(sel, change, cx);
            }
            None => {
                self.shown.preview = Preview::Metadata(vec![
                    "This change is no longer present.".into(),
                    "It was committed or reverted, or the file was removed.".into(),
                ]);
                self.shown.selected_change = None;
                self.shown._preview_task = None;
                self.clear_diff(cx);
                cx.notify();
            }
        }
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.shown.selection = None;
        self.shown.selected_change = None;
        self.shown.preview = Preview::None;
        self.shown._preview_task = None;
        self.clear_diff(cx);
    }

    fn select(&mut self, worktree: PathBuf, change: Change, cx: &mut Context<Self>) {
        let sel = ReviewSelection {
            worktree,
            category: change.category,
            path: change.path.clone(),
        };
        if self.shown.selection.as_ref() != Some(&sel) {
            // Never show the previous file's diff (or its picked line) under the new header.
            self.shown.picture_zoom = Zoom::Fit;
            self.shown.preview = Preview::Loading;
            self.clear_diff(cx);
        }
        self.shown.selection = Some(sel.clone());
        self.load_preview(sel, change, cx);
    }

    /// ↓ and ↑: selects the next or the previous change of the list.
    fn step_selection(&mut self, forward: bool, cx: &mut Context<Self>) {
        let rows = self.list_rows(cx);
        let Some(ix) = step_change(&rows, forward) else {
            return;
        };
        if let Row::Change {
            worktree,
            list,
            index,
            ..
        } = &rows[ix]
        {
            self.select(worktree.clone(), list[*index].clone(), cx);
            self.shown
                .list_scroll
                .scroll_to_item(ix, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn clear_diff(&mut self, cx: &mut Context<Self>) {
        self.shown.patch = None;
        self.shown.hex_colors = Vec::new();
        self.shown.picked = None;
        self.shown
            .diff
            .update(cx, |d, cx| d.set_files(Vec::<DiffFile>::new(), cx));
    }

    /// The scale of Fit for the new picture, or for the old one when only it shows.
    fn picture_fit(&self, window: &mut Window, cx: &mut App) -> f32 {
        self.shown
            .preview
            .pictures()
            .pop()
            .and_then(|picture| picture_size(&PictureSource::Bytes(picture), false, window, cx))
            .map_or(1., |natural| fit_scale(self.picture_area.get(), natural))
    }

    /// Gives the pictures the zoom that `change` makes of their zoom and the scale of Fit. `None`
    /// (at 10% or 1600%) changes nothing.
    fn zoom_pictures(
        &mut self,
        change: impl FnOnce(Zoom, f32) -> Option<Zoom>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fit = self.picture_fit(window, cx);
        if let Some(zoom) = change(self.shown.picture_zoom, fit) {
            self.shown.picture_zoom = zoom;
            cx.notify();
        }
    }

    fn load_preview(&mut self, sel: ReviewSelection, change: Change, cx: &mut Context<Self>) {
        self.shown.selected_change = Some(change.clone());
        if matches!(change.kind, ChangeKind::Unmerged { .. }) {
            self.shown.preview = Preview::Metadata(vec![
                format!("Unmerged path ({}).", change.kind.describe()),
                "Git has conflict stages for this file. Press ⌘E to edit it in Browse, with its conflict markers, or resolve the conflict in the Terminal (for example with `git mergetool`). Then mark it as resolved with `git add` in the Terminal.".into(),
                "RAD has no merge editor.".into(),
            ]);
            self.shown._preview_task = None;
            self.clear_diff(cx);
            cx.notify();
            return;
        }
        if matches!(
            self.shown.preview,
            Preview::None | Preview::Failed(_) | Preview::Metadata(_)
        ) {
            self.shown.preview = Preview::Loading;
        }
        let worktree = sel.worktree.clone();
        let range = self.range_for(&sel.worktree, change.category);
        let pictures = shows_as_pictures(change.path.as_path())
            .then(|| picture_targets(&worktree, &change))
            .filter(|sides| sides.iter().any(Option::is_some));
        self.shown._preview_task = Some(cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let c = change.clone();
                // Git and parsing both run off the UI thread.
                let loaded = cx
                    .background_spawn(async move {
                        if let Some(sides) = pictures {
                            return Loaded::Pictures(
                                sides.map(|side| side.map(|uri| load_picture(&worktree, &uri))),
                            );
                        }
                        let patch = match (two_commits(c.category), &range) {
                            (false, _) => git::patch(
                                &worktree,
                                c.category,
                                &c.path,
                                c.orig_path.as_ref(),
                                PATCH_LIMIT,
                            ),
                            (true, Some((base, head))) => {
                                branch::branch_patch(&worktree, base, head, &c, PATCH_LIMIT)
                            }
                            (true, None) => {
                                Err(anyhow::anyhow!("the branch comparison is not loaded yet"))
                            }
                        };
                        match patch {
                            Err(e) => Loaded::Failed(format!("{e:#}")),
                            Ok(p) if p.too_large => Loaded::TooLarge,
                            Ok(p) => {
                                let files = DiffFile::parse(&p.text).map_err(|e| format!("{e:?}"));
                                let hex_colors =
                                    diff_colors(&p.text, files.as_deref().unwrap_or_default());
                                Loaded::Patch {
                                    text: p.text,
                                    files,
                                    hex_colors,
                                }
                            }
                        }
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    // Drop replies for an older selection, category or worktree.
                    if this.shown.selection.as_ref() != Some(&sel) {
                        return;
                    }
                    match loaded {
                        Loaded::Pictures([old, new]) => {
                            let (left, right) = sel.category.sides();
                            let side = |side, picture| PictureSide { side, picture };
                            this.shown.preview = Preview::Pictures([
                                old.map(|p| side(left, p)),
                                new.map(|p| side(right, p)),
                            ]);
                            this.clear_diff(cx);
                        }
                        Loaded::Failed(e) => {
                            this.shown.preview = Preview::Failed(e);
                            this.clear_diff(cx);
                        }
                        Loaded::TooLarge => {
                            this.shown.preview = Preview::TooLarge;
                            this.clear_diff(cx);
                        }
                        Loaded::Patch {
                            text,
                            files: Ok(files),
                            hex_colors,
                        } if !files.is_empty() => {
                            // A refresh with the same patch keeps the scroll position and selection.
                            if !same_patch(this.shown.patch.as_ref(), &sel, &text)
                                || !matches!(this.shown.preview, Preview::Diff)
                            {
                                // The kit drops the picked line of the old patch without an event.
                                this.shown.picked = None;
                                this.shown.diff.update(cx, |d, cx| d.set_files(files, cx));
                                this.shown.patch = Some((sel.clone(), text));
                                this.shown.hex_colors = hex_colors;
                            }
                            this.shown.preview = Preview::Diff;
                        }
                        Loaded::Patch { files: Ok(_), .. } => {
                            this.shown.preview = Preview::Metadata(vec![
                                "Git reports this path as changed but produced no patch.".into(),
                                format!("Change: {}", change.kind.describe()),
                            ]);
                            this.clear_diff(cx);
                        }
                        Loaded::Patch {
                            text,
                            files: Err(e),
                            ..
                        } => {
                            let mut lines = vec![
                                format!("This change cannot be shown as a diff ({e})."),
                                format!("Change: {}", change.kind.describe()),
                            ];
                            lines.extend(text.lines().take(40).map(str::to_string));
                            this.shown.preview = Preview::Metadata(lines);
                            this.clear_diff(cx);
                        }
                    }
                    cx.notify();
                });
            },
        ));
        cx.notify();
    }

    fn toggle_layout(&mut self, _: &ToggleDiffLayout, _: &mut Window, cx: &mut Context<Self>) {
        let split = self.shown.diff.read(cx).mode() == DiffMode::Unified;
        self.shown
            .diff
            .update(cx, |d, cx| d.set_mode(diff_mode(split), cx));
        self.session
            .update(cx, |s, cx| s.update_ui(cx, |ui| ui.review_split = split));
    }

    fn set_mode(&mut self, mode: ReviewMode, cx: &mut Context<Self>) {
        if self.session.read(cx).ui(cx).review_mode == mode {
            return;
        }
        self.session
            .update(cx, |s, cx| s.update_ui(cx, |ui| ui.review_mode = mode));
        self.clear_selection(cx);
        for w in &mut self.worktrees {
            w.branch = Load::Loading;
            w.kept = None;
        }
        self.refresh_all(cx);
        cx.notify();
    }

    /// Base Branch: takes a branch, or the tag or commit that was typed, as the base. The base has
    /// the check.
    fn change_base(&mut self, worktree: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.session.read(cx).store(cx).review_base.get(&worktree);
        let saved = saved.cloned();
        let dialog = BranchDialog {
            title: "Base Branch",
            placeholder: "Search branches, or type a tag or commit",
            typed: typed_base,
            choice: BranchRows::base_at,
            run: |this, worktree, base, _, cx| this.set_base(worktree, base, cx),
        };
        let check = move |rows: &BranchRows| rows.base_pick(saved.as_deref());
        self.open_branch_dialog(dialog, worktree, check, window, cx);
    }

    /// New/Checkout: checks out a branch, or creates the one whose name was typed at the checked-out
    /// commit. The checked-out branch has its HEAD pill, so no row has a check.
    fn new_or_checkout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(worktree) = self.shown_worktree(cx) else {
            return;
        };
        let dialog = BranchDialog {
            title: "New/Checkout",
            placeholder: "Search branches, or type a new name",
            typed: typed_branch,
            choice: BranchRows::checkout_at,
            run: Self::run_remote_in,
        };
        self.open_branch_dialog(dialog, worktree, |_| None, window, cx);
    }

    /// Opens `dialog` for the branches of `worktree`, which it reads in the background. `check` then
    /// says which of them has the check and, at first, the cursor.
    fn open_branch_dialog<T: 'static>(
        &mut self,
        dialog: BranchDialog<T>,
        worktree: PathBuf,
        check: impl FnOnce(&BranchRows) -> Option<TreePick> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.checked_out_branch(&worktree);
        let mut rows = BranchRows::new(Vec::new(), cx.weak_entity());
        rows.typed = Some(dialog.typed);
        rows.note = branch_note(None);
        let list = cx.new(|cx| kit_list::ListState::new(rows, window, cx).searchable(true));
        let root = worktree.clone();
        cx.subscribe_in(
            &list,
            window,
            move |this, list, ev: &kit_list::ListEvent, window, cx| {
                if let kit_list::ListEvent::Confirm(ix) = ev
                    && let Some(choice) = (dialog.choice)(list.read(cx).delegate(), *ix)
                {
                    window.close_dialog(cx);
                    (dialog.run)(this, root.clone(), choice, window, cx);
                }
            },
        )
        .detach();
        let weak = list.downgrade();
        cx.spawn_in(window, async move |_, cx: &mut AsyncWindowContext| {
            let read = cx
                .background_spawn(async move { push::branch_lists(&worktree) })
                .await;
            let lists = Load::from_result(read.map(Arc::new));
            let _ = weak.update_in(cx, |list, window, cx| {
                let rows = list.delegate_mut();
                rows.note = branch_note(Some(&lists));
                if let Load::Ready(lists) = &lists {
                    rows.set_rows(picker_groups(
                        &lists.local,
                        &lists.origin,
                        current.as_deref(),
                    ));
                    let pick = check(rows).unwrap_or_default();
                    rows.pick = pick.clone();
                    place_branch_cursor(list, &pick, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        let field = list.clone();
        window.open_dialog(cx, move |d, _, _| {
            d.title(dialog.title)
                .w(px(560.))
                .child(
                    kit_list::List::new(&list)
                        .search_placeholder(dialog.placeholder)
                        // The dialog fits in RAD's smallest window.
                        .max_h(px(350.)),
                )
                // The list takes Enter. While the branches are read, Enter does nothing.
                .on_ok(|_, _, _| false)
        });
        // Opening a dialog moves focus to the dialog; focus the field afterwards.
        field.update(cx, |l, cx| l.focus(window, cx));
    }

    /// Saves the base of one worktree (empty text: the default) and compares again.
    fn set_base(&mut self, worktree: PathBuf, text: String, cx: &mut Context<Self>) {
        self.session
            .update(cx, |s, cx| s.set_review_base(worktree, &text, cx));
    }

    /// The base of `worktree` changed (in this or another window): compare again.
    fn base_changed(&mut self, worktree: &std::path::Path, cx: &mut Context<Self>) {
        let with_base = |c| matches!(c, Category::BranchCommits | Category::Branch);
        if self
            .shown
            .selection
            .as_ref()
            .is_some_and(|s| s.worktree == worktree && with_base(s.category))
        {
            self.clear_selection(cx);
        }
        if let Some(w) = self.worktrees.iter_mut().find(|w| w.info.root == worktree) {
            w.branch = Load::Loading;
            w.kept = None;
            self.refresh(worktree, cx);
        }
        if let Some(b) = self
            .shown
            .branch
            .as_mut()
            .filter(|b| b.worktree == worktree)
        {
            b.diff = Load::Loading;
            self.reload_shown_branch(cx);
        }
        // The base mark of the tree follows the base.
        if self.tree.as_ref().is_some_and(|t| t.worktree == worktree) {
            self.load_tree(cx);
        }
        cx.notify();
    }

    /// The worktree of the selected project, which Review shows.
    fn shown_worktree(&self, cx: &App) -> Option<PathBuf> {
        let selected = self.session.read(cx).selected_project(cx);
        self.worktrees
            .iter()
            .find(|w| w.shown_for(selected))
            .map(|w| w.info.root.clone())
    }

    /// The branch checked out in `worktree`, from its last status; `None` while HEAD is detached.
    fn checked_out_branch(&self, worktree: &Path) -> Option<String> {
        self.worktrees
            .iter()
            .find(|w| w.info.root == worktree)
            .and_then(|w| match &w.status {
                Load::Ready((b, _)) => b.head.clone(),
                _ => None,
            })
    }

    /// The Tree and Branches buttons, as `panel_after` says. Closing the panel goes back to the
    /// mode's list; opening it reads the history and the branches, and fetches.
    fn toggle_panel(&mut self, branches: bool, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.session.read(cx).ui(cx).review_tree;
        let after = panel_after(open.then_some(self.branches_shown), branches);
        if after.is_some() != open {
            self.session
                .update(cx, |s, cx| s.update_ui(cx, |ui| ui.toggle_review_tree()));
            if after.is_none() {
                self.leave_shown(cx);
            }
            self.load_tree(cx);
            self.load_branches(cx);
            if after.is_some() {
                self.fetch_origin(cx);
            }
        }
        self.show_branches(after == Some(true), window, cx);
    }

    /// Redraws the Tree while it shows a history, as often as `age_refresh` says.
    fn tick_ages(&mut self, cx: &mut Context<Self>) {
        self._age_tick = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                loop {
                    let delay =
                        this.update(cx, |this, _| match this.tree.as_ref().map(|t| &t.history) {
                            Some(Load::Ready(HistoryOutcome::Ready(h))) => {
                                Some(history::age_refresh(h.newest(), history::unix_now()))
                            }
                            _ => None,
                        });
                    let Ok(Some(delay)) = delay else {
                        break;
                    };
                    cx.background_executor().timer(delay).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }),
        );
    }

    /// Reads the local and origin's branches of the shown worktree, as the last fetch saw them,
    /// while the Tree is open. The old lists of the same worktree stay meanwhile. A pick that the
    /// new lists no longer have goes, and the Tree shows HEAD and the local branches again; a
    /// shown branch that they no longer have goes too, and the mode's list comes back.
    fn load_branches(&mut self, cx: &mut Context<Self>) {
        let open = self.session.read(cx).ui(cx).review_tree;
        let Some(root) = self.shown_worktree(cx).filter(|_| open) else {
            self.branches = None;
            return;
        };
        let mut branches = match self.branches.take() {
            Some(b) if b.worktree == root => b,
            _ => BranchesState {
                worktree: root.clone(),
                lists: Load::Loading,
                fetch_error: None,
                _read: None,
            },
        };
        let r = root.clone();
        branches._read = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let read = cx
                    .background_spawn(async move { push::branch_lists(&r) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let Some(b) = this.branches.as_mut().filter(|b| b.worktree == root) else {
                        return;
                    };
                    b.lists = Load::from_result(read.map(Arc::new));
                    let gone = match (&b.lists, this.picks.get(&root)) {
                        (Load::Ready(lists), Some(pick)) => !listed(pick, lists),
                        _ => false,
                    };
                    let shown_gone = match (&b.lists, &this.shown.branch) {
                        (Load::Ready(lists), Some(shown)) if shown.worktree == root => {
                            !listed(&TreePick::Branch(shown.name.clone()), lists)
                        }
                        _ => false,
                    };
                    if gone {
                        this.picks.remove(&root);
                        this.load_tree(cx);
                    }
                    if shown_gone {
                        this.leave_shown(cx);
                    }
                    cx.notify();
                });
            }),
        );
        self.branches = Some(branches);
        cx.notify();
    }

    /// Fetches origin's branches for the shown worktree in the background, also while the Tree is
    /// closed. While it is open, its lists are read again; a failed fetch keeps them and says why.
    fn fetch_origin(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.shown_worktree(cx) else {
            return;
        };
        if self.fetching.as_ref() == Some(&root) {
            return;
        }
        self.fetching = Some(root.clone());
        let r = root.clone();
        self._fetch = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let fetched = cx
                    .background_spawn(async move { push::fetch_origin(&r) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.fetching = None;
                    if let Some(b) = this.branches.as_mut().filter(|b| b.worktree == root) {
                        b.fetch_error = fetched.err().map(|e| format!("{e:#}"));
                        this.load_branches(cx);
                    }
                });
            }),
        );
        cx.notify();
    }

    /// The picker's branches follow the shown worktree: another worktree's branches are read and
    /// fetched.
    fn sync_branches(&mut self, cx: &mut Context<Self>) {
        let open = self.session.read(cx).ui(cx).review_tree;
        let shown = self.shown_worktree(cx);
        let current = self.branches.as_ref().map(|b| &b.worktree);
        if (open && current != shown.as_ref()) || (!open && self.branches.is_some()) {
            self.load_branches(cx);
            if open {
                self.fetch_origin(cx);
            }
        }
    }

    /// Reads the history of the shown worktree, or of its picked branch, while the Tree is open.
    /// The old graph of the same worktree and pick stays on screen until the new one is read; a
    /// new pick starts at the top.
    fn load_tree(&mut self, cx: &mut Context<Self>) {
        let open = self.session.read(cx).ui(cx).review_tree;
        let Some(root) = self.shown_worktree(cx).filter(|_| open) else {
            self.tree = None;
            self._age_tick = None;
            return;
        };
        let pick = self.tree_pick(&root);
        if let Some(t) = self
            .tree
            .as_mut()
            .filter(|t| t.worktree == root && t.pick == pick && t.reading)
        {
            t.again = true;
            return;
        }
        let base = self
            .session
            .read(cx)
            .store(cx)
            .review_base
            .get(&root)
            .cloned();
        let history = match self.tree.take() {
            Some(t) if t.worktree == root && t.pick == pick => t.history,
            _ => {
                self.tree_list.reset(0);
                Load::Loading
            }
        };
        let (r, w) = (root.clone(), root.clone());
        let (p, shown) = (pick.clone(), pick.clone());
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let read = cx
                .background_spawn(async move {
                    history::load_history(&r, &p, base.as_deref(), HISTORY_LIMIT)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = this
                    .tree
                    .as_mut()
                    .filter(|t| t.worktree == w && t.pick == shown)
                {
                    t.history = match read {
                        Ok(outcome) => Load::Ready(outcome),
                        Err(e) => Load::Failed(format!("{e:#}")),
                    };
                    let rows = match &t.history {
                        Load::Ready(HistoryOutcome::Ready(h)) => h.lines.len() + usize::from(h.cut),
                        _ => 0,
                    };
                    let old = this.tree_list.item_count();
                    this.tree_list.splice(0..old, rows);
                    t.reading = false;
                    let again = std::mem::take(&mut t.again);
                    this.tick_ages(cx);
                    cx.notify();
                    if again {
                        this.load_tree(cx);
                    }
                }
            });
        });
        self.tree = Some(TreeState {
            worktree: root,
            pick,
            history,
            reading: true,
            again: false,
            _task: Some(task),
        });
        cx.notify();
    }

    /// What the Tree shows for `worktree`: its pick, or HEAD and the local branches.
    fn tree_pick(&self, worktree: &Path) -> TreePick {
        self.picks.get(worktree).cloned().unwrap_or_default()
    }

    /// Shows the picked branch in the Tree, or HEAD and the local branches.
    fn pick_tree(&mut self, pick: TreePick, cx: &mut Context<Self>) {
        let Some(root) = self.tree.as_ref().map(|t| t.worktree.clone()) else {
            return;
        };
        if pick == TreePick::HeadAndLocal {
            self.picks.remove(&root);
        } else {
            self.picks.insert(root, pick);
        }
        self.load_tree(cx);
    }

    /// A click or Enter in the branch list, or the × on the Tree's line: the Tree gets the pick,
    /// and the list on the left shows what the branch changed, or the mode's rows again for HEAD
    /// and the local branches.
    fn pick_branch(&mut self, pick: TreePick, cx: &mut Context<Self>) {
        let Some(root) = self.tree.as_ref().map(|t| t.worktree.clone()) else {
            return;
        };
        self.pick_tree(pick.clone(), cx);
        match pick {
            TreePick::HeadAndLocal => self.leave_shown(cx),
            TreePick::Branch(name) => self.show_branch(root, name, cx),
        }
    }

    /// Show in Tree, or a double click in the branch list: the pick's graph in place of the list.
    fn show_in_tree(&mut self, pick: TreePick, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_tree(pick, cx);
        self.show_branches(false, window, cx);
        self.focus.focus(window, cx);
    }

    /// Turns the Branches button on or off. On, the Tree shows the branch list in place of the
    /// graph, with an empty search field to type in and the cursor on the pick.
    fn show_branches(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.branches_shown = on;
        let read = (self.tree.as_ref()).is_some_and(|t| self.ready_lists(&t.worktree).is_some());
        self.branch_cursor_pending = on && !read;
        if on {
            let pick = self
                .tree
                .as_ref()
                .map(|t| t.pick.clone())
                .unwrap_or_default();
            self.branch_list.update(cx, |list, cx| {
                if !list.delegate().query.is_empty() {
                    list.set_query("", window, cx);
                }
                place_branch_cursor(list, &pick, window, cx);
                list.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// The tree follows the shown worktree.
    fn sync_tree(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown_worktree(cx);
        let open = self.session.read(cx).ui(cx).review_tree;
        let current = self.tree.as_ref().map(|t| &t.worktree);
        if (open && current != shown.as_ref()) || (!open && self.tree.is_some()) {
            self.load_tree(cx);
        }
    }

    /// Shows one commit's files in the list (a click in the Tree).
    fn show_commit(&mut self, worktree: PathBuf, commit: TreeCommit, cx: &mut Context<Self>) {
        if let Some(c) = self.shown.commit.as_mut().filter(|c| c.id == commit.id) {
            c.details_closed = false;
            cx.notify();
            return;
        }
        self.shown.branch = None;
        self.clear_selection(cx);
        let (root, id) = (worktree.clone(), commit.id.clone());
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (r, i) = (root.clone(), id.clone());
            let (changes, details) = cx
                .background_spawn(async move {
                    (
                        history::commit_changes(&r, &i),
                        history::commit_details(&r, &i),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(c) = this.shown.commit.as_mut().filter(|c| c.id == id) {
                    c.changes = Load::from_result(changes);
                    c.details = Load::from_result(details);
                    cx.notify();
                }
            });
        });
        self.shown.commit = Some(ShownCommit {
            worktree,
            id: commit.id,
            changes: Load::Loading,
            details: Load::Loading,
            message_expanded: false,
            details_closed: false,
            _task: Some(task),
        });
        cx.notify();
    }

    /// Shows in the list what the branch `name`, a full ref name, changed since the base (a click
    /// in the branch list). Nothing is checked out. A branch that shows already is read again: its
    /// rows and the selection stay meanwhile.
    fn show_branch(&mut self, worktree: PathBuf, name: String, cx: &mut Context<Self>) {
        let diff = match self.shown.branch.take() {
            Some(mut b) if b.worktree == worktree && b.name == name => {
                if b.reading {
                    b.again = true;
                    self.shown.branch = Some(b);
                    return;
                }
                b.diff
            }
            _ => {
                self.shown.commit = None;
                self.clear_selection(cx);
                Load::Loading
            }
        };
        let base = self
            .session
            .read(cx)
            .store(cx)
            .review_base
            .get(&worktree)
            .cloned();
        let (root, full, used) = (worktree.clone(), name.clone(), base.clone());
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (r, n) = (root.clone(), full.clone());
            let read = cx
                .background_spawn(async move { branch::branch_changes(&r, base.as_deref(), &n) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(b) = this
                    .shown
                    .branch
                    .as_mut()
                    .filter(|b| b.worktree == root && b.name == full)
                else {
                    return;
                };
                b.reading = false;
                let again = std::mem::take(&mut b.again);
                let base = this.session.read(cx).store(cx).review_base.get(&root);
                let (show, more) = after_read(base == used.as_ref(), again);
                if show {
                    b.diff = Load::from_result(read);
                    let branch_row = |s: &ReviewSelection| s.category == Category::Branch;
                    if this.shown.selection.as_ref().is_some_and(branch_row) {
                        this.revalidate_selection(cx);
                    }
                }
                if more {
                    this.show_branch(root, full, cx);
                }
                cx.notify();
            });
        });
        self.shown.branch = Some(ShownBranch {
            worktree,
            name,
            diff,
            reading: true,
            again: false,
            _task: Some(task),
        });
        cx.notify();
    }

    /// Reads the shown branch again: the Git folders or the base changed.
    fn reload_shown_branch(&mut self, cx: &mut Context<Self>) {
        if let Some(b) = &self.shown.branch {
            self.show_branch(b.worktree.clone(), b.name.clone(), cx);
        }
    }

    /// The list shows a commit of the Tree or a branch of the branch list, not the mode's rows.
    fn shows_snapshot(&self) -> bool {
        self.shown.commit.is_some() || self.shown.branch.is_some()
    }

    /// Goes back from a shown commit or branch to the mode's list.
    fn leave_shown(&mut self, cx: &mut Context<Self>) {
        let commit = self.shown.commit.take().is_some();
        let branch = self.shown.branch.take().is_some();
        if commit || branch {
            let snapshot_row = |s: &ReviewSelection| is_snapshot(s.category);
            if self.shown.selection.as_ref().is_some_and(snapshot_row) {
                self.clear_selection(cx);
            }
            cx.notify();
        }
    }

    /// Tree menu: Branch commits compares against `id` from now on.
    fn use_as_base(&mut self, worktree: PathBuf, id: String, cx: &mut Context<Self>) {
        self.leave_shown(cx);
        self.set_base(worktree, id, cx);
        self.set_mode(ReviewMode::BranchCommits, cx);
    }

    /// The name that the popup and the failure dialog of an action on `root` give. It is read
    /// when the action starts, because another project may be selected when it ends.
    fn worktree_name(&self, root: &Path) -> String {
        self.worktrees
            .iter()
            .find(|w| w.info.root == root)
            .map(|w| w.info.name())
            .unwrap_or_default()
    }

    /// Runs `action` on the selected project's worktree.
    fn run_remote(&mut self, action: RemoteAction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self.shown_worktree(cx) {
            self.run_remote_in(root, action, window, cx);
        }
    }

    /// Runs `action` on the worktree `root` in the background, then reads Git again. Success
    /// shows a popup with a green check; an error opens the failure dialog.
    fn run_remote_in(
        &mut self,
        root: PathBuf,
        action: RemoteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.remote_action.is_some() {
            return;
        }
        self.remote_action = Some((action.clone(), root.clone()));
        let name = self.worktree_name(&root);
        // Update rebases onto Review's base: the one chosen for this worktree, else the default.
        let base = self
            .session
            .read(cx)
            .store(cx)
            .review_base
            .get(&root)
            .cloned();
        self._remote_task = Some(cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let job = action.clone();
                let result = cx
                    .background_spawn(async move {
                        match job {
                            RemoteAction::Pull => push::pull(&root),
                            RemoteAction::Update => push::update(&root, base.as_deref()),
                            RemoteAction::Push => push::push(&root, false),
                            RemoteAction::ForcePush => push::push(&root, true),
                            RemoteAction::Checkout(CheckoutTarget::Branch(name)) => {
                                push::checkout(&root, &name)
                            }
                            RemoteAction::Checkout(CheckoutTarget::Tag(name)) => {
                                push::checkout_tag(&root, &name)
                            }
                            RemoteAction::Switch(name) => push::switch(&root, &name),
                            RemoteAction::NewBranch(name) => push::new_branch(&root, &name),
                            RemoteAction::FastForward(name) => push::update_branch(&root, &name),
                            RemoteAction::DeleteBranch { name, .. } => {
                                push::delete_branch(&root, &name)
                            }
                        }
                    })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.remote_action = None;
                    match result {
                        Ok(text) if action.keeps_popup() => window.push_notification(
                            Notification::success(done_note(&name, &text)).autohide(false),
                            cx,
                        ),
                        result => report(action.label(), &name, result, window, cx),
                    }
                    this.refresh_all(cx);
                    cx.notify();
                });
            },
        ));
        cx.notify();
    }

    /// The right-click menu of the row `pick` of the branch list.
    fn show_branch_menu(
        &mut self,
        pick: &TreePick,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = branch_target(pick) else {
            return;
        };
        let Some(worktree) = self.tree.as_ref().map(|t| t.worktree.clone()) else {
            return;
        };
        let current = self.checked_out_branch(&worktree);
        let github = self
            .worktrees
            .iter()
            .find(|w| w.info.root == worktree)
            .and_then(|w| w.github.clone());
        let busy = self.remote_action.is_some();
        let upstream = self
            .branches
            .as_ref()
            .filter(|b| b.worktree == worktree)
            .and_then(|b| match &b.lists {
                Load::Ready(lists) => lists.local.iter().find(|t| t.name == target.name),
                _ => None,
            })
            .and_then(|tip| tip.upstream.clone());
        let mut menu = NativeMenu::new();
        let items = branch_items(
            &target,
            current.as_deref(),
            busy,
            github.is_some(),
            upstream.is_some(),
        );
        for item in items {
            menu = match item {
                BranchItem::Checkout { off }
                | BranchItem::Switch { off }
                | BranchItem::Update { off } => {
                    match branch_command(item, &target, &worktree, upstream.as_deref()) {
                        Some((label, icon, action)) => {
                            menu.menu_with_icon_disabled(label, Icon::new(icon), off, action)
                        }
                        None => menu,
                    }
                }
                BranchItem::ShowInTree => {
                    let name = target.full.clone();
                    menu.menu("Show in Tree", Box::new(ShowInTree { name }))
                }
                BranchItem::UseAsBase => menu.menu(
                    "Use as Base",
                    Box::new(UseAsBase {
                        worktree: worktree.clone(),
                        id: target.title.clone(),
                    }),
                ),
                BranchItem::CopyName => {
                    let text = target.title.clone();
                    menu.menu("Copy Branch Name", Box::new(CopyText { text }))
                }
                BranchItem::OpenOnGitHub => {
                    let url = push::branch_url(github.as_deref().unwrap_or_default(), &target.name);
                    menu.menu("Open on GitHub", Box::new(OpenOnGitHub { url }))
                }
                BranchItem::Separator => menu.separator(),
                BranchItem::Delete { off } => menu.menu_with_disabled(
                    "Delete Branch…",
                    off,
                    Box::new(DeleteBranch {
                        worktree: worktree.clone(),
                        name: target.name.clone(),
                    }),
                ),
            };
        }
        // The items' actions go to the focused element. The branch list is inside Review, so
        // they reach Review, and the list keeps the keys.
        self.branch_list
            .update(cx, |list, cx| list.focus(window, cx));
        menu.show(position, window, cx);
    }

    /// Runs the action of a branch row's button from the branch list, as its menu item does, so that
    /// it reaches Review.
    fn run_branch_action(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.branch_list
            .update(cx, |list, cx| list.focus(window, cx));
        window.dispatch_action(action, cx);
    }

    /// Delete Branch…: counts the commits that only the local branch `name` of `worktree` has,
    /// says in a dialog what is lost, then deletes the branch in that worktree, also when another
    /// project is selected meanwhile.
    fn ask_delete_branch(
        &mut self,
        worktree: PathBuf,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.remote_action.is_some() {
            return;
        }
        let project = self.worktree_name(&worktree);
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let (r, n) = (worktree.clone(), name.clone());
                let own = cx
                    .background_spawn(async move { push::own_commits(&r, &n) })
                    .await;
                let _ = this.update_in(cx, |_, window, cx| {
                    let own = match own {
                        Ok(own) => own,
                        Err(e) => {
                            let title = failure_title("Delete Branch", &project);
                            return show_failure(title, format!("{e:#}"), window, cx);
                        }
                    };
                    crate::app::confirm(
                        format!("Delete Branch {name}?"),
                        delete_note(&name, own),
                        "Delete Branch",
                        move |this, window, cx| {
                            let name = name.clone();
                            let action = RemoteAction::DeleteBranch { name, own };
                            this.run_remote_in(worktree.clone(), action, window, cx)
                        },
                        window,
                        cx,
                    );
                });
            },
        )
        .detach();
    }

    /// Force Push replaces the remote branch: ask first.
    fn confirm_force_push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::app::confirm(
            "Force Push?",
            "Force Push replaces the remote branch with this branch. Commits that are only on the \
             remote branch are lost. Git refuses the push when the remote branch changed after \
             your last fetch (--force-with-lease).",
            "Force Push",
            |this, window, cx| this.run_remote(RemoteAction::ForcePush, window, cx),
            window,
            cx,
        );
    }

    /// Review's bottom bar, under the diff and the Tree as Browse's is under the editor and the
    /// outline: Pull, Update, a line and New/Checkout on the left; Pull Request, Force Push and Push
    /// on the right. They act on the selected project's worktree. When `width` px is too narrow for
    /// all labels, buttons give up their labels, New/Checkout first and Push last; Pull and Push
    /// keep their counts.
    fn render_bottom_bar(
        &self,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let shown = self.shown_worktree(cx);
        // All are off while one runs; only the running one's button of its worktree says "…".
        let running = self
            .remote_action
            .as_ref()
            .filter(|(_, root)| shown.as_ref() == Some(root))
            .map(|(action, _)| action);
        let off = !self.remote_ready(cx);
        let ahead_behind = shown
            .as_ref()
            .and_then(|root| self.worktrees.iter().find(|w| &w.info.root == root))
            .and_then(|w| match &w.status {
                Load::Ready((b, _)) => b.ahead_behind,
                _ => None,
            });
        let pull_request = self.pull_request_url(cx);
        let label = |a: &RemoteAction| {
            (
                Some(a.button_label(running, ahead_behind)),
                a.short_label(running, ahead_behind),
            )
        };
        // The labels in the bar's order, each with what is left of it in a narrow bar.
        let labels = [
            label(&RemoteAction::Pull),
            label(&RemoteAction::Update),
            label(&RemoteAction::NewBranch(String::new())),
            (pull_request.as_ref().map(|_| "Pull Request".into()), None),
            label(&RemoteAction::ForcePush),
            label(&RemoteAction::Push),
        ];
        let widths = labels
            .iter()
            .map(|(full, short)| match full {
                Some(full) => (
                    small_button_width(short.as_deref(), window, cx),
                    small_button_width(Some(full), window, cx),
                ),
                None => (0., 0.),
            })
            .collect::<Vec<_>>();
        // The bar's px_1 on each side, gap_1 after each child but the last (the spacer and the
        // divider are children too), and the divider's mx_1 on each side and its 1 px.
        let buttons = labels.iter().filter(|l| l.0.is_some()).count();
        let gap = 0.25 * f32::from(cx.theme().font_size);
        let room = width - gap * (buttons + 5) as f32 - 1.;
        let shown = fit_labels(room, &widths, &[2, 1, 3, 4, 0, 5]);
        let text = |i: usize| {
            if shown[i] {
                labels[i].0.clone()
            } else {
                labels[i].1.clone()
            }
        };
        let button = |id: &'static str, i: usize, icon: IconName, tooltip: &'static str| {
            ui::bar_button(id)
                .icon(Icon::new(icon))
                .when_some(text(i), |b, l| b.label(l))
                .tooltip(tooltip)
                .disabled(off)
        };
        ui::bottom_bar(cx)
            .child(
                button(
                    "review-pull",
                    0,
                    IconName::ArrowDownToLine,
                    "Rebase this branch onto its upstream's new commits (git pull --rebase)",
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_remote(RemoteAction::Pull, window, cx)
                })),
            )
            .child(
                button(
                    "review-update",
                    1,
                    IconName::GitPullRequestArrow,
                    "Update the base branch from its remote, then rebase this branch onto it \
                     (git fetch, git rebase)",
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_remote(RemoteAction::Update, window, cx)
                })),
            )
            .child(ui::bar_divider(cx))
            .child(
                button(
                    "review-new-checkout",
                    2,
                    IconName::GitBranchPlus,
                    "Check out a branch, or create one at the checked-out commit (git switch)",
                )
                .on_click(cx.listener(|this, _, window, cx| this.new_or_checkout(window, cx))),
            )
            .child(div().flex_1())
            .when_some(pull_request, |bar, url| {
                bar.child(
                    ui::bar_button("review-pull-request")
                        .icon(Icon::new(IconName::GitPullRequest))
                        .when_some(text(3), |b, l| b.label(l))
                        .tooltip("Open GitHub's page that creates a pull request for this branch")
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            })
            .child(
                button(
                    "review-force-push",
                    4,
                    IconName::ArrowBigUpDash,
                    "Replace the remote branch with this one (--force-with-lease)",
                )
                .on_click(cx.listener(|this, _, window, cx| this.confirm_force_push(window, cx))),
            )
            .child(
                button(
                    "review-push",
                    5,
                    IconName::ArrowUpFromLine,
                    "Push the branch to its upstream, or to origin",
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_remote(RemoteAction::Push, window, cx)
                })),
            )
    }

    /// Opens the picked line in Browse. A side that is in Git opens as a read-only snapshot, so an
    /// old-side line number is never applied to the current working file.
    fn open_in_browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sel), Some(change)) = (
            self.shown.selection.clone(),
            self.shown.selected_change.clone(),
        ) else {
            return;
        };
        let picked = self.shown.picked.clone();
        let side = picked
            .as_ref()
            .map(|p| p.side())
            .unwrap_or(DiffSide::Modified);
        let line = picked.as_ref().map(|p| p.start().saturating_sub(1));
        let Some(uri) = browse_target(&sel.worktree, &change, side) else {
            window.push_notification(
                Notification::error(
                    "This side of the comparison has no file content (the file was added or deleted).",
                ),
                cx,
            );
            return;
        };
        self.show_in_browse(&sel.worktree, uri, line, false, window, cx);
    }

    /// ⌘E: opens the file on disk of the selected row in Browse, in edit mode, also when the diff
    /// compares commits. The picked line shows when it has the same number in that file.
    fn edit_in_browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sel), Some(change)) = (
            self.shown.selection.clone(),
            self.shown.selected_change.clone(),
        ) else {
            return;
        };
        let Some(path) = file_on_disk(&sel.worktree, &change) else {
            let note = format!(
                "There is no file {} on disk to edit.",
                change.path.display()
            );
            window.push_notification(Notification::error(note), cx);
            return;
        };
        let uncommitted = self
            .worktrees
            .iter()
            .find(|w| w.info.root == sel.worktree)
            .and_then(|w| w.list_for(Category::Changes));
        let line = self
            .shown
            .picked
            .as_ref()
            .filter(|p| fits_disk(&change, p.side(), uncommitted))
            .map(|p| p.start().saturating_sub(1));
        self.show_in_browse(&sel.worktree, DocUri::File(path), line, true, window, cx);
    }

    /// Opens `uri` in Browse, with `edit` in edit mode, and shows the Browse view. The tab goes to
    /// the selected project when that is in `worktree`.
    fn show_in_browse(
        &mut self,
        worktree: &Path,
        uri: DocUri,
        line: Option<usize>,
        edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self
            .worktrees
            .iter()
            .find(|w| w.info.root == worktree)
            .and_then(|w| {
                let selected = self.session.read(cx).selected_project(cx);
                w.projects
                    .iter()
                    .copied()
                    .find(|p| Some(*p) == selected)
                    .or_else(|| w.projects.first().copied())
            });
        let Some(project) = project else { return };
        let reveal = line.map(Reveal::Line);
        self.browse.update(cx, |b, cx| {
            if edit {
                b.open_for_edit(project, uri, reveal, window, cx)
            } else {
                b.open_location(project, uri, reveal, window, cx)
            }
        });
        self.session
            .update(cx, |s, cx| s.set_active_view(ViewKind::Browse, cx));
    }

    fn open_row_in_browse(
        &mut self,
        a: &OpenRowInBrowse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.shown.selection.as_ref().is_some_and(|s| {
            s.worktree == a.worktree && s.category == a.change.category && s.path == a.change.path
        });
        if !selected {
            self.select(a.worktree.clone(), a.change.clone(), cx);
        }
        if a.edit {
            self.edit_in_browse(window, cx);
        } else {
            self.open_in_browse(window, cx);
        }
    }

    /// Collapses or expands a folder of a category's tree, or with `GROUP` the whole category.
    fn toggle_folder(&mut self, worktree: PathBuf, category: Category, path: String) {
        let key = (worktree, category, path);
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
    }

    /// Checks or unchecks every listed file of `category`.
    fn check_category(&mut self, worktree: &std::path::Path, category: Category, on: bool) {
        let Some(list) = self
            .worktrees
            .iter()
            .find(|w| w.info.root == worktree)
            .and_then(|w| w.list_for(category))
        else {
            return;
        };
        let paths: Vec<GitPath> = list
            .iter()
            .filter(|c| c.category == category)
            .map(|c| c.path.clone())
            .collect();
        self.checks.set_all(worktree, &paths, on);
    }

    /// The rows of one category: its header, then its changes as a tree of folders.
    fn push_category(
        &self,
        rows: &mut Vec<Row>,
        root: &std::path::Path,
        category: Category,
        list: &Arc<[Change]>,
        compact: bool,
    ) {
        let items: Vec<usize> = (0..list.len())
            .filter(|&i| list[i].category == category)
            .collect();
        if items.is_empty() {
            return;
        }
        // The checkbox of the group or of a folder; `None` when no file in it has one.
        let check = |items: &[usize]| {
            let files = items.iter().map(|&i| &list[i]).filter(|c| can_check(c));
            let mut paths = files.map(|c| &c.path).peekable();
            let any = paths.peek().is_some();
            any.then(|| self.checks.state(root, paths))
        };
        let collapsed = |path: &str| {
            self.collapsed
                .contains(&(root.to_path_buf(), category, path.to_string()))
        };
        rows.push(Row::Category {
            category,
            count: items.len(),
            worktree: root.to_path_buf(),
            collapsed: collapsed(GROUP),
            check: check(&items),
        });
        let paths: Vec<(usize, String)> = items
            .iter()
            .take(MAX_ROWS_PER_CATEGORY)
            .map(|&i| (i, list[i].path.display()))
            .collect();
        for item in change_tree(&paths, compact, &collapsed) {
            match item {
                TreeItem::Folder {
                    path,
                    name,
                    depth,
                    changes,
                } => {
                    let files: Vec<GitPath> =
                        changes.iter().map(|&i| list[i].path.clone()).collect();
                    rows.push(Row::Folder {
                        worktree: root.to_path_buf(),
                        category,
                        collapsed: collapsed(&path),
                        check: check(&changes),
                        path,
                        name,
                        depth,
                        files,
                    });
                }
                TreeItem::Change { index, depth } => {
                    let change = &list[index];
                    // A row's own category: branch lists also hold Untracked rows.
                    let selected = self.shown.selection.as_ref().is_some_and(|s| {
                        s.worktree == root && s.category == change.category && s.path == change.path
                    });
                    rows.push(Row::Change {
                        worktree: root.to_path_buf(),
                        list: list.clone(),
                        index,
                        depth,
                        selected,
                        checked: can_check(change)
                            .then(|| self.checks.is_checked(root, &change.path)),
                    });
                }
            }
        }
        if items.len() > MAX_ROWS_PER_CATEGORY && !collapsed(GROUP) {
            let tool = if two_commits(category) {
                "git diff"
            } else {
                "git status"
            };
            rows.push(Row::Note {
                text: format!(
                    "{} more {} changes are not listed. Use {tool} in the Terminal.",
                    items.len() - MAX_ROWS_PER_CATEGORY,
                    category.label().to_lowercase()
                ),
                tone: Tone::Warning,
                retry: None,
            });
        }
    }

    /// The rows of a comparison with the base: Branch commits, or a branch of the branch list. The
    /// base and its button are in the top row; the list says only why there is nothing to compare.
    fn push_branch(
        &self,
        rows: &mut Vec<Row>,
        root: &Path,
        branch: &Load<BranchOutcome>,
        category: Category,
        compact: bool,
    ) {
        if let Some((text, tone)) = comparison_note(branch) {
            rows.push(Row::Note {
                text,
                tone,
                retry: None,
            });
        } else if let Load::Ready(BranchOutcome::Ready(d)) = branch {
            self.push_category(rows, root, category, &d.changes, compact);
        }
    }

    /// Flattens worktrees and changes into fixed-height rows for a virtualized list.
    fn list_rows(&self, cx: &App) -> Vec<Row> {
        let ws = self.session.read(cx);
        let branch_mode = ws.ui(cx).review_mode == ReviewMode::BranchCommits;
        // Chains of single folders share a row, as in Browse.
        let compact = crate::config::tree_options(cx).compact_folders;
        let selected = ws.selected_project(cx);
        let mut rows = Vec::new();
        let visible: Vec<&WorktreeReview> = self
            .worktrees
            .iter()
            .filter(|w| w.shown_for(selected))
            .collect();
        if visible.is_empty() {
            rows.push(Row::Note {
                text: if ws.open(cx).is_empty() {
                    "No open project. Open one in the Projects bar.".into()
                } else {
                    "The selected project is not in a Git worktree.".into()
                },
                tone: Tone::Muted,
                retry: None,
            });
        }
        for w in visible {
            rows.push(Row::Worktree {
                name: w.info.name(),
                linked: w.info.is_linked(),
                refreshing: w.refreshing,
            });
            if let Some(c) = self
                .shown
                .commit
                .as_ref()
                .filter(|c| c.worktree == w.info.root)
            {
                let note = |text: String, tone| Row::Note {
                    text,
                    tone,
                    retry: None,
                };
                match &c.changes {
                    Load::Loading => rows.push(note("Reading the commit…".into(), Tone::Muted)),
                    Load::Failed(e) => rows.push(note(
                        format!("Reading the commit failed: {e}"),
                        Tone::Danger,
                    )),
                    Load::Ready(ch) if ch.changes.is_empty() => {
                        rows.push(note("This commit changes no files.".into(), Tone::Muted))
                    }
                    Load::Ready(ch) => self.push_category(
                        &mut rows,
                        &w.info.root,
                        Category::Commit,
                        &ch.changes,
                        compact,
                    ),
                }
                continue;
            }
            if let Some(b) = self
                .shown
                .branch
                .as_ref()
                .filter(|b| b.worktree == w.info.root)
            {
                self.push_branch(&mut rows, &w.info.root, &b.diff, Category::Branch, compact);
                continue;
            }
            match (&w.status, branch_mode) {
                (Load::Loading, _) => rows.push(Row::Note {
                    text: "Reading Git status…".into(),
                    tone: Tone::Muted,
                    retry: None,
                }),
                (Load::Failed(e), _) => rows.push(Row::Note {
                    text: format!("Git status failed: {e}"),
                    tone: Tone::Danger,
                    retry: Some(w.info.root.clone()),
                }),
                (Load::Ready(_), true) => self.push_branch(
                    &mut rows,
                    &w.info.root,
                    &w.branch,
                    Category::BranchCommits,
                    compact,
                ),
                (Load::Ready((_, list)), false) if list.is_empty() => rows.push(Row::Note {
                    text: "No local changes.".into(),
                    tone: Tone::Muted,
                    retry: None,
                }),
                (Load::Ready((_, list)), false) => {
                    for category in [Category::Conflicted, Category::Changes, Category::Untracked] {
                        self.push_category(&mut rows, &w.info.root, category, list, compact);
                    }
                }
            }
        }
        rows
    }

    /// The shown worktree and its status rows, once they are read.
    fn shown_list(&self, cx: &App) -> Option<(PathBuf, &[Change])> {
        let selected = self.session.read(cx).selected_project(cx);
        let w = self.worktrees.iter().find(|w| w.shown_for(selected))?;
        match &w.status {
            Load::Ready((_, list)) => Some((w.info.root.clone(), &list[..])),
            _ => None,
        }
    }

    /// ⌘Enter in the commit message: commits, as the Commit button does when it is enabled.
    fn commit_from_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_commit_now(cx) {
            self.commit_checked(window, cx);
        }
    }

    /// Commit can run: Uncommitted mode shows the message box, a file is checked, the message is
    /// not blank and no write runs.
    fn can_commit_now(&self, cx: &App) -> bool {
        if self.session.read(cx).ui(cx).review_mode == ReviewMode::BranchCommits
            || self.shows_snapshot()
        {
            return false;
        }
        let Some((root, list)) = self.shown_list(cx) else {
            return false;
        };
        // Amend can change only the message.
        let some_checked = self.checks.any_checked(&root, list) || self.amends(&root);
        let blank = self
            .messages
            .get(&root)
            .is_none_or(|(m, _)| commit::is_blank(&m.read(cx).value()));
        commit::can_commit(self.writing.is_some(), some_checked, blank)
    }

    /// The Amend check box of worktree `root`. On, it puts the last commit's message in an empty
    /// message box.
    fn set_amend(&mut self, root: PathBuf, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !on {
            self.amend.remove(&root);
        } else if self.amend.insert(root.clone()) {
            let blank = self
                .messages
                .get(&root)
                .is_none_or(|(m, _)| commit::is_blank(&m.read(cx).value()));
            if blank {
                self.use_last_message(window, cx);
            }
        }
        cx.notify();
    }

    /// Whether the branch of worktree `root` has a commit yet, which Amend can change.
    fn has_commit(&self, root: &Path) -> bool {
        self.worktrees.iter().any(|w| {
            w.info.root == root && matches!(&w.status, Load::Ready((b, _)) if !b.is_unborn())
        })
    }

    /// Whether Commit in worktree `root` changes the last commit.
    fn amends(&self, root: &Path) -> bool {
        self.amend.contains(root) && self.has_commit(root)
    }

    /// Pull, Update, Push, Force Push and New/Checkout can start: a worktree shows and no
    /// [`RemoteAction`] runs.
    fn remote_ready(&self, cx: &App) -> bool {
        self.remote_action.is_none() && self.shown_worktree(cx).is_some()
    }

    /// GitHub's page that creates a pull request for the shown worktree's branch: when `origin`
    /// is on GitHub and the upstream is a branch of `origin` other than the base.
    fn pull_request_url(&self, cx: &App) -> Option<String> {
        let root = self.shown_worktree(cx)?;
        let w = self.worktrees.iter().find(|w| w.info.root == root)?;
        let Load::Ready((branch, _)) = &w.status else {
            return None;
        };
        let base = self.session.read(cx).store(cx).review_base.get(&root);
        let name = pull_request_branch(branch.upstream.as_deref(), base.map(String::as_str))?;
        Some(push::pull_request_url(w.github.as_deref()?, name))
    }

    /// The message box under the list, with the last-message button and Generate above it, and the
    /// Commit button of the bar under it. Only in Uncommitted mode, for the shown worktree once its
    /// status is read.
    fn render_commit_box(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Button)> {
        if self.session.read(cx).ui(cx).review_mode == ReviewMode::BranchCommits
            || self.shows_snapshot()
        {
            return None;
        }
        let (root, list) = self.shown_list(cx)?;
        let has_commit = self.has_commit(&root);
        let amend = self.amends(&root);
        let files_checked = self.checks.any_checked(&root, list);
        // Amend can change only the message.
        let some_checked = files_checked || amend;
        let message =
            self.messages
                .entry(root.clone())
                .or_insert_with(|| {
                    let state = cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .placeholder("Commit message")
                            .auto_grow(2, 6)
                    });
                    let sub =
                        cx.subscribe_in(&state, window, |this, _, ev: &InputEvent, window, cx| {
                            match ev {
                                InputEvent::Change => cx.notify(),
                                InputEvent::PressEnter {
                                    secondary: true, ..
                                } => this.commit_from_message(window, cx),
                                _ => {}
                            }
                        });
                    (state, sub)
                })
                .0
                .clone();
        let blank = commit::is_blank(&message.read(cx).value());
        let busy = self.writing.is_some();
        let committing = self
            .writing
            .as_ref()
            .is_some_and(|(r, running)| *r == root && *running == COMMITTING);
        let theme = cx.theme();
        let configured = cx
            .try_global::<CommitMessage>()
            .is_some_and(|c| c.0.is_some());
        let generating_here = self.generating.as_ref() == Some(&root);
        // Off with Commit: nothing is checked, or a write runs.
        let message_off = busy || !some_checked;
        let commit = ui::bar_button("commit")
            .icon(Icon::new(gpui_kit::assets::IconName::GitCommitHorizontal))
            .label(match (committing, amend) {
                (true, _) => COMMITTING,
                (false, true) => "Amend",
                (false, false) => "Commit",
            })
            .disabled(!commit::can_commit(busy, some_checked, blank))
            .on_click(cx.listener(|this, _, window, cx| this.commit_checked(window, cx)));
        let message_box =
            v_flex()
                .gap_2()
                .p_2()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            ui::bar_button("last-message")
                                .icon(Icon::new(gpui_kit::assets::IconName::RotateCcwClock))
                                .tooltip("Use the last commit's message")
                                .disabled(message_off)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.use_last_message(window, cx)
                                })),
                        )
                        .child(
                            ui::bar_button("generate")
                                .icon(Icon::new(gpui_kit::assets::IconName::Sparkles))
                                .label(if generating_here {
                                    "Generating…"
                                } else {
                                    "Generate"
                                })
                                .disabled(
                                    !configured || !files_checked || self.generating.is_some(),
                                )
                                .when_some(generate_tooltip(configured, files_checked), |b, t| {
                                    b.tooltip(t)
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.generate_message(window, cx)
                                })),
                        )
                        .child(div().flex_1())
                        .child({
                            let (view, root) = (cx.entity().downgrade(), root.clone());
                            Checkbox::new("amend")
                                .label("Amend")
                                .checked(amend)
                                .disabled(busy || !has_commit)
                                .tooltip(
                                    "Change the last commit instead of making a new one. A \
                                     pushed commit then needs Force Push.",
                                )
                                .on_click(move |on, window, cx| {
                                    let on = *on;
                                    let _ = view.update(cx, |this, cx| {
                                        this.set_amend(root.clone(), on, window, cx)
                                    });
                                })
                        }),
                )
                .child(Textarea::new(&message).disabled(message_off))
                .into_any_element();
        Some((message_box, commit))
    }

    /// The bar under the list: Refresh on the left and `commit` on the right. When `width` px is too
    /// narrow for both labels, Refresh shows only its icon.
    fn render_list_bar(
        &self,
        width: f32,
        commit: Option<Button>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let full = |label| small_button_width(Some(label), window, cx);
        // Room for "Committing…", so a commit does not change Refresh.
        let used = full("Refresh") + commit.as_ref().map_or(0., |_| full(COMMITTING));
        // The bar's px_1 on each side, and gap_1 on each side of the spacer.
        let room = width - f32::from(cx.theme().font_size);
        ui::bottom_bar(cx)
            // Not off while a Git command runs: it also reloads the changes and the Tree.
            .child(
                ui::bar_button("review-refresh")
                    .icon(Icon::new(IconName::RefreshCw))
                    .when(used <= room, |b| b.label("Refresh"))
                    .tooltip("Reload the changes and the Tree, and fetch from origin (⌘R)")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_all(cx);
                        this.fetch_origin(cx);
                    })),
            )
            .child(div().flex_1())
            .children(commit)
    }

    /// Puts the whole message of the last commit in the message box. It replaces the text and
    /// keeps undo, as Generate does.
    fn use_last_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.shown_worktree(cx) else {
            return;
        };
        let name = self.worktree_name(&root);
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let r = root.clone();
                let result = cx
                    .background_spawn(async move { commit::last_message(&r) })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    match result {
                        Ok(text) => {
                            if let Some((m, _)) = this.messages.get(&root) {
                                m.update(cx, |m, cx| m.replace_all(text, window, cx));
                            }
                        }
                        Err(e) => show_failure(
                            failure_title(LAST_MESSAGE, &name),
                            format!("{e:#}"),
                            window,
                            cx,
                        ),
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    /// Runs the `commit_message` command for the checked files of the shown worktree, in the
    /// background. Its text goes into that worktree's message box, also when another worktree is
    /// shown by then. A Commit of that worktree stops it.
    fn generate_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.generating.is_some() {
            return;
        }
        let Some(command) = cx.try_global::<CommitMessage>().and_then(|c| c.0.clone()) else {
            return;
        };
        let env = self.session.read(cx).login_env(cx);
        let Some((root, list)) = self.shown_list(cx) else {
            return;
        };
        let paths = self.checks.picked(&root, list).paths;
        if paths.is_empty() {
            return;
        }
        self.generating = Some(root.clone());
        let name = self.worktree_name(&root);
        cx.notify();
        let stop = Arc::new(AtomicBool::new(false));
        self._generate_task = Some(cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let r = root.clone();
                let flag = stop.clone();
                // When this task is dropped, the guard stops the command.
                let _stop = message::StopOnDrop(stop);
                let result = cx
                    .background_spawn(async move {
                        let env = env.unwrap_or_default();
                        let diff = message::checked_diff(&r, &paths, message::DIFF_LIMIT)?;
                        let limit = message::TIME_LIMIT;
                        message::generate(&command, &env, &r, &paths, &diff, limit, &flag)
                    })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.generating = None;
                    match result {
                        Ok(text) => {
                            if let Some((m, _)) = this.messages.get(&root) {
                                // Replaces the text and keeps undo, so typed text can come back.
                                m.update(cx, |m, cx| m.replace_all(text, window, cx));
                            }
                        }
                        Err(e) => show_failure(
                            failure_title("Generate", &name),
                            format!("{e:#}"),
                            window,
                            cx,
                        ),
                    }
                    cx.notify();
                });
            },
        ));
    }

    /// Runs `job` on the worktree `root` in the background, unless another write runs (Commit, Add
    /// to Git, Discard, Add to .gitignore, Undo). Then `done` gets its result, and Review reads `root`
    /// again, also when another worktree is shown by then. False when another write runs.
    fn run_write<T: Send + 'static>(
        &mut self,
        root: PathBuf,
        running: &'static str,
        job: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.writing.is_some() {
            return false;
        }
        self.writing = Some((root.clone(), running));
        cx.notify();
        self._write_task = Some(cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let result = cx.background_spawn(async move { job() }).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.writing = None;
                    done(this, result, window, cx);
                    this.refresh(&root, cx);
                    cx.notify();
                });
            },
        ));
        true
    }

    /// Commit of the checked files of the shown worktree. Its note names that worktree.
    fn commit_checked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((root, list)) = self.shown_list(cx) else {
            return;
        };
        let picked = self.checks.picked(&root, list);
        let message = self
            .messages
            .get(&root)
            .map(|(m, _)| m.read(cx).value().to_string())
            .unwrap_or_default();
        let name = self.worktree_name(&root);
        let amend = self.amends(&root);
        let r = root.clone();
        let job = move || {
            let (deleted, untracked, paths) = (&picked.deleted, &picked.untracked, &picked.paths);
            if amend {
                commit::amend(&r, deleted, untracked, paths, &message)
                    .map(|id| format!("Amended the last commit ({id})."))
            } else {
                commit::commit(&r, deleted, untracked, paths, &message)
                    .map(|id| format!("Committed {} ({id}).", files(picked.files)))
            }
        };
        let target = root.clone();
        let done = move |this: &mut Self,
                         result: anyhow::Result<String>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            if result.is_ok() {
                // A message being generated would describe the commit just made. Dropping its
                // task also stops its command.
                if this.generating.as_ref() == Some(&root) {
                    this.generating = None;
                    this._generate_task = None;
                }
                if let Some((m, _)) = this.messages.get(&root) {
                    m.update(cx, |m, cx| m.set_value("", window, cx));
                }
                this.amend.remove(&root);
            }
            let what = if amend { "Amend" } else { "Commit" };
            report(what, &name, result, window, cx);
        };
        self.run_write(target, COMMITTING, job, done, window, cx);
    }

    /// The listed changes of `category` in `worktree`: those at `paths`, or with `None` all of
    /// them. A commit of the Tree and a branch of the branch list have lists of their own.
    fn listed(
        &self,
        worktree: &Path,
        category: Category,
        paths: Option<&[GitPath]>,
    ) -> Vec<Change> {
        let list = match category {
            Category::Commit => self
                .shown
                .commit
                .as_ref()
                .filter(|c| c.worktree == worktree)
                .and_then(|c| c.changes.rows()),
            Category::Branch => self
                .shown
                .branch
                .as_ref()
                .filter(|b| b.worktree == worktree)
                .and_then(|b| b.diff.rows()),
            _ => self
                .worktrees
                .iter()
                .find(|w| w.info.root == worktree)
                .and_then(|w| w.list_for(category)),
        };
        let Some(list) = list else {
            return Vec::new();
        };
        let wanted: Option<HashSet<&GitPath>> = paths.map(|p| p.iter().collect());
        list.iter()
            .filter(|c| {
                c.category == category && wanted.as_ref().is_none_or(|w| w.contains(&c.path))
            })
            .cloned()
            .collect()
    }

    /// The two commits of the comparison that rows of `category` come from (see [`two_commits`]).
    fn range_for(&self, worktree: &Path, category: Category) -> Option<(String, String)> {
        match category {
            Category::Commit => self.shown.commit.as_ref().and_then(ShownCommit::range),
            Category::Branch => self.shown.branch.as_ref().and_then(|b| b.diff.range()),
            _ => self
                .worktrees
                .iter()
                .find(|w| w.info.root == worktree)
                .and_then(|w| w.branch.range()),
        }
    }

    /// List menu: Copy Diff. Copies the patches of the row's files as Review shows them, new files
    /// too. A repository inside this one has none.
    fn copy_rows_diff(&mut self, a: &CopyDiff, window: &mut Window, cx: &mut Context<Self>) {
        let root = a.worktree.clone();
        let name = self.worktree_name(&root);
        let listed = self.listed(&root, a.category, a.paths.as_deref());
        let picked = pick(listed.iter().filter(|c| !c.is_repository()));
        if picked.paths.is_empty() {
            let nothing = done_note(&name, "Nothing to copy.");
            window.push_notification(Notification::success(nothing), cx);
            return;
        }
        let range = if two_commits(a.category) {
            // The rows of a comparison come with its commits.
            let Some(range) = self.range_for(&root, a.category) else {
                return;
            };
            Some(range)
        } else {
            None
        };
        // A whole comparison needs no file names, so it can have more than Git's command line holds.
        let whole = a.paths.is_none();
        let paths = picked.paths;
        let done = format!("Copied the diff of {}.", files(picked.files));
        cx.spawn_in(window, async move |_, cx: &mut AsyncWindowContext| {
            let r = root.clone();
            let diff = cx
                .background_spawn(async move {
                    match range {
                        Some((base, head)) => {
                            let paths = (!whole).then_some(&paths[..]);
                            message::range_diff(&r, &base, &head, paths, COPY_LIMIT)
                        }
                        None => message::checked_diff(&r, &paths, COPY_LIMIT),
                    }
                })
                .await;
            let _ = cx.update(|window, cx| {
                let result = diff.map(|diff| {
                    cx.write_to_clipboard(ClipboardItem::new_string(diff));
                    done
                });
                report("Copy Diff", &name, result, window, cx);
            });
        })
        .detach();
    }

    /// List menu: Add to Git. A repository inside this one stays untracked: Git would add it as a
    /// submodule that has no URL.
    fn add_rows(&mut self, a: &AddRows, window: &mut Window, cx: &mut Context<Self>) {
        let root = a.worktree.clone();
        let name = self.worktree_name(&root);
        let listed = self.listed(&root, Category::Untracked, a.paths.as_deref());
        let paths = pick(listed.iter().filter(|c| !c.is_repository())).untracked;
        if paths.is_empty() {
            let nothing = done_note(&name, "Nothing to add.");
            window.push_notification(Notification::success(nothing), cx);
            return;
        }
        let text = format!("Added {} to Git.", files(paths.len()));
        let r = root.clone();
        self.run_write(
            root,
            "Adding…",
            move || commit::add(&r, &paths).map(|()| text),
            move |_, result, window, cx| report("Add to Git", &name, result, window, cx),
            window,
            cx,
        );
    }

    /// List menu: Discard. Its note has Undo; nothing asks first.
    fn discard_rows(&mut self, a: &DiscardRows, window: &mut Window, cx: &mut Context<Self>) {
        let root = a.worktree.clone();
        let name = self.worktree_name(&root);
        let listed = self.listed(&root, a.category, a.paths.as_deref());
        let picked = pick(listed.iter().filter(|c| discard::can_discard(c)));
        if picked.paths.is_empty() {
            let nothing = done_note(&name, "Nothing to discard.");
            window.push_notification(Notification::success(nothing), cx);
            return;
        }
        let (r, category) = (root.clone(), a.category);
        let job = move || discard::discard(&r, category, &picked, discard::UNDO_LIMIT);
        let target = root.clone();
        let done = move |this: &mut Self,
                         result: anyhow::Result<discard::Discarded>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            let d = match result {
                Ok(d) => d,
                Err(e) => {
                    return show_failure(
                        failure_title("Discard", &name),
                        format!("{e:#}"),
                        window,
                        cx,
                    );
                }
            };
            if d.failed.is_none() || !d.undo.is_empty() {
                this.undo_note(root, &name, d.undo, window, cx);
            }
            if let Some(text) = d.failed {
                show_failure(failure_title("Discard", &name), text, window, cx);
            }
        };
        self.run_write(target, "Discarding…", job, done, window, cx);
    }

    /// The note of a discard, with Undo when a file on disk changed. The note holds the discarded
    /// content: closing it drops the Undo. A click while another write runs does nothing, and the
    /// note stays.
    fn undo_note(
        &self,
        root: PathBuf,
        name: &str,
        undo: discard::Undo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = done_note(name, &format!("Discarded {}.", files(undo.len())));
        if undo.is_empty() {
            return window.push_notification(Notification::success(text), cx);
        }
        let undo = Rc::new(RefCell::new(Some(undo)));
        let view = cx.entity().downgrade();
        window.push_notification(
            Notification::success(text).action(move |_, _, cx| {
                let (undo, view, root) = (undo.clone(), view.clone(), root.clone());
                Button::new("undo").label("Undo").on_click(cx.listener(
                    move |note, _, window, cx| {
                        let Some(kept) = undo.borrow_mut().take() else {
                            return;
                        };
                        let root = root.clone();
                        match view.update(cx, |this, cx| this.put_back(root, kept, window, cx)) {
                            Ok(Ok(())) => note.dismiss(window, cx),
                            Ok(Err(kept)) => *undo.borrow_mut() = Some(kept),
                            Err(_) => {}
                        }
                    },
                ))
            }),
            cx,
        );
    }

    /// Undo of a discard. Gives `undo` back while another write runs.
    fn put_back(
        &mut self,
        root: PathBuf,
        undo: discard::Undo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), discard::Undo> {
        if self.writing.is_some() {
            return Err(undo);
        }
        let name = self.worktree_name(&root);
        let target = root.clone();
        let done = move |this: &mut Self,
                         result: anyhow::Result<discard::PutBack>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            let back = match result {
                Ok(back) => back,
                Err(e) => {
                    let title = failure_title("Undo", &name);
                    return show_failure(title, format!("{e:#}"), window, cx);
                }
            };
            let mut text = format!("Put back {}.", files(back.put));
            if back.changed.is_empty() && back.failed.is_none() {
                let text = done_note(&name, &text);
                return window.push_notification(Notification::success(text), cx);
            }
            if !back.changed.is_empty() {
                let names: Vec<String> = back.changed.iter().map(GitPath::display).collect();
                text.push_str(&format!(
                    "\n\nThese files changed after the discard, so Undo left them as they are:\n{}",
                    names.join("\n")
                ));
            }
            if let Some(failed) = &back.failed {
                text.push_str(&format!(
                    "\n\nThese files could not be put back. A new note keeps their Undo:\n{failed}"
                ));
            }
            let title = if back.failed.is_some() {
                failure_title("Undo", &name)
            } else {
                format!("Undo in {name} skipped {}", files(back.changed.len()))
            };
            show_failure(title, text, window, cx);
            if !back.rest.is_empty() {
                this.undo_note(root, &name, back.rest, window, cx);
            }
        };
        self.run_write(
            target,
            "Undoing…",
            move || Ok(undo.put_back()),
            done,
            window,
            cx,
        );
        Ok(())
    }

    /// List menu: Add to .gitignore.
    fn ignore_file(&mut self, a: &IgnoreFile, window: &mut Window, cx: &mut Context<Self>) {
        let root = a.worktree.clone();
        let name = self.worktree_name(&root);
        let text = format!("Added {} to .gitignore.", a.path.display());
        let (r, path) = (root.clone(), a.path.clone());
        let job = move || discard::add_to_gitignore(&r, &path).map(|()| text);
        self.run_write(
            root,
            "Ignoring…",
            job,
            move |_, result, window, cx| report("Add to .gitignore", &name, result, window, cx),
            window,
            cx,
        );
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.list_rows(cx);
        let view = cx.entity().downgrade();
        let theme = cx.theme().clone();
        let row_colors = crate::config::row_colors(&theme);
        uniform_list("review-list", rows.len(), move |range, _, cx| {
            range
                .map(|ix| {
                    let row = rows[ix].clone();
                    let view = view.clone();
                    let tone_color = |tone: Tone| match tone {
                        Tone::Muted => theme.muted_foreground,
                        Tone::Danger => theme.danger,
                        Tone::Warning => theme.warning,
                    };
                    let base = ui::list_line(("review-row", ix)).gap_2();
                    let clickable = |selected: bool| {
                        ui::list_row(("review-row", ix), selected, row_colors, cx).gap_2()
                    };
                    // In a group with checkboxes, a row without one keeps the place of it empty.
                    let no_checkbox =
                        |category| checkable(category).then(|| div().size_4().flex_none());
                    match row {
                        Row::Worktree {
                            name,
                            linked,
                            refreshing,
                        } => base
                            .pt_1()
                            .child(Icon::new(gpui_kit::assets::IconName::FolderGit2).small())
                            .child(Label::new(name).font_semibold().text_sm())
                            .when(linked, |h| {
                                h.child(
                                    Label::new("linked worktree")
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .truncate(),
                                )
                            })
                            .when(refreshing, |h| {
                                h.child(
                                    Label::new("refreshing…")
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .truncate(),
                                )
                            })
                            .into_any_element(),
                        Row::Note { text, tone, retry } => base
                            .child(
                                Label::new(text)
                                    .text_xs()
                                    .truncate()
                                    .flex_1()
                                    .text_color(tone_color(tone)),
                            )
                            .when_some(retry, |h, root| {
                                h.child(ui::line_button(("retry", ix)).label("Retry").on_click(
                                    move |_, _, cx| {
                                        let _ = view.update(cx, |this, cx| this.refresh(&root, cx));
                                    },
                                ))
                            })
                            .into_any_element(),
                        Row::Category {
                            category,
                            count,
                            worktree,
                            collapsed,
                            check,
                        } => {
                            let toggle = (view.clone(), worktree.clone());
                            let menu = (view.clone(), worktree.clone());
                            let diff = copy_diff(&worktree, category, None);
                            clickable(false)
                                .pl_3()
                                .when(check.is_none(), |h| h.children(no_checkbox(category)))
                                .when_some(check, |h, (all, some)| {
                                    let view = view.clone();
                                    h.child(
                                        Checkbox::new(("check-category", ix))
                                            .checked(all)
                                            .indeterminate(some && !all)
                                            .on_click(move |on, _, cx| {
                                                cx.stop_propagation();
                                                let on = *on;
                                                let _ = view.update(cx, |this, cx| {
                                                    this.check_category(&worktree, category, on);
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                })
                                .child(
                                    Icon::new(if collapsed {
                                        IconName::ChevronRight
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                                )
                                .child(
                                    Label::new(format!("{} ({count})", category.label()))
                                        .text_xs()
                                        .font_semibold(),
                                )
                                .on_click(move |_, _, cx| {
                                    let (view, worktree) = toggle.clone();
                                    let _ = view.update(cx, |this, cx| {
                                        this.toggle_folder(worktree, category, GROUP.into());
                                        cx.notify();
                                    });
                                })
                                .when_some(diff, |h, diff| {
                                    h.on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                                        let (view, worktree) = &menu;
                                        let off = writing(view, cx);
                                        let items = NativeMenu::new();
                                        let items =
                                            write_items(items, worktree, category, None, off);
                                        let items = if items.is_empty() {
                                            items
                                        } else {
                                            items.separator()
                                        };
                                        let items = items.menu("Copy Diff", Box::new(diff.clone()));
                                        show_row_menu(view, items, ev, window, cx);
                                    })
                                })
                                .into_any_element()
                        }
                        Row::Folder {
                            worktree,
                            category,
                            path,
                            name,
                            depth,
                            collapsed,
                            check,
                            files,
                        } => {
                            let toggle = (view.clone(), worktree.clone());
                            let menu =
                                (view.clone(), worktree.clone(), path.clone(), files.clone());
                            clickable(false)
                                .pl(tree_indent(depth))
                                .when(check.is_none(), |h| h.children(no_checkbox(category)))
                                .when_some(check, |h, (all, some)| {
                                    let view = view.clone();
                                    h.child(
                                        Checkbox::new(("check-folder", ix))
                                            .checked(all)
                                            .indeterminate(some && !all)
                                            .on_click(move |on, _, cx| {
                                                cx.stop_propagation();
                                                let on = *on;
                                                let _ = view.update(cx, |this, cx| {
                                                    this.checks.set_all(&worktree, &files, on);
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                })
                                .child(
                                    Icon::new(if collapsed {
                                        IconName::ChevronRight
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                                )
                                .child(
                                    Label::new(name)
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis_start()
                                        .flex_1()
                                        .min_w(px(64.)),
                                )
                                .on_click(move |_, _, cx| {
                                    let (view, worktree) = toggle.clone();
                                    let path = path.clone();
                                    let _ = view.update(cx, |this, cx| {
                                        this.toggle_folder(worktree, category, path);
                                        cx.notify();
                                    });
                                })
                                .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                                    let (view, worktree, path, files) = &menu;
                                    let paths = Some(files.clone());
                                    let off = writing(view, cx);
                                    let items = NativeMenu::new();
                                    let items = write_items(items, worktree, category, paths, off);
                                    let items = if items.is_empty() {
                                        items
                                    } else {
                                        items.separator()
                                    };
                                    let full = worktree.join(path);
                                    let diff = copy_diff(worktree, category, Some(files.clone()));
                                    let items = copy_and_reveal(items, path.clone(), diff, full);
                                    show_row_menu(view, items, ev, window, cx);
                                })
                                .into_any_element()
                        }
                        Row::Change {
                            worktree,
                            list,
                            index,
                            depth,
                            selected,
                            checked,
                        } => {
                            let change = &list[index];
                            // Its folder row holds the rest of the path.
                            let path = change.path.display();
                            let (_, name) = split_name(&path);
                            let label = match &change.orig_path {
                                Some(o) => format!("{} → {name}", o.display()),
                                None => name.to_string(),
                            };
                            let color = match change.kind {
                                ChangeKind::Added | ChangeKind::Untracked => theme.success,
                                ChangeKind::Deleted => theme.danger,
                                ChangeKind::Unmerged { .. } => theme.warning,
                                _ => theme.info,
                            };
                            let mode = change.mode_change.clone();
                            let lines = change.lines;
                            let letter = change.kind.letter();
                            let menu = (view.clone(), worktree.clone(), list.clone());
                            clickable(selected)
                                .pl(tree_indent(depth))
                                .when(checked.is_none(), |h| {
                                    h.children(no_checkbox(change.category))
                                })
                                .when_some(checked, |h, on| {
                                    let (view, worktree) = (view.clone(), worktree.clone());
                                    let path = change.path.clone();
                                    h.child(Checkbox::new(("check", ix)).checked(on).on_click(
                                        move |on, _, cx| {
                                            cx.stop_propagation();
                                            let on = *on;
                                            let _ = view.update(cx, |this, cx| {
                                                this.checks.set(&worktree, &path, on);
                                                cx.notify();
                                            });
                                        },
                                    ))
                                })
                                .child(
                                    Label::new(letter)
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_color(color),
                                )
                                .child(
                                    // Cut on the left, so the file name stays in sight.
                                    Label::new(label)
                                        .text_sm()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis_start()
                                        .flex_1()
                                        .min_w(px(64.)),
                                )
                                .when_some(mode, |h, (a, b)| {
                                    h.child(
                                        Label::new(format!("{a}→{b}"))
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .truncate(),
                                    )
                                })
                                .when_some(lines, |h, (added, deleted)| {
                                    let count = |text: String, color: Hsla| {
                                        Label::new(text)
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(color)
                                    };
                                    // All or nothing: in a row too narrow for them, the counts
                                    // wrap below the empty first child, out of sight.
                                    h.child(
                                        h_flex()
                                            .min_w_0()
                                            .h(px(ui::LIST_ROW_HEIGHT))
                                            .flex_wrap()
                                            .overflow_hidden()
                                            .child(div().h(px(ui::LIST_ROW_HEIGHT)))
                                            .child(
                                                h_flex()
                                                    .flex_none()
                                                    .gap_1()
                                                    .when(added > 0, |h| {
                                                        h.child(count(
                                                            format!("+{added}"),
                                                            theme.success,
                                                        ))
                                                    })
                                                    .when(deleted > 0, |h| {
                                                        h.child(count(
                                                            format!("−{deleted}"),
                                                            theme.danger,
                                                        ))
                                                    }),
                                            ),
                                    )
                                })
                                .on_click(move |_, _, cx| {
                                    let (worktree, change) =
                                        (worktree.clone(), list[index].clone());
                                    let _ = view
                                        .update(cx, |this, cx| this.select(worktree, change, cx));
                                })
                                .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                                    let (view, worktree, list) = &menu;
                                    let change = &list[index];
                                    let category = change.category;
                                    let no_file =
                                        browse_target(worktree, change, DiffSide::Modified)
                                            .is_none();
                                    let no_edit = file_on_disk(worktree, change).is_none();
                                    let open = |edit| {
                                        Box::new(OpenRowInBrowse {
                                            worktree: worktree.clone(),
                                            change: change.clone(),
                                            edit,
                                        })
                                    };
                                    let busy = writing(view, cx);
                                    let off = busy || !discard::can_discard(change);
                                    let only = Some(vec![change.path.clone()]);
                                    let diff = copy_diff(worktree, category, only.clone());
                                    let mut items = NativeMenu::new()
                                        .menu_with_disabled("Open in Browse", no_file, open(false))
                                        .menu_with_disabled("Edit in Browse", no_edit, open(true));
                                    items = write_items(items, worktree, category, only, off);
                                    if category == Category::Untracked {
                                        let ignore = Box::new(IgnoreFile {
                                            worktree: worktree.clone(),
                                            path: change.path.clone(),
                                        });
                                        items = items.menu_with_disabled(
                                            "Add to .gitignore",
                                            busy,
                                            ignore,
                                        );
                                    }
                                    let full = worktree.join(change.path.as_path());
                                    let items = items.separator();
                                    let items = copy_and_reveal(items, path.clone(), diff, full);
                                    show_row_menu(view, items, ev, window, cx);
                                })
                                .into_any_element()
                        }
                    }
                })
                .collect::<Vec<_>>()
        })
        .size_full()
        .track_scroll(&self.shown.list_scroll)
        .into_any_element()
    }

    /// The block above a shown commit's files: who made it and when, its id, its ref names (one a
    /// line, with a Checkout next to the ones that make sense) and its message, which the mouse can
    /// select. A long message shows its first lines until Show more. × in the top right corner
    /// closes the block until the commit is clicked in the Tree again. A tint and a thick line set
    /// it apart from the files. It grows up to half of the panel, then scrolls.
    fn render_commit_details(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.shown.commit.as_ref().filter(|c| !c.details_closed)?;
        let theme = cx.theme().clone();
        let colors = crate::config::colors(cx);
        // A tint of the text color over the panel works in every theme.
        let block = v_flex()
            .relative()
            .flex_shrink_0()
            .max_h(relative(0.5))
            .bg(colors
                .panel_background
                .blend(theme.foreground.opacity(0.04)))
            .border_b_2()
            .border_color(theme.border);
        // Each commit gets its own id, so a new commit's message starts at the top. The right
        // padding keeps the text clear of ×, which does not scroll.
        let content = v_flex()
            .id(SharedString::from(format!("commit-details-{}", c.id)))
            .min_h_0()
            .overflow_y_scroll()
            .p_2()
            .pr_8()
            .gap_2();
        let close = ui::line_button("details-close")
            .icon(Icon::new(IconName::X))
            .tooltip("Close the commit's details")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(c) = this.shown.commit.as_mut() {
                    c.details_closed = true;
                    cx.notify();
                }
            }));
        let close = div().absolute().top_1().right_1().child(close);
        let d = match &c.details {
            Load::Loading => return None,
            Load::Failed(e) => {
                let text = format!("Reading the commit's details failed: {e}");
                let label = Label::new(text).text_xs().text_color(theme.danger);
                let block = block.child(content.child(label)).child(close);
                return Some(block.into_any_element());
            }
            Load::Ready(d) => d,
        };
        let field = |label: &'static str, value: AnyElement| {
            h_flex()
                .gap_2()
                .child(
                    Label::new(label)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .w(px(92.))
                        .flex_shrink_0()
                        .text_right(),
                )
                .child(div().flex_1().min_w_0().child(value))
        };
        let text = |s: &str| {
            Label::new(s.to_string())
                .text_xs()
                .truncate()
                .into_any_element()
        };
        // The names as the Tree shows them now: they move with a commit, a checkout or a tag.
        let refs = match self.tree.as_ref().map(|t| &t.history) {
            Some(Load::Ready(HistoryOutcome::Ready(h))) => h.refs_of(&c.id).unwrap_or(&d.refs),
            _ => &d.refs,
        };
        // The pills follow one another, and wrap in a narrow Tree.
        let badges = history::ref_badges(refs);
        let pills = (!badges.is_empty()).then(|| {
            let pills = badges
                .into_iter()
                .map(|b| ref_badge(b.name, b.kind, &theme, &colors).min_w_0());
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(pills)
                .into_any_element()
        });
        let fields = v_flex()
            .gap_0p5()
            .child(field("Author", text(&d.author)))
            .child(field("Author Date", text(&d.author_date)))
            .child(field("Committer", text(&d.committer)))
            .child(field("Committer Date", text(&d.committer_date)))
            .child(field("Commit Hash", text(&d.id)))
            .when_some(pills, |f, pills| f.child(field("Refs", pills)));
        let expanded = c.message_expanded;
        let (message, more) = message_view(&d.message, expanded);
        // Read-only, but the mouse selects it and ⌘C copies it (the UI kit's root copies the
        // window's text selection). Show more and Show less start a new selection.
        let message = SelectableText::new(
            SharedString::from(format!("commit-message-{}-{expanded}", d.id)),
            message,
        );
        let more = more.map(|label| {
            let icon = if expanded {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            };
            ui::line_button("message-toggle")
                .icon(Icon::new(icon))
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(c) = this.shown.commit.as_mut() {
                        c.message_expanded = !c.message_expanded;
                        cx.notify();
                    }
                }))
        });
        Some(
            block
                .child(
                    content
                        .child(fields)
                        .child(div().h_px().flex_shrink_0().bg(theme.border))
                        .child(div().text_sm().text_color(theme.foreground).child(message)),
                )
                // Outside the scrolling part, so it stays in view under a long message.
                .when_some(more, |b, more| {
                    b.child(h_flex().flex_shrink_0().px_1().pb_1().child(more))
                })
                .child(close)
                .into_any_element(),
        )
    }

    /// The block above the files of a shown branch: the branch as a badge, and how many commits it
    /// has since the base once they are counted. It has the tint and the line of the commit
    /// details.
    fn render_branch_block(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let b = self.shown.branch.as_ref()?;
        let theme = cx.theme().clone();
        let colors = crate::config::colors(cx);
        let (name, kind) = branch_badge(&b.name);
        let commits = match &b.diff {
            Load::Ready(BranchOutcome::Ready(d)) => Some(commits_since(d.commits, &d.base)),
            _ => None,
        };
        let commits = commits.map(|text| {
            Label::new(text)
                .text_xs()
                .text_color(theme.muted_foreground)
                .flex_none()
        });
        Some(
            h_flex()
                .flex_shrink_0()
                .p_2()
                .gap_2()
                .bg(colors
                    .panel_background
                    .blend(theme.foreground.opacity(0.04)))
                .border_b_2()
                .border_color(theme.border)
                .child(ref_badge(name, kind, &theme, &colors).min_w_0())
                .children(commits)
                .into_any_element(),
        )
    }

    /// The Tree: its line, then the graph of what it shows, or the branch list while the
    /// Branches button is on: a search field, then the Local and Origin groups.
    fn render_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(worktree) = self.tree.as_ref().map(|t| t.worktree.clone()) else {
            return self.render_graph(cx);
        };
        self.sync_branch_list(&worktree, window, cx);
        let body = if self.branches_shown {
            kit_list::List::new(&self.branch_list)
                .search_placeholder("Search branches")
                .into_any_element()
        } else {
            self.render_graph(cx)
        };
        v_flex()
            .size_full()
            .child(self.render_tree_line(cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    /// Gives the branch list the rows of the shown worktree's branches and the Tree's pick, or the
    /// note in place of the rows until they are read. It runs here because the rows need the
    /// window. The rows are built again only when the lists or the checked-out branch changed;
    /// they keep matching what was typed. The cursor goes to a new pick, also when it waited for the
    /// rows.
    fn sync_branch_list(&mut self, worktree: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let branches = self.branches.as_ref().filter(|b| b.worktree == worktree);
        let note = branch_note(branches.map(|b| &b.lists));
        self.branch_list.update(cx, |list, cx| {
            let rows = list.delegate_mut();
            if rows.note != note {
                rows.note = note;
                cx.notify();
            }
        });
        let Some(lists) = self.ready_lists(worktree) else {
            return;
        };
        let place_cursor = std::mem::take(&mut self.branch_cursor_pending);
        let current = self.checked_out_branch(worktree);
        let built = self
            .branch_rows_built
            .as_ref()
            .is_some_and(|(l, c)| Arc::ptr_eq(l, &lists) && *c == current);
        let pick = self.tree_pick(worktree);
        let groups =
            (!built).then(|| picker_groups(&lists.local, &lists.origin, current.as_deref()));
        let busy = self.remote_action.is_some();
        self.branch_list.update(cx, |list, cx| {
            let rows = list.delegate_mut();
            let changed = rows.pick != pick;
            rows.pick = pick.clone();
            rows.current = current.clone();
            if rows.worktree.as_deref() != Some(worktree) {
                rows.worktree = Some(worktree.to_path_buf());
            }
            if rows.busy != busy {
                rows.busy = busy;
                cx.notify();
            }
            if let Some(groups) = groups {
                rows.set_rows(groups);
                cx.notify();
            }
            if place_cursor {
                place_branch_cursor(list, &pick, window, cx);
            } else if changed {
                let ix = list.delegate().position(&pick);
                list.set_selected_index(ix, window, cx);
                cx.notify();
            }
        });
        if !built {
            self.branch_rows_built = Some((lists, current));
        }
    }

    /// The branch lists of `worktree`, once they are read.
    fn ready_lists(&self, worktree: &Path) -> Option<Arc<BranchLists>> {
        let b = self.branches.as_ref().filter(|b| b.worktree == worktree)?;
        match &b.lists {
            Load::Ready(lists) => Some(lists.clone()),
            _ => None,
        }
    }

    /// The line at the top of the right panel: what the Tree shows, for a branch a × that goes back
    /// to HEAD and the local branches, then "Fetching…" or why the last fetch failed.
    fn render_tree_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let status = self.branches.as_ref().and_then(|b| {
            if self.fetching.as_ref() == Some(&b.worktree) {
                let fetching = Label::new("Fetching…")
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .flex_none();
                return Some(fetching.into_any_element());
            }
            let error = SharedString::from(format!("Fetch failed: {}", b.fetch_error.as_ref()?));
            Some(
                div()
                    .id("tree-fetch-error")
                    .min_w_0()
                    .max_w(relative(0.5))
                    .text_xs()
                    .text_color(theme.warning)
                    .truncate()
                    .child(error.clone())
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(error.clone()).build(window, cx)
                    })
                    .into_any_element(),
            )
        });
        let pick = self.tree.as_ref().map(|t| t.pick.clone());
        let pick = pick.unwrap_or_default();
        ui::header_line(cx)
            .child(Label::new(pick_title(&pick)).text_xs().min_w_0().truncate())
            .when(pick != TreePick::HeadAndLocal, |line| {
                line.child(
                    ui::close_button("leave-branch")
                        .tooltip("Show all local branches")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_branch(TreePick::HeadAndLocal, cx);
                        })),
                )
            })
            .child(div().flex_1())
            .children(status)
    }

    /// Git's text graph of what the Tree shows, a commit on two lines (author, ref names and
    /// date; short id and subject). A click shows a commit's files; a right-click offers
    /// Checkout of its branches and tags, Use as Base and Copy Commit Id.
    fn render_graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let row_colors = crate::config::row_colors(&theme);
        let colors = crate::config::colors(cx);
        let note = |text: String| {
            v_flex()
                .p_2()
                .child(
                    Label::new(text)
                        .text_xs()
                        .text_color(theme.muted_foreground),
                )
                .into_any_element()
        };
        let Some(tree) = &self.tree else {
            return note("The selected project is not in a Git worktree.".into());
        };
        let history = match &tree.history {
            Load::Loading => return note("Loading…".into()),
            Load::Failed(e) => return note(e.clone()),
            Load::Ready(HistoryOutcome::Note(text)) => return note(text.clone()),
            Load::Ready(HistoryOutcome::Ready(history)) => history,
        };
        let lines: Arc<[TreeLine]> = history.lines.clone();
        let base_mark = history.base_mark.clone();
        let shown = self.shown.commit.as_ref().map(|c| c.id.clone());
        let worktree = tree.worktree.clone();
        let current = self.checked_out_branch(&tree.worktree);
        let busy = self.remote_action.is_some();
        let github = self
            .worktrees
            .iter()
            .find(|w| w.info.root == tree.worktree)
            .and_then(|w| w.github.clone());
        let view = cx.entity().downgrade();
        let (mono, mono_size) = (theme.mono_font_family.clone(), theme.mono_font_size);
        let line_height = px((f32::from(mono_size) * 1.4).ceil().max(18.));
        let now = history::unix_now();
        list(self.tree_list.clone(), move |ix, _, _| {
            let code = |text: String| {
                Label::new(text)
                    .font_family(mono.clone())
                    .text_size(mono_size)
                    .h(line_height)
                    .flex_none()
            };
            let Some(line) = lines.get(ix) else {
                let text = format!("Showing the newest {HISTORY_LIMIT} commits.");
                return h_flex()
                    .w_full()
                    .px_2()
                    .h(line_height * 1.5)
                    .child(
                        Label::new(text)
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate(),
                    )
                    .into_any_element();
            };
            let graph = code(line.graph.clone()).text_color(theme.muted_foreground);
            let Some(commit) = line.commit.clone() else {
                return h_flex().px_2().child(graph).into_any_element();
            };
            let selected = shown.as_deref() == Some(commit.id.as_str());
            let is_base = base_mark.as_deref() == Some(commit.id.as_str());
            let (view, menu_view) = (view.clone(), view.clone());
            let (worktree, menu_worktree) = (worktree.clone(), worktree.clone());
            let id = commit.id.clone();
            let (ref_names, current) = (commit.refs.clone(), current.clone());
            let github = github.clone();
            let badges = history::ref_badges(&commit.refs);
            let more = badges.len() > 3;
            let has_refs = !badges.is_empty() || is_base;
            let badge = |name: String, kind: RefKind| ref_badge(name, kind, &theme, &colors);
            // In a narrow Tree the author gives up its width first, then the date, then the badges:
            // the refs and the part after the author do not shrink, but are never wider than
            // their container.
            let refs = h_flex()
                .gap_1()
                .pr_1()
                .when(has_refs, |r| r.pr_2())
                .flex_shrink_0()
                .min_w_0()
                .max_w_full()
                .children(badges.into_iter().take(3).map(|b| badge(b.name, b.kind)))
                .when(more, |h| h.child(badge("…".into(), RefKind::Tag)))
                .when(is_base, |h| {
                    h.child(
                        div()
                            .flex_none()
                            .px_1()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(colors.base_badge)
                            .text_xs()
                            .bg(colors.base_badge)
                            .text_color(colors.base_badge_foreground)
                            .child("base"),
                    )
                });
            let first_line = h_flex()
                .h(line_height)
                .child(
                    Label::new(commit.author.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .max_w(px(140.))
                        .truncate(),
                )
                .child(
                    h_flex()
                        .pl_1()
                        .flex_grow_1()
                        .flex_shrink_0()
                        .min_w_0()
                        .max_w_full()
                        .child(refs)
                        .child(div().flex_1())
                        .child(
                            Label::new(history::relative_age(commit.time, now))
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate(),
                        ),
                );
            let second_line = h_flex()
                .h(line_height)
                .gap_2()
                .child(code(commit.short.clone()).text_color(theme.muted_foreground))
                .child(
                    Label::new(commit.subject.clone())
                        .text_sm()
                        .truncate()
                        .flex_1()
                        .min_w_0(),
                );
            ui::selectable(
                h_flex()
                    .id(("tree-row", ix))
                    .w_full()
                    .px_2()
                    .gap_2()
                    .items_start()
                    .rounded(theme.radius),
                selected,
                row_colors,
            )
            .child(
                v_flex()
                    .flex_none()
                    .child(graph)
                    .child(code(line.graph2.clone()).text_color(theme.muted_foreground)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .border_b_1()
                    .border_color(theme.border.opacity(0.6))
                    .child(first_line)
                    .child(second_line),
            )
            .on_click(move |_, _, cx| {
                let (w, c) = (worktree.clone(), commit.clone());
                let _ = view.update(cx, |this, cx| this.show_commit(w, c, cx));
            })
            .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                cx.stop_propagation();
                // The menu's actions go to the focused element: focus Review first.
                let _ = menu_view.update(cx, |this, cx| this.focus.focus(window, cx));
                let targets = history::checkout_targets(&ref_names, current.as_deref());
                let mut menu = NativeMenu::new();
                for target in &targets {
                    let action = Box::new(CheckoutRef {
                        target: target.clone(),
                    });
                    let icon = Icon::new(checkout_icon(target));
                    menu = menu.menu_with_icon_disabled(checkout_label(target), icon, busy, action);
                }
                if !targets.is_empty() {
                    menu = menu.separator();
                }
                menu = menu
                    .menu(
                        "Use as Base",
                        Box::new(UseAsBase {
                            worktree: menu_worktree.clone(),
                            id: id.clone(),
                        }),
                    )
                    .menu("Copy Commit Id", Box::new(CopyText { text: id.clone() }))
                    .menu(
                        "Copy Message",
                        Box::new(CopyCommitMessage {
                            worktree: menu_worktree.clone(),
                            id: id.clone(),
                        }),
                    );
                if let Some(web) = &github {
                    let url = push::commit_url(web, &id);
                    menu = menu.menu("Open on GitHub", Box::new(OpenOnGitHub { url }));
                }
                menu.show(ev.position, window, cx);
            })
            .into_any_element()
        })
        .size_full()
        // A small gap above the first commit; it scrolls with the list.
        .pt_1p5()
        .into_any_element()
    }

    /// The old and the new picture of a picture change, old first: next to each other in Split,
    /// one above the other in Unified. Both have the same zoom.
    fn render_pictures(
        &self,
        sel: &ReviewSelection,
        sides: &[Option<PictureSide>; 2],
        split: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pixels = |p: Pixels| f32::from(p).round() as u32;
        let mut parts = Vec::new();
        for (ix, side) in sides.iter().enumerate() {
            let Some(side) = side else { continue };
            let natural = side.picture.as_ref().ok().and_then(|picture| {
                picture_size(&PictureSource::Bytes(picture.clone()), false, window, cx)
            });
            let label = picture_label(
                side.side,
                natural.map(|n| (pixels(n.width), pixels(n.height))),
            );
            let picture = match &side.picture {
                Ok(picture) => div()
                    .flex_1()
                    .min_h_0()
                    .child(picture_element(
                        ElementId::Name(
                            format!("review-picture {ix} {}", sel.path.display()).into(),
                        ),
                        PictureSource::Bytes(picture.clone()),
                        natural,
                        self.shown.picture_zoom,
                        // Both sides have the same size, so either one gives Fit its area.
                        self.picture_area.clone(),
                        cx,
                    ))
                    .into_any_element(),
                Err(e) => Label::new(e.clone()).text_sm().into_any_element(),
            };
            parts.push(
                v_flex()
                    .flex_1()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .gap_1()
                    .child(
                        Label::new(label)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(picture),
            );
        }
        let row = if split { h_flex() } else { v_flex() };
        row.track_focus(&self.picture_focus)
            .key_context(PICTURE_CONTEXT)
            .size_full()
            .p_2()
            .gap_2()
            .children(parts)
            .into_any_element()
    }

    fn render_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (Some(sel), change) = (
            self.shown.selection.as_ref(),
            self.shown.selected_change.as_ref(),
        ) else {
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
        let picked = self.shown.picked.as_ref().map(|p| {
            format!(
                "{} line {}",
                match p.side() {
                    DiffSide::Original => left,
                    DiffSide::Modified => right,
                },
                p.start()
            )
        });
        let split = self.shown.diff.read(cx).mode() == DiffMode::Split;
        let zoom = (!self.shown.preview.pictures().is_empty())
            .then(|| (self.shown.picture_zoom, self.picture_fit(window, cx)));
        let header = ui::header_line(cx)
            // Cut on the left, so the file name stays in sight.
            .child(Label::new(format!("{wt_name}: {}", sel.path.display())).text_xs().font_semibold().overflow_hidden().whitespace_nowrap().text_ellipsis_start())
            .child(Label::new(format!("{}  ({left} → {right})", sel.category.label())).text_xs().text_color(cx.theme().muted_foreground).truncate())
            .when_some(change.and_then(|c| c.submodule_note.clone()), |h, n| h.child(Label::new(n).text_xs().truncate()))
            .child(div().flex_1())
            .when_some(picked, |h, p| h.child(Label::new(p).text_xs().text_color(cx.theme().muted_foreground).truncate()))
            .child(
                // A press here must not clear the line picked in the diff before the click reads it.
                // In a narrow diff the labels are cut, not the buttons.
                h_flex()
                    .gap_2()
                    .flex_shrink_0()
                    .keep_text_selection("review-actions")
                    .when_some(zoom, |h, (zoom, fit)| {
                        let set = cx.listener(|this, zoom: &Zoom, _, cx| {
                            this.shown.picture_zoom = *zoom;
                            cx.notify();
                        });
                        h.child(zoom_buttons("review-picture-zoom", zoom, fit, move |zoom, window, cx| {
                            set(&zoom, window, cx)
                        }))
                    })
                    .child(
                        ui::line_button("open-in-browse")
                            .icon(Icon::new(IconName::FileCode))
                            .label("Open in Browse")
                            .tooltip("Open the picked line (or file) in Browse. Click a line number in the diff to pick a line. HEAD and index sides open read-only snapshots.")
                            .on_click(cx.listener(|this, _, window, cx| this.open_in_browse(window, cx))),
                    )
                    .child(
                        ui::line_button("toggle-split")
                            .icon(Icon::new(if split { IconName::Rows2 } else { IconName::Columns2 }))
                            .label(if split { "Unified" } else { "Split" })
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_layout(&ToggleDiffLayout, window, cx))),
                    ),
            );
        let body: AnyElement = match &self.shown.preview {
            Preview::None => div().into_any_element(),
            Preview::Loading => Label::new(if shows_as_pictures(sel.path.as_path()) {
                "Loading…"
            } else {
                "Loading diff…"
            })
            .p_3()
            .into_any_element(),
            // The kit's Diff measures its width while the window draws, and the redraw it asks
            // for then never comes, so its rows kept their old width: the first diff after the
            // start was narrow. When the diff's size changes, ask again once the frame is drawn.
            Preview::Diff => {
                let (diff, size) = (self.shown.diff.clone(), self.shown.diff_size.clone());
                let headers = file_headers(self.shown.diff.read(cx).files());
                let hex_colors = if crate::config::show_hex_colors(cx) {
                    let diff = self.shown.diff.read(cx);
                    // The kit draws the colors of a picked line on top of its fill.
                    let selected = match diff.selected_lines() {
                        Some(_) => String::new(),
                        None => diff.selected_text(cx),
                    };
                    diff_highlights(&self.shown.hex_colors, &selected)
                } else {
                    Vec::new()
                };
                div()
                    .size_full()
                    // No border of its own: the header, the bottom bar and the dividers draw its
                    // edges.
                    .child(
                        Diff::new(&self.shown.diff)
                            .size_full()
                            .border_0()
                            .header_visible(headers)
                            .span_highlights(hex_colors),
                    )
                    .on_prepaint(move |bounds, window, cx| {
                        if size.replace(bounds.size) != bounds.size {
                            window.defer(cx, move |_, cx| diff.update(cx, |_, cx| cx.notify()));
                        }
                    })
                    .into_any_element()
            }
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
                    col = col.child(if i < 3 { Label::new(l.clone()).text_sm() } else { Label::new(l.clone()).text_xs().font_family(cx.theme().mono_font_family.clone()) });
                }
                div().id("meta").size_full().overflow_y_scroll().child(col).into_any_element()
            }
            Preview::Pictures(sides) => self.render_pictures(sel, sides, split, window, cx),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.preview.pictures();
        for picture in stale_pictures(&self.drawn_pictures, &shown) {
            free_picture(&PictureSource::Bytes(picture), window, cx);
        }
        self.drawn_pictures = shown;
        let (message_box, commit) = self.render_commit_box(window, cx).unzip();
        let (mode, list_width, tree_open, tree_width, available) = {
            let ui = self.session.read(cx).ui(cx);
            (
                ui.review_mode,
                ui.review_list_width,
                ui.review_tree,
                ui.review_tree_width,
                view_width(
                    f32::from(window.viewport_size().width),
                    ui.sidebar_visible,
                    ui.sidebar_width,
                ),
            )
        };
        // The Tree and Branches buttons: which of the two the right panel shows.
        let graph_on = tree_open && !self.branches_shown;
        let branches_on = tree_open && self.branches_shown;
        // In a narrow window the list and the Tree give up width, so the diff keeps room.
        let mut sides = vec![(list_width, SIDE_MIN)];
        if tree_open {
            sides.push((tree_width, SIDE_MIN));
        }
        let fits = fit_sides(available, &sides);
        let (list_fit, tree_fit) = (fits[0], fits.get(1).copied());
        // The bottom bar runs under the diff and the Tree.
        let bar_width = available - list_fit.width;
        let state = self.panels.state(&fits[..1], cx);
        let tree_state = self.tree_panels.state(&fits[1..], cx);
        // While a commit of the Tree or a branch of the branch list is shown, no mode is.
        let current = (!self.shows_snapshot()).then_some(mode);
        let modes = [
            (ReviewMode::Uncommitted, "Uncommitted"),
            (ReviewMode::BranchCommits, "Branch commits"),
        ]
        .map(|(m, label)| {
            ui::toggle_button(label, current == Some(m))
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.leave_shown(cx);
                    this.set_mode(m, cx)
                }))
        });
        // The base of Branch commits, or of a shown branch in either mode, after the mode buttons,
        // yellow as the Tree's base badge. A click opens Change base.
        let selected = self.session.read(cx).selected_project(cx);
        let base_chip = self
            .worktrees
            .iter()
            .find(|w| w.shown_for(selected))
            .and_then(|w| {
                let shown = self.shown.branch.as_ref();
                match shown.filter(|b| b.worktree == w.info.root) {
                    Some(b) => Some((w, &b.diff)),
                    None => (mode == ReviewMode::BranchCommits).then_some((w, &w.branch)),
                }
            })
            .map(|(w, comparison)| {
                let text = base_button(comparison);
                let root = w.info.root.clone();
                let colors = crate::config::colors(cx);
                let theme = cx.theme();
                // Drawn by hand: the kit's custom button shows its color at 20%, never solid.
                let (bg, fg) = if text.problem {
                    (theme.transparent, theme.warning)
                } else {
                    (colors.base_badge, colors.base_badge_foreground)
                };
                let hover = if text.problem {
                    theme.warning.opacity(0.15)
                } else {
                    colors.base_badge.opacity(0.85)
                };
                let tooltip = SharedString::from(text.tooltip);
                h_flex()
                    .id("review-base")
                    .flex_none()
                    .h_5()
                    .px_2()
                    .rounded(theme.radius)
                    .text_xs()
                    .bg(bg)
                    .text_color(fg)
                    .cursor_pointer()
                    .hover(move |d| d.bg(hover))
                    .child(text.label)
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tooltip.clone())
                            .build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.change_base(root.clone(), window, cx)
                    }))
            });
        // The checked-out branch, after the mode buttons. It is current state, so it has the
        // color of the selected project, as the project chooser in the title bar has.
        let branch_chip = self
            .worktrees
            .iter()
            .find(|w| w.shown_for(selected))
            .map(branch_text)
            .filter(|b| !b.is_empty())
            .map(|branch| {
                let colors = crate::config::colors(cx);
                let tooltip = SharedString::from(format!("Checked-out branch: {branch}"));
                h_flex()
                    .id("review-branch")
                    .min_w_0()
                    .h_5()
                    .px_2()
                    .gap_1()
                    .rounded(cx.theme().radius)
                    .text_xs()
                    .bg(colors.projects_active)
                    .text_color(cx.theme().foreground)
                    .child(Icon::new(IconName::GitBranch).xsmall().flex_none())
                    .child(div().min_w_0().truncate().child(branch))
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tooltip.clone())
                            .build(window, cx)
                    })
            });
        let preview = div()
            .size_full()
            .min_w_0()
            .child(self.render_preview(window, cx));
        // A drag saves the widths both side panels have after it, also in a narrow window:
        // saving only the dragged one would fit the other again and move it.
        let diff_and_tree = match tree_fit {
            Some(fit) => {
                let session = self.session.clone();
                h_resizable("review-tree-layout")
                    .with_state(&tree_state)
                    .on_resize(move |state, _, cx| {
                        let sizes = state.read(cx).sizes().clone();
                        session.update(cx, |s, cx| {
                            s.update_ui(cx, |ui| {
                                ui.review_list_width = list_fit.width;
                                if let Some(w) = sizes.get(1) {
                                    ui.review_tree_width = f32::from(*w);
                                }
                            })
                        });
                    })
                    .child(resizable_panel().child(preview))
                    .child(
                        resizable_panel()
                            .size(px(tree_width))
                            .size_range(fit.range(220.0..700.0))
                            .fixed()
                            .child(
                                ui::side_panel(cx)
                                    .border_l_1()
                                    .border_color(cx.theme().border)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_h_0()
                                            .child(self.render_tree(window, cx)),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            None => preview.into_any_element(),
        };
        let session = self.session.clone();
        let layout = h_resizable("review-layout")
            .with_state(&state)
            .on_resize(move |state, _, cx| {
                let sizes = state.read(cx).sizes().clone();
                session.update(cx, |s, cx| {
                    s.update_ui(cx, |ui| {
                        if let Some(w) = sizes.first() {
                            ui.review_list_width = f32::from(*w);
                        }
                        if let Some(fit) = tree_fit {
                            ui.review_tree_width = fit.width;
                        }
                    })
                });
            })
            .child(
                resizable_panel()
                    .size(px(list_width))
                    .size_range(list_fit.range(220.0..700.0))
                    .fixed()
                    .child(
                        ui::side_panel(cx)
                            // No right border: the divider next to it draws that line.
                            .children(self.render_commit_details(cx))
                            .children(self.render_branch_block(cx))
                            .child(div().flex_1().min_h_0().child(self.render_list(cx)))
                            .children(message_box)
                            .child(self.render_list_bar(list_fit.width, commit, window, cx)),
                    ),
            )
            // The Tree ends above the bottom bar, so opening it does not narrow the bar.
            .child(
                resizable_panel().child(
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .child(div().flex_1().min_h_0().child(diff_and_tree))
                        .child(self.render_bottom_bar(bar_width, window, cx)),
                ),
            );
        let (can_commit, remote_ready) = (self.can_commit_now(cx), self.remote_ready(cx));
        let pull_request = self.pull_request_url(cx);
        let can_open = self.shown.selection.is_some() && self.shown.selected_change.is_some();
        let shows_pictures = !self.shown.preview.pictures().is_empty();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .key_context(REVIEW_CONTEXT)
            .on_action(cx.listener(Self::toggle_layout))
            .on_action(cx.listener(|this, _: &NextChange, _, cx| this.step_selection(true, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousChange, _, cx| this.step_selection(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleTree, window, cx| {
                    this.toggle_panel(false, window, cx)
                }),
            )
            // Review's menu. An item is on only while its button is.
            .when(can_open, |d| {
                d.on_action(
                    cx.listener(|this, _: &OpenInBrowse, window, cx| {
                        this.open_in_browse(window, cx)
                    }),
                )
                .on_action(cx.listener(|this, _: &ToggleEditMode, window, cx| {
                    this.edit_in_browse(window, cx)
                }))
            })
            .when(shows_pictures, |d| {
                d.on_action(cx.listener(|this, _: &ZoomInPicture, window, cx| {
                    this.zoom_pictures(Zoom::zoom_in, window, cx)
                }))
                .on_action(cx.listener(|this, _: &ZoomOutPicture, window, cx| {
                    this.zoom_pictures(Zoom::zoom_out, window, cx)
                }))
                .on_action(cx.listener(|this, _: &FitPicture, window, cx| {
                    this.zoom_pictures(|_, _| Some(Zoom::Fit), window, cx)
                }))
            })
            .on_action(cx.listener(|this, _: &ShowUncommitted, _, cx| {
                this.leave_shown(cx);
                this.set_mode(ReviewMode::Uncommitted, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowBranchCommits, _, cx| {
                this.leave_shown(cx);
                this.set_mode(ReviewMode::BranchCommits, cx)
            }))
            .when(can_commit, |d| {
                d.on_action(cx.listener(|this, _: &CommitChecked, window, cx| {
                    this.commit_from_message(window, cx)
                }))
            })
            .when(remote_ready, |d| {
                d.on_action(cx.listener(|this, _: &PullBranch, window, cx| {
                    this.run_remote(RemoteAction::Pull, window, cx)
                }))
                .on_action(cx.listener(|this, _: &UpdateBranch, window, cx| {
                    this.run_remote(RemoteAction::Update, window, cx)
                }))
                .on_action(cx.listener(|this, _: &PushBranch, window, cx| {
                    this.run_remote(RemoteAction::Push, window, cx)
                }))
                .on_action(cx.listener(|this, _: &ForcePushBranch, window, cx| {
                    this.confirm_force_push(window, cx)
                }))
                .on_action(cx.listener(|this, _: &NewOrCheckout, window, cx| {
                    this.new_or_checkout(window, cx)
                }))
            })
            .when_some(pull_request, |d, url| {
                d.on_action(move |_: &CreatePullRequest, _, cx| cx.open_url(&url))
            })
            .on_action(cx.listener(|this, a: &UseAsBase, _, cx| {
                this.use_as_base(a.worktree.clone(), a.id.clone(), cx)
            }))
            .on_action(cx.listener(|_, a: &CopyText, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(a.text.clone()))
            }))
            .on_action(cx.listener(|this, a: &ShowInTree, window, cx| {
                this.show_in_tree(TreePick::Branch(a.name.clone()), window, cx)
            }))
            .on_action(cx.listener(|this, a: &SwitchBranch, window, cx| {
                let action = RemoteAction::Switch(a.name.clone());
                this.run_remote_in(a.worktree.clone(), action, window, cx)
            }))
            .on_action(cx.listener(|this, a: &FastForwardBranch, window, cx| {
                let action = RemoteAction::FastForward(a.name.clone());
                this.run_remote_in(a.worktree.clone(), action, window, cx)
            }))
            .on_action(cx.listener(|this, a: &DeleteBranch, window, cx| {
                this.ask_delete_branch(a.worktree.clone(), a.name.clone(), window, cx)
            }))
            .on_action(cx.listener(|_, a: &CopyCommitMessage, _, cx| copy_message(a, cx)))
            .on_action(cx.listener(|_, a: &OpenOnGitHub, _, cx| cx.open_url(&a.url)))
            .on_action(cx.listener(Self::open_row_in_browse))
            .on_action(cx.listener(Self::add_rows))
            .on_action(cx.listener(Self::discard_rows))
            .on_action(cx.listener(Self::ignore_file))
            .on_action(cx.listener(Self::copy_rows_diff))
            .on_action(cx.listener(|this, a: &CheckoutRef, window, cx| {
                this.run_remote(RemoteAction::Checkout(a.target.clone()), window, cx)
            }))
            .child(
                ui::top_row(cx)
                    .children(modes)
                    .children(branch_chip)
                    .children(base_chip)
                    .child(div().flex_1())
                    .child(
                        ui::toggle_button("review-branches", branches_on)
                            .icon(Icon::new(gpui_kit::assets::IconName::GitBranch))
                            .label("Branches")
                            .tooltip("Show the branches and what each changed")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_panel(true, window, cx)
                            })),
                    )
                    .child(
                        ui::toggle_button("review-tree", graph_on)
                            .icon(Icon::new(gpui_kit::assets::IconName::GitGraph))
                            .label("Tree")
                            .tooltip("Show the commit history (⌘T)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_panel(false, window, cx)
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(layout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_bottom_bar_button_says_when_its_kind_of_action_runs() {
        let new_branch = RemoteAction::NewBranch(String::new());
        let creating = RemoteAction::NewBranch("feature/y".into());
        let checkout = RemoteAction::Checkout(CheckoutTarget::Branch("dev".into()));
        assert_eq!(new_branch.button_label(None, None), "New/Checkout…");
        assert_eq!(new_branch.button_label(Some(&creating), None), "Creating…");
        assert_eq!(
            new_branch.button_label(Some(&checkout), None),
            "Checking out…"
        );
        let switch = RemoteAction::Switch("dev".into());
        assert_eq!(new_branch.button_label(Some(&switch), None), "Switching…");
        assert_eq!(
            new_branch.button_label(Some(&RemoteAction::Push), None),
            "New/Checkout…"
        );
        let push = RemoteAction::Push;
        assert_eq!(
            push.button_label(Some(&RemoteAction::Push), None),
            "Pushing…"
        );
        assert_eq!(
            push.button_label(Some(&RemoteAction::ForcePush), None),
            "Push"
        );
        let delete = delete_action(0);
        assert_eq!(
            (delete.label(), delete.running()),
            ("Delete Branch", "Deleting…")
        );
    }

    fn delete_action(own: usize) -> RemoteAction {
        RemoteAction::DeleteBranch {
            name: "x".into(),
            own,
        }
    }

    #[test]
    fn the_popup_of_a_delete_stays_when_commits_are_lost() {
        assert!(delete_action(1).keeps_popup());
        assert!(delete_action(2).keeps_popup());
        assert!(!delete_action(0).keeps_popup());
        assert!(!RemoteAction::Pull.keeps_popup());
        assert!(!RemoteAction::NewBranch("x".into()).keeps_popup());
    }

    fn target(pick: TreePick) -> BranchTarget {
        branch_target(&pick).unwrap()
    }

    #[test]
    fn a_branch_row_names_its_branch_for_the_menu() {
        assert_eq!(branch_target(&TreePick::HeadAndLocal), None);
        assert_eq!(
            target(TreePick::local("feature/x")),
            BranchTarget {
                full: "refs/heads/feature/x".into(),
                title: "feature/x".into(),
                name: "feature/x".into(),
                local: true,
            }
        );
        assert_eq!(
            target(TreePick::origin("pr-1")),
            BranchTarget {
                full: "refs/remotes/origin/pr-1".into(),
                title: "origin/pr-1".into(),
                name: "pr-1".into(),
                local: false,
            }
        );
        assert_eq!(
            branch_target(&TreePick::Branch("refs/tags/v1".into())),
            None
        );
    }

    #[test]
    fn a_local_branch_can_be_switched_to_updated_and_deleted_unless_it_is_checked_out() {
        use BranchItem::*;
        let local = target(TreePick::local("feature"));
        assert_eq!(
            branch_items(&local, Some("main"), false, true, true),
            [
                Checkout { off: false },
                Switch { off: false },
                Separator,
                Update { off: false },
                ShowInTree,
                UseAsBase,
                CopyName,
                Separator,
                Delete { off: false }
            ]
        );
        assert_eq!(
            branch_items(&local, Some("feature"), false, false, true),
            [
                Checkout { off: true },
                Switch { off: true },
                Separator,
                Update { off: true },
                ShowInTree,
                UseAsBase,
                CopyName,
                Separator,
                Delete { off: true }
            ]
        );
        // A Git action runs: nothing that changes the repository.
        assert_eq!(
            branch_items(&local, None, true, false, true),
            [
                Checkout { off: true },
                Switch { off: true },
                Separator,
                Update { off: true },
                ShowInTree,
                UseAsBase,
                CopyName,
                Separator,
                Delete { off: true }
            ]
        );
        // No remote branch to update from.
        assert_eq!(
            branch_items(&local, Some("main"), false, false, false)[3],
            Update { off: true }
        );
    }

    #[test]
    fn a_branch_rows_buttons_have_the_names_icons_and_actions_of_its_menu_items() {
        use BranchItem::*;
        let worktree = Path::new("/r");
        let local = target(TreePick::local("feature"));
        let command = |item, upstream| branch_command(item, &local, worktree, upstream).unwrap();
        let (label, icon, action) = command(Checkout { off: false }, None);
        assert_eq!(
            (label.as_str(), icon),
            ("Checkout feature", IconName::GitBranch)
        );
        let checkout = CheckoutTarget::Branch("feature".into());
        assert!(action.partial_eq(&CheckoutRef { target: checkout }));
        let (label, icon, action) = command(Switch { off: false }, None);
        assert_eq!(
            (label.as_str(), icon),
            ("Switch to feature", IconName::ArrowRightLeft)
        );
        let (worktree, name) = (worktree.to_path_buf(), "feature".to_string());
        assert!(action.partial_eq(&SwitchBranch {
            worktree: worktree.clone(),
            name: name.clone()
        }));
        let (label, icon, action) = command(Update { off: false }, Some("origin/feature"));
        assert_eq!(
            (label.as_str(), icon),
            ("Update from origin/feature", IconName::CloudDownload)
        );
        assert!(action.partial_eq(&FastForwardBranch { worktree, name }));
        assert_eq!(
            command(Update { off: true }, None).0,
            "Update from Upstream"
        );
        let origin = target(TreePick::origin("spike"));
        let (label, _, _) =
            branch_command(Checkout { off: false }, &origin, Path::new("/r"), None).unwrap();
        assert_eq!(label, "Checkout spike");
        assert!(branch_command(ShowInTree, &local, Path::new("/r"), None).is_none());
    }

    #[test]
    fn origins_branch_has_its_github_page_and_no_delete() {
        use BranchItem::*;
        let origin = target(TreePick::origin("feature"));
        assert_eq!(
            branch_items(&origin, Some("main"), false, true, false),
            [
                Checkout { off: false },
                Switch { off: false },
                Separator,
                ShowInTree,
                UseAsBase,
                CopyName,
                OpenOnGitHub
            ]
        );
        assert_eq!(
            branch_items(&origin, Some("main"), false, false, false),
            [
                Checkout { off: false },
                Switch { off: false },
                Separator,
                ShowInTree,
                UseAsBase,
                CopyName
            ]
        );
        // Its local branch is checked out already.
        assert_eq!(
            branch_items(&origin, Some("feature"), false, false, false)[..2],
            [Checkout { off: true }, Switch { off: true }]
        );
    }

    #[test]
    fn a_checkout_item_shows_a_branch_or_a_tag() {
        let branch = CheckoutTarget::Branch("dev".into());
        assert_eq!(checkout_icon(&branch), IconName::GitBranch);
        assert_eq!(
            checkout_icon(&CheckoutTarget::Tag("v1".into())),
            IconName::Tag
        );
    }

    #[test]
    fn the_delete_dialog_says_how_many_commits_are_lost() {
        assert_eq!(
            delete_note("fix", 0),
            "No commit is lost: all commits of fix are also on another branch or under a tag."
        );
        assert_eq!(
            delete_note("fix", 1),
            "1 commit is only on fix. Deleting the branch loses it."
        );
        assert_eq!(
            delete_note("fix", 3),
            "3 commits are only on fix. Deleting the branch loses them."
        );
    }

    #[test]
    fn pull_and_push_count_the_commits_they_would_move() {
        let (pull, push) = (RemoteAction::Pull, RemoteAction::Push);
        assert_eq!(pull.button_label(None, Some((2, 1))), "Pull ↓1");
        assert_eq!(push.button_label(None, Some((2, 1))), "Push ↑2");
        assert_eq!(pull.button_label(None, Some((2, 0))), "Pull");
        assert_eq!(push.button_label(None, Some((0, 1))), "Push");
        assert_eq!(push.button_label(None, None), "Push");
        assert_eq!(push.button_label(Some(&push), Some((2, 1))), "Pushing…");
        assert_eq!(
            RemoteAction::ForcePush.button_label(None, Some((2, 1))),
            "Force Push"
        );
    }

    #[test]
    fn without_its_label_a_button_keeps_its_count_or_running_mark() {
        let (pull, push) = (RemoteAction::Pull, RemoteAction::Push);
        assert_eq!(pull.short_label(None, Some((2, 1))).as_deref(), Some("↓1"));
        assert_eq!(push.short_label(None, Some((2, 1))).as_deref(), Some("↑2"));
        assert_eq!(push.short_label(None, Some((0, 1))), None);
        assert_eq!(RemoteAction::Update.short_label(None, Some((2, 1))), None);
        assert_eq!(
            pull.short_label(Some(&push), Some((2, 1))).as_deref(),
            Some("↓1")
        );
        assert_eq!(
            push.short_label(Some(&push), Some((2, 1))).as_deref(),
            Some("…")
        );
        let new_branch = RemoteAction::NewBranch(String::new());
        let checkout = RemoteAction::Checkout(CheckoutTarget::Branch("dev".into()));
        assert_eq!(
            new_branch.short_label(Some(&checkout), None).as_deref(),
            Some("…")
        );
    }

    #[test]
    fn a_pull_request_comes_from_a_branch_on_origin_that_is_not_the_base() {
        assert_eq!(
            pull_request_branch(Some("origin/fix/x"), None),
            Some("fix/x")
        );
        assert_eq!(pull_request_branch(Some("origin/main"), None), None);
        assert_eq!(pull_request_branch(Some("origin/master"), None), None);
        assert_eq!(pull_request_branch(Some("origin/dev"), Some("dev")), None);
        assert_eq!(
            pull_request_branch(Some("origin/dev"), Some("origin/dev")),
            None
        );
        assert_eq!(
            pull_request_branch(Some("origin/fix"), Some("dev")),
            Some("fix")
        );
        assert_eq!(pull_request_branch(Some("fork/fix"), None), None);
        assert_eq!(pull_request_branch(None, None), None);
    }

    fn tip(name: &str) -> BranchTip {
        BranchTip {
            name: name.into(),
            subject: format!("{name} subject"),
            when: "2 days ago".into(),
            upstream: None,
        }
    }

    #[test]
    fn the_picker_lists_the_local_branches_then_origins() {
        let groups = picker_groups(
            &[tip("main"), tip("feature")],
            &[tip("main"), tip("pr-1")],
            Some("feature"),
        );
        let titles = |g: &BranchGroup| {
            g.rows
                .iter()
                .map(|r| r.title.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            groups.iter().map(|g| g.name).collect::<Vec<_>>(),
            ["Local", "Origin"]
        );
        assert_eq!(titles(&groups[0]), ["main", "feature"]);
        assert_eq!(titles(&groups[1]), ["origin/main", "origin/pr-1"]);
        assert_eq!(groups[0].rows[1].pick, TreePick::local("feature"));
        assert_eq!(groups[1].rows[1].pick, TreePick::origin("pr-1"));
        assert_eq!(groups[1].rows[1].name.as_ref(), "pr-1");
    }

    fn branch_lines(query: &str, collapsed: &[&'static str]) -> Vec<String> {
        let local = [tip("main"), tip("feature")];
        let groups = picker_groups(&local, &[tip("main"), tip("pr-1")], None);
        section_lines(&branch_sections(
            &groups,
            query,
            &collapsed.iter().copied().collect(),
        ))
    }

    /// The branch list as lines: `[Local]` is a group's name, `main` a row.
    fn section_lines(shown: &BranchSections) -> Vec<String> {
        let name = |n: &&str| format!("[{n}]");
        let mut lines = Vec::new();
        for s in &shown.open {
            lines.extend(s.headers.iter().map(name));
            lines.extend(s.rows.iter().map(|r| r.title.to_string()));
        }
        lines.extend(shown.after.iter().map(name));
        lines
    }

    #[test]
    fn a_collapsed_branch_group_keeps_only_its_name() {
        assert_eq!(
            branch_lines("", &[]),
            [
                "[Local]",
                "main",
                "feature",
                "[Origin]",
                "origin/main",
                "origin/pr-1"
            ]
        );
        assert_eq!(
            branch_lines("", &["Local"]),
            ["[Local]", "[Origin]", "origin/main", "origin/pr-1"]
        );
        assert_eq!(
            branch_lines("", &["Origin"]),
            ["[Local]", "main", "feature", "[Origin]"]
        );
        assert_eq!(
            branch_lines("", &["Local", "Origin"]),
            ["[Local]", "[Origin]"]
        );
    }

    #[test]
    fn a_branch_search_also_finds_rows_of_a_collapsed_group() {
        assert_eq!(
            branch_lines("MAIN", &["Local", "Origin"]),
            ["[Local]", "main", "[Origin]", "origin/main"]
        );
        assert_eq!(
            branch_lines("pr-1", &["Local"]),
            ["[Origin]", "origin/pr-1"]
        );
        assert!(branch_lines("gone", &["Local"]).is_empty());
    }

    #[test]
    fn a_branch_group_without_rows_has_no_name() {
        let groups = picker_groups(&[], &[tip("main")], None);
        let shown = branch_sections(&groups, "", &HashSet::new());
        assert_eq!(shown.open.len(), 1);
        assert_eq!(shown.open[0].headers, ["Origin"]);
    }

    #[test]
    fn the_branch_rows_find_a_pick_in_its_group() {
        let groups = picker_groups(&[tip("main")], &[tip("pr-1")], None);
        let mut rows = BranchRows::new(groups, WeakEntity::new_invalid());
        let (first, second) = (IndexPath::default(), IndexPath::default().section(1));
        assert_eq!(rows.position(&TreePick::origin("pr-1")), Some(second));
        assert_eq!(rows.pick_at(second), Some(TreePick::origin("pr-1")));
        assert_eq!(rows.pick_at(first), Some(TreePick::local("main")));
        assert_eq!(rows.position(&TreePick::HeadAndLocal), None);
        rows.toggle("Local");
        assert_eq!(rows.position(&TreePick::local("main")), None);
        assert_eq!(rows.position(&TreePick::origin("pr-1")), Some(first));
        rows.toggle("Local");
        assert_eq!(rows.position(&TreePick::origin("pr-1")), Some(second));
    }

    /// The rows of a dialog, or of Branches without `typed`, after `query` is typed.
    fn typed_rows(typed: Option<TypedRow>, query: &str) -> BranchRows {
        let local = [tip("main"), tip("v1-fix")];
        let groups = picker_groups(&local, &[tip("main"), tip("pr-1")], None);
        let mut rows = BranchRows::new(groups, WeakEntity::new_invalid());
        rows.typed = typed;
        rows.query = query.into();
        rows.sync_shown();
        rows
    }

    fn typed_lines(typed: Option<TypedRow>, query: &str) -> Vec<String> {
        section_lines(&typed_rows(typed, query).shown)
    }

    #[test]
    fn the_base_dialog_has_a_row_for_a_typed_tag_or_commit() {
        let base: Option<TypedRow> = Some(typed_base);
        assert_eq!(
            typed_lines(base, "v1"),
            ["[Local]", "v1-fix", "[Tag or commit]", "v1"]
        );
        assert_eq!(typed_lines(None, "v1"), ["[Local]", "v1-fix"]);
        // The name of a listed branch, no text, and text that cannot be a base get no row.
        assert_eq!(
            typed_lines(base, "main"),
            ["[Local]", "main", "[Origin]", "origin/main"]
        );
        assert_eq!(typed_lines(base, ""), typed_lines(None, ""));
        assert!(typed_lines(base, "--all").is_empty());
    }

    #[test]
    fn the_new_checkout_dialog_has_a_row_for_the_name_of_a_new_branch() {
        let branch: Option<TypedRow> = Some(typed_branch);
        assert_eq!(
            typed_lines(branch, "v1"),
            ["[Local]", "v1-fix", "[New branch]", "v1"]
        );
        // A branch that exists, also only on origin, and no text get no row.
        assert_eq!(typed_lines(branch, "v1-fix"), ["[Local]", "v1-fix"]);
        assert_eq!(typed_lines(branch, "pr-1"), ["[Origin]", "origin/pr-1"]);
        assert_eq!(
            typed_lines(branch, "origin/pr-1"),
            ["[Origin]", "origin/pr-1"]
        );
        assert_eq!(typed_lines(branch, ""), typed_lines(None, ""));
        // Git refuses this name and says why.
        assert_eq!(
            typed_lines(branch, "two words"),
            ["[New branch]", "two words"]
        );
    }

    #[test]
    fn a_row_of_the_new_checkout_dialog_checks_out_its_branch_or_creates_the_typed_one() {
        let action = |query, section: usize, row: usize| {
            let ix = IndexPath::default().section(section).row(row);
            typed_rows(Some(typed_branch), query).checkout_at(ix)
        };
        let checkout = |name: &str| {
            let target = CheckoutTarget::Branch(name.into());
            Some(RemoteAction::Checkout(target))
        };
        assert_eq!(action("", 0, 1), checkout("v1-fix"));
        assert_eq!(action("", 1, 1), checkout("pr-1"));
        assert_eq!(action("v1", 0, 0), checkout("v1-fix"));
        assert_eq!(
            action("v1", 1, 0),
            Some(RemoteAction::NewBranch("v1".into()))
        );
        assert_eq!(action("v1", 2, 0), None);
    }

    #[test]
    fn the_cursor_starts_on_the_first_match_of_what_was_typed_or_on_the_pick() {
        let cursor = |query, pick| typed_rows(None, query).cursor(&pick);
        let second = IndexPath::default().section(1);
        assert_eq!(cursor("", TreePick::origin("main")), Some(second));
        assert_eq!(cursor("", TreePick::HeadAndLocal), None);
        assert_eq!(
            cursor("v1", TreePick::origin("main")),
            Some(IndexPath::default())
        );
    }

    #[test]
    fn the_base_dialog_has_its_check_on_the_saved_base_or_on_the_default_one() {
        let pick = |local: &[&str], saved| {
            let local: Vec<_> = local.iter().map(|name| tip(name)).collect();
            let groups = picker_groups(&local, &[tip("main"), tip("dev")], None);
            BranchRows::new(groups, WeakEntity::new_invalid()).base_pick(saved)
        };
        let all = ["dev", "master", "main"];
        assert_eq!(pick(&all, Some("dev")), Some(TreePick::local("dev")));
        assert_eq!(
            pick(&all, Some("origin/dev")),
            Some(TreePick::origin("dev"))
        );
        assert_eq!(pick(&all, None), Some(TreePick::local("main")));
        assert_eq!(
            pick(&["dev", "master"], None),
            Some(TreePick::local("master"))
        );
        assert_eq!(pick(&["dev"], None), None, "only origin has main");
        assert_eq!(pick(&all, Some("1a2b3c4")), None, "a commit has no row");
    }

    #[test]
    fn a_row_of_the_base_dialog_gives_its_name_or_goes_back_to_the_default() {
        let groups = picker_groups(&[tip("main"), tip("dev")], &[tip("main")], None);
        let mut rows = BranchRows::new(groups, WeakEntity::new_invalid());
        rows.typed = Some(typed_base);
        let at = |section: usize, row: usize| IndexPath::default().section(section).row(row);
        assert_eq!(rows.base_at(at(0, 0)).as_deref(), Some(""));
        assert_eq!(rows.base_at(at(0, 1)).as_deref(), Some("dev"));
        assert_eq!(rows.base_at(at(1, 0)).as_deref(), Some("origin/main"));
        rows.query = "v1.0".into();
        rows.sync_shown();
        assert_eq!(rows.base_at(at(0, 0)).as_deref(), Some("v1.0"));
        assert_eq!(rows.base_at(at(1, 0)), None);
    }

    #[test]
    fn the_tree_and_branches_buttons_switch_or_close_the_panel() {
        // Closed: each button opens the panel on its own view.
        assert_eq!(panel_after(None, false), Some(false));
        assert_eq!(panel_after(None, true), Some(true));
        // Open on the other view: the button switches to its own.
        assert_eq!(panel_after(Some(false), true), Some(true));
        assert_eq!(panel_after(Some(true), false), Some(false));
        // Open on its own view: the button closes the panel.
        assert_eq!(panel_after(Some(false), false), None);
        assert_eq!(panel_after(Some(true), true), None);
    }

    #[test]
    fn the_branch_list_has_a_note_in_place_of_its_rows_until_the_branches_are_read() {
        let reading = Some(SharedString::from("Reading the branches…"));
        assert_eq!(branch_note(None), reading);
        assert_eq!(branch_note(Some(&Load::Loading)), reading);
        assert_eq!(
            branch_note(Some(&Load::Failed("no repository".into()))),
            Some(SharedString::from(
                "Reading the branches failed: no repository"
            ))
        );
        let lists = Arc::new(BranchLists {
            local: Vec::new(),
            origin: Vec::new(),
        });
        assert_eq!(branch_note(Some(&Load::Ready(lists))), None);
    }

    #[test]
    fn a_pick_is_named_as_the_line_shows_it() {
        assert_eq!(pick_title(&TreePick::HeadAndLocal), "All local branches");
        assert_eq!(pick_title(&TreePick::local("main")), "main");
        assert_eq!(pick_title(&TreePick::origin("pr-1")), "origin/pr-1");
    }

    #[test]
    fn the_head_pill_is_on_the_checked_out_branch() {
        let with_pill = |checked_out| {
            picker_groups(&[tip("main"), tip("feature")], &[tip("main")], checked_out)
                .iter()
                .flat_map(|g| &g.rows)
                .filter(|r| r.checked_out)
                .map(|r| r.title.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(with_pill(Some("main")), ["main"], "not origin's main");
        assert!(with_pill(None).is_empty(), "HEAD is detached");
    }

    #[test]
    fn a_branch_row_has_checkout_switch_and_update_while_selected_or_under_the_pointer() {
        use BranchItem::*;
        let followed = |name: &str| BranchTip {
            upstream: Some(format!("origin/{name}")),
            ..tip(name)
        };
        let local = [followed("main"), followed("feature"), tip("solo")];
        let groups = picker_groups(&local, &[tip("main"), tip("spike")], Some("main"));
        let mut rows = BranchRows::new(groups, WeakEntity::new_invalid());
        rows.current = Some("main".into());
        let at = |section, row| IndexPath::default().section(section).row(row);
        let on = [
            Checkout { off: false },
            Switch { off: false },
            Update { off: false },
        ];
        assert!(rows.buttons_at(at(0, 1)).is_empty(), "the age");
        rows.selected = Some(at(0, 1));
        assert_eq!(rows.buttons_at(at(0, 1)), on, "selected");
        rows.hovered = Some(at(0, 2));
        assert_eq!(rows.buttons_at(at(0, 1)), on, "still selected");
        assert_eq!(
            rows.buttons_at(at(0, 2)),
            [
                Checkout { off: false },
                Switch { off: false },
                Update { off: true }
            ],
            "under the pointer, with no remote branch to update from"
        );
        rows.hovered = Some(at(1, 1));
        assert_eq!(
            rows.buttons_at(at(1, 1)),
            [Checkout { off: false }, Switch { off: false }],
            "origin's branch"
        );
        rows.selected = Some(at(0, 0));
        rows.hovered = Some(at(1, 0));
        assert!(
            rows.buttons_at(at(0, 0)).is_empty(),
            "the checked-out branch"
        );
        assert!(
            rows.buttons_at(at(1, 0)).is_empty(),
            "origin's branch of it"
        );
        rows.busy = true;
        rows.hovered = Some(at(0, 1));
        assert_eq!(
            rows.buttons_at(at(0, 1)),
            [
                Checkout { off: true },
                Switch { off: true },
                Update { off: true }
            ],
            "a Git action runs"
        );
        rows.typed = Some(typed_branch);
        assert!(rows.buttons_at(at(0, 1)).is_empty(), "a dialog");
    }

    #[test]
    fn without_origins_branches_there_is_no_origin_group() {
        assert_eq!(picker_groups(&[tip("main")], &[], None).len(), 1);
    }

    #[test]
    fn a_pick_stays_only_while_its_branch_is_listed() {
        let lists = BranchLists {
            local: vec![tip("main")],
            origin: vec![tip("pr-1")],
        };
        assert!(listed(&TreePick::HeadAndLocal, &BranchLists::default()));
        assert!(listed(&TreePick::local("main"), &lists));
        assert!(listed(&TreePick::origin("pr-1"), &lists));
        assert!(!listed(&TreePick::origin("gone"), &lists));
        assert!(
            !listed(&TreePick::local("pr-1"), &lists),
            "origin's pr-1 keeps no local pick"
        );
    }

    /// The tree of four paths, one row per line: folders end with `/` and list their changes.
    fn tree_rows(compact: bool, collapsed: &[&str]) -> Vec<String> {
        let paths: Vec<(usize, String)> = [
            "src/main/java/a/A.java",
            "src/main/java/a/B.java",
            "src/test/T.java",
            "README.md",
        ]
        .iter()
        .enumerate()
        .map(|(i, p)| (i, p.to_string()))
        .collect();
        change_tree(&paths, compact, &|p: &str| collapsed.contains(&p))
            .into_iter()
            .map(|item| match item {
                TreeItem::Folder {
                    name,
                    depth,
                    changes,
                    ..
                } => format!("{}{name}/ {changes:?}", "  ".repeat(depth)),
                TreeItem::Change { index, depth } => {
                    let (_, name) = split_name(&paths[index].1);
                    format!("{}{name}", "  ".repeat(depth))
                }
            })
            .collect()
    }

    #[test]
    fn changes_show_as_a_tree_with_compact_folders() {
        assert_eq!(
            tree_rows(true, &[]),
            [
                "src/ [0, 1, 2]",
                "  main/java/a/ [0, 1]",
                "    A.java",
                "    B.java",
                "  test/ [2]",
                "    T.java",
                "README.md",
            ]
        );
    }

    #[test]
    fn without_compact_folders_each_folder_has_its_row() {
        assert_eq!(
            tree_rows(false, &[]),
            [
                "src/ [0, 1, 2]",
                "  main/ [0, 1]",
                "    java/ [0, 1]",
                "      a/ [0, 1]",
                "        A.java",
                "        B.java",
                "  test/ [2]",
                "    T.java",
                "README.md",
            ]
        );
    }

    #[test]
    fn a_collapsed_folder_hides_what_is_under_it() {
        assert_eq!(
            tree_rows(true, &["src/main/java/a"]),
            [
                "src/ [0, 1, 2]",
                "  main/java/a/ [0, 1]",
                "  test/ [2]",
                "    T.java",
                "README.md",
            ]
        );
        assert_eq!(tree_rows(true, &["src"]), ["src/ [0, 1, 2]", "README.md"]);
    }

    #[test]
    fn a_repository_inside_this_one_is_one_row() {
        let paths = ["nested/", "src/other/", "src/a.txt"].map(str::to_string);
        let paths: Vec<(usize, String)> = paths.into_iter().enumerate().collect();
        assert_eq!(
            change_tree(&paths, true, &|_| false),
            [
                TreeItem::Folder {
                    path: "src".into(),
                    name: "src".into(),
                    depth: 0,
                    changes: vec![1, 2],
                },
                TreeItem::Change { index: 2, depth: 1 },
                TreeItem::Change { index: 1, depth: 1 },
                TreeItem::Change { index: 0, depth: 0 },
            ]
        );
        assert_eq!(split_name("nested/"), ("", "nested/"));
        assert_eq!(split_name("src/other/"), ("src/", "other/"));
        assert_eq!(split_name("src/a.txt"), ("src/", "a.txt"));
    }

    #[test]
    fn a_collapsed_group_hides_all_its_rows() {
        assert_eq!(tree_rows(true, &[GROUP]), Vec::<String>::new());
        assert_eq!(tree_rows(false, &[GROUP, "src"]), Vec::<String>::new());
    }

    fn sel(worktree: &str, category: Category, path: &str) -> ReviewSelection {
        ReviewSelection {
            worktree: PathBuf::from(worktree),
            category,
            path: GitPath(path.as_bytes().to_vec()),
        }
    }

    #[test]
    fn the_base_button_names_the_base_and_says_how_far_head_is() {
        let ready = |base: &str, commits| {
            Load::Ready(BranchOutcome::Ready(branch::BranchDiff {
                base: base.into(),
                merge_base: "m".into(),
                head: "h".into(),
                commits,
                changes: Vec::new().into(),
            }))
        };
        assert_eq!(
            base_button(&ready("main", 3)),
            BaseButton {
                label: "base: main".into(),
                tooltip: "3 commits since main. Click to change the base.".into(),
                problem: false,
            }
        );
        // A full commit id (from Use as Base) reads better short.
        let id = "34286a2e0c1d4b5a6f7e8d9c0b1a2f3e4d5c6b7a";
        let by_id = base_button(&ready(id, 1));
        assert_eq!(by_id.label, "base: 34286a2");
        assert_eq!(
            by_id.tooltip,
            "1 commit since 34286a2. Click to change the base."
        );
        let note = "No base branch: main and master do not exist.";
        let missing = base_button(&Load::Ready(BranchOutcome::Note(note.into())));
        assert_eq!(
            (
                missing.label.as_str(),
                missing.tooltip.as_str(),
                missing.problem
            ),
            ("Choose base…", note, true)
        );
        let failed = base_button(&Load::Failed("boom".into()));
        assert_eq!(
            (
                failed.label.as_str(),
                failed.tooltip.as_str(),
                failed.problem
            ),
            ("Choose base…", "Branch comparison failed: boom", true)
        );
        assert_eq!(base_button(&Load::Loading).label, "base…");
    }

    #[test]
    fn a_disabled_generate_says_why() {
        let config = Some("Set commit_message in config.json (see docs/setup.md)");
        assert_eq!(generate_tooltip(false, false), config);
        assert_eq!(generate_tooltip(false, true), config);
        assert_eq!(
            generate_tooltip(true, false),
            Some("Check the files to describe first")
        );
        assert_eq!(generate_tooltip(true, true), None);
    }

    #[test]
    fn commits_since_counts_and_pluralises() {
        assert_eq!(commits_since(0, "main"), "0 commits since main");
        assert_eq!(commits_since(1, "main"), "1 commit since main");
        assert_eq!(
            commits_since(3, "origin/main"),
            "3 commits since origin/main"
        );
        let id = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(commits_since(2, id), "2 commits since 0123456");
        assert_eq!(
            commits_since(1, "cafe"),
            "1 commit since cafe",
            "a short name stays"
        );
    }

    #[test]
    fn browse_target_maps_each_category_and_side() {
        let wt = std::path::Path::new("/w");
        let change = |category, kind| Change {
            category,
            path: GitPath(b"src/A.java".to_vec()),
            orig_path: None,
            kind,
            mode_change: None,
            submodule_note: None,
            old_blob: Some("old".into()),
            new_blob: Some("new".into()),
            lines: None,
        };
        let file = Some(DocUri::File(PathBuf::from("/w/src/A.java")));
        let git = |rev, path: &[u8], blob: &str| {
            Some(DocUri::Git {
                worktree: PathBuf::from("/w"),
                rev,
                path: GitPath(path.to_vec()),
                blob: blob.into(),
            })
        };
        let (new, old) = (DiffSide::Modified, DiffSide::Original);
        let modified = |category| change(category, ChangeKind::Modified);
        for category in [Category::Changes, Category::Untracked, Category::Conflicted] {
            assert_eq!(browse_target(wt, &modified(category), new), file);
            assert_eq!(
                browse_target(wt, &modified(category), old),
                git(GitRev::Head, b"src/A.java", "old")
            );
        }
        let cases = [
            (
                Category::BranchCommits,
                new,
                git(GitRev::Head, b"src/A.java", "new"),
            ),
            (
                Category::BranchCommits,
                old,
                git(GitRev::Base, b"src/A.java", "old"),
            ),
            (
                Category::Commit,
                new,
                git(GitRev::Commit, b"src/A.java", "new"),
            ),
            (
                Category::Commit,
                old,
                git(GitRev::Parent, b"src/A.java", "old"),
            ),
            (
                Category::Branch,
                new,
                git(GitRev::Commit, b"src/A.java", "new"),
            ),
            (
                Category::Branch,
                old,
                git(GitRev::Base, b"src/A.java", "old"),
            ),
        ];
        for (category, side, want) in cases {
            assert_eq!(
                browse_target(wt, &modified(category), side),
                want,
                "{category:?}"
            );
        }

        let mut renamed = change(Category::BranchCommits, ChangeKind::Renamed { score: 90 });
        renamed.orig_path = Some(GitPath(b"src/Old.java".to_vec()));
        assert_eq!(
            browse_target(wt, &renamed, old),
            git(GitRev::Base, b"src/Old.java", "old")
        );
        for category in [Category::Changes, Category::BranchCommits] {
            assert_eq!(
                browse_target(wt, &change(category, ChangeKind::Deleted), new),
                None
            );
        }
        let mut added = change(Category::BranchCommits, ChangeKind::Added);
        added.old_blob = None;
        assert_eq!(browse_target(wt, &added, old), None);
    }

    #[test]
    fn a_row_can_be_edited_while_its_file_is_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("nested/.git")).unwrap();
        std::fs::write(root.join("src/A.java"), "class A {}\n").unwrap();
        let row = |category, kind, path: &str| Change {
            category,
            path: GitPath(path.as_bytes().to_vec()),
            orig_path: None,
            kind,
            mode_change: None,
            submodule_note: None,
            old_blob: Some("old".into()),
            new_blob: Some("new".into()),
            lines: None,
        };
        let file = Some(root.join("src/A.java"));
        // A row of a commit too: ⌘E edits the file on disk, not the snapshot.
        for category in [
            Category::Changes,
            Category::Conflicted,
            Category::BranchCommits,
            Category::Commit,
            Category::Branch,
        ] {
            let modified = row(category, ChangeKind::Modified, "src/A.java");
            assert_eq!(file_on_disk(root, &modified), file, "{category:?}");
        }
        // A file that a commit deleted can be there again.
        let back = row(Category::Commit, ChangeKind::Deleted, "src/A.java");
        assert_eq!(file_on_disk(root, &back), file);
        let gone = row(Category::Changes, ChangeKind::Deleted, "src/Gone.java");
        assert_eq!(file_on_disk(root, &gone), None);
        // A repository inside the project is a folder.
        let nested = row(Category::Untracked, ChangeKind::Untracked, "nested/");
        assert_eq!(file_on_disk(root, &nested), None);
    }

    #[test]
    fn a_picked_line_fits_the_file_on_disk_only_while_both_are_the_same_file() {
        let row = |category, path: &str| Change {
            category,
            path: GitPath(path.as_bytes().to_vec()),
            orig_path: None,
            kind: ChangeKind::Modified,
            mode_change: None,
            submodule_note: None,
            old_blob: Some("old".into()),
            new_blob: Some("new".into()),
            lines: None,
        };
        let (new, old) = (DiffSide::Modified, DiffSide::Original);
        let fits = |category, side, uncommitted: Option<&[Change]>| {
            fits_disk(&row(category, "src/A.java"), side, uncommitted)
        };
        let edited = [row(Category::Changes, "src/A.java")];
        let other = [row(Category::Changes, "src/B.java")];
        // The right side of an uncommitted change is the file on disk.
        for category in [Category::Changes, Category::Untracked, Category::Conflicted] {
            assert!(fits(category, new, Some(&edited)), "{category:?}");
            assert!(!fits(category, old, Some(&edited)), "{category:?}");
        }
        // The right side of Branch Commits is HEAD: the file on disk while it has no change.
        assert!(fits(Category::BranchCommits, new, Some(&[])));
        assert!(fits(Category::BranchCommits, new, Some(&other)));
        assert!(!fits(Category::BranchCommits, new, Some(&edited)));
        assert!(!fits(Category::BranchCommits, new, None));
        assert!(!fits(Category::BranchCommits, old, Some(&[])));
        // A commit or a branch of the Tree can be far from the file on disk.
        for category in [Category::Commit, Category::Branch] {
            assert!(!fits(category, new, Some(&[])), "{category:?}");
            assert!(!fits(category, old, Some(&[])), "{category:?}");
        }
    }

    #[test]
    fn a_finished_action_names_its_worktree() {
        assert_eq!(
            done_note("rad", "Committed 3 files (abc1234)."),
            "rad: Committed 3 files (abc1234)."
        );
        assert_eq!(failure_title("Commit", "rad"), "Commit failed in rad");
        assert_eq!(
            failure_title(LAST_MESSAGE, "rad"),
            "Reading the last commit's message failed in rad"
        );
    }

    #[test]
    fn a_long_commit_message_collapses_to_its_first_lines() {
        let long: String = (1..=30).map(|i| format!("line {i}\n")).collect();
        let first: Vec<String> = (1..=MESSAGE_LINES).map(|i| format!("line {i}")).collect();
        assert_eq!(
            message_view(&long, false),
            (first.join("\n"), Some("Show 24 more lines".into()))
        );
        assert_eq!(
            message_view(&long, true),
            (long.clone(), Some("Show less".into()))
        );
        // One line more than fits shows whole: the button would take the line it saves.
        let seven: String = (1..=MESSAGE_LINES + 1)
            .map(|i| format!("line {i}\n"))
            .collect();
        assert_eq!(message_view(&seven, false), (seven.clone(), None));
    }

    fn shown_commit(changes: Load<CommitChanges>) -> ShownCommit {
        ShownCommit {
            worktree: "/w1".into(),
            id: "c1".into(),
            changes,
            details: Load::Loading,
            message_expanded: false,
            details_closed: false,
            _task: None,
        }
    }

    fn commit_files(paths: &[&str]) -> Load<CommitChanges> {
        let file = |path: &&str| Change {
            path: GitPath(path.as_bytes().to_vec()),
            ..picture_change(Category::Commit, ChangeKind::Modified)
        };
        Load::Ready(CommitChanges {
            parent: "c0".into(),
            changes: paths.iter().map(file).collect(),
        })
    }

    #[test]
    fn the_open_file_of_a_commit_is_one_of_its_rows() {
        let files = commit_files(&["a.txt", "b.txt"]);
        let open = sel("/w1", Category::Commit, "b.txt");
        let row = selected_row(files.rows().unwrap(), &open).unwrap();
        assert_eq!(row.path.display(), "b.txt");
        assert!(Load::<CommitChanges>::Loading.rows().is_none());
        assert!(
            Load::<CommitChanges>::Failed("x".into())
                .rows()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn only_the_rows_of_a_commit_or_a_branch_are_read_apart_from_the_status() {
        assert!(is_snapshot(Category::Commit) && is_snapshot(Category::Branch));
        for category in [
            Category::Conflicted,
            Category::Changes,
            Category::Untracked,
            Category::BranchCommits,
        ] {
            assert!(!is_snapshot(category), "{category:?}");
        }
    }

    #[test]
    fn a_worktree_shows_its_commit_again_while_the_tree_is_open() {
        let read = shown_commit(commit_files(&["a.txt"]));
        assert!(shows_again(Some(&read), true));
        assert!(!shows_again(Some(&read), false));
        // A commit that was still read when the worktree was left would stay on "Reading…".
        assert!(!shows_again(Some(&shown_commit(Load::Loading)), true));
        assert!(shows_again(None, true));
        assert!(!shows_again(None, false));
    }

    #[test]
    fn refresh_keeps_the_view_only_for_the_identical_patch() {
        let a = sel("/w1", Category::Changes, "src/A.java");
        let shown = (a.clone(), "patch-1".to_string());
        assert!(same_patch(Some(&shown), &a, "patch-1"));
        assert!(!same_patch(Some(&shown), &a, "patch-2"));
        assert!(!same_patch(None, &a, "patch-1"));
        // The same path in another worktree is another file.
        assert!(!same_patch(
            Some(&shown),
            &sel("/w2", Category::Changes, "src/A.java"),
            "patch-1"
        ));
        // A file that moved to another group is still the same one.
        assert!(same_patch(
            Some(&shown),
            &sel("/w1", Category::Untracked, "src/A.java"),
            "patch-1"
        ));
    }

    #[test]
    fn only_a_diff_in_two_parts_shows_the_kits_file_headers() {
        let parse = |text: &str| DiffFile::parse(text).unwrap();
        let changed = "diff --git a/f b/f\nindex ce01362..cc628cc 100644\n--- a/f\n+++ b/f\n\
                       @@ -1 +1 @@\n-hello\n+world\n";
        assert!(!file_headers(&parse(changed)));
        // A file that became a symlink: Git deletes the file and adds the link.
        let type_changed = "diff --git a/f b/f\ndeleted file mode 100644\n\
                            index ce01362..0000000\n--- a/f\n+++ /dev/null\n@@ -1 +0,0 @@\n\
                            -hello\ndiff --git a/f b/f\nnew file mode 120000\n\
                            index 0000000..1de5659\n--- /dev/null\n+++ b/f\n@@ -0,0 +1 @@\n\
                            +target\n\\ No newline at end of file\n";
        assert!(file_headers(&parse(type_changed)));
    }

    fn picture_change(category: Category, kind: ChangeKind) -> Change {
        Change {
            category,
            path: GitPath(b"img/logo.png".to_vec()),
            orig_path: None,
            kind,
            mode_change: None,
            submodule_note: None,
            old_blob: Some("old".into()),
            new_blob: Some("new".into()),
            lines: None,
        }
    }

    fn diff_of(changes: Vec<Change>, commits: usize) -> Load<BranchOutcome> {
        Load::Ready(BranchOutcome::Ready(branch::BranchDiff {
            base: "main".into(),
            merge_base: "a".repeat(40),
            head: "b".repeat(40),
            commits,
            changes: changes.into(),
        }))
    }

    #[test]
    fn a_comparison_says_why_it_has_no_rows() {
        let note = |b: &Load<BranchOutcome>| comparison_note(b);
        assert_eq!(
            note(&Load::Loading),
            Some(("Reading branch…".into(), Tone::Muted))
        );
        assert_eq!(
            note(&Load::Failed("boom".into())),
            Some(("Branch comparison failed: boom".into(), Tone::Danger))
        );
        assert_eq!(
            note(&Load::Ready(BranchOutcome::Note(
                "The branch is gone.".into()
            ))),
            Some(("The branch is gone.".into(), Tone::Warning))
        );
        assert_eq!(
            note(&diff_of(Vec::new(), 0)),
            Some(("No commits since main.".into(), Tone::Muted))
        );
        assert_eq!(
            note(&diff_of(Vec::new(), 2)),
            Some(("No changes since main.".into(), Tone::Muted))
        );
        let change = picture_change(Category::Branch, ChangeKind::Modified);
        assert_eq!(note(&diff_of(vec![change], 1)), None);
    }

    #[test]
    fn a_loaded_comparison_gives_its_rows_and_its_two_commits() {
        let change = picture_change(Category::Branch, ChangeKind::Modified);
        let ready = diff_of(vec![change], 1);
        assert_eq!(ready.rows().map(<[Change]>::len), Some(1));
        assert_eq!(ready.range(), Some(("a".repeat(40), "b".repeat(40))));
        let loading: Load<BranchOutcome> = Load::Loading;
        assert_eq!(loading.rows().map(<[Change]>::len), None);
        assert_eq!(loading.range(), None);
        let gone = Load::Ready(BranchOutcome::Note("The branch is gone.".into()));
        assert_eq!(gone.rows().map(<[Change]>::len), Some(0));
        assert_eq!(gone.range(), None);
        let failed: Load<BranchOutcome> = Load::Failed("boom".into());
        assert_eq!(failed.rows().map(<[Change]>::len), Some(0));
    }

    #[test]
    fn a_finished_read_of_a_branch_shows_unless_the_base_changed() {
        // (the base is the one the read used, one more read was asked for) gives
        // (the result shows, one more read runs).
        assert_eq!(after_read(true, false), (true, false));
        // The Git folders changed meanwhile: the rows show, and one more read follows.
        assert_eq!(after_read(true, true), (true, true));
        // A new base: the result is old, and a read with the new base follows.
        assert_eq!(after_read(false, true), (false, true));
        assert_eq!(after_read(false, false), (false, true));
    }

    #[test]
    fn a_shown_branch_has_the_badge_of_its_kind() {
        assert_eq!(
            branch_badge("refs/heads/feature/x"),
            ("feature/x".to_string(), RefKind::Branch)
        );
        assert_eq!(
            branch_badge("refs/remotes/origin/pr-1"),
            ("origin/pr-1".to_string(), RefKind::Remote)
        );
    }

    #[test]
    fn changed_and_untracked_files_have_discard() {
        let labels = |group| {
            [Category::Changes, Category::Untracked].map(|category| discard_label(category, group))
        };
        assert_eq!(labels(false), [Some("Discard Changes"), Some("Discard")]);
        assert_eq!(labels(true), [Some("Discard All"), Some("Discard All")]);
        for category in [
            Category::Conflicted,
            Category::BranchCommits,
            Category::Commit,
        ] {
            assert_eq!(discard_label(category, false), None);
        }
    }

    #[test]
    fn every_list_menu_but_one_of_conflicts_has_copy_diff() {
        let w = Path::new("/w");
        assert!(copy_diff(w, Category::Conflicted, None).is_none());
        for category in [
            Category::Changes,
            Category::Untracked,
            Category::BranchCommits,
            Category::Commit,
            Category::Branch,
        ] {
            let paths = Some(vec![GitPath(b"a.txt".to_vec())]);
            let action = copy_diff(w, category, paths.clone()).unwrap();
            assert_eq!((action.category, action.paths), (category, paths));
        }
    }

    #[test]
    fn only_untracked_files_have_add_to_git() {
        assert_eq!(add_label(Category::Untracked, false), Some("Add to Git"));
        assert_eq!(add_label(Category::Untracked, true), Some("Add All to Git"));
        for category in [
            Category::Conflicted,
            Category::Changes,
            Category::BranchCommits,
            Category::Commit,
        ] {
            assert_eq!(add_label(category, false), None);
        }
    }

    #[test]
    fn an_open_file_stays_open_when_it_moves_to_another_group() {
        let tracked = picture_change(Category::Changes, ChangeKind::Added);
        let untracked = picture_change(Category::Untracked, ChangeKind::Untracked);
        let open = |category| ReviewSelection {
            worktree: PathBuf::from("/w"),
            category,
            path: tracked.path.clone(),
        };
        let shown = |list: &[Change], category| {
            selected_row(list, &open(category)).map(|change| change.category)
        };
        let (added, removed) = ([tracked.clone()], [untracked.clone()]);
        assert_eq!(shown(&added, Category::Untracked), Some(Category::Changes));
        assert_eq!(
            shown(&removed, Category::Changes),
            Some(Category::Untracked)
        );
        // After `git rm --cached`, a file is in both groups.
        let both = [tracked.clone(), untracked.clone()];
        for category in [Category::Changes, Category::Untracked] {
            assert_eq!(shown(&both, category), Some(category));
        }
        assert_eq!(shown(&[], Category::Untracked), None);
    }

    #[test]
    fn down_and_up_step_through_the_changes_of_the_list() {
        let list: Arc<[Change]> = Arc::from(vec![
            picture_change(Category::Changes, ChangeKind::Modified),
            picture_change(Category::Changes, ChangeKind::Added),
            picture_change(Category::Untracked, ChangeKind::Untracked),
        ]);
        let worktree = PathBuf::from("/w");
        let change = |index: usize, selected: Option<usize>| Row::Change {
            worktree: worktree.clone(),
            list: list.clone(),
            index,
            depth: 0,
            selected: selected == Some(index),
            checked: None,
        };
        let category = |category| Row::Category {
            category,
            count: 1,
            worktree: worktree.clone(),
            collapsed: false,
            check: None,
        };
        let rows = |selected: Option<usize>| {
            vec![
                Row::Worktree {
                    name: "w".into(),
                    linked: false,
                    refreshing: false,
                },
                category(Category::Changes),
                change(0, selected),
                change(1, selected),
                category(Category::Untracked),
                change(2, selected),
                Row::Note {
                    text: "note".into(),
                    tone: Tone::Muted,
                    retry: None,
                },
            ]
        };
        // With no change selected, ↓ goes to the first change and ↑ to the last.
        assert_eq!(step_change(&rows(None), true), Some(2));
        assert_eq!(step_change(&rows(None), false), Some(5));
        assert_eq!(step_change(&rows(Some(0)), true), Some(3));
        // Over the row of the next category.
        assert_eq!(step_change(&rows(Some(1)), true), Some(5));
        assert_eq!(step_change(&rows(Some(2)), false), Some(3));
        // At the ends the selection stays.
        assert_eq!(step_change(&rows(Some(2)), true), None);
        assert_eq!(step_change(&rows(Some(0)), false), None);
    }

    #[test]
    fn a_picture_change_shows_the_sides_that_have_content() {
        let wt = Path::new("/w");
        let git = |rev, path: &[u8], blob: &str| {
            Some(DocUri::Git {
                worktree: PathBuf::from("/w"),
                rev,
                path: GitPath(path.to_vec()),
                blob: blob.into(),
            })
        };
        let on_disk = || Some(DocUri::File(PathBuf::from("/w/img/logo.png")));
        let added = Change {
            old_blob: None,
            ..picture_change(Category::Changes, ChangeKind::Added)
        };
        assert_eq!(picture_targets(wt, &added), [None, on_disk()]);
        let deleted = picture_change(Category::Changes, ChangeKind::Deleted);
        assert_eq!(
            picture_targets(wt, &deleted),
            [git(GitRev::Head, b"img/logo.png", "old"), None]
        );
        let renamed = Change {
            orig_path: Some(GitPath(b"img/old.png".to_vec())),
            ..picture_change(Category::Changes, ChangeKind::Renamed { score: 100 })
        };
        assert_eq!(
            picture_targets(wt, &renamed),
            [git(GitRev::Head, b"img/old.png", "old"), on_disk()]
        );
        let committed = picture_change(Category::BranchCommits, ChangeKind::Modified);
        assert_eq!(
            picture_targets(wt, &committed),
            [
                git(GitRev::Base, b"img/logo.png", "old"),
                git(GitRev::Head, b"img/logo.png", "new")
            ]
        );
    }

    /// A repository with `pic.png` committed, the picture's bytes and its blob id.
    fn picture_repo() -> (tempfile::TempDir, PathBuf, Vec<u8>, String) {
        use crate::review::commit::tests::{empty_repo, git_ok};
        let (dir, root) = empty_repo();
        let bytes = b"\x89PNG-ish".to_vec();
        std::fs::write(root.join("pic.png"), &bytes).unwrap();
        git_ok(&root, &["add", "pic.png"]);
        git_ok(&root, &["commit", "-qm", "picture"]);
        let blob = git_ok(&root, &["rev-parse", "HEAD:pic.png"])
            .trim()
            .to_string();
        (dir, root, bytes, blob)
    }

    fn snapshot(root: &Path, blob: &str) -> DocUri {
        DocUri::Git {
            worktree: root.to_path_buf(),
            rev: GitRev::Head,
            path: GitPath(b"pic.png".to_vec()),
            blob: blob.into(),
        }
    }

    #[test]
    fn a_side_is_read_from_the_working_file_or_from_git() {
        let (_dir, root, bytes, blob) = picture_repo();
        let file = DocUri::File(root.join("pic.png"));
        assert_eq!(read_side(&root, &file, PICTURE_LIMIT), Ok(bytes.clone()));
        assert_eq!(
            read_side(&root, &snapshot(&root, &blob), PICTURE_LIMIT),
            Ok(bytes)
        );
    }

    #[test]
    fn a_side_over_the_limit_is_not_read() {
        let (_dir, root, _, blob) = picture_repo();
        let file = DocUri::File(root.join("pic.png"));
        assert_eq!(
            read_side(&root, &file, 4),
            Err(PICTURE_TOO_LARGE.to_string())
        );
        assert_eq!(
            read_side(&root, &snapshot(&root, &blob), 4),
            Err(PICTURE_TOO_LARGE.to_string())
        );
    }

    #[test]
    fn a_side_label_has_the_side_and_the_size() {
        assert_eq!(picture_label("Index", Some((64, 64))), "Index · 64 × 64");
        assert_eq!(picture_label("Working file", None), "Working file");
    }

    #[test]
    fn pictures_no_longer_shown_leave_the_cache() {
        let png = |b: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, b.to_vec()));
        let (a, b, c) = (png(b"a"), png(b"b"), png(b"c"));
        let stale = stale_pictures(&[a.clone(), b.clone()], &[b.clone(), c]);
        assert_eq!(
            stale.iter().map(|i| i.id()).collect::<Vec<_>>(),
            vec![a.id()]
        );
    }

    #[test]
    fn a_picture_shows_as_pictures_but_an_svg_keeps_its_diff() {
        assert!(shows_as_pictures(Path::new("img/logo.png")));
        assert!(shows_as_pictures(Path::new("photo.JPG")));
        assert!(!shows_as_pictures(Path::new("icon.svg")));
        assert!(!shows_as_pictures(Path::new("main.rs")));
    }

    #[test]
    fn a_side_is_decoded_as_the_format_of_its_own_path() {
        let (_dir, root, _, blob) = picture_repo();
        let side = |path: &str| DocUri::Git {
            worktree: root.clone(),
            rev: GitRev::Head,
            path: GitPath(path.as_bytes().to_vec()),
            blob: blob.clone(),
        };
        let format = |path| load_picture(&root, &side(path)).map(|image| image.format);
        assert_eq!(format("pic.png"), Ok(ImageFormat::Png));
        assert_eq!(format("old.jpg"), Ok(ImageFormat::Jpeg));
        assert_eq!(
            format("notes.txt"),
            Err("This picture cannot be shown.".to_string())
        );
    }

    #[test]
    fn a_picture_preview_lists_the_pictures_it_shows_old_first() {
        let png = |b: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, b.to_vec()));
        let (old, new) = (png(b"old"), png(b"new"));
        let side = |picture| {
            Some(PictureSide {
                side: "HEAD",
                picture,
            })
        };
        let ids = |preview: Preview| {
            preview
                .pictures()
                .iter()
                .map(|i| i.id())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(Preview::Pictures([
                side(Ok(old.clone())),
                side(Ok(new.clone()))
            ])),
            vec![old.id(), new.id()]
        );
        assert_eq!(
            ids(Preview::Pictures([
                None,
                side(Err(PICTURE_TOO_LARGE.into()))
            ])),
            Vec::<u64>::new()
        );
        assert_eq!(ids(Preview::Diff), Vec::<u64>::new());
    }
}
