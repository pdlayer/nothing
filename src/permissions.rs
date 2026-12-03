//! Site permissions: camera, microphone, location, notifications and the
//! rest of what pages can ask for.
//!
//! WebKit asks through `WebView::permission-request`. Nothing answers from
//! remembered decisions when it can, and otherwise shows a prompt over the
//! page. Decisions are kept per origin in `permissions.json` and can be
//! forgotten in Settings. Screen sharing is never remembered.

use crate::chrome::{self, Icon};
use gtk::{glib, prelude::*};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
};
use webkit6::{PermissionRequest, WebView, prelude::*};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Kind {
    Location,
    Notifications,
    Camera,
    Microphone,
    Screen,
    Clipboard,
    PointerLock,
    ProtectedMedia,
    StorageAccess,
}

impl Kind {
    /// What the site wants, completing "example.com wants to …".
    fn request(self) -> &'static str {
        match self {
            Self::Location => "know your location",
            Self::Notifications => "show notifications",
            Self::Camera => "use your camera",
            Self::Microphone => "use your microphone",
            Self::Screen => "share your screen",
            Self::Clipboard => "read your clipboard",
            Self::PointerLock => "hide and lock your pointer",
            Self::ProtectedMedia => "play protected (DRM) content",
            Self::StorageAccess => "use its cookies on this site",
        }
    }

    /// Name in Settings.
    pub fn title(self) -> &'static str {
        match self {
            Self::Location => "Location",
            Self::Notifications => "Notifications",
            Self::Camera => "Camera",
            Self::Microphone => "Microphone",
            Self::Screen => "Screen sharing",
            Self::Clipboard => "Clipboard",
            Self::PointerLock => "Pointer lock",
            Self::ProtectedMedia => "Protected content",
            Self::StorageAccess => "Cross-site cookies",
        }
    }

    fn remembered(self) -> bool {
        self != Self::Screen
    }
}

pub type Store = BTreeMap<String, BTreeMap<Kind, bool>>;

fn path() -> PathBuf {
    glib::user_config_dir().join("nothing-browser/permissions.json")
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

fn with_store<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        let store = store.get_or_insert_with(|| {
            std::fs::read(path())
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default()
        });
        f(store)
    })
}

