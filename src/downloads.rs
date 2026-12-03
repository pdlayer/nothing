use crate::{
    chrome::{self, Icon},
    pull_panel::PullPanel,
};
use gtk::{cairo, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::Instant,
};
use webkit6::{Download, NetworkSession};

const BAR_HEIGHT: f64 = 3.0;

const HOLD_SECS: f64 = 0.45;
const RED_HOLD_SECS: f64 = 0.30;
const FADE_SECS: f64 = 0.26;

/// Running downloads: white on dark, black on light (Nothing palette).
fn blue() -> (f64, f64, f64) {
    crate::theme::ink()
}
/// Failures: Nothing OS widget red, #D71920.
const RED: (f64, f64, f64) = (215. / 255., 25. / 255., 32. / 255.);

struct Active {
    download: Download,
    received: u64,
    total: Option<u64>,
    finished: bool,
}

#[derive(Clone, Copy)]
struct Finish {
    started: Instant,
    red: bool,
}

struct Model {
    area: glib::object::WeakRef<gtk::DrawingArea>,
    hit: glib::object::WeakRef<gtk::Box>,
    active: Vec<Active>,
    finish: Option<Finish>,

    progress: f64,
    indeterminate: bool,
    error: bool,
    epoch: Instant,
    ticking: bool,
}

impl Model {
    fn recompute(&mut self) {
        let mut known = !self.active.is_empty();
        let mut received = 0u64;
        let mut total = 0u64;
        for item in &self.active {
            received += item.received;
            match item.total {
                Some(value) if value > 0 => total += value,
                _ => known = false,
            }
        }
        if !self.active.is_empty() && self.active.iter().all(|item| item.finished) {
            self.progress = 1.0;
            self.indeterminate = false;
        } else if known && total > 0 {
            self.progress = (received as f64 / total as f64).clamp(0.0, 0.999);
            self.indeterminate = false;
        } else {
            self.progress = 0.0;
            self.indeterminate = !self.active.is_empty();
        }
    }

    fn advance(&mut self, now: Instant) {
        if !self.active.is_empty()
            && self.active.iter().all(|item| item.finished)
            && self.finish.is_none()
        {
            self.recompute();
            self.finish = Some(Finish {
                started: now,
                red: self.error,
            });
        }
        if let Some(finish) = self.finish {
            let hold = if finish.red { RED_HOLD_SECS } else { HOLD_SECS };
            if now.saturating_duration_since(finish.started).as_secs_f64() >= hold + FADE_SECS {
                self.reset();
            }
        }
    }

    fn reset(&mut self) {
        self.active.clear();
        self.finish = None;

        self.progress = 0.0;
        self.indeterminate = false;
        self.error = false;
    }

    fn animating(&self, now: Instant) -> bool {
        if let Some(finish) = self.finish {
            let hold = if finish.red { RED_HOLD_SECS } else { HOLD_SECS };
            if now.saturating_duration_since(finish.started).as_secs_f64() < hold + FADE_SECS {
                return true;
            }
        }
        self.indeterminate
    }

    fn visible(&self) -> bool {
        self.finish.is_some() || !self.active.is_empty()
    }

    fn alpha(&self, now: Instant) -> f64 {
        let Some(finish) = self.finish else {
            return 1.0;
        };
        let hold = if finish.red { RED_HOLD_SECS } else { HOLD_SECS };
        let age = now.saturating_duration_since(finish.started).as_secs_f64();
        if age <= hold {
            1.0
        } else {
            (1.0 - (age - hold) / FADE_SECS).clamp(0.0, 1.0)
        }
    }

    fn red(&self) -> f64 {
        if self.error || self.finish.is_some_and(|finish| finish.red) {
            1.0
        } else {
            0.0
        }
    }
}

fn mix(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (f64, f64, f64) {
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

/// The XDG download folder, or `~/Downloads`. Never the current directory,
/// which could be anywhere the browser was started from.
fn download_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Downloads)
        .filter(|path| path.is_absolute() && path.is_dir())
        .unwrap_or_else(|| {
            let fallback = glib::home_dir().join("Downloads");
            if let Err(error) = std::fs::create_dir_all(&fallback) {
                eprintln!("Could not create {}: {error}", fallback.display());
            }
            fallback
        })
}

/// A file name that is safe to create in the download folder: only the last
/// path component, with no leading dots, so a site cannot drop a hidden file
/// such as `.bashrc` or `.profile`.
fn safe_name(suggested: &str) -> String {
    let name = Path::new(suggested)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .trim_start_matches('.')
        .trim();
    if name.is_empty() {
        "download".to_owned()
    } else {
        name.to_owned()
    }
}

