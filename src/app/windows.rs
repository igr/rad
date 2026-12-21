//! RAD's windows: opening them, finding them, and quitting.

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::RadWindow;
use super::placement;
use crate::language::AppLanguage;
use crate::projects::model::{GroupId, ProjectId, SavedBounds, WindowState};
use crate::projects::shared::{AppProjects, Projects, WindowKey};
use std::path::PathBuf;

/// An open RAD window.
#[derive(Clone)]
pub struct OpenWindow {
    pub key: WindowKey,
    pub handle: AnyWindowHandle,
    pub view: WeakEntity<RadWindow>,
}

/// The open RAD windows, in the order they opened.
#[derive(Default)]
struct OpenWindows(Vec<OpenWindow>);

impl Global for OpenWindows {}

fn projects(cx: &App) -> Entity<Projects> {
    cx.global::<AppProjects>().0.clone()
}

fn all(cx: &App) -> Vec<OpenWindow> {
    cx.try_global::<OpenWindows>()
        .map(|w| w.0.clone())
        .unwrap_or_default()
}

pub fn find(key: WindowKey, cx: &App) -> Option<OpenWindow> {
    all(cx).into_iter().find(|w| w.key == key)
}

pub fn count(cx: &App) -> usize {
    all(cx).len()
}

pub fn unregister(key: WindowKey, cx: &mut App) {
    cx.default_global::<OpenWindows>()
        .0
        .retain(|w| w.key != key);
}

/// The window in front: the active RAD window, else the frontmost one on screen, else the one
/// that opened last.
pub fn front(cx: &App) -> Option<OpenWindow> {
    let windows = all(cx);
    let of = |handle: AnyWindowHandle| windows.iter().find(|w| w.handle == handle).cloned();
    cx.active_window()
        .and_then(of)
        .or_else(|| cx.window_stack().into_iter().flatten().find_map(of))
        .or_else(|| windows.last().cloned())
}

fn open(
    key: WindowKey,
    bounds: WindowBounds,
    display: Option<DisplayId>,
    notices: Vec<String>,
    cx: &mut App,
) {
    let mut options = gpui_kit::component::TitleBar::window_options();
    options.window_bounds = Some(bounds);
    options.display_id = display;
    options.window_min_size = Some(size(px(720.), px(480.)));
    options.app_id = Some("dev.oblac.rad".into());
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| RadWindow::new(key, notices, window, cx));
        cx.default_global::<OpenWindows>().0.push(OpenWindow {
            key,
            handle: window.window_handle(),
            view: view.downgrade(),
        });
        view
    });
    cx.spawn(async move |cx| {
        let Err(e) = opened.await else {
            return;
        };
        log::error!("cannot open window: {e:#}");
        cx.update(|cx| {
            projects(cx).update(cx, |p, cx| p.forget_window(key, cx));
            if count(cx) == 0 {
                cx.quit();
            }
        });
    })
    .detach();
}

/// Opens the windows that were open at quit, from back to front, each at its place. With none,
/// one empty window. The notes about `projects.json` show in the front window.
pub fn open_saved(cx: &mut App) {
    let projects = projects(cx);
    let mut keys = projects.read(cx).window_keys();
    if keys.is_empty() {
        let empty = WindowState::new(None, Vec::new());
        keys.push(projects.update(cx, |p, cx| p.add_window(empty, cx)));
    }
    let mut notices = projects.update(cx, |p, _| p.take_notices());
    let last = keys.len() - 1;
    for (i, key) in keys.into_iter().enumerate() {
        let saved = projects.read(cx).window(key).and_then(|w| w.bounds);
        let (bounds, display) = restored_place(saved, cx);
        let notes = if i == last {
            std::mem::take(&mut notices)
        } else {
            Vec::new()
        };
        open(key, bounds, display, notes, cx);
    }
}

/// Where a saved window opens again: at its place on its display, made to fit; on the main
/// display, in the middle, when its display is gone.
fn restored_place(saved: Option<SavedBounds>, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let Some(saved) = saved else {
        return (
            WindowBounds::centered(None, placement::default_size(), cx),
            None,
        );
    };
    let rect = Bounds::new(
        point(px(saved.x), px(saved.y)),
        size(px(saved.width), px(saved.height)),
    );
    let display = saved.display.and_then(|uuid| {
        cx.displays()
            .into_iter()
            .find(|d| d.uuid().ok() == Some(uuid))
    });
    if let Some(d) = display {
        let place = placement::fitted(rect, d.bounds(), d.visible_bounds());
        return (WindowBounds::Windowed(place), Some(d.id()));
    }
    match cx.primary_display() {
        Some(main) => (
            WindowBounds::Windowed(placement::centered(rect.size, main.visible_bounds())),
            Some(main.id()),
        ),
        None => (WindowBounds::centered(None, rect.size, cx), None),
    }
}

/// Opens a new window with `open` open. Its layout and its place come from the window in front.
/// Deferred: an action of the window in front runs while that window is busy, and its place can
/// be read only after that.
pub fn open_new(open_projects: Vec<ProjectId>, cx: &mut App) {
    cx.defer(move |cx| open_new_now(open_projects, cx));
}

