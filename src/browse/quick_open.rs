//! "Go to File" picker.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    input::{Input, InputEvent, InputState},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::search::{self, FileList};
use super::{BrowseView, document::DocUri};
use crate::workspace::model::ProjectId;

pub struct QuickOpen {
    root: PathBuf,
    project: ProjectId,
    browse: WeakEntity<BrowseView>,
    input: Entity<InputState>,
    files: Option<Arc<FileList>>,
    results: Vec<PathBuf>,
    selected: usize,
    /// Ranking runs in the background; only the newest query's result is shown.
    rank_generation: u64,
    _rank_task: Option<Task<()>>,
    _task: Task<()>,
    _sub: Subscription,
}

impl QuickOpen {
    pub fn new(
        root: PathBuf,
        project: ProjectId,
        browse: WeakEntity<BrowseView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("File name"));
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
            let cancel = AtomicBool::new(false);
            let list = cx
                .background_spawn(async move { search::list_files(&r, &cancel) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.files = Some(Arc::new(list));
                this.rank(cx);
            });
        });
        Self {
            root,
            project,
            browse,
            input,
            files: None,
            results: Vec::new(),
            selected: 0,
            rank_generation: 0,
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
        let query = self.input.read(cx).value().to_string();
        let Some(files) = self.files.clone() else {
            cx.notify();
            return;
        };
        self.rank_generation += 1;
        let generation = self.rank_generation;
        self._rank_task = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let results = cx
                    .background_spawn(async move { search::rank_files(&files.files, &query, 50) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.rank_generation == generation {
                        this.results = results;
                        this.selected = 0;
                        cx.notify();
                    }
                });
            }),
        );
    }

    fn open(&mut self, rel: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.root.join(rel);
        let project = self.project;
        window.close_dialog(cx);
        let _ = self.browse.update(cx, |b, cx| {
            b.open_location(project, DocUri::File(path), None, window, cx)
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
            Some(f) if f.truncated => format!("{} files listed (limit reached)", f.files.len()),
            Some(f) => format!("{} files", f.files.len()),
        };
        let mut list = v_flex().gap_0p5();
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
            .child(Input::new(&self.input))
            .child(
                Label::new(status)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .id("qo-list")
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .child(list),
            )
    }
}
