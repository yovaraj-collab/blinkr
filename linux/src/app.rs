//! App state and event handling.
//!
//! One rule keeps this simple: every input, from the desktop or from the engine, becomes an `Ev` in a queue,
//! and `drain` handles them one at a time. Menus and dialogs run their own message loop, so they are
//! collected as `Act`s and run only after the state is no longer borrowed.
use crate::ads;
use crate::gfx::*;
use crate::scene;
use crate::store::*;
use crate::desk::{desk, key, Key};
use crate::web::{self, DlState, Env, Look, Nap, Op, Permit, View};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[path = "ui.rs"]
mod ui;
pub use ui::Colors;

thread_local! {
    pub static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    /// The program, not the person, is changing the address box.
    pub static QUIET: Cell<bool> = const { Cell::new(false) };
    /// Full screen is on, so Esc leaves it.
    static FULL: Cell<bool> = const { Cell::new(false) };
    /// A paint was asked for while the state was borrowed.
    pub static REPAINT: Cell<bool> = const { Cell::new(false) };
}

pub const TIMER_TICK: usize = 1;
pub const TIMER_SPIN: usize = 2;
pub const TIMER_DL: usize = 3;
/// The card about a finished download has been up long enough.
pub const TIMER_CARD: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    NewTab, CloseTab, Reopen, Next, Prev, Nth(usize), Address, Reload, Back, Forward, Home, Star, Open(Page), Private,
    Rail, Full, Unfull, Find, Print, ZoomIn, ZoomOut, ZoomReset, Quit, SleepOthers,
    Blink, Reader, SetHome, Memory,
}

pub enum Ev {
    PageGone(u64),
    Title(u64, String),
    Source(u64, String),
    Loading(u64),
    /// Whether it worked, and whether it failed because the site's address was not found.
    Loaded(u64, bool, bool),
    /// Our own page about a failure is there instead of the site.
    Sorry(u64),
    Nav(u64, bool, bool),
    Favicon(u64, Vec<u8>),
    Audio(u64, bool),
    Download(u64, Rc<Op>),
    PageFull(u64, bool),
    /// A page made a new one. True: it should open behind the one that is shown.
    NewWindow(u64, Box<View>, bool),
    /// A link that was clicked in a way that asks for a tab of its own.
    Link(u64, String, OpenIn),
    /// A link that is not for a browser, such as an e-mail address.
    Outside(String),
    /// A site asks to be allowed something.
    Permission(String, &'static str, Permit),
    /// Ctrl and the wheel on a page.
    Pinch(u64, f64),
    /// Whether a page can be put to sleep without losing what was typed there.
    Idle(u64, bool),
    /// The web engine has no filter rules, or could not use those it had.
    NoRules,
    RulesReady(bool),
    /// How often the words in the find bar are on the page.
    Found(u64, u32),
    FindText(String),
    /// True: backwards.
    FindNext(bool),
    FindEnd,
    PopupBlocked,
    Cleared(bool),
    CloseTab(u64),
    CloseNow(u64),
    CloseOthers(u64),
    Duplicate(u64),
    Mute(u64),
    Sleep(u64),
    ClearHistory,
    ClearData,
    Cmd(Cmd),
    Go(String),
    Size,
    /// Minimized or not, and perhaps maximised.
    State(bool),
    /// The window does not fill the screen any more.
    LeftFull,
    Moved,
    Dpi,
    Focus,
    Tick,
    Spin,
    DlTick,
    /// The card about finished downloads: its time is up, the pointer moved on it or left, it was clicked.
    CardTime,
    CardMove(Option<(i32, i32)>),
    CardDown(i32, i32),
    /// A DNS server was picked, by its place in the list.
    DnsPick(usize),
    /// Have the engine use the chosen DNS.
    DnsApply,
    Import(Vec<Mark>),
    /// Give a Blink tab its full time again.
    Keep(u64),
    Theme,
    Down(i32, i32, u8),
    Up(i32, i32),
    Move(i32, i32, bool),
    Leave,
    Wheel(i32),
    Key(Key),
    Typed,
    Enter(bool),
    Esc,
    Arrow(i32),
    Blur,
    Suggest(i32),
    QuitNow,
}

/// Where a link opens: in a tab that comes to the front, or in one behind.
#[derive(Clone, Copy, PartialEq)]
pub enum OpenIn { Front, Behind }

/// Parts of the card about finished downloads.
#[derive(Clone, Copy, PartialEq)]
pub enum CardHit { Open, Folder, Close, Body }

pub enum Act {
    MainMenu(i32, i32),
    TabMenu(u64),
    Msg(String),
    AskQuit,
    AskClose(u64),
    AskHistory,
    AskData,
    DnsMenu(i32, i32),
    Import,
    /// Add the app to the desktop's list of apps and make it the default browser, or take that back.
    Default(bool),
    Private,
    /// Open a file, folder or address with whatever the desktop uses for it.
    Launch(String),
    Reveal(String),
    Copy(String),
    Codecs,
    Print,
    Permission(String, &'static str, Permit),
    Outside(String),
    Destroy,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page { Web, Home, History, Marks, Downloads, Settings }

impl Page {
    const NAMES: [(Page, &'static str, &'static str); 5] = [
        (Page::Home, "app:home", "New tab"),
        (Page::History, "app:history", "History"),
        (Page::Marks, "app:bookmarks", "Bookmarks"),
        (Page::Downloads, "app:downloads", "Downloads"),
        (Page::Settings, "app:settings", "Settings"),
    ];
    fn from_url(u: &str) -> Option<Page> {
        Self::NAMES.iter().find(|n| n.1 == u).map(|n| n.0)
    }
    fn name(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.0 == self).map_or("", |n| n.2)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Tab(u64), TabClose(u64), TabAudio(u64), NewTab, Rail, Back, Forward, Reload, Omni, Star, Menu, Min, Max, Close,
    Page(Page), SleepOthers, Tile(usize), Row(usize), RowDel(usize), RowAct(usize, u8), Clear, Set(u8, u8), Retry, Runtime,
    Home, Dns, BarMark(usize), BarMore, Section(usize), Tour(u8), BlinkTab, Wallpaper,
}

/// Settings rows with a text box. The number is the row's id.
const FIELD_DNS: u8 = 11;
const FIELD_HOME: u8 = 21;
const FIELD_NAME: u8 = 22;

/// Why a tab shows our own page instead of the site.
#[derive(Clone, Copy, PartialEq)]
enum Trouble { NoRuntime, Crashed }

struct Tab {
    id: u64,
    page: Page,
    url: String,
    title: String,
    icon: Option<Rc<Image>>,
    view: Option<View>,
    /// What it takes to wake a sleeping tab.
    nap: Option<Nap>,
    trouble: Option<Trouble>,
    loading: bool,
    back: bool,
    fwd: bool,
    audio: bool,
    muted: bool,
    seen: Instant,
    /// A private tab that closes itself at this time.
    blink: Option<Instant>,
    /// The site's address was not found.
    lost: bool,
    /// Our own page about a failure is there instead of the site.
    pub sorry: bool,
    /// Opened by another page, and nothing has arrived yet.
    fresh: bool,
}

impl Tab {
    fn label(&self) -> &str {
        match self.page {
            Page::Web if self.title.is_empty() => &self.url,
            Page::Web => &self.title,
            p => p.name(),
        }
    }
}

struct Dl {
    tab: u64,
    op: Option<Rc<Op>>,
    state: DlState,
    total: u64,
    speed: u64,
    d: DlDone,
}

impl Dl {
    fn name(&self) -> &str {
        self.d.path.rsplit('/').next().unwrap_or("")
    }
}

struct Fonts { ui: Font, bold: Font, small: Font, title: Font, clock: Font, edit: Font }

impl Fonts {
    fn new(dpi: i32) -> Self {
        let f = |px: i32, w| Font::new(px * dpi / 96, w);
        Self { ui: f(13, 400), bold: f(13, 600), small: f(12, 400), title: f(24, 600), clock: f(72, 300), edit: f(14, 400) }
    }
}

pub struct App {
    /// Files that finished since the card came up. Empty: there is no card.
    ended: Vec<String>,
    card_on: bool,
    card_hot: Option<CardHit>,
    dir: PathBuf,
    private: bool,
    set: Settings,
    marks: Vec<Mark>,
    history: Vec<Visit>,
    history_dirty: bool,
    session: Session,
    place: Option<Place>,
    env: Option<Env>,
    /// DNS address the engine uses.
    dns_on: String,
    /// The network goes through a proxy, and that looks the addresses up.
    behind: bool,
    version: String,
    tabs: Vec<Tab>,
    active: usize,
    closed: Vec<Mark>,
    icons: HashMap<String, Rc<Image>>,
    icon_bytes: HashMap<String, Vec<u8>>,
    dls: Vec<Dl>,
    acts: Vec<Act>,
    dpi: i32,
    fonts: Fonts,
    dark: bool,
    hits: Vec<(Rect, Hit)>,
    hover: Option<Hit>,
    pressed: Option<(Hit, i32, i32)>,
    dragging: bool,
    scroll: i32,
    scroll_max: i32,
    side_scroll: i32,
    /// Scroll the tabs across the top until the active one is in sight.
    show_tab: bool,
    editing: bool,
    /// The text box is on this settings row instead. 0 = it is not.
    field: u8,
    field_box: Rect,
    /// Page of the first-time tour, while it is open.
    tour: Option<usize>,
    /// Height of that page, known once it has been painted.
    tour_h: i32,
    /// Open section of Settings.
    section: usize,
    /// Finished wallpapers, with what they were made for: which one, width, height, theme colour.
    walls: Vec<((usize, i32, i32, u32), Surface)>,
    /// Only clicks inside this area count for what is being painted.
    clip: Option<Rect>,
    sugg: Vec<Mark>,
    sel: i32,
    zoom_pct: i32,
    minimized: bool,
    page_full: bool,
    user_full: bool,
    /// The window fills the screen now.
    windowed: bool,
    /// The find bar is open.
    finding: bool,
    mem: (u64, u64),
    minute: i32,
    spin: f32,
    timers: (bool, bool),
    toast: Option<(String, Instant)>,
    dl_seen: Instant,
    pub filters: ads::Keeper,
}

pub fn post(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    gtk::glib::idle_add_local_once(drain);
}

pub fn dispatch(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    drain();
}

pub fn drain() {
    loop {
        let acts = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return None };
            let app = a.as_mut()?;
            let ev = QUEUE.with_borrow_mut(|q| q.pop_front())?;
            if app.handle(ev) {
                app.sync();
                app.repaint();
            }
            Some(std::mem::take(&mut app.acts))
        });
        if REPAINT.replace(false) {
            desk().repaint();
        }
        let Some(acts) = acts else { return };
        for a in acts {
            ui::run(a);
        }
    }
}

