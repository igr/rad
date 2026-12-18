//! The terminal: gpui-libghostty's Ghostty surface, shown through a gpui-fast native view.
//!
//! gpui-libghostty's own adapter (`bind_gpui!`) puts the surface's view on top of GPUI's view,
//! over every menu and dialog GPUI draws. Here the surface's view sits in a view of RAD's that
//! gpui-fast shows under GPUI's drawing, so menus and dialogs cover the live terminal. The rest
//! follows that adapter (gpui-libghostty, MIT; see `THIRD_PARTY_NOTICES.md`).

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::{Once, OnceLock};

use gpui_kit as gpui;
use gpui_kit::{
    App, AppContext as _, Bounds, ClipboardItem, Context, Entity, EventEmitter, ExternalPaths,
    FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, NativeView, ParentElement as _, Pixels, Render, ScrollDelta,
    ScrollEvent, Styled as _, Subscription, Task, Window, canvas, div,
};
use gpui_libghostty::__private::{
    KeyAction, Modifiers, MouseButton, MouseState, NativeSurface, TerminalThemeState, spawn_surface,
};
use gpui_libghostty::{TerminalColor, TerminalConfiguration, TerminalOptions, TerminalTheme};
use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};
use raw_window_handle::{
    AppKitWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle,
    RawWindowHandle, WindowHandle,
};

/// A GPUI entity backed by Ghostty's native Metal surface.
pub struct Terminal {
    // Dropped before `view` and `holder`: the surface's view is a child of `holder`.
    surface: NativeSurface,
    /// `holder` as gpui-fast shows it.
    view: NativeView,
    /// The view the surface's view fills. gpui-fast gives it the element's bounds.
    holder: Retained<AnyObject>,
    theme: TerminalThemeState,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
    tick_task: Option<Task<()>>,
    visible: bool,
    window_focused: bool,
    /// The modifier keys that Ghostty was last told are down.
    mods: gpui::Modifiers,
    pressed: Pressed,
    _subscriptions: Vec<Subscription>,
}

/// What a terminal tells its panel.
pub enum TerminalEvent {
    /// A Command-click on a path or a `file:` link, as the terminal shows it: maybe relative, maybe
    /// with `:line` after it.
    OpenFile(String),
    /// The terminal got the keyboard focus.
    Focused,
    /// The program set the terminal's title. The folder is the title when the program clears it.
    Title(String),
}

impl EventEmitter<TerminalEvent> for Terminal {}

impl Terminal {
    /// Spawns the configured command and shows its surface in `window`.
    pub fn spawn<T: 'static>(
        options: TerminalOptions,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Result<Entity<Self>, String> {
        let focus_on_spawn = options.focus_on_spawn;
        let background = match &options.configuration {
            TerminalConfiguration::Custom(theme)
            | TerminalConfiguration::UserDefaultWithOverride(theme) => Some(theme.background),
            _ => None,
        };
        // SAFETY: a new view, made on the main thread.
        let holder: Retained<AnyObject> = unsafe { msg_send![class!(NSView), new] };
        let parent = NonNull::from(&*holder).cast::<c_void>();
        // SAFETY: `holder` is a live NSView in no view hierarchy. gpui-fast puts it in the
        // window, so the surface starts in a window, as with gpui-libghostty's adapter.
        let view = unsafe { NativeView::new(parent, window, cx) }
            .map_err(|error| format!("show the terminal: {error}"))?;
        if let Some(color) = background {
            view.set_background(hsla(color), cx);
        }
        // SAFETY: `holder` outlives the surface, which `Terminal` drops first. The surface is
        // used and dropped on the main thread.
        let (surface, theme) =
            unsafe { spawn_surface(options, &Parent(parent), f64::from(window.scale_factor()))? };
        let focus = cx.focus_handle();
        if focus_on_spawn {
            focus.focus(window, cx);
        }
        Ok(cx.new(|cx| {
            let subscriptions = vec![
                cx.on_focus(&focus, window, |terminal: &mut Self, window, cx| {
                    terminal.sync_focus(window);
                    cx.emit(TerminalEvent::Focused);
                }),
                cx.on_blur(&focus, window, |terminal: &mut Self, window, _| {
                    terminal.sync_focus(window)
                }),
                cx.observe_window_activation(window, |terminal: &mut Self, window, _| {
                    terminal.sync_focus(window)
                }),
            ];
            let mut terminal = Self {
                surface,
                view,
                holder,
                theme,
                focus,
                bounds: Bounds::default(),
                tick_task: None,
                visible: true,
                window_focused: false,
                mods: gpui::Modifiers::default(),
                pressed: Pressed::default(),
                _subscriptions: subscriptions,
            };
            terminal.sync_focus(window);
            terminal
        }))
    }

