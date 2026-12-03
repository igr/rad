//! The command palette: Shift tapped twice lists the menu commands the focused view takes.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use futures::StreamExt as _;
use gpui_kit::component::{
    WindowExt as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex,
    kbd::Kbd,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// The NSEvent types the palette watches: a mouse button or a key going down (1, 3, 25 and 10),
/// and a change of the modifier keys (12).
const WATCHED_EVENTS: u64 = (1 << 1) | (1 << 3) | (1 << 25) | (1 << 10) | (1 << 12);
const FLAGS_CHANGED: usize = 12;

/// Opens the palette on Shift tapped twice. It watches the events of the whole app, because the
/// keys a terminal takes never reach GPUI.
pub fn watch_double_shift(cx: &mut App) {
    let (tapped, mut taps_done) = futures::channel::mpsc::unbounded();
    let taps = RefCell::new(ShiftTaps::default());
    let handler = RcBlock::new(move |event: NonNull<AnyObject>| -> *mut AnyObject {
        let event = event.as_ptr();
        // SAFETY: the monitor gets a live NSEvent; both reads return plain numbers.
        let (kind, flags): (usize, usize) =
            unsafe { (msg_send![event, type], msg_send![event, modifierFlags]) };
        let mut taps = taps.borrow_mut();
        if kind != FLAGS_CHANGED {
            taps.key();
        } else if taps.modifiers(held(flags), Instant::now()) {
            let _ = tapped.unbounded_send(());
        }
        event
    });
    // SAFETY: the arguments match `addLocalMonitorForEventsMatchingMask:handler:`. The monitor
    // stays for the life of the app.
    let monitor: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            class!(NSEvent),
            addLocalMonitorForEventsMatchingMask: WATCHED_EVENTS,
            handler: &*handler
        ]
    };
    std::mem::forget(monitor);
    cx.spawn(async move |cx: &mut AsyncApp| {
        while taps_done.next().await.is_some() {
            cx.update(open);
        }
    })
    .detach();
}

/// The modifier keys in NSEvent's `modifierFlags`.
fn held(flags: usize) -> Held {
    const SHIFT: usize = 1 << 17;
    const CONTROL_OPTION_COMMAND: usize = (1 << 18) | (1 << 19) | (1 << 20);
    if flags & CONTROL_OPTION_COMMAND != 0 {
        Held::Other
    } else if flags & SHIFT != 0 {
        Held::Shift
    } else {
        Held::Nothing
    }
}

/// Opens the palette in the active RAD window, unless a dialog is open there. It lists the menu
/// commands that the menu bar enables for the focused view, with their keys in that view.
fn open(cx: &mut App) {
    let Some(front) = super::windows::active(cx) else {
        return;
    };
    let groups = commands(super::menus(cx), |action| cx.is_action_available(action));
    let _ = front.handle.update(cx, |_, window, cx| {
        if window.has_active_dialog(cx) {
            return;
        }
        let focused = window.focused(cx);
        let entries: Vec<CommandGroup> = groups
            .iter()
            .map(|(menu, commands)| {
                CommandGroup::new()
                    .label(menu.clone())
                    .items(commands.iter().map(|command| {
                        let key = focused.as_ref().and_then(|f| {
                            Kbd::binding_for_action_in(command.action.as_ref(), f, window)
                        });
                        let label = command.label.clone();
                        CommandItem::new()
                            .label(label.clone())
                            .checked(command.checked)
                            .child(move |_, _| {
                                h_flex()
                                    .flex_1()
                                    .gap_2()
                                    .child(label.clone())
                                    .when_some(key.clone(), |row, key| row.child(key.ml_auto()))
                            })
                    }))
            })
            .collect();
        let actions: Rc<Vec<Vec<Box<dyn Action>>>> = Rc::new(
            groups
                .into_iter()
                .map(|(_, commands)| commands.into_iter().map(|c| c.action).collect())
                .collect(),
        );
        let state = cx.new(|cx| CommandState::new(window, cx));
        let palette = state.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let actions = actions.clone();
            let command = entries
                .iter()
                .cloned()
                .fold(Command::new(&palette), Command::group)
                .bordered(false)
                .placeholder("Type a command")
                .max_h(px(420.))
                .on_confirm(move |ix, window, cx| {
                    let Some(action) = actions.get(ix.section).and_then(|a| a.get(ix.row)) else {
                        return;
                    };
                    let action = action.boxed_clone();
                    // Closing gives focus back to the view, which then takes the command.
                    window.close_dialog(cx);
                    window.dispatch_action(action, cx);
                });
            dialog.title("Command Palette").w(px(560.)).child(command)
        });
        state.update(cx, |s, cx| s.focus(window, cx));
    });
}

