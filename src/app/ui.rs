//! The parts every view draws the same way: bars, lines, titles, buttons, tabs and list rows.
//! Their sizes and colors are set here, and nowhere else.

use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::config::RowColors;

/// The height of a top row and a tab bar: an extra small button (20 px), 4 px above and below
/// it, and the bottom border.
pub const TOP_ROW_HEIGHT: f32 = 29.;

/// The gap above the tabs of a tab bar, so that they do not touch the row above it.
const TAB_GAP: f32 = 3.;

/// The height of a tab: the tab bar without the gap and its bottom border.
const TAB_HEIGHT: f32 = TOP_ROW_HEIGHT - TAB_GAP - 1.;

/// The height of a header line: an extra small button, 2 px above and below it, and the bottom
/// border.
pub const HEADER_LINE_HEIGHT: f32 = 25.;

/// The height of a bottom bar: a small button (24 px), 4 px above and below it, and the top
/// border.
pub const BOTTOM_BAR_HEIGHT: f32 = 33.;

/// The height of a panel title: an extra small button and 4 px above and below it.
pub const PANEL_TITLE_HEIGHT: f32 = 28.;

/// The height of a list row: a line of small text (20 px) and 2 px above and below it.
pub const LIST_ROW_HEIGHT: f32 = 24.;

/// The height of a row of two lines: small text, extra small text (16 px), and 4 px above and
/// below them.
pub const TWO_LINE_ROW_HEIGHT: f32 = 44.;

/// How far a tree row moves right for each level.
pub const INDENT: f32 = 14.;

/// The row of buttons at the top of Browse, Review and Terminal.
pub fn top_row(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(TOP_ROW_HEIGHT))
        .px_2()
        .gap_2()
        .border_b_1()
        .border_color(cx.theme().border)
}

/// A row of tabs: Browse's files and Terminal's sessions. Its color shows in the gap above the
/// tabs.
pub fn tab_bar(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(TOP_ROW_HEIGHT))
        .pt(px(TAB_GAP))
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().tab_bar)
}

/// A tab of a tab bar.
pub fn tab(id: impl Into<ElementId>, active: bool, cx: &App) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(TAB_HEIGHT))
        .gap_1()
        .pl_3()
        .pr_1()
        .border_r_1()
        .border_color(cx.theme().border)
        .when(active, |d| d.bg(cx.theme().tab_active))
        .cursor_pointer()
}

/// The box that follows the mouse while a tab or a project row is dragged, with its name.
pub fn drag_preview(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_2()
        .py_0p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .text_sm()
        .child(text.into())
}

/// The mark on what a dragged tab is over: the drop target's background and a 2 px line on the
/// side where the tab will land, the left side for `Less` and the right side for `Greater`.
/// `Equal` gives no mark, as a drop there changes nothing.
pub fn drop_mark(style: StyleRefinement, side: std::cmp::Ordering, cx: &App) -> StyleRefinement {
    use std::cmp::Ordering;
    let style = match side {
        Ordering::Less => style.border_l_2().border_r_0(),
        Ordering::Greater => style.border_r_2(),
        Ordering::Equal => return style,
    };
    style
        .bg(cx.theme().drop_target)
        .border_color(cx.theme().drag_border)
}

/// The name on a tab: grey while the tab is not active. Each call gets its own label id.
#[track_caller]
pub fn tab_label(text: impl Into<SharedString>, active: bool, cx: &App) -> Label {
    Label::new(text)
        .text_sm()
        .when(!active, |l| l.text_color(cx.theme().muted_foreground))
}

/// The line above Browse's editor, Review's diff, Review's Tree and each terminal. Its text is
/// extra small.
pub fn header_line(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(HEADER_LINE_HEIGHT))
        .px_2()
        .gap_2()
        .border_b_1()
        .border_color(cx.theme().border)
}

