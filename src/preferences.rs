use anyhow::{Context, Result, ensure};
use gtk::{glib, prelude::*};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Serialize)]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
}

impl SearchEngine {
    const ALL: [Self; 3] = [Self::DuckDuckGo, Self::Google, Self::Bing];
    const LABELS: [&str; 3] = ["DuckDuckGo", "Google", "Bing"];

    pub fn search(self, query: &str) -> String {
        let endpoint = match self {
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::Google => "https://www.google.com/search",
            Self::Bing => "https://www.bing.com/search",
        };
        url::Url::parse_with_params(endpoint, [("q", query)])
            .expect("valid search endpoint")
            .into()
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub search: SearchEngine,
    pub startup_page: String,
    /// Load pages over HTTPS and ask before falling back to HTTP.
    pub https_only: bool,
    /// Send Global Privacy Control with every request. On by default: it
    /// is legally meaningful in some places, and enough browsers send it
    /// (Brave, DuckDuckGo, LibreWolf, Firefox with the setting on) that it
    /// adds little to the fingerprint. Read from the earlier combined
    /// setting too.
    #[serde(alias = "privacy_signals")]
    pub gpc: bool,
    /// Send Do Not Track. Separate from GPC because DNT is rarely sent any
    /// more and adds to the browser's fingerprint.
    pub dnt: bool,
    pub cookies: crate::privacy::CookiePolicy,
    pub dns: crate::dns::DnsSettings,
    /// Keyboard shortcuts changed from their defaults, by action name.
    pub shortcuts: crate::shortcuts::Overrides,
    /// Light, dark, or following the desktop.
    pub appearance: crate::theme::Appearance,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            search: SearchEngine::default(),
            startup_page: String::new(),
            https_only: false,
            gpc: true,
            dnt: false,
            cookies: crate::privacy::CookiePolicy::default(),
            dns: crate::dns::DnsSettings::default(),
            shortcuts: crate::shortcuts::Overrides::default(),
            appearance: crate::theme::Appearance::default(),
        }
    }
}

impl Preferences {
    pub fn signals(&self) -> crate::privacy::Signals {
        crate::privacy::Signals {
            gpc: self.gpc,
            dnt: self.dnt,
        }
    }

    fn path() -> PathBuf {
        glib::user_config_dir().join("nothing-browser/preferences.json")
    }

    pub fn load() -> Result<Self> {
        match std::fs::read(Self::path()) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).context("Invalid browser preferences")?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn save(&self) -> Result<()> {
        let path = Self::path();
        let directory = path.parent().expect("preferences directory");
        std::fs::create_dir_all(directory)?;
        let file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.persist(path)?;
        Ok(())
    }

    pub fn page(state: Rc<RefCell<Self>>, on_saved: Rc<dyn Fn()>) -> gtk::Box {
        let general = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let privacy = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let network = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 24);
        panel.add_css_class("preferences-content");
        panel.set_halign(gtk::Align::Center);
        panel.set_width_request(460);
        panel.set_margin_top(48);
        panel.set_margin_bottom(32);
        panel.set_margin_start(32);
        panel.set_margin_end(32);
        let heading = gtk::Label::new(Some(PAGES[0].1));
        heading.set_xalign(0.);
        heading.add_css_class("preferences-heading");
        panel.append(&heading);

