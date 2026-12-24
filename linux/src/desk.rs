//! The desktop's side: the window and what lies on it, menus and dialogs, all through GTK. The window has one large
//! board that `ui.rs` paints. The address box, web pages, the list of suggestions and the download card lie on top of it.
use crate::app::{self, dispatch, key_to_cmd, post, Cmd, Ev, APP, QUIET, REPAINT};
use crate::gfx::{self, Canvas, Rect, DENSITY};
use crate::store::{Place, NAME};
use gtk::glib::{self, Propagation};
use gtk::prelude::*;
use gtk::{gdk, gio};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub mod key {
    pub use gtk::gdk::keys::constants::*;
}
pub type Key = gdk::keys::Key;

/// Where something lies on the window.
#[derive(Clone, Copy, PartialEq)]
enum Spot { At(Rect), Page }

pub struct Desk {
    pub win: gtk::Window,
    over: gtk::Overlay,
    board: gtk::DrawingArea,
    edit: gtk::Entry,
    list: gtk::DrawingArea,
    card: gtk::DrawingArea,
    find: gtk::Box,
    find_edit: gtk::Entry,
    find_note: gtk::Label,
    spots: RefCell<HashMap<usize, Spot>>,
    timers: RefCell<HashMap<usize, glib::SourceId>>,
    css: gtk::CssProvider,
    /// The pointer, and where it went down on an empty part of the title area.
    at: Cell<(i32, i32)>,
    grip: Cell<Option<(i32, i32)>>,
    place: Cell<Option<Place>>,
    big: Cell<bool>,
    full: Cell<bool>,
    size: Cell<(i32, i32)>,
    dark: Cell<Option<bool>>,
}

thread_local! {
    static DESK: OnceCell<&'static Desk> = const { OnceCell::new() };
}

pub fn desk() -> &'static Desk {
    DESK.with(|d| *d.get().expect("the window is made first"))
}

fn id(w: &impl IsA<gtk::Widget>) -> usize {
    w.as_ptr() as usize
}