    pub fn is_alive(&self) -> bool {
        self.surface.is_alive()
    }

    /// Applies new colors to the running terminal without restarting its process.
    pub fn update_theme(&mut self, theme: TerminalTheme, cx: &mut App) -> Result<(), String> {
        self.view.set_background(hsla(theme.background), cx);
        self.theme.apply(&mut self.surface, &theme)
    }

    pub fn focus<T>(&mut self, window: &mut Window, cx: &mut Context<T>) {
        self.set_visible(true);
        self.focus.focus(window, cx);
        self.sync_focus(window);
    }

    /// Shows or hides the surface without changing GPUI keyboard focus.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        self.surface.set_visible(visible);
        self.apply_focus();
    }

    fn sync_focus(&mut self, window: &Window) {
        self.window_focused = self.focus.is_focused(window) && window.is_window_active();
        self.apply_focus();
    }

    fn apply_focus(&mut self) {
        let focused = self.visible && self.window_focused;
        // A modifier key let go while the terminal has no focus never reaches it: Ghostty would
        // keep it down, and underline the link under the pointer.
        if !focused {
            self.sync_modifiers(gpui::Modifiers::default());
        }
        self.surface.set_focus(focused);
    }

    /// Tells Ghostty of each modifier key that went down or up, as Ghostty's own app does. Ghostty
    /// looks for the link under the pointer only on a key or a move to another cell, so ⌘ alone
    /// must reach it before a ⌘-click at a still pointer.
    fn sync_modifiers(&mut self, now: gpui::Modifiers) {
        for (down, keycode) in modifier_keys(self.mods, now) {
            let action = if down {
                KeyAction::Press
            } else {
                KeyAction::Release
            };
            self.surface
                .key(action, modifiers(now), Modifiers::empty(), keycode, None, 0);
        }
        self.mods = now;
    }

    fn start_ticking(&mut self, cx: &mut Context<Self>) {
        if self.tick_task.is_some() {
            return;
        }
        self.tick(cx);
        let wakeup = self.surface.wakeup();
        let terminal = cx.entity().downgrade();
        self.tick_task = Some(cx.spawn(async move |_, cx| {
            loop {
                wakeup.wait().await;
                let updated = terminal.update(cx, |terminal, cx| terminal.tick(cx));
                if updated.is_err() {
                    break;
                }
            }
        }));
    }

    /// Ghostty draws its view during the tick; GPUI has nothing to repaint.
    fn tick(&mut self, cx: &mut Context<Self>) {
        self.surface.tick();
        self.service_clipboard(cx);
        if let Some(title) = self.surface.take_title() {
            cx.emit(TerminalEvent::Title(title));
        }
    }

    fn service_clipboard(&mut self, cx: &mut Context<Self>) {
        self.surface.service_clipboard_read(|_| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        });
        while let Some(write) = self.surface.take_clipboard_write() {
            cx.write_to_clipboard(ClipboardItem::new_string(write.text));
        }
    }

    /// Gives the surface the holder's size, once gpui-fast has given the holder `bounds`.
    /// Returns whether it had.
    fn update_frame(&mut self, bounds: Bounds<Pixels>, scale_factor: f64) -> bool {
        super::scale::sync_layer_scale(&self.holder, scale_factor);
        self.bounds = bounds;
        // SAFETY: `holder` is a live NSView; GPUI paints on the main thread.
        let size: Rect = unsafe { msg_send![&*self.holder, bounds] };
        let caught_up = fills([size.width, size.height], bounds.size);
        if caught_up {
            // The shim places the view from the bottom of its parent: at 0 it fills the holder.
            self.surface
                .set_frame(0., 0., size.width, size.height, scale_factor);
        }
        caught_up
    }

    fn key_down(&mut self, event: &KeyDownEvent) {
        self.send_key(
            if event.is_held {
                KeyAction::Repeat
            } else {
                KeyAction::Press
            },
            &event.keystroke,
        );
    }

    fn key_up(&mut self, event: &KeyUpEvent) {
        self.send_key(KeyAction::Release, &event.keystroke);
    }

    fn send_key(&mut self, action: KeyAction, keystroke: &gpui::Keystroke) {
        self.sync_modifiers(keystroke.modifiers);
        self.surface.send_key(
            action,
            &keystroke.key,
            key_text(keystroke.key_char.as_deref()),
            modifiers(keystroke.modifiers),
        );
    }

    fn mouse_position(&mut self, position: gpui::Point<Pixels>, input_modifiers: gpui::Modifiers) {
        self.sync_modifiers(input_modifiers);
        let x = f64::from(f32::from(position.x - self.bounds.origin.x));
        let y = f64::from(f32::from(position.y - self.bounds.origin.y));
        self.surface
            .mouse_position(x, y, modifiers(input_modifiers));
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.sync_focus(window);
        self.mouse_position(event.position, event.modifiers);
        self.pressed.press(event.button);
        self.surface.mouse_button(
            MouseState::Press,
            mouse_button(event.button),
            modifiers(event.modifiers),
        );
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if !self.pressed.release(event.button) {
            return;
        }
        self.mouse_position(event.position, event.modifiers);
        let link = catch_file_link(|| {
            self.surface.mouse_button(
                MouseState::Release,
                mouse_button(event.button),
                modifiers(event.modifiers),
            )
        });
        if let Some(path) = link {
            cx.emit(TerminalEvent::OpenFile(path));
        }
    }

    fn scroll(&mut self, event: &ScrollEvent) {
        self.mouse_position(event.position, event.modifiers);
        let (x, y, precision) = match event.delta {
            ScrollDelta::Pixels(delta) => (
                f64::from(f32::from(delta.x)),
                f64::from(f32::from(delta.y)),
                true,
            ),
            ScrollDelta::Lines(delta) => (f64::from(delta.x), f64::from(delta.y), false),
        };
        self.surface.mouse_scroll(x, y, precision);
    }

    /// Pastes the paths of dropped files into the terminal under the drop, which takes the focus.
    fn paste_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        self.focus.focus(window, cx);
        self.sync_focus(window);
        if let Ok(text) = CString::new(dropped_text(paths)) {
            self.surface.text(&text);
        }
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_focus(window);
        self.start_ticking(cx);
        let terminal = cx.entity().downgrade();
        // Over the native view, which takes the mouse input of what is behind it.
        let mut input = div().absolute().inset_0().on_mouse_move(cx.listener(
            |terminal, event: &MouseMoveEvent, _, _| {
                terminal.mouse_position(event.position, event.modifiers);
            },
        ));
        for button in [
            gpui::MouseButton::Left,
            gpui::MouseButton::Middle,
            gpui::MouseButton::Right,
        ] {
            input = input
                .on_mouse_down(
                    button,
                    cx.listener(|terminal, event, window, cx| {
                        // The native view's element would take the focus otherwise.
                        window.prevent_default();
                        terminal.mouse_down(event, window, cx)
                    }),
                )
                .on_mouse_up(
                    button,
                    cx.listener(|terminal, event, _, cx| terminal.mouse_up(event, cx)),
                )
                .on_mouse_up_out(
                    button,
                    cx.listener(|terminal, event, _, cx| terminal.mouse_up(event, cx)),
                );
        }
        div()
            .key_context(crate::app::TERMINAL_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let scale_factor = f64::from(window.scale_factor());
                        let caught_up = terminal
                            .update(cx, |terminal, _| {
                                terminal.update_frame(bounds, scale_factor)
                            })
                            .unwrap_or(true);
                        if !caught_up {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(self.view.clone())
            .child(
                input
                    .on_scroll(cx.listener(|terminal, event, _, _| terminal.scroll(event)))
                    .on_drop(
                        cx.listener(|terminal, dropped: &ExternalPaths, window, cx| {
                            terminal.paste_paths(dropped.paths(), window, cx)
                        }),
                    ),
            )
            .on_key_down(cx.listener(|terminal, event: &KeyDownEvent, _, cx| {
                terminal.key_down(event);
                // Ghostty changes its own font on these keys. Taken here, they do not go on to
                // the View menu, which would change the code font too.
                if crate::app::is_font_key(&event.keystroke) {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|terminal, event, _, _| terminal.key_up(event)))
            .on_modifiers_changed(cx.listener(
                |terminal, event: &gpui::ModifiersChangedEvent, _, _| {
                    terminal.sync_modifiers(event.modifiers)
                },
            ))
    }
}

/// The signs that Ghostty's app puts a backslash before in the path of a dropped file.
const SHELL_SIGNS: &str = "\\ ()[]{}<>\"'`!#$&;|*?\t";

/// What a drop of `paths` types, as Ghostty's app types it: each path with its signs escaped, and
/// a space between the paths.
fn dropped_text(paths: &[PathBuf]) -> String {
    let words: Vec<String> = paths
        .iter()
        .map(|path| {
            let mut word = String::new();
            for c in path.to_string_lossy().chars() {
                if SHELL_SIGNS.contains(c) {
                    word.push('\\');
                }
                word.push(c);
            }
            word
        })
        .collect();
    words.join(" ")
}

/// The view the surface's view goes into, as the window handle gpui-libghostty takes its parent
/// view from.
struct Parent(NonNull<c_void>);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0));
        // SAFETY: the view outlives the handle, which gpui-libghostty reads at once.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::appkit())
    }
}

