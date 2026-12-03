use gtk::prelude::*;

#[derive(Clone, Copy)]
pub enum Icon {
    Back,
    Forward,
    Reload,
    New,
    Close,
    Extensions,
    Shield,
    Settings,
    Site,
    Picker,
    WindowClose,
    Minimize,
    Maximize,
    Restore,
    Up,
    Down,
    Check,
    Tune,
    Keyboard,
    Network,
}

pub fn glyph(icon: Icon) -> gtk::Image {
    let svg: &'static [u8] = match icon {
        Icon::Minimize => include_bytes!("../assets/material/remove.svg"),
        Icon::Maximize => include_bytes!("../assets/material/crop_square.svg"),
        Icon::Restore => include_bytes!("../assets/material/filter_none.svg"),
        Icon::Back => include_bytes!("../assets/material/arrow_back_ios_new.svg"),
        Icon::Forward => include_bytes!("../assets/material/arrow_forward_ios.svg"),
        Icon::Reload => include_bytes!("../assets/material/refresh.svg"),
        Icon::New => include_bytes!("../assets/material/add.svg"),
        Icon::WindowClose | Icon::Close => include_bytes!("../assets/material/close.svg"),
        Icon::Picker => include_bytes!("../assets/material/colorize.svg"),
        Icon::Site => include_bytes!("../assets/material/language.svg"),
        Icon::Settings => include_bytes!("../assets/material/settings.svg"),
        Icon::Shield => include_bytes!("../assets/material/shield.svg"),
        Icon::Extensions => include_bytes!("../assets/material/extension.svg"),
        Icon::Up => include_bytes!("../assets/material/keyboard_arrow_up.svg"),
        Icon::Check => include_bytes!("../assets/material/check.svg"),
        Icon::Down => include_bytes!("../assets/material/keyboard_arrow_down.svg"),
        Icon::Tune => include_bytes!("../assets/material/tune.svg"),
        Icon::Keyboard => include_bytes!("../assets/material/keyboard.svg"),
        Icon::Network => include_bytes!("../assets/material/lan.svg"),
    };
    let bytes = gtk::glib::Bytes::from_static(svg);
    let image = gtk::Image::from_gicon(&gtk::gio::BytesIcon::new(&bytes));
    image.add_css_class("glyph");
    image.set_pixel_size(match icon {
        Icon::Back | Icon::Forward => 16,
        Icon::New => 24,
        Icon::Close | Icon::Site => 16,
        Icon::Up | Icon::Down => 18,
        Icon::Check => 16,
        Icon::Minimize | Icon::WindowClose => 20,
        Icon::Maximize | Icon::Restore => 13,
        Icon::Reload | Icon::Extensions | Icon::Shield | Icon::Picker | Icon::Settings => 20,
        Icon::Tune | Icon::Keyboard | Icon::Network => 18,
    });
    image
}

pub fn button(icon: Icon, label: &str) -> gtk::Button {
    let button = gtk::Button::builder().child(&glyph(icon)).build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

pub fn titlebar(window: &gtk::Window) -> gtk::HeaderBar {
    let bar = gtk::HeaderBar::builder().show_title_buttons(false).build();
    bar.add_css_class("navigation");
    bar.add_css_class("window-bar");
    bar.pack_end(&window_controls(window));
    bar
}

pub fn window_controls(window: &gtk::Window) -> gtk::WindowHandle {
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    controls.add_css_class("window-controls");
    let minimize = button(Icon::Minimize, "Minimize");
    let maximize = button(Icon::Maximize, "Maximize");
    maximize.add_css_class("maximize-window");
    let close = button(Icon::WindowClose, "Close window");
    close.add_css_class("close-window");
    let weak = window.downgrade();
    minimize.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.minimize();
        }
    });
    let weak = window.downgrade();
    maximize.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            if w.is_maximized() {
                w.unmaximize();
            } else {
                w.maximize();
            }
        }
    });
    let weak_button = maximize.downgrade();
    window.connect_maximized_notify(move |w| {
        if let Some(button) = weak_button.upgrade() {
            let (icon, label) = if w.is_maximized() {
                (Icon::Restore, "Restore")
            } else {
                (Icon::Maximize, "Maximize")
            };
            button.set_child(Some(&glyph(icon)));
            button.update_property(&[gtk::accessible::Property::Label(label)]);
        }
    });
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.close();
        }
    });
    controls.append(&minimize);
    controls.append(&maximize);
    controls.append(&close);
    let handle = gtk::WindowHandle::new();
    controls.set_margin_start(16);
    handle.set_child(Some(&controls));
    handle
}