pub fn key_to_cmd(k: Key, ctrl: bool, shift: bool, alt: bool) -> Option<Cmd> {
    if k == key::Escape && FULL.get() {
        return Some(Cmd::Unfull);
    }
    map_key(k, ctrl, shift, alt)
}

fn map_key(k: Key, ctrl: bool, shift: bool, alt: bool) -> Option<Cmd> {
    // Plus and minus need Shift on some keyboards and not on others.
    if ctrl && !alt {
        match k {
            key::plus | key::equal | key::KP_Add => return Some(Cmd::ZoomIn),
            key::minus | key::underscore | key::KP_Subtract => return Some(Cmd::ZoomOut),
            _ => {}
        }
    }
    let k = k.to_lower();
    Some(match (ctrl, shift, alt) {
        (true, false, false) => match k {
            key::t => Cmd::NewTab,
            key::w | key::F4 => Cmd::CloseTab,
            key::l | key::k => Cmd::Address,
            key::r => Cmd::Reload,
            key::d => Cmd::Star,
            key::h => Cmd::Open(Page::History),
            key::j => Cmd::Open(Page::Downloads),
            key::b => Cmd::Rail,
            key::f => Cmd::Find,
            key::p => Cmd::Print,
            key::q => Cmd::Quit,
            key::comma => Cmd::Open(Page::Settings),
            key::Tab | key::Page_Down => Cmd::Next,
            key::Page_Up => Cmd::Prev,
            key::_0 | key::KP_0 => Cmd::ZoomReset,
            _ => Cmd::Nth(k.to_unicode()?.to_digit(10)? as usize - 1),
        },
        (true, true, false) => match k {
            key::t => Cmd::Reopen,
            key::n => Cmd::Private,
            key::o => Cmd::Open(Page::Marks),
            key::s => Cmd::SleepOthers,
            key::b => Cmd::Blink,
            key::Tab | key::ISO_Left_Tab => Cmd::Prev,
            _ => return None,
        },
        (false, false, true) => match k {
            key::Left => Cmd::Back,
            key::Right => Cmd::Forward,
            key::Home => Cmd::Home,
            key::d => Cmd::Address,
            _ => return None,
        },
        (false, false, false) => match k {
            key::F5 => Cmd::Reload,
            key::F6 => Cmd::Address,
            key::F9 => Cmd::Reader,
            key::F11 => Cmd::Full,
            _ => return None,
        },
        _ => return None,
    })
}

const SEARCH_CUE: &str = "Search the web or type an address";