/// A menu command, named as in its menu, after its submenu's name.
struct MenuCommand {
    label: SharedString,
    action: Box<dyn Action>,
    checked: bool,
}

/// Each menu's commands that `available` takes, in menu bar order; a menu with none is left out.
fn commands(
    menus: Vec<Menu>,
    mut available: impl FnMut(&dyn Action) -> bool,
) -> Vec<(SharedString, Vec<MenuCommand>)> {
    fn add(
        items: Vec<MenuItem>,
        submenu: Option<&str>,
        available: &mut dyn FnMut(&dyn Action) -> bool,
        to: &mut Vec<MenuCommand>,
    ) {
        for item in items {
            match item {
                MenuItem::Action {
                    name,
                    action,
                    checked,
                    ..
                } => {
                    if available(action.as_ref()) {
                        let label = match submenu {
                            Some(submenu) => format!("{submenu} › {name}").into(),
                            None => name,
                        };
                        to.push(MenuCommand {
                            label,
                            action,
                            checked,
                        });
                    }
                }
                MenuItem::Submenu(menu) => add(menu.items, Some(&menu.name), available, to),
                MenuItem::Separator | MenuItem::SystemMenu(_) => {}
            }
        }
    }
    menus
        .into_iter()
        .filter_map(|menu| {
            let mut commands = Vec::new();
            add(menu.items, None, &mut available, &mut commands);
            (!commands.is_empty()).then_some((menu.name, commands))
        })
        .collect()
}

/// Both taps of Shift fit in this time, from the first press to the second release.
const DOUBLE_TAP: Duration = Duration::from_millis(500);

/// What the modifier keys hold after a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Held {
    #[default]
    Nothing,
    Shift,
    /// Any other modifier, with or without Shift.
    Other,
}

/// Spots Shift tapped twice: pressed and released alone, two times.
#[derive(Default)]
struct ShiftTaps {
    held: Held,
    /// Shift is down, and no key went down with it.
    clean: bool,
    /// When the first tap started.
    first: Option<Instant>,
    taps: u8,
}

impl ShiftTaps {
    /// The modifier keys changed. True when this completes the second tap.
    fn modifiers(&mut self, held: Held, now: Instant) -> bool {
        match (std::mem::replace(&mut self.held, held), held) {
            (Held::Nothing, Held::Shift) => {
                if self.first.is_none_or(|first| now - first > DOUBLE_TAP) {
                    self.first = Some(now);
                    self.taps = 0;
                }
                self.clean = true;
                false
            }
            (Held::Shift, Held::Nothing) if self.clean => {
                self.clean = false;
                self.taps += 1;
                let quick = self.first.is_some_and(|first| now - first <= DOUBLE_TAP);
                let done = quick && self.taps == 2;
                if done || !quick {
                    self.key();
                }
                done
            }
            _ => {
                self.key();
                false
            }
        }
    }

    /// A key or a mouse button went down, so the taps so far do not count.
    fn key(&mut self) {
        self.clean = false;
        self.first = None;
        self.taps = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, ShiftTaps, commands, held};
    use crate::app::{CloseTab, Minimize, SaveFile, SetTheme};
    use gpui_kit::{Menu, MenuItem, SystemMenuType};
    use std::time::{Duration, Instant};

