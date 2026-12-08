//! "Go to File" and "Go to Line" pickers.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    input::{Input, InputEvent, InputState, MoveDown, MoveUp},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::search::{self, FileList};
use super::{BrowseView, Reveal, document::DocUri};
use crate::language::position::{LineIndex, PositionEncoding};
use crate::projects::model::ProjectId;

pub struct QuickOpen {
    root: PathBuf,
    project: ProjectId,
    browse: WeakEntity<BrowseView>,
    input: Entity<InputState>,
    files: Option<Arc<FileList>>,
    /// Newest first, as paths from `root`; listed while the field is empty.
    recent: Vec<PathBuf>,
    /// The file of the active tab, which the recent files leave out.
    active: Option<PathBuf>,
    results: Vec<PathBuf>,
    selected: usize,
    scroll: ScrollHandle,
    _rank_task: Option<Task<()>>,
    _task: Task<()>,
    _sub: Subscription,
}

impl QuickOpen {
    pub fn new(
        root: PathBuf,
        project: ProjectId,
        browse: WeakEntity<BrowseView>,
        recent: Vec<PathBuf>,
        active: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("File name, or file:line"));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.rank(cx),
                InputEvent::PressEnter { .. } => this.open_selected(window, cx),
                _ => {}
            },
        );
        let r = root.clone();
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (root, cancel) = (r.clone(), AtomicBool::new(false));
            let list = cx
                .background_spawn(async move { search::list_files(&root, &cancel) })
                .await;
            let list = Arc::new(list);
            let shown = this.update(cx, |this, cx| {
                this.files = Some(list.clone());
                this.rank(cx);
            });
            if shown.is_err() {
                return;
            }
            let cancel = AtomicBool::new(false);
            let all = cx
                .background_spawn(async move { search::with_ignored(&list, &r, &cancel) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.files = Some(Arc::new(all));
                this.rank(cx);
            });
        });
        Self {
            root,
            project,
            browse,
            input,
            files: None,
            recent,
            active,
            results: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            _rank_task: None,
            _task: task,
            _sub: sub,
        }
    }

    /// Opening a dialog moves focus to the dialog, so focus the field after it opens.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.focus(window, cx));
    }

    fn rank(&mut self, cx: &mut Context<Self>) {
        let (query, _) = file_and_place(&self.input.read(cx).value(), &self.root);
        let Some(files) = self.files.clone() else {
            cx.notify();
            return;
        };
        let (root, recent, active) = (self.root.clone(), self.recent.clone(), self.active.clone());
        self._rank_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let results = cx
                    .background_spawn(async move {
                        search::go_to_file_list(
                            &files,
                            &root,
                            &recent,
                            active.as_deref(),
                            &query,
                            50,
                        )
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.results = results;
                    this.selected = 0;
                    this.scroll.scroll_to_item(0);
                    cx.notify();
                });
            }),
        );
    }

    fn select_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.selected = moved_selection(self.selected, delta, self.results.len());
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn open(&mut self, rel: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.root.join(rel);
        let project = self.project;
        let (_, place) = file_and_place(&self.input.read(cx).value(), &self.root);
        let reveal = place.map(place_reveal);
        window.close_dialog(cx);
        let _ = self.browse.update(cx, |b, cx| {
            b.open_location(project, DocUri::File(path.clone()), reveal, window, cx);
            b.locate(project, &path, cx);
        });
    }

    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rel) = self.results.get(self.selected).cloned() {
            self.open(rel, window, cx);
        }
    }
}

impl Render for QuickOpen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.files {
            None => "Listing files…".to_string(),
            Some(f) => {
                let mut text = format!("{} files", f.files.len());
                if !f.ignored.is_empty() {
                    text += &format!(", {} ignored by Git", f.ignored.len());
                }
                if f.truncated {
                    text += " (limit reached)";
                }
                text
            }
        };
        let mut list = v_flex()
            .id("qo-list")
            .max_h(px(380.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap_0p5();
        for (ix, rel) in self.results.iter().enumerate() {
            let rel2 = rel.clone();
            list = list.child(
                div()
                    .id(("qo", ix))
                    .px_2()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .when(ix == self.selected, |d| d.bg(cx.theme().accent))
                    .hover(|d| d.bg(cx.theme().accent.opacity(0.6)))
                    .cursor_pointer()
                    .child(Label::new(rel.display().to_string()).text_sm().truncate())
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open(rel2.clone(), window, cx)),
                    ),
            );
        }
        v_flex()
            .gap_2()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.select_by(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.select_by(1, cx)))
            .child(Input::new(&self.input))
            .child(
                Label::new(status)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(list)
    }
}

/// "Go to Line" (⌘L): a line, or a line and column, of the active tab.
pub struct LinePicker {
    project: ProjectId,
    uri: DocUri,
    /// The tab's text when the picker opened.
    text: Arc<str>,
    browse: WeakEntity<BrowseView>,
    input: Entity<InputState>,
    _sub: Subscription,
}

