//! The dock's rounded shape.
//!
//! While the dock sits outside the page its width is animated. The clip asks
//! for no minimum width, so the dock can never hold the window open or push
//! it wider, and it lays its child out at least at the child's own minimum
//! width, centred and cut off at the rounded edges. That lets the dock grow or
//! shrink smoothly even when its contents change size all at once, such as
//! when the address field appears.
use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::Cell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct DockClip {
        /// The animated width, or `None` to size like the child.
        pub width: Cell<Option<f64>>,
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
            match (orientation, self.width.get()) {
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
            let inner = width.max(minimum);
            let offset = (width - inner) / 2;
            let transform =
                gtk::gsk::Transform::new().translate(&gtk::graphene::Point::new(offset as f32, 0.));
            child.allocate(inner, height, baseline, Some(transform));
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
        widget.set_overflow(gtk::Overflow::Hidden);
        widget.add_css_class("dock-pill");
        child.set_parent(&widget);
        widget
    }

    pub fn set_width(&self, width: Option<f64>) {
        if self.imp().width.replace(width) != width {
            self.queue_resize();
        }
    }

    pub fn width(&self) -> Option<f64> {
        self.imp().width.get()
    }

    /// The current allocated width in pixels.
    pub fn width_px(&self) -> i32 {
        WidgetExt::width(self)
    }
}
