//! Frosted glass, after the Lucent theme of Nothing OS 5 and Android 17's
//! blur: the compositor blurs what is behind the window, and on top of that
//! each glass surface gets a black tint (dark themes tint with black, not
//! white haze), a barely visible grain, and a soft rim along its top edge.
//! The frost itself comes from the blur; the grain only keeps large dark
//! areas from looking like flat plastic.

use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::OnceCell;

/// 128 px tile of monochrome grain with at most 3% opacity.
const GRAIN: &[u8] = include_bytes!("../assets/frost/grain.png");
const TILE: f32 = 128.;

thread_local! {
    static TEXTURE: OnceCell<Option<gdk::Texture>> = const { OnceCell::new() };
}

fn grain() -> Option<gdk::Texture> {
    TEXTURE.with(|cell| {
        cell.get_or_init(|| gdk::Texture::from_bytes(&glib::Bytes::from_static(GRAIN)).ok())
            .clone()
    })
}

/// File URL of the grain tile for the style sheet, written to the cache
/// once. None if it cannot be written; the glass then has no grain.
pub fn grain_url() -> Option<String> {
    let directory = glib::user_cache_dir().join("nothing-browser/frost");
    let path = directory.join("grain.png");
    let current = std::fs::read(&path).is_ok_and(|existing| existing == GRAIN);
    if !current {
        std::fs::create_dir_all(&directory).ok()?;
        let file = tempfile::NamedTempFile::new_in(&directory).ok()?;
        std::fs::write(file.path(), GRAIN).ok()?;
        file.persist(&path).ok()?;
    }
    glib::filename_to_uri(&path, None).ok().map(String::from)
}

/// Fills `shape` with frosted glass: `tint` is the opacity of the black
/// underneath, `opacity` fades the whole surface for animations.
pub fn paint(snapshot: &gtk::Snapshot, shape: &gsk::RoundedRect, tint: f32, opacity: f32) {
    let rect = shape.bounds();
    snapshot.push_rounded_clip(shape);
    let (r, g, b) = crate::theme::glass();
    let tint = (tint + crate::theme::glass_boost()).min(0.9);
    snapshot.append_color(&gdk::RGBA::new(r, g, b, tint * opacity), rect);
    if let Some(grain) = grain() {
        snapshot.push_opacity(f64::from(opacity));
        snapshot.push_repeat(
            rect,
            Some(&graphene::Rect::new(rect.x(), rect.y(), TILE, TILE)),
        );
        snapshot.append_texture(&grain, &graphene::Rect::new(rect.x(), rect.y(), TILE, TILE));
        snapshot.pop();
        snapshot.pop();
    }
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