/// A bottom bar: the Projects bar's, Browse's and Review's.
pub fn bottom_bar(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(BOTTOM_BAR_HEIGHT))
        .px_1()
        .gap_1()
        .border_t_1()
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

/// The title of a panel, in upper case: PROJECTS, OUTLINE, FIND IN PROJECT, REFERENCES. Its
/// buttons go after it, on the right.
pub fn panel_title(title: &str, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .h(px(PANEL_TITLE_HEIGHT))
        .px_2()
        .gap_1()
        .child(
            Label::new(title.to_uppercase())
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .flex_1()
                .truncate(),
        )
}

/// A side panel on the theme's panel color: Browse's files and outline, Review's list and Tree.
pub fn side_panel(cx: &App) -> Div {
    v_flex()
        .size_full()
        .bg(crate::config::colors(cx).panel_background)
}

/// A button of a bottom bar.
pub fn bar_button(id: impl Into<ElementId>) -> Button {
    Button::new(id).small().ghost()
}

/// A button of a top row, a header line, a panel title, a tab or a list row.
pub fn line_button(id: impl Into<ElementId>) -> Button {
    Button::new(id).xsmall().ghost()
}

/// A line button that turns something on and off: primary while it is `on`.
pub fn toggle_button(id: impl Into<ElementId>, on: bool) -> Button {
    line_button(id).when(on, |b| b.primary())
}

/// The × that closes a tab, a panel or a row.
pub fn close_button(id: impl Into<ElementId>) -> Button {
    line_button(id).icon(IconName::Close)
}

/// A line of a list that is not a place to click: a heading or a note.
pub fn list_line(id: impl Into<ElementId>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .w_full()
        .h(px(LIST_ROW_HEIGHT))
        .px_2()
        .gap_1()
}

/// A row of a list: one line, with the list's selection and hover colors. A selected row also
/// has a border; the other rows keep room for it, so a selected row's content does not move.
pub fn list_row(
    id: impl Into<ElementId>,
    selected: bool,
    colors: RowColors,
    cx: &App,
) -> Stateful<Div> {
    let border = if selected {
        colors.selected_border
    } else {
        transparent_black()
    };
    selectable(
        list_line(id)
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(border),
        selected,
        colors,
    )
}

/// A row of a list with two lines of text.
pub fn two_line_row(
    id: impl Into<ElementId>,
    selected: bool,
    colors: RowColors,
    cx: &App,
) -> Stateful<Div> {
    list_row(id, selected, colors, cx).h(px(TWO_LINE_ROW_HEIGHT))
}

/// Draws `row` in the selection's color while it is `selected`, and in the hover color while the
/// mouse is over it.
pub fn selectable<E: Styled + InteractiveElement>(row: E, selected: bool, colors: RowColors) -> E {
    if selected {
        row.bg(colors.selected)
    } else {
        row.hover(|d| d.bg(colors.hover))
    }
}

/// The left padding of a tree row at `depth`: the row's own padding, then [`INDENT`] a level.
pub fn indent(depth: usize) -> Pixels {
    px(8. + INDENT * depth as f32)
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

/// The width of a [`bar_button`] with an icon and `label`, as the kit draws it: an icon button is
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
    use super::{fit_labels, scroll_to_shown};
    use gpui_kit::px;

    #[test]
    fn every_label_helper_gives_the_label_the_id_of_its_caller() {
        // `Label::new` takes its element id from where it is called. A helper that makes the
        // label must pass on its own caller, or all labels of one tab get one id: GPUI's debug
        // builds panic on that while an accessibility client is connected.
        let lines: Vec<&str> = include_str!("ui.rs").lines().collect();
        let missing: Vec<&str> = (1..lines.len())
            .filter(|&i| lines[i].starts_with("pub fn ") && lines[i].contains("-> Label "))
            .filter(|&i| lines[i - 1] != "#[track_caller]")
            .map(|i| lines[i])
            .collect();
        assert!(missing.is_empty(), "add #[track_caller]: {missing:#?}");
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