fn unique_path(dir: &Path, suggested: &str) -> PathBuf {
    let name = safe_name(suggested);
    let name = name.as_str();
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("download");
    let extension = path.extension().and_then(|extension| extension.to_str());
    for index in 1..10_000 {
        let name = match extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(name)
}

fn kick(model: &Rc<RefCell<Model>>) {
    let Some(area) = model.borrow().area.upgrade() else {
        return;
    };
    if model.borrow().ticking {
        return;
    }
    model.borrow_mut().ticking = true;
    let weak = Rc::downgrade(model);
    area.add_tick_callback(move |area, _| {
        let Some(model) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let now = Instant::now();
        let width = f64::from(area.width());
        let mapped = area.is_mapped() && width > 0.0;
        let (animating, visible) = {
            let mut state = model.borrow_mut();
            if mapped {
                state.advance(now);
            }
            (state.animating(now), state.visible())
        };
        area.set_visible(visible);
        if visible {
            area.queue_draw();
        }
        if !animating {
            model.borrow_mut().ticking = false;
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn enqueue(model: &Rc<RefCell<Model>>, download: &Download) {
    let download = download.clone();
    let dir = download_dir();
    download.connect_decide_destination(move |download, suggested| {
        let _ = std::fs::create_dir_all(&dir);
        let path = unique_path(&dir, suggested);
        download.set_destination(path.to_string_lossy().as_ref());
        true
    });
    attach(model, &download);
    {
        let mut state = model.borrow_mut();
        state.finish = None;
        state.error = false;
        state.active.push(Active {
            received: download.received_data_length(),
            total: download
                .response()
                .map(|response| response.content_length()),
            finished: false,
            download: download.clone(),
        });
        state.recompute();
    }
    if let Some(area) = model.borrow().area.upgrade() {
        area.set_visible(true);
    }
    if let Some(hit) = model.borrow().hit.upgrade() {
        hit.set_visible(true);
    }
    kick(model);
}

fn attach(model: &Rc<RefCell<Model>>, download: &Download) {
    let weak = Rc::downgrade(model);
    download.connect_response_notify(move |download| {
        let Some(model) = weak.upgrade() else { return };
        {
            let mut state = model.borrow_mut();
            if let Some(item) = state
                .active
                .iter_mut()
                .find(|item| item.download == *download)
                && item.total.is_none()
                && let Some(response) = download.response()
            {
                let length = response.content_length();
                if length > 0 {
                    item.total = Some(length);
                }
            }
            state.recompute();
        }
        if let Some(area) = model.borrow().area.upgrade() {
            area.queue_draw();
        }
    });
    let weak = Rc::downgrade(model);
    download.connect_received_data(move |download, _| {
        let Some(model) = weak.upgrade() else { return };
        {
            let mut state = model.borrow_mut();
            if let Some(item) = state
                .active
                .iter_mut()
                .find(|item| item.download == *download)
            {
                item.received = download.received_data_length();
                if item.total.is_none()
                    && let Some(response) = download.response()
                {
                    let length = response.content_length();
                    if length > 0 {
                        item.total = Some(length);
                    }
                }
            }
            state.recompute();
        }
        if let Some(area) = model.borrow().area.upgrade() {
            area.queue_draw();
        }
    });
    let weak = Rc::downgrade(model);
    download.connect_finished(move |download| {
        let Some(model) = weak.upgrade() else { return };
        {
            let mut state = model.borrow_mut();
            if let Some(item) = state
                .active
                .iter_mut()
                .find(|item| item.download == *download)
            {
                item.finished = true;
            }
            state.recompute();
        }
        kick(&model);
    });
    let weak = Rc::downgrade(model);
    download.connect_failed(move |download, error| {
        eprintln!("Download failed: {error}");
        let Some(model) = weak.upgrade() else { return };
        {
            let mut state = model.borrow_mut();
            state.active.retain(|item| item.download != *download);
            state.error = true;
            state.recompute();
            if state.active.is_empty() {
                state.finish = Some(Finish {
                    started: Instant::now(),
                    red: true,
                });
            }
        }
        kick(&model);
    });
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Active,
    Done,
    Failed,
    Cancelled,
}

/// One download in the panel. The list lives only as long as the browser
/// is open; nothing is written to disk.
struct Item {
    download: Download,
    state: Cell<State>,
    started: Instant,
    path: RefCell<Option<PathBuf>>,
    row: gtk::Box,
    title: gtk::Label,
    status: gtk::Label,
    bar: gtk::DrawingArea,
    fraction: Cell<f64>,
    actions: gtk::Box,
    /// Download speed in bytes per second, sampled twice a second.
    samples: RefCell<std::collections::VecDeque<f64>>,
    last_sample: Cell<(Instant, u64)>,
    /// The speed graph the progress line grows into: 0 is the line with the
    /// name and size above it, 1 the graph.
    graph: Cell<f64>,
    graph_area: gtk::DrawingArea,
    graph_tick: RefCell<Option<gtk::TickCallbackId>>,
    /// Current speed and percentage, shown above the graph.
    speed_label: gtk::Label,
    percent_label: gtk::Label,
    /// Swaps the name and size for the speed and percentage.
    swap: crate::swap::Swap,
}

/// How many speed samples the graph shows (a minute at two per second).
const SAMPLES: usize = 120;

impl Item {
    /// Average speed over the last two seconds, if sampled yet.
    fn recent_speed(&self) -> Option<f64> {
        let samples = self.samples.borrow();
        let recent: Vec<f64> = samples.iter().rev().take(4).copied().collect();
        (!recent.is_empty()).then(|| recent.iter().sum::<f64>() / recent.len() as f64)
    }

    fn sample(&self) {
        let now = Instant::now();
        let received = self.download.received_data_length();
        let (then, before) = self.last_sample.replace((now, received));
        let seconds = now.saturating_duration_since(then).as_secs_f64();
        if seconds <= 0. {
            return;
        }
        let mut samples = self.samples.borrow_mut();
        samples.push_back(received.saturating_sub(before) as f64 / seconds);
        while samples.len() > SAMPLES {
            samples.pop_front();
        }
    }

    /// Shows the graph state `value` (0 to 1): the name and size fade out
    /// as the line grows into the graph.
    /// `value` is linear time through the animation; each part applies its
    /// own easing (see `draw_graph` and `Swap`).
    fn show_graph(&self, value: f64) {
        self.graph.set(value);
        self.swap.set_progress(value);
        self.bar.set_opacity(if value > 0. { 0. } else { 1. });
        self.graph_area.queue_draw();
    }

    fn animate_graph(self: &Rc<Self>, target: f64) {
        if let Some(id) = self.graph_tick.borrow_mut().take() {
            id.remove();
        }
        let start = self.graph.get();
        if !self.graph_area.is_mapped() || !self.graph_area.settings().is_gtk_enable_animations() {
            self.show_graph(target);
            return;
        }
        let started = Instant::now();
        let item = Rc::downgrade(self);
        let id = self.graph_area.add_tick_callback(move |_, _| {
            let Some(item) = item.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let duration = if target > start { 0.62 } else { 0.38 };
            let t = (started.elapsed().as_secs_f64() / duration).min(1.);
            item.show_graph(start + (target - start) * t);
            if t >= 1. {
                item.graph_tick.borrow_mut().take();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        self.graph_tick.replace(Some(id));
    }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn open_file(path: &Path) {
    let uri = gio::File::for_path(path).uri();
    if let Err(error) = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>) {
        eprintln!("Could not open {}: {error}", path.display());
    }
}

/// Shows the file selected in the file manager, or opens its folder when
/// the file manager does not support that.
fn show_in_folder(path: &Path) {
    let uri = gio::File::for_path(path).uri().to_string();
    let folder = path.parent().map(Path::to_path_buf);
    let fallback = move || {
        if let Some(folder) = &folder {
            open_file(folder);
        }
    };
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        fallback();
        return;
    };
    bus.call(
        Some("org.freedesktop.FileManager1"),
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
        "ShowItems",
        Some(&(vec![uri], "").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        None::<&gio::Cancellable>,
        move |result| {
            if result.is_err() {
                fallback();
            }
        },
    );
}

/// Width of the line the panel grows from, and its distance from the bottom
/// of the page.
type Geometry = Box<dyn Fn() -> (f64, i32)>;

/// The download line and the panel pulled out of it.
pub struct Downloads {
    /// The progress line, moved between the page edge and the dock.
    pub line: gtk::DrawingArea,
    /// The panel, shown over the bottom of the page.
    pub panel: PullPanel,
    hit: gtk::Box,
    list: gtk::Box,
    empty: gtk::Label,
    items: RefCell<Vec<Rc<Item>>>,
    target: Cell<f64>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    geometry: RefCell<Option<Geometry>>,
}

impl Downloads {
    /// Tells the panel how wide the line it grows from is, and how far above
    /// the bottom of the page it sits.
    pub fn set_geometry(&self, geometry: impl Fn() -> (f64, i32) + 'static) {
        self.geometry.replace(Some(Box::new(geometry)));
    }

    fn prepare(&self) {
        if self.panel.progress() > 0. {
            return;
        }
        if let Some(geometry) = self.geometry.borrow().as_ref() {
            let (start, margin) = geometry();
            self.panel.set_start_width(start);
            self.panel.set_margin_bottom(margin);
        }
    }

    /// Downloads still running.
    pub fn active_count(&self) -> usize {
        self.items
            .borrow()
            .iter()
            .filter(|item| item.state.get() == State::Active)
            .count()
    }

    /// Cancels every running download, for quitting.
    pub fn cancel_all(&self) {
        let running: Vec<Download> = self
            .items
            .borrow()
            .iter()
            .filter(|item| item.state.get() == State::Active)
            .map(|item| item.download.clone())
            .collect();
        for download in running {
            download.cancel();
        }
    }

    pub fn is_open(&self) -> bool {
        self.target.get() > 0.5
    }

    pub fn open(&self) {
        self.prepare();
        self.animate_to(1.);
    }

    pub fn close(&self) {
        self.animate_to(0.);
    }

    pub fn toggle(&self) {
        if self.is_open() {
            self.close();
        } else {
            self.open();
        }
    }

    fn stop(&self) {
        if let Some(id) = self.tick.borrow_mut().take() {
            id.remove();
        }
    }

    fn animate_to(&self, target: f64) {
        self.stop();
        self.target.set(target);
        let start = self.panel.progress();
        // Closing fades the panel out where it is; opening grows it out of
        // the line.
        self.panel.set_closing(target < start);
        if !self.panel.settings().is_gtk_enable_animations() || (start - target).abs() < 0.001 {
            self.panel.set_progress(target);
            return;
        }
        let duration = if target > start { 0.34 } else { 0.22 };
        // Tick callbacks only run while the widget is mapped, and the panel is
        // hidden while closed, so show it before animating it open.
        self.panel.set_visible(true);
        let started = Instant::now();
        let id = self.panel.add_tick_callback(move |panel, _| {
            let t = (started.elapsed().as_secs_f64() / duration).min(1.);
            let eased = 1. - (1. - t).powi(3);
            panel.set_progress(start + (target - start) * eased);
            if t >= 1. {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        self.tick.replace(Some(id));
    }

    fn panel_height(&self) -> f64 {
        let width = self.panel.width().max(360);
        f64::from(
            self.panel
                .measure(gtk::Orientation::Vertical, width)
                .1
                .max(1),
        )
    }

    /// Lets the panel be pulled out of `widget` by dragging up, or opened and
    /// closed by clicking it. With `band`, only presses within that many
    /// pixels of the widget's top edge count, so the rest of it keeps
    /// working normally.
    pub fn attach_pull(self: &Rc<Self>, widget: &impl IsA<gtk::Widget>, band: Option<f64>) {
        let drag = gtk::GestureDrag::new();
        if band.is_some() {
            drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        }
        let start = Rc::new(Cell::new(0.));
        let moved = Rc::new(Cell::new(0.));
        // GestureDrag still reports the end of a press it was told to deny,
        // so remember whether this press is ours; otherwise every click on
        // the dock toggled the panel.
        let accepted = Rc::new(Cell::new(false));
        let owner = Rc::downgrade(self);
        let (begin_start, begin_moved, begin_accepted) =
            (start.clone(), moved.clone(), accepted.clone());
        drag.connect_drag_begin(move |gesture, _, y| {
            begin_accepted.set(false);
            let Some(owner) = owner.upgrade() else {
                return;
            };
            if band.is_some_and(|band| y > band) || owner.items.borrow().is_empty() {
                gesture.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            begin_accepted.set(true);
            owner.panel.set_closing(false);
            gesture.set_state(gtk::EventSequenceState::Claimed);
            owner.stop();
            owner.prepare();
            begin_start.set(owner.panel.progress());
            begin_moved.set(0.);
        });
        let owner = Rc::downgrade(self);
        let (update_start, update_moved, update_accepted) =
            (start.clone(), moved.clone(), accepted.clone());
        drag.connect_drag_update(move |_, _, dy| {
            if !update_accepted.get() {
                return;
            }
            let Some(owner) = owner.upgrade() else {
                return;
            };
            update_moved.set(f64::max(update_moved.get(), dy.abs()));
            if update_moved.get() < 4. {
                return;
            }
            let progress = update_start.get() - dy / owner.panel_height();
            owner.target.set(progress);
            owner.panel.set_progress(progress);
        });
        let owner = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, dy| {
            if !accepted.replace(false) {
                return;
            }
            let Some(owner) = owner.upgrade() else {
                return;
            };
            if moved.get() < 4. {
                if start.get() > 0.5 {
                    owner.close();
                } else {
                    owner.open();
                }
                return;
            }
            let progress = owner.panel.progress();
            // Follow the direction of the drag once it has gone a little way.
            if (dy < 0. && progress > 0.2) || progress > 0.6 {
                owner.open();
            } else {
                owner.close();
            }
        });
        widget.add_controller(drag);
    }

    fn refresh_list(&self) {
        let has_items = !self.items.borrow().is_empty();
        self.list.set_visible(has_items);
        self.empty.set_visible(!has_items);
        self.hit.set_visible(has_items);
    }

    fn update(item: &Item) {
        let download = &item.download;
        let received = download.received_data_length();
        let total = download
            .response()
            .map(|response| response.content_length())
            .filter(|total| *total > 0);
        let text = match item.state.get() {
            State::Active => {
                let seconds = item.started.elapsed().as_secs_f64().max(0.5);
                let speed = size(item.recent_speed().unwrap_or(received as f64 / seconds) as u64);
                match total {
                    Some(total) => format!("{} of {} · {speed}/s", size(received), size(total)),
                    None => format!("{} · {speed}/s", size(received)),
                }
            }
            State::Done => format!("{} · Done", size(total.unwrap_or(received))),
            State::Failed => "Failed".to_owned(),
            State::Cancelled => "Cancelled".to_owned(),
        };
        item.status.set_label(&text);
        let speed = item.recent_speed().unwrap_or(0.);
        item.speed_label
            .set_label(&format!("{}/s", size(speed as u64)));
        item.percent_label
            .set_label(&match (item.state.get(), total) {
                (State::Active, Some(total)) => {
                    format!("{:.0}%", received as f64 * 100. / total as f64)
                }
                _ => String::new(),
            });
        item.fraction.set(match (item.state.get(), total) {
            (State::Active, Some(total)) => (received as f64 / total as f64).clamp(0., 1.),
            _ => 0.,
        });
        item.bar.set_visible(item.state.get() == State::Active);
        item.bar.queue_draw();
    }

    fn set_actions(self: &Rc<Self>, item: &Rc<Item>) {
        while let Some(child) = item.actions.first_child() {
            item.actions.remove(&child);
        }
        let text_button = |label: &str| {
            let button = gtk::Button::with_label(label);
            button.add_css_class("download-action");
            button.set_valign(gtk::Align::Center);
            button
        };
        match item.state.get() {
            State::Active => {
                let cancel = chrome::button(Icon::Close, "Cancel download");
                cancel.add_css_class("download-action");
                cancel.set_valign(gtk::Align::Center);
                let download = item.download.clone();
                cancel.connect_clicked(move |_| download.cancel());
                item.actions.append(&cancel);
            }
            State::Done => {
                let open = text_button("Open");
                let path = item.path.borrow().clone();
                open.connect_clicked(move |_| {
                    if let Some(path) = &path {
                        open_file(path);
                    }
                });
                let show = text_button("Show");
                let path = item.path.borrow().clone();
                show.connect_clicked(move |_| {
                    if let Some(path) = &path {
                        show_in_folder(path);
                    }
                });
                item.actions.append(&open);
                item.actions.append(&show);
            }
            State::Failed | State::Cancelled => {
                let remove = chrome::button(Icon::Close, "Remove from list");
                remove.add_css_class("download-action");
                remove.set_valign(gtk::Align::Center);
                let owner = Rc::downgrade(self);
                let target = Rc::downgrade(item);
                remove.connect_clicked(move |_| {
                    if let (Some(owner), Some(item)) = (owner.upgrade(), target.upgrade()) {
                        owner.remove(&item);
                    }
                });
                item.actions.append(&remove);
            }
        }
    }

    fn remove(&self, item: &Rc<Item>) {
        self.list.remove(&item.row);
        self.items
            .borrow_mut()
            .retain(|other| !Rc::ptr_eq(other, item));
        self.refresh_list();
        if self.items.borrow().is_empty() {
            self.close();
        }
    }

    fn clear(&self) {
        let finished: Vec<Rc<Item>> = self
            .items
            .borrow()
            .iter()
            .filter(|item| item.state.get() != State::Active)
            .cloned()
            .collect();
        for item in &finished {
            self.remove(item);
        }
    }

    fn add(self: &Rc<Self>, download: &Download) {
        let title = gtk::Label::new(Some("Download"));
        title.set_xalign(0.);
        title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        title.set_max_width_chars(30);
        title.add_css_class("download-title");
        let status = gtk::Label::new(Some("Starting…"));
        status.set_xalign(0.);
        status.add_css_class("download-status");
        let bar = gtk::DrawingArea::new();
        bar.set_content_height(2);
        bar.set_vexpand(true);
        bar.set_valign(gtk::Align::End);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 3);
        text.set_hexpand(true);
        // Room for the speed graph; the row keeps this height in both states
        // so switching never moves anything else.
        text.set_size_request(-1, 54);
        let front = gtk::Box::new(gtk::Orientation::Vertical, 3);
        front.append(&title);
        front.append(&status);
        let graph_area = gtk::DrawingArea::new();
        graph_area.set_can_target(false);
        let speed_label = gtk::Label::new(None);
        speed_label.add_css_class("download-graph-speed");
        speed_label.set_xalign(0.);
        speed_label.set_hexpand(true);
        let percent_label = gtk::Label::new(None);
        percent_label.add_css_class("download-status");
        let back = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        back.set_valign(gtk::Align::Start);
        back.append(&speed_label);
        back.append(&percent_label);
        let swap = crate::swap::Swap::new(&front, &back);
        swap.set_valign(gtk::Align::Start);
        text.append(&swap);
        text.append(&bar);
        let stack = gtk::Overlay::new();
        stack.set_hexpand(true);
        stack.set_child(Some(&text));
        stack.add_overlay(&graph_area);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.add_css_class("download-row");
        row.append(&stack);
        row.append(&actions);
        let item = Rc::new(Item {
            download: download.clone(),
            state: Cell::new(State::Active),
            started: Instant::now(),
            path: RefCell::new(None),
            row,
            title,
            status,
            bar,
            fraction: Cell::new(0.),
            actions,
            samples: RefCell::new(std::collections::VecDeque::with_capacity(SAMPLES)),
            last_sample: Cell::new((Instant::now(), download.received_data_length())),
            graph: Cell::new(0.),
            graph_area,
            graph_tick: RefCell::new(None),
            speed_label,
            percent_label,
            swap,
        });
        let drawn = Rc::downgrade(&item);
        item.graph_area.set_draw_func(move |_, cr, width, height| {
            if let Some(item) = drawn.upgrade() {
                draw_graph(cr, f64::from(width), f64::from(height), &item);
            }
        });
        // Clicking a running download turns its line into a speed graph;
        // clicking again turns it back.
        let click = gtk::GestureClick::new();
        let target = Rc::downgrade(&item);
        click.connect_released(move |gesture, _, _, _| {
            if let Some(item) = target.upgrade()
                && item.state.get() == State::Active
            {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                let next = if item.graph.get() > 0.5 { 0. } else { 1. };
                item.animate_graph(next);
            }
        });
        item.row.add_controller(click);
        let sampled = Rc::downgrade(&item);
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            let Some(item) = sampled.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if item.state.get() != State::Active {
                return glib::ControlFlow::Break;
            }
            item.sample();
            Self::update(&item);
            item.graph_area.queue_draw();
            glib::ControlFlow::Continue
        });
        let drawn = Rc::downgrade(&item);
        item.bar.set_draw_func(move |_, cr, width, height| {
            let Some(item) = drawn.upgrade() else {
                return;
            };
            let (width, height) = (f64::from(width), f64::from(height));
            let (r, g, b) = crate::theme::ink();
            cr.set_source_rgba(r, g, b, 0.08);
            cr.rectangle(0., 0., width, height);
            let _ = cr.fill();
            let right = width * item.fraction.get();
            let fade = 24_f64.min(width - right);
            crate::chrome::fill_feathered(
                cr,
                0.,
                right,
                0.,
                height,
                (blue().0, blue().1, blue().2, 1.),
                0.,
                fade,
            );
        });
        if let Some(name) = download
            .response()
            .and_then(|response| response.suggested_filename())
        {
            item.title.set_label(&safe_name(&name));
        }
        let weak = Rc::downgrade(&item);
        download.connect_created_destination(move |_, destination| {
            if let Some(item) = weak.upgrade() {
                let path = glib::filename_from_uri(destination)
                    .map(|(path, _)| path)
                    .unwrap_or_else(|_| PathBuf::from(destination));
                if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                    item.title.set_label(name);
                }
                item.path.replace(Some(path));
            }
        });
        let weak = Rc::downgrade(&item);
        download.connect_received_data(move |_, _| {
            if let Some(item) = weak.upgrade() {
                Self::update(&item);
            }
        });
        let owner = Rc::downgrade(self);
        let weak = Rc::downgrade(&item);
        download.connect_failed(move |_, error| {
            if let (Some(owner), Some(item)) = (owner.upgrade(), weak.upgrade()) {
                item.state
                    .set(if error.matches(webkit6::DownloadError::CancelledByUser) {
                        State::Cancelled
                    } else {
                        State::Failed
                    });
                Self::update(&item);
                owner.set_actions(&item);
                item.animate_graph(0.);
            }
        });
        let owner = Rc::downgrade(self);
        let weak = Rc::downgrade(&item);
        download.connect_finished(move |_| {
            if let (Some(owner), Some(item)) = (owner.upgrade(), weak.upgrade())
                && item.state.get() == State::Active
            {
                item.state.set(State::Done);
                Self::update(&item);
                owner.set_actions(&item);
                item.animate_graph(0.);
            }
        });
        self.set_actions(&item);
        Self::update(&item);
        self.list.prepend(&item.row);
        self.items.borrow_mut().push(item);
        self.refresh_list();
    }
}

/// Sets up the download line in `strip` and the panel. The caller places
/// `panel` over the page and calls `set_geometry`.
pub fn install(session: &NetworkSession, strip: &gtk::Overlay) -> Rc<Downloads> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_valign(gtk::Align::End);
    area.set_content_height(BAR_HEIGHT as i32);
    area.set_can_target(false);
    area.set_visible(false);
    strip.add_overlay(&area);

    let hit = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    hit.set_valign(gtk::Align::Fill);
    hit.set_hexpand(true);
    hit.set_visible(false);
    hit.set_cursor_from_name(Some("pointer"));
    hit.set_tooltip_text(Some("Downloads"));
    hit.add_css_class("download-hit");
    strip.add_overlay(&hit);

    let model = Rc::new(RefCell::new(Model {
        area: area.downgrade(),
        hit: hit.downgrade(),
        active: Vec::new(),
        finish: None,

        progress: 0.0,
        indeterminate: false,
        error: false,
        epoch: Instant::now(),
        ticking: false,
    }));

    let painter = model.clone();
    area.set_draw_func(move |area, cr, width, height| {
        let now = Instant::now();
        let state = painter.borrow();
        let (width, height) = (f64::from(width), f64::from(height));
        // Inside the dock the bar follows its rounded outline, fading out
        // down the sides.
        let in_dock = area.has_css_class("in-dock");
        let band = if in_dock {
            crate::chrome::clip_to_dock_edge(cr, width, height);
            cr.push_group();
            height
        } else {
            BAR_HEIGHT
        };
        draw_bar(cr, width, height, band, &state, now, state.alpha(now));
        if in_dock {
            crate::chrome::fade_dock_ends(cr, height);
        }
    });

    let heading = gtk::Label::new(Some("Downloads"));
    heading.set_xalign(0.);
    heading.set_hexpand(true);
    heading.add_css_class("downloads-heading");
    let clear = gtk::Button::with_label("Clear");
    clear.add_css_class("download-action");
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.append(&heading);
    header.append(&clear);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(300)
        .child(&list)
        .build();
    let empty = gtk::Label::new(Some("Nothing downloaded since the browser opened."));
    empty.set_xalign(0.);
    empty.add_css_class("dim-label");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.add_css_class("downloads-panel");
    content.set_width_request(360);
    content.append(&header);
    content.append(&scroller);
    content.append(&empty);
    let panel = PullPanel::new(&content);
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::End);

    let downloads = Rc::new(Downloads {
        line: area.clone(),
        panel,
        hit: hit.clone(),
        list,
        empty,
        items: Default::default(),
        target: Cell::new(0.),
        tick: Default::default(),
        geometry: Default::default(),
    });
    downloads.refresh_list();
    downloads.attach_pull(&hit, None);
    let owner = Rc::downgrade(&downloads);
    clear.connect_clicked(move |_| {
        if let Some(owner) = owner.upgrade() {
            owner.clear();
        }
    });

    let weak = Rc::downgrade(&model);
    let owner = Rc::downgrade(&downloads);
    session.connect_download_started(move |_, download| {
        if let Some(model) = weak.upgrade() {
            enqueue(&model, download);
        }
        if let Some(owner) = owner.upgrade() {
            owner.add(download);
        }
    });
    downloads
}

/// Draws the morph from the progress line to the speed graph. At 0 nothing
/// (the line draws itself); as it grows, the line's filled part stretches to
/// the full width and rises into the speed curve, with the current speed and
/// percentage fading in above it.
fn draw_graph(cr: &cairo::Context, width: f64, height: f64, item: &Item) {
    let t = item.graph.get();
    if t <= 0. || width <= 0. {
        return;
    }
    let clamp01 = |x: f64| x.clamp(0., 1.);
    let ease_out_cubic = |x: f64| 1. - (1. - x).powi(3);
    // Rises past its mark and settles back, like a spring.
    let ease_out_back = |x: f64| {
        let c1 = 1.5;
        let c3 = c1 + 1.;
        1. + c3 * (x - 1.).powi(3) + c1 * (x - 1.).powi(2)
    };
    // First the filled part of the line stretches across the row...
    let stretch = ease_out_cubic(clamp01(t / 0.45));
    // ...then the curve rises out of it from left to right.
    let rise = clamp01((t - 0.25) / 0.75);
    let baseline = height - 1.;
    let top = 20.;
    let fraction = item.fraction.get();
    let reach = width * (fraction + (1. - fraction) * stretch);
    let samples = item.samples.borrow();
    let peak = samples.iter().copied().fold(1., f64::max);
    let points: Vec<(f64, f64)> = if samples.len() < 2 {
        vec![(0., baseline), (reach, baseline)]
    } else {
        let last = (samples.len() - 1) as f64;
        samples
            .iter()
            .enumerate()
            .map(|(index, speed)| {
                let position = index as f64 / last;
                let delay = 0.4 * position;
                let lift = if rise > 0. {
                    ease_out_back(clamp01((rise - delay) / 0.6))
                } else {
                    0.
                };
                let y = baseline - lift * (speed / peak) * (baseline - top);
                (reach * position, y.max(1.))
            })
            .collect()
    };
    // Track behind the line, fading as the graph takes over.
    let (r, g, b) = crate::theme::ink();
    cr.set_source_rgba(r, g, b, 0.08 * (1. - stretch));
    cr.rectangle(0., baseline - 1., width, 2.);
    let _ = cr.fill();
    // Area under the curve.
    cr.move_to(0., baseline);
    for (x, y) in &points {
        cr.line_to(*x, *y);
    }
    cr.line_to(reach, baseline);
    cr.close_path();
    cr.set_source_rgba(blue().0, blue().1, blue().2, 0.14 * ease_out_cubic(rise));
    let _ = cr.fill();
    // The curve itself, which starts out as the progress line.
    cr.set_line_width(2. - 0.5 * rise);
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_cap(cairo::LineCap::Round);
    let (first_x, first_y) = points[0];
    cr.move_to(first_x, first_y);
    for (x, y) in points.iter().skip(1) {
        cr.line_to(*x, *y);
    }
    cr.set_source_rgb(blue().0, blue().1, blue().2);
    let _ = cr.stroke();
}

fn draw_bar(
    cr: &cairo::Context,
    width: f64,
    height: f64,
    band: f64,
    state: &Model,
    now: Instant,
    alpha: f64,
) {
    let color = mix(blue(), RED, state.red());
    let track = if crate::theme::light() { 0.84 } else { 0.19 };
    cr.set_source_rgba(track, track, track, alpha);
    cr.rectangle(0., height - band, width, band);
    let _ = cr.fill();
    let (fill_left, fill_right) = if state.indeterminate {
        let band = width * 0.28;
        let phase = now.saturating_duration_since(state.epoch).as_secs_f64();
        let position = ((phase / 1.8) * std::f64::consts::TAU).sin() * 0.5 + 0.5;
        let start = position * (width - band);
        (start, start + band)
    } else {
        (0.0, width * state.progress)
    };
    // Soft moving ends: the leading end of a determinate line, both ends of
    // the sweeping band. An end at the edge of the line is hard.
    let feather = crate::chrome::FEATHER;
    let fade_left = if state.indeterminate {
        feather.min(fill_left)
    } else {
        0.
    };
    let fade_right = feather.min(width - fill_right);
    crate::chrome::fill_feathered(
        cr,
        fill_left,
        fill_right,
        height - band,
        band,
        (color.0, color.1, color.2, alpha),
        fade_left,
        fade_right,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_be_hidden_or_escape() {
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name("..profile"), "profile");
        assert_eq!(safe_name("../../.ssh/authorized_keys"), "authorized_keys");
        assert_eq!(safe_name("..."), "download");
        assert_eq!(safe_name(""), "download");
        assert_eq!(safe_name("report.pdf"), "report.pdf");
    }
}