        let search = gtk::Box::new(gtk::Orientation::Vertical, 8);
        search.add_css_class("preferences-card");
        let label = gtk::Label::new(Some("Default search engine"));
        label.set_xalign(0.);
        search.append(&label);
        let track = gtk::Box::new(gtk::Orientation::Vertical, 0);
        track.add_css_class("preferences-engines");
        let engines = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        engines.set_homogeneous(true);
        let selected = Rc::new(std::cell::Cell::new(state.borrow().search));
        let indicator = gtk::DrawingArea::new();
        indicator.set_can_target(false);
        let position = Rc::new(std::cell::Cell::new(f64::from(selected.get() as u32)));
        let tick = Rc::new(RefCell::new(None::<gtk::TickCallbackId>));
        let current = position.clone();
        indicator.set_draw_func(move |_, cr, width, height| {
            if width <= 4 || height < 12 {
                return;
            }
            let segment = (f64::from(width) - 4.) / 3.;
            let x = current.get() * (segment + 2.);
            let bottom = f64::from(height);
            let right = x + segment;
            let radius = bottom / 2.;
            let quarter = std::f64::consts::FRAC_PI_2;
            cr.arc(right - radius, radius, radius, -quarter, 0.);
            cr.arc(right - radius, bottom - radius, radius, 0., quarter);
            cr.arc(x + radius, bottom - radius, radius, quarter, quarter * 2.);
            cr.arc(x + radius, radius, radius, quarter * 2., quarter * 3.);
            cr.close_path();
            // A raised pill on the field track, as in Nothing OS 5's
            // segmented controls: white on light, a lighter grey on dark.
            if crate::theme::light() {
                cr.set_source_rgb(1., 1., 1.);
            } else {
                cr.set_source_rgb(0.267, 0.267, 0.267);
            }
            let _ = cr.fill();
        });
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&indicator));
        overlay.add_overlay(&engines);
        overlay.set_measure_overlay(&engines, true);
        track.append(&overlay);
        let mut first: Option<gtk::ToggleButton> = None;
        for (index, engine) in SearchEngine::ALL.into_iter().enumerate() {
            let choice = gtk::ToggleButton::with_label(SearchEngine::LABELS[index]);
            choice.set_focus_on_click(false);
            if let Some(first) = &first {
                choice.set_group(Some(first));
            } else {
                first = Some(choice.clone());
            }
            choice.set_active(index == selected.get() as usize);
            let selected = selected.clone();
            let position = position.clone();
            let indicator = indicator.downgrade();
            let tick = tick.clone();
            choice.connect_toggled(move |choice| {
                if !choice.is_active() {
                    return;
                }
                selected.set(engine);
                let Some(indicator) = indicator.upgrade() else {
                    return;
                };
                if let Some(previous) = tick.borrow_mut().take() {
                    previous.remove();
                }
                let destination = index as f64;
                if !indicator.settings().is_gtk_enable_animations() {
                    position.set(destination);
                    indicator.queue_draw();
                    return;
                }
                let start = position.get();
                let position = position.clone();
                let started = std::time::Instant::now();
                let active = tick.clone();
                let id = indicator.add_tick_callback(move |indicator, _| {
                    let elapsed = (started.elapsed().as_secs_f64() / 0.17).min(1.);
                    let ease = 1. - (1. - elapsed).powi(3);
                    position.set(start + (destination - start) * ease);
                    indicator.queue_draw();
                    if elapsed >= 1. {
                        active.borrow_mut().take();
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                });
                tick.replace(Some(id));
            });
            engines.append(&choice);
        }
        search.append(&track);
        general.append(&search);

        let startup = gtk::Entry::builder()
            .placeholder_text("https://example.com")
            .text(&state.borrow().startup_page)
            .hexpand(true)
            .build();
        startup.add_css_class("preferences-address");
        crate::text_effect::attach(&startup);
        let label = gtk::Label::new(Some("Open on startup"));
        label.set_xalign(0.);
        startup.update_property(&[gtk::accessible::Property::Label("Open on startup")]);
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("preferences-card");
        section.append(&label);
        section.append(&startup);
        let hint = gtk::Label::new(Some("Leave blank to open a new tab."));
        hint.set_xalign(0.);
        hint.add_css_class("dim-label");
        section.append(&hint);
        general.append(&section);

        // Appearance applies and is saved as soon as it is picked.
        let appearance_labels: Vec<&'static str> = crate::theme::Appearance::ALL
            .iter()
            .map(|appearance| appearance.label())
            .collect();
        let saved_appearance = state.borrow().appearance;
        let appearance_menu = {
            let state = state.clone();
            dropdown(
                &appearance_labels,
                crate::theme::Appearance::ALL
                    .iter()
                    .position(|appearance| *appearance == saved_appearance)
                    .unwrap_or(0),
                Rc::new(move |index| {
                    let Some(appearance) = crate::theme::Appearance::ALL.get(index).copied() else {
                        return;
                    };
                    crate::theme::set(appearance);
                    state.borrow_mut().appearance = appearance;
                    if let Err(error) = state.borrow().save() {
                        eprintln!("Could not save the appearance: {error}");
                    }
                }),
            )
        };
        appearance_menu.update_property(&[gtk::accessible::Property::Label("Appearance")]);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some("Appearance"));
        label.set_xalign(0.);
        label.set_hexpand(true);
        row.append(&label);
        row.append(&appearance_menu);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("preferences-card");
        card.append(&row);
        general.append(&card);

        let https_only = gtk::Switch::builder()
            .valign(gtk::Align::Center)
            .active(state.borrow().https_only)
            .valign(gtk::Align::Center)
            .build();
        https_only.update_property(&[gtk::accessible::Property::Label("HTTPS-only mode")]);
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("preferences-card");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some("HTTPS-only mode"));
        label.set_xalign(0.);
        label.set_hexpand(true);
        row.append(&label);
        row.append(&https_only);
        section.append(&row);
        let hint = gtk::Label::new(Some(
            "Upgrade every page to HTTPS. If a site has no secure version, Nothing asks before opening it over HTTP.",
        ));
        hint.set_xalign(0.);
        hint.set_wrap(true);
        hint.set_max_width_chars(52);
        hint.add_css_class("dim-label");
        section.append(&hint);
        privacy.append(&section);

        let switch_row = |title: &str, active: bool, hint: &str| {
            let switch = gtk::Switch::builder()
                .valign(gtk::Align::Center)
                .active(active)
                .valign(gtk::Align::Center)
                .build();
            switch.update_property(&[gtk::accessible::Property::Label(title)]);
            let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
            section.add_css_class("preferences-card");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let label = gtk::Label::new(Some(title));
            label.set_xalign(0.);
            label.set_hexpand(true);
            row.append(&label);
            row.append(&switch);
            section.append(&row);
            let hint = gtk::Label::new(Some(hint));
            hint.set_xalign(0.);
            hint.set_wrap(true);
            hint.set_max_width_chars(52);
            hint.add_css_class("dim-label");
            section.append(&hint);
            (switch, section)
        };
        let (gpc, section) = switch_row(
            "Global Privacy Control",
            state.borrow().gpc,
            "Tells sites not to sell or share your data (Sec-GPC). In some places this is a legally binding opt-out; elsewhere sites decide whether to honour it.",
        );
        privacy.append(&section);
        let (dnt, section) = switch_row(
            "Do Not Track",
            state.borrow().dnt,
            "The older request not to be tracked (DNT). Sites almost never honour it, and since few browsers still send it, it makes you easier to fingerprint. Global Privacy Control is usually the better choice.",
        );
        privacy.append(&section);

        let cookie_choice = Rc::new(std::cell::Cell::new(
            crate::privacy::CookiePolicy::ALL
                .iter()
                .position(|policy| *policy == state.borrow().cookies)
                .unwrap_or(1),
        ));
        let cookie_hint = gtk::Label::new(Some(state.borrow().cookies.hint()));
        cookie_hint.set_xalign(0.);
        cookie_hint.set_wrap(true);
        cookie_hint.set_max_width_chars(52);
        cookie_hint.add_css_class("dim-label");
        let on_cookies: LateCallback = Default::default();
        let cookie_labels: Vec<&'static str> = crate::privacy::CookiePolicy::ALL
            .iter()
            .map(|policy| policy.label())
            .collect();
        let cookie_menu = {
            let chosen = cookie_choice.clone();
            let hint = cookie_hint.downgrade();
            let on_cookies = on_cookies.clone();
            dropdown(
                &cookie_labels,
                cookie_choice.get(),
                Rc::new(move |index| {
                    chosen.set(index);
                    if let (Some(hint), Some(policy)) =
                        (hint.upgrade(), crate::privacy::CookiePolicy::ALL.get(index))
                    {
                        hint.set_label(policy.hint());
                    }
                    let callback = on_cookies.borrow().clone();
                    if let Some(callback) = callback {
                        callback();
                    }
                }),
            )
        };
        cookie_menu.update_property(&[gtk::accessible::Property::Label("Cookies")]);
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("preferences-card");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some("Cookies and tracking"));
        label.set_xalign(0.);
        label.set_hexpand(true);
        row.append(&label);
        row.append(&cookie_menu);
        section.append(&row);
        section.append(&cookie_hint);
        privacy.append(&section);
        privacy.append(&crate::permissions::settings_section());
        let selected_cookies = {
            let chosen = cookie_choice.clone();
            move || {
                crate::privacy::CookiePolicy::ALL
                    .get(chosen.get())
                    .copied()
                    .unwrap_or_default()
            }
        };

        let saved_dns = state.borrow().dns.clone();
        let labels: Vec<&str> = crate::dns::Provider::ALL
            .iter()
            .map(|provider| provider.label())
            .collect();
        let chosen = Rc::new(std::cell::Cell::new(
            crate::dns::Provider::ALL
                .iter()
                .position(|candidate| *candidate == saved_dns.provider)
                .unwrap_or(0),
        ));
        // Set once the rest of the page exists.
        let on_provider: LateCallback = Default::default();
        let provider = {
            let chosen = chosen.clone();
            let on_provider = on_provider.clone();
            dropdown(
                &labels,
                chosen.get(),
                Rc::new(move |index| {
                    chosen.set(index);
                    let callback = on_provider.borrow().clone();
                    if let Some(callback) = callback {
                        callback();
                    }
                }),
            )
        };
        provider.update_property(&[gtk::accessible::Property::Label("DNS server")]);
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("preferences-card");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some("DNS server"));
        label.set_xalign(0.);
        label.set_hexpand(true);
        row.append(&label);
        row.append(&provider);
        section.append(&row);
        let encrypted = gtk::Switch::builder()
            .valign(gtk::Align::Center)
            .active(saved_dns.encrypted)
            .valign(gtk::Align::Center)
            .build();
        encrypted.update_property(&[gtk::accessible::Property::Label("DNS over HTTPS")]);
        let encrypted_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let label = gtk::Label::new(Some("DNS over HTTPS"));
        label.set_xalign(0.);
        label.set_hexpand(true);
        encrypted_row.append(&label);
        encrypted_row.append(&encrypted);
        section.append(&encrypted_row);
        let custom = gtk::Entry::builder()
            .text(&saved_dns.custom)
            .hexpand(true)
            .build();
        custom.add_css_class("preferences-address");
        crate::text_effect::attach(&custom);
        custom.update_property(&[gtk::accessible::Property::Label("Custom DNS server")]);
        section.append(&custom);
        let dns_hint = gtk::Label::new(None);
        dns_hint.set_xalign(0.);
        dns_hint.set_wrap(true);
        dns_hint.set_max_width_chars(52);
        dns_hint.add_css_class("dim-label");
        section.append(&dns_hint);
        network.append(&section);
        let selected_provider = {
            let chosen = chosen.clone();
            move || {
                crate::dns::Provider::ALL
                    .get(chosen.get())
                    .copied()
                    .unwrap_or_default()
            }
        };
        let layout_dns = {
            let selected_provider = selected_provider.clone();
            let encrypted_row = encrypted_row.downgrade();
            let encrypted = encrypted.downgrade();
            let custom = custom.downgrade();
            let dns_hint = dns_hint.downgrade();
            Rc::new(move || {
                let (Some(encrypted_row), Some(encrypted), Some(custom), Some(dns_hint)) = (
                    encrypted_row.upgrade(),
                    encrypted.upgrade(),
                    custom.upgrade(),
                    dns_hint.upgrade(),
                ) else {
                    return;
                };
                let provider = selected_provider();
                let system = provider == crate::dns::Provider::System;
                let is_custom = provider == crate::dns::Provider::Custom;
                encrypted_row.set_visible(!system);
                custom.set_visible(is_custom);
                custom.set_placeholder_text(Some(if encrypted.is_active() {
                    "https://dns.example/dns-query"
                } else {
                    "1.1.1.1, 9.9.9.9"
                }));
                dns_hint.set_label(if system {
                    "Pages use the resolver configured on this computer."
                } else if encrypted.is_active() {
                    "Page lookups are encrypted and sent to this provider over HTTPS."
                } else {
                    "Page lookups are sent unencrypted to this provider."
                });
            })
        };
        layout_dns();

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let status = gtk::Label::new(None);
        status.set_wrap(true);
        status.add_css_class("preferences-error");
        status.set_xalign(0.);
        status.set_hexpand(true);
        let save = gtk::Button::with_label("Save");
        save.add_css_class("preferences-save");
        save.set_sensitive(false);
        save.set_focus_on_click(false);
        actions.append(&status);
        actions.append(&save);
        // Pages switch instantly and fade in with CSS. A sliding stack drew the
        // outgoing and incoming pages over each other and relaid them out on
        // every frame.
        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::None)
            .vhomogeneous(false)
            .build();
        let keys = shortcuts_page(state.clone());
        for ((name, title), page) in PAGES.iter().zip([&general, &privacy, &network, &keys]) {
            page.add_css_class("preferences-page");
            stack.add_titled(page, Some(name), title);
        }
        panel.append(&stack);
        panel.append(&actions);
        let refresh = {
            let state = state.clone();
            let selected = selected.clone();
            let startup = startup.downgrade();
            let save = save.downgrade();
            let status = status.downgrade();
            let https_only = https_only.downgrade();
            let gpc = gpc.downgrade();
            let selected_cookies = selected_cookies.clone();
            let dnt = dnt.downgrade();
            let encrypted = encrypted.downgrade();
            let custom = custom.downgrade();
            let selected_provider = selected_provider.clone();
            Rc::new(move || {
                if let (
                    Some(startup),
                    Some(save),
                    Some(status),
                    Some(https_only),
                    Some(gpc),
                    Some(dnt),
                    Some(encrypted),
                    Some(custom),
                ) = (
                    startup.upgrade(),
                    save.upgrade(),
                    status.upgrade(),
                    https_only.upgrade(),
                    gpc.upgrade(),
                    dnt.upgrade(),
                    encrypted.upgrade(),
                    custom.upgrade(),
                ) {
                    let saved = state.borrow();
                    save.set_sensitive(
                        selected.get() != saved.search
                            || startup.text().trim() != saved.startup_page
                            || https_only.is_active() != saved.https_only
                            || gpc.is_active() != saved.gpc
                            || dnt.is_active() != saved.dnt
                            || selected_cookies() != saved.cookies
                            || selected_provider() != saved.dns.provider
                            || encrypted.is_active() != saved.dns.encrypted
                            || custom.text().trim() != saved.dns.custom,
                    );
                    status.set_label("");
                }
            })
        };
        let on_edit = refresh.clone();
        startup.connect_changed(move |_| on_edit());
        let on_edit = refresh.clone();
        https_only.connect_active_notify(move |_| on_edit());
        let on_edit = refresh.clone();
        gpc.connect_active_notify(move |_| on_edit());
        let on_edit = refresh.clone();
        dnt.connect_active_notify(move |_| on_edit());
        let on_edit = refresh.clone();
        on_cookies.replace(Some(Rc::new(move || on_edit())));
        let on_edit = refresh.clone();
        let relayout = layout_dns.clone();
        on_provider.replace(Some(Rc::new(move || {
            relayout();
            on_edit();
        })));
        let on_edit = refresh.clone();
        let relayout = layout_dns.clone();
        encrypted.connect_active_notify(move |_| {
            relayout();
            on_edit();
        });
        let on_edit = refresh.clone();
        custom.connect_changed(move |_| on_edit());
        let mut child = engines.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            let choice = widget
                .downcast::<gtk::ToggleButton>()
                .expect("search engine choice");
            let on_choice = refresh.clone();
            choice.connect_toggled(move |choice| {
                if choice.is_active() {
                    on_choice();
                }
            });
        }

        let save_button = save.downgrade();
        startup.connect_activate(move |_| {
            if let Some(button) = save_button.upgrade()
                && button.is_sensitive()
            {
                button.emit_clicked();
            }
        });
        save.connect_clicked(move |_| {
            let result = (|| -> Result<Self> {
                let input = startup.text();
                let input = input.trim();
                let startup_page = if input.is_empty() {
                    String::new()
                } else {
                    let url = url::Url::parse(input).context("Enter a full web address.")?;
                    ensure!(
                        matches!(url.scheme(), "http" | "https") && url.has_host(),
                        "Use an HTTP or HTTPS address."
                    );
                    url.into()
                };
                let dns = crate::dns::DnsSettings {
                    provider: selected_provider(),
                    encrypted: encrypted.is_active(),
                    custom: custom.text().trim().to_owned(),
                };
                dns.validate()?;
                let next = Self {
                    search: selected.get(),
                    startup_page,
                    https_only: https_only.is_active(),
                    gpc: gpc.is_active(),
                    dnt: dnt.is_active(),
                    cookies: selected_cookies(),
                    dns,
                    shortcuts: state.borrow().shortcuts.clone(),
                    appearance: state.borrow().appearance,
                };
                next.save()?;
                Ok(next)
            })();
            match result {
                Ok(next) => {
                    let page = next.startup_page.clone();
                    state.replace(next);
                    startup.set_text(&page);
                    refresh();
                    on_saved();
                }
                Err(error) => status.set_label(&error.to_string()),
            }
        });
        let content = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&panel)
            .hexpand(true)
            .vexpand(true)
            .build();
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("browser-preferences");
        root.append(&sidebar(&stack, &heading, &actions, &content));
        root.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        root.append(&content);
        let panel = root.clone();
        let keyboard = gtk::EventControllerKey::new();
        keyboard.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak_panel = panel.downgrade();
        keyboard.connect_key_pressed(move |_, key, _, _| {
            if matches!(key, gtk::gdk::Key::Tab | gtk::gdk::Key::ISO_Left_Tab)
                && let Some(panel) = weak_panel.upgrade()
            {
                panel.add_css_class("preferences-keyboard");
            }
            glib::Propagation::Proceed
        });
        let pointer = gtk::GestureClick::builder().button(0).build();
        pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak_panel = panel.downgrade();
        pointer.connect_pressed(move |_, _, _, _| {
            if let Some(panel) = weak_panel.upgrade() {
                panel.remove_css_class("preferences-keyboard");
            }
        });
        root.add_controller(keyboard);
        root.add_controller(pointer);
        root
    }
}

