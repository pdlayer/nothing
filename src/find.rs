//! Find in page.

use crate::chrome::{self, Icon};
use gtk::{glib, prelude::*};
use std::{cell::RefCell, rc::Rc};
use webkit6::{FindOptions, WebView, prelude::*};

const MAX_MATCHES: u32 = 1000;

pub struct FindBar {
    pub widget: gtk::Revealer,
    entry: gtk::Entry,
    status: gtk::Label,
    target: RefCell<glib::WeakRef<WebView>>,
}

impl FindBar {
    pub fn new() -> Rc<Self> {
        let entry = gtk::Entry::builder()
            .placeholder_text("Find in page")
            .width_chars(22)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("Find in page")]);
        let status = gtk::Label::new(None);
        status.add_css_class("find-status");
        status.set_width_chars(10);
        status.set_xalign(1.);
        let previous = chrome::button(Icon::Up, "Previous match");
        let next = chrome::button(Icon::Down, "Next match");
        let close = chrome::button(Icon::Close, "Close find bar");
        for button in [&previous, &next, &close] {
            button.add_css_class("flat");
            button.set_focus_on_click(false);
            button.set_valign(gtk::Align::Center);
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.add_css_class("find-bar");
        row.append(&entry);
        row.append(&status);
        row.append(&previous);
        row.append(&next);
        row.append(&close);
        let widget = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .transition_duration(120)
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(10)
            .margin_end(14)
            .child(&row)
            .build();
        let bar = Rc::new(Self {
            widget,
            entry,
            status,
            target: Default::default(),
        });

        let weak = Rc::downgrade(&bar);
        bar.entry.connect_changed(move |_| {
            if let Some(bar) = weak.upgrade() {
                bar.search();
            }
        });
        let weak = Rc::downgrade(&bar);
        bar.entry.connect_activate(move |_| {
            if let Some(bar) = weak.upgrade() {
                bar.next();
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&bar);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(bar) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gtk::gdk::Key::Escape => {
                    bar.close();
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter
                    if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) =>
                {
                    bar.previous();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        bar.entry.add_controller(keys);
        let weak = Rc::downgrade(&bar);
        previous.connect_clicked(move |_| {
            if let Some(bar) = weak.upgrade() {
                bar.previous();
            }
        });
        let weak = Rc::downgrade(&bar);
        next.connect_clicked(move |_| {
            if let Some(bar) = weak.upgrade() {
                bar.next();
            }
        });
        let weak = Rc::downgrade(&bar);
        close.connect_clicked(move |_| {
            if let Some(bar) = weak.upgrade() {
                bar.close();
            }
        });
        bar
    }

    fn target(&self) -> Option<WebView> {
        self.target.borrow().upgrade()
    }

    /// Reports results from a page's find controller while that page is the
    /// one being searched.
    pub fn watch(self: &Rc<Self>, view: &WebView) {
        let Some(finder) = view.find_controller() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let page = view.downgrade();
        finder.connect_found_text(move |_, count| {
            if let Some(bar) = weak.upgrade()
                && bar.target() == page.upgrade()
            {
                bar.status.remove_css_class("find-miss");
                bar.status.set_label(&match count {
                    1 => "1 match".to_owned(),
                    MAX_MATCHES.. => format!("{MAX_MATCHES}+ matches"),
                    count => format!("{count} matches"),
                });
            }
        });
        let weak = Rc::downgrade(self);
        let page = view.downgrade();
        finder.connect_failed_to_find_text(move |_| {
            if let Some(bar) = weak.upgrade()
                && bar.target() == page.upgrade()
                && !bar.entry.text().is_empty()
            {
                bar.status.add_css_class("find-miss");
                bar.status.set_label("No matches");
            }
        });
    }

    pub fn is_open(&self) -> bool {
        self.widget.reveals_child()
    }

    pub fn open(&self, view: &WebView) {
        if self.target().as_ref() != Some(view) {
            self.finish();
            self.target.replace(view.downgrade());
        }
        self.widget.set_reveal_child(true);
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
        self.search();
    }

    fn finish(&self) {
        if let Some(finder) = self.target().and_then(|view| view.find_controller()) {
            finder.search_finish();
        }
        self.status.set_label("");
        self.status.remove_css_class("find-miss");
    }

    /// Hides the bar and clears highlights without moving focus, for example
    /// when the user switches tabs.
    pub fn dismiss(&self) {
        self.finish();
        self.widget.set_reveal_child(false);
        self.target.replace(Default::default());
    }

    pub fn close(&self) {
        let view = self.target();
        self.dismiss();
        if let Some(view) = view {
            view.grab_focus();
        }
    }

    fn search(&self) {
        let Some(finder) = self.target().and_then(|view| view.find_controller()) else {
            return;
        };
        let text = self.entry.text();
        if text.is_empty() {
            self.finish();
            return;
        }
        let options = FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND;
        finder.search(&text, options.bits(), MAX_MATCHES);
    }

    pub fn next(&self) {
        if let Some(finder) = self.target().and_then(|view| view.find_controller())
            && !self.entry.text().is_empty()
        {
            finder.search_next();
        }
    }

    pub fn previous(&self) {
        if let Some(finder) = self.target().and_then(|view| view.find_controller())
            && !self.entry.text().is_empty()
        {
            finder.search_previous();
        }
    }
}
