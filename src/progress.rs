//! The page load bar.
//!
//! WebKit's estimated progress arrives in uneven jumps and can briefly move
//! backwards when a page redirects. The bar eases towards the latest value,
//! never shrinks during a load, fills up and fades out when loading ends, and
//! follows the dock's rounded corners when it sits inside the dock.

use gtk::{glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const RADIUS: f64 = 16.;
const LINE: f64 = 2.5;
const FADE: f64 = 0.25;

#[derive(Default)]
struct State {
    shown: Cell<f64>,
    target: Cell<f64>,
    alpha: Cell<f64>,
    loading: Cell<bool>,
    rounded: Cell<bool>,
    last_frame: Cell<i64>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
}

pub struct LoadBar {
    pub widget: gtk::DrawingArea,
    state: Rc<State>,
}

fn rounded_rect(cr: &gtk::cairo::Context, width: f64, height: f64, radius: f64) {
    let radius = radius.min(height / 2.).min(width / 2.);
    let quarter = std::f64::consts::FRAC_PI_2;
    cr.new_sub_path();
    cr.arc(width - radius, radius, radius, -quarter, 0.);
    cr.arc(width - radius, height - radius, radius, 0., quarter);
    cr.arc(radius, height - radius, radius, quarter, 2. * quarter);
    cr.arc(radius, radius, radius, 2. * quarter, 3. * quarter);
    cr.close_path();
}

impl LoadBar {
    pub fn new() -> Self {
        let widget = gtk::DrawingArea::new();
        widget.set_can_target(false);
        widget.set_visible(false);
        let state = Rc::new(State::default());
        let drawn = state.clone();
        widget.set_draw_func(move |_, cr, width, height| {
            let alpha = drawn.alpha.get();
            let shown = drawn.shown.get();
            if alpha <= 0. || shown <= 0. {
                return;
            }
            let (width, height) = (f64::from(width), f64::from(height));
            cr.set_source_rgba(0.31, 0.58, 0.95, alpha);
            if drawn.rounded.get() {
                // A line along the top of the dock, clipped to its shape so
                // it bends with the corners instead of sticking out of them.
                rounded_rect(cr, width, height, RADIUS);
                cr.clip();
                cr.rectangle(0., 0., width * shown, LINE);
            } else {
                cr.rectangle(0., 0., width * shown, height);
            }
            let _ = cr.fill();
        });
        let bar = Self { widget, state };
        bar.set_rounded(false);
        bar
    }

    /// Draws inside the rounded dock (`true`) or as a flat strip (`false`).
    pub fn set_rounded(&self, rounded: bool) {
        self.state.rounded.set(rounded);
        if rounded {
            self.widget.set_valign(gtk::Align::Fill);
            self.widget.set_content_height(0);
        } else {
            self.widget.set_valign(gtk::Align::End);
            self.widget.set_content_height(3);
        }
        self.widget.queue_draw();
    }

    /// Shows a page's state at once, for example after switching tabs.
    pub fn snap(&self, loading: bool, progress: f64) {
        self.stop();
        let state = &self.state;
        state.loading.set(loading);
        state.shown.set(if loading { progress } else { 0. });
        state.target.set(state.shown.get());
        state.alpha.set(if loading { 1. } else { 0. });
        self.widget.set_visible(loading);
        self.widget.queue_draw();
    }

    /// Follows a load as it progresses.
    pub fn set(&self, loading: bool, progress: f64) {
        let state = &self.state;
        if !self.widget.settings().is_gtk_enable_animations() {
            self.snap(loading, progress);
            return;
        }
        if loading {
            if !state.loading.get() {
                // A new load starts from the left again.
                state.shown.set(0.);
                state.target.set(0.);
            }
            state.alpha.set(1.);
            state.target.set(state.target.get().max(progress));
            self.widget.set_visible(true);
        } else if state.loading.get() {
            state.target.set(1.);
        }
        state.loading.set(loading);
        self.start();
    }

    fn stop(&self) {
        if let Some(id) = self.state.tick.borrow_mut().take() {
            id.remove();
        }
    }

    fn start(&self) {
        if self.state.tick.borrow().is_some() {
            return;
        }
        self.state.last_frame.set(0);
        let state = self.state.clone();
        let id = self.widget.add_tick_callback(move |widget, clock| {
            let now = clock.frame_time();
            let previous = state.last_frame.replace(now);
            let dt = if previous == 0 {
                1. / 60.
            } else {
                ((now - previous) as f64 / 1_000_000.).clamp(0., 0.1)
            };
            let shown = state.shown.get();
            let target = state.target.get();
            // Frame-rate independent easing: covers most of the gap quickly,
            // then settles without overshooting.
            let next = shown + (target - shown) * (1. - (-dt * 9.).exp());
            state.shown.set(if (target - next).abs() < 0.002 {
                target
            } else {
                next
            });
            let mut running = state.shown.get() < target;
            if !state.loading.get() && state.shown.get() >= 0.999 {
                state.alpha.set((state.alpha.get() - dt / FADE).max(0.));
                running = state.alpha.get() > 0.;
                if !running {
                    state.shown.set(0.);
                    state.target.set(0.);
                    widget.set_visible(false);
                }
            }
            widget.queue_draw();
            if running {
                glib::ControlFlow::Continue
            } else {
                state.tick.borrow_mut().take();
                glib::ControlFlow::Break
            }
        });
        self.state.tick.replace(Some(id));
    }
}