pub fn start_surface(search: &gtk::Entry) -> gtk::Box {
    use gtk::ConstraintAttribute::{CenterX, CenterY, Width};
    use gtk::ConstraintRelation::{Eq, Le};
    use gtk::glib::translate::IntoGlib;
    let surface = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let layout = gtk::ConstraintLayout::new();
    surface.set_vexpand(true);
    surface.set_layout_manager(Some(layout.clone()));
    search.set_parent(&surface);
    let required = gtk::ConstraintStrength::Required.into_glib();
    for axis in [CenterX, CenterY] {
        layout.add_constraint(gtk::Constraint::new(
            Some(search),
            axis,
            Eq,
            None::<&gtk::Widget>,
            axis,
            1.,
            0.,
            required,
        ));
    }
    layout.add_constraint(gtk::Constraint::new(
        Some(search),
        Width,
        Eq,
        None::<&gtk::Widget>,
        Width,
        0.68,
        0.,
        gtk::ConstraintStrength::Strong.into_glib(),
    ));
    layout.add_constraint(gtk::Constraint::new_constant(
        Some(search),
        Width,
        Le,
        680.,
        required,
    ));
    surface
}

pub fn style_start_search(entry: &gtk::Entry) {
    use gtk::EntryIconPosition::{Primary, Secondary};
    entry.add_css_class("start-search");
    for (position, svg) in [
        (
            Primary,
            include_bytes!("../assets/material/search.svg").as_slice(),
        ),
        (
            Secondary,
            include_bytes!("../assets/material/keyboard_return.svg").as_slice(),
        ),
    ] {
        let icon = gtk::gio::BytesIcon::new(&gtk::glib::Bytes::from_static(svg));
        entry.set_icon_from_gicon(position, Some(&icon));
    }
    entry.set_icon_activatable(Primary, false);
    entry.connect_icon_release(|entry, position| {
        if position == Secondary {
            entry.emit_activate();
        }
    });
}

/// Overlay navigation so revealing it does not resize the web page.
/// Thickness of indicator lines drawn inside the dock.
pub const DOCK_LINE: f64 = 2.5;
/// Corner radius of the dock outside the window.
pub const DOCK_RADIUS: f64 = 16.;

pub fn rounded_path(
    cr: &gtk::cairo::Context,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) {
    let radius = radius.min(height / 2.).min(width / 2.).max(0.);
    let quarter = std::f64::consts::FRAC_PI_2;
    cr.new_sub_path();
    cr.arc(x + width - radius, y + radius, radius, -quarter, 0.);
    cr.arc(x + width - radius, y + height - radius, radius, 0., quarter);
    cr.arc(
        x + radius,
        y + height - radius,
        radius,
        quarter,
        2. * quarter,
    );
    cr.arc(x + radius, y + radius, radius, 2. * quarter, 3. * quarter);
    cr.close_path();
}

/// Longest soft end on an indicator line, in pixels.
pub const FEATHER: f64 = 40.;

/// Fills a horizontal line from `left` to `right` whose ends can fade out
/// over `fade_left` / `fade_right` pixels (0 for a hard end), so a line that
/// grows or moves seems to come out of the surface instead of appearing from
/// nowhere. The fade follows a smoothstep curve, which reads as a blur rather
/// than a linear ramp.
#[allow(clippy::too_many_arguments)]
pub fn fill_feathered(
    cr: &gtk::cairo::Context,
    left: f64,
    right: f64,
    top: f64,
    height: f64,
    (r, g, b, a): (f64, f64, f64, f64),
    fade_left: f64,
    fade_right: f64,
) {
    let length = right - left;
    if length <= 0. || a <= 0. {
        return;
    }
    let gradient = gtk::cairo::LinearGradient::new(left, 0., right, 0.);
    const STEPS: [f64; 6] = [0., 0.2, 0.4, 0.6, 0.8, 1.];
    let ease = |t: f64| t * t * (3. - 2. * t);
    let fade_left = fade_left.clamp(0., length / 2.);
    let fade_right = fade_right.clamp(0., length / 2.);
    if fade_left > 0. {
        for t in STEPS {
            gradient.add_color_stop_rgba(t * fade_left / length, r, g, b, a * ease(t));
        }
    } else {
        gradient.add_color_stop_rgba(0., r, g, b, a);
    }
    if fade_right > 0. {
        for t in STEPS {
            gradient.add_color_stop_rgba(1. - t * fade_right / length, r, g, b, a * ease(t));
        }
    } else {
        gradient.add_color_stop_rgba(1., r, g, b, a);
    }
    if cr.set_source(&gradient).is_ok() {
        cr.rectangle(left, top, length, height);
        let _ = cr.fill();
    }
}

