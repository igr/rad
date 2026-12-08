//! Pictures in Browse and Review: Fit or a zoom, the checkerboard behind them, and the zoom
//! buttons.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The side of a checkerboard square behind a picture.
pub(crate) const CHECKER_SIDE: f32 = 10.;

/// Where a picture comes from: a file on disk, or bytes that RAD read (a Git blob).
pub enum PictureSource {
    File(PathBuf),
    Bytes(Arc<Image>),
}

impl PictureSource {
    fn image(&self) -> ImageSource {
        match self {
            PictureSource::File(path) => path.clone().into(),
            PictureSource::Bytes(image) => image.clone().into(),
        }
    }
}

/// The picture's own size once GPUI has decoded it; `None` while it loads and when it fails.
pub fn picture_size(
    source: &PictureSource,
    svg: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<Size<Pixels>> {
    Some(natural_size(decoded(source, window, cx)?.size(0), svg))
}

/// Frees a picture that no longer shows: its copy on the GPU in each window and GPUI's decoded
/// copy. Call it only for a picture that was drawn; for another one, the lookup starts to read it.
pub fn free_picture(source: &PictureSource, window: &mut Window, cx: &mut App) {
    if let Some(picture) = decoded(source, window, cx) {
        cx.drop_image(picture, Some(window));
    }
    source.image().remove_asset(cx);
}

/// The picture as GPUI decoded it, from GPUI's cache. This lookup also works outside drawing, in a
/// key action: `use_asset` there would panic, as no view is being drawn.
fn decoded(source: &PictureSource, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    match source {
        PictureSource::File(path) => window
            .get_asset::<ImgResourceLoader>(&Resource::Path(Arc::from(path.as_path())), cx)?
            .ok(),
        PictureSource::Bytes(image) => image.clone().get_render_image(window, cx),
    }
}

/// A picture on a light checkerboard that shows its transparent parts in both themes, centered.
/// Fit shows it at most at its own size (`natural`), smaller when its area is smaller. A zoom
/// shows it at its own size times the scale, and the area scrolls. `area` gets the size of the
/// area at each paint, for the scale of Fit. The caller gives the keyboard focus and the key
/// context.
pub fn picture_element(
    id: impl Into<ElementId>,
    source: PictureSource,
    natural: Option<Size<Pixels>>,
    zoom: Zoom,
    area: Rc<Cell<Size<Pixels>>>,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let note = move |text: &'static str| {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(Label::new(text).text_color(muted))
            .into_any_element()
    };
    let picture = img(source.image())
        .absolute()
        .size_full()
        .object_fit(ObjectFit::Contain)
        .with_loading(move || note("Loading…"))
        .with_fallback(move || note("This picture cannot be shown."));
    let Some(natural) = natural else {
        // GPUI shows "Loading…" or the fallback until the picture has a size.
        return div()
            .relative()
            .size_full()
            .child(picture)
            .into_any_element();
    };
    let ratio = size(
        DevicePixels(f32::from(natural.width).round().max(1.) as i32),
        DevicePixels(f32::from(natural.height).round().max(1.) as i32),
    );
    let board = div().relative().child(
        canvas(
            move |bounds, _, _| ObjectFit::Contain.get_bounds(bounds, ratio),
            |_, picture, window, _| {
                window.paint_quad(fill(picture, white()));
                for square in
                    checker_squares(picture, window.content_mask().bounds, px(CHECKER_SIDE))
                {
                    window.paint_quad(fill(square, rgb(0xE6E6E6)));
                }
            },
        )
        .absolute()
        .size_full(),
    );
    let board = board.child(picture);
    let content = match zoom {
        Zoom::Fit => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(board.size_full().max_w(natural.width).max_h(natural.height)),
        Zoom::Scale(scale) => {
            let (width, height) = (natural.width * scale, natural.height * scale);
            // As big as the picture, so the area scrolls both ways; as big as the area at least,
            // so a smaller picture stays in its middle.
            div()
                .w(width)
                .h(height)
                .min_w(relative(1.))
                .min_h(relative(1.))
                .flex()
                .items_center()
                .justify_center()
                .child(board.flex_none().w(width).h(height))
        }
    };
    div()
        .id(id)
        .size_full()
        .overflow_scroll()
        .child(content)
        .on_prepaint(move |bounds, _, _| area.set(bounds.size))
        .into_any_element()
}

