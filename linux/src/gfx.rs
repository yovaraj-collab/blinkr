//! Drawing: a thin layer over cairo (shapes) and Pango (text). Sizes are in the window's own units, which on a
//! dense screen are several dots each. Icons are stroke paths kept in this file, so nothing depends on an icon theme.
use gtk::pango::{self, FontDescription};
use gtk::{cairo, gdk};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

thread_local! {
    /// Screen dots for each unit, 1 or more.
    pub static DENSITY: Cell<i32> = const { Cell::new(1) };
    static WORDS: RefCell<Option<pango::Context>> = const { RefCell::new(None) };
}

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { left: x, top: y, right: x + w, bottom: y + h }
}
pub fn hit(r: &Rect, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
pub fn inset(r: &Rect, d: i32) -> Rect {
    Rect { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}
/// Opaque colour.
pub fn solid(rgb: u32) -> u32 {
    0xff00_0000 | rgb
}
pub fn alpha(rgb: u32, a: u32) -> u32 {
    a << 24 | rgb & 0xff_ffff
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| {
        let (x, y) = ((a >> s & 0xff) as f32, (b >> s & 0xff) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    c(16) | c(8) | c(0)
}

/// A small picture, such as a site's icon.
pub struct Image(cairo::ImageSurface);

impl Image {
    /// From the contents of a PNG file.
    pub fn from_bytes(mut b: &[u8]) -> Option<Self> {
        cairo::ImageSurface::create_from_png(&mut b).ok().filter(|s| s.width() > 0 && s.height() > 0).map(Self)
    }
}

/// A finished picture in the dots of the screen, such as a wallpaper.
pub struct Surface(cairo::ImageSurface);

impl Surface {
    /// From 0x00RRGGBB values, top row first.
    pub fn from_pixels(w: i32, h: i32, px: &[u32]) -> Option<Self> {
        let mut s = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).ok()?;
        let stride = s.stride() as usize;
        {
            let mut data = s.data().ok()?;
            for (row, from) in data.chunks_mut(stride).zip(px.chunks(w as usize)) {
                for (to, p) in row.chunks_exact_mut(4).zip(from) {
                    to.copy_from_slice(&p.to_ne_bytes());
                }
            }
        }
        let k = DENSITY.get() as f64;
        s.set_device_scale(k, k);
        Some(Self(s))
    }
}

pub struct Font(FontDescription);

impl Font {
    /// In the desktop's own typeface. `px` is the height of the letters' square.
    pub fn new(px: i32, weight: i32) -> Self {
        let mut f = FontDescription::new();
        let usual = gtk::prelude::GtkSettingsExt::gtk_font_name(&gtk::Settings::default().expect("no display"));
        let family = usual.map(|n| FontDescription::from_string(&n)).and_then(|f| f.family().map(|f| f.to_string()));
        f.set_family(&format!("{},sans-serif", family.unwrap_or_else(|| "sans-serif".into())));
        f.set_weight(match weight { ..=300 => pango::Weight::Light, 301..=500 => pango::Weight::Normal, _ => pango::Weight::Semibold });
        f.set_absolute_size(px as f64 * pango::SCALE as f64);
        Self(f)
    }
}

/// The desktop's settings for text have changed, or the window moved to another screen.
pub fn new_text() {
    WORDS.set(None);
}

fn layout(s: &str, f: &Font) -> pango::Layout {
    WORDS.with_borrow_mut(|w| {
        let ctx = w.get_or_insert_with(|| {
            gdk::pango_context_get().expect("no display")
        });
        let l = pango::Layout::new(ctx);
        l.set_font_description(Some(&f.0));
        l.set_text(s.get(..s.floor_char_boundary(1200)).unwrap_or(s));
        l
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Back, Forward, Reload, Stop, Home, Star, StarFull, Menu, Plus, Close, Min, Max, Restore, Search, Lock, Open, Clock,
    Download, Gear, Sound, Muted, Moon, Panel, Globe, Folder, Check, Pause, Play, Mark, Shield, Timer, Picture, Brush, Gauge, Keys, Info, Sliders, More,
}

/// Stroke paths on a 24 by 24 grid: M/L move and line, C bezier, O circle (centre, radius), Z close. `F` fills.
fn icon_path(i: Icon) -> &'static str {
    use Icon::*;
    match i {
        Back => "M 19 12 L 5 12 M 11 6 L 5 12 L 11 18",
        Forward => "M 5 12 L 19 12 M 13 6 L 19 12 L 13 18",
        Reload => "M 19 12 C 19 15.9 15.9 19 12 19 C 8.1 19 5 15.9 5 12 C 5 8.1 8.1 5 12 5 C 14.4 5 16.5 6.2 18 8 M 18.4 4 L 18.4 8.4 L 14 8.4",
        Stop | Close => "M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5",
        Home => "M 4 11 L 12 4.5 L 20 11 M 6.5 9.5 L 6.5 19 L 17.5 19 L 17.5 9.5",
        Star => "M 12 4 L 14.4 9.2 L 20 9.9 L 15.9 13.8 L 17 19.4 L 12 16.6 L 7 19.4 L 8.1 13.8 L 4 9.9 L 9.6 9.2 Z",
        StarFull => "F M 12 4 L 14.4 9.2 L 20 9.9 L 15.9 13.8 L 17 19.4 L 12 16.6 L 7 19.4 L 8.1 13.8 L 4 9.9 L 9.6 9.2 Z",
        Menu => "M 5 8 L 19 8 M 5 12 L 19 12 M 5 16 L 19 16",
        Plus => "M 12 5.5 L 12 18.5 M 5.5 12 L 18.5 12",
        Min => "M 7 12 L 17 12",
        Max => "M 7.5 7.5 L 16.5 7.5 L 16.5 16.5 L 7.5 16.5 Z",
        Restore => "M 7 9.5 L 14.5 9.5 L 14.5 17 L 7 17 Z M 9.5 9.5 L 9.5 7 L 17 7 L 17 14.5 L 14.5 14.5",
        Search => "O 11 11 5.5 M 15 15 L 19 19",
        Lock => "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 8.5 C 8.8 4.2 15.2 4.2 15.2 8.5 L 15.2 11",
        Open => "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 7.5 C 8.8 3.4 14.6 3.4 15.2 7",
        Clock => "O 12 12 7.5 M 12 7.8 L 12 12 L 15 14",
        Download => "M 12 4.5 L 12 15 M 7.5 10.8 L 12 15.2 L 16.5 10.8 M 5 19 L 19 19",
        Gear => "M 4 8 L 9 8 M 13.5 8 L 20 8 O 11.2 8 2.2 M 4 16 L 11 16 M 15.5 16 L 20 16 O 13.2 16 2.2",
        Sound => "M 5 10 L 8 10 L 12 6.5 L 12 17.5 L 8 14 L 5 14 Z M 15 9.5 C 16.6 11 16.6 13 15 14.5 M 17.5 7.2 C 20.3 10 20.3 14 17.5 16.8",
        Muted => "M 5 10 L 8 10 L 12 6.5 L 12 17.5 L 8 14 L 5 14 Z M 15.5 10 L 19.5 14 M 19.5 10 L 15.5 14",
        Moon => "M 18.5 14.2 C 13.5 16 8 11 9.8 5.5 C 6 7 4.6 11.5 6.6 15 C 9 19.4 16 19.4 18.5 14.2 Z",
        Panel => "M 5 6 L 19 6 L 19 18 L 5 18 Z M 10 6 L 10 18",
        Globe => "O 12 12 7.5 M 4.5 12 L 19.5 12 M 12 4.5 C 7.6 8.6 7.6 15.4 12 19.5 M 12 4.5 C 16.4 8.6 16.4 15.4 12 19.5",
        Folder => "M 4.5 7 L 10 7 L 12 9.2 L 19.5 9.2 L 19.5 18 L 4.5 18 Z",
        Check => "M 5.5 12.5 L 10 17 L 18.5 7.5",
        Pause => "M 9 7 L 9 17 M 15 7 L 15 17",
        Play => "M 8.5 6.5 L 17.5 12 L 8.5 17.5 Z",
        Shield => "M 12 4 L 18.5 6.4 L 18.5 11.5 C 18.5 15.6 15.8 18.4 12 20 C 8.2 18.4 5.5 15.6 5.5 11.5 L 5.5 6.4 Z",
        Timer => "O 12 13 6.5 M 12 9.5 L 12 13 L 14.5 13 M 10 3.8 L 14 3.8 M 12 3.8 L 12 6.4",
        Picture => "M 4.5 6 L 19.5 6 L 19.5 18 L 4.5 18 Z M 4.5 15.5 L 9.5 11 L 13 14.4 L 15.4 12.4 L 19.5 15.8 O 15.4 9.2 1",
        Brush => "M 18.6 5.4 L 11 13 M 11 13 C 8.4 11.6 6 13.4 6.2 16 C 6.3 17.6 5.6 18.4 4.6 18.9 C 8.4 20 12.4 18 11 13",
        Gauge => "M 5.6 17.5 C 2 12 5.5 5.5 12 5.5 C 18.5 5.5 22 12 18.4 17.5 M 12 14 L 15.6 9.6 O 12 14 1.2",
        Keys => "M 3.5 7 L 20.5 7 L 20.5 17 L 3.5 17 Z M 7 10.2 L 7.1 10.2 M 10.3 10.2 L 10.4 10.2 M 13.6 10.2 L 13.7 10.2 M 17 10.2 L 17.1 10.2 M 8.5 13.8 L 15.5 13.8",
        Info => "O 12 12 7.5 M 12 11.4 L 12 15.8 M 12 8.4 L 12 8.5",
        Sliders => "M 4 8 L 9 8 M 13.5 8 L 20 8 O 11.2 8 2.2 M 4 16 L 11 16 M 15.5 16 L 20 16 O 13.2 16 2.2",
        More => "M 7 6.5 L 12.5 12 L 7 17.5 M 12.5 6.5 L 18 12 L 12.5 17.5",
        Mark => "M 7 4.5 L 17 4.5 L 17 19.5 L 12 15.6 L 7 19.5 Z",
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }
pub const LEFT: Align = Align::Left;
pub const CENTER: Align = Align::Center;
pub const RIGHT: Align = Align::Right;

/// Where to draw. Copies draw on the same picture.
#[derive(Clone)]
pub struct Canvas(pub cairo::Context);

impl Canvas {
    fn ink(&self, argb: u32) {
        let c = |s: u32| (argb >> s & 255) as f64 / 255.0;
        self.0.set_source_rgba(c(16), c(8), c(0), c(24));
    }
    fn paint(&self) {
        let _ = self.0.fill();
    }

    /// Draw only inside `r` until `unclip`.
    pub fn clip(&self, r: &Rect) {
        let _ = self.0.save();
        self.0.rectangle(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64);
        self.0.clip();
    }
    pub fn unclip(&self) {
        let _ = self.0.restore();
    }

    pub fn fill(&self, r: &Rect, rgb: u32) {
        self.ink(solid(rgb));
        self.0.rectangle(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64);
        self.paint();
    }

    fn round_path(&self, r: &Rect, radius: i32) {
        let (x, y, w, h) = (r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64);
        let d = (radius as f64).min(w / 2.0).min(h / 2.0).max(0.0);
        let c = &self.0;
        c.new_sub_path();
        c.arc(x + w - d, y + d, d, -PI / 2.0, 0.0);
        c.arc(x + w - d, y + h - d, d, 0.0, PI / 2.0);
        c.arc(x + d, y + h - d, d, PI / 2.0, PI);
        c.arc(x + d, y + d, d, PI, PI * 1.5);
        c.close_path();
    }

    pub fn round(&self, r: &Rect, radius: i32, argb: u32) {
        if r.right > r.left && r.bottom > r.top {
            self.round_path(r, radius);
            self.ink(argb);
            self.paint();
        }
    }

    pub fn outline(&self, r: &Rect, radius: i32, width: f32, argb: u32) {
        self.round_path(r, radius);
        self.stroke(width, argb);
    }

    fn stroke(&self, width: f32, argb: u32) {
        self.ink(argb);
        self.0.set_line_width(width as f64);
        self.0.set_line_cap(cairo::LineCap::Round);
        self.0.set_line_join(cairo::LineJoin::Round);
        let _ = self.0.stroke();
    }

    /// Part of a circle, for progress rings. Degrees, clockwise from the top.
    pub fn arc(&self, r: &Rect, width: f32, argb: u32, from: f32, sweep: f32) {
        let a = |d: f32| (d as f64 - 90.0).to_radians();
        self.0.new_sub_path();
        self.0.arc((r.left + r.right) as f64 / 2.0, (r.top + r.bottom) as f64 / 2.0, (r.right - r.left) as f64 / 2.0, a(from), a(from + sweep));
        self.stroke(width, argb);
    }

    /// Centred on cx, cy, in a square of `size`.
    pub fn icon(&self, i: Icon, cx: i32, cy: i32, size: i32, rgb: u32) {
        let k = size as f64 / 24.0;
        let (ox, oy) = (cx as f64 - size as f64 / 2.0, cy as f64 - size as f64 / 2.0);
        let mut words = icon_path(i).split_whitespace();
        let mut full = false;
        self.0.new_path();
        while let Some(op) = words.next() {
            let mut n = || words.next().and_then(|w| w.parse::<f64>().ok()).unwrap_or(0.0);
            match op {
                "F" => full = true,
                "M" => { let (x, y) = (n(), n()); self.0.move_to(ox + x * k, oy + y * k) }
                "L" => { let (x, y) = (n(), n()); self.0.line_to(ox + x * k, oy + y * k) }
                "C" => {
                    let p = [n(), n(), n(), n(), n(), n()];
                    self.0.curve_to(ox + p[0] * k, oy + p[1] * k, ox + p[2] * k, oy + p[3] * k, ox + p[4] * k, oy + p[5] * k);
                }
                "O" => {
                    let (x, y, r) = (n(), n(), n());
                    self.0.new_sub_path();
                    self.0.arc(ox + x * k, oy + y * k, r * k, 0.0, PI * 2.0);
                }
                _ => self.0.close_path(),
            }
        }
        if full {
            self.ink(solid(rgb));
            let _ = self.0.fill_preserve();
        }
        self.stroke(1.7 * k as f32, solid(rgb));
    }

    /// A filled shape with straight sides.
    pub fn poly(&self, pts: &[(f32, f32)], argb: u32) {
        self.0.new_path();
        pts.iter().for_each(|p| self.0.line_to(p.0 as f64, p.1 as f64));
        self.ink(argb);
        self.paint();
    }
    pub fn dot(&self, cx: f32, cy: f32, r: f32, argb: u32) {
        self.0.new_path();
        self.0.arc(cx as f64, cy as f64, r as f64, 0.0, PI * 2.0);
        self.ink(argb);
        self.paint();
    }

    /// The mark: an open eye with three lashes. `back` is the colour behind it.
    pub fn logo(&self, x: i32, y: i32, size: i32, main: u32, back: u32) {
        let k = size as f64 / 100.0;
        let at = |px: f64, py: f64| (x as f64 + px * k, y as f64 + py * k);
        let curve = |p: [(f64, f64); 3]| {
            let [a, b, c] = p.map(|p| at(p.0, p.1));
            self.0.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
        };
        self.0.new_path();
        let s = at(4.0, 58.0);
        self.0.move_to(s.0, s.1);
        curve([(24.0, 22.0), (76.0, 22.0), (96.0, 58.0)]);
        curve([(76.0, 94.0), (24.0, 94.0), (4.0, 58.0)]);
        self.ink(solid(main));
        self.paint();
        for (px, py, r, c) in [(50.0, 58.0, 19.0, back), (57.0, 51.0, 6.5, main)] {
            let p = at(px, py);
            self.dot(p.0 as f32, p.1 as f32, (r * k) as f32, solid(c));
        }
        self.0.new_path();
        for (a, b) in [((26.0, 24.0), (18.0, 11.0)), ((50.0, 19.0), (50.0, 4.0)), ((74.0, 24.0), (82.0, 11.0))] {
            let (a, b) = (at(a.0, a.1), at(b.0, b.1));
            self.0.move_to(a.0, a.1);
            self.0.line_to(b.0, b.1);
        }
        self.stroke(8.0 * k as f32, solid(main));
    }

    pub fn image(&self, i: &Image, r: &Rect) {
        let c = &self.0;
        let _ = c.save();
        c.translate(r.left as f64, r.top as f64);
        c.scale((r.right - r.left) as f64 / i.0.width() as f64, (r.bottom - r.top) as f64 / i.0.height() as f64);
        if c.set_source_surface(&i.0, 0.0, 0.0).is_ok() {
            c.source().set_filter(cairo::Filter::Good);
            let _ = c.paint();
        }
        let _ = c.restore();
    }
    pub fn surface(&self, s: &Surface, x: i32, y: i32) {
        if self.0.set_source_surface(&s.0, x as f64, y as f64).is_ok() {
            let _ = self.0.paint();
        }
    }

    fn words(&self, l: &pango::Layout, r: &Rect, rgb: u32, align: Align) {
        if r.right <= r.left {
            return;
        }
        l.set_width((r.right - r.left) * pango::SCALE);
        l.set_ellipsize(pango::EllipsizeMode::End);
        l.set_alignment(match align { Align::Left => pango::Alignment::Left, Align::Center => pango::Alignment::Center, Align::Right => pango::Alignment::Right });
        l.set_auto_dir(false); // a title in Arabic still starts where the others do
        self.ink(solid(rgb));
        let top = if l.line_count() > 1 { r.top } else { r.top + (r.bottom - r.top - l.pixel_size().1) / 2 };
        self.0.move_to(r.left as f64, top as f64);
        pangocairo::functions::show_layout(&self.0, l);
    }
    /// One line, in the middle of the height of `r`. What does not fit ends in dots.
    pub fn text(&self, s: &str, r: &Rect, f: &Font, rgb: u32, align: Align) {
        let l = layout(s, f);
        l.set_single_paragraph_mode(true);
        self.words(&l, r, rgb, align);
    }
    /// Several lines, from the top of `r`.
    pub fn para(&self, s: &str, r: &Rect, f: &Font, rgb: u32, align: Align) {
        let l = layout(s, f);
        l.set_wrap(pango::WrapMode::WordChar);
        l.set_height((r.bottom - r.top) * pango::SCALE);
        self.words(&l, r, rgb, align);
    }
    pub fn width(&self, s: &str, f: &Font) -> i32 {
        let l = layout(s, f);
        l.set_single_paragraph_mode(true);
        l.pixel_size().0 + 1
    }
}