/// Restricts drawing to a thin ring along the dock's whole outline. Lines
/// inside the dock fill rectangles that grow from the left (or from the
/// middle) across the full dock height through this clip, so a line runs
/// along the top and the bottom edge at once, comes out of the rounded side
/// it starts from and closes the ring when it reaches the other side: it
/// has no loose ends halfway down the sides.
pub fn clip_to_dock_edge(cr: &gtk::cairo::Context, width: f64, height: f64) {
    let radius = DOCK_RADIUS.min(height / 2.);
    cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    rounded_path(cr, 0., 0., width, height, radius);
    rounded_path(
        cr,
        DOCK_LINE,
        DOCK_LINE,
        width - 2. * DOCK_LINE,
        height - 2. * DOCK_LINE,
        radius - DOCK_LINE,
    );
    cr.clip();
    cr.set_fill_rule(gtk::cairo::FillRule::Winding);
}

/// Moves an indicator line between the strip along the page edge and the
/// dock, where it follows the dock's outline.
pub fn place_indicator(
    line: &gtk::DrawingArea,
    target: &gtk::Overlay,
    in_dock: bool,
    strip_height: i32,
) {
    if line.parent().as_ref() != Some(target.upcast_ref()) {
        if let Some(current) = line.parent().and_downcast::<gtk::Overlay>() {
            current.remove_overlay(line);
        }
        target.add_overlay(line);
    }
    if in_dock {
        line.add_css_class("in-dock");
        line.set_valign(gtk::Align::Fill);
        line.set_content_height(0);
    } else {
        line.remove_css_class("in-dock");
        line.set_valign(gtk::Align::End);
        line.set_content_height(strip_height);
    }
    line.queue_draw();
}

pub fn save_strip(panel: &gtk::Revealer) -> (gtk::DrawingArea, std::rc::Rc<dyn Fn()>) {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        time::Instant,
    };

    let strip = gtk::DrawingArea::new();
    strip.set_valign(gtk::Align::End);
    strip.set_content_height(3);
    strip.set_can_target(false);
    strip.set_visible(false);
    let length = Rc::new(Cell::new(1.0_f64));
    let drawn = length.clone();
    strip.set_draw_func(move |area, cr, width, height| {
        let (width, height) = (f64::from(width), f64::from(height));
        let filled = width * drawn.get();
        let colour = (119. / 255., 187. / 255., 134. / 255., 1.);
        if area.has_css_class("in-dock") {
            // Inside the dock the line shrinks towards the middle, so it stays
            // centred on the dock and bends with both corners. Both ends move,
            // so both are soft.
            clip_to_dock_edge(cr, width, height);
            let fade = FEATHER.min((width - filled) / 2.);
            let left = (width - filled) / 2.;
            fill_feathered(cr, left, left + filled, 0., height, colour, fade, fade);
        } else {
            // Anchored at the right; the moving left end is soft.
            let fade = FEATHER.min(width - filled);
            fill_feathered(cr, width - filled, width, 0., height, colour, fade, 0.);
        }
    });

    let target = strip.downgrade();
    let panel = panel.downgrade();
    let speed = Rc::new(Cell::new(0.0_f64));
    let tick = Rc::new(RefCell::new(None::<gtk::TickCallbackId>));
    let show = Rc::new(move || {
        let Some(strip) = target.upgrade() else {
            return;
        };
        let previous = tick.borrow_mut().take();
        let repeating = previous.is_some();
        if let Some(previous) = previous {
            previous.remove();
        }
        let animated = strip.settings().is_gtk_enable_animations();
        let (from, velocity) = if repeating && animated {
            (length.get(), speed.get())
        } else {
            (1., 0.)
        };
        let intro = if animated {
            0.16 + 0.14 * (1. - from)
        } else {
            0.
        };
        let opacity = if repeating || !animated {
            strip.opacity()
        } else {
            0.
        };
        length.set(from);
        strip.set_opacity(opacity);
        strip.set_visible(true);
        strip.queue_draw();

        let started = std::cell::OnceCell::new();
        let panel = panel.clone();
        let length = length.clone();
        let speed = speed.clone();
        let active = tick.clone();
        let id = strip.add_tick_callback(move |strip, _| {
            if started.get().is_none()
                && panel
                    .upgrade()
                    .is_some_and(|panel| !panel.is_child_revealed())
            {
                return gtk::glib::ControlFlow::Continue;
            }
            let time = started.get_or_init(Instant::now).elapsed().as_secs_f64();
            if time < intro {
                let t = time / intro;
                let distance = 1. - from;
                let tangent = (velocity * intro).min(3. * distance);
                length.set(
                    (from + distance * t * t * (3. - 2. * t) + tangent * t * (1. - t).powi(2))
                        .clamp(0., 1.),
                );
                speed.set(
                    (6. * distance * t * (1. - t) + tangent * (1. - t) * (1. - 3. * t)) / intro,
                );
                strip.set_opacity(1. - (1. - opacity) * (1. - t).powi(2));
            } else {
                strip.set_opacity(1.);
                let elapsed = time - intro;
                if elapsed >= 2.4 {
                    strip.set_visible(false);
                    active.borrow_mut().take();
                    return gtk::glib::ControlFlow::Break;
                }
                if animated {
                    let ramp = 0.12;
                    let travel = if elapsed < ramp {
                        elapsed.powi(2) / (2. * ramp)
                    } else {
                        elapsed - ramp / 2.
                    };
                    length.set(1. - travel / (2.4 - ramp / 2.));
                    speed.set(-(elapsed / ramp).min(1.) / (2.4 - ramp / 2.));
                }
            }
            strip.queue_draw();
            gtk::glib::ControlFlow::Continue
        });
        tick.replace(Some(id));
    });
    (strip, show)
}

