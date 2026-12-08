//! Layout the views share: the bottom bars, the header lines, and side panel widths in a narrow
//! window.
//!
//! Side panels (the Projects bar, Browse's files and outline, Review's list and Tree) keep the
//! width the user gave them. In a window too narrow for that, they give up width, so the middle
//! panel (the editor, the diff) keeps [`CENTER_MIN`] px. The saved widths do not change, so the
//! panels get them back when the window grows.

use std::ops::Range;

use gpui_kit::component::resizable::ResizableState;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    App, AppContext as _, Div, Entity, Pixels, SharedString, Styled as _, TextRun, Window, div,
    font, px,
};

/// The height of every bottom bar: a small button (24 px), 4 px above and below it, and the
/// top border.
pub const BOTTOM_BAR_HEIGHT: f32 = 33.;

/// A bottom bar: the Projects bar's, Browse's and Review's all have [`BOTTOM_BAR_HEIGHT`].
pub fn bottom_bar(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(BOTTOM_BAR_HEIGHT))
        .px_1()
        .gap_1()
        .items_center()
        .border_t_1()
        .border_color(cx.theme().border)
}

/// The height of every header line: an extra small button (20 px), 2 px above and below it, and
/// the bottom border.
pub const HEADER_LINE_HEIGHT: f32 = 25.;

/// The line above Browse's editor, Review's diff and each terminal: all have
/// [`HEADER_LINE_HEIGHT`], and their text is extra small.
pub fn header_line(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(HEADER_LINE_HEIGHT))
        .px_2()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(cx.theme().border)
}

/// A thin vertical line between groups in a bottom bar: 1 px wide, with `mx_1` on each side.
pub fn bar_divider(cx: &App) -> Div {
    div()
        .flex_none()
        .mx_1()
        .w(px(1.))
        .h(px(16.))
        .bg(cx.theme().border)
}

/// Which buttons of a bar show their labels in `room` px. `buttons` gives each button's width
/// without its label and with it; `order` lists the buttons in the order they give up their
/// labels while the bar is too narrow.
pub fn fit_labels(room: f32, buttons: &[(f32, f32)], order: &[usize]) -> Vec<bool> {
    let mut shown = vec![true; buttons.len()];
    let mut used = buttons.iter().map(|b| b.1).sum::<f32>();
    for &i in order {
        if used <= room {
            break;
        }
        shown[i] = false;
        used -= buttons[i].1 - buttons[i].0;
    }
    shown
}

/// The width of a small button with an icon and `label`, as the kit draws it: an icon button is
/// 1.5 rem square; a label adds the padding, a gap and its text.
pub fn small_button_width(label: Option<&str>, window: &Window, cx: &App) -> f32 {
    let theme = cx.theme();
    let rem = f32::from(theme.font_size);
    let Some(text) = label else {
        return 1.5 * rem;
    };
    let run = TextRun {
        len: text.len(),
        font: font(theme.font_family.clone()),
        color: theme.foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(0.875 * rem),
        &[run],
        None,
    );
    // px_2 on each side, a size_3p5 icon and gap_1, then the text in text_sm.
    (0.5 + 0.875 + 0.25 + 0.5) * rem + f32::from(line.width)
}

/// The width the middle panel keeps while side panels give up theirs.
pub const CENTER_MIN: f32 = 240.;
/// The narrowest a side panel of a view gets in a narrow window.
pub const SIDE_MIN: f32 = 160.;
/// The width range of the Projects bar.
pub const PROJECTS_BAR: Range<f32> = 160.0..420.0;

/// The widest the Projects bar may be in a window `window` px wide: it leaves room for a view
/// with two side panels at [`SIDE_MIN`] and the middle panel.
pub fn projects_bar_max(window: f32) -> f32 {
    (window - CENTER_MIN - 2. * SIDE_MIN).clamp(PROJECTS_BAR.start, PROJECTS_BAR.end)
}

/// The width the views share: the window minus the Projects bar, when it shows.
pub fn view_width(window: f32, bar_visible: bool, bar_saved: f32) -> f32 {
    if !bar_visible {
        return window;
    }
    window - bar_saved.clamp(PROJECTS_BAR.start, projects_bar_max(window))
}