impl LinePicker {
    pub fn new(
        project: ProjectId,
        uri: DocUri,
        text: Arc<str>,
        browse: WeakEntity<BrowseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lines = text.split('\n').count();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(format!("Line from 1 to {lines}, or line:column"))
        });
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.go(window, cx);
            }
        });
        Self {
            project,
            uri,
            text,
            browse,
            input,
            _sub: sub,
        }
    }

    /// Opening a dialog moves focus to the dialog, so focus the field after it opens.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.focus(window, cx));
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((line, column)) = line_and_column(&self.input.read(cx).value()) else {
            return;
        };
        let offset = offset_of(&self.text, line, column);
        let (project, uri) = (self.project, self.uri.clone());
        window.close_dialog(cx);
        let _ = self.browse.update(cx, |b, cx| {
            b.open_location(
                project,
                uri,
                Some(Reveal::Bytes(offset..offset)),
                window,
                cx,
            )
        });
    }
}

impl Render for LinePicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Input::new(&self.input)
    }
}

/// Go to File's field: a file, maybe with `:line`, `:line:column` or `:line-line` after it, as Copy
/// Path, compilers and stack traces write it. A path in the project folder `root` counts from that
/// folder. The place counts from 0, as `line_and_column` gives it.
pub(crate) fn file_and_place(query: &str, root: &Path) -> (String, Option<(usize, usize)>) {
    let query = query.trim();
    let (file, place) = match query.split_once(':') {
        Some((file, rest)) => {
            let rest = rest.trim_end_matches(':');
            let first = rest.split_once('-').map_or(rest, |(first, _)| first);
            match line_and_column(first) {
                Some(place) => (file, Some(place)),
                None if rest.is_empty() => (file, None),
                None => (query, None),
            }
        }
        None => (query, None),
    };
    let file = Path::new(file)
        .strip_prefix(root)
        .map_or_else(|_| file.to_string(), |rel| rel.display().to_string());
    (file, place)
}

/// A place of `file_and_place` as the place to show in the editor.
pub(crate) fn place_reveal((line, column): (usize, usize)) -> Reveal {
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    let at = lsp_types::Position::new(n(line), n(column));
    Reveal::Lsp(lsp_types::Range::new(at, at), PositionEncoding::Utf32)
}

/// "12" or "12:5" (counted from 1) as a zero-based line and column; `None` for other text.
fn line_and_column(text: &str) -> Option<(usize, usize)> {
    let (line, column) = match text.trim().split_once(':') {
        Some((line, column)) => (line, Some(column)),
        None => (text.trim(), None),
    };
    let from_1 = |s: &str| -> Option<usize> { s.trim().parse::<usize>().ok()?.checked_sub(1) };
    Some((from_1(line)?, column.map_or(Some(0), from_1)?))
}

/// The byte offset of zero-based `line` and `column` (in characters) in `text`. A line after the
/// last one is the last line; a column after the end of its line is the line's end.
fn offset_of(text: &str, line: usize, column: usize) -> usize {
    let start = LineIndex::new(text).line_start(line);
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    start
        + rest[..end]
            .char_indices()
            .nth(column)
            .map_or(end, |(i, _)| i)
}

/// `selected` moved by `delta`, kept within `len` rows.
fn moved_selection(selected: usize, delta: isize, len: usize) -> usize {
    selected
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::{file_and_place, line_and_column, moved_selection, offset_of};
    use std::path::Path;

    #[test]
    fn the_file_field_takes_a_line_after_the_file() {
        let root = Path::new("/p");
        let place = |q: &str| file_and_place(q, root);
        assert_eq!(place("Foo.java"), ("Foo.java".into(), None));
        assert_eq!(
            place("src/Foo.java:12"),
            ("src/Foo.java".into(), Some((11, 0)))
        );
        assert_eq!(
            place(" src/main.rs:12:5: "),
            ("src/main.rs".into(), Some((11, 4)))
        );
        // Copy Reference's lines: the first one.
        assert_eq!(
            place("docs/Foo.md:23-34"),
            ("docs/Foo.md".into(), Some((22, 0)))
        );
        // A path in the project folder counts from that folder.
        assert_eq!(
            place("/p/src/Foo.java:3"),
            ("src/Foo.java".into(), Some((2, 0)))
        );
        // While the line is typed, and with text that is not a line.
        assert_eq!(place("Foo.java:"), ("Foo.java".into(), None));
        assert_eq!(place("a:b"), ("a:b".into(), None));
    }

    #[test]
    fn the_field_takes_a_line_or_a_line_and_column_from_1() {
        assert_eq!(line_and_column("12"), Some((11, 0)));
        assert_eq!(line_and_column(" 12:5 "), Some((11, 4)));
        assert_eq!(line_and_column("1"), Some((0, 0)));
        for other in ["", "0", "3:0", "a", "3:", ":4", "-2", "3:4:5"] {
            assert_eq!(line_and_column(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_line_and_column_give_an_offset_in_the_text() {
        let text = "ab\nčd\nef";
        assert_eq!(offset_of(text, 1, 0), 3);
        // The column counts characters; č has two bytes.
        assert_eq!(offset_of(text, 1, 1), 5);
        // After the end of the line: its end. After the last line: the last line.
        assert_eq!(offset_of(text, 0, 9), 2);
        assert_eq!(offset_of(text, 9, 0), 7);
        assert_eq!(offset_of("", 4, 2), 0);
    }

    #[test]
    fn arrow_keys_move_the_selection_and_stop_at_both_ends() {
        assert_eq!(moved_selection(0, 1, 3), 1);
        assert_eq!(moved_selection(2, 1, 3), 2);
        assert_eq!(moved_selection(1, -1, 3), 0);
        assert_eq!(moved_selection(0, -1, 3), 0);
        assert_eq!(moved_selection(0, 1, 0), 0);
    }
}