/// An `NSRect`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

// SAFETY: the layout and encoding of `CGRect` on 64-bit macOS.
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[
            Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]),
            Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]),
        ],
    );
}

/// Whether gpui-fast has given the holder, `holder` points wide and high, the element's size
/// `bounds`.
fn fills(holder: [f64; 2], bounds: gpui::Size<Pixels>) -> bool {
    (holder[0] - f64::from(f32::from(bounds.width))).abs() < 1.
        && (holder[1] - f64::from(f32::from(bounds.height))).abs() < 1.
}

/// The color the native view shows where it has not caught up with its element: the
/// terminal's background.
fn hsla(color: TerminalColor) -> gpui::Hsla {
    gpui::rgb(u32::from_be_bytes([0, color.r, color.g, color.b])).into()
}

/// The text a key types, without a control character such as Enter's "\n". Ghostty encodes those
/// keys itself, as its own macOS app does, so a shell sees their modifiers, such as Shift+Enter.
fn key_text(key_char: Option<&str>) -> Option<&str> {
    key_char.filter(|text| text.chars().next().is_some_and(|c| !c.is_ascii_control()))
}

fn modifiers(value: gpui::Modifiers) -> Modifiers {
    let mut result = Modifiers::empty();
    if value.shift {
        result.insert(Modifiers::SHIFT);
    }
    if value.control {
        result.insert(Modifiers::CONTROL);
    }
    if value.alt {
        result.insert(Modifiers::ALT);
    }
    if value.platform {
        result.insert(Modifiers::SUPER);
    }
    result
}