/// How to draw a side panel: its width now, and the widest a drag may make it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub width: f32,
    pub max: f32,
}

impl Fit {
    /// The size range for the panel: its own range, narrowed so the panel is `width` wide now
    /// and a drag cannot make it wider than `max`.
    pub fn range(self, own: Range<f32>) -> Range<Pixels> {
        px(own.start.min(self.width))..px(own.end.min(self.max))
    }
}

/// Fits side panels, each given as (saved width, minimum), into `available` px that they share
/// with the middle panel. They keep their saved widths while the middle panel still gets
/// [`CENTER_MIN`]. Otherwise they give up width in proportion to their size, but none gets
/// narrower than its minimum (or its saved width, when that is less).
pub fn fit_sides(available: f32, sides: &[(f32, f32)]) -> Vec<Fit> {
    let room = (available - CENTER_MIN).max(0.);
    let saved = sides.iter().map(|s| s.0).collect::<Vec<_>>();
    let floor = sides.iter().map(|&(s, min)| min.min(s)).collect::<Vec<_>>();
    let mut widths = saved.clone();
    if saved.iter().sum::<f32>() > room {
        // Shrink in proportion; a panel that would go below its floor stays at the floor, and
        // the others share what is left.
        let mut at_floor = vec![false; sides.len()];
        loop {
            let floors = (0..sides.len())
                .filter(|&i| at_floor[i])
                .map(|i| floor[i])
                .sum::<f32>();
            let free = (0..sides.len())
                .filter(|&i| !at_floor[i])
                .map(|i| saved[i])
                .sum::<f32>();
            let scale = if free > 0. {
                ((room - floors) / free).max(0.)
            } else {
                0.
            };
            let mut more = false;
            for i in 0..sides.len() {
                if !at_floor[i] && saved[i] * scale < floor[i] {
                    at_floor[i] = true;
                    more = true;
                }
            }
            if !more {
                for i in 0..sides.len() {
                    widths[i] = if at_floor[i] {
                        floor[i]
                    } else {
                        saved[i] * scale
                    };
                }
                break;
            }
        }
    }
    let used = widths.iter().sum::<f32>();
    widths
        .iter()
        .map(|&width| Fit {
            width,
            max: width.max(room - (used - width)),
        })
        .collect()
}

/// The state of a resizable group whose side panels are fitted. It starts again whenever the
/// fitted widths change: the kit keeps the width it first measured for a panel, and that width
/// must not outlive the narrow window it was fitted to.
#[derive(Default)]
pub struct FittedLayout {
    state: Option<Entity<ResizableState>>,
    widths: Vec<f32>,
}

impl FittedLayout {
    pub fn state(&mut self, fits: &[Fit], cx: &mut App) -> Entity<ResizableState> {
        let widths = fits.iter().map(|f| f.width.round()).collect::<Vec<_>>();
        if self.state.is_none() || widths != self.widths {
            self.widths = widths;
            self.state = Some(cx.new(|_| ResizableState::default()));
        }
        self.state.clone().expect("set above")
    }
}

