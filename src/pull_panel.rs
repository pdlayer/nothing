//! A panel that is pulled out of a progress line.
//!
//! Opening, at progress 0 it is as wide as the line and a few pixels tall; as
//! progress grows it stretches upwards into the rounded panel and its content
//! fades in. Closing does not run that backwards: the panel keeps its shape
//! and fades out while sinking and shrinking slightly. Only drawing changes
//! with progress, so dragging or animating it never relays out the page.
use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::cell::Cell;

const LINE: f32 = 3.;
const RADIUS: f32 = 14.;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PullPanel {
        pub progress: Cell<f64>,
        pub start_width: Cell<f64>,
        /// Fading out rather than shrinking back into the line.
        pub closing: Cell<bool>,
        /// Empty widget whose CSS backdrop-filter asks the compositor to blur
        /// what is behind the panel, drawn inside the panel's animated shape
        /// so the blur region follows it (see dock_clip.rs).
        pub frost: std::cell::OnceCell<gtk::Widget>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PullPanel {
        const NAME: &'static str = "NothingPullPanel";
        type Type = super::PullPanel;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for PullPanel {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }
    impl WidgetImpl for PullPanel {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.obj()
                .first_child()
                .map_or((0, 0, -1, -1), |child| child.measure(orientation, for_size))
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self.obj().first_child() {
                child.allocate(width, height, baseline, None);
            }
            if let Some(frost) = self.frost.get() {
                frost.allocate(width, height, -1, None);
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = widget.first_child() else {
                return;
            };
            let p = self.progress.get().clamp(0., 1.) as f32;
            if p <= 0. {
                return;
            }
            let width = widget.width() as f32;
            let height = widget.height() as f32;
            let closing = self.closing.get();
            let (rect, radius, content) = if closing {
                (graphene::Rect::new(0., 0., width, height), RADIUS, 1.)
            } else {
                let start = self.start_width.get() as f32;
                let start = if start > 0. { start.min(width) } else { width };
                let shown_width = start + (width - start) * p;
                let shown_height = LINE + (height - LINE) * p;
                (
                    graphene::Rect::new(
                        (width - shown_width) / 2.,
                        height - shown_height,
                        shown_width,
                        shown_height,
                    ),
                    (1.5 + (RADIUS - 1.5) * p).min(shown_height / 2.),
                    ((p - 0.45) / 0.55).clamp(0., 1.),
                )
            };
            let shape = gsk::RoundedRect::from_rect(rect, radius);
            let glass = widget
                .root()
                .is_some_and(|root| root.has_css_class("compositor-glass"));
            if closing {
                // Sink a little and shrink towards the bottom centre while
                // fading out.
                snapshot.save();
                snapshot.translate(&graphene::Point::new(width / 2., height + (1. - p) * 10.));
                let scale = 0.94 + 0.06 * p;
                snapshot.scale(scale, scale);
                snapshot.translate(&graphene::Point::new(-width / 2., -height));
                snapshot.push_opacity(f64::from(p));
            }
            snapshot.append_outset_shadow(
                &shape,
                &gdk::RGBA::new(0., 0., 0., 0.45 * if closing { 1. } else { p }),
                0.,
                8.,
                0.,
                24.,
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
                crate::frost::paint(snapshot, &shape, 0.48, 1.);
                crate::frost::soften_edge(snapshot, &shape);
            }
            snapshot.push_rounded_clip(&shape);
            if !glass {
                snapshot.append_color(
                    &{
                        let (r, g, b) = crate::theme::surface();
                        gdk::RGBA::new(r, g, b, 1.)
                    },
                    &rect,
                );
            }
            if content > 0. {
                snapshot.push_opacity(f64::from(content));
                widget.snapshot_child(&child, snapshot);
                snapshot.pop();
            }
            snapshot.pop();
            let shown = if closing { 1. } else { p };
            if glass {
                crate::frost::rim(snapshot, &shape, shown);
            } else {
                let (r, g, b) = crate::theme::ink();
                let edge = gdk::RGBA::new(r as f32, g as f32, b as f32, 0.08 * shown);
                snapshot.append_border(&shape, &[1.; 4], &[edge; 4]);
            }
            if closing {
                snapshot.pop();
                snapshot.restore();
            }
        }
    }
}

glib::wrapper! {
    pub struct PullPanel(ObjectSubclass<imp::PullPanel>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PullPanel {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
        let widget: Self = glib::Object::new();
        child.set_parent(&widget);
        // Added after the content so first_child() stays the content.
        let frost = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        frost.add_css_class("dock-frost");
        frost.set_can_target(false);
        frost.set_can_focus(false);
        frost.set_parent(&widget);
        let _ = widget.imp().frost.set(frost.upcast());
        widget.set_visible(false);
        widget
    }

    pub fn progress(&self) -> f64 {
        self.imp().progress.get()
    }

    /// 0 is the line, 1 the open panel.
    pub fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0., 1.);
        self.imp().progress.set(progress);
        self.set_visible(progress > 0.);
        self.set_can_target(progress > 0.98);
        self.queue_draw();
    }

    /// Whether progress below 1 means fading out (closing) or growing out of
    /// the line (opening or being pulled).
    pub fn set_closing(&self, closing: bool) {
        self.imp().closing.set(closing);
        self.queue_draw();
    }

    /// Width of the line the panel grows out of.
    pub fn set_start_width(&self, width: f64) {
        self.imp().start_width.set(width);
    }
}
