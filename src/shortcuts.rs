//! Keyboard shortcuts: defaults, user overrides, and how they are applied.

use gtk::{gdk, gio, prelude::*};
use std::collections::BTreeMap;

pub struct Shortcut {
    pub action: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub defaults: &'static [&'static str],
}

const fn shortcut(
    action: &'static str,
    label: &'static str,
    category: &'static str,
    defaults: &'static [&'static str],
) -> Shortcut {
    Shortcut {
        action,
        label,
        category,
        defaults,
    }
}

pub const CATEGORIES: [&str; 4] = ["Navigation", "Tabs", "Page", "Window"];

pub const ALL: &[Shortcut] = &[
    shortcut("win.back", "Back", "Navigation", &["<Alt>Left"]),
    shortcut("win.forward", "Forward", "Navigation", &["<Alt>Right"]),
    shortcut("win.reload", "Reload", "Navigation", &["<Control>r", "F5"]),
    shortcut(
        "win.reload-hard",
        "Reload without cache",
        "Navigation",
        &["<Control><Shift>r", "<Control>F5"],
    ),
    shortcut(
        "win.address",
        "Focus address bar",
        "Navigation",
        &["<Control>l", "<Alt>d", "F6"],
    ),
    shortcut("win.new", "New tab", "Tabs", &["<Control>t"]),
    shortcut(
        "win.close",
        "Close tab",
        "Tabs",
        &["<Control>w", "<Control>F4"],
    ),
    shortcut(
        "win.reopen",
        "Reopen closed tab",
        "Tabs",
        &["<Control><Shift>t"],
    ),
    shortcut(
        "win.next-tab",
        "Next tab",
        "Tabs",
        &["<Control>Tab", "<Control>Page_Down"],
    ),
    shortcut(
        "win.previous-tab",
        "Previous tab",
        "Tabs",
        &[
            "<Control><Shift>Tab",
            "<Control><Shift>ISO_Left_Tab",
            "<Control>Page_Up",
        ],
    ),
    shortcut("win.tab-1", "Go to tab 1", "Tabs", &["<Control>1"]),
    shortcut("win.tab-2", "Go to tab 2", "Tabs", &["<Control>2"]),
    shortcut("win.tab-3", "Go to tab 3", "Tabs", &["<Control>3"]),
    shortcut("win.tab-4", "Go to tab 4", "Tabs", &["<Control>4"]),
    shortcut("win.tab-5", "Go to tab 5", "Tabs", &["<Control>5"]),
    shortcut("win.tab-6", "Go to tab 6", "Tabs", &["<Control>6"]),
    shortcut("win.tab-7", "Go to tab 7", "Tabs", &["<Control>7"]),
    shortcut("win.tab-8", "Go to tab 8", "Tabs", &["<Control>8"]),
    shortcut("win.last-tab", "Go to last tab", "Tabs", &["<Control>9"]),
    shortcut("win.find", "Find in page", "Page", &["<Control>f"]),
    shortcut("win.find-next", "Next match", "Page", &["<Control>g", "F3"]),
    shortcut(
        "win.find-previous",
        "Previous match",
        "Page",
        &["<Control><Shift>g", "<Shift>F3"],
    ),
    shortcut(
        "win.zoom-in",
        "Zoom in",
        "Page",
        &["<Control>plus", "<Control>equal", "<Control>KP_Add"],
    ),
    shortcut(
        "win.zoom-out",
        "Zoom out",
        "Page",
        &["<Control>minus", "<Control>KP_Subtract"],
    ),
    shortcut(
        "win.zoom-reset",
        "Actual size",
        "Page",
        &["<Control>0", "<Control>KP_0"],
    ),
    shortcut("win.print", "Print", "Page", &["<Control>p"]),
    shortcut(
        "win.inspector",
        "Web inspector",
        "Page",
        &["<Control><Shift>i", "F12"],
    ),
    shortcut("win.fullscreen", "Full screen", "Window", &["F11"]),
    shortcut("win.downloads", "Downloads", "Window", &["<Control>j"]),
    shortcut(
        "win.pin-dock",
        "Keep toolbar visible",
        "Window",
        &["<Control><Shift>b"],
    ),
    shortcut("win.preferences", "Settings", "Window", &["<Control>comma"]),
];

pub type Overrides = BTreeMap<String, Vec<String>>;

