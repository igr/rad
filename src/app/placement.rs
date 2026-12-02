//! Where windows open. All bounds are in one display's coordinates (origin at its top-left), as
//! `Window::bounds` and `PlatformDisplay::visible_bounds` give them.

use gpui_kit::*;

/// How far a new window moves down and to the right of the window in front.
pub const STEP: f32 = 28.;

/// The size of a window when there is no other window to copy it from.
pub fn default_size() -> Size<Pixels> {
    size(px(1280.), px(820.))
}

/// The place of a new window: `STEP` lower and to the right of `front`, or in the middle of
/// `visible` when that does not fit.
pub fn cascade(front: Bounds<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels> {
    let moved = Bounds::new(
        point(front.origin.x + px(STEP), front.origin.y + px(STEP)),
        front.size,
    );
    if inside(moved, visible) {
        moved
    } else {
        centered(front.size, visible)
    }
}

fn inside(b: Bounds<Pixels>, area: Bounds<Pixels>) -> bool {
    b.origin.x >= area.origin.x
        && b.origin.y >= area.origin.y
        && b.right() <= area.right()
        && b.bottom() <= area.bottom()
}

/// `size` in the middle of `visible`, made smaller to fit.
pub fn centered(size: Size<Pixels>, visible: Bounds<Pixels>) -> Bounds<Pixels> {
    let size = size.min(&visible.size);
    let origin = point(
        visible.origin.x + (visible.size.width - size.width) / 2.,
        visible.origin.y + (visible.size.height - size.height) / 2.,
    );
    Bounds::new(origin, size)
}

/// The place of a saved window on its display: kept when it lies inside `display` (the whole
/// display), else made to fit `visible`.
pub fn fitted(
    saved: Bounds<Pixels>,
    display: Bounds<Pixels>,
    visible: Bounds<Pixels>,
) -> Bounds<Pixels> {
    if inside(saved, display) {
        return saved;
    }
    let size = saved.size.min(&visible.size);
    let x = f32::from(saved.origin.x).clamp(
        f32::from(visible.origin.x),
        f32::from(visible.right() - size.width),
    );
    let y = f32::from(saved.origin.y).clamp(
        f32::from(visible.origin.y),
        f32::from(visible.bottom() - size.height),
    );
    Bounds::new(point(px(x), px(y)), size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    /// A 1440 × 900 display with a 25 px menu bar.
    const VISIBLE: (f32, f32, f32, f32) = (0., 25., 1440., 875.);

    fn visible() -> Bounds<Pixels> {
        rect(VISIBLE.0, VISIBLE.1, VISIBLE.2, VISIBLE.3)
    }

    #[test]
    fn a_new_window_steps_down_and_right_of_the_front_one() {
        assert_eq!(
            cascade(rect(100., 100., 800., 600.), visible()),
            rect(128., 128., 800., 600.)
        );
    }

    #[test]
    fn a_new_window_that_would_leave_the_display_opens_in_the_middle() {
        assert_eq!(
            cascade(rect(700., 300., 800., 600.), visible()),
            rect(320., 162.5, 800., 600.)
        );
    }

    #[test]
    fn a_size_larger_than_the_display_is_made_smaller() {
        assert_eq!(centered(size(px(3000.), px(2000.)), visible()), visible());
        assert_eq!(
            centered(size(px(800.), px(600.)), visible()),
            rect(320., 162.5, 800., 600.)
        );
    }

    #[test]
    fn a_saved_place_inside_its_display_is_kept_and_one_outside_is_moved_in() {
        let display = rect(0., 0., 1440., 900.);
        assert_eq!(
            fitted(rect(100., 100., 800., 600.), display, visible()),
            rect(100., 100., 800., 600.)
        );
        assert_eq!(
            fitted(rect(2000., 100., 800., 600.), display, visible()),
            rect(640., 100., 800., 600.)
        );
        assert_eq!(
            fitted(rect(0., 0., 3000., 2000.), display, visible()),
            visible()
        );
    }
}