fn save(store: &Store) {
    let path = path();
    let result = (|| -> anyhow::Result<()> {
        let directory = path.parent().expect("config directory");
        std::fs::create_dir_all(directory)?;
        let file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer_pretty(file.as_file(), store)?;
        file.persist(&path)?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Could not save site permissions: {error:#}");
    }
}

/// `scheme://host[:port]` for web pages, which is what permissions belong to.
pub fn origin(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| url.origin().ascii_serialization())
        .filter(|origin| origin != "null")
}

/// A remembered answer: denied if any kind was denied, allowed if all were
/// allowed, otherwise unknown.
fn decision(origin: &str, kinds: &[Kind]) -> Option<bool> {
    with_store(|store| {
        let saved = store.get(origin)?;
        let answers: Vec<Option<bool>> =
            kinds.iter().map(|kind| saved.get(kind).copied()).collect();
        if answers.contains(&Some(false)) {
            Some(false)
        } else if answers.iter().all(|answer| *answer == Some(true)) {
            Some(true)
        } else {
            None
        }
    })
}

fn remember(origin: &str, kinds: &[Kind], allow: bool) {
    with_store(|store| {
        let entry = store.entry(origin.to_owned()).or_default();
        for kind in kinds.iter().filter(|kind| kind.remembered()) {
            entry.insert(*kind, allow);
        }
        save(store);
    });
}

pub fn all() -> Store {
    with_store(|store| store.clone())
}

pub fn forget(origin: &str) {
    with_store(|store| {
        store.remove(origin);
        save(store);
    });
}

/// Remembered notification decisions, for WebKit's
/// `initialize-notification-permissions`.
pub fn notification_origins() -> (Vec<String>, Vec<String>) {
    with_store(|store| {
        let mut allowed = Vec::new();
        let mut denied = Vec::new();
        for (origin, kinds) in store.iter() {
            match kinds.get(&Kind::Notifications) {
                Some(true) => allowed.push(origin.clone()),
                Some(false) => denied.push(origin.clone()),
                None => (),
            }
        }
        (allowed, denied)
    })
}

/// Tells WebKit which origins may show notifications before any page asks.
pub fn install_notification_permissions() {
    let Some(context) = webkit6::WebContext::default() else {
        return;
    };
    context.connect_initialize_notification_permissions(|context| {
        let (allowed, denied) = notification_origins();
        let allowed: Vec<_> = allowed
            .iter()
            .map(|o| webkit6::SecurityOrigin::for_uri(o))
            .collect();
        let denied: Vec<_> = denied
            .iter()
            .map(|o| webkit6::SecurityOrigin::for_uri(o))
            .collect();
        let allowed: Vec<_> = allowed.iter().collect();
        let denied: Vec<_> = denied.iter().collect();
        context.initialize_notification_permissions(&allowed, &denied);
    });
}

enum Classified {
    Ask(Vec<Kind>, String),
    Answer(bool),
}

fn classify(view: &WebView, request: &PermissionRequest) -> Classified {
    let Some(page) = view.uri().and_then(|uri| origin(&uri)) else {
        return Classified::Answer(false);
    };
    let kinds = if request.is::<webkit6::GeolocationPermissionRequest>() {
        vec![Kind::Location]
    } else if request.is::<webkit6::NotificationPermissionRequest>() {
        vec![Kind::Notifications]
    } else if let Some(media) = request.downcast_ref::<webkit6::UserMediaPermissionRequest>() {
        if webkit6::functions::user_media_permission_is_for_display_device(media) {
            vec![Kind::Screen]
        } else {
            let mut kinds = Vec::new();
            if media.is_for_video_device() {
                kinds.push(Kind::Camera);
            }
            if media.is_for_audio_device() {
                kinds.push(Kind::Microphone);
            }
            kinds
        }
    } else if request.type_().name() == "WebKitClipboardPermissionRequest" {
        // Matched by type name: the Rust type needs the v2_42 feature, which
        // would raise the minimum WebKitGTK version for this one request.
        vec![Kind::Clipboard]
    } else if request.is::<webkit6::PointerLockPermissionRequest>() {
        vec![Kind::PointerLock]
    } else if request.is::<webkit6::MediaKeySystemPermissionRequest>() {
        vec![Kind::ProtectedMedia]
    } else if let Some(access) =
        request.downcast_ref::<webkit6::WebsiteDataAccessPermissionRequest>()
    {
        // An embedded site asking for its own cookies on this page.
        let Some(requesting) = access.requesting_domain() else {
            return Classified::Answer(false);
        };
        return Classified::Ask(vec![Kind::StorageAccess], format!("https://{requesting}"));
    } else if request.is::<webkit6::DeviceInfoPermissionRequest>() {
        // Device names for enumerateDevices(): only for sites already
        // allowed to use the camera or microphone, without asking.
        return Classified::Answer(
            decision(&page, &[Kind::Camera]) == Some(true)
                || decision(&page, &[Kind::Microphone]) == Some(true),
        );
    } else {
        return Classified::Answer(false);
    };
    if kinds.is_empty() {
        return Classified::Answer(false);
    }
    Classified::Ask(kinds, page)
}

struct Pending {
    view: glib::WeakRef<WebView>,
    request: PermissionRequest,
    kinds: Vec<Kind>,
    origin: String,
}

/// The prompt shown over the page. One request at a time, for the tab in
/// front; requests from background tabs wait until their tab is shown.
pub struct Prompt {
    pub widget: gtk::Revealer,
    message: gtk::Label,
    remember: gtk::Switch,
    remember_row: gtk::Box,
    queue: RefCell<Vec<Pending>>,
    active: RefCell<glib::WeakRef<WebView>>,
}

impl Prompt {
    pub fn new() -> Rc<Self> {
        let message = gtk::Label::new(None);
        message.set_xalign(0.);
        message.set_wrap(true);
        message.set_max_width_chars(40);
        message.add_css_class("permission-message");
        let remember = gtk::Switch::builder()
            .active(true)
            .valign(gtk::Align::Center)
            .build();
        remember.update_property(&[gtk::accessible::Property::Label("Remember for this site")]);
        let remember_label = gtk::Label::new(Some("Remember for this site"));
        remember_label.set_xalign(0.);
        remember_label.set_hexpand(true);
        remember_label.add_css_class("dim-label");
        let remember_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        remember_row.append(&remember_label);
        remember_row.append(&remember);
        let block = gtk::Button::with_label("Block");
        block.add_css_class("permission-block");
        let allow = gtk::Button::with_label("Allow");
        allow.add_css_class("permission-allow");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::End);
        actions.append(&block);
        actions.append(&allow);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
        card.add_css_class("permission-prompt");
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        heading.append(&chrome::glyph(Icon::Site));
        heading.append(&message);
        card.append(&heading);
        card.append(&remember_row);
        card.append(&actions);
        let widget = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .transition_duration(160)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .margin_top(10)
            .child(&card)
            .build();
        let prompt = Rc::new(Self {
            widget,
            message,
            remember,
            remember_row,
            queue: Default::default(),
            active: Default::default(),
        });
        let weak = Rc::downgrade(&prompt);
        allow.connect_clicked(move |_| {
            if let Some(prompt) = weak.upgrade() {
                prompt.answer(true);
            }
        });
        let weak = Rc::downgrade(&prompt);
        block.connect_clicked(move |_| {
            if let Some(prompt) = weak.upgrade() {
                prompt.answer(false);
            }
        });
        prompt
    }

    /// Handles a request: answers it from remembered decisions or queues a
    /// prompt. Always returns true, since every request gets an answer.
    pub fn handle(
        &self,
        view: &WebView,
        request: &PermissionRequest,
        active: Option<WebView>,
    ) -> bool {
        match classify(view, request) {
            Classified::Answer(true) => request.allow(),
            Classified::Answer(false) => request.deny(),
            Classified::Ask(kinds, origin) => match decision(&origin, &kinds) {
                Some(true) => request.allow(),
                Some(false) => request.deny(),
                None => {
                    self.queue.borrow_mut().push(Pending {
                        view: view.downgrade(),
                        request: request.clone(),
                        kinds,
                        origin,
                    });
                    self.show_for(active);
                }
            },
        }
        true
    }

    /// Denies what a page asked for once it navigates away.
    pub fn drop_for(&self, view: &WebView, active: Option<WebView>) {
        let mut stale = Vec::new();
        self.queue.borrow_mut().retain(|pending| {
            let keep = pending
                .view
                .upgrade()
                .is_some_and(|candidate| &candidate != view);
            if !keep {
                stale.push(pending.request.clone());
            }
            keep
        });
        for request in stale {
            request.deny();
        }
        self.show_for(active);
    }

    /// Shows the first request from the tab in front, or hides the prompt.
    pub fn show_for(&self, active: Option<WebView>) {
        self.queue
            .borrow_mut()
            .retain(|pending| pending.view.upgrade().is_some());
        self.active.replace(
            active
                .as_ref()
                .map(|view| view.downgrade())
                .unwrap_or_default(),
        );
        let queue = self.queue.borrow();
        let Some(pending) = queue
            .iter()
            .find(|pending| pending.view.upgrade().is_some() && pending.view.upgrade() == active)
        else {
            self.widget.set_reveal_child(false);
            return;
        };
        let host = url::Url::parse(&pending.origin)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| pending.origin.clone());
        let wants: Vec<&str> = pending.kinds.iter().map(|kind| kind.request()).collect();
        self.message
            .set_label(&format!("{host} wants to {}", wants.join(" and ")));
        self.remember_row
            .set_visible(pending.kinds.iter().any(|kind| kind.remembered()));
        self.remember.set_active(true);
        self.widget.set_reveal_child(true);
    }

    fn answer(&self, allow: bool) {
        let active = self.active.borrow().upgrade();
        let pending = {
            let mut queue = self.queue.borrow_mut();
            let index = queue.iter().position(|pending| {
                pending.view.upgrade().is_some() && pending.view.upgrade() == active
            });
            index.map(|index| queue.remove(index))
        };
        if let Some(pending) = pending {
            if self.remember.is_active() {
                remember(&pending.origin, &pending.kinds, allow);
            }
            if allow {
                pending.request.allow();
            } else {
                pending.request.deny();
            }
        }
        self.show_for(active);
    }
}

