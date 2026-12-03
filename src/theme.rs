//! Light and dark appearance.
//!
//! Dark follows Nothing OS 5's dark mode: dark grey (#1b1b1b) rather than
//! pure black. Light uses N-Grey #f2f2ee as the base. The style sheet defines
//! the palette as CSS variables at the top of chrome.css and the `light`
//! class redefines them; widgets that draw themselves read the current
//! appearance from here.
//!
//! "System" follows the desktop's colour scheme through the settings portal
//! (org.freedesktop.appearance color-scheme) and changes live with it.

use gtk::{gio, glib, prelude::*};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

thread_local! {
    static CHOSEN: Cell<Appearance> = const { Cell::new(Appearance::System) };
    static SYSTEM_LIGHT: Cell<bool> = const { Cell::new(false) };
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    static PORTAL: std::cell::OnceCell<Option<gio::DBusProxy>> = const { std::cell::OnceCell::new() };
}

/// Whether the light appearance is in use.
pub fn light() -> bool {
    LIGHT.with(Cell::get)
}

/// Colour for lines and marks drawn over the chrome: white on dark, black
/// on light.
pub fn ink() -> (f64, f64, f64) {
    if light() { (0., 0., 0.) } else { (1., 1., 1.) }
}

/// The window's base colour.
pub fn base() -> (f32, f32, f32) {
    if light() {
        (242. / 255., 242. / 255., 238. / 255.)
    } else {
        (27. / 255., 27. / 255., 27. / 255.)
    }
}

/// Raised surfaces such as panels when there is no glass.
pub fn surface() -> (f32, f32, f32) {
    if light() {
        (251. / 255., 251. / 255., 249. / 255.)
    } else {
        (35. / 255., 35. / 255., 35. / 255.)
    }
}

/// Colour of the tint over the blur on glass surfaces.
pub fn glass() -> (f32, f32, f32) {
    if light() {
        (246. / 255., 246. / 255., 242. / 255.)
    } else {
        (27. / 255., 27. / 255., 27. / 255.)
    }
}

/// Extra tint opacity on light glass, which needs more body to stay
/// readable over a dark desktop.
pub fn glass_boost() -> f32 {
    if light() { 0.2 } else { 0. }
}

/// Sets the chosen appearance and applies it to every browser window.
pub fn set(appearance: Appearance) {
    CHOSEN.with(|chosen| chosen.set(appearance));
    if appearance == Appearance::System {
        watch_system();
    }
    refresh();
}

fn refresh() {
    let light = match CHOSEN.with(Cell::get) {
        Appearance::System => SYSTEM_LIGHT.with(Cell::get),
        Appearance::Light => true,
        Appearance::Dark => false,
    };
    LIGHT.with(|cell| cell.set(light));
    for window in gtk::Window::list_toplevels() {
        if !window.has_css_class("nothing-window") {
            continue;
        }
        if light {
            window.add_css_class("light");
        } else {
            window.remove_css_class("light");
        }
        redraw(&window);
    }
}

/// Widgets that draw themselves keep their last frame until asked again.
fn redraw(widget: &gtk::Widget) {
    widget.queue_draw();
    let mut child = widget.first_child();
    while let Some(current) = child {
        redraw(&current);
        child = current.next_sibling();
    }
}

/// 1 is prefer-dark, 2 prefer-light, 0 no preference (dark here).
fn read_scheme(value: &glib::Variant) -> Option<bool> {
    let mut value = value.clone();
    while let Some(inner) = value.as_variant() {
        value = inner;
    }
    value.get::<u32>().map(|scheme| scheme == 2)
}

fn watch_system() {
    PORTAL.with(|portal| {
        portal.get_or_init(|| {
            let proxy = gio::DBusProxy::for_bus_sync(
                gio::BusType::Session,
                gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES,
                None,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings",
                gio::Cancellable::NONE,
            )
            .ok()?;
            let current = proxy
                .call_sync(
                    "ReadOne",
                    Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
                    gio::DBusCallFlags::NONE,
                    500,
                    gio::Cancellable::NONE,
                )
                .or_else(|_| {
                    proxy.call_sync(
                        "Read",
                        Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
                        gio::DBusCallFlags::NONE,
                        500,
                        gio::Cancellable::NONE,
                    )
                })
                .ok();
            if let Some(light) = current.and_then(|reply| read_scheme(&reply.child_value(0))) {
                SYSTEM_LIGHT.with(|cell| cell.set(light));
            }
            proxy.connect_local("g-signal", false, |args| {
                let signal = args.get(2)?.get::<String>().ok()?;
                let parameters = args.get(3)?.get::<glib::Variant>().ok()?;
                if signal == "SettingChanged" && parameters.n_children() == 3 {
                    let namespace = parameters.child_value(0).get::<String>();
                    let key = parameters.child_value(1).get::<String>();
                    if namespace.as_deref() == Some("org.freedesktop.appearance")
                        && key.as_deref() == Some("color-scheme")
                        && let Some(light) = read_scheme(&parameters.child_value(2))
                    {
                        SYSTEM_LIGHT.with(|cell| cell.set(light));
                        refresh();
                    }
                }
                None
            });
            Some(proxy)
        });
    });
}