/// The key presses and releases (`true` is down) that take Ghostty from the modifier keys `was` to
/// `now`, as the Mac's key codes of the left Shift, Control, Option and Command keys.
fn modifier_keys(was: gpui::Modifiers, now: gpui::Modifiers) -> Vec<(bool, u32)> {
    [
        (was.shift, now.shift, 0x38),
        (was.control, now.control, 0x3B),
        (was.alt, now.alt, 0x3A),
        (was.platform, now.platform, 0x37),
    ]
    .into_iter()
    .filter(|(was, now, _)| was != now)
    .map(|(_, now, keycode)| (now, keycode))
    .collect()
}

fn mouse_button(value: gpui::MouseButton) -> MouseButton {
    match value {
        gpui::MouseButton::Left => MouseButton::Left,
        gpui::MouseButton::Right => MouseButton::Right,
        gpui::MouseButton::Middle => MouseButton::Middle,
        _ => MouseButton::Unknown,
    }
}

type OpenUrl = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> Bool;

thread_local! {
    /// `Some` while a mouse release goes to Ghostty: the file link that Ghostty opened, if any.
    static CAUGHT_LINK: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

/// AppKit's `-[NSWorkspace openURL:]`.
static OPEN_URL: OnceLock<OpenUrl> = OnceLock::new();

/// Runs `click` and returns the file link that Ghostty opened meanwhile; that link does not open in
/// another app. Ghostty opens a Command-clicked link while it handles the mouse release, and the
/// fork's shim opens it with `-[NSWorkspace openURL:]`: a path as a file URL. Other links, and links
/// opened at other times, open as before.
fn catch_file_link(click: impl FnOnce()) -> Option<String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let Some(method) = class!(NSWorkspace).instance_method(sel!(openURL:)) else {
            return;
        };
        // SAFETY: `open_url` takes and returns what `openURL:` does, and gives every link that it
        // does not keep to AppKit's implementation, which is saved first.
        unsafe {
            let _ = OPEN_URL.set(std::mem::transmute::<Imp, OpenUrl>(method.implementation()));
            method.set_implementation(std::mem::transmute::<OpenUrl, Imp>(open_url));
        }
    });
    CAUGHT_LINK.with(|caught| *caught.borrow_mut() = Some(None));
    click();
    CAUGHT_LINK.with(|caught| caught.borrow_mut().take().flatten())
}