/// Whether a row of tabs scrolls to its shown tab `shown`: once each time another tab shows, and
/// once more when the window's `width` changes, so the shown tab stays in view. Otherwise a scroll
/// of the row by hand stays. `last`: the tab and the width of the last scroll.
pub fn scroll_to_shown<K: PartialEq>(
    last: &mut Option<(K, Pixels)>,
    shown: K,
    width: Pixels,
) -> bool {
    let next = (shown, width);
    if last.as_ref() == Some(&next) {
        return false;
    }
    *last = Some(next);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(fits: &[Fit]) -> Vec<f32> {
        fits.iter().map(|f| (f.width * 10.).round() / 10.).collect()
    }

    fn maxes(fits: &[Fit]) -> Vec<f32> {
        fits.iter().map(|f| (f.max * 10.).round() / 10.).collect()
    }

    #[test]
    fn side_panels_keep_their_widths_while_the_middle_panel_has_room() {
        // A 1280 px window with a 220 px Projects bar: Review's list and Tree.
        let fits = fit_sides(1060., &[(320., 160.), (360., 160.)]);
        assert_eq!(widths(&fits), [320., 360.]);
        // A drag may widen one until the middle panel is down to CENTER_MIN.
        assert_eq!(maxes(&fits), [460., 500.]);
    }

    #[test]
    fn in_a_narrow_window_side_panels_give_up_width_for_the_middle_panel() {
        // A 720 px window with a 220 px bar: the list gives up 60 px, so the diff keeps 240.
        let fits = fit_sides(500., &[(320., 160.)]);
        assert_eq!(widths(&fits), [260.]);
        assert_eq!(maxes(&fits), [260.]);
        // Browse's files and outline give up width in proportion to their size.
        let fits = fit_sides(560., &[(260., 160.), (240., 140.)]);
        assert_eq!(widths(&fits), [166.4, 153.6]);
        let used = fits.iter().map(|f| f.width).sum::<f32>();
        assert!((used + CENTER_MIN - 560.).abs() < 0.01, "{used}");
    }

    #[test]
    fn no_side_panel_gets_narrower_than_its_minimum() {
        // A 720 px window with a 160 px bar: Review with the Tree open.
        let fits = fit_sides(560., &[(320., 160.), (360., 160.)]);
        assert_eq!(widths(&fits), [160., 160.]);
        assert_eq!(maxes(&fits), [160., 160.]);
        // Too narrow even for the minimums: the middle panel gets what is left.
        let fits = fit_sides(400., &[(320., 160.), (360., 160.)]);
        assert_eq!(widths(&fits), [160., 160.]);
        assert_eq!(maxes(&fits), [160., 160.]);
        // A panel the user made narrower than the minimum keeps its own width.
        assert_eq!(widths(&fit_sides(300., &[(150., 160.)])), [150.]);
    }

    #[test]
    fn the_projects_bar_leaves_room_for_two_side_panels_and_the_middle_panel() {
        assert_eq!(projects_bar_max(1280.), 420.);
        assert_eq!(projects_bar_max(800.), 240.);
        assert_eq!(projects_bar_max(720.), 160.);
        assert_eq!(view_width(720., true, 220.), 560.);
        assert_eq!(view_width(720., false, 220.), 720.);
        assert_eq!(view_width(1280., true, 300.), 980.);
        assert_eq!(view_width(1280., true, 100.), 1120.);
    }

    #[test]
    fn a_narrow_bar_drops_labels_in_order_until_its_buttons_fit() {
        // Each button's width without its label and with it. The second drops its label first,
        // then the first, then the third; an absent button is (0, 0).
        let buttons = [(24., 80.), (24., 100.), (0., 0.), (24., 60.)];
        let order = [1, 2, 0, 3];
        assert_eq!(fit_labels(240., &buttons, &order), [true, true, true, true]);
        assert_eq!(
            fit_labels(239., &buttons, &order),
            [true, false, true, true]
        );
        assert_eq!(
            fit_labels(163., &buttons, &order),
            [false, false, false, true]
        );
        assert_eq!(fit_labels(100., &buttons, &order), [false; 4]);
    }

    #[test]
    fn a_fit_narrows_the_range_of_the_panel() {
        let narrow = Fit {
            width: 160.,
            max: 160.,
        };
        assert_eq!(narrow.range(220.0..700.0), px(160.)..px(160.));
        let wide = Fit {
            width: 320.,
            max: 460.,
        };
        assert_eq!(wide.range(220.0..700.0), px(220.)..px(460.));
    }

    #[test]
    fn a_tab_row_scrolls_once_each_time_another_tab_shows() {
        let mut last = None;
        let wide = px(800.);
        assert!(scroll_to_shown(&mut last, 1, wide));
        // Later frames leave a scroll of the row by hand alone.
        assert!(!scroll_to_shown(&mut last, 1, wide));
        assert!(scroll_to_shown(&mut last, 2, wide));
        assert!(scroll_to_shown(&mut last, 1, wide));
        // A narrower window: the shown tab comes into view again, once.
        assert!(scroll_to_shown(&mut last, 1, px(600.)));
        assert!(!scroll_to_shown(&mut last, 1, px(600.)));
    }
}