fn with_app<T>(f: impl FnOnce(&mut app::App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl Desk {
    /// Make the window, hidden.
    pub fn open() -> &'static Desk {
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_title(NAME);
        if let Ok(icon) = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(crate::shell::ICON)) {
            gtk::Window::set_default_icon(&icon);
        }
        // An empty title bar of our own: the desktop then draws no other, and still gives shadows and edges to resize by.
        let none = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        win.set_titlebar(Some(&none));
        win.style_context().add_class("app");
        let over = gtk::Overlay::new();
        let area = |more: gdk::EventMask| {
            let a = gtk::DrawingArea::new();
            a.add_events(more | gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK | gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK);
            a
        };
        let board = area(gdk::EventMask::SCROLL_MASK | gdk::EventMask::SMOOTH_SCROLL_MASK | gdk::EventMask::KEY_PRESS_MASK);
        board.set_can_focus(true);
        board.set_has_tooltip(true);
        board.set_size_request(600, 420);
        let (list, card) = (area(gdk::EventMask::empty()), area(gdk::EventMask::empty()));
        let edit = gtk::Entry::new();
        edit.set_has_frame(false);
        edit.set_width_chars(1);
        edit.style_context().add_class("address");
        over.add(&board);
        let (find, find_edit, find_note) = find_bar();
        let lying: [&gtk::Widget; 4] = [edit.upcast_ref(), find.upcast_ref(), list.upcast_ref(), card.upcast_ref()];
        for w in lying {
            w.set_no_show_all(true);
            over.add_overlay(w);
        }
        win.add(&over);
        let css = gtk::CssProvider::new();
        if let Some(s) = gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(&s, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let d: &'static Desk = Box::leak(Box::new(Desk {
            win, over, board, edit, list, card, find, find_edit, find_note, css,
            spots: Default::default(), timers: Default::default(), at: Default::default(), grip: Default::default(), place: Default::default(),
            big: Default::default(), full: Default::default(), size: Default::default(), dark: Default::default(),
        }));
        DESK.with(|x| x.set(d).ok().expect("one window for each program"));
        d.density();
        d.hook();
        d.watch_look();
        d
    }

    fn density(&self) {
        DENSITY.set(self.win.scale_factor().max(1));
        gfx::new_text();
    }

    /// Size of text and controls, where 96 is normal. It follows the desktop's setting for text.
    pub fn dpi(&self) -> i32 {
        let d = gtk::Settings::default().map_or(-1, |s| s.gtk_xft_dpi()) / 1024;
        if d < 48 { 96 } else { d.min(384) }
    }

    fn hook(&'static self) {
        self.over.connect_get_child_position(move |_, w| {
            let r = match *self.spots.borrow().get(&id(w))? {
                Spot::At(r) => r,
                // Asked for while the window is being resized, so pages keep up with it.
                Spot::Page => APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.layout().content)))?,
            };
            Some(gdk::Rectangle::new(r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1)))
        });
        self.board.connect_draw(move |_, cr| {
            self.round_top(cr);
            self.draw(|| with_app(|a| a.paint(&Canvas(cr.clone()))));
            Propagation::Stop
        });
        self.list.connect_draw(move |w, cr| {
            let r = area_of(w);
            self.draw(|| with_app(|a| a.paint_suggest(&Canvas(cr.clone()), &r)));
            Propagation::Stop
        });
        self.card.connect_draw(move |w, cr| {
            let r = area_of(w);
            self.draw(|| with_app(|a| a.paint_card(&Canvas(cr.clone()), &r)));
            Propagation::Stop
        });
        self.board.connect_size_allocate(move |_, r| {
            if self.size.replace((r.width(), r.height())) != (r.width(), r.height()) {
                post(Ev::Size);
            }
        });
        self.win.connect_scale_factor_notify(move |_| {
            self.density();
            post(Ev::Dpi);
        });
        if let Some(s) = gtk::Settings::default() {
            s.connect_gtk_xft_dpi_notify(|_| post(Ev::Dpi));
            s.connect_gtk_font_name_notify(|_| {
                gfx::new_text();
                post(Ev::Dpi);
            });
        }
        self.mouse();
        self.keys();
        self.win.connect_window_state_event(move |_, e| {
            let s = e.new_window_state();
            self.big.set(s.contains(gdk::WindowState::MAXIMIZED));
            if self.full.replace(s.contains(gdk::WindowState::FULLSCREEN)) && !self.full.get() {
                post(Ev::LeftFull);
            }
            post(Ev::State(s.contains(gdk::WindowState::ICONIFIED)));
            Propagation::Proceed
        });
        self.win.connect_configure_event(move |w, _| {
            if !self.big.get() && !self.full.get() {
                let ((x, y), (cx, cy)) = (w.position(), w.size());
                self.place.set(Some(Place(x, y, x + cx, y + cy, false)));
            }
            post(Ev::Moved);
            false
        });
        self.win.connect_focus_in_event(|w, _| {
            w.set_urgency_hint(false);
            post(Ev::Focus);
            Propagation::Proceed
        });
        self.win.connect_delete_event(|_, _| {
            post(Ev::Cmd(Cmd::Quit));
            Propagation::Stop
        });
        self.win.connect_destroy(|_| {
            // The pages go first, while the engine is still there.
            let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
            drop(app);
            gtk::main_quit();
        });
        self.edit.connect_changed(|_| {
            if !QUIET.get() {
                dispatch(Ev::Typed);
            }
        });
        self.edit.connect_focus_out_event(|_, _| {
            dispatch(Ev::Blur);
            Propagation::Proceed
        });
        // The find bar.
        self.find_edit.connect_changed(|e| dispatch(Ev::FindText(e.text().into())));
        self.find_edit.connect_key_press_event(move |_, e| {
            let back = e.state().contains(gdk::ModifierType::SHIFT_MASK);
            match e.keyval() {
                key::Escape => dispatch(Ev::FindEnd),
                key::Return | key::KP_Enter => dispatch(Ev::FindNext(back)),
                key::Down => dispatch(Ev::FindNext(false)),
                key::Up => dispatch(Ev::FindNext(true)),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
    }

    fn draw(&self, paint: impl FnOnce() -> Option<()>) {
        if paint().is_none() {
            REPAINT.set(true);
        }
        if REPAINT.replace(false) {
            glib::idle_add_local_once(|| desk().board.queue_draw());
        }
    }

    /// The upper corners of the window are round, as on the rest of the desktop, where the desktop can do that.
    fn round_top(&self, cr: &gtk::cairo::Context) {
        let mixed = gtk::prelude::WidgetExt::screen(&self.win).is_some_and(|s| s.is_composited()) && self.win.style_context().has_class("csd");
        if !mixed || self.big.get() || self.full.get() {
            return;
        }
        let (w, h, r) = (self.size.get().0 as f64, self.size.get().1 as f64, 10.0);
        use std::f64::consts::PI;
        cr.arc(r, r, r, PI, PI * 1.5);
        cr.arc(w - r, r, r, PI * 1.5, PI * 2.0);
        cr.line_to(w, h);
        cr.line_to(0.0, h);
        cr.close_path();
        cr.clip();
    }

    fn mouse(&'static self) {
        fn xy(p: (f64, f64)) -> (i32, i32) {
            (p.0.floor() as i32, p.1.floor() as i32)
        }
        self.board.connect_button_press_event(move |b, e| {
            let (x, y) = xy(e.position());
            self.at.set((x, y));
            let empty = with_app(|a| a.frame_at(x, y)) == Some(1);
            match (e.event_type(), e.button()) {
                (gdk::EventType::DoubleButtonPress, 1) if empty => self.toggle_big(),
                (gdk::EventType::ButtonPress, n) => {
                    if n == 1 && empty {
                        self.grip.set(Some((x, y)));
                    }
                    if n == 3 && empty {
                        if let Some(w) = self.win.window() {
                            w.show_window_menu(&mut e.clone());
                        }
                        return Propagation::Stop;
                    }
                    if !self.edit.has_focus() {
                        b.grab_focus();
                    }
                    match n {
                        1 => dispatch(Ev::Down(x, y, 0)),
                        2 => dispatch(Ev::Down(x, y, 1)),
                        3 => dispatch(Ev::Down(x, y, 2)),
                        8 => dispatch(Ev::Cmd(Cmd::Back)),
                        9 => dispatch(Ev::Cmd(Cmd::Forward)),
                        _ => {}
                    }
                }
                _ => {}
            }
            Propagation::Stop
        });
        self.board.connect_button_release_event(move |_, e| {
            self.grip.set(None);
            if e.button() == 1 {
                let (x, y) = xy(e.position());
                dispatch(Ev::Up(x, y));
            }
            Propagation::Stop
        });
        self.board.connect_motion_notify_event(move |_, e| {
            let (x, y) = xy(e.position());
            self.at.set((x, y));
            let held = e.state().contains(gdk::ModifierType::BUTTON1_MASK);
            if let Some((gx, gy)) = self.grip.get().filter(|_| held) {
                if (x - gx).abs() + (y - gy).abs() > 5 {
                    self.grip.set(None);
                    let r = e.root();
                    self.win.begin_move_drag(1, r.0 as i32, r.1 as i32, e.time());
                }
                return Propagation::Stop;
            }
            dispatch(Ev::Move(x, y, held));
            Propagation::Stop
        });
        self.board.connect_leave_notify_event(|_, e| {
            if e.detail() != gdk::NotifyType::Inferior {
                dispatch(Ev::Leave);
            }
            Propagation::Proceed
        });
        self.board.connect_scroll_event(move |_, e| {
            self.at.set(xy(e.position()));
            let d = match e.direction() {
                gdk::ScrollDirection::Up => -1.0,
                gdk::ScrollDirection::Down => 1.0,
                _ => e.scroll_deltas().map_or(0.0, |d| d.1),
            };
            if d != 0.0 {
                dispatch(Ev::Wheel((d * -120.0) as i32));
            }
            Propagation::Stop
        });
        self.board.connect_query_tooltip(|_, x, y, keyboard, tip| {
            let said = with_app(|a| if keyboard { None } else { a.tip_at(x, y) }).flatten();
            let Some((text, r)) = said else { return false };
            tip.set_text(Some(&text));
            tip.set_tip_area(&gdk::Rectangle::new(r.left, r.top, r.right - r.left, r.bottom - r.top));
            true
        });
        self.list.connect_motion_notify_event(|_, e| {
            with_app(|a| a.suggest_hover(xy(e.position()).1));
            Propagation::Stop
        });
        self.list.connect_button_press_event(|_, e| {
            if let Some(i) = with_app(|a| a.suggest_at(xy(e.position()).1)) {
                dispatch(Ev::Suggest(i));
            }
            Propagation::Stop
        });
        self.card.connect_motion_notify_event(|_, e| {
            dispatch(Ev::CardMove(Some(xy(e.position()))));
            Propagation::Stop
        });
        self.card.connect_leave_notify_event(|_, _| {
            dispatch(Ev::CardMove(None));
            Propagation::Proceed
        });
        self.card.connect_button_press_event(|_, _| Propagation::Stop);
        self.card.connect_button_release_event(|_, e| {
            let (x, y) = xy(e.position());
            dispatch(Ev::CardDown(x, y));
            Propagation::Stop
        });
    }

    fn keys(&'static self) {
        // The window hears of a key before the page or the text box does.
        self.win.connect_key_press_event(move |_, e| {
            let has = |m: gdk::ModifierType| e.state().contains(m);
            let (ctrl, shift, alt) = (has(gdk::ModifierType::CONTROL_MASK), has(gdk::ModifierType::SHIFT_MASK), has(gdk::ModifierType::MOD1_MASK));
            if let Some(c) = key_to_cmd(e.keyval(), ctrl, shift, alt) {
                dispatch(Ev::Cmd(c));
                return Propagation::Stop;
            }
            // On our own pages, just start typing to search.
            if self.board.has_focus() && !ctrl && !alt {
                if e.keyval().to_unicode().is_some_and(|c| c > ' ' && c != '\u{7f}') {
                    dispatch(Ev::Cmd(Cmd::Address));
                } else {
                    dispatch(Ev::Key(e.keyval()));
                    return Propagation::Stop;
                }
            }
            Propagation::Proceed
        });
        self.edit.connect_key_press_event(|_, e| {
            match e.keyval() {
                key::Return | key::KP_Enter | key::ISO_Enter => dispatch(Ev::Enter(e.state().contains(gdk::ModifierType::MOD1_MASK))),
                key::Escape => dispatch(Ev::Esc),
                key::Down => dispatch(Ev::Arrow(1)),
                key::Up => dispatch(Ev::Arrow(-1)),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
    }

    // ---- what lies on the board ----

    pub fn client(&self) -> Rect {
        let (w, h) = self.size.get();
        gfx::rect(0, 0, w, h)
    }
    pub fn repaint(&self) {
        self.board.queue_draw();
        if self.list.is_visible() {
            self.list.queue_draw();
        }
    }
    pub fn repaint_part(&self, r: &Rect) {
        self.board.queue_draw_area(r.left, r.top, r.right - r.left, r.bottom - r.top);
    }
    pub fn repaint_card(&self) {
        self.card.queue_draw();
    }

    fn put(&self, w: &impl IsA<gtk::Widget>, spot: Option<Spot>) {
        let w: &gtk::Widget = w.as_ref();
        match spot {
            Some(s) => {
                if self.spots.borrow_mut().insert(id(w), s) != Some(s) {
                    w.queue_resize();
                }
                w.set_visible(true);
            }
            None => w.set_visible(false),
        }
    }
    pub fn place_edit(&self, r: Option<Rect>) {
        self.put(&self.edit, r.map(Spot::At));
    }
    pub fn place_list(&self, r: Option<Rect>) {
        self.put(&self.list, r.map(Spot::At));
    }
    pub fn place_card(&self, r: Option<Rect>) {
        self.put(&self.card, r.map(Spot::At));
    }
    pub fn place_find(&self, r: Option<Rect>) {
        self.put(&self.find, r.map(Spot::At));
    }
    /// Put a web page under everything else that lies on the board.
    pub fn add_page(&self, w: &gtk::Widget) {
        self.spots.borrow_mut().insert(id(w), Spot::Page);
        w.set_no_show_all(true);
        self.over.add_overlay(w);
        self.over.reorder_overlay(w, 0);
    }
    pub fn pages_moved(&self) {
        self.over.queue_resize();
    }
    pub fn forget_page(&self, w: &gtk::Widget) {
        self.spots.borrow_mut().remove(&id(w));
    }

    pub fn focus_board(&self) {
        self.board.grab_focus();
    }
    pub fn focus_edit(&self, all: bool) {
        self.edit.grab_focus();
        if all {
            self.edit.select_region(0, -1);
        } else {
            self.edit.set_position(-1);
        }
    }
    pub fn text(&self) -> String {
        self.edit.text().into()
    }
    pub fn set_text(&self, s: &str) {
        QUIET.set(true);
        self.edit.set_text(s);
        QUIET.set(false);
    }
    /// Grey words in the empty text box.
    pub fn set_cue(&self, s: &str) {
        self.edit.set_placeholder_text(Some(s));
    }

    pub fn focus_find(&self) {
        self.find_edit.grab_focus();
        self.find_edit.select_region(0, -1);
    }
    pub fn find_text(&self) -> String {
        self.find_edit.text().into()
    }
    pub fn find_note(&self, s: &str) {
        self.find_note.set_text(s);
    }

    // ---- time ----

    pub fn timer(&self, id: usize, ms: Option<u64>, ev: fn() -> Ev) {
        if let Some(old) = self.timers.borrow_mut().remove(&id) {
            old.remove();
        }
        if let Some(ms) = ms {
            let s = glib::timeout_add_local(Duration::from_millis(ms), move || {
                dispatch(ev());
                glib::ControlFlow::Continue
            });
            self.timers.borrow_mut().insert(id, s);
        }
    }

    // ---- the window ----

    pub fn pointer(&self) -> (i32, i32) {
        self.at.get()
    }
    pub fn is_big(&self) -> bool {
        self.big.get()
    }
    pub fn toggle_big(&self) {
        if self.big.get() { self.win.unmaximize() } else { self.win.maximize() }
    }
    pub fn set_full(&self, on: bool) {
        if on { self.win.fullscreen() } else { self.win.unfullscreen() }
    }
    pub fn place(&self) -> Option<Place> {
        self.place.get().map(|p| Place(p.0, p.1, p.2, p.3, self.big.get()))
    }
    /// Show the window where it was the last time, if that place still exists.
    pub fn show(&self, place: Option<Place>) {
        let d = self.dpi();
        let (mut w, mut h) = (1180 * d / 96, 760 * d / 96);
        let screens: Vec<gdk::Rectangle> = gdk::Display::default().map(|d| (0..d.n_monitors()).filter_map(|i| d.monitor(i)).map(|m| m.workarea()).collect()).unwrap_or_default();
        if let Some(p) = place.filter(|p| p.2 - p.0 >= 300 && p.3 - p.1 >= 200) {
            (w, h) = (p.2 - p.0, p.3 - p.1);
            // The title bar has to stay reachable. Under Wayland the desktop decides about the place.
            let seen = screens.iter().any(|s| p.0 < s.x() + s.width() - 80 && p.2 > s.x() + 80 && p.1 >= s.y() - 10 && p.1 < s.y() + s.height() - 40);
            if seen && (p.0, p.1) != (0, 0) {
                self.win.move_(p.0, p.1);
            }
            if p.4 {
                self.win.maximize();
            }
        }
        if let Some(most) = screens.iter().map(|s| (s.width(), s.height())).max() {
            (w, h) = (w.min(most.0), h.min(most.1));
        }
        self.win.set_default_size(w, h);
        self.win.show_all();
        self.density();
        self.board.grab_focus();
    }
    /// Come to the front. `token` is the desktop's proof that a person asked for it.
    pub fn present(&self, token: &str) {
        if !token.is_empty() {
            self.win.set_startup_id(token);
        }
        self.win.present();
    }
    /// Ask for attention when nobody is looking.
    pub fn flash(&self) {
        if !self.win.is_active() {
            self.win.set_urgency_hint(true);
        }
    }

    // ---- light and dark ----

    /// Whether the desktop is dark now.
    pub fn system_dark(&self) -> bool {
        self.dark.get().unwrap_or(false)
    }
    fn watch_look(&'static self) {
        // What the theme was before we chose for ourselves.
        let s = gtk::Settings::default();
        let name = s.as_ref().and_then(|s| s.gtk_theme_name()).map(|n| n.to_lowercase()).unwrap_or_default();
        let mut dark = name.contains("dark") || s.is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
        let gnome = "org.gnome.desktop.interface";
        if gio::SettingsSchemaSource::default().and_then(|s| s.lookup(gnome, true)).is_some_and(|s| s.has_key("color-scheme")) {
            dark |= gio::Settings::new(gnome).string("color-scheme") == "prefer-dark";
        }
        self.dark.set(Some(dark));
        // Every desktop tells it here, and also when it changes.
        const ASK: (&str, &str, &str) = ("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings");
        let hear = move |v: glib::Variant| {
            let mut v = v;
            while let Some(inner) = v.as_variant() {
                v = inner;
            }
            if let Some(n) = v.get::<u32>().filter(|n| *n > 0) {
                if self.dark.replace(Some(n == 1)) != Some(n == 1) {
                    post(Ev::Theme);
                }
            }
        };
        gio::bus_get(gio::BusType::Session, gio::Cancellable::NONE, move |bus| {
            let Ok(bus) = bus else { return };
            let args = ("org.freedesktop.appearance", "color-scheme").to_variant();
            bus.call(Some(ASK.0), ASK.1, ASK.2, "Read", Some(&args), None, gio::DBusCallFlags::NONE, 3000, gio::Cancellable::NONE, move |r| {
                if let Ok(r) = r {
                    hear(r.child_value(0));
                }
            });
            #[allow(deprecated)]
            bus.signal_subscribe(Some(ASK.0), Some(ASK.2), Some("SettingChanged"), Some(ASK.1), Some("org.freedesktop.appearance"), gio::DBusSignalFlags::NONE, move |_, _, _, _, _, v| {
                if v.child_value(1).str() == Some("color-scheme") {
                    hear(v.child_value(2));
                }
            });
            std::mem::forget(bus); // the subscription ends with it
        });
    }

    /// Give menus, dialogs and the text boxes the colours of the app. Web pages learn from it too whether it is dark.
    pub fn theme(&self, dark: bool, c: &app::Colors, text_px: i32) {
        if let Some(s) = gtk::Settings::default() {
            s.set_gtk_application_prefer_dark_theme(dark);
        }
        let h = |n: u32| format!("#{n:06x}");
        let (bar, field, text, dim, line, hover, accent, on) = (h(c.bar), h(c.field), h(c.text), h(c.dim), h(c.line), h(c.hover), h(c.accent), h(c.on_accent));
        // Round corners need a desktop that can blend windows.
        let corner = if gdk::Screen::default().is_some_and(|s| s.is_composited()) { 8 } else { 0 };
        let css = format!(
            "window.app {{ background: transparent; }}
            window.app > .titlebar {{ min-height: 0; padding: 0; margin: 0; border: none; box-shadow: none; background: none; }}
            window.app decoration {{ border-radius: 10px 10px 0 0; }}
            window.app.solid-csd decoration {{ border-radius: 0; background: {bar}; border-color: {bar}; box-shadow: none; }}
            window.app.maximized decoration, window.app.fullscreen decoration {{ border-radius: 0; }}
            entry.address, entry.address:focus {{ background: none; border: none; box-shadow: none; outline: none; padding: 0; margin: 0; min-height: 0; color: {text}; caret-color: {accent}; font-size: {text_px}px; }}
            entry.address selection, .find entry selection {{ background: {accent}; color: {on}; }}
            menu, .context-menu, .context-menu menu {{ background: {field}; color: {text}; border: 1px solid {line}; border-radius: {corner}px; padding: 5px; }}
            menu menuitem {{ color: {text}; padding: 5px 9px; border-radius: 6px; min-height: 18px; }}
            menu menuitem:hover {{ background: {hover}; color: {text}; box-shadow: none; }}
            menu menuitem:disabled {{ color: {dim}; }}
            menu menuitem .keys {{ color: {dim}; }}
            menu separator {{ background: {line}; min-height: 1px; margin: 4px 0; }}
            menu check, menu radio {{ color: {accent}; }}
            .find {{ background: {field}; color: {text}; border: 1px solid {line}; border-radius: 10px; padding: 4px 6px; }}
            .find entry {{ background: none; border: none; box-shadow: none; color: {text}; caret-color: {accent}; font-size: {text_px}px; min-height: 26px; }}
            .find label {{ color: {dim}; }}
            .find button {{ background: none; border: none; box-shadow: none; color: {text}; min-width: 26px; min-height: 26px; padding: 0; border-radius: 7px; }}
            .find button:hover {{ background: {hover}; }}"
        );
        let _ = self.css.load_from_data(css.as_bytes());
    }
}

fn area_of(w: &gtk::DrawingArea) -> Rect {
    gfx::rect(0, 0, w.allocated_width(), w.allocated_height())
}

fn find_bar() -> (gtk::Box, gtk::Entry, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    b.style_context().add_class("find");
    let e = gtk::Entry::new();
    e.set_placeholder_text(Some("Find on page"));
    e.set_width_chars(1);
    let n = gtk::Label::new(None);
    n.set_margin_end(6);
    b.pack_start(&e, true, true, 0);
    b.pack_start(&n, false, false, 0);
    for (icon, tip, ev) in [("go-up-symbolic", "Previous (Shift+Enter)", 0), ("go-down-symbolic", "Next (Enter)", 1), ("window-close-symbolic", "Close (Esc)", 2)] {
        let k = gtk::Button::from_icon_name(Some(icon), gtk::IconSize::Menu);
        k.set_tooltip_text(Some(tip));
        k.set_can_focus(false);
        k.connect_clicked(move |_| {
            dispatch(match ev {
                0 => Ev::FindNext(true),
                1 => Ev::FindNext(false),
                _ => Ev::FindEnd,
            })
        });
        b.pack_start(&k, false, false, 0);
    }
    b.show_all();
    b.hide();
    (b, e, n)
}

// ---- menus and dialogs: these wait for the person, so no state may be borrowed ----

/// A grey line that cannot be chosen.
pub const NOTE: usize = usize::MAX;
/// Put in front of a menu line to tick it.
pub const CHECKED: char = '\u{1}';

/// Show a menu and wait. Lines are a number and "Text\tKeys"; 0 is a line between groups. `at` is the corner it hangs from.
pub fn menu(items: &[(usize, &str)], at: Option<(i32, i32)>) -> usize {
    let d = desk();
    let m = gtk::Menu::new();
    m.set_reserve_toggle_size(items.iter().any(|i| i.1.starts_with(CHECKED)));
    let chosen = std::rc::Rc::new(Cell::new(0));
    for (id, s) in items {
        let (id, tick) = (*id, s.starts_with(CHECKED));
        let s = s.trim_start_matches(CHECKED);
        if id == 0 {
            m.append(&gtk::SeparatorMenuItem::new());
            continue;
        }
        let item: gtk::MenuItem = if tick {
            let c = gtk::CheckMenuItem::new();
            c.set_active(true);
            c.set_draw_as_radio(true);
            c.upcast()
        } else {
            gtk::MenuItem::new()
        };
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 28);
        let (text, keys) = s.split_once('\t').unwrap_or((s, ""));
        let left = gtk::Label::new(Some(text));
        left.set_halign(gtk::Align::Start);
        line.pack_start(&left, true, true, 0);
        if !keys.is_empty() {
            let right = gtk::Label::new(Some(keys));
            right.style_context().add_class("keys");
            line.pack_end(&right, false, false, 0);
        }
        item.add(&line);
        item.set_sensitive(id != NOTE);
        let c = chosen.clone();
        item.connect_activate(move |_| c.set(id));
        m.append(&item);
    }
    m.set_attach_widget(Some(&d.board));
    m.show_all();
    let wait = glib::MainLoop::new(None, false);
    let w = wait.clone();
    m.connect_selection_done(move |_| w.quit());
    // One that could not be shown at all must not be waited for.
    let w = wait.clone();
    m.connect_unmap(move |_| {
        let w = w.clone();
        glib::idle_add_local_once(move || w.quit());
    });
    let now = gtk::current_event();
    match (at, d.board.window()) {
        (Some((x, y)), Some(w)) => m.popup_at_rect(&w, &gdk::Rectangle::new(x - 1, y, 1, 1), gdk::Gravity::SouthEast, gdk::Gravity::NorthEast, now.as_ref()),
        _ => m.popup_at_pointer(now.as_ref()),
    }
    if m.is_visible() {
        wait.run();
    }
    unsafe { m.destroy() };
    chosen.get()
}

fn message(text: &str, kind: gtk::MessageType, buttons: gtk::ButtonsType) -> gtk::ResponseType {
    let win = DESK.with(|d| d.get().map(|d| d.win.clone())).filter(|w| w.is_visible());
    let (head, more) = text.split_once("\n\n").unwrap_or((text, ""));
    let m = gtk::MessageDialog::new(win.as_ref(), gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT, kind, buttons, head);
    m.set_title(NAME);
    if !more.is_empty() {
        m.set_secondary_text(Some(more));
    }
    if buttons == gtk::ButtonsType::OkCancel {
        m.set_default_response(gtk::ResponseType::Cancel);
    }
    let r = m.run();
    unsafe { m.destroy() };
    r
}
pub fn ask(text: &str) -> bool {
    message(text, gtk::MessageType::Question, gtk::ButtonsType::OkCancel) == gtk::ResponseType::Ok
}
pub fn tell(text: &str) {
    message(text, gtk::MessageType::Info, gtk::ButtonsType::Ok);
}
/// Open a file, folder or address with whatever the desktop uses for it.
pub fn launch(what: &str) {
    let uri = if what.starts_with('/') { gio::File::for_path(what).uri().to_string() } else { what.to_string() };
    let context = gdk::Display::default().and_then(|d| d.app_launch_context());
    if gio::AppInfo::launch_default_for_uri(&uri, context.as_ref()).is_err() {
        tell(&format!("No app was found that opens this\n\n{what}"));
    }
}

/// Show a file in the file manager.
pub fn reveal(path: &str) {
    let uri = gio::File::for_path(path).uri().to_string();
    let args = (vec![uri], "").to_variant();
    let ok = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|b| {
        b.call_sync(Some("org.freedesktop.FileManager1"), "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", Some(&args), None, gio::DBusCallFlags::NONE, 3000, gio::Cancellable::NONE)
    });
    if ok.is_err() {
        if let Some(d) = Path::new(path).parent() {
            launch(&d.display().to_string());
        }
    }
}

pub fn copy(text: &str) {
    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(text);
}