    #[test]
    fn the_palette_lists_the_menu_commands_the_view_takes() {
        let menus = vec![
            Menu::new("File").items([
                MenuItem::action("Save", SaveFile),
                MenuItem::separator(),
                MenuItem::action("Close Tab", CloseTab),
            ]),
            Menu::new("View").items([
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::submenu(
                    Menu::new("Theme").items([MenuItem::action(
                        "Dark",
                        SetTheme {
                            name: "Dark".into(),
                        },
                    )
                    .checked(true)]),
                ),
            ]),
            Menu::new("Window").items([MenuItem::action("Minimize", Minimize)]),
        ];
        let groups = commands(menus, |action| !action.as_any().is::<Minimize>());
        let listed: Vec<_> = groups
            .iter()
            .map(|(menu, items)| {
                let items: Vec<_> = items
                    .iter()
                    .map(|c| (c.label.as_ref(), c.checked))
                    .collect();
                (menu.as_ref(), items)
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("File", vec![("Save", false), ("Close Tab", false)]),
                ("View", vec![("Theme › Dark", true)]),
            ]
        );
        assert!(groups[0].1[1].action.partial_eq(&CloseTab));
    }

    enum Step {
        Press(u64),
        Release(u64),
        WithCommand(u64),
        Key,
    }
    use Step::*;

    /// Runs the steps (times in milliseconds) and gives the times at which the palette opened.
    fn opened(steps: &[Step]) -> Vec<u64> {
        let start = Instant::now();
        let mut taps = ShiftTaps::default();
        let mut opened = Vec::new();
        for step in steps {
            let (held, ms) = match *step {
                Press(ms) => (Held::Shift, ms),
                Release(ms) => (Held::Nothing, ms),
                WithCommand(ms) => (Held::Other, ms),
                Key => {
                    taps.key();
                    continue;
                }
            };
            if taps.modifiers(held, start + Duration::from_millis(ms)) {
                opened.push(ms);
            }
        }
        opened
    }

    #[test]
    fn two_quick_shift_taps_open_the_palette() {
        let two = [Press(0), Release(80), Press(180), Release(260)];
        assert_eq!(opened(&two), [260]);
        // A third tap starts a new pair.
        let three = [
            Press(0),
            Release(80),
            Press(180),
            Release(260),
            Press(340),
            Release(420),
        ];
        assert_eq!(opened(&three), [260]);
    }

    #[test]
    fn slow_shift_taps_do_not_open_it() {
        assert!(opened(&[Press(0), Release(100), Press(450), Release(600)]).is_empty());
        // After a long first press, the next two quick taps count.
        let late = [
            Press(0),
            Release(700),
            Press(800),
            Release(850),
            Press(950),
            Release(1000),
        ];
        assert_eq!(opened(&late), [1000]);
    }

    #[test]
    fn shift_with_a_key_does_not_count() {
        // Two capital letters, typed fast.
        let capitals = [Press(0), Key, Release(80), Press(150), Key, Release(220)];
        assert!(opened(&capitals).is_empty());
        assert!(opened(&[Press(0), Release(60), Key, Press(150), Release(220)]).is_empty());
        assert!(opened(&[Press(0), Release(60), Press(150), Key, Release(220)]).is_empty());
    }

    #[test]
    fn the_modifier_flags_of_macos_tell_what_is_held() {
        let (caps_lock, shift, control, command) = (1 << 16, 1 << 17, 1 << 18, 1 << 20);
        assert_eq!(held(0), Held::Nothing);
        assert_eq!(held(caps_lock), Held::Nothing);
        assert_eq!(held(shift), Held::Shift);
        assert_eq!(held(shift | caps_lock), Held::Shift);
        assert_eq!(held(shift | command), Held::Other);
        assert_eq!(held(control), Held::Other);
    }

    #[test]
    fn shift_with_another_modifier_does_not_count() {
        // ⇧⌘ released Command first, then Shift; one tap after it is not a pair.
        let chord = [
            Press(0),
            WithCommand(50),
            Press(100),
            Release(150),
            Press(200),
            Release(260),
        ];
        assert!(opened(&chord).is_empty());
    }
}