type SetOutside = std::rc::Rc<dyn Fn(bool)>;
/// Eases the dock to a width, then runs the callback.
type Animate = std::rc::Rc<dyn Fn(f64, Box<dyn Fn()>)>;
type Relayout = std::rc::Rc<dyn Fn()>;

pub struct DockHandle {
    /// Keeps the toolbar on screen (Ctrl+Shift+B by default).
    pub pin: std::rc::Rc<dyn Fn()>,
    /// `true` moves the toolbar below the page as a separate dock; `false`
    /// returns it to the auto-hiding bar over the bottom of the page.
    pub set_outside: std::rc::Rc<dyn Fn(bool)>,
    /// Re-fits the dock after its contents change, such as the address field
    /// appearing or hiding.
    pub relayout: std::rc::Rc<dyn Fn()>,
    /// The dock itself, for overlays drawn inside it.
    pub pill: gtk::Overlay,
    /// The dock's visible rounded shape.
    pub shape: crate::dock_clip::DockClip,
}

pub fn navigation_dock(
    bar: &gtk::HeaderBar,
    panel: &gtk::Revealer,
    menu: &gtk::Popover,
    protection: &gtk::Popover,
    save_strip: &gtk::DrawingArea,
) -> (gtk::Box, gtk::Overlay, DockHandle) {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    let dock = gtk::Box::new(gtk::Orientation::Vertical, 0);
    dock.add_css_class("navigation-dock");
    dock.set_valign(gtk::Align::End);
    let pinned = Rc::new(Cell::new(false));
    let always = Rc::new(Cell::new(false));
    let edge = gtk::Box::new(gtk::Orientation::Vertical, 0);
    edge.add_css_class("navigation-edge");
    let grip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    grip.add_css_class("navigation-grip");
    grip.set_hexpand(true);
    edge.append(&grip);
    let strip = gtk::Overlay::new();
    strip.set_child(Some(&edge));
    dock.append(&strip);
    // The bar sits in an overlay so the load bar can be drawn inside the dock.
    let pill = gtk::Overlay::new();
    pill.set_child(Some(bar));
    let shape = crate::dock_clip::DockClip::new(&pill);
    panel.set_child(Some(&shape));
    dock.append(panel);

    let pointer = gtk::EventControllerMotion::new();
    let focus = gtk::EventControllerFocus::new();
    dock.add_controller(pointer.clone());
    dock.add_controller(focus.clone());
    let pending = Rc::new(RefCell::new(None::<gtk::glib::SourceId>));
    let pin_state = pinned.clone();
    let always_state = always.clone();
    let refresh: Rc<dyn Fn()> = Rc::new({
        let panel = panel.downgrade();
        let pointer = pointer.downgrade();
        let focus = focus.downgrade();
        let menu = menu.downgrade();
        let protection = protection.downgrade();
        let save_strip = save_strip.downgrade();
        move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let (Some(panel), Some(pointer), Some(focus)) =
                (panel.upgrade(), pointer.upgrade(), focus.upgrade())
            else {
                return;
            };
            if pin_state.get()
                || always_state.get()
                || pointer.contains_pointer()
                || focus.contains_focus()
                || save_strip.upgrade().is_some_and(|strip| strip.is_visible())
                || menu.upgrade().is_some_and(|m| m.is_visible())
                || protection.upgrade().is_some_and(|m| m.is_visible())
            {
                panel.set_reveal_child(true);
            } else {
                let timer_slot = pending.clone();
                let weak = panel.downgrade();
                let id = gtk::glib::timeout_add_local_once(Duration::from_millis(250), move || {
                    timer_slot.borrow_mut().take();
                    if let Some(panel) = weak.upgrade() {
                        panel.set_reveal_child(false);
                    }
                });
                pending.borrow_mut().replace(id);
            }
        }
    });
    let update = refresh.clone();
    pointer.connect_contains_pointer_notify(move |_| update());
    let update = refresh.clone();
    focus.connect_contains_focus_notify(move |_| update());
    let update = refresh.clone();
    menu.connect_visible_notify(move |_| update());
    let update = refresh.clone();
    protection.connect_visible_notify(move |_| update());
    let update = refresh.clone();
    save_strip.connect_visible_notify(move |_| update());
    let (set_outside, relayout) = outside_dock(&dock, &shape, bar, panel, always, refresh.clone());
    let toggle_dock = dock.downgrade();
    let pin: Rc<dyn Fn()> = Rc::new(move || {
        pinned.set(!pinned.get());
        if let Some(dock) = toggle_dock.upgrade() {
            if pinned.get() {
                dock.add_css_class("pinned");
            } else {
                dock.remove_css_class("pinned");
            }
        }
        refresh();
    });
    (
        dock,
        strip,
        DockHandle {
            pin,
            set_outside,
            relayout,
            pill,
            shape,
        },
    )
}

