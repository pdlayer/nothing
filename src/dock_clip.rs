//! The dock's rounded shape.
//!
//! Animating the dock's width through layout resized the whole window
//! contents on every frame, which made the animation stutter. Instead, the
//! layout size changes at most twice per animation, and the visible width is
//! only drawn: the clip paints the rounded background, border and shadow at
//! the animated width itself and cuts its content to that shape.
//!
//! The clip asks for no minimum width, so the dock can never hold the window
//! open or push it wider. Its content is laid out once at the final width,
//! centred, so growing reveals it and shrinking closes around it.
use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::cell::Cell;

const RADIUS: f32 = 16.;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct DockClip {
        /// Width requested from layout, or `None` to size like the child.
        pub layout: Cell<Option<f64>>,
        /// Width the content is laid out at.
        pub inner: Cell<Option<f64>>,
        /// Width that is drawn.
        pub shown: Cell<f64>,
        /// Whether to draw the rounded dock.
        pub styled: Cell<bool>,
        /// Empty widget whose CSS backdrop-filter asks the compositor to blur
        /// what is behind the dock. GTK derives the blur region from the
        /// visible part of that node, so it is drawn inside the dock's
        /// animated rounded clip and the region follows the shape.
        pub frost: std::cell::OnceCell<gtk::Widget>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DockClip {
        const NAME: &'static str = "NothingDockClip";
        type Type = super::DockClip;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for DockClip {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }
    impl WidgetImpl for DockClip {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            match (orientation, self.layout.get()) {
                (gtk::Orientation::Horizontal, Some(width)) => (0, width.round() as i32, -1, -1),
                (gtk::Orientation::Vertical, Some(_)) => {
                    let (minimum, natural, _, _) = child.measure(orientation, -1);
                    (minimum, natural, -1, -1)
                }
                _ => child.measure(orientation, for_size),
            }
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let Some(child) = self.obj().first_child() else {
                return;
            };
            let (minimum, _, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
            let wanted = self.inner.get().map_or(width, |inner| inner.round() as i32);
            let inner = wanted.max(minimum);
            let offset = (width - inner) / 2;
            let place = |x: i32| {
                let transform =
                    gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.));
                child.allocate(inner, height, baseline, Some(transform));
            };
            place(offset);
            if let Some(frost) = self.frost.get() {
                frost.allocate(width, height, -1, None);
            }
            // HeaderBar lays its start and end boxes out with uneven margins
            // even when one side is empty, so the buttons sat off-centre in
            // the dock. Centre what is actually visible instead.
            if self.styled.get()
                && let Some((left, right)) = content_extent(&self.obj())
            {
                let shift = ((width as f32 - left - right) / 2.).round() as i32;
                if shift != 0 {
                    place(offset + shift);
                }
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = widget.first_child() else {
                return;
            };
            if !self.styled.get() {
                widget.snapshot_child(&child, snapshot);
                return;
            }
            let width = widget.width() as f32;
            let height = widget.height() as f32;
            let shown = self.shown.get() as f32;
            let shown = if shown > 0. { shown } else { width };
            let rect = graphene::Rect::new((width - shown) / 2., 0., shown, height);
            let shape = gsk::RoundedRect::from_rect(rect, RADIUS.min(height / 2.));
            let glass = widget
                .root()
                .is_some_and(|root| root.has_css_class("compositor-glass"));
            // A soft shadow: the dock should sit just above the page, not
            // stand out from it.
            snapshot.append_outset_shadow(
                &shape,
                &gdk::RGBA::new(0., 0., 0., if glass { 0.26 } else { 0.5 }),
                0.,
                4.,
                0.,
                14.,
            );
            if glass {
                // The compositor blurs a region made of whole-pixel
                // rectangles, so on the rounded corners its edge is a
                // staircase. Keep that region just inside the shape and
                // let a soft inner edge in the glass colour cover the steps.
                snapshot.push_rounded_clip(&crate::frost::inset(&shape, 1.5));
                if let Some(frost) = self.frost.get() {
                    widget.snapshot_child(frost, snapshot);
                }
                snapshot.pop();
                crate::frost::paint(snapshot, &shape, 0.44, 1.);
                crate::frost::soften_edge(snapshot, &shape);
            }
            snapshot.push_rounded_clip(&shape);
            if !glass {
                let (r, g, b) = crate::theme::base();
                snapshot.append_color(&gdk::RGBA::new(r, g, b, 1.), &rect);
            }
            widget.snapshot_child(&child, snapshot);
            snapshot.pop();
            if glass {
                crate::frost::rim(snapshot, &shape, 1.);
            } else {
                let (r, g, b) = crate::theme::ink();
                let edge = gdk::RGBA::new(r as f32, g as f32, b as f32, 0.08);
                snapshot.append_border(&shape, &[1.; 4], &[edge; 4]);
            }
        }
    }
}

/// Horizontal extent of the dock's visible controls, in the clip's
/// coordinates: the buttons and fields in the header bar's start, title and
/// end areas, ignoring the empty space and margins around them.
fn content_extent(clip: &DockClip) -> Option<(f32, f32)> {
    let center = crate::chrome::find_center_box(&clip.first_child()?)?;
    let mut extent: Option<(f32, f32)> = None;
    let mut include = |widget: &gtk::Widget| {
        if let Some(bounds) = widget.compute_bounds(clip)
            && bounds.width() > 0.
        {
            let (left, right) = (bounds.x(), bounds.x() + bounds.width());
            extent = Some(extent.map_or((left, right), |(l, r)| (l.min(left), r.max(right))));
        }
    };
    let mut part = center.first_child();
    while let Some(area) = part {
        if area.is_visible() {
            if area.is::<gtk::Box>() {
                let mut item = area.first_child();
                while let Some(widget) = item {
                    if widget.is_visible() {
                        include(&widget);
                    }
                    item = widget.next_sibling();
                }
            } else {
                include(&area);
            }
        }
        part = area.next_sibling();
    }
    extent
}

glib::wrapper! {
    pub struct DockClip(ObjectSubclass<imp::DockClip>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DockClip {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
        let widget: Self = glib::Object::new();
        widget.add_css_class("dock-pill");
        child.set_parent(&widget);
        // Added after the content so first_child() stays the content.
        let frost = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        frost.add_css_class("dock-frost");
        frost.set_can_target(false);
        frost.set_can_focus(false);
        frost.set_parent(&widget);
        let _ = widget.imp().frost.set(frost.upcast());
        widget
    }

    /// Sets the layout width and the width the content is laid out at.
    /// `None` for both returns to sizing like the content.
    pub fn set_widths(&self, layout: Option<f64>, inner: Option<f64>) {
        let imp = self.imp();
        let changed = imp.layout.replace(layout) != layout;
        if imp.inner.replace(inner) != inner || changed {
            self.queue_resize();
        }
    }

    pub fn layout_width(&self) -> Option<f64> {
        self.imp().layout.get()
    }

    /// Sets the drawn width. Only redraws.
    pub fn set_shown(&self, width: f64) {
        self.imp().shown.set(width);
        self.queue_draw();
    }

    /// The drawn width, or the allocated width when none is set.
    pub fn shown(&self) -> f64 {
        let shown = self.imp().shown.get();
        if shown > 0. {
            shown
        } else {
            f64::from(WidgetExt::width(self))
        }
    }

    pub fn set_styled(&self, styled: bool) {
        self.imp().styled.set(styled);
        self.queue_draw();
    }
}
