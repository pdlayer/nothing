//! Frosted glass, after the Lucent theme of Nothing OS 5 and Android 17's
//! blur: the compositor blurs what is behind the window, and on top of that
//! each glass surface gets a tint in the theme's glass colour and a soft rim
//! along its top edge. As in Lucent, the frost comes from the blur alone.

use gtk::{gdk, gsk, prelude::*};

/// Fills `shape` with frosted glass: `tint` is the opacity of the black
/// underneath, `opacity` fades the whole surface for animations.
pub fn paint(snapshot: &gtk::Snapshot, shape: &gsk::RoundedRect, tint: f32, opacity: f32) {
    let rect = shape.bounds();
    snapshot.push_rounded_clip(shape);
    let (r, g, b) = crate::theme::glass();
    let tint = (tint + crate::theme::glass_boost()).min(0.9);
    snapshot.append_color(&gdk::RGBA::new(r, g, b, tint * opacity), rect);
    snapshot.pop();
}

/// The bright rim along the top edge and the faint outline around it.
pub fn rim(snapshot: &gtk::Snapshot, shape: &gsk::RoundedRect, opacity: f32) {
    snapshot.append_inset_shadow(
        shape,
        &gdk::RGBA::new(1., 1., 1., 0.07 * opacity),
        0.,
        1.,
        0.,
        0.,
    );
    let (r, g, b) = crate::theme::ink();
    let edge = gdk::RGBA::new(r as f32, g as f32, b as f32, 0.06 * opacity);
    snapshot.append_border(shape, &[1.; 4], &[edge; 4]);
}