pub fn find_center_box(widget: &gtk::Widget) -> Option<gtk::CenterBox> {
    if let Some(center) = widget.downcast_ref::<gtk::CenterBox>() {
        return Some(center.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_center_box(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Width of the dock: just wide enough for what it shows. HeaderBar keeps its
/// title centred, so its own natural width reserves as much room on the
/// short side as on the long one, which left an empty gap on the left. Add up
/// the parts instead.
fn dock_width(bar: &gtk::HeaderBar) -> f64 {
    let horizontal = gtk::Orientation::Horizontal;
    let (_, natural, _, _) = bar.measure(horizontal, -1);
    let Some(center) = find_center_box(bar.upcast_ref()) else {
        return f64::from(natural).min(760.);
    };
    let (_, center_natural, _, _) = center.measure(horizontal, -1);
    let mut width = (natural - center_natural).max(0);
    let mut child = center.first_child();
    while let Some(part) = child {
        if part.is_visible() {
            width += part.measure(horizontal, -1).1;
        }
        child = part.next_sibling();
    }
    f64::from(width).min(760.)
}

fn ease_out(t: f64) -> f64 {
    // Quint ease-out: quick start and a long, soft landing.
    1. - (1. - t).powi(5)
}

/// In a normal window the toolbar leaves the page: it sits below the browser
/// as a rounded dock that is always visible. Maximised or full screen, it
/// returns to the auto-hiding bar over the page. The dock's width is eased
/// between the two, and whenever its contents change.
fn outside_dock(
    dock: &gtk::Box,
    shape: &crate::dock_clip::DockClip,
    bar: &gtk::HeaderBar,
    panel: &gtk::Revealer,
    always: std::rc::Rc<std::cell::Cell<bool>>,
    refresh: std::rc::Rc<dyn Fn()>,
) -> (SetOutside, Relayout) {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const DURATION: f64 = 0.36;
    const GAP: f64 = 16.;

    struct Morph {
        outside: Cell<bool>,
        tick: RefCell<Option<gtk::TickCallbackId>>,
    }
    let morph = Rc::new(Morph {
        outside: Cell::new(false),
        tick: RefCell::new(None),
    });

    // Eases the dock to `target` width, then calls `done`. Layout changes
    // once at the start (to the wider of the two widths, with the content at
    // its final width) and once at the end; every frame in between only
    // redraws the shape.
    let animate: Animate = {
        let morph = morph.clone();
        let shape = shape.downgrade();
        Rc::new(move |target: f64, done: Box<dyn Fn()>| {
            let Some(shape) = shape.upgrade() else {
                return;
            };
            if let Some(previous) = morph.tick.borrow_mut().take() {
                previous.remove();
            }
            let start = shape.shown();
            if !shape.settings().is_gtk_enable_animations() || (start - target).abs() < 1. {
                shape.set_widths(Some(target), Some(target));
                shape.set_shown(target);
                done();
                return;
            }
            shape.set_widths(Some(start.max(target)), Some(target));
            shape.set_shown(start);
            let started = std::time::Instant::now();
            let morph_tick = morph.clone();
            let id = shape.add_tick_callback(move |shape, _| {
                let t = (started.elapsed().as_secs_f64() / DURATION).min(1.);
                shape.set_shown(start + (target - start) * ease_out(t));
                if t >= 1. {
                    morph_tick.tick.borrow_mut().take();
                    shape.set_widths(Some(target), Some(target));
                    done();
                    gtk::glib::ControlFlow::Break
                } else {
                    gtk::glib::ControlFlow::Continue
                }
            });
            morph.tick.replace(Some(id));
        })
    };

    let available = {
        let dock = dock.downgrade();
        move || {
            dock.upgrade()
                .and_then(|dock| dock.parent())
                .map_or(0., |parent| f64::from(parent.width()))
        }
    };

    // Restart the rise animation every time the dock appears. GTK restarts a
    // CSS animation when its name changes, so alternate between two copies.
    let flip = Cell::new(false);
    let rising = shape.downgrade();
    panel.connect_reveal_child_notify(move |panel| {
        let Some(shape) = rising.upgrade() else {
            return;
        };
        if panel.reveals_child() {
            let next = !flip.get();
            flip.set(next);
            let (add, remove) = if next {
                ("dock-rise-a", "dock-rise-b")
            } else {
                ("dock-rise-b", "dock-rise-a")
            };
            shape.remove_css_class(remove);
            shape.add_css_class(add);
        }
    });

    let relayout: Rc<dyn Fn()> = {
        let morph = morph.clone();
        let animate = animate.clone();
        let bar = bar.downgrade();
        let available = available.clone();
        Rc::new(move || {
            let morph = morph.clone();
            let animate = animate.clone();
            let bar = bar.clone();
            let available = available.clone();
            // Measure once GTK has applied the change that triggered this.
            gtk::glib::idle_add_local_once(move || {
                if !morph.outside.get() {
                    return;
                }
                if let Some(bar) = bar.upgrade() {
                    let room = (available() - GAP).max(0.);
                    animate(dock_width(&bar).min(room), Box::new(|| ()));
                }
            });
        })
    };

    let dock = dock.downgrade();
    let shape = shape.downgrade();
    let bar = bar.downgrade();
    let set_outside: Rc<dyn Fn(bool)> = Rc::new(move |outside: bool| {
        let (Some(dock), Some(shape), Some(bar)) = (dock.upgrade(), shape.upgrade(), bar.upgrade())
        else {
            return;
        };
        let was_outside = morph.outside.replace(outside);
        always.set(outside);
        refresh();
        let full = available();
        if outside {
            dock.add_css_class("outside");
            dock.set_halign(gtk::Align::Center);
            shape.set_styled(true);
            if !was_outside && full > 0. {
                // Start from the full-width bar and shrink into the dock.
                shape.set_widths(Some(full), Some(full));
                shape.set_shown(full);
            }
            let room = (full - GAP).max(0.);
            let target = dock_width(&bar);
            animate(
                if room > 0. { target.min(room) } else { target },
                Box::new(|| ()),
            );
        } else {
            let dock = dock.downgrade();
            let shape_done = shape.downgrade();
            animate(
                full.max(1.),
                Box::new(move || {
                    if let Some(shape) = shape_done.upgrade() {
                        shape.set_styled(false);
                        shape.set_widths(None, None);
                        shape.set_shown(0.);
                    }
                    if let Some(dock) = dock.upgrade() {
                        dock.remove_css_class("outside");
                        dock.set_halign(gtk::Align::Fill);
                    }
                }),
            );
        }
    });
    (set_outside, relayout)
}

/// Limits pointer input to the visible parts of the window while the dock
/// sits outside the page, so clicks in the transparent band beside the dock
/// reach whatever is behind the window. A thin frame at the window edges is
/// kept for resizing.
pub fn update_input_region(window: &gtk::Window, visible: &[&gtk::Widget]) {
    use gtk::cairo::{RectangleInt, Region};
    let Some(surface) = window.surface() else {
        return;
    };
    if !window.has_css_class("dock-outside") {
        surface.set_input_region(None);
        return;
    }
    let (width, height) = (window.width(), window.height());
    let mut rects = vec![
        RectangleInt::new(0, 0, width, 4),
        RectangleInt::new(0, height - 4, width, 4),
        RectangleInt::new(0, 0, 4, height),
        RectangleInt::new(width - 4, 0, 4, height),
    ];
    for widget in visible {
        if widget.is_mapped()
            && let Some(bounds) = widget.compute_bounds(window)
        {
            let x = bounds.x().floor() as i32;
            let y = bounds.y().floor() as i32;
            rects.push(RectangleInt::new(
                x,
                y,
                (bounds.x() + bounds.width()).ceil() as i32 - x,
                (bounds.y() + bounds.height()).ceil() as i32 - y,
            ));
        }
    }
    surface.set_input_region(Some(&Region::create_rectangles(&rects)));
}

/// GTK's notebook header is part of the client area. Hand presses on its
/// unused space to the compositor, leaving the notebook's own controls alone.
/// GTK shows focus rings after any key press, so a system shortcut such as
/// Super+Shift+S lit up whichever button was clicked last. Keep focus rings
/// for keys that actually move focus.
pub fn keyboard_focus_rings_only(window: &gtk::ApplicationWindow) {
    use gtk::gdk::{Key, ModifierType};
    use std::{cell::Cell, rc::Rc};
    let navigating = Rc::new(Cell::new(false));
    let keyboard = gtk::EventControllerKey::new();
    keyboard.set_propagation_phase(gtk::PropagationPhase::Capture);
    let last = navigating.clone();
    keyboard.connect_key_pressed(move |_, key, _, modifiers| {
        let command = modifiers.intersects(
            ModifierType::ALT_MASK | ModifierType::CONTROL_MASK | ModifierType::SUPER_MASK,
        );
        last.set(
            !command
                && matches!(
                    key,
                    Key::Tab
                        | Key::ISO_Left_Tab
                        | Key::Up
                        | Key::Down
                        | Key::Left
                        | Key::Right
                        | Key::Home
                        | Key::End
                        | Key::Page_Up
                        | Key::Page_Down
                        | Key::F6
                ),
        );
        gtk::glib::Propagation::Proceed
    });
    window.add_controller(keyboard);
    let pointer = gtk::GestureClick::builder().button(0).build();
    pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
    let last = navigating.clone();
    pointer.connect_pressed(move |_, _, _, _| last.set(false));
    window.add_controller(pointer);
    window.connect_focus_visible_notify(move |window| {
        if window.gets_focus_visible() && !navigating.get() {
            window.set_focus_visible(false);
        }
    });
}

pub fn track_tab_focus(window: &gtk::ApplicationWindow) {
    use gtk::gdk::{Key, ModifierType};
    let keyboard = gtk::EventControllerKey::new();
    keyboard.set_propagation_phase(gtk::PropagationPhase::Capture);
    let owner = window.downgrade();
    keyboard.connect_key_pressed(move |_, key, _, modifiers| {
        if let Some(window) = owner.upgrade() {
            let command = modifiers.intersects(
                ModifierType::ALT_MASK | ModifierType::CONTROL_MASK | ModifierType::SUPER_MASK,
            );
            if matches!(key, Key::Tab | Key::ISO_Left_Tab) && !command {
                window.add_css_class("tab-keyboard");
            } else if command || matches!(key, Key::Alt_L | Key::Alt_R) {
                window.remove_css_class("tab-keyboard");
            }
        }
        gtk::glib::Propagation::Proceed
    });
    window.add_controller(keyboard);
    let pointer = gtk::GestureClick::builder().button(0).build();
    pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
    let owner = window.downgrade();
    pointer.connect_pressed(move |_, _, _, _| {
        if let Some(window) = owner.upgrade() {
            window.remove_css_class("tab-keyboard");
        }
    });
    window.add_controller(pointer);
    window.connect_is_active_notify(|window| {
        if !window.is_active() {
            window.remove_css_class("tab-keyboard");
        }
    });
}

/// Whether `(x, y)` in the tab strip's header is on its empty part, which
/// acts as the window's title bar, rather than on a tab or a button.
fn on_tab_strip_background(header: &gtk::Widget, x: f64, y: f64) -> bool {
    let mut hit = header.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = hit {
        if widget.is::<gtk::Button>() || widget.css_name() == "tab" {
            return false;
        }
        if &widget == header {
            return true;
        }
        hit = widget.parent();
    }
    false
}

/// Runs a title bar action as named by GTK's gtk-titlebar-* settings.
fn titlebar_action(window: &gtk::Window, action: &str, event: Option<gtk::gdk::Event>) {
    let toplevel = window.surface().and_downcast::<gtk::gdk::Toplevel>();
    match action {
        "toggle-maximize" | "toggle-maximize-horizontally" | "toggle-maximize-vertically" => {
            if window.is_maximized() {
                window.unmaximize();
            } else {
                window.maximize();
            }
        }
        "minimize" => window.minimize(),
        "lower" => {
            if let Some(toplevel) = toplevel {
                toplevel.lower();
            }
        }
        "menu" => {
            if let (Some(toplevel), Some(event)) = (toplevel, event) {
                toplevel.show_window_menu(event);
            }
        }
        _ => {}
    }
}

/// Makes the empty part of the tab strip behave like a title bar: drag past
/// the drag threshold to move the window, and double, middle and right
/// clicks run the desktop's title bar actions (by default double click
/// toggles maximize and right click opens the window menu). Moving starts
/// only after the pointer has travelled, as in GtkWindowHandle; starting it
/// on press handed every click to the compositor, so double clicks never
/// reached the browser.
pub fn draggable_tab_strip(pages: &gtk::Notebook) {
    use gtk::gdk::{BUTTON_MIDDLE, BUTTON_PRIMARY, BUTTON_SECONDARY};
    // The controllers sit on the strip's header, not on the notebook: on the
    // notebook they also saw every press on the page below in the capture
    // phase, before the page did.
    let mut child = pages.first_child();
    let header = loop {
        match child {
            Some(widget) if widget.css_name() == "header" => break widget,
            Some(widget) => child = widget.next_sibling(),
            None => return,
        }
    };
    let click = gtk::GestureClick::builder().button(0).build();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(|gesture, presses, x, y| {
        let Some(header) = gesture.widget() else {
            return;
        };
        if !on_tab_strip_background(&header, x, y) {
            return;
        }
        let Some(window) = header.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let settings = gtk::Settings::default();
        let setting = |read: fn(&gtk::Settings) -> Option<gtk::glib::GString>, fallback: &str| {
            settings
                .as_ref()
                .and_then(read)
                .map(String::from)
                .unwrap_or_else(|| fallback.to_owned())
        };
        let action = match (gesture.current_button(), presses) {
            (BUTTON_PRIMARY, 2) => setting(
                |settings| settings.gtk_titlebar_double_click(),
                "toggle-maximize",
            ),
            (BUTTON_MIDDLE, 1) => setting(|settings| settings.gtk_titlebar_middle_click(), "none"),
            (BUTTON_SECONDARY, 1) => {
                setting(|settings| settings.gtk_titlebar_right_click(), "menu")
            }
            _ => return,
        };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        titlebar_action(&window, &action, gesture.current_event());
    });
    header.add_controller(click);

    let drag = gtk::GestureDrag::builder().button(BUTTON_PRIMARY).build();
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let armed = std::rc::Rc::new(std::cell::Cell::new(false));
    let begin = armed.clone();
    drag.connect_drag_begin(move |gesture, x, y| {
        begin.set(
            gesture
                .widget()
                .is_some_and(|notebook| on_tab_strip_background(&notebook, x, y)),
        );
    });
    drag.connect_drag_update(move |gesture, dx, dy| {
        if !armed.get() {
            return;
        }
        let threshold = gtk::Settings::default()
            .map_or(8, |settings| settings.gtk_dnd_drag_threshold())
            .max(1);
        if dx.hypot(dy) < f64::from(threshold) {
            return;
        }
        armed.set(false);
        if let Some(event) = gesture.current_event()
            && let Some(surface) = event.surface().and_downcast::<gtk::gdk::Toplevel>()
            && let Some(device) = event.device()
            && let Some((sx, sy)) = event.position()
        {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            surface.begin_move(&device, BUTTON_PRIMARY as i32, sx, sy, event.time());
            gesture.reset();
        }
    });
    header.add_controller(drag);
}

/// Keep interactive resizing inside the glass surface instead of allocating
/// transparent client-side decoration margins outside KWin's blur region.
pub fn install_resize_edges(window: &gtk::ApplicationWindow) {
    use gtk::gdk::SurfaceEdge::*;
    let press = gtk::GestureClick::builder().button(1).build();
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = window.downgrade();
    press.connect_pressed(move |gesture, _, x, y| {
        let Some(window) = weak.upgrade() else { return };
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let dx = window.width() as f64 - x;
        let dy = window.height() as f64 - y;
        let edge = match (x < 4., dx <= 4., y < 4., dy <= 4.) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, _, _, _) => West,
            (_, true, _, _) => East,
            (_, _, true, _) => North,
            (_, _, _, true) => South,
            _ => return,
        };
        if let Some(event) = gesture.current_event()
            && let Some(surface) = event.surface().and_downcast::<gtk::gdk::Toplevel>()
            && let Some(device) = event.device()
            && let Some((sx, sy)) = event.position()
        {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            surface.begin_resize(edge, Some(&device), 1, sx, sy, event.time());
        }
    });
    window.add_controller(press);
}

/// First descendant of `widget` (or `widget` itself) with the CSS class.
pub fn find_by_class(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_by_class(&current, class) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Full-screen video: when a page asks for full screen (a video player's
/// full-screen button, F on YouTube), the window goes full screen and the
/// tab strip and the dock step aside, so only the page is left. Leaving
/// restores them, and returns the window to its previous state only if the
/// page was what made it full screen.
pub fn follow_page_fullscreen(view: &webkit6::WebView, pages: &gtk::Notebook) {
    use webkit6::prelude::*;
    let was_fullscreen = std::rc::Rc::new(std::cell::Cell::new(false));
    let pages_in = pages.downgrade();
    let before = was_fullscreen.clone();
    view.connect_enter_fullscreen(move |view| {
        let Some(window) = view.root().and_downcast::<gtk::Window>() else {
            return false;
        };
        before.set(window.is_fullscreen());
        window.add_css_class("page-fullscreen");
        if let Some(pages) = pages_in.upgrade() {
            pages.set_show_tabs(false);
        }
        if let Some(dock) = find_by_class(window.upcast_ref(), "navigation-dock") {
            dock.set_visible(false);
        }
        window.fullscreen();
        false
    });
    let pages_out = pages.downgrade();
    view.connect_leave_fullscreen(move |view| {
        let Some(window) = view.root().and_downcast::<gtk::Window>() else {
            return false;
        };
        window.remove_css_class("page-fullscreen");
        if let Some(pages) = pages_out.upgrade() {
            pages.set_show_tabs(true);
        }
        if let Some(dock) = find_by_class(window.upcast_ref(), "navigation-dock") {
            dock.set_visible(true);
        }
        if !was_fullscreen.get() {
            window.unfullscreen();
        }
        false
    });
}
