//! Terminals keep their size when a window moves to a display with another scale.

use gpui_kit::Window;
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    /// The contents gravity that scales a layer's contents to fill its bounds.
    static kCAGravityResize: &'static AnyObject;
}

/// Ghostty's Metal layer keeps the content scale of the display where its terminal started:
/// `gpui-libghostty` sets the new scale for the text but not for the layer. On a display with
/// another scale (Retina and 1x), the terminal then draws at half or double size. This gives
/// the layer of each terminal in `window` the window's scale. Call it before the terminals paint.
pub fn sync_layer_scale(window: &Window) {
    // The terminal view class of `gpui-libghostty`'s macOS shim.
    let Some(class) = AnyClass::get(c"GpuiGhosttyView") else {
        return;
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    let scale = f64::from(window.scale_factor());
    // SAFETY: `ns_view` is the window's view, valid while `window` is, and GPUI renders on the
    // main thread. The terminals are in gpui-fast's views for native views, beside it.
    unsafe {
        let content: *mut AnyObject =
            msg_send![handle.ns_view.cast::<AnyObject>().as_ref(), superview];
        if let Some(content) = content.as_ref() {
            set_layer_scale(content, class, scale)
        }
    }
}

/// Gives the layer of each view under `view` that is a `class` the content scale `scale`.
///
/// # Safety
/// `view` is an `NSView`. Call it on the main thread.
unsafe fn set_layer_scale(view: &AnyObject, class: &AnyClass, scale: f64) {
    let Some(transaction) = AnyClass::get(c"CATransaction") else {
        return;
    };
    unsafe {
        let subviews: *mut AnyObject = msg_send![view, subviews];
        let count: usize = msg_send![subviews, count];
        for i in 0..count {
            let subview: *mut AnyObject = msg_send![subviews, objectAtIndex: i];
            let of_class: bool = msg_send![subview, isKindOfClass: class];
            let layer: *mut AnyObject = msg_send![subview, layer];
            if !of_class {
                set_layer_scale(&*subview, class, scale);
                continue;
            }
            if layer.is_null() {
                continue;
            }
            let current: f64 = msg_send![layer, contentsScale];
            if current == scale {
                continue;
            }
            // Like Ghostty's own app: with actions, Core Animation animates the change.
            let _: () = msg_send![transaction, begin];
            let _: () = msg_send![transaction, setDisableActions: true];
            let _: () = msg_send![layer, setContentsScale: scale];
            // Until Ghostty draws at the new scale, the layer shows its last frame. Ghostty pins
            // frames to the top left, where the last one would show at double or half size;
            // stretched to the layer's bounds, it keeps its size.
            let _: () = msg_send![layer, setContentsGravity: kCAGravityResize];
            let _: () = msg_send![transaction, commit];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use std::ffi::CStr;

    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {
        static kCAGravityTopLeft: &'static AnyObject;
    }

    fn class(name: &CStr) -> &'static AnyClass {
        AnyClass::get(name).unwrap_or_else(|| panic!("no class {name:?}"))
    }

    /// A layer-backed view of `class` whose layer has the content scale `scale` and, like
    /// Ghostty's layer, the top-left contents gravity.
    unsafe fn view(class: &AnyClass, scale: f64) -> Retained<AnyObject> {
        unsafe {
            let view: Retained<AnyObject> = msg_send![class, new];
            let _: () = msg_send![&*view, setWantsLayer: true];
            let layer: *mut AnyObject = msg_send![&*view, layer];
            let _: () = msg_send![layer, setContentsScale: scale];
            let _: () = msg_send![layer, setContentsGravity: kCAGravityTopLeft];
            view
        }
    }

    unsafe fn layer_scale(view: &AnyObject) -> f64 {
        unsafe {
            let layer: *mut AnyObject = msg_send![view, layer];
            msg_send![layer, contentsScale]
        }
    }

    unsafe fn layer_stretches(view: &AnyObject) -> bool {
        unsafe {
            let layer: *mut AnyObject = msg_send![view, layer];
            let gravity: *mut AnyObject = msg_send![layer, contentsGravity];
            msg_send![gravity, isEqualToString: kCAGravityResize]
        }
    }

    #[test]
    fn only_the_layers_of_views_of_the_class_take_the_new_scale_and_stretch() {
        // NSButton stands in for the terminal library's view class.
        let terminal_class = class(c"NSButton");
        unsafe {
            let parent = view(class(c"NSView"), 2.0);
            let terminal = view(terminal_class, 2.0);
            let other = view(class(c"NSView"), 2.0);
            let _: () = msg_send![&*parent, addSubview: &*terminal];
            let _: () = msg_send![&*parent, addSubview: &*other];

            set_layer_scale(&parent, terminal_class, 1.0);

            assert_eq!(layer_scale(&terminal), 1.0);
            assert_eq!(layer_scale(&other), 2.0);
            assert!(layer_stretches(&terminal));
            assert!(!layer_stretches(&other));
        }
    }

    #[test]
    fn a_terminal_view_inside_other_views_takes_the_new_scale() {
        // gpui-fast puts a native view in a container of its own, and the terminal's view is in
        // RAD's view inside it.
        let terminal_class = class(c"NSButton");
        unsafe {
            let content = view(class(c"NSView"), 2.0);
            let container = view(class(c"NSView"), 2.0);
            let holder = view(class(c"NSView"), 2.0);
            let terminal = view(terminal_class, 2.0);
            let _: () = msg_send![&*content, addSubview: &*container];
            let _: () = msg_send![&*container, addSubview: &*holder];
            let _: () = msg_send![&*holder, addSubview: &*terminal];

            set_layer_scale(&content, terminal_class, 1.0);

            assert_eq!(layer_scale(&terminal), 1.0);
            assert!(layer_stretches(&terminal));
            assert_eq!(layer_scale(&holder), 2.0);
        }
    }
}