/// The accelerators currently bound to a shortcut.
pub fn effective(overrides: &Overrides, shortcut: &Shortcut) -> Vec<String> {
    overrides.get(shortcut.action).cloned().unwrap_or_else(|| {
        shortcut
            .defaults
            .iter()
            .map(|accel| (*accel).to_owned())
            .collect()
    })
}

pub fn apply(app: &gtk::Application, overrides: &Overrides) {
    for shortcut in ALL {
        let accels = effective(overrides, shortcut);
        let accels: Vec<&str> = accels.iter().map(String::as_str).collect();
        app.set_accels_for_action(shortcut.action, &accels);
    }
}

pub fn apply_to_default_app(overrides: &Overrides) {
    if let Some(app) = gio::Application::default().and_downcast::<gtk::Application>() {
        apply(&app, overrides);
    }
}

fn normalized(accel: &str) -> Option<(gdk::Key, gdk::ModifierType)> {
    let (key, mods) = gtk::accelerator_parse(accel)?;
    let key = if key == gdk::Key::ISO_Left_Tab {
        gdk::Key::Tab
    } else {
        key.to_lower()
    };
    Some((key, mods))
}

pub fn same(left: &str, right: &str) -> bool {
    normalized(left).is_some_and(|left| Some(left) == normalized(right))
}

/// A readable label such as "Ctrl+Shift+T", or "Off" for no shortcut.
pub fn label(accels: &[String]) -> String {
    let labels: Vec<String> = accels
        .iter()
        .filter(|accel| !accel.contains("ISO_Left_Tab"))
        .filter_map(gtk::accelerator_parse)
        .map(|(key, mods)| gtk::accelerator_get_label(key, mods).to_string())
        .collect();
    if labels.is_empty() {
        "Off".into()
    } else {
        labels.join("  ·  ")
    }
}

fn is_modifier(key: gdk::Key) -> bool {
    use gdk::Key;
    [
        Key::Shift_L,
        Key::Shift_R,
        Key::Control_L,
        Key::Control_R,
        Key::Alt_L,
        Key::Alt_R,
        Key::Meta_L,
        Key::Meta_R,
        Key::Super_L,
        Key::Super_R,
        Key::Hyper_L,
        Key::Hyper_R,
        Key::ISO_Level3_Shift,
        Key::Caps_Lock,
        Key::Num_Lock,
    ]
    .contains(&key)
}

fn is_function_key(key: gdk::Key) -> bool {
    use gtk::glib::translate::IntoGlib;
    (gdk::Key::F1.into_glib()..=gdk::Key::F24.into_glib()).contains(&key.into_glib())
}

pub enum Captured {
    /// Only modifiers so far; keep listening.
    Waiting,
    /// The key cannot be a shortcut on its own.
    Rejected,
    Accelerator(String),
}

/// Turns a key press into an accelerator name. Plain keys without a modifier
/// are rejected so that typing on a page keeps working, except F-keys.
pub fn capture(key: gdk::Key, state: gdk::ModifierType) -> Captured {
    if is_modifier(key) {
        return Captured::Waiting;
    }
    let mods = state
        & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK);
    let key = if key == gdk::Key::ISO_Left_Tab {
        gdk::Key::Tab
    } else {
        key.to_lower()
    };
    let bare = (mods - gdk::ModifierType::SHIFT_MASK).is_empty();
    if (bare && !is_function_key(key)) || !gtk::accelerator_valid(key, mods) {
        return Captured::Rejected;
    }
    Captured::Accelerator(gtk::accelerator_name(key, mods).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_unique_and_categorised() {
        let mut seen = std::collections::BTreeSet::new();
        for shortcut in ALL {
            assert!(seen.insert(shortcut.action), "{}", shortcut.action);
            assert!(CATEGORIES.contains(&shortcut.category));
            assert!(shortcut.action.starts_with("win."));
        }
    }

    #[test]
    fn defaults_do_not_collide() {
        let accels: Vec<&str> = ALL
            .iter()
            .flat_map(|s| s.defaults.iter().copied())
            .collect();
        for (index, accel) in accels.iter().enumerate() {
            for other in &accels[index + 1..] {
                assert!(!same(accel, other), "{accel} and {other}");
            }
        }
    }

    #[test]
    fn overrides_replace_defaults() {
        let reload = ALL.iter().find(|s| s.action == "win.reload").unwrap();
        let mut overrides = Overrides::new();
        assert_eq!(effective(&overrides, reload), ["<Control>r", "F5"]);
        overrides.insert("win.reload".into(), vec![]);
        assert!(effective(&overrides, reload).is_empty());
    }
}