/// RAD's `-[NSWorkspace openURL:]`: keeps a file link while a click goes to Ghostty.
unsafe extern "C-unwind" fn open_url(
    workspace: *mut AnyObject,
    sel: Sel,
    url: *mut AnyObject,
) -> Bool {
    let catching = CAUGHT_LINK.with(|caught| caught.borrow().is_some());
    // SAFETY: AppKit gives an `NSURL`.
    if catching && !url.is_null() && unsafe { msg_send![url, isFileURL] } {
        // The path as it was written, also when it is relative.
        // SAFETY: as above.
        let path = unsafe { string(msg_send![url, relativePath]) };
        CAUGHT_LINK.with(|caught| *caught.borrow_mut() = Some(path));
        return Bool::YES;
    }
    match OPEN_URL.get() {
        // SAFETY: AppKit's implementation, with the arguments that it was called with.
        Some(open) => unsafe { open(workspace, sel, url) },
        None => Bool::NO,
    }
}

/// The text of an `NSString`, which can be nil.
unsafe fn string(text: *mut AnyObject) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: `text` is an `NSString`; its UTF-8 lives while the string does.
    let utf8: *const c_char = unsafe { msg_send![text, UTF8String] };
    (!utf8.is_null()).then(|| {
        unsafe { CStr::from_ptr(utf8) }
            .to_string_lossy()
            .into_owned()
    })
}

/// The mouse buttons pressed in a terminal and not released yet.
#[derive(Default)]
struct Pressed(HashSet<gpui::MouseButton>);

impl Pressed {
    fn press(&mut self, button: gpui::MouseButton) {
        self.0.insert(button);
    }