/// A callback that is connected after the widget that calls it is built.
type LateCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// A drop-down list drawn entirely by Nothing: a button with the current
/// value and a chevron that turns, and a rounded menu that fades in below it
/// with a check next to the current choice.
fn dropdown(
    labels: &[&'static str],
    selected: usize,
    on_select: Rc<dyn Fn(usize)>,
) -> gtk::MenuButton {
    use crate::chrome::{Icon, glyph};
    use std::cell::Cell;
    let current = gtk::Label::new(labels.get(selected).copied());
    current.set_xalign(0.);
    current.set_hexpand(true);
    let chevron = glyph(Icon::Down);
    chevron.add_css_class("dropdown-chevron");
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    face.append(&current);
    face.append(&chevron);
    let button = gtk::MenuButton::builder()
        .child(&face)
        .always_show_arrow(false)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("nothing-dropdown");
    button.set_size_request(168, -1);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Bottom)
        .child(&list)
        .build();
    popover.add_css_class("nothing-menu");
    popover.set_offset(0, 6);
    // Restart the opening animation each time; GTK restarts a CSS animation
    // when its name changes.
    let flip = Cell::new(false);
    popover.connect_show(move |popover| {
        let next = !flip.get();
        flip.set(next);
        let (add, remove) = if next {
            ("menu-in-a", "menu-in-b")
        } else {
            ("menu-in-b", "menu-in-a")
        };
        popover.remove_css_class(remove);
        popover.add_css_class(add);
    });

    let checks: Rc<RefCell<Vec<(gtk::Button, gtk::Widget)>>> = Default::default();
    for (index, &label) in labels.iter().enumerate() {
        let text = gtk::Label::new(Some(label));
        text.set_xalign(0.);
        text.set_hexpand(true);
        let check = glyph(Icon::Check);
        check.set_opacity(if index == selected { 1. } else { 0. });
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        content.append(&text);
        content.append(&check);
        let row = gtk::Button::builder().child(&content).build();
        row.add_css_class("menu-row");
        if index == selected {
            row.add_css_class("selected");
        }
        let current = current.downgrade();
        let popover = popover.downgrade();
        let checks_for_row = checks.clone();
        let on_select = on_select.clone();
        row.connect_clicked(move |_| {
            if let Some(current) = current.upgrade() {
                current.set_label(label);
            }
            for (other, (row, check)) in checks_for_row.borrow().iter().enumerate() {
                check.set_opacity(if other == index { 1. } else { 0. });
                if other == index {
                    row.add_css_class("selected");
                } else {
                    row.remove_css_class("selected");
                }
            }
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            on_select(index);
        });
        list.append(&row);
        checks.borrow_mut().push((row, check.upcast()));
    }
    button.set_popover(Some(&popover));
    button
}

