//! Everything you see: layout, painting, mouse handling, menus and dialogs.
//! Painting also records what was drawn where (`hits`), and mouse handling only looks there.
use super::*;
use windows::core::PCWSTR;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{IsOS, ShellExecuteW, OS_DOMAINMEMBER};

/// Name, colour on dark, colour on light.
pub const ACCENTS: [(&str, u32, u32); 12] = [
    ("Lagoon", 0x54c7b4, 0x0f7f70),
    ("Harbor", 0x6fb1f2, 0x1d66ad),
    ("Buoy", 0xf28a6f, 0xb8452a),
    ("Lamp", 0xe6b455, 0x8a5f06),
    ("Heather", 0xb59cf0, 0x6a4bb8),
    ("Rose", 0xf387ad, 0xb02c62),
    ("Fern", 0x86cf7c, 0x2f7a30),
    ("Lime", 0xc3d65a, 0x62700c),
    ("Ice", 0x74d3ec, 0x0c7390),
    ("Orchid", 0xe08bea, 0x9333a3),
    ("Clay", 0xd3a07c, 0x8a5330),
    ("Slate", 0xa9b7c4, 0x4c5c6b),
];
pub const SUGGEST_H: i32 = 40;
/// The card about finished downloads, and how long it stays.
const CARD_W: i32 = 320;
const CARD_H: i32 = 108;
const CARD_MS: u32 = 7000;
const TOP: i32 = 48;
/// Height of the tabs across the top.
const STRIP: i32 = 40;
const SIDE: i32 = 236;
const RAIL: i32 = 60;
const TAB_H: i32 = 38;
const TAB_MIN: i32 = 42;
const TAB_MAX: i32 = 224;
const BAR: i32 = 34;
const ROW_H: i32 = 56;
const SLEEP: [(u64, &str); 5] = [(1, "1 min"), (5, "5 min"), (15, "15 min"), (60, "1 hour"), (0, "Never")];
const LIMITS: [(u64, &str); 4] = [(0, "Off"), (500, "500 MB"), (800, "800 MB"), (1500, "1.5 GB")];
const DROPS: [(u64, &str); 4] = [(0, "Never"), (15, "15 min"), (30, "30 min"), (60, "1 hour")];
const BLINKS: [(u64, &str); 4] = [(5, "5 min"), (10, "10 min"), (30, "30 min"), (60, "1 hour")];
const SECTIONS: [(&str, &str, Icon); 8] = [
    ("Appearance", "Wallpaper, theme and layout", Icon::Brush),
    ("Home page", "What you see first", Icon::Home),
    ("Tabs and memory", "Sleeping tabs and limits", Icon::Gauge),
    ("Privacy", "Ads, private tabs and traces", Icon::Shield),
    ("DNS", "Who looks up site addresses for this browser", Icon::Globe),
    ("General", "Search, bookmarks and your files", Icon::Sliders),
    ("Shortcuts", "Every keyboard shortcut", Icon::Keys),
    ("About", "Version and author", Icon::Info),
];
pub const SECT_DNS: usize = 4;
/// Settings row that picks the section, in a narrow window.
const ROW_SECTION: u8 = 90;
const KEYS: [(&str, &str); 24] = [
    ("New tab", "Ctrl+T"), ("Close tab", "Ctrl+W"),
    ("Reopen closed tab", "Ctrl+Shift+T"), ("Next tab", "Ctrl+Tab"),
    ("Go to tab 1 to 9", "Ctrl+1 to 9"), ("Address box", "Ctrl+L"),
    ("Blink tab", "Ctrl+Shift+B"), ("Private window", "Ctrl+Shift+N"),
    ("Home", "Alt+Home"), ("Reload", "F5"),
    ("Back", "Alt+Left"), ("Forward", "Alt+Right"),
    ("Bookmark this page", "Ctrl+D"), ("Bookmarks", "Ctrl+Shift+O"),
    ("History", "Ctrl+H"), ("Downloads", "Ctrl+J"),
    ("Find on page", "Ctrl+F"), ("Print", "Ctrl+P"),
    ("Reader mode", "F9"), ("Picture-in-picture", "Alt+P"),
    ("Bookmarks bar, or small sidebar", "Ctrl+B"), ("Sleep other tabs", "Ctrl+Shift+S"),
    ("Settings", "Ctrl+,"), ("Full screen", "F11"),
];
const RUNTIME_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/consumer/";

#[derive(Clone, Copy)]
pub struct Colors { pub bar: u32, pub page: u32, pub field: u32, pub hover: u32, pub line: u32, pub text: u32, pub dim: u32, pub accent: u32, pub on_accent: u32 }

pub struct Layout {
    /// Bottom of the tabs across the top. 0 when they are in the sidebar.
    pub strip: i32,
    pub side: i32,
    pub top: i32,
    pub content: RECT,
}

/// Local time now, or of a Unix time.
pub fn local_time(unix: Option<u64>) -> SYSTEMTIME {
    let mut out = SYSTEMTIME::default();
    let Some(t) = unix else { return unsafe { GetLocalTime() } };
    let n = (t + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut out);
    }
    out
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn when(t: u64) -> String {
    let (a, n) = (local_time(Some(t)), local_time(None));
    let clock = format!("{:02}:{:02}", a.wHour, a.wMinute);
    if (a.wYear, a.wMonth, a.wDay) == (n.wYear, n.wMonth, n.wDay) {
        return format!("Today {clock}");
    }
    let m = MONTHS[(a.wMonth.clamp(1, 12) - 1) as usize].get(..3).unwrap_or("");
    if a.wYear == n.wYear { format!("{} {m} {clock}", a.wDay) } else { format!("{} {m} {}", a.wDay, a.wYear) }
}