    /// Whether the terminal took the press that this release ends. A drag can end over the other
    /// half of a split tab or out of the terminal; its release goes to the terminal it started in.
    fn release(&mut self, button: gpui::MouseButton) -> bool {
        self.0.remove(&button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;

    /// bash, zsh and (when installed) fish read each escaped path back as one word: the path.
    #[test]
    fn shells_read_a_dropped_path_back_as_the_path() {
        let paths = [
            PathBuf::from("/tmp/a b(1)[2]{3}<4>\"5'6`7!8#9$HOME&;|*?\t\\end"),
            PathBuf::from("/tmp/a-b_c.d@e+f,g~h=i%j^k/čćš ✓.txt"),
        ];
        let text = dropped_text(&paths);
        let expected: Vec<String> = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let home = tempfile::tempdir().unwrap();
        for shell in ["/bin/bash", "/bin/zsh", "/opt/homebrew/bin/fish"] {
            if !Path::new(shell).exists() {
                continue;
            }
            let out = Command::new(shell)
                .arg("-c")
                .arg(format!("printf '%s\\n' {text}"))
                .env_clear()
                .env("HOME", home.path())
                .env("PATH", "/usr/bin:/bin")
                .output()
                .unwrap();
            let printed: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(String::from)
                .collect();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(printed, expected, "{shell}: {stderr}");
        }
    }

    #[test]
    fn dropped_paths_are_escaped_as_ghostty_escapes_them_with_a_space_between() {
        let paths = [
            PathBuf::from("/Users/me/notes.md"),
            PathBuf::from("/Users/me/My File (1).txt"),
            PathBuf::from("/tmp/it's $5\\x"),
        ];
        assert_eq!(
            dropped_text(&paths),
            r"/Users/me/notes.md /Users/me/My\ File\ \(1\).txt /tmp/it\'s\ \$5\\x"
        );
    }

    #[test]
    fn a_release_goes_to_the_terminal_that_took_the_press() {
        let (mut first, mut second) = (Pressed::default(), Pressed::default());
        first.press(gpui::MouseButton::Left);
        // The drag ends with the pointer over the second half.
        assert!(!second.release(gpui::MouseButton::Left));
        assert!(first.release(gpui::MouseButton::Left));
    }

    #[test]
    fn a_press_gets_one_release() {
        let mut pressed = Pressed::default();
        pressed.press(gpui::MouseButton::Left);
        pressed.press(gpui::MouseButton::Right);
        assert!(pressed.release(gpui::MouseButton::Left));
        assert!(!pressed.release(gpui::MouseButton::Left));
        assert!(pressed.release(gpui::MouseButton::Right));
    }

    #[test]
    fn the_surface_takes_the_holders_size_only_once_the_holder_has_the_elements() {
        let bounds = gpui::size(gpui::px(800.), gpui::px(600.));
        // A new holder has no size yet; sizing the surface to it would resize the shell to 0.
        assert!(!fills([0., 0.], bounds));
        // The holder still has the size from before a resize.
        assert!(!fills([800., 500.], bounds));
        assert!(fills([800., 600.], bounds));
        // gpui-fast rounds frames to device pixels.
        assert!(fills([800.5, 599.5], bounds));
    }

    #[test]
    fn a_modifier_pressed_or_released_alone_reaches_ghostty_as_its_key() {
        let none = gpui::Modifiers::default();
        let command = gpui::Modifiers {
            platform: true,
            ..none
        };
        let shift_command = gpui::Modifiers {
            shift: true,
            ..command
        };
        let control_option = gpui::Modifiers {
            control: true,
            alt: true,
            ..none
        };
        // The Mac's key codes of the left Shift, Control, Option and Command keys.
        assert_eq!(modifier_keys(none, command), [(true, 0x37)]);
        assert_eq!(modifier_keys(command, none), [(false, 0x37)]);
        assert_eq!(modifier_keys(command, shift_command), [(true, 0x38)]);
        assert_eq!(
            modifier_keys(shift_command, control_option),
            [(false, 0x38), (true, 0x3B), (true, 0x3A), (false, 0x37)]
        );
        assert!(modifier_keys(command, command).is_empty());
    }

    #[test]
    fn enter_and_tab_reach_ghostty_as_keys_not_as_text() {
        // GPUI gives Enter the text "\n". As text, Ghostty takes the Shift of Shift+Enter as used up.
        assert_eq!(key_text(Some("\n")), None);
        assert_eq!(key_text(Some("\t")), None);
        assert_eq!(key_text(Some("")), None);
        assert_eq!(key_text(None), None);
        assert_eq!(key_text(Some("a")), Some("a"));
        assert_eq!(key_text(Some(" ")), Some(" "));
        assert_eq!(key_text(Some("š")), Some("š"));
    }

    #[test]
    fn a_file_link_that_ghostty_opens_during_a_click_comes_back_to_rad() {
        // The fork's shim opens a Command-clicked link with -[NSWorkspace openURL:]; a path becomes
        // a file URL. The paths do not exist, so nothing opens if a link gets through.
        let open = |path: &str| -> bool {
            let path = std::ffi::CString::new(path).unwrap();
            unsafe {
                let text: *mut AnyObject =
                    msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
                let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: text];
                let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
                msg_send![workspace, openURL: url]
            }
        };
        let relative = catch_file_link(|| assert!(open("rad-missing/a.rs:3")));
        assert_eq!(relative.as_deref(), Some("rad-missing/a.rs:3"));
        let absolute = catch_file_link(|| assert!(open("/rad-missing/a.rs")));
        assert_eq!(absolute.as_deref(), Some("/rad-missing/a.rs"));
        assert_eq!(catch_file_link(|| {}), None);
    }
}