/// Settings categories: stack page name and title.
const PAGES: [(&str, &str); 4] = [
    ("general", "General"),
    ("privacy", "Privacy & security"),
    ("network", "Network"),
    ("shortcuts", "Keyboard shortcuts"),
];

/// Ease-out with a small overshoot, so the highlight settles like a spring.
fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.3;
    let c3 = c1 + 1.;
    1. + c3 * (t - 1.).powi(3) + c1 * (t - 1.).powi(2)
}

fn sidebar(
    stack: &gtk::Stack,
    heading: &gtk::Label,
    actions: &gtk::Box,
    content: &gtk::ScrolledWindow,
) -> gtk::Box {
    use std::cell::Cell;
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 18);
    sidebar.add_css_class("preferences-sidebar");
    sidebar.set_width_request(220);
    sidebar.set_margin_top(48);
    sidebar.set_margin_start(20);
    sidebar.set_margin_end(16);
    let title = gtk::Label::new(Some("Settings"));
    title.set_xalign(0.);
    title.set_margin_start(12);
    title.add_css_class("preferences-title");
    sidebar.append(&title);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.set_homogeneous(true);
    let position = Rc::new(Cell::new(0.));
    let tick = Rc::new(RefCell::new(None::<gtk::TickCallbackId>));
    let indicator = gtk::DrawingArea::new();
    indicator.set_can_target(false);
    let current = position.clone();
    let count = PAGES.len() as f64;
    indicator.set_draw_func(move |_, cr, width, height| {
        let segment = (f64::from(height) - 2. * (count - 1.)) / count;
        if segment <= 8. {
            return;
        }
        let y = current.get() * (segment + 2.);
        let right = f64::from(width);
        let bottom = y + segment;
        let radius = 8.;
        let quarter = std::f64::consts::FRAC_PI_2;
        cr.arc(right - radius, y + radius, radius, -quarter, 0.);
        cr.arc(right - radius, bottom - radius, radius, 0., quarter);
        cr.arc(radius, bottom - radius, radius, quarter, quarter * 2.);
        cr.arc(radius, y + radius, radius, quarter * 2., quarter * 3.);
        cr.close_path();
        let (r, g, b) = crate::theme::ink();
        cr.set_source_rgba(r, g, b, 0.06);
        let _ = cr.fill();
        // The mark sits inside the rounded fill instead of on its curved
        // edge, with round caps and soft, blurred ends.
        let top = y + segment * 0.22;
        let length = segment * 0.56;
        let gradient = gtk::cairo::LinearGradient::new(0., top, 0., top + length);
        for (offset, alpha) in [(0., 0.), (0.3, 0.9), (0.5, 1.), (0.7, 0.9), (1., 0.)] {
            gradient.add_color_stop_rgba(offset, r, g, b, alpha);
        }
        crate::chrome::rounded_path(cr, 6., top, 3., length, 1.5);
        if cr.set_source(&gradient).is_ok() {
            let _ = cr.fill();
        }
    });
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&indicator));
    overlay.add_overlay(&list);
    overlay.set_measure_overlay(&list, true);
    sidebar.append(&overlay);

    let flip = Rc::new(Cell::new(false));
    let mut first: Option<gtk::ToggleButton> = None;
    use crate::chrome::Icon;
    const ICONS: [Icon; 4] = [Icon::Tune, Icon::Shield, Icon::Network, Icon::Keyboard];
    for (index, ((name, label), icon)) in PAGES.into_iter().zip(ICONS).enumerate() {
        let text = gtk::Label::new(Some(label));
        text.set_xalign(0.);
        let mark = crate::chrome::glyph(icon);
        mark.set_pixel_size(18);
        mark.add_css_class("preferences-category-icon");
        let face = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        face.append(&mark);
        face.append(&text);
        let choice = gtk::ToggleButton::builder().child(&face).build();
        choice.add_css_class("preferences-category");
        choice.set_focus_on_click(false);
        if let Some(first) = &first {
            choice.set_group(Some(first));
        } else {
            first = Some(choice.clone());
            choice.set_active(true);
        }
        let stack = stack.downgrade();
        let heading = heading.downgrade();
        let actions = actions.downgrade();
        let content = content.downgrade();
        let indicator = indicator.downgrade();
        let position = position.clone();
        let tick = tick.clone();
        let flip = flip.clone();
        choice.connect_toggled(move |choice| {
            if !choice.is_active() {
                return;
            }
            let next = !flip.get();
            flip.set(next);
            let (add, remove) = if next { ("a", "b") } else { ("b", "a") };
            if let Some(stack) = stack.upgrade() {
                stack.set_visible_child_name(name);
                if let Some(page) = stack.visible_child() {
                    page.remove_css_class(&format!("page-in-{remove}"));
                    page.add_css_class(&format!("page-in-{add}"));
                }
            }
            if let Some(actions) = actions.upgrade() {
                actions.set_visible(name != "shortcuts");
            }
            if let Some(content) = content.upgrade() {
                content.vadjustment().set_value(0.);
            }
            if let Some(heading) = heading.upgrade() {
                heading.set_label(label);
                heading.remove_css_class(&format!("heading-in-{remove}"));
                heading.add_css_class(&format!("heading-in-{add}"));
            }
            let Some(indicator) = indicator.upgrade() else {
                return;
            };
            if let Some(previous) = tick.borrow_mut().take() {
                previous.remove();
            }
            let destination = index as f64;
            if !indicator.settings().is_gtk_enable_animations() {
                position.set(destination);
                indicator.queue_draw();
                return;
            }
            let start = position.get();
            let position = position.clone();
            let started = std::time::Instant::now();
            let active = tick.clone();
            let id = indicator.add_tick_callback(move |indicator, _| {
                let t = (started.elapsed().as_secs_f64() / 0.26).min(1.);
                position.set(start + (destination - start) * ease_out_back(t));
                indicator.queue_draw();
                if t >= 1. {
                    active.borrow_mut().take();
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
            tick.replace(Some(id));
        });
        list.append(&choice);
    }
    sidebar
}

fn set_override(
    overrides: &mut crate::shortcuts::Overrides,
    shortcut: &crate::shortcuts::Shortcut,
    accels: Vec<String>,
) {
    if accels
        .iter()
        .map(String::as_str)
        .eq(shortcut.defaults.iter().copied())
    {
        overrides.remove(shortcut.action);
    } else {
        overrides.insert(shortcut.action.to_owned(), accels);
    }
}

type ShortcutRow = (
    &'static crate::shortcuts::Shortcut,
    gtk::Button,
    gtk::Button,
);

/// The keyboard shortcuts category. Changes apply and save immediately.
fn shortcuts_page(state: Rc<RefCell<Preferences>>) -> gtk::Box {
    use crate::shortcuts::{self, Captured};
    let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let hint = gtk::Label::new(Some(
        "Click a shortcut and press the new keys. Backspace turns it off, Esc cancels.",
    ));
    hint.set_xalign(0.);
    hint.set_wrap(true);
    hint.set_max_width_chars(52);
    hint.add_css_class("dim-label");
    page.append(&hint);
    let status = gtk::Label::new(None);
    status.set_xalign(0.);
    status.set_wrap(true);
    status.add_css_class("shortcut-status");

    let rows: Rc<RefCell<Vec<ShortcutRow>>> = Default::default();
    let capturing = Rc::new(RefCell::new(None::<&'static str>));
    let refresh = {
        let rows = rows.clone();
        let state = state.clone();
        let capturing = capturing.clone();
        Rc::new(move || {
            let overrides = state.borrow().shortcuts.clone();
            let active = *capturing.borrow();
            for (shortcut, key, reset) in rows.borrow().iter() {
                if active == Some(shortcut.action) {
                    key.set_label("Press keys…");
                    key.add_css_class("capturing");
                } else {
                    key.set_label(&shortcuts::label(&shortcuts::effective(
                        &overrides, shortcut,
                    )));
                    key.remove_css_class("capturing");
                }
                reset.set_visible(overrides.contains_key(shortcut.action));
            }
        })
    };
    let finish = {
        let capturing = capturing.clone();
        let state = state.clone();
        let refresh = refresh.clone();
        Rc::new(move || {
            if capturing.replace(None).is_some() {
                shortcuts::apply_to_default_app(&state.borrow().shortcuts);
            }
            refresh();
        })
    };
    let commit = {
        let state = state.clone();
        let status = status.downgrade();
        Rc::new(
            move |shortcut: &'static shortcuts::Shortcut, accels: Vec<String>| {
                let mut moved = Vec::new();
                let result = {
                    let mut preferences = state.borrow_mut();
                    for other in shortcuts::ALL
                        .iter()
                        .filter(|other| other.action != shortcut.action)
                    {
                        let current = shortcuts::effective(&preferences.shortcuts, other);
                        let kept: Vec<String> = current
                            .iter()
                            .filter(|accel| !accels.iter().any(|new| shortcuts::same(accel, new)))
                            .cloned()
                            .collect();
                        if kept.len() != current.len() {
                            moved.push(other.label);
                            set_override(&mut preferences.shortcuts, other, kept);
                        }
                    }
                    set_override(&mut preferences.shortcuts, shortcut, accels);
                    preferences.save()
                };
                if let Some(status) = status.upgrade() {
                    status.set_label(&match (result, moved.as_slice()) {
                        (Err(error), _) => format!("Could not save: {error}"),
                        (Ok(()), []) => String::new(),
                        (Ok(()), moved) => format!("Removed from {}.", moved.join(", ")),
                    });
                }
            },
        )
    };

    for category in shortcuts::CATEGORIES {
        let title = gtk::Label::new(Some(category));
        title.set_xalign(0.);
        title.add_css_class("preferences-group");
        page.append(&title);
        let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
        group.add_css_class("preferences-shortcuts");
        for shortcut in shortcuts::ALL.iter().filter(|s| s.category == category) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.add_css_class("shortcut-row");
            let label = gtk::Label::new(Some(shortcut.label));
            label.set_xalign(0.);
            label.set_hexpand(true);
            let reset = gtk::Button::with_label("Reset");
            reset.add_css_class("shortcut-reset");
            reset.set_valign(gtk::Align::Center);
            reset.set_focus_on_click(false);
            let key = gtk::Button::new();
            key.add_css_class("shortcut-key");
            key.set_valign(gtk::Align::Center);
            key.update_property(&[gtk::accessible::Property::Label(shortcut.label)]);
            row.append(&label);
            row.append(&reset);
            row.append(&key);
            group.append(&row);

            let begin = capturing.clone();
            let redraw = refresh.clone();
            key.connect_clicked(move |key| {
                begin.replace(Some(shortcut.action));
                // Window shortcuts are checked before the button sees the
                // keys, so switch them off while a new one is recorded.
                shortcuts::apply_to_default_app(
                    &shortcuts::ALL
                        .iter()
                        .map(|s| (s.action.to_owned(), Vec::new()))
                        .collect(),
                );
                redraw();
                key.grab_focus();
            });
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let active = capturing.clone();
            let done = finish.clone();
            let commit = commit.clone();
            let status = status.downgrade();
            keys.connect_key_pressed(move |_, pressed, _, mods| {
                if *active.borrow() != Some(shortcut.action) {
                    return glib::Propagation::Proceed;
                }
                let bare = (mods
                    & (gtk::gdk::ModifierType::CONTROL_MASK
                        | gtk::gdk::ModifierType::ALT_MASK
                        | gtk::gdk::ModifierType::SUPER_MASK))
                    .is_empty();
                match pressed {
                    gtk::gdk::Key::Escape if bare => done(),
                    gtk::gdk::Key::BackSpace | gtk::gdk::Key::Delete if bare => {
                        commit(shortcut, Vec::new());
                        done();
                    }
                    _ => match shortcuts::capture(pressed, mods) {
                        Captured::Waiting => (),
                        Captured::Rejected => {
                            if let Some(status) = status.upgrade() {
                                status.set_label(
                                    "Use Ctrl, Alt or Super with a key, or an F-key on its own.",
                                );
                            }
                        }
                        Captured::Accelerator(accel) => {
                            commit(shortcut, vec![accel]);
                            done();
                        }
                    },
                }
                glib::Propagation::Stop
            });
            key.add_controller(keys);
            let focus = gtk::EventControllerFocus::new();
            let active = capturing.clone();
            let done = finish.clone();
            focus.connect_leave(move |_| {
                if *active.borrow() == Some(shortcut.action) {
                    done();
                }
            });
            key.add_controller(focus);

            let state = state.clone();
            let redraw = finish.clone();
            reset.connect_clicked(move |_| {
                let mut preferences = state.borrow_mut();
                preferences.shortcuts.remove(shortcut.action);
                if let Err(error) = preferences.save() {
                    eprintln!("Could not save shortcuts: {error:#}");
                }
                shortcuts::apply_to_default_app(&preferences.shortcuts);
                drop(preferences);
                redraw();
            });
            rows.borrow_mut().push((shortcut, key, reset));
        }
        page.append(&group);
    }
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    status.set_hexpand(true);
    footer.append(&status);
    let reset_all = gtk::Button::with_label("Reset all");
    reset_all.add_css_class("preferences-save");
    let redraw = finish.clone();
    reset_all.connect_clicked(move |_| {
        let mut preferences = state.borrow_mut();
        preferences.shortcuts.clear();
        if let Err(error) = preferences.save() {
            eprintln!("Could not save shortcuts: {error:#}");
        }
        shortcuts::apply_to_default_app(&preferences.shortcuts);
        drop(preferences);
        redraw();
    });
    footer.append(&reset_all);
    page.append(&footer);
    refresh();
    page
}

#[cfg(test)]
mod gpc_tests {
    use super::*;

    #[test]
    fn gpc_is_on_by_default() {
        assert!(Preferences::default().gpc);
        assert!(!Preferences::default().dnt);
        let old: Preferences = serde_json::from_str("{}").unwrap();
        assert!(old.gpc);
        let off: Preferences = serde_json::from_str(r#"{"privacy_signals":false}"#).unwrap();
        assert!(!off.gpc);
    }
}
