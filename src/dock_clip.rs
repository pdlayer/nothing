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
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DockClip {
        const NAME: &'static str = "NothingDockClip";
        type Type = super::DockClip;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for DockClip {
        fn dispose(&self) {
            if let Some(child) = self.obj().first_child() {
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
            let transform =
                gsk::Transform::new().translate(&graphene::Point::new(offset as f32, 0.));
            child.allocate(inner, height, baseline, Some(transform));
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
            let background = if glass {
                gdk::RGBA::new(22. / 255., 22. / 255., 24. / 255., 0.62)
            } else {
                gdk::RGBA::new(25. / 255., 25. / 255., 25. / 255., 1.)
            };
            snapshot.append_outset_shadow(
                &shape,
                &gdk::RGBA::new(0., 0., 0., 0.5),
                0.,
                6.,
                0.,
                18.,
            );
            snapshot.push_rounded_clip(&shape);
            snapshot.append_color(&background, &rect);
            widget.snapshot_child(&child, snapshot);
            snapshot.pop();
            let edge = gdk::RGBA::new(1., 1., 1., 0.08);
            snapshot.append_border(&shape, &[1.; 4], &[edge; 4]);
        }
    }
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
