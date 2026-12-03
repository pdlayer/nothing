//! A container that holds its child at a maximum width, centred, or
//! narrower when there is less room.
//!
//! Centring the settings with halign alone let GTK pick their width from the
//! wrapped text's natural size for the height on offer, so the page jumped
//! between a narrow and a full-width layout when the window grew by a few
//! pixels and the page started or stopped scrolling. The width here depends
//! only on the width available.

use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::Cell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Clamp {
        pub maximum: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Clamp {
        const NAME: &'static str = "NothingClamp";
        type Type = super::Clamp;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Clamp {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl Clamp {
        fn width_for(&self, child: &gtk::Widget, available: i32) -> i32 {
            let (minimum, _, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
            available.min(self.maximum.get()).max(minimum)
        }
    }

    impl WidgetImpl for Clamp {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            if orientation == gtk::Orientation::Horizontal {
                let (minimum, _, _, _) = child.measure(orientation, -1);
                (minimum, self.maximum.get().max(minimum), -1, -1)
            } else {
                let available = if for_size < 0 {
                    self.maximum.get()
                } else {
                    for_size
                };
                let width = self.width_for(&child, available);
                let (minimum, natural, _, _) = child.measure(orientation, width);
                (minimum, natural, -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.obj().first_child() {
                let inner = self.width_for(&child, width);
                let offset = ((width - inner) / 2) as f32;
                child.allocate(
                    inner,
                    height,
                    baseline,
                    Some(
                        gtk::gsk::Transform::new()
                            .translate(&gtk::graphene::Point::new(offset, 0.)),
                    ),
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct Clamp(ObjectSubclass<imp::Clamp>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Clamp {
    pub fn new(child: &impl IsA<gtk::Widget>, maximum: i32) -> Self {
        let clamp: Self = glib::Object::new();
        clamp.imp().maximum.set(maximum);
        clamp.set_hexpand(true);
        child.set_parent(&clamp);
        clamp
    }
}