enum Control {
    Pick(Vec<String>, usize),
    Swatches(usize),
    Switch(bool),
    Button(&'static str),
    Info,
    /// Text typed in place, and what to show while it is empty.
    Field(String, &'static str),
    /// Small pictures of every wallpaper.
    Walls(usize),
    /// A card for each DNS server.
    Servers(usize),
    /// A ring, filled from 0 to 1.
    Ring(f32),
    Keys,
}

/// Id, title, explanation, control.
type Line = (u8, &'static str, String, Control);

fn pick(v: &[&str], n: usize) -> Control {
    Control::Pick(v.iter().map(|s| s.to_string()).collect(), n)
}
fn pick_of<const N: usize>(v: [(u64, &'static str); N], now: u64, usual: usize) -> Control {
    pick(&v.map(|x| x.1), v.iter().position(|x| x.0 == now).unwrap_or(usual))
}

/// The useful end of a DNS description: "9.9.9.9, blocks harmful sites" becomes "Blocks harmful sites".
fn dns_gist(n: usize) -> String {
    let t = DNS[n].1.rsplit(", ").next().unwrap_or("");
    t.chars().take(1).flat_map(char::to_uppercase).chain(t.chars().skip(1)).collect()
}

struct Row {
    title: String,
    sub: String,
    right: String,
    icon: Option<Rc<Image>>,
    glyph: Icon,
}

impl App {
    pub fn col(&self) -> Colors {
        let a = ACCENTS[self.set.accent];
        // A private window is always tinted violet-grey, so it cannot be mistaken for a normal one.
        match (self.dark, self.private) {
            (true, false) => Colors { bar: 0x10181c, page: 0x151f24, field: 0x1f2b31, hover: 0x24323a, line: 0x26343b, text: 0xe9eff0, dim: 0x93a3aa, accent: a.1, on_accent: 0x0b1518 },
            (true, true) => Colors { bar: 0x1a1624, page: 0x201b2c, field: 0x2b253a, hover: 0x342d46, line: 0x352e46, text: 0xefecf5, dim: 0xa59db8, accent: a.1, on_accent: 0x0b1518 },
            (false, false) => Colors { bar: 0xdfe7e8, page: 0xf3f6f6, field: 0xffffff, hover: 0xcdd8da, line: 0xcfd9db, text: 0x182428, dim: 0x57676d, accent: a.2, on_accent: 0xffffff },
            (false, true) => Colors { bar: 0xdcd6ea, page: 0xf1eef7, field: 0xffffff, hover: 0xcbc3de, line: 0xcdc6de, text: 0x211a30, dim: 0x625878, accent: a.2, on_accent: 0xffffff },
        }
    }

    pub fn client(&self) -> RECT {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        r
    }

    pub fn layout(&self) -> Layout {
        let r = self.client();
        if self.full() || self.tour.is_some() {
            return Layout { strip: 0, side: 0, top: 0, content: r };
        }
        let (strip, side) = match self.set.tabs_side {
            true => (0, self.s(if self.set.rail || r.right < self.s(720) { RAIL } else { SIDE })),
            false => (self.s(STRIP), 0),
        };
        let top = strip + self.s(TOP);
        let under = top + if self.bar_on() { self.s(BAR) } else { 0 };
        Layout { strip, side, top, content: RECT { left: side, top: under, right: r.right.max(side), bottom: r.bottom.max(under) } }
    }
    fn bar_on(&self) -> bool {
        self.set.marks_bar && !self.marks.is_empty()
    }
    /// Width of the DNS button in the top bar. Only its icon is left in a narrow window.
    fn dns_w(&self, l: &Layout) -> i32 {
        self.s(if l.content.right - l.side < self.s(800) { 36 } else { 124 })
    }

    /// Width of the memory meter beside the address box. Only its ring is left in a narrow window.
    fn mem_w(&self, l: &Layout) -> i32 {
        self.s(if l.content.right - l.side < self.s(800) { 36 } else { 96 })
    }

    /// Where the address box sits: in the top bar, or in the middle of the home page.
    pub fn box_rect(&self) -> RECT {
        let l = self.layout();
        let w = l.content.right - l.content.left;
        if self.cur().page == Page::Home {
            let bw = (w - self.s(64)).clamp(self.s(160), self.s(600));
            let y = l.content.top + self.home_top() + self.s(136);
            return rect(l.content.left + (w - bw) / 2, y, bw, self.s(52));
        }
        self.bar_rect(&l)
    }
    /// The middle of the top bar: the address box, or room for a message.
    fn bar_rect(&self, l: &Layout) -> RECT {
        // Keep clear of back, forward, reload and home on the left. On the right are memory, DNS and menu, and
        // the window buttons, or with tabs across the top the downloads.
        let (a, b) = (l.side + self.s(160), l.content.right - self.s(if l.strip > 0 { 96 } else { 202 }) - self.dns_w(l) - self.mem_w(l));
        let bw = (b - a).clamp(self.s(80), self.s(if l.strip > 0 { 900 } else { 720 }));
        rect(a + ((b - a - bw) / 2).max(0), l.strip + self.s(7), bw, self.s(34))
    }
    fn home_top(&self) -> i32 {
        let c = self.layout().content;
        ((c.bottom - c.top) * 38 / 100 - self.s(150)).max(self.s(12))
    }

    /// For the window frame: 0 = not the title area, 1 = empty (drags the window), 2 = maximise button, 3 = another button.
    pub fn frame_at(&self, x: i32, y: i32) -> u8 {
        if self.full() || y >= self.layout().top.max(self.s(TOP)) {
            return 0;
        }
        match self.find(x, y) {
            None => 1,
            Some(Hit::Max) => 2,
            Some(_) => 3,
        }
    }

    fn find(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|h| hit(&h.0, x, y)).map(|h| h.1)
    }

    // ---- painting ----

    pub fn paint(&mut self, dc: HDC) {
        let r = self.client();
        if r.right < 1 || r.bottom < 1 || self.tabs.is_empty() {
            return;
        }
        if self.back_buf.as_ref().is_none_or(|b| (b.w, b.h) != (r.right, r.bottom)) {
            self.back_buf = Some(Surface::new(dc, r.right, r.bottom));
        }
        let Some(buf) = self.back_buf.take() else { return };
        self.hits.clear();
        {
            let c = Canvas::new(buf.dc);
            let l = self.layout();
            if let Some(n) = self.tour {
                self.paint_tour(&c, &r, n);
            } else {
                c.fill(&r, self.col().bar);
                if !self.full() {
                    self.paint_top(&c, &l);
                    if l.strip > 0 {
                        self.paint_strip(&c, &l);
                    } else {
                        self.paint_side(&c, &l);
                    }
                    self.paint_bar(&c, &l);
                }
                self.paint_page(&c, &l);
            }
        }
        buf.copy_to(dc);
        self.back_buf = Some(buf);
    }

    fn put_hit(&mut self, r: RECT, h: Hit) -> bool {
        let r = match self.clip {
            Some(c) => RECT { left: r.left.max(c.left), top: r.top.max(c.top), right: r.right.min(c.right), bottom: r.bottom.min(c.bottom) },
            None => r,
        };
        self.hits.push((r, h));
        self.hover == Some(h)
    }

    /// Square icon button with a rounded hover shade.
    fn button(&mut self, c: &Canvas, r: RECT, i: Icon, h: Hit, on: bool, color: Option<u32>) {
        let k = self.col();
        let hot = self.put_hit(r, h) && on;
        if hot {
            c.round(&inset(&r, self.s(3)), self.s(8), solid(k.hover));
        }
        let ink = if on { color.unwrap_or(if hot { k.text } else { k.dim }) } else { mix(k.dim, k.bar, 0.65) };
        c.icon(i, (r.left + r.right) / 2, (r.top + r.bottom) / 2, self.s(20), ink);
    }

    fn window_buttons(&mut self, c: &Canvas, right: i32, ink: u32, shade: u32) {
        let w = self.s(46);
        let max = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for (n, i, hit) in [(1, Icon::Close, Hit::Close), (2, if max { Icon::Restore } else { Icon::Max }, Hit::Max), (3, Icon::Min, Hit::Min)] {
            let r = rect(right - w * n, 0, w, self.s(36));
            let hot = self.put_hit(r, hit);
            if hot {
                c.fill(&r, if hit == Hit::Close { 0xc42b1c } else { shade });
            }
            c.icon(i, (r.left + r.right) / 2, r.bottom / 2, self.s(18), if hot && hit == Hit::Close { 0xffffff } else { ink });
        }
    }

    /// Bookmarks under the address box, as many as fit.
    fn paint_bar(&mut self, c: &Canvas, l: &Layout) {
        if !self.bar_on() {
            return;
        }
        let k = self.col();
        let (h, y, more) = (self.s(BAR - 4), l.top, self.s(30));
        let end = l.content.right - self.s(8);
        let mut x = l.side + self.s(8);
        for i in 0..self.marks.len() {
            let w = c.width(&self.marks[i].title, &self.fonts.small).min(self.s(130)) + self.s(38);
            if x + w > end - if i + 1 < self.marks.len() { more } else { 0 } {
                self.button(c, rect(end - more, y, more, h), Icon::More, Hit::BarMore, true, None);
                return;
            }
            let r = rect(x, y, w, h);
            let hot = self.put_hit(r, Hit::BarMark(i));
            if hot {
                c.round(&r, self.s(8), solid(k.hover));
            }
            let m = &self.marks[i];
            let host = host_of(&m.url);
            self.site_icon(c, x + self.s(16), y + h / 2, self.s(16), self.icons.get(host).map(|i| &**i), host);
            c.text(&m.title, &rect(x + self.s(29), y, w - self.s(34), h), &self.fonts.small, if hot { k.text } else { mix(k.text, k.dim, 0.5) }, LEFT);
            x += w + self.s(2);
        }
    }

    /// The DNS in use, always in sight. Click it to change.
    fn paint_dns(&mut self, c: &Canvas, r: RECT) {
        let k = self.col();
        let hot = self.put_hit(r, Hit::Dns);
        let warn = self.cur().lost && self.set.dns != 0;
        let ink = match (warn, self.dark, self.set.dns) {
            (true, true, _) => 0xf0a070,
            (true, false, _) => 0xa8480f,
            (_, _, 0) => k.dim,
            _ => k.accent,
        };
        c.round(&inset(&r, self.s(3)), self.s(9), solid(if hot { k.hover } else { k.field }));
        let mid = (r.top + r.bottom) / 2;
        if r.right - r.left < self.s(60) {
            return c.icon(Icon::Shield, (r.left + r.right) / 2, mid, self.s(18), ink);
        }
        c.icon(Icon::Shield, r.left + self.s(18), mid, self.s(17), ink);
        let name = if self.set.dns == 0 { "System DNS" } else { DNS[self.set.dns].0 };
        c.text(name, &RECT { left: r.left + self.s(31), right: r.right - self.s(8), ..r }, &self.fonts.small, if warn { ink } else { k.text }, LEFT);
    }

    /// Memory in use. The ring fills towards the memory limit. Click it to put the other tabs to sleep.
    fn paint_mem(&mut self, c: &Canvas, r: RECT) {
        let k = self.col();
        let hot = self.put_hit(r, Hit::SleepOthers);
        let q = inset(&r, self.s(3));
        c.round(&q, self.s(9), solid(if hot { k.hover } else { k.field }));
        let (share, wide) = (self.mem_share(), r.right - r.left > self.s(60));
        let (d, mid) = (self.s(15), (r.top + r.bottom) / 2);
        let ring = rect(if wide { r.left + self.s(12) } else { (r.left + r.right - d) / 2 }, mid - d / 2, d, d);
        let ink = match (share >= 1.0, self.dark) {
            (true, true) => 0xf0a070,
            (true, false) => 0xa8480f,
            _ => k.accent,
        };
        c.arc(&ring, self.s(3) as f32, solid(mix(k.field, k.dim, 0.4)), 0.0, 360.0);
        if share > 0.0 {
            c.arc(&ring, self.s(3) as f32, solid(ink), 0.0, share * 360.0);
        }
        if wide {
            let t = format!("{} MB", self.mem.0 + self.mem.1);
            c.text(&t, &RECT { left: ring.right + self.s(7), right: r.right - self.s(5), ..r }, &self.fonts.small, k.text, LEFT);
        }
    }

    fn paint_top(&mut self, c: &Canvas, l: &Layout) {
        let k = self.col();
        let right = l.content.right;
        self.window_buttons(c, right, k.text, k.hover);
        let b = self.s(36);
        let y = l.strip + (l.top - l.strip - b) / 2;
        let (web, back, fwd, loading) = {
            let t = self.cur();
            (t.page == Page::Web, t.back, t.fwd, t.loading)
        };
        let x = l.side + self.s(8);
        self.button(c, rect(x, y, b, b), Icon::Back, Hit::Back, back, None);
        self.button(c, rect(x + b, y, b, b), Icon::Forward, Hit::Forward, fwd, None);
        self.button(c, rect(x + b * 2, y, b, b), if loading { Icon::Stop } else { Icon::Reload }, Hit::Reload, web, None);
        let at_home = self.cur().page == Page::Home && !self.set.home_site;
        self.button(c, rect(x + b * 3, y, b, b), Icon::Home, Hit::Home, true, at_home.then_some(k.accent));
        let mx = right - b - self.s(8) - if l.strip > 0 { 0 } else { self.s(46) * 3 };
        self.button(c, rect(mx, y, b, b), Icon::Menu, Hit::Menu, true, None);
        let mut dx = mx;
        if l.strip > 0 {
            dx -= b;
            self.downloads_button(c, rect(dx, y, b, b));
        }
        let dw = self.dns_w(l);
        self.paint_dns(c, rect(dx - dw, y, dw, b));
        let mw = self.mem_w(l);
        self.paint_mem(c, rect(dx - dw - mw, y, mw, b));
        let r = self.bar_rect(l);
        // The sidebar shows messages at its foot. Without it they take the place of the address for a moment.
        let news = self.toast.as_ref().filter(|_| l.strip > 0 && !self.editing).map(|t| t.0.clone());
        if self.cur().page == Page::Home {
            if let Some(t) = news {
                c.text(&t, &r, &self.fonts.edit, k.text, CENTER);
            }
            return;
        }

        // address pill
        let hot = self.put_hit(r, Hit::Omni);
        c.round(&r, self.s(17), solid(if hot && !self.editing { mix(k.field, k.hover, 0.5) } else { k.field }));
        if self.editing {
            c.outline(&r, self.s(17), self.s(2) as f32, solid(k.accent));
        }
        let mid = (r.top + r.bottom) / 2;
        if self.editing {
            c.icon(Icon::Search, r.left + self.s(20), mid, self.s(17), k.dim);
            return;
        }
        if let Some(t) = news {
            c.dot((r.left + self.s(20)) as f32, mid as f32, self.s(4) as f32, solid(k.accent));
            c.text(&t, &RECT { left: r.left + self.s(36), right: r.right - self.s(12), ..r }, &self.fonts.edit, k.text, LEFT);
            return;
        }
        if !web {
            let name = self.cur().label().to_string();
            c.text(&name, &r, &self.fonts.edit, k.dim, CENTER);
            return;
        }
        let url = self.cur().url.clone();
        let plain = url.starts_with("http://") && !["localhost", "127.0.0.1"].contains(&host_of(&url));
        let warn = if self.dark { 0xf0a070 } else { 0xa8480f };
        let glyph = if url.starts_with("https://") { Icon::Lock } else if plain { Icon::Open } else { Icon::Globe };
        c.icon(glyph, r.left + self.s(20), mid, self.s(16), if plain { warn } else { k.dim });
        let mut x = r.left + self.s(36);
        let end = r.right - self.s(40);
        if plain {
            let t = "Not secure";
            let tw = c.width(t, &self.fonts.small);
            c.text(t, &rect(x, r.top, tw, r.bottom - r.top), &self.fonts.small, warn, LEFT);
            x += tw + self.s(10);
        }
        // The site's name stands out; the rest of the address steps back.
        let host = host_of(&url);
        let shown = url.strip_prefix("https://").or(url.strip_prefix("http://")).unwrap_or(&url);
        let shown = shown.strip_suffix('/').filter(|s| *s == host).unwrap_or(shown);
        match shown.split_once(host).filter(|p| p.0.is_empty() && !host.is_empty()) {
            Some((_, rest)) => {
                let hw = c.width(host, &self.fonts.edit).min(end - x);
                c.text(host, &rect(x, r.top, hw, r.bottom - r.top), &self.fonts.edit, k.text, LEFT);
                if x + hw < end - self.s(20) {
                    c.text(rest, &RECT { left: x + hw, right: end, ..r }, &self.fonts.edit, k.dim, LEFT);
                }
            }
            None => c.text(shown, &RECT { left: x, right: end, ..r }, &self.fonts.edit, k.text, LEFT),
        }
        let starred = self.marks.iter().any(|m| m.url == url);
        let sr = rect(r.right - self.s(36), r.top, self.s(34), r.bottom - r.top);
        self.button(c, sr, if starred { Icon::StarFull } else { Icon::Star }, Hit::Star, true, starred.then_some(k.accent));
    }

    fn site_icon(&self, c: &Canvas, cx: i32, cy: i32, size: i32, img: Option<&Image>, name: &str) {
        let r = rect(cx - size / 2, cy - size / 2, size, size);
        if let Some(i) = img {
            return c.image(i, &r);
        }
        // No icon yet: a coloured letter, always the same colour for the same site.
        let n = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let tone = [0x2f8f83, 0x3f78b5, 0xb8603f, 0x8a6bc2, 0x9a7a1d, 0x4c8a4a][n as usize % 6];
        c.round(&r, size * 3 / 10, solid(tone));
        let l = name.trim_start_matches("www.").chars().next().unwrap_or('?').to_uppercase().to_string();
        c.text(&l, &r, if size > self.s(24) { &self.fonts.bold } else { &self.fonts.small }, 0xffffff, CENTER);
    }

    /// Opens the Downloads page. A ring around it fills while something is downloading.
    fn downloads_button(&mut self, c: &Canvas, r: RECT) {
        let k = self.col();
        let here = self.cur().page == Page::Downloads;
        self.button(c, r, Icon::Download, Hit::Page(Page::Downloads), true, here.then_some(k.accent));
        let busy = self.dls.iter().filter(|d| d.state == DlState::Running).fold((0, 0), |a, d| (a.0 + d.d.bytes, a.1 + d.total));
        if busy.1 > 0 {
            let ring = rect((r.left + r.right) / 2 - self.s(16), (r.top + r.bottom) / 2 - self.s(16), self.s(32), self.s(32));
            c.arc(&ring, self.s(2) as f32, solid(k.accent), 0.0, (busy.0 as f32 / busy.1 as f32).min(1.0) * 360.0);
        }
    }

    /// Tabs across the top. They share the room, down to the width of an icon, and then they scroll.
    fn paint_strip(&mut self, c: &Canvas, l: &Layout) {
        let k = self.col();
        let ls = self.s(22);
        c.logo(self.s(14), (l.strip - ls) / 2, ls, k.accent, k.bar);
        let mut x0 = self.s(46);
        if self.private {
            let w = c.width("Private", &self.fonts.bold);
            c.text("Private", &rect(x0, 0, w, l.strip), &self.fonts.bold, k.text, LEFT);
            x0 += w + self.s(12);
        }
        // Room for the new tab and Blink tab buttons, for a place to drag the window by, and for the window buttons.
        let mut room = (l.content.right - self.s(46 * 3 + 34 * 2 + 28) - x0).max(self.s(TAB_MIN));
        // The Blink tab button has its name on it, until the tabs need that room.
        let blink_w = c.width("Blink tab", &self.fonts.small) + self.s(42);
        let named = room - blink_w >= self.s(112) * self.tabs.len() as i32;
        if named {
            room -= blink_w - self.s(26);
        }
        let step = (room / self.tabs.len() as i32).clamp(self.s(TAB_MIN), self.s(TAB_MAX));
        let total = step * self.tabs.len() as i32;
        if std::mem::take(&mut self.show_tab) {
            let at = step * self.active as i32;
            self.side_scroll = self.side_scroll.clamp((at + step - room).min(at), at);
        }
        self.side_scroll = self.side_scroll.clamp(0, (total - room).max(0));
        let area = RECT { left: x0, top: 0, right: x0 + total.min(room), bottom: l.strip };
        unsafe {
            SaveDC(c.dc);
            IntersectClipRect(c.dc, area.left, area.top, area.right, area.bottom);
        }
        let tc = Canvas::new(c.dc); // takes over the clip
        for i in 0..self.tabs.len() {
            let r = rect(x0 + step * i as i32 - self.side_scroll, self.s(5), step - self.s(4), l.strip - self.s(7));
            if r.right < area.left || r.left > area.right {
                continue;
            }
            self.paint_tab(&tc, i, r, &area, step >= self.s(100));
            if i != self.active && i + 1 != self.active {
                tc.fill(&rect(r.right + self.s(2), l.strip / 2 - self.s(8), 1, self.s(17)), k.line);
            }
        }
        drop(tc);
        let _ = unsafe { RestoreDC(c.dc, -1) };
        let (b, y) = (self.s(34), (l.strip - self.s(34)) / 2 + self.s(1));
        self.button(c, rect(area.right, y, b, b), Icon::Plus, Hit::NewTab, true, None);
        let q = rect(area.right + b + self.s(4), self.s(7), blink_w, l.strip - self.s(11));
        if !named {
            self.button(c, rect(area.right + b, y, b, b), Icon::Timer, Hit::BlinkTab, true, Some(k.accent));
            return;
        }
        let hot = self.put_hit(q, Hit::BlinkTab);
        c.round(&q, self.s(9), solid(if hot { k.hover } else { mix(k.bar, k.hover, 0.45) }));
        c.icon(Icon::Timer, q.left + self.s(17), (q.top + q.bottom) / 2, self.s(17), k.accent);
        c.text("Blink tab", &RECT { left: q.left + self.s(30), ..q }, &self.fonts.small, k.text, LEFT);
    }

    fn paint_side(&mut self, c: &Canvas, l: &Layout) {
        let k = self.col();
        let wide = l.side > self.s(RAIL);
        let pad = self.s(10);
        let bottom = l.content.bottom;
        // header
        let ls = self.s(24);
        let lx = if wide { self.s(18) } else { (l.side - ls) / 2 };
        if !wide {
            let r = rect(self.s(8), self.s(4), l.side - self.s(16), l.top - self.s(8));
            if self.put_hit(r, Hit::Rail) {
                c.round(&r, self.s(9), solid(k.hover));
            }
        }
        c.logo(lx, (l.top - ls) / 2, ls, k.accent, k.bar);
        if wide {
            let name = if self.private { "Private" } else { NAME };
            c.text(name, &rect(lx + ls + self.s(10), 0, self.s(130), l.top), &self.fonts.bold, k.text, LEFT);
            let b = self.s(36);
            self.button(c, rect(l.side - b - self.s(6), (l.top - b) / 2, b, b), Icon::Panel, Hit::Rail, true, None);
        }
        // footer
        let fh = self.s(if wide { 88 } else { 164 });
        let fy = bottom - fh;
        let pages = [(Icon::Mark, Page::Marks), (Icon::Clock, Page::History), (Icon::Download, Page::Downloads), (Icon::Gear, Page::Settings)];
        let cur = self.cur().page;
        let b = self.s(40);
        for (n, (i, p)) in pages.into_iter().enumerate() {
            let n = n as i32;
            let r = if wide { rect(pad + n * (l.side - pad * 2 - b) / 3, fy + self.s(6), b, b) } else { rect((l.side - b) / 2, fy + self.s(6) + n * self.s(38), b, self.s(38)) };
            if p == Page::Downloads {
                self.downloads_button(c, r);
            } else {
                self.button(c, r, i, Hit::Page(p), true, (cur == p).then_some(k.accent));
            }
        }
        // status line: what the pointer is on, then the latest message, then the sleeping tabs
        let sr = rect(pad, bottom - self.s(38), l.side - pad * 2, self.s(30));
        let hint = self.hover.and_then(|h| self.hint(h));
        if wide {
            let asleep = self.tabs.iter().filter(|t| t.view.as_ref().is_some_and(|v| v.asleep)).count();
            let hot = self.put_hit(sr, Hit::SleepOthers);
            if hot {
                c.round(&sr, self.s(8), solid(k.hover));
            }
            let text = match (&hint, &self.toast) {
                (Some(h), _) => h.clone(),
                (_, Some(t)) => t.0.clone(),
                _ if asleep == 1 => "1 tab asleep".into(),
                _ if asleep > 0 => format!("{asleep} tabs asleep"),
                _ => "No tabs asleep".into(),
            };
            let talk = hint.is_none() && self.toast.is_some();
            let (mx, my) = (sr.left + self.s(14), (sr.top + sr.bottom) / 2);
            if talk {
                c.dot(mx as f32, my as f32, self.s(4) as f32, solid(k.accent));
            } else {
                c.icon(Icon::Moon, mx, my, self.s(16), k.dim);
            }
            c.text(&text, &RECT { left: sr.left + self.s(28), right: sr.right - self.s(4), ..sr }, &self.fonts.small, if talk { k.text } else { k.dim }, LEFT);
        }
        // tabs
        let th = self.s(TAB_H);
        let bw = if wide { th } else { 0 }; // the Blink tab button beside it
        let nr = rect(pad, l.top + self.s(2), l.side - pad * 2 - bw, th - self.s(2));
        if wide {
            self.button(c, rect(nr.right + self.s(2), nr.top, bw - self.s(2), nr.bottom - nr.top), Icon::Timer, Hit::BlinkTab, true, Some(k.accent));
        }
        let hot = self.put_hit(nr, Hit::NewTab);
        c.round(&nr, self.s(9), solid(if hot { k.hover } else { mix(k.bar, k.hover, 0.45) }));
        let ink = if hot { k.text } else { k.dim };
        if wide {
            c.icon(Icon::Plus, nr.left + self.s(18), (nr.top + nr.bottom) / 2, self.s(18), ink);
            c.text("New tab", &RECT { left: nr.left + self.s(34), ..nr }, &self.fonts.ui, ink, LEFT);
        } else {
            c.icon(Icon::Plus, l.side / 2, (nr.top + nr.bottom) / 2, self.s(18), ink);
        }
        let area = RECT { left: 0, top: nr.bottom + self.s(8), right: l.side, bottom: fy - self.s(6) };
        let total = th * self.tabs.len() as i32;
        self.side_scroll = self.side_scroll.clamp(0, (total - (area.bottom - area.top)).max(0));
        unsafe {
            SaveDC(c.dc);
            IntersectClipRect(c.dc, area.left, area.top, area.right, area.bottom);
        }
        let tc = Canvas::new(c.dc); // takes over the clip
        for i in 0..self.tabs.len() {
            let r = rect(pad, area.top + th * i as i32 - self.side_scroll, l.side - pad * 2, th - self.s(3));
            if r.bottom < area.top || r.top > area.bottom {
                continue;
            }
            self.paint_tab(&tc, i, r, &area, wide);
        }
        drop(tc);
        let _ = unsafe { RestoreDC(c.dc, -1) };
        c.fill(&rect(pad, fy - self.s(1), l.side - pad * 2, 1), k.line);
    }

    fn paint_tab(&mut self, c: &Canvas, i: usize, r: RECT, area: &RECT, wide: bool) {
        let k = self.col();
        let id = self.tabs[i].id;
        let on = i == self.active;
        let clip = RECT { left: r.left.max(area.left), top: r.top.max(area.top), right: r.right.min(area.right), bottom: r.bottom.min(area.bottom) };
        self.put_hit(clip, Hit::Tab(id));
        let hot = matches!(self.hover, Some(Hit::Tab(x) | Hit::TabClose(x) | Hit::TabAudio(x)) if x == id);
        if on {
            c.round(&r, self.s(9), solid(k.field));
            c.round(&rect(r.left + self.s(4), r.top + self.s(9), self.s(3), r.bottom - r.top - self.s(18)), self.s(2), solid(k.accent));
        } else if hot {
            c.round(&r, self.s(9), solid(k.hover));
        }
        let t = &self.tabs[i];
        let mid = (r.top + r.bottom) / 2;
        let ix = if wide { r.left + self.s(20) } else { (r.left + r.right) / 2 };
        let asleep = t.view.as_ref().is_some_and(|v| v.asleep);
        let unloaded = t.page == Page::Web && t.view.is_none() && !t.creating;
        if t.loading {
            c.arc(&rect(ix - self.s(7), mid - self.s(7), self.s(14), self.s(14)), self.s(2) as f32, solid(k.accent), self.spin, 260.0);
        } else {
            match t.page {
                _ if t.blink.is_some() => c.icon(Icon::Timer, ix, mid, self.s(18), k.accent),
                Page::Web if asleep => c.icon(Icon::Moon, ix, mid, self.s(18), k.dim),
                Page::Web => self.site_icon(c, ix, mid, self.s(16), t.icon.as_deref(), host_of(&t.url)),
                p => {
                    let g = match p {
                        Page::History => Icon::Clock,
                        Page::Marks => Icon::Mark,
                        Page::Downloads => Icon::Download,
                        Page::Settings => Icon::Gear,
                        _ => Icon::Home,
                    };
                    c.icon(g, ix, mid, self.s(18), if on { k.accent } else { k.dim });
                }
            }
        }
        if !wide {
            // In the strip the active tab can be closed even when only its icon is left.
            if on && hot && !self.set.tabs_side {
                c.round(&inset(&r, self.s(3)), self.s(8), solid(k.field));
                self.button(c, r, Icon::Close, Hit::TabClose(id), true, None);
            }
            return;
        }
        let ink = if on { k.text } else if asleep || unloaded { mix(k.dim, k.bar, 0.25) } else { mix(k.text, k.dim, 0.35) };
        let mut right = r.right - self.s(8);
        let (audio, muted, label) = (t.audio || t.muted, t.muted, match t.blink {
            Some(_) => format!("{} min \u{b7} {}", self.blink_left(t), if t.page == Page::Home { "Blink tab" } else { t.label() }),
            None => t.label().to_string(),
        });
        if hot || on {
            let b = rect(r.right - self.s(32), r.top, self.s(30), r.bottom - r.top);
            self.button(c, b, Icon::Close, Hit::TabClose(id), true, None);
            right = b.left;
        }
        if audio {
            let b = rect(right - self.s(26), r.top, self.s(26), r.bottom - r.top);
            self.button(c, b, if muted { Icon::Muted } else { Icon::Sound }, Hit::TabAudio(id), true, None);
            right = b.left;
        }
        c.text(&label, &RECT { left: r.left + self.s(36), right, ..r }, &self.fonts.ui, ink, LEFT);
    }

    /// Whole minutes until a Blink tab closes.
    fn blink_left(&self, t: &Tab) -> u64 {
        t.blink.map_or(0, |b| b.saturating_duration_since(Instant::now()).as_secs().div_ceil(60))
    }

    /// A few words about the thing under the pointer.
    fn hint(&self, h: Hit) -> Option<String> {
        Some(match h {
            Hit::Page(p) => p.name().into(),
            Hit::Rail => "Small sidebar (Ctrl+B)".into(),
            Hit::Back => "Back (Alt+Left)".into(),
            Hit::Forward => "Forward (Alt+Right)".into(),
            Hit::Reload => if self.cur().loading { "Stop" } else { "Reload (Ctrl+R)" }.into(),
            Hit::Home => "Home (Alt+Home)".into(),
            Hit::Dns => format!("DNS: {}", DNS[self.set.dns].0),
            Hit::BarMark(i) => host_of(&self.marks.get(i)?.url).to_string(),
            Hit::BarMore => "All bookmarks".into(),
            Hit::Star => "Bookmark this page (Ctrl+D)".into(),
            Hit::SleepOthers if self.set.tabs_side => "Put other tabs to sleep".into(),
            Hit::SleepOthers => format!("Memory in use: {} MB\r\nClick to put other tabs to sleep", self.mem.0 + self.mem.1),
            Hit::NewTab => "New tab (Ctrl+T)".into(),
            Hit::Menu => "Menu".into(),
            Hit::BlinkTab => "New Blink tab (Ctrl+Shift+B)".into(),
            Hit::Tab(id) if !self.set.tabs_side => {
                let t = &self.tabs[self.index(id)?];
                if t.page == Page::Web { format!("{}\r\n{}", t.label(), host_of(&t.url)) } else { t.label().into() }
            }
            Hit::Tab(id) => {
                let t = &self.tabs[self.index(id)?];
                if t.page != Page::Web { return None }
                host_of(&t.url).to_string()
            }
            _ => return None,
        })
    }

    // ---- the small label under the pointer, for when there is no sidebar to show it in ----

    fn tip_send(&self, msg: u32, wp: usize, text: &mut [u16]) {
        let mut t = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE,
            hwnd: self.hwnd,
            lpszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        unsafe { SendMessageW(self.tip, msg, Some(WPARAM(wp)), Some(LPARAM(&mut t as *mut _ as isize))) };
    }
    pub fn start_tip(&self) {
        self.tip_send(TTM_ADDTOOLW, 0, &mut [0]);
        unsafe { SendMessageW(self.tip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(self.s(420) as isize))) }; // allows two lines
    }
    pub fn hide_tip(&self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIP) };
        self.tip_send(TTM_TRACKACTIVATE, 0, &mut [0]);
    }
    pub fn show_tip(&self) {
        self.hide_tip();
        if self.set.tabs_side || self.pressed.is_some() || self.minimized {
            return;
        }
        let Some(h) = self.hover else { return };
        let (Some(text), Some(r)) = (self.hint(h), self.hits.iter().rev().find(|x| x.1 == h).map(|x| x.0)) else { return };
        let mut p = POINT { x: r.left, y: r.bottom + self.s(6) };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut p) };
        let mut text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        self.tip_send(TTM_UPDATETIPTEXTW, 0, &mut text);
        unsafe { SendMessageW(self.tip, TTM_TRACKPOSITION, None, Some(LPARAM((p.x & 0xffff | p.y << 16) as isize))) };
        self.tip_send(TTM_TRACKACTIVATE, 1, &mut text);
    }

    fn paint_page(&mut self, c: &Canvas, l: &Layout) {
        let k = self.col();
        c.fill(&l.content, k.page);
        let (page, trouble) = (self.cur().page, self.cur().trouble);
        unsafe {
            SaveDC(c.dc);
            IntersectClipRect(c.dc, l.content.left, l.content.top, l.content.right, l.content.bottom);
        }
        let pc = Canvas::new(c.dc);
        self.clip = Some(l.content);
        self.scroll = self.scroll.clamp(0, self.scroll_max.max(0));
        match page {
            Page::Web => {
                if let Some(t) = trouble {
                    self.paint_trouble(&pc, &l.content, t);
                }
            }
            Page::Home => self.paint_home(&pc, &l.content),
            Page::Settings => self.paint_settings(&pc, &l.content),
            _ => self.paint_list(&pc, &l.content),
        }
        drop(pc);
        self.clip = None;
        let _ = unsafe { RestoreDC(c.dc, -1) };
        if matches!(page, Page::Web | Page::Home) {
            self.scroll_max = 0;
        }
    }

    fn paint_trouble(&mut self, c: &Canvas, r: &RECT, t: Trouble) {
        let k = self.col();
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2 - self.s(40));
        let (head, body) = match t {
            Trouble::NoRuntime => ("WebView2 is not installed", "Websites need the Microsoft Edge WebView2 Runtime. Windows 11 includes it. On this PC, get it free from Microsoft, then choose Try again."),
            Trouble::Engine => ("The web engine stopped", "Your tabs are still here. Choose Try again to reopen this page. If it keeps happening, close every window of this browser and check that the disk is not full."),
            Trouble::Crashed => ("This page stopped working", "The site ran out of memory or crashed. Your other tabs are fine."),
        };
        let w = (r.right - r.left - self.s(48)).min(self.s(440));
        c.icon(Icon::Globe, cx, cy - self.s(70), self.s(56), k.dim);
        c.text(head, &rect(cx - w / 2, cy - self.s(30), w, self.s(40)), &self.fonts.title, k.text, CENTER);
        c.para(body, &rect(cx - w / 2, cy + self.s(20), w, self.s(70)), &self.fonts.edit, k.dim, CENTER);
        let y = cy + self.s(100);
        if t == Trouble::Engine && !self.fault.is_empty() {
            c.text(&self.fault, &rect(cx - w / 2, y + self.s(48), w, self.s(24)), &self.fonts.small, k.dim, CENTER);
        }
        if t == Trouble::NoRuntime {
            self.pill(c, rect(cx - self.s(178), y, self.s(200), self.s(38)), "Get it from Microsoft", Hit::Runtime, true);
            self.pill(c, rect(cx + self.s(34), y, self.s(120), self.s(38)), "Try again", Hit::Retry, false);
        } else {
            self.pill(c, rect(cx - self.s(60), y, self.s(120), self.s(38)), "Try again", Hit::Retry, true);
        }
    }

    fn pill(&mut self, c: &Canvas, r: RECT, text: &str, h: Hit, main: bool) {
        let k = self.col();
        let hot = self.put_hit(r, h);
        let (bg, fg) = match (main, hot) {
            (true, false) => (k.accent, k.on_accent),
            (true, true) => (mix(k.accent, k.text, 0.2), k.on_accent),
            (false, false) => (k.field, k.text),
            (false, true) => (k.hover, k.text),
        };
        c.round(&r, self.s(9), solid(bg));
        c.text(text, &r, &self.fonts.ui, fg, CENTER);
    }

    /// Draw a wallpaper into `r`. Finished pictures are kept, so moving the mouse does not draw them again.
    fn paint_wall(&mut self, c: &Canvas, r: &RECT, n: usize) {
        let k = self.col();
        if !scene::painted(n) {
            c.fill(r, k.page);
            if n == scene::TIDE {
                self.paint_tide(c, r);
            }
            return;
        }
        let key = (n, r.right - r.left, r.bottom - r.top, k.accent);
        if !self.walls.iter().any(|w| w.0 == key) {
            let limit = self.s(400);
            let big = |w: i32| w > limit;
            // One large picture at a time, and the small ones of one theme.
            self.walls.retain(|w| big(w.0 .1) != big(key.1) || !big(key.1) && w.0 .3 == key.3);
            if self.walls.len() > 24 {
                self.walls.clear();
            }
            self.walls.push((key, scene::render(c.dc, n, key.1, key.2, k.accent)));
        }
        if let Some(w) = self.walls.iter().find(|w| w.0 == key) {
            w.1.copy_at(c.dc, r.left, r.top);
        }
    }

    /// Three swells that rise with memory use. The sun or moon crosses the sky with the hour.
    fn paint_tide(&self, c: &Canvas, r: &RECT) {
        let k = self.col();
        let t = local_time(None);
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let size = (h / 700.0).min(self.dpi as f32 / 96.0 * 1.2); // the small previews keep the same proportions
        let day = (6..18).contains(&t.wHour);
        let hours = ((t.wHour as f32 + t.wMinute as f32 / 60.0) - if day { 6.0 } else { 18.0 }).rem_euclid(24.0) / 12.0;
        let (sx, sy) = (r.left as f32 + w * (0.08 + 0.84 * hours), r.top as f32 + h * (0.80 - 0.62 * (hours * std::f32::consts::PI).sin()));
        let rad = if day { 38.0 } else { 30.0 } * size;
        let glow = mix(k.page, k.accent, if self.dark { 0.16 } else { 0.22 });
        c.dot(sx, sy, rad * 1.7, alpha(glow, 90));
        c.dot(sx, sy, rad, solid(glow));
        if !day {
            c.dot(sx + rad * 0.45, sy - rad * 0.25, rad * 0.85, solid(mix(k.page, glow, 0.35)));
        }
        let rise = 0.10 * self.mem_share();
        for (n, (level, amp, wave, tone)) in [(0.80, 11.0, 520.0, 0.07), (0.86, 9.0, 390.0, 0.13), (0.92, 7.0, 300.0, 0.20)].into_iter().enumerate() {
            let y0 = r.top as f32 + h * (level - rise);
            let (amp, wave) = (amp * size, wave * size);
            let step = (10.0 * size).max(2.0) as i32;
            let mut p: Vec<(f32, f32)> = (0..=(r.right - r.left) / step + 1)
                .map(|i| {
                    let x = (i * step) as f32;
                    (r.left as f32 + x, y0 + amp * (x / wave * std::f32::consts::TAU + n as f32 * 1.9).sin())
                })
                .collect();
            p.push((r.right as f32 + step as f32, r.bottom as f32 + 2.0));
            p.push((r.left as f32, r.bottom as f32 + 2.0));
            c.poly(&p, solid(mix(k.page, k.accent, tone)));
        }
    }

    fn filter_note(&self) -> String {
        let f = &self.filters;
        let ago = crate::store::now().saturating_sub(f.checked()) / 60;
        match (f.busy(), f.checked()) {
            (true, _) => "Checking for new rules".into(),
            (_, 0) if f.failed => "Could not be downloaded. A small built-in list is used".into(),
            (_, 0) => "Not downloaded yet. A small built-in list is used".into(),
            _ if f.failed => "The last check failed. The lists you have are still used".into(),
            _ if ago < 1 => "Up to date".into(),
            _ if ago < 60 => format!("Checked {ago} min ago"),
            _ => format!("Checked {} h ago", ago / 60),
        }
    }

    /// How much of the memory limit is in use, 0 to 1.
    fn mem_share(&self) -> f32 {
        let limit = if self.set.mem_limit == 0 { 800 } else { self.set.mem_limit };
        ((self.mem.0 + self.mem.1) as f32 / limit as f32).min(1.0)
    }

    fn paint_home(&mut self, c: &Canvas, r: &RECT) {
        let k = self.col();
        let t = local_time(None);
        self.minute = t.wMinute;
        self.paint_wall(c, r, self.set.wall);
        // Every picture is dark, so words on it are white in both colour modes.
        let on_picture = scene::painted(self.set.wall);
        let (ink, soft) = if on_picture { (0xffffff, 0xe8edf0) } else { (k.text, k.dim) };
        let d = (self.dpi / 96).max(1);
        let words = |s: &str, r: &RECT, f: &Font, rgb: u32| {
            if on_picture {
                c.text(s, &RECT { left: r.left + d, top: r.top + d, right: r.right + d, bottom: r.bottom + d }, f, 0x0c1116, CENTER);
            }
            c.text(s, r, f, rgb, CENTER);
        };
        // clock and greeting
        let top = r.top + self.home_top();
        let full = RECT { left: r.left, right: r.right, top, bottom: top + self.s(88) };
        words(&format!("{:02}:{:02}", t.wHour, t.wMinute), &full, &self.fonts.clock, ink);
        let line = if self.private {
            "Private window: history and cookies are forgotten when you close it".into()
        } else if self.cur().blink.is_some() {
            format!("Blink tab: keeps no history and closes itself in {} min", self.blink_left(self.cur()))
        } else {
            let hello = match t.wHour {
                5..=11 => "Good morning",
                12..=17 => "Good afternoon",
                _ => "Good evening",
            };
            let who = if self.set.name.is_empty() { String::new() } else { format!(", {}", self.set.name) };
            format!("{hello}{who} \u{b7} {}, {} {}", DAYS[t.wDayOfWeek as usize % 7], t.wDay, MONTHS[(t.wMonth.clamp(1, 12) - 1) as usize])
        };
        words(&line, &RECT { top: top + self.s(88), bottom: top + self.s(116), ..full }, &self.fonts.edit, soft);
        // search
        let b = self.box_rect();
        self.put_hit(b, Hit::Omni);
        c.round(&b, self.s(14), solid(k.field));
        c.outline(&b, self.s(14), if self.editing { self.s(2) as f32 } else { 1.0 }, solid(if self.editing { k.accent } else { k.line }));
        c.icon(Icon::Search, b.left + self.s(26), (b.top + b.bottom) / 2, self.s(20), k.dim);
        // bookmark tiles, in one or two rows
        let (tw, th) = (self.s(92), self.s(88));
        let per = ((r.right - r.left - self.s(32)) / tw).clamp(1, 7);
        let y0 = b.bottom + self.s(28);
        let chips = r.bottom - self.s(50);
        let n = (self.marks.len() as i32).min(per * ((chips - y0) / th).clamp(0, 2));
        for i in 0..n {
            let in_row = (n - i / per * per).min(per);
            let x0 = (r.left + r.right - in_row * tw) / 2;
            let q = rect(x0 + i % per * tw, y0 + i / per * th, tw, th);
            let hot = self.put_hit(q, Hit::Tile(i as usize));
            let m = &self.marks[i as usize];
            let host = host_of(&m.url);
            let sq = rect((q.left + q.right) / 2 - self.s(26), q.top + self.s(4), self.s(52), self.s(52));
            c.round(&sq, self.s(15), solid(if hot { k.hover } else { k.field }));
            self.site_icon(c, (sq.left + sq.right) / 2, (sq.top + sq.bottom) / 2, self.s(26), self.icons.get(host).map(|i| &**i), host);
            words(&m.title, &RECT { left: q.left + self.s(4), right: q.right - self.s(4), top: sq.bottom + self.s(4), bottom: q.bottom }, &self.fonts.small, if hot { ink } else { soft });
        }
        if chips < b.bottom + self.s(8) {
            return;
        }
        for (icon, text, h, right) in [(Icon::Timer, "Blink tab", Hit::BlinkTab, false), (Icon::Picture, "Wallpaper", Hit::Wallpaper, true)] {
            let w = c.width(text, &self.fonts.small) + self.s(46);
            let q = rect(if right { r.right - w - self.s(12) } else { r.left + self.s(12) }, r.bottom - self.s(44), w, self.s(32));
            let hot = self.put_hit(q, h);
            c.round(&q, self.s(16), solid(if hot { k.hover } else { k.field }));
            c.icon(icon, q.left + self.s(18), (q.top + q.bottom) / 2, self.s(17), k.accent);
            c.text(text, &RECT { left: q.left + self.s(32), ..q }, &self.fonts.small, k.text, LEFT);
        }
    }

    // ---- first-time tour ----

    fn tour_page(&self, n: usize) -> (&'static str, &'static str, Vec<Line>) {
        let mut all: Vec<Line> = (0..SECTIONS.len()).flat_map(|s| self.settings(s)).collect();
        let (title, sub, ids): (_, _, &[u8]) = match n {
            0 => (concat!("Welcome to ", env!("BRAND_NAME")), "Pick a look. You can change all of this later in Settings", &[44, 1, 0, 45]),
            1 => ("Choose your DNS", "It turns site names into addresses. The shield button at the top changes it any time", &[10, FIELD_DNS, 13]),
            2 => ("Make it yours", "How the browser starts, searches and saves memory", &[20, FIELD_HOME, 3, 25, 6, 4, 23]),
            _ => ("One last thing", "Your name stays on this PC", &[FIELD_NAME, 36]),
        };
        let rows = ids.iter().filter_map(|id| all.iter().position(|l| l.0 == *id).map(|i| all.swap_remove(i))).collect();
        (title, sub, rows)
    }

    fn paint_tour(&mut self, c: &Canvas, r: &RECT, n: usize) {
        let k = self.col();
        self.paint_wall(c, r, self.set.wall);
        let picture = scene::painted(self.set.wall);
        self.window_buttons(c, r.right, if picture { 0xffffff } else { k.text }, if picture { 0x55606a } else { k.hover });
        let (title, sub, rows) = self.tour_page(n);
        let w = (r.right - r.left - self.s(32)).min(self.s(780));
        let (head, foot, pad) = (self.s(78), self.s(60), self.s(20));
        let room = r.bottom - r.top - self.s(40) - self.s(34) - head - foot;
        let body = if self.tour_h == 0 { room } else { self.tour_h.min(room) };
        let card = rect((r.left + r.right - w) / 2, r.top + self.s(40) + (room - body) / 2, w, head + body + foot);
        c.round(&card, self.s(18), solid(k.page));
        c.outline(&card, self.s(18), 1.0, solid(k.line));
        c.logo(card.left + pad, card.top + self.s(20), self.s(40), k.accent, k.page);
        let line = RECT { left: card.left + pad + self.s(54), right: card.right - pad, ..card };
        c.text(title, &RECT { top: card.top + self.s(14), bottom: card.top + self.s(46), ..line }, &self.fonts.title, k.text, LEFT);
        c.text(sub, &RECT { top: card.top + self.s(46), bottom: card.top + self.s(66), ..line }, &self.fonts.small, k.dim, LEFT);
        let area = RECT { top: card.top + head, bottom: card.top + head + body, ..card };
        unsafe {
            SaveDC(c.dc);
            IntersectClipRect(c.dc, area.left, area.top, area.right, area.bottom);
        }
        self.clip = Some(area);
        let bc = Canvas::new(c.dc);
        let start = area.top - self.scroll;
        let end = self.paint_rows(&bc, card.left + pad, start, w - pad * 2, rows);
        if end - start != self.tour_h {
            self.tour_h = end - start;
            REPAINT.set(true);
        }
        self.set_scroll_max(end, &area);
        self.paint_scroll(&bc, &area);
        drop(bc);
        self.clip = None;
        let _ = unsafe { RestoreDC(c.dc, -1) };
        let by = card.bottom - self.s(48);
        let (text, step) = if n == 0 { ("Skip the tour", 2) } else { ("Back", 0) };
        self.pill(c, rect(card.left + pad, by, self.s(116), self.s(36)), text, Hit::Tour(step), false);
        self.pill(c, rect(card.right - pad - self.s(130), by, self.s(130), self.s(36)), if n == 3 { "Start browsing" } else { "Continue" }, Hit::Tour(1), true);
        let mut x = (r.left + r.right) / 2 - self.s(34);
        for i in 0..4 {
            let dw = self.s(if i == n { 20 } else { 8 });
            c.round(&rect(x, r.bottom - self.s(22), dw, self.s(8)), self.s(4), solid(if i == n { k.accent } else if picture { 0xc8d0d6 } else { k.dim }));
            x += dw + self.s(8);
        }
    }

    pub fn tour_step(&mut self, step: u8) {
        let Some(n) = self.tour else { return };
        self.stop_edit();
        match (step, n) {
            (2, _) | (1, 3) => return self.end_tour(),
            (1, _) => self.tour = Some(n + 1),
            _ => self.tour = Some(n.saturating_sub(1)),
        }
        self.scroll = 0;
        self.tour_h = 0;
        let _ = unsafe { SetFocus(Some(self.hwnd)) };
        if self.tour == Some(3) {
            self.start_field(FIELD_NAME);
        }
    }

    // ---- history, bookmarks, downloads ----

    fn rows(&self) -> usize {
        match self.cur().page {
            Page::History => self.history.len(),
            Page::Marks => self.marks.len(),
            Page::Downloads => self.dls.len(),
            _ => 0,
        }
    }

    fn row(&self, i: usize) -> Row {
        match self.cur().page {
            Page::History => {
                let v = &self.history[self.history.len() - 1 - i];
                Row { title: v.title.clone(), sub: v.url.clone(), right: when(v.time), icon: self.icons.get(host_of(&v.url)).cloned(), glyph: Icon::Globe }
            }
            Page::Marks => {
                let m = &self.marks[i];
                Row { title: m.title.clone(), sub: m.url.clone(), right: String::new(), icon: self.icons.get(host_of(&m.url)).cloned(), glyph: Icon::Globe }
            }
            _ => {
                let d = &self.dls[i];
                let sub = match d.state {
                    DlState::Running if d.total > 0 => {
                        let left = (d.total - d.d.bytes.min(d.total)) / d.speed.max(1);
                        let left = if d.speed == 0 { String::new() } else if left > 90 { format!(", {} min left", left / 60) } else { format!(", {left} s left") };
                        format!("{} of {}, {}/s{left}", size_text(d.d.bytes), size_text(d.total), size_text(d.speed))
                    }
                    DlState::Running => format!("{}, {}/s", size_text(d.d.bytes), size_text(d.speed)),
                    DlState::Paused => format!("Paused at {}", size_text(d.d.bytes)),
                    DlState::Done => format!("{} from {}", size_text(d.d.bytes), host_of(&d.d.url)),
                    DlState::Failed(_) => d.d.note.clone(),
                };
                Row { title: d.name().into(), sub, right: when(d.d.time), icon: None, glyph: Icon::Download }
            }
        }
    }

    /// Column that every one of our own pages is laid out in.
    fn column(&self, r: &RECT) -> (i32, i32) {
        let w = (r.right - r.left - self.s(48)).min(self.s(760));
        (r.left + (r.right - r.left - w) / 2, w)
    }

    fn paint_list(&mut self, c: &Canvas, r: &RECT) {
        let k = self.col();
        let page = self.cur().page;
        let (x, w) = self.column(r);
        let n = self.rows();
        let top = r.top + self.s(28) - self.scroll;
        c.text(page.name(), &rect(x, top, w, self.s(36)), &self.fonts.title, k.text, LEFT);
        if n > 0 && page != Page::Marks {
            let label = if page == Page::History { "Clear history" } else { "Clear list" };
            self.pill(c, rect(x + w - self.s(120), top, self.s(120), self.s(34)), label, Hit::Clear, false);
        }
        let y0 = top + self.s(56);
        let rh = self.s(ROW_H);
        if n == 0 {
            let msg = match page {
                Page::History if self.private => "A private window keeps no history.",
                Page::History => "Pages you visit will be listed here.",
                Page::Marks => "Press Ctrl+D on any page to keep it here and on the home page.",
                _ => "Files you download will be listed here.",
            };
            c.text(msg, &rect(x, y0, w, rh), &self.fonts.edit, k.dim, LEFT);
        }
        for i in 0..n {
            let q = rect(x - self.s(10), y0 + rh * i as i32, w + self.s(20), rh - self.s(4));
            if q.bottom < r.top || q.top > r.bottom {
                continue;
            }
            self.put_hit(q, Hit::Row(i));
            let hot = matches!(self.hover, Some(Hit::Row(j) | Hit::RowDel(j) | Hit::RowAct(j, _)) if j == i);
            if hot {
                c.round(&q, self.s(10), solid(k.field));
            }
            let row = self.row(i);
            let mid = (q.top + q.bottom) / 2;
            let ix = q.left + self.s(24);
            match (page, &row.icon) {
                (Page::Downloads, _) => c.icon(row.glyph, ix, mid, self.s(22), k.dim),
                (_, img) => self.site_icon(c, ix, mid, self.s(20), img.as_deref(), host_of(&row.sub)),
            }
            let mut right = q.right - self.s(8);
            let b = self.s(36);
            let mut add = |me: &mut Self, i: Icon, h: Hit| {
                right -= b;
                me.button(c, rect(right, mid - b / 2, b, b), i, h, true, None);
            };
            let state = (page == Page::Downloads).then(|| self.dls[i].state);
            if hot && !(self.private && page == Page::Marks) && !matches!(state, Some(DlState::Running)) {
                add(self, Icon::Close, Hit::RowDel(i));
            }
            match state {
                Some(DlState::Running) => {
                    add(self, Icon::Close, Hit::RowAct(i, 1));
                    add(self, Icon::Pause, Hit::RowAct(i, 2));
                }
                Some(DlState::Paused) => add(self, Icon::Play, Hit::RowAct(i, 3)),
                Some(DlState::Done) if hot => add(self, Icon::Folder, Hit::RowAct(i, 4)),
                _ => {}
            }
            if !hot && !row.right.is_empty() && !matches!(state, Some(DlState::Running | DlState::Paused)) {
                let tw = c.width(&row.right, &self.fonts.small) + self.s(8);
                right -= tw;
                c.text(&row.right, &RECT { left: right, right: right + tw, ..q }, &self.fonts.small, k.dim, RIGHT);
            }
            let tx = q.left + self.s(46);
            let half = (q.bottom - q.top) / 2;
            let bad = matches!(state, Some(DlState::Failed(_)));
            c.text(&row.title, &RECT { left: tx, top: q.top + self.s(6), right: right - self.s(8), bottom: q.top + half + self.s(2) }, &self.fonts.edit, if bad { k.dim } else { k.text }, LEFT);
            c.text(&row.sub, &RECT { left: tx, top: q.top + half + self.s(1), right: right - self.s(8), bottom: q.bottom - self.s(5) }, &self.fonts.small, k.dim, LEFT);
            if let (Some(DlState::Running | DlState::Paused), true) = (state, page == Page::Downloads && self.dls[i].total > 0) {
                let d = &self.dls[i];
                let bar = rect(tx, q.bottom - self.s(3), right - self.s(8) - tx, self.s(3));
                c.round(&bar, self.s(2), solid(k.line));
                let done = ((bar.right - bar.left) as f64 * (d.d.bytes as f64 / d.total as f64).min(1.0)) as i32;
                c.round(&RECT { right: bar.left + done, ..bar }, self.s(2), solid(k.accent));
            }
        }
        self.set_scroll_max(y0 + rh * n as i32 + self.s(24), r);
        self.paint_scroll(c, r);
    }

    fn set_scroll_max(&mut self, end: i32, r: &RECT) {
        self.scroll_max = (end + self.scroll - r.bottom).max(0);
        // The page got shorter since it was laid out: do it again from the new end.
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
            REPAINT.set(true);
        }
    }

    fn paint_scroll(&self, c: &Canvas, r: &RECT) {
        if self.scroll_max > 0 {
            let h = r.bottom - r.top;
            let len = (h as i64 * h as i64 / (h + self.scroll_max) as i64).max(self.s(32) as i64) as i32;
            let y = r.top + ((h - len) as i64 * self.scroll as i64 / self.scroll_max as i64) as i32;
            c.round(&rect(r.right - self.s(8), y + self.s(2), self.s(5), len - self.s(4)), self.s(3), solid(self.col().hover));
        }
    }

    // ---- settings ----

    fn settings(&self, section: usize) -> Vec<Line> {
        let set = &self.set;
        match section {
            0 => vec![
                (44, "Wallpaper", format!("{}. Shown on the home page", scene::WALLS[set.wall]), Control::Walls(set.wall)),
                (1, "Theme", ACCENTS[set.accent].0.into(), Control::Swatches(set.accent)),
                (0, "Color mode", "Automatic follows Windows".into(), pick(&["Automatic", "Dark", "Light"], set.mode.min(2) as usize)),
                (23, "Bookmarks bar", "Your bookmarks below the address box".into(), Control::Switch(set.marks_bar)),
                (45, "Tabs", "Across the top of the window, or in a sidebar".into(), pick(&["Top", "Side"], set.tabs_side as usize)),
            ].into_iter().chain(set.tabs_side.then(|| (2, "Small sidebar", "Show tabs as icons only. Ctrl+B".into(), Control::Switch(set.rail)))).collect(),
            1 => {
                let mut v = vec![(20, "Home button opens", "Also used at start when there are no tabs to reopen".into(), pick(&[concat!(env!("BRAND_NAME"), " page"), "A website"], set.home_site as usize))];
                if set.home_site {
                    v.push((FIELD_HOME, "Your home website", "Type an address, then press Enter".into(), Control::Field(set.home_url.clone(), "Click to type an address")));
                }
                v.extend([
                    (4, "Reopen tabs at start", "A page loads only when you open its tab".into(), Control::Switch(set.restore)),
                    (FIELD_NAME, "What should we call you?", "Shown with the greeting on the home page".into(), Control::Field(set.name.clone(), "Click to type your name")),
                ]);
                v
            }
            2 => vec![
                (38, "Memory in use", format!("{} MB: {} MB app, {} MB web engine", self.mem.0 + self.mem.1, self.mem.0, self.mem.1), Control::Ring(self.mem_share())),
                (24, "Details by tab", "Opens the web engine's own list".into(), Control::Button("Open")),
                (25, "Memory limit", "Above it, other tabs go to sleep at once".into(), pick_of(LIMITS, set.mem_limit, 2)),
                (5, "Put idle tabs to sleep after", "Not those playing sound or downloading".into(), pick_of(SLEEP, set.sleep_min, 1)),
                (27, "Drop idle tabs from memory after", "Saves the most, but text in forms is lost".into(), pick_of(DROPS, set.drop_min, 0)),
                (28, "Sleep now", "Put every other tab to sleep without closing it".into(), Control::Button("Sleep")),
            ],
            3 => {
                let n = web::BLOCK_COUNT.get();
                vec![
                    (6, "Block ads and trackers", if n == 1 { "1 request blocked since start".into() } else { format!("{n} requests blocked since start") }, Control::Switch(set.block)),
                    (46, "Skip ads on YouTube", "Pages that are open change when you reload them".into(), Control::Switch(set.youtube)),
                    (47, "Ad filter lists", self.filter_note(), if self.private || self.filters.busy() { Control::Info } else { Control::Button("Update now") }),
                    (29, "Blink tabs close after", "Private tabs that close themselves".into(), pick_of(BLINKS, set.blink_min, 1)),
                    (35, "Open a Blink tab", "No history. Cookies go when the last one closes. Ctrl+Shift+B".into(), Control::Button("Open")),
                    (7, "Offer to save passwords", "Kept by the web engine for this Windows account only".into(), Control::Switch(set.passwords)),
                    (8, "History", if self.history.len() == 1 { "1 page kept in the data folder".into() } else { format!("{} pages kept in the data folder", self.history.len()) }, Control::Button("Clear history")),
                    (9, "Cookies and site data", "You will be signed out of every site".into(), Control::Button("Clear data")),
                ]
            }
            SECT_DNS => {
                let mut v = vec![(10, "Look up site addresses with", format!("{}: {}. Open pages reload when you change it", DNS[set.dns].0, DNS[set.dns].1), Control::Servers(set.dns))];
                if set.dns == DNS_OWN {
                    v.push((FIELD_DNS, "Your DNS server", "For example https://dns.example/dns-query, then press Enter".into(), Control::Field(set.dns_own.clone(), "Click to type an address")));
                }
                // The engine turns encrypted DNS off on such PCs, whatever is chosen here.
                if set.dns != 0 && unsafe { IsOS(OS_DOMAINMEMBER) }.as_bool() {
                    v.push((13, "This PC belongs to a company network", "WebView2 ignores this choice here and keeps using the Windows DNS".into(), Control::Info));
                }
                let empty = set.dns == DNS_OWN && set.dns_own.is_empty();
                if self.env.is_some() && !empty && self.dns_on != self.dns_url() {
                    v.push((12, "Not in use yet", "Waiting for downloads to finish".into(), Control::Button("Apply now")));
                }
                v
            }
            5 => {
                let known = crate::shell::registered();
                vec![
                    (3, "Search with", "When you type something that is not an address".into(), pick(&ENGINES.map(|e| e.0), set.engine)),
                    (36, "Import bookmarks", "From Chrome, Edge, Brave, Vivaldi or Opera on this PC".into(), Control::Button("Import")),
                    (26, "Default browser", if known { "On the list in Windows. Remove takes it off again" } else { "Adds this browser to the list in Windows, where you choose it" }.into(), Control::Button(if known { "Remove" } else { "Make default" })),
                    (32, "Your data", self.dir.display().to_string(), Control::Button("Open folder")),
                ]
            }
            6 => vec![(39, "Keyboard shortcuts", "They work on web pages too".into(), Control::Keys)],
            _ => {
                let engine = if self.version.is_empty() { "not installed" } else { &self.version };
                let author = env!("BRAND_AUTHOR");
                let mut v = vec![
                    (30, "Version", format!("{NAME} {}. Written in Rust. Web engine: WebView2 {engine}", env!("CARGO_PKG_VERSION")), Control::Info),
                    (31, "Made by", if env!("BRAND_COPYRIGHT").is_empty() { author.into() } else { format!("{author}. {}", env!("BRAND_COPYRIGHT")) }, Control::Info),
                ];
                if !env!("BRAND_WEBSITE").is_empty() {
                    v.push((33, "Website", env!("BRAND_WEBSITE").into(), Control::Button("Open")));
                }
                v.push((34, "Welcome tour", "Look, DNS and first choices".into(), Control::Button("Play again")));
                v
            }
        }
    }

    fn paint_settings(&mut self, c: &Canvas, r: &RECT) {
        let k = self.col();
        let room = r.right - r.left;
        let total = (room - self.s(48)).min(self.s(980));
        let left = r.left + (room - total) / 2;
        let side = room >= self.s(760);
        let nav = if side { self.s(196) } else { 0 };
        let (x, w) = (left + nav, total - nav);
        if side {
            // This list stays in place while the rows beside it scroll.
            c.text("Settings", &rect(left, r.top + self.s(28), nav, self.s(36)), &self.fonts.title, k.text, LEFT);
            for (i, (name, _, icon)) in SECTIONS.iter().enumerate() {
                let q = rect(left - self.s(8), r.top + self.s(80) + self.s(40) * i as i32, nav - self.s(16), self.s(36));
                let hot = self.put_hit(q, Hit::Section(i));
                let on = i == self.section;
                if on || hot {
                    c.round(&q, self.s(9), solid(if on { k.field } else { k.hover }));
                }
                c.icon(*icon, q.left + self.s(20), (q.top + q.bottom) / 2, self.s(18), if on { k.accent } else { k.dim });
                c.text(name, &RECT { left: q.left + self.s(38), ..q }, &self.fonts.ui, if on || hot { k.text } else { k.dim }, LEFT);
            }
        }
        let mut y = r.top + self.s(28) - self.scroll;
        if !side {
            let p = Control::Pick(SECTIONS.iter().map(|s| s.0.to_string()).collect(), self.section);
            let h = self.ctl_h(c, &p, w);
            self.paint_control(c, ROW_SECTION, p, x, y, w);
            y += h + self.s(16);
        }
        let (name, about, _) = SECTIONS[self.section];
        c.text(name, &rect(x, y, w, self.s(36)), &self.fonts.title, k.text, LEFT);
        c.text(about, &rect(x, y + self.s(34), w, self.s(20)), &self.fonts.small, k.dim, LEFT);
        let rows = self.settings(self.section);
        y = self.paint_rows(c, x, y + self.s(66), w, rows);
        self.set_scroll_max(y + self.s(16), r);
        self.paint_scroll(c, r);
    }

    /// Width a control asks for beside its text. The large ones ask for everything, which gives them their own line.
    fn ctl_w(&self, c: &Canvas, ctl: &Control, w: i32) -> i32 {
        match ctl {
            Control::Pick(v, _) => v.iter().map(|s| c.width(s, &self.fonts.ui) + self.s(24)).sum::<i32>() + self.s(6),
            Control::Swatches(_) => self.s(32) * ACCENTS.len() as i32,
            Control::Switch(_) | Control::Ring(_) => self.s(44),
            Control::Button(t) => c.width(t, &self.fonts.ui) + self.s(32),
            Control::Info => 0,
            Control::Field(..) => self.s(300),
            Control::Walls(_) | Control::Servers(_) | Control::Keys => w,
        }
    }
    fn ctl_h(&self, c: &Canvas, ctl: &Control, w: i32) -> i32 {
        let lines = |n: usize, cols: i32| (n as i32 + cols - 1) / cols;
        match ctl {
            Control::Pick(v, _) => self.pick_lines(c, v, w).last().map_or(0, |l| l.1) * self.s(32) + self.s(34),
            Control::Walls(_) => {
                let (cols, _, h) = self.wall_grid(w);
                lines(scene::WALLS.len(), cols) * h
            }
            Control::Servers(_) => lines(DNS.len(), self.server_cols(w)) * self.s(62),
            Control::Keys => lines(KEYS.len(), self.key_cols(w)) * self.s(38),
            Control::Ring(_) => self.s(44),
            _ => self.s(34),
        }
    }
    /// Columns, and the width and height of one cell.
    fn wall_grid(&self, w: i32) -> (i32, i32, i32) {
        let cols = if w >= self.s(520) { 4 } else { 2 };
        let cw = w / cols;
        (cols, cw, (cw - self.s(10)) * 9 / 16 + self.s(30))
    }
    fn server_cols(&self, w: i32) -> i32 {
        if w >= self.s(560) { 4 } else { 2 }
    }
    fn key_cols(&self, w: i32) -> i32 {
        if w >= self.s(520) { 2 } else { 1 }
    }

    /// One card for each row. Returns where the last one ends.
    fn paint_rows(&mut self, c: &Canvas, x: i32, mut y: i32, w: i32, rows: Vec<Line>) -> i32 {
        let k = self.col();
        let pad = self.s(16);
        let inner = w - pad * 2;
        for (id, title, sub, ctl) in rows {
            let cw = self.ctl_w(c, &ctl, inner).min(inner);
            // A control that leaves too little room for its text gets its own line.
            let own = cw > inner - self.s(200);
            let ch = self.ctl_h(c, &ctl, if own { inner } else { cw });
            let h = if own { self.s(56) + ch + self.s(14) } else { self.s(60) };
            c.round(&rect(x, y, w, h), self.s(12), solid(k.field));
            let tw = if own { inner } else { inner - pad - cw };
            c.text(title, &rect(x + pad, y + self.s(9), tw, self.s(22)), &self.fonts.edit, k.text, LEFT);
            c.text(&sub, &rect(x + pad, y + self.s(30), tw, self.s(20)), &self.fonts.small, k.dim, LEFT);
            if own {
                self.paint_control(c, id, ctl, x + pad, y + self.s(56), inner);
            } else {
                self.paint_control(c, id, ctl, x + w - pad - cw, y + (h - ch) / 2, cw);
            }
            y += h + self.s(8);
        }
        y
    }

    /// Where each choice goes when they may not fit on one line: offset, line, width.
    fn pick_lines(&self, c: &Canvas, v: &[String], w: i32) -> Vec<(i32, i32, i32)> {
        let (mut x, mut line) = (0, 0);
        v.iter()
            .map(|s| {
                let cw = c.width(s, &self.fonts.ui) + self.s(24);
                if x > 0 && x + cw > w - self.s(6) {
                    (x, line) = (0, line + 1);
                }
                x += cw;
                (x - cw, line, cw)
            })
            .collect()
    }

    fn paint_control(&mut self, c: &Canvas, id: u8, ctl: Control, x: i32, top: i32, w: i32) {
        let k = self.col();
        let cy = top + self.s(17);
        match ctl {
            Control::Pick(v, sel) => {
                let h = self.s(34);
                let spots = self.pick_lines(c, &v, w);
                let tall = spots.last().map_or(0, |l| l.1) * self.s(32) + h;
                c.round(&rect(x, top, w, tall), self.s(9), solid(k.page));
                for (i, (s, (dx, line, cw))) in v.iter().zip(spots).enumerate() {
                    let r = rect(x + self.s(3) + dx, top + self.s(3) + line * self.s(32), cw, h - self.s(6));
                    let hot = self.put_hit(r, Hit::Set(id, i as u8));
                    if i == sel {
                        c.round(&r, self.s(7), solid(k.accent));
                    } else if hot {
                        c.round(&r, self.s(7), solid(k.hover));
                    }
                    c.text(s, &r, &self.fonts.ui, if i == sel { k.on_accent } else { k.text }, CENTER);
                }
            }
            Control::Swatches(sel) => {
                let s = self.s(32);
                for (i, a) in ACCENTS.iter().enumerate() {
                    let r = rect(x + s * i as i32, cy - s / 2, s, s);
                    let hot = self.put_hit(r, Hit::Set(id, i as u8));
                    let tone = if self.dark { a.1 } else { a.2 };
                    let (mx, my) = ((r.left + r.right) as f32 / 2.0, cy as f32);
                    c.dot(mx, my, self.s(if hot { 12 } else { 11 }) as f32, solid(tone));
                    if i == sel {
                        c.icon(Icon::Check, mx as i32, cy, self.s(16), k.on_accent);
                    }
                }
            }
            Control::Switch(on) => {
                let r = rect(x, cy - self.s(12), self.s(44), self.s(24));
                let hot = self.put_hit(r, Hit::Set(id, 0));
                let off = mix(k.field, k.dim, if hot { 0.6 } else { 0.45 });
                c.round(&r, self.s(12), solid(if on { k.accent } else { off }));
                c.dot((if on { r.right - self.s(12) } else { r.left + self.s(12) }) as f32, cy as f32, self.s(8) as f32, solid(if on { k.on_accent } else { k.field }));
            }
            Control::Button(t) => {
                let r = rect(x, cy - self.s(17), w, self.s(34));
                let hot = self.put_hit(r, Hit::Set(id, 0));
                c.round(&r, self.s(9), solid(if hot { k.hover } else { k.page }));
                c.text(t, &r, &self.fonts.ui, k.text, CENTER);
            }
            Control::Info => {}
            Control::Walls(sel) => {
                let (cols, cw, h) = self.wall_grid(w);
                for (i, name) in scene::WALLS.iter().enumerate() {
                    let n = i as i32;
                    let cell = rect(x + n % cols * cw, top + n / cols * h, cw - self.s(10), h - self.s(6));
                    let hot = self.put_hit(cell, Hit::Set(id, i as u8));
                    let pic = RECT { bottom: cell.bottom - self.s(24), ..cell };
                    if self.clip.is_none_or(|a| pic.bottom > a.top && pic.top < a.bottom) {
                        unsafe {
                            SaveDC(c.dc);
                            IntersectClipRect(c.dc, pic.left, pic.top, pic.right, pic.bottom);
                        }
                        let pc = Canvas::new(c.dc);
                        self.paint_wall(&pc, &pic, i);
                        drop(pc);
                        let _ = unsafe { RestoreDC(c.dc, -1) };
                    }
                    // A thick line in the card's colour rounds the corners off.
                    c.outline(&inset(&pic, -self.s(2)), self.s(11), self.s(5) as f32, solid(k.field));
                    if i == sel || hot {
                        c.outline(&pic, self.s(9), self.s(2) as f32, solid(if i == sel { k.accent } else { k.dim }));
                    }
                    c.text(name, &RECT { top: pic.bottom + self.s(3), ..cell }, &self.fonts.small, if i == sel { k.accent } else if hot { k.text } else { k.dim }, LEFT);
                }
            }
            Control::Servers(sel) => {
                let cols = self.server_cols(w);
                let (cw, h) = (w / cols, self.s(62));
                for (i, d) in DNS.iter().enumerate() {
                    let n = i as i32;
                    let q = rect(x + n % cols * cw, top + n / cols * h, cw - self.s(8), h - self.s(8));
                    let hot = self.put_hit(q, Hit::Set(id, i as u8));
                    c.round(&q, self.s(10), solid(if hot { k.hover } else { k.page }));
                    let mut right = q.right - self.s(8);
                    if i == sel {
                        c.outline(&q, self.s(10), self.s(2) as f32, solid(k.accent));
                        right -= self.s(18);
                        c.icon(Icon::Check, right + self.s(7), q.top + self.s(18), self.s(16), k.accent);
                    }
                    let tx = q.left + self.s(12);
                    c.text(d.0, &RECT { left: tx, top: q.top + self.s(7), right, bottom: q.top + self.s(28) }, &self.fonts.ui, k.text, LEFT);
                    c.text(&dns_gist(i), &RECT { left: tx, top: q.top + self.s(28), right: q.right - self.s(8), bottom: q.bottom - self.s(6) }, &self.fonts.small, k.dim, LEFT);
                }
            }
            Control::Ring(part) => {
                let r = rect(x + self.s(4), top + self.s(4), self.s(36), self.s(36));
                c.arc(&r, self.s(5) as f32, solid(k.page), 0.0, 360.0);
                if part > 0.0 {
                    c.arc(&r, self.s(5) as f32, solid(k.accent), 0.0, part * 360.0);
                }
            }
            Control::Keys => {
                let cols = self.key_cols(w);
                let (cw, h) = (w / cols, self.s(38));
                for (i, (what, keys)) in KEYS.iter().enumerate() {
                    let n = i as i32;
                    let q = rect(x + n % cols * cw, top + n / cols * h, cw - self.s(8), h - self.s(6));
                    c.round(&q, self.s(8), solid(k.page));
                    let kw = c.width(keys, &self.fonts.small) + self.s(24);
                    c.text(what, &RECT { left: q.left + self.s(12), right: q.right - kw, ..q }, &self.fonts.ui, k.text, LEFT);
                    c.text(keys, &RECT { right: q.right - self.s(12), ..q }, &self.fonts.small, k.accent, RIGHT);
                }
            }
            Control::Field(t, empty) => {
                let r = rect(x, top, w, self.s(34));
                let on = self.field == id;
                if on && self.field_box != r {
                    self.field_box = r;
                    post(Ev::Leave); // the text box is placed once painting is done
                }
                let hot = self.put_hit(r, Hit::Set(id, 0));
                c.round(&r, self.s(9), solid(if on { k.field } else if hot { k.hover } else { k.page }));
                if on {
                    c.outline(&r, self.s(9), self.s(2) as f32, solid(k.accent));
                } else {
                    let (s, ink) = if t.is_empty() { (empty, k.dim) } else { (t.as_str(), k.text) };
                    c.text(s, &RECT { left: r.left + self.s(12), right: r.right - self.s(12), ..r }, &self.fonts.edit, ink, LEFT);
                }
            }
        }
    }

    fn change(&mut self, id: u8, v: u8) {
        let n = v as usize;
        match id {
            0 => self.set.mode = v,
            ROW_SECTION => {
                self.section = n.min(SECTIONS.len() - 1);
                self.scroll = 0;
                return;
            }
            1 => self.set.accent = n.min(ACCENTS.len() - 1),
            2 => self.set.rail = !self.set.rail,
            3 => self.set.engine = n.min(ENGINES.len() - 1),
            4 => self.set.restore = !self.set.restore,
            5 => self.set.sleep_min = SLEEP[n.min(SLEEP.len() - 1)].0,
            6 => {
                self.set.block = !self.set.block;
                web::BLOCKING.set(self.set.block);
                self.tabs.iter().filter_map(|t| t.view.as_ref()).for_each(|v| v.rules());
            }
            7 => self.set.passwords = !self.set.passwords,
            8 => return self.acts.push(Act::AskHistory),
            9 => return self.acts.push(Act::AskData),
            10 => return self.pick_dns(n),
            FIELD_DNS | FIELD_HOME | FIELD_NAME => return self.start_field(id),
            12 => return self.apply_dns(),
            20 => {
                self.set.home_site = v == 1;
                if self.set.home_site && self.set.home_url.is_empty() {
                    self.save_settings();
                    return self.start_field(FIELD_HOME);
                }
            }
            23 => self.set.marks_bar = !self.set.marks_bar,
            24 => return self.command(Cmd::Tasks),
            25 => self.set.mem_limit = LIMITS[n.min(LIMITS.len() - 1)].0,
            26 => return self.acts.push(Act::Default(!crate::shell::registered())),
            27 => self.set.drop_min = DROPS[n.min(DROPS.len() - 1)].0,
            28 => return self.command(Cmd::SleepOthers),
            29 => self.set.blink_min = BLINKS[n.min(BLINKS.len() - 1)].0,
            34 => {
                (self.tour, self.scroll, self.tour_h) = (Some(0), 0, 0);
                return;
            }
            35 => return self.open_blink(),
            47 => return self.filters.refresh(true),
            36 => return self.acts.push(Act::Import),
            45 => {
                self.set.tabs_side = v == 1;
                self.side_scroll = 0;
                self.show_tab = true;
            }
            46 => {
                self.set.youtube = !self.set.youtube;
                web::YOUTUBE.set(self.set.youtube);
                self.tabs.iter().filter_map(|t| t.view.as_ref()).for_each(|v| v.rules());
            }
            44 => self.set.wall = n.min(scene::WALLS.len() - 1),
            32 => return self.acts.push(Act::Launch(self.dir.display().to_string())),
            33 => return self.open_new(&resolve(env!("BRAND_WEBSITE"), 0)),
            _ => return,
        }
        self.save_settings();
        if matches!(id, 0 | 1 | 7) {
            self.apply_theme();
        }
    }

    // ---- suggestions ----

    pub fn paint_suggest(&self, dc: HDC, hwnd: HWND) {
        let k = self.col();
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        let buf = Surface::new(dc, r.right, r.bottom);
        {
            let c = Canvas::new(buf.dc);
            c.fill(&r, k.field);
            let h = self.s(SUGGEST_H);
            for (i, m) in self.sugg.iter().enumerate() {
                let q = rect(self.s(6), self.s(6) + h * i as i32, r.right - self.s(12), h);
                if i as i32 == self.sel {
                    c.round(&q, self.s(8), solid(k.hover));
                }
                let host = host_of(&m.url);
                self.site_icon(&c, q.left + self.s(18), (q.top + q.bottom) / 2, self.s(18), self.icons.get(host).map(|i| &**i), host);
                let left = q.left + self.s(38);
                let tw = c.width(&m.title, &self.fonts.edit).min((q.right - left) * 6 / 10);
                c.text(&m.title, &RECT { left, right: left + tw, ..q }, &self.fonts.edit, k.text, LEFT);
                c.text(host, &RECT { left: left + tw + self.s(12), right: q.right - self.s(8), ..q }, &self.fonts.small, k.dim, LEFT);
            }
        }
        buf.copy_to(dc);
    }
    /// Which suggestion is at this height in the list.
    pub fn suggest_at(&self, y: i32) -> i32 {
        (y - self.s(6)).div_euclid(self.s(SUGGEST_H))
    }
    pub fn suggest_hover(&mut self, y: i32) {
        let i = self.suggest_at(y);
        if i != self.sel && (0..self.sugg.len() as i32).contains(&i) {
            self.sel = i;
            self.repaint();
        }
    }

    // ---- the card about finished downloads ----

    /// Put the card up, or give the one that is up its full time again. Blinks the taskbar button when nobody is looking.
    pub fn show_card(&mut self) {
        self.card_on = false;
        self.place_card();
        unsafe {
            if GetForegroundWindow() != self.hwnd {
                let f = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: self.hwnd, dwFlags: FLASHW_TRAY, uCount: 3, dwTimeout: 0 };
                let _ = FlashWindowEx(&f);
            }
        }
    }
    pub fn close_card(&mut self) {
        self.ended.clear();
        self.card_hot = None;
        self.place_card();
    }
    /// Keep the card in the top corner of the page. It waits while the window is minimized, in full screen or on the tour.
    pub fn place_card(&mut self) {
        let want = !self.ended.is_empty() && !self.minimized && !self.full() && self.tour.is_none();
        unsafe {
            if want {
                let (r, w) = (self.layout().content, self.s(CARD_W));
                let mut p = POINT { x: r.right - w - self.s(14), y: r.top + self.s(12) };
                let _ = ClientToScreen(self.hwnd, &mut p);
                let _ = SetWindowPos(self.card, None, p.x, p.y, w, self.s(CARD_H), SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                if !self.card_on {
                    let _ = InvalidateRect(Some(self.card), None, false);
                    SetTimer(Some(self.hwnd), TIMER_CARD, CARD_MS, None);
                }
            } else if self.card_on {
                let _ = ShowWindow(self.card, SW_HIDE);
                let _ = KillTimer(Some(self.hwnd), TIMER_CARD);
            }
        }
        self.card_on = want;
    }
    fn card_parts(&self) -> [(CardHit, RECT); 3] {
        let (w, h, b) = (self.s(CARD_W), self.s(CARD_H), self.s(30));
        let y = h - b - self.s(12);
        [
            (CardHit::Close, rect(w - b - self.s(6), self.s(6), b, b)),
            (CardHit::Open, rect(self.s(56), y, self.s(76), b)),
            (CardHit::Folder, rect(self.s(140), y, self.s(128), b)),
        ]
    }
    pub fn card_at(&self, x: i32, y: i32) -> CardHit {
        self.card_parts().into_iter().find(|p| hit(&p.1, x, y)).map_or(CardHit::Body, |p| p.0)
    }
    pub fn card_click(&mut self, x: i32, y: i32) {
        let Some(last) = self.ended.last().cloned() else { return };
        match self.card_at(x, y) {
            CardHit::Close => {}
            CardHit::Open => self.acts.push(Act::Launch(last)),
            CardHit::Folder => self.acts.push(Act::Reveal(last)),
            CardHit::Body => self.open_page(Page::Downloads),
        }
        self.close_card();
    }
    pub fn paint_card(&self, dc: HDC, hwnd: HWND) {
        let k = self.col();
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        let buf = Surface::new(dc, r.right, r.bottom);
        {
            let c = Canvas::new(buf.dc);
            c.fill(&r, k.field);
            c.dot(self.s(31) as f32, self.s(32) as f32, self.s(15) as f32, solid(k.accent));
            c.icon(Icon::Check, self.s(31), self.s(32), self.s(18), k.field);
            let n = self.ended.len();
            let title = if n > 1 { format!("{n} downloads complete") } else { "Download complete".into() };
            let name = self.ended.last().map_or("", |p| p.rsplit(['\\', '/']).next().unwrap_or(""));
            let left = self.s(58);
            c.text(&title, &rect(left, self.s(12), r.right - left - self.s(40), self.s(20)), &self.fonts.bold, k.text, LEFT);
            c.text(name, &rect(left, self.s(32), r.right - left - self.s(16), self.s(20)), &self.fonts.ui, k.dim, LEFT);
            for (what, q) in self.card_parts() {
                let hot = self.card_hot == Some(what);
                if what == CardHit::Close {
                    if hot {
                        c.round(&q, self.s(8), solid(k.hover));
                    }
                    c.icon(Icon::Close, (q.left + q.right) / 2, (q.top + q.bottom) / 2, self.s(15), if hot { k.text } else { k.dim });
                    continue;
                }
                c.round(&q, self.s(8), solid(if hot { k.hover } else { k.bar }));
                c.text(if what == CardHit::Open { "Open" } else { "Show in folder" }, &q, &self.fonts.ui, k.text, CENTER);
            }
        }
        buf.copy_to(dc);
    }

    // ---- mouse and keys on our own surfaces ----

    pub fn mouse_down(&mut self, x: i32, y: i32, button: u8) {
        self.hide_tip();
        let h = self.find(x, y);
        match (button, h) {
            (0, Some(Hit::Tab(id))) => {
                self.pressed = Some((Hit::Tab(id), x, y));
                if let Some(i) = self.index(id).filter(|&i| i != self.active) {
                    self.activate(i);
                }
            }
            (0, Some(Hit::Menu)) => {
                let r = self.hits.iter().find(|h| h.1 == Hit::Menu).map(|h| h.0).unwrap_or_default();
                self.acts.push(Act::MainMenu(r.right, r.bottom));
            }
            (0, Some(Hit::Dns)) => {
                let r = self.hits.iter().find(|h| h.1 == Hit::Dns).map(|h| h.0).unwrap_or_default();
                self.acts.push(Act::DnsMenu(r.right, r.bottom));
            }
            (0, Some(Hit::Omni)) => self.start_edit(),
            (0, h) => {
                self.pressed = h.map(|h| (h, x, y));
                if self.editing || self.field != 0 && h != Some(Hit::Set(self.field, 0)) {
                    self.stop_edit();
                    let _ = unsafe { SetFocus(Some(self.hwnd)) };
                }
            }
            // middle click: close a tab, or open a link in a new one
            (1, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            (1, Some(Hit::Tile(i) | Hit::BarMark(i))) => {
                let u = self.marks[i].url.clone();
                self.insert_tab(self.tabs.len(), &u);
            }
            (1, Some(Hit::Row(i))) if self.cur().page != Page::Downloads => {
                let u = self.row(i).sub;
                self.insert_tab(self.tabs.len(), &u);
            }
            (2, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => self.acts.push(Act::TabMenu(id)),
            _ => {}
        }
    }

    pub fn mouse_up(&mut self, x: i32, y: i32) {
        let was = self.pressed.take();
        if std::mem::take(&mut self.dragging) {
            return;
        }
        let Some((h, ..)) = was.filter(|w| self.find(x, y) == Some(w.0)) else { return };
        match h {
            Hit::TabClose(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            Hit::TabAudio(id) => {
                self.handle(Ev::Mute(id));
            }
            Hit::NewTab => self.command(Cmd::NewTab),
            Hit::Rail => self.command(Cmd::Rail),
            Hit::Back => self.command(Cmd::Back),
            Hit::Forward => self.command(Cmd::Forward),
            Hit::Reload | Hit::Retry => self.command(Cmd::Reload),
            Hit::Star => self.command(Cmd::Star),
            Hit::Close => self.command(Cmd::Quit),
            Hit::Min => {
                let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
            }
            Hit::Max => {
                let _ = unsafe { ShowWindow(self.hwnd, if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) };
            }
            Hit::Page(p) => self.open_page(p),
            Hit::SleepOthers => self.command(Cmd::SleepOthers),
            Hit::Home => self.command(Cmd::Home),
            Hit::BarMore => self.open_page(Page::Marks),
            Hit::BlinkTab => self.open_blink(),
            Hit::Wallpaper => {
                self.section = 0;
                self.open_page(Page::Settings);
            }
            Hit::Section(n) => {
                self.section = n;
                self.scroll = 0;
            }
            Hit::Tour(step) => self.tour_step(step),
            Hit::Tile(i) | Hit::BarMark(i) => {
                let u = self.marks[i].url.clone();
                self.navigate(&u);
            }
            Hit::Row(i) if self.cur().page == Page::Downloads => {
                if self.dls[i].state == DlState::Done {
                    self.acts.push(Act::Launch(self.dls[i].d.path.clone()));
                }
            }
            Hit::Row(i) => {
                let u = self.row(i).sub;
                self.navigate(&u);
            }
            Hit::RowDel(i) => match self.cur().page {
                Page::History => {
                    let n = self.history.len();
                    self.history.remove(n - 1 - i);
                    self.history_dirty = true;
                }
                Page::Marks => {
                    self.marks.remove(i);
                    self.save_marks();
                }
                _ => {
                    let d = self.dls.remove(i);
                    if let (Some(op), DlState::Paused) = (d.op, d.state) {
                        let _ = unsafe { op.Cancel() };
                    }
                    self.save_dls();
                }
            },
            Hit::RowAct(i, n) => {
                let d = &mut self.dls[i];
                match (n, &d.op) {
                    (1, Some(op)) => {
                        let _ = unsafe { op.Cancel() };
                    }
                    (2, Some(op)) => {
                        let _ = unsafe { op.Pause() };
                    }
                    (3, Some(op)) => {
                        let _ = unsafe { op.Resume() };
                    }
                    _ => self.acts.push(Act::Reveal(self.dls[i].d.path.clone())),
                }
                self.dl_tick();
            }
            Hit::Clear => match self.cur().page {
                Page::History => self.acts.push(Act::AskHistory),
                _ => {
                    self.dls.retain(|d| matches!(d.state, DlState::Running | DlState::Paused));
                    self.save_dls();
                }
            },
            Hit::Set(id, v) => self.change(id, v),
            Hit::Runtime => self.acts.push(Act::Launch(RUNTIME_URL.into())),
            Hit::Tab(_) | Hit::Menu | Hit::Dns | Hit::Omni => {}
        }
    }

    pub fn mouse_move(&mut self, x: i32, y: i32, held: bool) -> bool {
        if let (true, Some((Hit::Tab(id), px, py))) = (held, self.pressed) {
            let l = self.layout();
            let moved = if l.strip > 0 { x - px } else { y - py };
            if self.dragging || moved.abs() > self.s(8) {
                self.dragging = true;
                // Drop the tab into whichever slot the pointer is over.
                let over = self.hits.iter().find_map(|h| match h.1 {
                    Hit::Tab(o) if l.strip > 0 && x >= h.0.left && x < h.0.right => Some(o),
                    Hit::Tab(o) if l.strip == 0 && y >= h.0.top && y < h.0.bottom && x < l.side => Some(o),
                    _ => None,
                });
                if let (Some(a), Some(b)) = (self.index(id), over.and_then(|o| self.index(o))) {
                    if a != b {
                        let cur = self.cur().id;
                        let t = self.tabs.remove(a);
                        self.tabs.insert(b, t);
                        self.active = self.index(cur).unwrap_or(0);
                        return true;
                    }
                }
                return false;
            }
        }
        let h = self.find(x, y);
        let new = std::mem::replace(&mut self.hover, h) != h;
        if new && !self.set.tabs_side {
            self.hide_tip();
            unsafe { SetTimer(Some(self.hwnd), TIMER_TIP, 600, None) };
        }
        new
    }

    pub fn wheel(&mut self, d: i32) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        if self.field != 0 {
            self.stop_edit();
        }
        let step = -d * self.s(80) / 120;
        let l = self.layout();
        if p.x < l.side || p.y < l.strip {
            self.side_scroll += step;
        } else {
            self.scroll = (self.scroll + step).clamp(0, self.scroll_max);
        }
        true
    }

    pub fn page_key(&mut self, vk: u16) -> bool {
        if self.tour.is_some() && VIRTUAL_KEY(vk) == VK_RETURN {
            self.tour_step(1);
            return true;
        }
        let c = self.layout().content;
        let page = c.bottom - c.top - self.s(60);
        let d = match VIRTUAL_KEY(vk) {
            VK_DOWN => self.s(60),
            VK_UP => -self.s(60),
            VK_NEXT | VK_SPACE => page,
            VK_PRIOR => -page,
            VK_HOME => -self.scroll,
            VK_END => self.scroll_max,
            _ => return false,
        };
        self.scroll = (self.scroll + d).clamp(0, self.scroll_max);
        true
    }
}

// ---- menus and dialogs: these run their own message loop, so no state is borrowed here ----

const SEP: (usize, &str) = (0, "");
/// A grey line that cannot be chosen.
const NOTE: usize = usize::MAX;
/// Put in front of a menu line to tick it.
const CHECKED: char = '\u{1}';

fn menu(items: &[(usize, &str)], at: Option<(i32, i32)>) -> usize {
    let hwnd = MAIN.get();
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (id, s) in items {
            let _ = match (*id, s.strip_prefix(CHECKED)) {
                (0, _) => AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()),
                (NOTE, _) => AppendMenuW(m, MF_STRING | MF_GRAYED, 0, &HSTRING::from(*s)),
                (id, Some(s)) => AppendMenuW(m, MF_STRING | MF_CHECKED, id, &HSTRING::from(s)),
                (id, None) => AppendMenuW(m, MF_STRING, id, &HSTRING::from(*s)),
            };
        }
        let mut p = POINT::default();
        let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        if let Some((x, y)) = at {
            p = POINT { x, y };
            let _ = ClientToScreen(hwnd, &mut p);
            flags |= TPM_RIGHTALIGN;
        } else {
            let _ = GetCursorPos(&mut p);
        }
        let r = TrackPopupMenuEx(m, flags.0, p.x, p.y, hwnd, None);
        let _ = DestroyMenu(m);
        r.0 as usize
    }
}

