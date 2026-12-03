//! Two children in the same place, swapped with a short vertical slide.
//!
//! At progress 0 the front child is shown. As progress grows, the front
//! slides up and fades out while the back slides in from below and fades
//! in. The fades overlap, so there is never a moment with nothing shown, and
//! the opposite movement keeps the two from reading as one blurred label.
//! Only allocation within this widget changes per frame; nothing outside it
//! is resized.
use gtk::{glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::cell::Cell;

const TRAVEL: f32 = 8.;

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Swap {
        pub progress: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Swap {
        const NAME: &'static str = "NothingSwap";
        type Type = super::Swap;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for Swap {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }
    impl WidgetImpl for Swap {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let mut minimum = 0;
            let mut natural = 0;
            let mut child = self.obj().first_child();
            while let Some(current) = child {
                let (min, nat, _, _) = current.measure(orientation, for_size);
                minimum = minimum.max(min);
                natural = natural.max(nat);
                child = current.next_sibling();
            }
            (minimum, natural, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let obj = self.obj();
            let p = self.progress.get();
            let eased = 1. - (1. - p).powi(3);
            let Some(front) = obj.first_child() else {
                return;
            };
            let shift =
                |y: f32| Some(gsk::Transform::new().translate(&graphene::Point::new(0., y)));
            front.allocate(width, height, baseline, shift(-TRAVEL * eased as f32));
            if let Some(back) = front.next_sibling() {
                back.allocate(width, height, baseline, shift(TRAVEL * (1. - eased) as f32));
            }
        }
    }
}

glib::wrapper! {
    pub struct Swap(ObjectSubclass<imp::Swap>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Swap {
    pub fn new(front: &impl IsA<gtk::Widget>, back: &impl IsA<gtk::Widget>) -> Self {
        let widget: Self = glib::Object::new();
        front.set_parent(&widget);
        back.set_parent(&widget);
        widget.set_progress(0.);
        widget
    }

    pub fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0., 1.);
        self.imp().progress.set(progress);
        if let Some(front) = self.first_child() {
            front.set_opacity(1. - smoothstep(0., 0.6, progress));
            if let Some(back) = front.next_sibling() {
                back.set_opacity(smoothstep(0.35, 0.95, progress));
                back.set_can_target(progress > 0.5);
            }
            front.set_can_target(progress <= 0.5);
        }
        self.queue_allocate();
    }
}