fn open_new_now(open_projects: Vec<ProjectId>, cx: &mut App) {
    let projects = projects(cx);
    let front = front(cx);
    let layout = front.as_ref().map(|w| projects.read(cx).ui(w.key).clone());
    let state = WindowState::new(layout.as_ref(), open_projects);
    let key = projects.update(cx, |p, cx| p.add_window(state, cx));
    let place = front.and_then(|w| {
        w.handle
            .update(cx, |_, window, cx| {
                let display = window.display(cx)?;
                let place = placement::cascade(window.bounds(), display.visible_bounds());
                Some((place, display.id()))
            })
            .ok()
            .flatten()
    });
    let (bounds, display) = match place {
        Some((place, display)) => (WindowBounds::Windowed(place), Some(display)),
        None => (
            WindowBounds::centered(None, placement::default_size(), cx),
            None,
        ),
    };
    open(key, bounds, display, Vec::new(), cx);
}

/// Shows `text` once, as an error with a red cross, in the front window. Deferred: it can come
/// while a window is busy.
pub fn show_notice(text: String, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(w) = front(cx) {
            let _ = w.handle.update(cx, |_, window, cx| {
                window.push_notification(Notification::error(text), cx)
            });
        }
    });
}

/// ⌘`: brings the next RAD window (in the order they opened) to the front.
pub fn next(cx: &mut App) {
    let windows = all(cx);
    let current = cx
        .active_window()
        .and_then(|h| windows.iter().position(|w| w.handle == h));
    let next = current.map_or(0, |i| (i + 1) % windows.len().max(1));
    if let Some(w) = windows.get(next)
        && Some(next) != current
    {
        let _ = w.handle.update(cx, |_, window, _| window.activate_window());
    }
}

/// Adds the folders chosen in window `key`'s folder picker and opens them there, or in the front
/// window when that window closed while the picker was open. A folder that another window has
/// open stays there, and that window comes to the front.
pub fn add_folders(key: WindowKey, roots: Vec<PathBuf>, group: Option<GroupId>, cx: &mut App) {
    let Some(target) = find(key, cx).or_else(|| front(cx)) else {
        return;
    };
    let projects = projects(cx);
    if let Some(other) = projects.update(cx, |p, cx| p.add_projects(target.key, roots, group, cx)) {
        show(other, None, cx);
    }
}

/// Brings window `key` to the front and selects `project` there.
pub fn show(key: WindowKey, project: Option<ProjectId>, cx: &mut App) {
    let Some(w) = find(key, cx) else {
        return;
    };
    let _ = w.handle.update(cx, |_, window, _| window.activate_window());
    if let Some(id) = project {
        projects(cx).update(cx, |p, cx| p.select_project(key, id, cx));
    }
}

/// ⌘Q: saves Browse's unsaved changes, asks once, in the front window, when terminal sessions
/// run in any window, then quits.
/// Deferred for the same reason as `open_new`.
pub fn quit(cx: &mut App) {
    cx.defer(quit_now);
}

fn quit_now(cx: &mut App) {
    // A file that cannot be saved stops the quit; its window comes to the front with a note.
    for w in all(cx) {
        let Some(view) = w.view.upgrade() else {
            continue;
        };
        let saved = w.handle.update(cx, |_, window, cx| {
            let saved = view.update(cx, |v, cx| v.save_files(None, window, cx));
            if !saved {
                window.activate_window();
            }
            saved
        });
        if matches!(saved, Ok(false)) {
            return;
        }
    }
    let running: usize = all(cx)
        .iter()
        .filter_map(|w| w.view.upgrade())
        .map(|v| v.read(cx).running_sessions(cx))
        .sum();
    let front = front(cx).and_then(|w| Some((w.handle, w.view.upgrade()?)));
    match front {
        Some((handle, view)) if running > 0 => {
            let _ = handle.update(cx, |_, window, cx| {
                // A minimized window comes back first, so the question can be seen.
                window.activate_window();
                view.update(cx, |w, cx| w.confirm_quit(running, window, cx))
            });
        }
        _ => cx.quit(),
    }
}

/// Every quit (also Dock → Quit and logout): each window saves its place and Browse state and
/// stops its terminal sessions; then `projects.json` is written once; then the language servers
/// stop.
pub fn on_app_quit(cx: &mut App) {
    let projects = projects(cx);
    let windows = all(cx);
    let front_to_back: Vec<WindowKey> = cx
        .window_stack()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|h| windows.iter().find(|w| w.handle == h).map(|w| w.key))
        .collect();
    projects.update(cx, |p, _| p.order_windows(&front_to_back));
    for w in windows {
        if let Some(view) = w.view.upgrade() {
            let _ = w.handle.update(cx, |_, window, cx| {
                view.update(cx, |v, cx| v.shutdown(window, cx))
            });
        }
    }
    projects.update(cx, |p, _| p.save_now());
    let language = cx.global::<AppLanguage>().0.clone();
    language.update(cx, |l, cx| l.shutdown_all(cx));
    crate::language::kill_all_server_groups();
}
