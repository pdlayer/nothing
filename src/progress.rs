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
            if drawn.rounded.get() {
                // A line along the dock's outline: across the top and down
                // around both rounded corners.
                crate::chrome::clip_to_dock_edge(cr, width, height);
                cr.push_group();
            }
            // Pure white, after the Nothing palette. The growing end is
            // soft, and hardens as the line reaches the far edge.
            let right = width * shown;
            let fade = crate::chrome::FEATHER.min(width - right);
            crate::chrome::fill_feathered(
                cr,
                0.,
                right,
                0.,
                height,
                {
                    let (r, g, b) = crate::theme::ink();
                    if drawn.rounded.get() {
                        crate::chrome::fade_dock_ends(cr, height);
                    }
                    (r, g, b, alpha)
                },
                0.,
                fade,
            );
        });
        widget.set_valign(gtk::Align::End);
        widget.set_content_height(3);
        Self { widget, state }
    }

    /// Draws inside the rounded dock (`true`) or as a flat strip (`false`).
    pub fn set_rounded(&self, rounded: bool) {
        self.state.rounded.set(rounded);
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