/// Settings section listing remembered decisions, with a way to forget them.
pub fn settings_section() -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.add_css_class("preferences-card");
    let label = gtk::Label::new(Some("Site permissions"));
    label.set_xalign(0.);
    section.append(&label);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("preferences-shortcuts");
    let empty = gtk::Label::new(Some("No site has asked for a permission yet."));
    empty.set_xalign(0.);
    empty.add_css_class("dim-label");
    let store = all();
    let origins: BTreeSet<&String> = store.keys().collect();
    for origin in origins {
        let kinds = &store[origin];
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("shortcut-row");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_margin_top(6);
        text.set_margin_bottom(6);
        let host = url::Url::parse(origin)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| origin.clone());
        let name = gtk::Label::new(Some(&host));
        name.set_xalign(0.);
        let summary: Vec<String> = kinds
            .iter()
            .map(|(kind, allowed)| {
                format!(
                    "{}: {}",
                    kind.title(),
                    if *allowed { "allowed" } else { "blocked" }
                )
            })
            .collect();
        let detail = gtk::Label::new(Some(&summary.join(" · ")));
        detail.set_xalign(0.);
        detail.set_wrap(true);
        detail.add_css_class("dim-label");
        text.append(&name);
        text.append(&detail);
        let reset = gtk::Button::with_label("Forget");
        reset.add_css_class("shortcut-reset");
        reset.set_valign(gtk::Align::Center);
        let origin = origin.clone();
        let weak_row = row.downgrade();
        let weak_list = list.downgrade();
        let weak_empty = empty.downgrade();
        reset.connect_clicked(move |_| {
            forget(&origin);
            if let (Some(row), Some(list)) = (weak_row.upgrade(), weak_list.upgrade()) {
                list.remove(&row);
                if list.first_child().is_none() {
                    list.set_visible(false);
                    if let Some(empty) = weak_empty.upgrade() {
                        empty.set_visible(true);
                    }
                }
            }
        });
        row.append(&text);
        row.append(&reset);
        list.append(&row);
    }
    let has_rows = list.first_child().is_some();
    list.set_visible(has_rows);
    empty.set_visible(!has_rows);
    section.append(&list);
    section.append(&empty);
    let hint = gtk::Label::new(Some(
        "Forgetting a site makes it ask again. Notification changes apply to pages opened after a restart.",
    ));
    hint.set_xalign(0.);
    hint.set_wrap(true);
    hint.set_max_width_chars(52);
    hint.add_css_class("dim-label");
    section.append(&hint);
    section
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_scheme_host_port() {
        assert_eq!(
            origin("https://Example.org/a?b").as_deref(),
            Some("https://example.org")
        );
        assert_eq!(
            origin("http://localhost:8080/").as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(origin("about:blank"), None);
        assert_eq!(origin("file:///tmp/x"), None);
    }
}