/// −, the zoom ("Fit" or a percentage) and +. A click on the zoom gives Fit after a zoom, and 100%
/// after Fit. − and + are grey at 10% and 1600%. `fit` is the scale that Fit uses now.
pub fn zoom_buttons(
    id: &'static str,
    zoom: Zoom,
    fit: f32,
    on_zoom: impl Fn(Zoom, &mut Window, &mut App) + 'static,
) -> Div {
    let on_zoom = Rc::new(on_zoom);
    let button = |ix: usize, next: Option<Zoom>| {
        let on_zoom = on_zoom.clone();
        Button::new((id, ix))
            .xsmall()
            .ghost()
            .disabled(next.is_none())
            .on_click(move |_, window, cx| {
                if let Some(next) = next {
                    on_zoom(next, window, cx);
                }
            })
    };
    h_flex()
        .flex_none()
        .gap_1()
        .child(
            button(0, zoom.zoom_out(fit))
                .icon(Icon::new(gpui_kit::assets::IconName::Minus))
                .tooltip("Zoom out (⌘−)"),
        )
        .child(
            button(1, Some(zoom.toggled()))
                .label(zoom.label())
                .when(zoom == Zoom::Fit, |b| b.tooltip("Show at 100%"))
                .when(zoom != Zoom::Fit, |b| b.tooltip("Fit the picture (⌘0)")),
        )
        .child(
            button(2, zoom.zoom_in(fit))
                .icon(Icon::new(gpui_kit::assets::IconName::Plus))
                .tooltip("Zoom in (⌘+)"),
        )
}

/// The zooms that − and + step through, as scales: 10% to 1600%.
pub const ZOOM_STEPS: [f32; 13] = [0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 3., 4., 6., 8., 12., 16.];

/// A step is above or below a scale only by more than this factor, so that float noise in the
/// scale of Fit never picks the step that the picture already shows.
const MARGIN: f32 = 1.001;

/// How a picture shows: shrunk to fit its area (never grown), or at a scale of its own size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Zoom {
    #[default]
    Fit,
    Scale(f32),
}

impl Zoom {
    /// The scale that the picture shows at; `fit` is the scale that Fit uses.
    pub fn scale(self, fit: f32) -> f32 {
        match self {
            Zoom::Fit => fit,
            Zoom::Scale(scale) => scale,
        }
    }

    /// The next step up, or `None` at 1600%.
    pub fn zoom_in(self, fit: f32) -> Option<Zoom> {
        let scale = self.scale(fit);
        ZOOM_STEPS
            .into_iter()
            .find(|&step| step > scale * MARGIN)
            .map(Zoom::Scale)
    }

    /// The next step down, or `None` at 10%.
    pub fn zoom_out(self, fit: f32) -> Option<Zoom> {
        let scale = self.scale(fit);
        ZOOM_STEPS
            .into_iter()
            .rev()
            .find(|&step| step * MARGIN < scale)
            .map(Zoom::Scale)
    }

    /// What a click on the middle button gives: Fit after a zoom, and 100% after Fit.
    pub fn toggled(self) -> Zoom {
        match self {
            Zoom::Fit => Zoom::Scale(1.),
            Zoom::Scale(_) => Zoom::Fit,
        }
    }

    /// The text of the middle button: "Fit", or the zoom, such as "150%".
    pub fn label(self) -> String {
        match self {
            Zoom::Fit => "Fit".into(),
            Zoom::Scale(scale) => format!("{}%", (scale * 100.).round()),
        }
    }
}

/// The scale at which a picture (its own size) fits `area`: at most 1, because Fit never grows a
/// picture. 1 when a size is 0: an empty picture, or an area that is not painted yet.
pub fn fit_scale(area: Size<Pixels>, picture: Size<Pixels>) -> f32 {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let (own_width, own_height) = (f32::from(picture.width), f32::from(picture.height));
    if [width, height, own_width, own_height].contains(&0.) {
        return 1.;
    }
    (width / own_width).min(height / own_height).min(1.)
}

/// A picture's own size in points. GPUI decodes an SVG at twice its size.
pub fn natural_size(decoded: Size<DevicePixels>, svg: bool) -> Size<Pixels> {
    let scale = if svg { SMOOTH_SVG_SCALE_FACTOR } else { 1. };
    let points = |d: DevicePixels| px(u32::from(d) as f32 / scale);
    size(points(decoded.width), points(decoded.height))
}