fn ask(text: &str) -> bool {
    unsafe { MessageBoxW(Some(MAIN.get()), &HSTRING::from(text), &HSTRING::from(NAME), MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2) == IDOK }
}

fn launch(file: &str, args: Option<&str>) {
    let args = args.map(HSTRING::from);
    let r = unsafe { ShellExecuteW(Some(MAIN.get()), w!("open"), &HSTRING::from(file), args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), None, SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        run(Act::Msg(format!("Windows could not open this:\n{file}")));
    }
}

pub fn run(a: Act) {
    match a {
        Act::MainMenu(x, y) => {
            let (web, zoom, dns, mem) = APP.with_borrow(|a| a.as_ref().map_or((false, 0, 0, 0), |a| (a.cur().page == Page::Web && a.cur().view.is_some(), a.zoom_pct, a.set.dns, a.mem.0 + a.mem.1)));
            let mem = format!("Memory by tab\t{mem} MB");
            let zoom = format!("Actual size (now {zoom}%)");
            let dns = format!("DNS: {}", DNS[dns].0);
            let mut v = vec![(1, "New tab\tCtrl+T"), (15, "New Blink tab\tCtrl+Shift+B"), (2, "New private window\tCtrl+Shift+N"), (3, "Reopen closed tab\tCtrl+Shift+T"), SEP];
            if web {
                v.extend([(4, "Find on page\tCtrl+F"), (16, "Reader mode\tF9"), (17, "Picture-in-picture\tAlt+P"), (5, "Print\tCtrl+P")]);
                v.extend([(6, "Zoom in\tCtrl++"), (7, "Zoom out\tCtrl+-"), (8, zoom.as_str()), (18, "Use this page as home"), SEP]);
            }
            v.extend([(9, "Bookmarks\tCtrl+Shift+O"), (10, "History\tCtrl+H"), (11, "Downloads\tCtrl+J"), SEP]);
            v.extend([(19, dns.as_str()), (20, mem.as_str()), (21, "Put other tabs to sleep\tCtrl+Shift+S"), (12, "Settings\tCtrl+,"), SEP, (13, "Full screen\tF11"), (14, "Exit")]);
            let c = match menu(&v, Some((x, y))) {
                1 => Cmd::NewTab,
                2 => Cmd::Private,
                3 => Cmd::Reopen,
                4 => Cmd::Find,
                5 => Cmd::Print,
                6 => Cmd::ZoomIn,
                7 => Cmd::ZoomOut,
                8 => Cmd::ZoomReset,
                9 => Cmd::Open(Page::Marks),
                10 => Cmd::Open(Page::History),
                11 => Cmd::Open(Page::Downloads),
                12 => Cmd::Open(Page::Settings),
                13 => Cmd::Full,
                14 => Cmd::Quit,
                15 => Cmd::Blink,
                16 => Cmd::Reader,
                17 => Cmd::FloatVideo,
                18 => Cmd::SetHome,
                19 => return run(Act::DnsMenu(x, y)),
                20 => Cmd::Tasks,
                21 => Cmd::SleepOthers,
                _ => return,
            };
            dispatch(Ev::Cmd(c));
        }
        Act::DnsMenu(x, y) => {
            let on = APP.with_borrow(|a| a.as_ref().map_or(0, |a| a.set.dns));
            let names: Vec<String> = DNS.iter().enumerate().map(|(i, d)| format!("{}{}\t{}", if i == on { "\u{1}" } else { "" }, d.0, dns_gist(i))).collect();
            let mut v = vec![(NOTE, "DNS for this browser. Open pages reload."), SEP];
            v.extend(names.iter().enumerate().map(|(i, s)| (i + 1, s.as_str())));
            if let n @ 1.. = menu(&v, Some((x, y))) {
                dispatch(Ev::DnsPick(n - 1));
            }
        }
        Act::Import => {
            let mut found = other_marks();
            if found.is_empty() {
                return run(Act::Msg("No bookmarks were found in Chrome, Edge, Brave, Vivaldi or Opera on this PC.".into()));
            }
            let names: Vec<String> = found.iter().map(|f| format!("{}\t{} bookmarks", f.0, f.1.len())).collect();
            let mut v = vec![(NOTE, "Copy bookmarks from"), SEP];
            v.extend(names.iter().enumerate().map(|(i, s)| (i + 1, s.as_str())));
            if let n @ 1.. = menu(&v, None) {
                dispatch(Ev::Import(found.swap_remove(n - 1).1));
            }
        }
        Act::Default(true) => {
            let q = format!("{NAME} will add itself to the list of browsers in Windows, for your account only. Windows then opens its settings, where you choose it.\n\nIf you move {NAME} to another folder later, do this again. You can take it off the list here at any time.");
            if ask(&q) {
                if crate::shell::register() {
                    launch(&format!("ms-settings:defaultapps?registeredAppUser={NAME}"), None);
                } else {
                    run(Act::Msg("Windows did not allow the change.".into()));
                }
            }
            dispatch(Ev::Leave);
        }
        Act::Default(false) => {
            crate::shell::unregister();
            dispatch(Ev::Leave);
        }
        Act::TabMenu(id) => {
            let (muted, blink) = APP.with_borrow(|a| a.as_ref().and_then(|a| a.index(id).map(|i| (a.tabs[i].muted, a.tabs[i].blink.is_some())))).unwrap_or_default();
            if blink {
                return match menu(&[(1, "Start its time again"), (2, "Duplicate"), SEP, (3, "Close\tCtrl+W")], None) {
                    1 => dispatch(Ev::Keep(id)),
                    2 => dispatch(Ev::Duplicate(id)),
                    3 => dispatch(Ev::CloseTab(id)),
                    _ => {}
                };
            }
            let ev = match menu(&[(1, "Duplicate"), (2, if muted { "Unmute" } else { "Mute" }), (3, "Put to sleep"), SEP, (4, "Close\tCtrl+W"), (5, "Close other tabs")], None) {
                1 => Ev::Duplicate(id),
                2 => Ev::Mute(id),
                3 => Ev::Sleep(id),
                4 => Ev::CloseTab(id),
                5 => Ev::CloseOthers(id),
                _ => return,
            };
            dispatch(ev);
        }
        Act::Msg(s) => {
            unsafe { MessageBoxW(Some(MAIN.get()), &HSTRING::from(s), &HSTRING::from(NAME), MB_OK | MB_ICONINFORMATION) };
        }
        Act::AskQuit if ask("Downloads are still running. Close anyway and cancel them?") => dispatch(Ev::QuitNow),
        Act::AskClose(id) if ask("This tab is still downloading a file. Close it anyway? The download may stop.") => dispatch(Ev::CloseNow(id)),
        Act::AskHistory if ask("Clear all history? This cannot be undone.") => dispatch(Ev::ClearHistory),
        Act::AskData if ask("Clear cookies, cache and site data? You will be signed out of every site.") => dispatch(Ev::ClearData),
        Act::AskQuit | Act::AskClose(_) | Act::AskHistory | Act::AskData => {}
        Act::Private => {
            let ok = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--private").spawn());
            if ok.is_err() {
                run(Act::Msg("The private window could not be opened.".into()));
            }
        }
        Act::Launch(s) => launch(&s, None),
        Act::Reveal(s) => launch("explorer.exe", Some(&format!("/select,\"{s}\""))),
        Act::Destroy => {
            let _ = unsafe { DestroyWindow(MAIN.get()) };
        }
    }
}