impl App {
    pub fn new(dir: PathBuf, private: bool) -> Self {
        let dpi = desk().dpi();
        let mut set: Settings = load(&dir, "settings.json").unwrap_or_default();
        set.engine = set.engine.min(ENGINES.len() - 1);
        set.dns = set.dns.min(DNS_OWN);
        set.accent = set.accent.min(ui::ACCENTS.len() - 1);
        set.wall = set.wall.min(scene::WALLS.len() - 1);
        set.upgrade();
        if !set.toured && set.dns == 0 {
            set.dns = DNS_START; // from a version whose default was System; the tour asks
        }
        web::BLOCKING.set(set.block);
        web::YOUTUBE.set(set.youtube);
        let start = |u: &str, t: &str| Mark { url: u.into(), title: t.into() };
        let marks = load(&dir, "bookmarks.json").unwrap_or_else(|| {
            vec![start("https://www.google.com/", "Google"), start("https://www.youtube.com/", "YouTube"), start("https://www.wikipedia.org/", "Wikipedia")]
        });
        let old: Vec<DlDone> = if private { vec![] } else { load(&dir, "downloads.json").unwrap_or_default() };
        let dls = old
            .into_iter()
            .map(|d| Dl { tab: 0, op: None, state: if d.note.is_empty() { DlState::Done } else { DlState::Failed("") }, total: d.bytes, speed: 0, d })
            .collect();
        let mut a = Self {
            ended: vec![], card_on: false, card_hot: None, private, set,
            history: if private { vec![] } else { load(&dir, "history.json").unwrap_or_default() },
            history_dirty: false,
            session: Session::default(),
            place: None,
            env: None,
            dns_on: String::new(),
            behind: web::behind_proxy(),
            version: web::version(),
            tabs: vec![],
            active: 0,
            closed: vec![],
            icons: HashMap::new(),
            icon_bytes: HashMap::new(),
            dls,
            acts: vec![],
            dpi,
            fonts: Fonts::new(dpi),
            dark: true,
            hits: vec![],
            hover: None,
            pressed: None,
            dragging: false,
            scroll: 0,
            scroll_max: 0,
            side_scroll: 0,
            show_tab: false,
            editing: false,
            field: 0,
            field_box: Rect::default(),
            tour: None,
            tour_h: 0,
            section: 0,
            walls: vec![],
            clip: None,
            sugg: vec![],
            sel: -1,
            zoom_pct: 100,
            minimized: false,
            page_full: false,
            user_full: false,
            windowed: false,
            finding: false,
            mem: (0, 0),
            minute: 99,
            spin: 0.0,
            timers: (false, false),
            toast: None,
            dl_seen: Instant::now(),
            filters: ads::Keeper::new(&dir),
            marks,
            dir,
        };
        for m in &a.marks {
            let h = host_of(&m.url);
            if let Some(i) = std::fs::read(a.icon_file(h)).ok().and_then(|b| Image::from_bytes(&b)) {
                a.icons.insert(h.into(), Rc::new(i));
            }
        }
        a.mem = web::memory();
        a.tour = (!private && !a.set.toured).then_some(0);
        desk().set_cue(SEARCH_CUE);
        a.apply_theme();
        a
    }

    pub fn start(&mut self, url: Option<String>) {
        self.look_for_rules();
        if !self.private && self.set.restore {
            if let Some(s) = load::<Session>(&self.dir, "session.json") {
                for t in &s.tabs {
                    self.add_tab(self.tabs.len(), &t.url, &t.title);
                }
                self.active = s.active.min(self.tabs.len().saturating_sub(1));
            }
        }
        if let Some(u) = url {
            self.active = self.add_tab(self.tabs.len(), &resolve(&u, self.set.engine), "");
        }
        if self.tabs.is_empty() {
            let u = self.home_target();
            self.add_tab(0, &u, "");
        }
        self.activate(self.active);
        self.sync();
    }