/// The darker squares of the checkerboard behind a picture, cut to the picture's bounds. Only the
/// squares in `visible` are made, so a zoomed picture costs only the part that shows.
pub(crate) fn checker_squares(
    picture: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    side: Pixels,
) -> Vec<Bounds<Pixels>> {
    let side = f32::from(side);
    if side <= 0. {
        return Vec::new();
    }
    let (left, top) = (f32::from(picture.origin.x), f32::from(picture.origin.y));
    let (width, height) = (
        f32::from(picture.size.width),
        f32::from(picture.size.height),
    );
    // The squares from `from` to `to`, counted from the picture's edge at `start`.
    let squares = |from: Pixels, to: Pixels, start: f32, length: f32| {
        let first = ((f32::from(from) - start) / side).floor().max(0.) as usize;
        let end = ((f32::from(to) - start) / side)
            .ceil()
            .min((length / side).ceil())
            .max(0.) as usize;
        first..end
    };
    let columns = squares(visible.left(), visible.right(), left, width);
    squares(visible.top(), visible.bottom(), top, height)
        .flat_map(|row| {
            columns
                .clone()
                .filter(move |column| (row + column) % 2 == 1)
                .map(move |column| {
                    let (x, y) = (column as f32 * side, row as f32 * side);
                    Bounds::new(
                        point(px(left + x), px(top + y)),
                        size(px(side.min(width - x)), px(side.min(height - y))),
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_checkerboard_has_every_other_square_cut_to_the_picture() {
        let picture = Bounds::new(point(px(10.), px(20.)), size(px(20.), px(10.)));
        assert_eq!(
            checker_squares(picture, picture, px(8.)),
            vec![
                Bounds::new(point(px(18.), px(20.)), size(px(8.), px(8.))),
                Bounds::new(point(px(10.), px(28.)), size(px(8.), px(2.))),
                Bounds::new(point(px(26.), px(28.)), size(px(4.), px(2.))),
            ]
        );
        assert!(checker_squares(picture, picture, px(0.)).is_empty());
    }

    #[test]
    fn the_checkerboard_has_only_the_squares_that_show() {
        let side = px(10.);
        // A picture at a high zoom, scrolled so that 100 × 100 of it shows.
        let picture = Bounds::new(
            point(px(-10_000.), px(-10_000.)),
            size(px(20_000.), px(20_000.)),
        );
        let visible = Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.)));
        assert_eq!(checker_squares(picture, visible, side).len(), 50);
        // They are the squares of the whole board in that part.
        let small = Bounds::new(point(px(3.), px(7.)), size(px(95.), px(63.)));
        let part = Bounds::new(point(px(20.), px(15.)), size(px(41.), px(30.)));
        let whole = checker_squares(small, small, side)
            .into_iter()
            .filter(|square| square.intersects(&part))
            .collect::<Vec<_>>();
        assert_eq!(checker_squares(small, part, side), whole);
    }

    #[test]
    fn zoom_goes_from_fit_or_a_step_to_the_next_step() {
        assert_eq!(Zoom::Fit.zoom_in(0.37), Some(Zoom::Scale(0.5)));
        assert_eq!(Zoom::Fit.zoom_out(0.37), Some(Zoom::Scale(0.25)));
        assert_eq!(Zoom::Fit.zoom_in(1.), Some(Zoom::Scale(1.5)));
        assert_eq!(Zoom::Fit.zoom_out(1.), Some(Zoom::Scale(0.75)));
        assert_eq!(Zoom::Fit.zoom_in(0.5), Some(Zoom::Scale(0.75)));
        assert_eq!(Zoom::Scale(1.5).zoom_in(0.37), Some(Zoom::Scale(2.)));
        assert_eq!(Zoom::Scale(1.5).zoom_out(0.37), Some(Zoom::Scale(1.)));
        assert_eq!(Zoom::Scale(3.).scale(0.37), 3.);
        assert_eq!(Zoom::Fit.scale(0.37), 0.37);
    }

    #[test]
    fn zoom_stops_at_10_and_1600_percent() {
        assert_eq!(Zoom::Scale(16.).zoom_in(1.), None);
        assert_eq!(Zoom::Scale(0.1).zoom_out(1.), None);
        assert_eq!(Zoom::Fit.zoom_out(0.05), None);
        assert_eq!(Zoom::Fit.zoom_in(0.05), Some(Zoom::Scale(0.1)));
    }

    #[test]
    fn the_middle_button_shows_fit_or_the_zoom_and_switches_between_fit_and_100_percent() {
        assert_eq!(Zoom::Fit.label(), "Fit");
        assert_eq!(Zoom::Scale(1.5).label(), "150%");
        assert_eq!(Zoom::Scale(0.1).label(), "10%");
        assert_eq!(Zoom::Fit.toggled(), Zoom::Scale(1.));
        assert_eq!(Zoom::Scale(3.).toggled(), Zoom::Fit);
    }

    #[test]
    fn fit_shrinks_a_picture_and_never_grows_it() {
        let s = |w: f32, h: f32| size(px(w), px(h));
        assert_eq!(fit_scale(s(400., 300.), s(800., 300.)), 0.5);
        assert_eq!(fit_scale(s(400., 300.), s(16., 16.)), 1.);
        // An empty picture, or an area that is not painted yet.
        assert_eq!(fit_scale(s(400., 300.), s(0., 0.)), 1.);
        assert_eq!(fit_scale(s(0., 0.), s(64., 64.)), 1.);
    }

    #[test]
    fn an_svg_has_its_own_size_not_the_size_gpui_decodes() {
        let decoded = size(DevicePixels(64), DevicePixels(32));
        assert_eq!(natural_size(decoded, true), size(px(32.), px(16.)));
        assert_eq!(natural_size(decoded, false), size(px(64.), px(32.)));
    }
}
