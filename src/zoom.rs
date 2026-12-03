//! Page zoom, remembered per site.

use gtk::{glib, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, time::Duration};
use webkit6::{WebView, prelude::*};

const LEVELS: [f64; 13] = [
    0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

#[derive(Clone, Copy)]
pub enum Change {
    In,
    Out,
    Reset,
}

fn path() -> PathBuf {
    glib::user_config_dir().join("nothing-browser/zoom.json")
}

thread_local! {
    static SITES: RefCell<Option<BTreeMap<String, f64>>> = const { RefCell::new(None) };
}

fn with_sites<T>(f: impl FnOnce(&mut BTreeMap<String, f64>) -> T) -> T {
    SITES.with(|sites| {
        let mut sites = sites.borrow_mut();
        let sites = sites.get_or_insert_with(|| {
            std::fs::read(path())
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default()
        });
        f(sites)
    })
}

fn save(sites: &BTreeMap<String, f64>) -> anyhow::Result<()> {
    let path = path();
    let directory = path.parent().expect("zoom directory");
    std::fs::create_dir_all(directory)?;
    let file = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer(file.as_file(), sites)?;
    file.persist(path)?;
    Ok(())
}

/// The key a zoom level is stored under: the page's host name.
fn site(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| url.host_str().map(str::to_owned))
        .flatten()
}

pub fn step(current: f64, change: Change) -> f64 {
    match change {
        Change::Reset => 1.0,
        Change::In => LEVELS
            .into_iter()
            .find(|level| *level > current + 0.001)
            .unwrap_or(LEVELS[LEVELS.len() - 1]),
        Change::Out => LEVELS
            .into_iter()
            .rev()
            .find(|level| *level < current - 0.001)
            .unwrap_or(LEVELS[0]),
    }
}

/// Restores the saved zoom level for the page the view has committed to.
pub fn restore(view: &WebView) {
    let level = view
        .uri()
        .and_then(|uri| site(&uri))
        .and_then(|site| with_sites(|sites| sites.get(&site).copied()))
        .unwrap_or(1.0);
    if (view.zoom_level() - level).abs() > f64::EPSILON {
        view.set_zoom_level(level);
    }
}

/// Changes the zoom level of a page and remembers it for the site.
pub fn change(view: &WebView, change: Change) -> f64 {
    let level = step(view.zoom_level(), change);
    view.set_zoom_level(level);
    if let Some(site) = view.uri().and_then(|uri| site(&uri)) {
        with_sites(|sites| {
            if (level - 1.0).abs() < f64::EPSILON {
                sites.remove(&site);
            } else {
                sites.insert(site, level);
            }
            if let Err(error) = save(sites) {
                eprintln!("Could not save zoom level: {error:#}");
            }
        });
    }
    level
}

/// A short-lived percentage shown over the page after the zoom changes.
pub struct Badge {
    pub widget: gtk::Revealer,
    label: gtk::Label,
    pending: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Badge {
    pub fn new() -> Self {
        let label = gtk::Label::new(None);
        label.add_css_class("zoom-badge");
        let widget = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(120)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .margin_top(10)
            .can_target(false)
            .child(&label)
            .build();
        Self {
            widget,
            label,
            pending: Default::default(),
        }
    }

    pub fn show(&self, level: f64) {
        self.label
            .set_label(&format!("{}%", (level * 100.).round() as i64));
        self.widget.set_reveal_child(true);
        if let Some(id) = self.pending.borrow_mut().take() {
            id.remove();
        }
        let slot = self.pending.clone();
        let widget = self.widget.downgrade();
        let id = glib::timeout_add_local_once(Duration::from_millis(1200), move || {
            slot.borrow_mut().take();
            if let Some(widget) = widget.upgrade() {
                widget.set_reveal_child(false);
            }
        });
        self.pending.replace(Some(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_levels() {
        assert_eq!(step(1.0, Change::In), 1.1);
        assert_eq!(step(1.0, Change::Out), 0.9);
        assert_eq!(step(1.05, Change::In), 1.1);
        assert_eq!(step(1.05, Change::Out), 1.0);
        assert_eq!(step(3.0, Change::In), 3.0);
        assert_eq!(step(0.3, Change::Out), 0.3);
        assert_eq!(step(2.0, Change::Reset), 1.0);
    }

    #[test]
    fn site_keys() {
        assert_eq!(
            site("https://example.org/a?b").as_deref(),
            Some("example.org")
        );
        assert_eq!(site("about:blank"), None);
    }
}