    fn s(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }
    fn icon_file(&self, host: &str) -> PathBuf {
        let safe: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        self.dir.join("Icons").join(format!("{safe}.png"))
    }
    fn look(&self) -> Look {
        Look { dark: self.dark, paper: self.col().page }
    }
    /// What the Home button opens.
    fn home_target(&self) -> String {
        if self.set.home_site && !self.set.home_url.is_empty() { self.set.home_url.clone() } else { "app:home".into() }
    }
    fn apply_theme(&mut self) {
        self.dark = match self.set.mode {
            1 => true,
            2 => false,
            _ => desk().system_dark(),
        };
        let c = self.col();
        desk().theme(self.dark, &c, self.s(14));
        let l = self.look();
        for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
            v.look(l);
        }
    }
    fn repaint(&self) {
        desk().repaint();
    }
    fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }
    fn index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn cur(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn full(&self) -> bool {
        self.page_full || self.user_full
    }
    fn view(&self) -> Option<&View> {
        self.cur().view.as_ref()
    }

    // ---- saving ----

    fn put<T: serde::Serialize + ?Sized>(&self, name: &str, v: &T) -> bool {
        self.private || save(&self.dir, name, v)
    }
    fn save_settings(&mut self) {
        if !self.put("settings.json", &self.set) {
            self.say("Settings could not be saved");
        }
    }
    fn save_dls(&self) {
        let v: Vec<&DlDone> = self.dls.iter().filter(|d| !matches!(d.state, DlState::Running | DlState::Paused)).map(|d| &d.d).collect();
        self.put("downloads.json", &v);
    }
    fn save_all(&mut self) {
        if self.private {
            return;
        }
        if self.history_dirty && self.put("history.json", &self.history) {
            self.history_dirty = false;
        }
        let keep = |t: &&Tab| t.page == Page::Web && t.blink.is_none() && t.url.starts_with("http");
        let tabs: Vec<Mark> = self.tabs.iter().filter(keep).map(|t| Mark { url: t.url.clone(), title: t.title.clone() }).collect();
        let active = self.tabs[..self.active.min(self.tabs.len())].iter().filter(keep).count();
        let s = Session { active: active.min(tabs.len().saturating_sub(1)), tabs };
        if s != self.session && self.put("session.json", &s) {
            self.session = s;
        }
        let p = desk().place();
        if p.is_some() && p != self.place && self.put("window.json", &p) {
            self.place = p;
        }
    }
    pub fn saved_place(&mut self) -> Option<Place> {
        self.place = load(&self.dir, "window.json");
        self.place
    }

    // ---- tabs ----

    fn add_tab(&mut self, at: usize, url: &str, title: &str) -> usize {
        let id = web::new_id();
        let page = Page::from_url(url).unwrap_or(Page::Web);
        let web = page == Page::Web;
        let at = at.min(self.tabs.len());
        self.tabs.insert(at, Tab {
            id, page,
            url: if web { url.into() } else { String::new() },
            title: if web { title.into() } else { String::new() },
            icon: self.icons.get(host_of(url)).cloned(),
            view: None, nap: None, trouble: None, loading: false, back: false, fwd: false, audio: false, muted: false,
            seen: Instant::now(), blink: None, lost: false, sorry: false, fresh: false,
        });
        at
    }

    fn insert_tab(&mut self, at: usize, url: &str) -> usize {
        let at = self.add_tab(at, url, "");
        if self.tabs.len() > 1 && at <= self.active {
            self.active += 1;
        }
        at
    }

    fn open_new(&mut self, url: &str) {
        let i = self.insert_tab(self.tabs.len(), url);
        self.activate(i);
    }

    fn activate(&mut self, i: usize) {
        let now = Instant::now();
        self.stop_edit();
        self.tabs[self.active].seen = now;
        self.active = i.min(self.tabs.len() - 1);
        self.tabs[self.active].seen = now;
        self.page_full = false;
        self.end_find();
        self.show_tab = true;
        self.zoom_pct = self.view().map_or(100, |v| v.zoom_now());
        self.enter();
    }

    /// The active tab shows something new: load it, scroll to the top, put the keyboard there.
    fn enter(&mut self) {
        self.scroll = 0;
        self.set_edit("");
        match self.cur().page {
            Page::Web => self.ensure_view(self.active),
            Page::Downloads => self.dl_seen = Instant::now(),
            _ => {}
        }
        self.sync();
        self.focus_content();
    }

    fn focus_content(&mut self) {
        if self.tour.is_some() {
            return desk().focus_board();
        }
        match (self.cur().page, self.view()) {
            (Page::Web, Some(v)) => v.focus(),
            (Page::Home, _) => desk().focus_edit(false),
            _ => desk().focus_board(),
        }
    }

    fn ensure_view(&mut self, i: usize) {
        // During the tour nothing loads: the DNS may still change.
        if self.tabs[i].view.is_some() || self.tour.is_some() {
            return;
        }
        if self.version.is_empty() {
            self.version = web::version();
            if self.version.is_empty() {
                return self.trouble(i, Trouble::NoRuntime);
            }
        }
        self.filters.ready();
        if self.env.is_none() {
            self.start_engine();
        }
        let look = self.look();
        let Some(env) = &self.env else { return };
        let t = &mut self.tabs[i];
        let v = View::new(env, self.private || t.blink.is_some(), look, t.id);
        desk().add_page(&v.web);
        v.mute(t.muted);
        t.loading = true;
        t.trouble = None;
        if !t.nap.take().is_some_and(|n| v.wake(&n, &t.url)) {
            v.go(&t.url);
        }
        t.view = Some(v);
    }

    /// The DNS address that is chosen now. Empty: follow the computer.
    fn dns_url(&self) -> String {
        match self.set.dns {
            DNS_OWN => doh_address(&self.set.dns_own).unwrap_or_default(),
            n => DNS[n].2.into(),
        }
    }

    fn start_engine(&mut self) {
        let env = Env::new((!self.private).then(|| self.dir.join("Engine")).as_deref());
        let url = self.dns_url();
        if !env.use_dns(&url) {
            self.say("DNS could not be changed");
        }
        self.dns_on = url;
        self.env = Some(env);
        // A private window uses the rules that are there. The normal one looks after them.
        web::open_rules(&self.dir.join("Filters").join("Web"), !self.private);
    }

    /// Use the DNS that is chosen now, from the next connection on.
    fn apply_dns(&mut self) {
        let url = self.dns_url();
        let Some(env) = &self.env else { return };
        let ok = env.use_dns(&url);
        self.dns_on = url;
        for t in &mut self.tabs {
            t.lost = false;
        }
        self.say(if ok { format!("DNS is now {}", DNS[self.set.dns].0) } else { "DNS could not be changed".into() });
    }

    fn trouble(&mut self, i: usize, k: Trouble) {
        let t = &mut self.tabs[i];
        t.view = None;
        t.loading = false;
        t.audio = false;
        t.trouble = Some(k);
    }

    fn navigate(&mut self, url: &str) {
        self.stop_edit();
        if let Some(p) = Page::from_url(url) {
            return self.show_page(p);
        }
        let i = self.active;
        let icon = self.icons.get(host_of(url)).cloned();
        let t = &mut self.tabs[i];
        t.page = Page::Web;
        t.url = url.into();
        t.title = String::new();
        t.icon = icon;
        t.trouble = None;
        t.lost = false;
        t.nap = None;
        match &t.view {
            Some(v) => v.go(url),
            None => self.ensure_view(i),
        }
        self.sync();
        self.focus_content();
    }

    /// Show one of our own pages in the current tab. The site that was there is let go.
    fn show_page(&mut self, p: Page) {
        let t = &mut self.tabs[self.active];
        t.page = p;
        t.view = None;
        t.nap = None;
        t.trouble = None;
        t.loading = false;
        t.audio = false;
        t.back = false;
        t.fwd = false;
        t.lost = false;
        t.icon = None;
        t.url.clear();
        t.title.clear();
        self.enter();
    }

    /// From the sidebar: reuse a tab that already shows this page, or a blank one, or open a new one.
    fn open_page(&mut self, p: Page) {
        if let Some(i) = self.tabs.iter().position(|t| t.page == p) {
            self.activate(i);
        } else if self.cur().page != Page::Web {
            self.show_page(p);
        } else {
            let url = Page::NAMES.iter().find(|n| n.0 == p).map_or("app:home", |n| n.1);
            self.open_new(url);
        }
    }

    fn close(&mut self, i: usize, force: bool) {
        let id = self.tabs[i].id;
        if !force && self.dls.iter().any(|d| d.tab == id && d.state == DlState::Running) {
            self.acts.push(Act::AskClose(id));
            return;
        }
        let t = self.tabs.remove(i);
        if t.page == Page::Web && t.blink.is_none() && t.url.starts_with("http") {
            self.closed.push(Mark { url: t.url.clone(), title: t.title.clone() });
            if self.closed.len() > 30 {
                self.closed.remove(0);
            }
        }
        drop(t);
        if self.tabs.is_empty() {
            self.add_tab(0, "app:home", "");
            self.active = 0;
            self.activate(0);
        } else if i < self.active {
            self.active -= 1;
        } else if i == self.active {
            self.active = self.active.min(self.tabs.len() - 1);
            self.activate(self.active);
        }
    }

    /// A sleeping tab gives all its memory back. It keeps its place and the pages before it, and loads again when it is opened.
    fn sleepable(&self, i: usize) -> bool {
        let t = &self.tabs[i];
        i != self.active && !t.audio && !t.loading && t.view.is_some() && t.url.starts_with("http")
            && !self.dls.iter().any(|d| d.tab == t.id && matches!(d.state, DlState::Running | DlState::Paused))
    }
    /// Ask those pages whether they can sleep. `Ev::Idle` brings the answers.
    fn sleep_where(&mut self, f: impl Fn(&Tab) -> bool) -> usize {
        let v: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.sleepable(i) && f(&self.tabs[i])).collect();
        v.iter().filter_map(|&i| self.tabs[i].view.as_ref()).for_each(|v| v.ask_idle());
        v.len()
    }

    fn open_blink(&mut self) {
        let i = self.insert_tab(self.tabs.len(), "app:home");
        self.tabs[i].blink = Some(self.blink_end());
        self.activate(i);
    }
    fn blink_end(&self) -> Instant {
        Instant::now() + Duration::from_secs(self.set.blink_min.max(1) * 60)
    }

    fn end_tour(&mut self) {
        self.stop_edit();
        self.tour = None;
        self.set.toured = true;
        self.save_settings();
        // An engine that was running before a replay may need the new DNS. A stopped one gets it at the start.
        post(Ev::DnsApply);
        self.enter();
    }

    fn pick_dns(&mut self, n: usize) {
        self.set.dns = n.min(DNS_OWN);
        self.save_settings();
        if self.set.dns == DNS_OWN && self.set.dns_own.is_empty() {
            if self.tour.is_none() && self.cur().page != Page::Settings {
                self.section = ui::SECT_DNS;
                self.open_page(Page::Settings);
            }
            return self.start_field(FIELD_DNS);
        }
        post(Ev::DnsApply);
    }

    fn record(&mut self, i: usize) {
        let t = &self.tabs[i];
        if self.private || t.blink.is_some() || !t.url.starts_with("http") {
            return;
        }
        let v = Visit { url: t.url.clone(), title: if t.title.is_empty() { t.url.clone() } else { t.title.clone() }, time: now() };
        // Reloads and late titles update the last few entries instead of piling up.
        let n = self.history.len();
        if let Some(at) = (n.saturating_sub(5)..n).rev().find(|&k| self.history[k].url == v.url) {
            self.history.remove(at);
        }
        self.history.push(v);
        if self.history.len() > HISTORY_MAX {
            self.history.drain(..HISTORY_MAX / 10);
        }
        self.history_dirty = true;
    }

    fn star(&mut self) {
        let t = self.cur();
        if t.page != Page::Web || t.url.is_empty() {
            return;
        }
        if self.private {
            return self.say("Bookmarks are read-only in a private window");
        }
        let m = Mark { url: t.url.clone(), title: t.label().to_string() };
        if let Some(i) = self.marks.iter().position(|x| x.url == m.url) {
            self.marks.remove(i);
            self.say("Bookmark removed");
        } else {
            self.keep_icon(host_of(&m.url));
            self.marks.push(m);
            self.say("Bookmark added");
        }
        self.save_marks();
    }
    fn save_marks(&mut self) {
        if !self.put("bookmarks.json", &self.marks) {
            self.say("Bookmarks could not be saved");
        }
    }
    /// Store a bookmarked site's icon, so its tile has one after a restart.
    fn keep_icon(&self, host: &str) {
        if let (false, Some(b)) = (self.private, self.icon_bytes.get(host)) {
            let f = self.icon_file(host);
            let _ = f.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(f, b);
        }
    }

    // ---- address box ----

    fn edit_text(&self) -> String {
        desk().text()
    }
    fn set_edit(&self, s: &str) {
        desk().set_text(s);
    }
    fn start_field(&mut self, id: u8) {
        self.stop_edit();
        let (text, cue) = match id {
            FIELD_DNS => (&self.set.dns_own, "https://dns.example/dns-query"),
            FIELD_HOME => (&self.set.home_url, "https://www.example.com"),
            _ => (&self.set.name, "Your name"),
        };
        self.set_edit(text);
        desk().set_cue(cue);
        self.field = id;
        self.field_box = Rect::default(); // known after the next paint
        REPAINT.set(true);
        self.sync();
        desk().focus_edit(true);
    }
    fn end_field(&mut self) {
        let t = self.edit_text().trim().to_string();
        match std::mem::take(&mut self.field) {
            0 => return,
            FIELD_DNS => match doh_address(&t) {
                Some(u) => {
                    self.set.dns_own = u;
                    post(Ev::DnsApply);
                }
                None if t.is_empty() => {}
                None => self.say("Not a DNS-over-HTTPS address"),
            },
            FIELD_HOME => {
                let u = resolve(&t, 0);
                if t.is_empty() {
                    self.set.home_url.clear();
                } else if u.starts_with(ENGINES[0].1) && !t.contains("google.") {
                    self.say("That is not a web address");
                } else {
                    self.set.home_url = u;
                }
            }
            _ => self.set.name = t.chars().take(40).collect(),
        }
        desk().set_cue(SEARCH_CUE);
        self.save_settings();
    }
    fn start_edit(&mut self) {
        if self.field != 0 {
            self.stop_edit();
            self.set_edit("");
        }
        if self.cur().page != Page::Home && !self.editing {
            let u = self.cur().url.clone();
            self.set_edit(if u == "about:blank" { "" } else { &u });
        }
        self.editing = true;
        self.sync();
        desk().focus_edit(true);
    }
    fn stop_edit(&mut self) {
        self.end_field();
        self.editing = false;
        self.hide_suggest();
    }
    fn hide_suggest(&mut self) {
        self.sugg.clear();
        self.sel = -1;
        desk().place_list(None);
    }
    fn show_suggest(&mut self) {
        let q = self.edit_text();
        self.sel = -1;
        self.sugg = suggest(&q, &self.marks, &self.history, 6);
        if self.sugg.is_empty() {
            return self.hide_suggest();
        }
        let b = self.box_rect();
        let h = self.s(ui::SUGGEST_H) * self.sugg.len() as i32 + self.s(12);
        desk().place_list(Some(rect(b.left, b.bottom + self.s(6), b.right - b.left, h)));
    }

    // ---- window ----

    /// Make what lies on the window (address box, web pages, find bar) match the state.
    fn sync(&mut self) {
        self.place_card();
        if self.minimized || self.tabs.is_empty() {
            return;
        }
        let content = self.layout().content;
        desk().place_find(self.finding.then(|| rect(content.right - self.s(376), content.top + self.s(10), self.s(360), self.s(40))));
        let (tour, field) = (self.tour.is_some(), self.field != 0);
        let home = self.cur().page == Page::Home;
        let show_edit = !self.full() && (field && self.field_box.right > 0 || !field && !tour && (home || self.editing));
        let b = if field { self.field_box } else { self.box_rect() };
        let h = self.s(20);
        let (l, r) = (b.left + self.s(if home { 48 } else { 38 }), b.right - self.s(if home { 20 } else { 44 }));
        let (l, r) = if field { (b.left + self.s(12), b.right - self.s(12)) } else { (l, r) };
        desk().place_edit(show_edit.then(|| rect(l, b.top + (b.bottom - b.top - h) / 2, (r - l).max(10), h)));
        let act = self.active;
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let on = i == act && !tour && t.page == Page::Web && t.trouble.is_none();
            if let Some(v) = &mut t.view {
                if v.shown != on {
                    v.show(on);
                }
            }
        }
        FULL.set(self.full());
        let title = if self.private { format!("{} - {NAME} (private)", self.cur().label()) } else { format!("{} - {NAME}", self.cur().label()) };
        let spin = self.tabs.iter().any(|t| t.loading);
        let dl = self.dls.iter().any(|d| d.state == DlState::Running);
        gtk::prelude::GtkWindowExt::set_title(&desk().win, &title);
        let timers: [(bool, bool, usize, u64, fn() -> Ev); 2] = [(spin, self.timers.0, TIMER_SPIN, 40, || Ev::Spin), (dl, self.timers.1, TIMER_DL, 500, || Ev::DlTick)];
        for (want, have, id, ms, ev) in timers {
            if want != have {
                desk().timer(id, want.then_some(ms), ev);
            }
        }
        self.timers = (spin, dl);
    }

    fn apply_full(&mut self) {
        let on = self.full();
        if on == self.windowed {
            return;
        }
        self.windowed = on;
        desk().set_full(on);
        desk().pages_moved();
        self.sync();
        if self.cur().page == Page::Web {
            self.focus_content();
        }
    }

    fn end_find(&mut self) {
        if std::mem::take(&mut self.finding) {
            if let Some(v) = self.view() {
                v.find_end();
            }
            desk().find_note("");
        }
    }

    // ---- events ----

    /// Returns whether anything visible changed.
    fn handle(&mut self, ev: Ev) -> bool {
        match ev {
            Ev::PageGone(id) => {
                if let Some(i) = self.index(id) {
                    self.trouble(i, Trouble::Crashed);
                }
            }
            Ev::Title(id, s) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].title = s;
                if !self.tabs[i].loading && !self.tabs[i].sorry {
                    self.record(i);
                }
            }
            Ev::Source(id, u) => {
                let Some(i) = self.index(id) else { return false };
                if u.is_empty() || u == "about:blank" && !self.tabs[i].url.is_empty() && self.tabs[i].loading {
                    return false;
                }
                let icon = self.icons.get(host_of(&u)).cloned();
                let t = &mut self.tabs[i];
                if host_of(&t.url) != host_of(&u) {
                    t.icon = icon;
                }
                t.url = u;
            }
            Ev::Loading(id) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].loading = true;
                self.tabs[i].lost = false;
                self.tabs[i].sorry = false;
            }
            Ev::Sorry(id) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].sorry = true;
            }
            Ev::Loaded(id, ok, lost) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].loading = false;
                self.tabs[i].fresh = false;
                self.tabs[i].lost = lost;
                if lost && i == self.active && self.set.dns != 0 {
                    self.say(format!("Not found by {} DNS", DNS[self.set.dns].0));
                }
                if ok {
                    self.record(i);
                    if !self.set.codecs_told && crate::ads::is_youtube(host_of(&self.tabs[i].url)) && web::no_codecs() {
                        self.set.codecs_told = true;
                        self.save_settings();
                        self.acts.push(Act::Codecs);
                    }
                }
            }
            Ev::Nav(id, b, f) => {
                let Some(i) = self.index(id) else { return false };
                (self.tabs[i].back, self.tabs[i].fwd) = (b, f);
            }
            Ev::Favicon(id, bytes) => {
                let Some(i) = self.index(id) else { return false };
                let img = Image::from_bytes(&bytes).map(Rc::new);
                let host = host_of(&self.tabs[i].url).to_string();
                if let (Some(img), false) = (&img, host.is_empty()) {
                    self.icons.insert(host.clone(), img.clone());
                    self.icon_bytes.insert(host.clone(), bytes);
                    if self.marks.iter().any(|m| host_of(&m.url) == host) {
                        self.keep_icon(&host);
                    }
                }
                self.tabs[i].icon = img;
            }
            Ev::Audio(id, on) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].audio = on;
            }
            Ev::Download(id, op) => {
                let i = op.info();
                let d = DlDone { path: op.path.display().to_string(), url: op.url.clone(), bytes: i.got, time: now(), note: String::new() };
                self.dls.insert(0, Dl { tab: id, op: Some(op), state: i.state, total: i.total, speed: 0, d });
                self.dls.truncate(200);
                self.say(format!("Downloading {}", self.dls[0].name()));
                // A link that only started a download leaves an empty tab behind: close it.
                if let Some(t) = self.index(id) {
                    self.tabs[t].loading = false;
                    if self.tabs[t].fresh && self.tabs.len() > 1 {
                        self.close(t, true);
                    }
                }
            }
            Ev::PageFull(id, on) => {
                if self.cur().id == id {
                    self.page_full = on;
                    self.apply_full();
                }
            }
            Ev::NewWindow(from, view, behind) => {
                let at = self.index(from).map_or(self.tabs.len(), |i| i + 1);
                let i = self.insert_tab(at, "about:blank");
                let blink = self.index(from).and_then(|f| self.tabs[f].blink);
                let t = &mut self.tabs[i];
                t.id = view.id();
                t.blink = blink;
                t.loading = true;
                t.fresh = true;
                desk().add_page(&view.web);
                t.view = Some(*view);
                if !behind {
                    self.activate(i);
                }
            }
            Ev::Link(from, url, how) => {
                let from = self.index(from);
                // Next to the page it came from, after the others that came from there.
                let i = self.insert_tab(from.map_or(self.tabs.len(), |i| i + 1), &url);
                self.tabs[i].blink = from.and_then(|f| self.tabs.get(if f >= i { f + 1 } else { f })).and_then(|t| t.blink);
                self.ensure_view(i);
                if how == OpenIn::Front {
                    self.activate(i);
                }
            }
            Ev::Outside(url) => self.acts.push(Act::Outside(url)),
            Ev::Permission(host, what, p) => self.acts.push(Act::Permission(host, what, p)),
            Ev::Pinch(id, d) => {
                let Some(i) = self.index(id) else { return false };
                if let Some(v) = &self.tabs[i].view {
                    self.zoom_pct = v.zoom(if d < 0.0 { 0.1 } else { -0.1 });
                    self.say(format!("Zoom {}%", self.zoom_pct));
                }
            }
            Ev::Idle(id, ok) => {
                // It may have come to the front, or started to play, in the meantime.
                let Some(i) = self.index(id).filter(|&i| ok && self.sleepable(i)) else { return false };
                let t = &mut self.tabs[i];
                t.nap = t.view.take().map(|v| v.nap());
                (t.back, t.fwd) = (false, false);
            }
            Ev::NoRules => self.filters.redo(),
            Ev::RulesReady(ok) => {
                if !ok {
                    self.filters.failed = true;
                }
                // Reading the lists took a lot for a moment.
                #[cfg(target_env = "gnu")]
                unsafe {
                    libc::malloc_trim(0);
                }
            }
            Ev::Found(id, n) => {
                if self.finding && self.cur().id == id {
                    desk().find_note(&match n {
                        _ if desk().find_text().is_empty() => String::new(),
                        0 => "Not found".into(),
                        n => format!("{n} found"),
                    });
                }
                return false;
            }
            Ev::FindText(s) => {
                if let (Some(v), true) = (self.view(), self.finding) {
                    if s.is_empty() {
                        v.find_end();
                        desk().find_note("");
                    } else {
                        v.find(&s);
                    }
                }
                return false;
            }
            Ev::FindNext(back) => {
                if let Some(v) = self.view() {
                    v.find_next(back);
                }
                return false;
            }
            Ev::FindEnd => {
                self.end_find();
                self.focus_content();
            }
            Ev::PopupBlocked => self.say("Pop-up blocked"),
            Ev::Cleared(ok) => self.say(if ok { "Cookies and site data cleared" } else { "The data could not be cleared" }),
            Ev::CloseTab(id) | Ev::CloseNow(id) if self.index(id).is_some() => {
                let i = self.index(id).unwrap_or(0);
                self.close(i, matches!(ev, Ev::CloseNow(_)));
            }
            Ev::CloseTab(_) | Ev::CloseNow(_) => return false,
            Ev::CloseOthers(id) => {
                let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).filter(|&t| t != id).collect();
                for x in ids {
                    if let Some(i) = self.index(x) {
                        self.close(i, false);
                    }
                }
            }
            Ev::Duplicate(id) => {
                let Some(i) = self.index(id) else { return false };
                let u = if self.tabs[i].page == Page::Web { self.tabs[i].url.clone() } else { "app:home".into() };
                let blink = self.tabs[i].blink;
                let n = self.insert_tab(i + 1, &u);
                self.tabs[n].blink = blink;
                self.activate(n);
            }
            Ev::Mute(id) => {
                let Some(i) = self.index(id) else { return false };
                let t = &mut self.tabs[i];
                t.muted = !t.muted;
                if let Some(v) = &t.view {
                    v.mute(t.muted);
                }
            }
            Ev::Sleep(id) => {
                if self.sleep_where(|t| t.id == id) == 0 {
                    self.say("This tab is busy, so it stays awake");
                }
            }
            Ev::ClearHistory => {
                self.history.clear();
                self.history_dirty = true;
                self.save_all();
                self.say("History cleared");
            }
            Ev::ClearData => {
                if self.version.is_empty() {
                    return false;
                }
                if self.env.is_none() {
                    self.start_engine();
                }
                self.env.iter().for_each(|e| e.clear_data());
            }
            Ev::Cmd(c) => self.command(c),
            Ev::Go(s) => {
                let u = resolve(&s, self.set.engine);
                self.open_new(&u);
            }
            Ev::Size => {
                if self.field != 0 {
                    self.stop_edit();
                }
                self.hide_suggest();
            }
            Ev::State(min) => {
                self.minimized = min;
                self.hide_suggest();
            }
            Ev::LeftFull => {
                // By a key or a button of the desktop, not by ours.
                if !self.windowed {
                    return false;
                }
                self.command(Cmd::Unfull);
            }
            Ev::Moved => {
                self.hide_suggest();
                return false;
            }
            Ev::Dpi => {
                self.dpi = desk().dpi();
                self.fonts = Fonts::new(self.dpi);
                self.walls.clear();
                self.apply_theme();
            }
            Ev::Focus => {
                return false;
            }
            Ev::Tick => return self.tick(),
            Ev::CardTime => {
                // Not while the pointer is on it.
                if self.card_hot.is_none() {
                    self.close_card();
                }
                return false;
            }
            Ev::CardMove(at) => {
                let hot = at.map(|(x, y)| self.card_at(x, y));
                if hot != self.card_hot {
                    self.card_hot = hot;
                    desk().repaint_card();
                }
                return false;
            }
            Ev::CardDown(x, y) => self.card_click(x, y),
            Ev::Spin => {
                self.spin = (self.spin + 14.0) % 360.0;
                let (l, all) = (self.layout(), self.client());
                let r = if l.strip > 0 { Rect { bottom: l.strip, ..all } } else { Rect { right: l.side, ..all } };
                desk().repaint_part(&r);
                return false;
            }
            Ev::DlTick => self.dl_tick(),
            Ev::DnsPick(n) => self.pick_dns(n),
            Ev::DnsApply => {
                let empty = self.set.dns == DNS_OWN && self.set.dns_own.is_empty();
                if self.env.is_some() && !empty && self.dns_on != self.dns_url() {
                    self.apply_dns();
                }
            }
            Ev::Import(_) if self.private => self.say("Bookmarks are read-only in a private window"),
            Ev::Import(v) => {
                let before = self.marks.len();
                for m in v {
                    if !self.marks.iter().any(|x| x.url == m.url) {
                        self.marks.push(m);
                    }
                }
                self.save_marks();
                self.say(match self.marks.len() - before {
                    0 => "You already had all of them".to_string(),
                    1 => "1 bookmark added".to_string(),
                    n => format!("{n} bookmarks added"),
                });
            }
            Ev::Keep(id) => {
                let Some(i) = self.index(id) else { return false };
                self.tabs[i].blink = Some(self.blink_end());
            }
            Ev::Theme => self.apply_theme(),
            Ev::Down(x, y, b) => self.mouse_down(x, y, b),
            Ev::Up(x, y) => self.mouse_up(x, y),
            Ev::Move(x, y, held) => return self.mouse_move(x, y, held),
            Ev::Leave => self.hover = None,
            Ev::Wheel(d) => return self.wheel(d),
            Ev::Key(k) => return self.page_key(k),
            Ev::Typed if self.field != 0 || self.tour.is_some() => return false,
            Ev::Typed => {
                self.editing = true;
                self.show_suggest();
            }
            Ev::Enter(_) if self.field != 0 => {
                self.stop_edit();
                self.sync();
                desk().focus_board();
            }
            Ev::Enter(new_tab) => {
                let t = match self.sugg.get(self.sel.max(0) as usize) {
                    Some(m) if self.sel >= 0 => m.url.clone(),
                    _ => self.edit_text(),
                };
                if t.trim().is_empty() {
                    return false;
                }
                let u = resolve(&t, self.set.engine);
                if new_tab && self.cur().page != Page::Home {
                    let blink = self.cur().blink;
                    let i = self.insert_tab(self.tabs.len(), &u);
                    self.tabs[i].blink = blink; // before its page is made, so that is private too
                    self.activate(i);
                } else {
                    self.navigate(&u);
                }
            }
            Ev::Esc => {
                if std::mem::take(&mut self.field) != 0 {
                    desk().set_cue(SEARCH_CUE); // and leave the old text as it was
                }
                if !self.sugg.is_empty() {
                    self.hide_suggest();
                } else {
                    self.set_edit("");
                    self.stop_edit();
                    self.sync();
                    self.focus_content();
                }
            }
            Ev::Arrow(d) => {
                let n = self.sugg.len() as i32;
                if n > 0 {
                    self.sel = (self.sel + 1 + d).rem_euclid(n + 1) - 1;
                }
            }
            Ev::Blur => {
                self.stop_edit();
            }
            Ev::Suggest(i) => {
                if let Some(m) = self.sugg.get(i as usize) {
                    let u = m.url.clone();
                    self.navigate(&u);
                }
            }
            Ev::QuitNow => {
                self.save_all();
                self.save_dls();
                self.acts.push(Act::Destroy);
            }
        }
        true
    }

    fn command(&mut self, c: Cmd) {
        let n = self.tabs.len();
        if self.tour.is_some() && !matches!(c, Cmd::Quit | Cmd::Full | Cmd::Unfull) {
            return;
        }
        match c {
            Cmd::NewTab => self.open_new("app:home"),
            Cmd::CloseTab => self.close(self.active, false),
            Cmd::Reopen => {
                if let Some(m) = self.closed.pop() {
                    self.open_new(&m.url);
                }
            }
            Cmd::Next => self.activate((self.active + 1) % n),
            Cmd::Prev => self.activate((self.active + n - 1) % n),
            Cmd::Nth(k) => self.activate(if k == 8 { n - 1 } else { k.min(n - 1) }),
            Cmd::Address => {
                self.user_full = false;
                self.apply_full();
                self.start_edit();
            }
            Cmd::Reload => {
                let i = self.active;
                if self.tabs[i].trouble.is_some() || self.tabs[i].page == Page::Web && self.tabs[i].view.is_none() {
                    self.tabs[i].trouble = None;
                    self.ensure_view(i);
                } else if let Some(v) = self.view() {
                    if self.cur().loading { v.stop() } else { v.reload() }
                }
            }
            Cmd::Back => self.view().into_iter().for_each(|v| v.back()),
            Cmd::Forward => self.view().into_iter().for_each(|v| v.forward()),
            Cmd::Home => {
                let u = self.home_target();
                self.navigate(&u);
            }
            Cmd::SetHome => {
                let t = self.cur();
                self.set.home_site = t.page == Page::Web && t.url.starts_with("http");
                if self.set.home_site {
                    self.set.home_url = self.cur().url.clone();
                }
                self.save_settings();
                self.say("Home opens this page now");
            }
            Cmd::Blink => self.open_blink(),
            Cmd::Reader => {
                let dark = self.dark;
                self.view().into_iter().for_each(|v| v.reader(dark));
            }
            Cmd::Memory => {
                self.section = ui::SECT_MEMORY;
                self.open_page(Page::Settings);
            }
            Cmd::Star => self.star(),
            Cmd::Open(p) => self.open_page(p),
            Cmd::Private => self.acts.push(Act::Private),
            Cmd::Rail => {
                if self.set.tabs_side {
                    self.set.rail = !self.set.rail;
                } else {
                    self.set.marks_bar = !self.set.marks_bar;
                }
                self.save_settings();
            }
            Cmd::Full => {
                self.user_full = !self.user_full;
                self.apply_full();
            }
            Cmd::Unfull => {
                if self.page_full {
                    // Let the page close its own full-screen element.
                    if let Some(v) = self.view() {
                        v.exit_full();
                    }
                }
                self.user_full = false;
                self.page_full = false;
                self.apply_full();
            }
            Cmd::Find => {
                if self.view().is_some() {
                    self.finding = true;
                    self.sync();
                    desk().focus_find();
                    post(Ev::FindText(desk().find_text()));
                }
            }
            Cmd::Print => {
                if self.view().is_some() {
                    self.acts.push(Act::Print);
                }
            }
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomReset => {
                let step = match c {
                    Cmd::ZoomIn => 0.1,
                    Cmd::ZoomOut => -0.1,
                    _ => 0.0,
                };
                if let Some(v) = self.view() {
                    self.zoom_pct = v.zoom(step);
                    self.say(format!("Zoom {}%", self.zoom_pct));
                }
            }
            Cmd::SleepOthers => {
                let n = self.sleep_where(|_| true);
                self.say(match n {
                    0 => "No other tabs to put to sleep".to_string(),
                    1 => "1 tab goes to sleep".to_string(),
                    n => format!("{n} tabs go to sleep"),
                });
            }
            Cmd::Quit => {
                if self.dls.iter().any(|d| d.state == DlState::Running) {
                    self.acts.push(Act::AskQuit);
                } else {
                    self.save_all();
                    self.save_dls();
                    self.acts.push(Act::Destroy);
                }
            }
        }
    }

    fn look_for_rules(&mut self) {
        // The first-time tour comes before anything is loaded from the web.
        if !self.private && self.tour.is_none() && self.set.toured && (self.set.block || self.set.youtube) {
            self.filters.refresh(false);
        }
    }

    /// Every five seconds: put idle tabs to sleep, measure memory, save what changed.
    fn tick(&mut self) -> bool {
        let limit = Duration::from_secs(self.set.sleep_min * 60);
        let mut slept = !limit.is_zero() && self.sleep_where(|t| t.seen.elapsed() > limit) > 0;
        let mem = web::memory();
        if self.set.mem_limit > 0 && mem.0 + mem.1 > self.set.mem_limit {
            // One at a time, the one that was left alone the longest, and never one that was open a moment ago.
            let old = self.tabs.iter().enumerate().filter(|(i, t)| self.sleepable(*i) && t.seen.elapsed() > Duration::from_secs(60)).min_by_key(|(_, t)| t.seen).map(|(_, t)| t.id);
            slept |= old.is_some_and(|id| self.sleep_where(|t| t.id == id) > 0);
        }
        let now = Instant::now();
        let over: Vec<u64> = self.tabs.iter().filter(|t| t.blink.is_some_and(|b| b <= now)).map(|t| t.id).collect();
        for id in over {
            // One that is still downloading stays until that is done.
            if let Some(i) = self.index(id).filter(|_| !self.dls.iter().any(|d| d.tab == id && d.state == DlState::Running)) {
                self.close(i, true);
                self.sync();
                self.say("A Blink tab closed itself");
                slept = true;
            }
        }
        self.look_for_rules();
        let busy = self.filters.busy();
        if let Some(new) = self.filters.poll() {
            self.tabs.iter().filter_map(|t| t.view.as_ref()).for_each(|v| v.rules());
            if self.env.is_some() {
                web::new_rules(new);
            }
        }
        slept |= busy != self.filters.busy();
        self.save_all();
        let gone = self.toast.as_ref().is_some_and(|t| t.1.elapsed() > Duration::from_secs(4));
        if gone {
            self.toast = None;
        }
        if self.minimized {
            return false;
        }
        if let Some(v) = self.view() {
            self.zoom_pct = v.zoom_now();
        }
        let min = ui::local_time(None).minute;
        let same = mem == self.mem && min == self.minute;
        self.mem = mem;
        self.minute = min;
        slept || gone || !same || self.tabs.iter().any(|t| t.blink.is_some())
    }

    fn dl_tick(&mut self) {
        let (mut ended, mut done) = (vec![], vec![]);
        for d in &mut self.dls {
            let Some(op) = d.op.as_ref().filter(|_| matches!(d.state, DlState::Running | DlState::Paused)) else { continue };
            let i = op.info();
            // Smooth the speed so the number does not jump around.
            d.speed = (d.speed * 3 + i.got.saturating_sub(d.d.bytes) * 2) / 4;
            d.d.bytes = i.got;
            d.total = i.total.max(d.total);
            if i.state != d.state {
                d.state = i.state;
                match i.state {
                    DlState::Done => done.push(d.d.path.clone()),
                    DlState::Failed(why) => {
                        d.d.note = why.into();
                        ended.push(format!("{}: {why}", d.name()));
                    }
                    _ => {}
                }
                if matches!(i.state, DlState::Done | DlState::Failed(_)) {
                    d.op = None;
                }
            }
        }
        if !ended.is_empty() || !done.is_empty() {
            self.save_dls();
        }
        if let Some(m) = ended.pop() {
            self.say(m);
        }
        if !done.is_empty() {
            self.toast = None; // the one that said it was downloading
            self.ended.extend(done);
            self.show_card();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts() {
        assert_eq!(map_key(key::t, true, false, false), Some(Cmd::NewTab));
        assert_eq!(map_key(key::t, true, true, false), Some(Cmd::Reopen));
        assert_eq!(map_key(key::_9, true, false, false), Some(Cmd::Nth(8)));
        assert_eq!(map_key(key::t, false, false, false), None);
        assert_eq!(map_key(key::F, true, false, false), Some(Cmd::Find));
        assert_eq!(map_key(key::plus, true, true, false), Some(Cmd::ZoomIn));
        assert_eq!(map_key(key::c, true, false, false), None); // the page's own
    }

    #[test]
    fn page_names_round_trip() {
        for (p, url, _) in Page::NAMES {
            assert!(Page::from_url(url) == Some(p));
        }
        assert!(Page::from_url("https://a.b").is_none());
    }
}
