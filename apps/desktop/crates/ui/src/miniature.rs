//! A miniature: an element laid out at a size of its own, often wider than the room it is
//! given, and painted scaled down to that room's width, so a preview of a full-width surface
//! looks like the real one rather than one squeezed into a narrow column.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId,
    LayerFilter, LayoutId, Pixels, Size, Style, Window, div, point, relative,
};

/// Lays its child out at `size` and paints it scaled to the miniature's full width, keeping its
/// aspect ratio, so its height follows the scale. It is paint-only: the child's hitboxes stay
/// at full size, clipped to the miniature's bounds, so put a pointer blocker over it.
///
/// The child is painted into a window-sized layer from the window's left edge, so `size` must
/// be at most the window's width.
pub struct Miniature {
    size: Size<Pixels>,
    child: AnyElement,
}

impl Miniature {
    /// A miniature of `child` laid out at `size`.
    pub fn new(size: Size<Pixels>, child: impl IntoElement) -> Self {
        let child = div()
            .absolute()
            .top_0()
            .left_0()
            .w(size.width)
            .h(size.height)
            .child(child)
            .into_any_element();
        Self { size, child }
    }
}

impl Element for Miniature {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child = self.child.request_layout(window, cx);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.aspect_ratio =
            (self.size.height > Pixels::ZERO).then(|| self.size.width / self.size.height);
        (window.request_layout(style, [child], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // The child sits at the window's left edge so all of it lands in the layer, which is
        // window-sized; its hitboxes are clipped to where the miniature shows.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_element_offset(point(-bounds.origin.x, Pixels::ZERO), |window| {
                self.child.prepaint(window, cx)
            })
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // a scale of zero would trip the layer's assert, and paints nothing anyway
        if bounds.size.width <= Pixels::ZERO || self.size.width <= Pixels::ZERO {
            return;
        }
        let source = Bounds::new(point(Pixels::ZERO, bounds.origin.y), self.size);
        let filter = LayerFilter {
            scale: Some(bounds.size.width / self.size.width),
            scale_origin: Some(point(0., 0.)),
            translate: Some(point(bounds.origin.x, Pixels::ZERO)),
            ..LayerFilter::default()
        };
        window.with_filter(source, filter, Pixels::ZERO, |window| {
            window.with_replaced_content_mask(ContentMask { bounds: source }, |window| {
                self.child.paint(window, cx)
            })
        });
    }
}
