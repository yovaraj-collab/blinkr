//! The web engine: the WebKitGTK library that Linux desktops share. It is opened when the first site is, so the app starts
//! without it and can say how to get it when it is missing.
//! Engine callbacks never touch app state. They only `post` an event for the main loop.
use crate::ads;
use crate::app::{post, Ev, OpenIn};
use crate::net;
use crate::parts::{self, Fetch, Wanted};
use crate::store::host_of;
use gtk::glib::translate::*;
use gtk::glib::{self, ffi::gpointer, gobject_ffi, Object, Type, Value};
use gtk::prelude::*;
use gtk::{gdk, gio};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};

thread_local! {
    pub static BLOCKING: Cell<bool> = const { Cell::new(true) };
    /// Take ads out of YouTube.
    pub static YOUTUBE: Cell<bool> = const { Cell::new(true) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// Every open page, so that what happens to a page can be told to its tab.
    static VIEWS: RefCell<Vec<(usize, u64)>> = const { RefCell::new(Vec::new()) };
    static SHIELD: RefCell<Shield> = const { RefCell::new(Shield { store: None, on: None, users: Vec::new() }) };
}

/// A number for a tab, never used twice.
pub fn new_id() -> u64 {
    NEXT.replace(NEXT.get() + 1)
}

// ---- the library ----

const LIBRARY: &CStr = c"libwebkit2gtk-4.1.so.0";

fn library() -> *mut c_void {
    static LIB: OnceLock<usize> = OnceLock::new();
    if let Some(l) = LIB.get() {
        return *l as _;
    }
    let l = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
    if !l.is_null() {
        let _ = LIB.set(l as usize);
    }
    l
}

fn symbol(name: &CStr) -> usize {
    let lib = library();
    if lib.is_null() { 0 } else { unsafe { libc::dlsym(lib, name.as_ptr()) as usize } }
}

/// Call a function of the library: `wk!(name(value => type, ...) -> type)`. `version` made sure that they are all there.
macro_rules! wk {
    ($name:ident ( $($v:expr => $t:ty),* $(,)? ) $(-> $r:ty)?) => {{
        static AT: OnceLock<usize> = OnceLock::new();
        let at = *AT.get_or_init(|| symbol(unsafe { CStr::from_bytes_with_nul_unchecked(concat!(stringify!($name), "\0").as_bytes()) }));
        assert!(at != 0, concat!(stringify!($name), " is missing"));
        let f: unsafe extern "C" fn($($t),*) $(-> $r)? = unsafe { std::mem::transmute(at) };
        unsafe { f($($v),*) }
    }};
}

type Ptr = *mut c_void;

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}
fn raw(o: &impl IsA<Object>) -> Ptr {
    o.as_ref().as_ptr() as Ptr
}
/// Take over an object that was made for us.
fn own(p: Ptr) -> Object {
    unsafe { from_glib_full(p as *mut gobject_ffi::GObject) }
}
fn kind(name: &CStr) -> Type {
    let f = symbol(name);
    let f: unsafe extern "C" fn() -> glib::ffi::GType = unsafe { std::mem::transmute(f) };
    unsafe { from_glib(f()) }
}
/// The object in a signal's argument, if there is one.
fn object(v: &Value) -> Option<Object> {
    v.get::<Option<Object>>().ok().flatten()
}

/// A callback for one of the library's slow jobs.
fn when_done(f: impl FnOnce(Ptr, *mut gio::ffi::GAsyncResult) + 'static) -> (gio::ffi::GAsyncReadyCallback, gpointer) {
    type Job = Box<dyn FnOnce(Ptr, *mut gio::ffi::GAsyncResult)>;
    unsafe extern "C" fn run(from: *mut gobject_ffi::GObject, r: *mut gio::ffi::GAsyncResult, job: gpointer) {
        (unsafe { Box::from_raw(job as *mut Job) })(from as Ptr, r)
    }
    let job: Box<Job> = Box::new(Box::new(f));
    (Some(run), Box::into_raw(job) as gpointer)
}

/// Version of the installed engine. Empty when there is none, or when it is too old to be used.
pub fn version() -> String {
    // The youngest function this file needs is from 2.40, of March 2023.
    if symbol(c"webkit_user_content_manager_register_script_message_handler_with_reply") == 0 || symbol(c"webkit_web_view_evaluate_javascript") == 0 {
        return String::new();
    }
    let n = [wk!(webkit_get_major_version() -> u32), wk!(webkit_get_minor_version() -> u32), wk!(webkit_get_micro_version() -> u32)];
    format!("{}.{}.{}", n[0], n[1], n[2])
}

#[derive(Clone, Copy)]
enum Family { Debian, Fedora, Arch, Suse, Void, Alpine }

/// What kind of Linux this is, for the commands that install something.
fn family() -> Option<Family> {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    // Its own name first, then the ones it is made from.
    let of = |key: &str| os.lines().filter_map(|l| l.strip_prefix(key)).flat_map(|v| v.trim_matches('"').split(' ')).map(String::from).collect::<Vec<_>>();
    of("ID=").into_iter().chain(of("ID_LIKE=")).find_map(|i| {
        Some(match i.as_str() {
            "debian" | "ubuntu" => Family::Debian,
            "fedora" | "rhel" => Family::Fedora,
            "arch" => Family::Arch,
            "suse" | "opensuse" => Family::Suse,
            "void" => Family::Void,
            "alpine" => Family::Alpine,
            _ => return None,
        })
    })
}

/// The command that installs the engine on this Linux, if we know it.
pub fn install_command() -> Option<&'static str> {
    Some(match family()? {
        Family::Debian => "sudo apt install libwebkit2gtk-4.1-0 gstreamer1.0-plugins-bad gstreamer1.0-libav",
        Family::Fedora => "sudo dnf install webkit2gtk4.1",
        Family::Arch => "sudo pacman -S webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav",
        Family::Suse => "sudo zypper install libwebkit2gtk-4_1-0 gstreamer-plugins-bad gstreamer-plugins-libav",
        Family::Void => "sudo xbps-install libwebkit2gtk41 gst-plugins-bad1 gst-libav",
        Family::Alpine => "sudo apk add webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav",
    })
}

/// Whether the parts for the usual kinds of video are missing. Ubuntu, for one, does not install them by itself, and YouTube
/// then says that the browser cannot play the video.
pub fn no_codecs() -> bool {
    let mut at: libc::Dl_info = unsafe { std::mem::zeroed() };
    let one = symbol(c"webkit_get_major_version");
    if one == 0 || unsafe { libc::dladdr(one as _, &mut at) } == 0 || at.dli_fname.is_null() {
        return false;
    }
    let lib = PathBuf::from(text(at.dli_fname));
    let Some(dir) = lib.parent().map(|d| d.join("gstreamer-1.0")).filter(|d| d.is_dir()) else { return false };
    let any = |names: &[&str]| names.iter().any(|n| dir.join(format!("libgst{n}.so")).exists());
    !any(&["opusparse"]) || !any(&["videoparsersbad"]) || !any(&["libav", "openh264", "va", "nvcodec"])
}
/// The command that brings them.
pub fn codecs_command() -> &'static str {
    match family() {
        Some(Family::Debian) => "sudo apt install gstreamer1.0-plugins-bad gstreamer1.0-libav",
        Some(Family::Fedora) => "sudo dnf install gstreamer1-plugins-bad-free gstreamer1-plugin-openh264",
        Some(Family::Arch) => "sudo pacman -S gst-plugins-good gst-plugins-bad gst-libav",
        Some(Family::Suse) => "sudo zypper install gstreamer-plugins-bad gstreamer-plugins-libav",
        Some(Family::Void) => "sudo xbps-install gst-plugins-bad1 gst-libav",
        Some(Family::Alpine) => "sudo apk add gst-plugins-good gst-plugins-bad gst-libav",
        None => "",
    }
}

// ---- the engine ----

/// The engine with its cookies and files, shared by all tabs.
pub struct Env {
    main: Object,
    /// Used by Blink tabs. It forgets everything when the last of them closes.
    blink: RefCell<Weak<Object>>,
    settings: Object,
    /// Each web page runs locked away from the rest of the computer.
    pub walled: bool,
    door: Cell<u16>,
}

/// Whether this computer lets us lock web pages away. Some distributions do not.
pub fn can_wall() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(|| {
        let quiet = |c: &mut std::process::Command| {
            c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
        };
        quiet(std::process::Command::new("xdg-dbus-proxy").arg("--version"))
            && quiet(std::process::Command::new("bwrap").args(["--unshare-all", "--ro-bind", "/", "/", "--proc", "/proc", "--dev", "/dev", "true"]))
    })
}

fn set_proxy(context: &Object, port: u16) {
    let data = wk!(webkit_web_context_get_website_data_manager(raw(context) => Ptr) -> Ptr);
    if port == 0 {
        return wk!(webkit_website_data_manager_set_network_proxy_settings(data => Ptr, 0 => c_int, std::ptr::null_mut() => Ptr));
    }
    let at = c(&format!("http://127.0.0.1:{port}"));
    let local = [c"localhost".as_ptr(), c"127.0.0.0/8".as_ptr(), c"::1".as_ptr(), std::ptr::null()];
    let p = wk!(webkit_network_proxy_settings_new(at.as_ptr() => *const c_char, local.as_ptr() => *const *const c_char) -> Ptr);
    wk!(webkit_website_data_manager_set_network_proxy_settings(data => Ptr, 2 => c_int, p => Ptr));
    wk!(webkit_network_proxy_settings_free(p => Ptr));
}

/// A home for pages that tidy up in time: past these limits a page drops what it can fetch or make again.
fn with_limits(data: &Object) -> Object {
    let calm = wk!(webkit_memory_pressure_settings_new() -> Ptr);
    wk!(webkit_memory_pressure_settings_set_memory_limit(calm => Ptr, 1200 => u32));
    wk!(webkit_memory_pressure_settings_set_conservative_threshold(calm => Ptr, 0.3 => f64));
    wk!(webkit_memory_pressure_settings_set_strict_threshold(calm => Ptr, 0.6 => f64));
    wk!(webkit_memory_pressure_settings_set_poll_interval(calm => Ptr, 10.0 => f64));
    let mut limits = glib::Value::from_type(kind(c"webkit_memory_pressure_settings_get_type"));
    unsafe { gobject_ffi::g_value_set_boxed(limits.to_glib_none_mut().0, calm) };
    let context = Object::builder_with_type(kind(c"webkit_web_context_get_type")).property("website-data-manager", data).property("memory-pressure-settings", limits).build();
    wk!(webkit_memory_pressure_settings_free(calm => Ptr));
    // Not the setting for the most speed, which keeps the engine's processes of pages that were left, each with its memory.
    wk!(webkit_web_context_set_cache_model(raw(&context) => Ptr, 2 => c_int));
    context
}
fn nothing_kept() -> Object {
    with_limits(&own(wk!(webkit_website_data_manager_new_ephemeral() -> Ptr)))
}

impl Env {
    /// `engine` is where cookies, cache and site data go. None: nothing is kept.
    pub fn new(engine: Option<&Path>) -> Self {
        let main = match engine {
            None => nothing_kept(),
            Some(dir) => {
                let _ = std::fs::create_dir_all(dir);
                let at = |s: &str| dir.join(s).display().to_string();
                let data = Object::builder_with_type(kind(c"webkit_website_data_manager_get_type"))
                    .property("base-data-directory", at("Data")).property("base-cache-directory", at("Cache")).build();
                let context = with_limits(&data);
                let cookies = wk!(webkit_website_data_manager_get_cookie_manager(raw(&data) => Ptr) -> Ptr);
                wk!(webkit_cookie_manager_set_persistent_storage(cookies => Ptr, c(&at("cookies.sqlite")).as_ptr() => *const c_char, 1 => c_int));
                wk!(webkit_web_context_set_favicon_database_directory(raw(&context) => Ptr, c(&at("Icons")).as_ptr() => *const c_char));
                context
            }
        };
        let settings = own(wk!(webkit_settings_new() -> Ptr));
        // A look-up ahead of time would go around the chosen DNS.
        // Without the page cache a page that was left gives its memory back at once. Going back loads it again from the disk.
        for (name, on) in [("enable-developer-extras", true), ("enable-page-cache", false), ("enable-dns-prefetching", false), ("enable-back-forward-navigation-gestures", true), ("javascript-can-open-windows-automatically", true)] {
            if settings.has_property(name, None) {
                settings.set_property(name, on);
            }
        }
        let e = Self { main, blink: Default::default(), settings, walled: can_wall(), door: Cell::new(0) };
        e.prepare(&e.main);
        e
    }

    fn prepare(&self, context: &Object) {
        wk!(webkit_web_context_set_sandbox_enabled(raw(context) => Ptr, self.walled as c_int => c_int));
        set_proxy(context, self.door.get());
        if self.main != *context {
            wk!(webkit_web_context_set_favicon_database_directory(raw(context) => Ptr, std::ptr::null() => *const c_char));
        }
        context.connect_local("download-started", false, |v| {
            if let Some(d) = object(&v[1]) {
                download(d);
            }
            None
        });
    }

    /// Look addresses up with this service, or with the computer's own DNS when it is empty.
    /// False when the choice cannot be followed: a proxy looks them up instead, or our own could not start.
    pub fn use_dns(&self, url: &str) -> bool {
        net::use_dns(url);
        let port = if url.is_empty() || behind_proxy() { Ok(0) } else { net::proxy_port() };
        self.door.set(*port.as_ref().unwrap_or(&0));
        set_proxy(&self.main, self.door.get());
        if let Some(b) = self.blink.borrow().upgrade() {
            set_proxy(&b, self.door.get());
        }
        port.is_ok()
    }

    fn context(&self, blink: bool) -> Rc<Object> {
        if !blink {
            return Rc::new(self.main.clone());
        }
        if let Some(b) = self.blink.borrow().upgrade() {
            return b;
        }
        let new = Rc::new(nothing_kept());
        self.prepare(&new);
        *self.blink.borrow_mut() = Rc::downgrade(&new);
        new
    }

    /// Forget cookies, cache and what sites have stored.
    pub fn clear_data(&self) {
        let data = wk!(webkit_web_context_get_website_data_manager(raw(&self.main) => Ptr) -> Ptr);
        let (f, job) = when_done(|data, r| {
            let mut e = std::ptr::null_mut();
            let ok = wk!(webkit_website_data_manager_clear_finish(data => Ptr, r => *mut gio::ffi::GAsyncResult, &mut e => *mut *mut glib::ffi::GError) -> c_int);
            post(Ev::Cleared(ok != 0));
        });
        let all = (1u32 << 13) - 1;
        wk!(webkit_website_data_manager_clear(data => Ptr, all => u32, 0i64 => i64, std::ptr::null_mut() => Ptr, f => gio::ffi::GAsyncReadyCallback, job => gpointer));
    }
}

/// This computer reaches the web through a proxy, and that looks the addresses up.
pub fn behind_proxy() -> bool {
    net::system_proxy("https://www.example.com/").is_some()
}

// ---- what may be loaded ----

/// The filter rules inside the web engine, and the pages that use them.
struct Shield {
    store: Option<Object>,
    /// The engine's own handle for the rules. It lives as long as the app.
    on: Option<Ptr>,
    /// Each page's list of scripts and rules, and whether the rules are switched on for it.
    users: Vec<(glib::WeakRef<Object>, Rc<Cell<bool>>)>,
}

const RULES: &CStr = c"rules";
const FIRST: &CStr = c"first";

fn shield_store() -> Ptr {
    SHIELD.with_borrow(|s| s.store.as_ref().map_or(std::ptr::null_mut(), |s| raw(s)))
}

fn shield_ready(rules: Ptr) {
    SHIELD.with_borrow_mut(|s| {
        let old = s.on.replace(rules);
        s.users.retain(|u| u.0.upgrade().is_some());
        for (u, on) in &s.users {
            if let (Some(u), true) = (u.upgrade(), on.get()) {
                wk!(webkit_user_content_manager_remove_all_filters(raw(&u) => Ptr));
                wk!(webkit_user_content_manager_add_filter(raw(&u) => Ptr, rules => Ptr));
            }
        }
        if let Some(old) = old {
            wk!(webkit_user_content_filter_unref(old => Ptr));
        }
    });
}

fn save_rules(name: &'static CStr, json: Vec<u8>, done: impl FnOnce(bool) + 'static) {
    let bytes = glib::Bytes::from_owned(json);
    let (f, job) = when_done(move |store, r| {
        let new = wk!(webkit_user_content_filter_store_save_finish(store => Ptr, r => *mut gio::ffi::GAsyncResult, std::ptr::null_mut() => Ptr) -> Ptr);
        if !new.is_null() {
            shield_ready(new);
        }
        done(!new.is_null());
    });
    let b: *mut glib::ffi::GBytes = bytes.to_glib_none().0;
    wk!(webkit_user_content_filter_store_save(shield_store() => Ptr, name.as_ptr() => *const c_char, b => *mut glib::ffi::GBytes, std::ptr::null_mut() => Ptr, f => gio::ffi::GAsyncReadyCallback, job => gpointer));
}

/// Use the rules from last time. When there are none, `Ev::NoRules` follows and a short list does the job until then.
pub fn open_rules(dir: &Path, keep: bool) {
    let _ = std::fs::create_dir_all(dir);
    let store = own(wk!(webkit_user_content_filter_store_new(c(&dir.display().to_string()).as_ptr() => *const c_char) -> Ptr));
    SHIELD.with_borrow_mut(|s| s.store = Some(store));
    let (f, job) = when_done(move |store, r| {
        let old = wk!(webkit_user_content_filter_store_load_finish(store => Ptr, r => *mut gio::ffi::GAsyncResult, std::ptr::null_mut() => Ptr) -> Ptr);
        if !old.is_null() {
            return shield_ready(old);
        }
        save_rules(FIRST, ads::first_rules(), |_| {});
        if keep {
            post(Ev::NoRules);
        }
    });
    wk!(webkit_user_content_filter_store_load(shield_store() => Ptr, RULES.as_ptr() => *const c_char, std::ptr::null_mut() => Ptr, f => gio::ffi::GAsyncReadyCallback, job => gpointer));
}

/// Give the engine new rules. It needs some seconds to get them ready, and uses the old ones until then.
pub fn new_rules(json: Vec<u8>) {
    if !shield_store().is_null() {
        save_rules(RULES, json, |ok| post(Ev::RulesReady(ok)));
    }
}

// ---- pages ----

/// Look of the engine: dark or light, and the colour behind unpainted pages.
#[derive(Clone, Copy)]
pub struct Look { pub dark: bool, pub paper: u32 }

pub struct View {
    pub web: gtk::Widget,
    parts: Rc<Inner>,
    pub shown: bool,
    /// Kept so that the memory of the Blink tabs ends with the last of them.
    _context: Rc<Object>,
}

/// What the engine's callbacks of one page need.
struct Inner {
    id: u64,
    scripts: Object,
    /// Sites whose script this page has.
    sites: RefCell<Vec<String>>,
    /// The filter rules are switched on.
    guarded: Rc<Cell<bool>>,
    /// A page has started to draw, so the colour behind it is white again, as pages expect.
    used: Cell<bool>,
    /// Our own page about a failure is there instead of the site. True: there is no such site.
    sorry: Cell<Sorry>,
    /// What the menu of the page was last opened on. Opening it in a new tab is not a pop-up of the page.
    chosen: RefCell<Vec<String>>,
    /// The last load ended early.
    failed: Cell<bool>,
    context: Weak<Object>,
}

// The engine's numbers for these lines of its menu.
const LINK_IN_WINDOW: c_int = 2;
const IMAGE_IN_WINDOW: c_int = 5;
const FRAME_IN_WINDOW: c_int = 9;

#[derive(Clone, Copy, PartialEq)]
enum Sorry { No, Coming(bool), Here(bool) }

/// What a tab that was put to sleep needs to come back: where it was, and the pages before it.
pub struct Nap(Ptr);

impl Drop for Nap {
    fn drop(&mut self) {
        wk!(webkit_web_view_session_state_unref(self.0 => Ptr));
    }
}

fn paper(web: &gtk::Widget, rgb: u32) {
    let n = |s: u32| (rgb >> s & 255) as f64 / 255.0;
    let k = gdk::RGBA::new(n(16), n(8), n(0), 1.0);
    let k: *const gdk::ffi::GdkRGBA = k.to_glib_none().0;
    wk!(webkit_web_view_set_background_color(raw(web) => Ptr, k => *const gdk::ffi::GdkRGBA));
}

fn uri_of(web: Ptr) -> String {
    text(wk!(webkit_web_view_get_uri(web => Ptr) -> *const c_char))
}

impl Inner {
    fn add_script(&self, js: &str) {
        if js.is_empty() {
            return;
        }
        // In every frame, before the page's own scripts.
        let s = wk!(webkit_user_script_new(c(js).as_ptr() => *const c_char, 0 => c_int, 0 => c_int, std::ptr::null_mut() => Ptr, std::ptr::null_mut() => Ptr) -> Ptr);
        wk!(webkit_user_content_manager_add_script(raw(&self.scripts) => Ptr, s => Ptr));
        wk!(webkit_user_script_unref(s => Ptr));
    }
    /// Start again with the scripts as the rules and switches are now.
    fn rules(&self) {
        wk!(webkit_user_content_manager_remove_all_scripts(raw(&self.scripts) => Ptr));
        self.sites.borrow_mut().clear();
        if YOUTUBE.get() {
            self.add_script(&ads::youtube_script());
        }
    }
    /// A page or frame is about to open: have the script for its site ready.
    fn site_rules(&self, url: &str) {
        let host = host_of(url).to_ascii_lowercase();
        if !BLOCKING.get() || !url.starts_with("http") || ads::is_youtube(&host) || self.sites.borrow().contains(&host) {
            return;
        }
        if self.sites.borrow().len() > 40 {
            self.rules();
        }
        self.add_script(&ads::site_script(&host));
        self.sites.borrow_mut().push(host);
    }
    /// The filter rules follow the switches. YouTube has one of its own.
    fn guard(&self, url: &str) {
        let on = if ads::is_youtube(host_of(url)) { YOUTUBE.get() } else { BLOCKING.get() };
        if self.guarded.replace(on) == on {
            return;
        }
        SHIELD.with_borrow(|s| match s.on {
            Some(rules) if on => wk!(webkit_user_content_manager_add_filter(raw(&self.scripts) => Ptr, rules => Ptr)),
            _ => wk!(webkit_user_content_manager_remove_all_filters(raw(&self.scripts) => Ptr)),
        });
    }
}

impl View {
    /// A new page, or with `opener` one that belongs to the page that asked for it.
    pub fn new(env: &Env, blink: bool, look: Look, id: u64) -> Self {
        Self::make(env.context(blink), Some(&env.settings), None, look, id)
    }

    fn make(context: Rc<Object>, settings: Option<&Object>, opener: Option<&Object>, look: Look, id: u64) -> Self {
        let scripts = own(wk!(webkit_user_content_manager_new() -> Ptr));
        let b = Object::builder_with_type(kind(c"webkit_web_view_get_type")).property("user-content-manager", &scripts);
        let b = match opener {
            Some(o) => b.property("related-view", o),
            None => b.property("web-context", &*context),
        };
        let web = b.build().downcast::<gtk::Widget>().expect("a web view is a widget");
        if let Some(s) = settings {
            web.set_property("settings", s);
        }
        let guarded = Rc::new(Cell::new(false));
        SHIELD.with_borrow_mut(|s| s.users.push((scripts.downgrade(), guarded.clone())));
        let parts = Rc::new(Inner { id, scripts, sites: Default::default(), guarded, used: Cell::new(false), sorry: Cell::new(Sorry::No), failed: Cell::new(false), chosen: Default::default(), context: Rc::downgrade(&context) });
        VIEWS.with_borrow_mut(|v| v.push((web.as_ptr() as usize, id)));
        paper(&web, look.paper);
        let v = Self { web, parts, shown: false, _context: context };
        v.hook(look);
        v.parts.rules();
        v.parts.guard("");
        v
    }

    fn on(&self, signal: &str, f: impl Fn(&Object, &[Value]) -> Option<Value> + 'static) {
        self.web.connect_local(signal, false, move |v| f(&object(&v[0])?, v));
    }

    fn hook(&self, look: Look) {
        let id = self.parts.id;
        self.on("notify::title", move |w, _| {
            post(Ev::Title(id, w.property::<Option<String>>("title").unwrap_or_default()));
            None
        });
        self.on("notify::uri", move |w, _| {
            post(Ev::Source(id, uri_of(raw(w))));
            None
        });
        self.on("notify::is-playing-audio", move |w, _| {
            post(Ev::Audio(id, w.property("is-playing-audio")));
            None
        });
        self.on("notify::favicon", move |w, _| {
            let s = wk!(webkit_web_view_get_favicon(raw(w) => Ptr) -> *mut gtk::cairo::ffi::cairo_surface_t);
            let mut png = vec![];
            if !s.is_null() {
                if let Ok(s) = gtk::cairo::ImageSurface::try_from(unsafe { gtk::cairo::Surface::from_raw_none(s) }) {
                    let _ = s.write_to_png(&mut png);
                }
            }
            post(Ev::Favicon(id, png));
            None
        });
        let me = self.parts.clone();
        self.on("load-changed", move |w, v| {
            let url = uri_of(raw(w));
            let step = unsafe { gobject_ffi::g_value_get_enum(v[1].to_glib_none().0) };
            match step {
                0 => {
                    post(Ev::Loading(id));
                    me.failed.set(false);
                    me.sorry.set(match me.sorry.get() {
                        Sorry::Coming(gone) => {
                            post(Ev::Sorry(id));
                            Sorry::Here(gone)
                        }
                        _ => Sorry::No,
                    });
                }
                2 => {
                    if !me.used.replace(true) {
                        if let Some(w) = w.downcast_ref::<gtk::Widget>() {
                            paper(w, 0xffffff);
                        }
                    }
                }
                3 => post(match me.sorry.get() {
                    Sorry::No => Ev::Loaded(id, !me.failed.get(), false),
                    Sorry::Coming(gone) | Sorry::Here(gone) => Ev::Loaded(id, false, gone),
                }),
                _ => {}
            }
            if step < 3 {
                me.guard(&url);
            }
            let can = |p: c_int| p != 0;
            post(Ev::Nav(id, can(wk!(webkit_web_view_can_go_back(raw(w) => Ptr) -> c_int)), can(wk!(webkit_web_view_can_go_forward(raw(w) => Ptr) -> c_int))));
            None
        });
        let me = self.parts.clone();
        self.on("load-failed", move |w, v| {
            let url = v[2].get::<String>().unwrap_or_default();
            let e = v[3].get::<glib::Error>().ok();
            let code = e.as_ref().map_or(0, |e| unsafe { (*e.as_ptr()).code });
            let domain = e.as_ref().map_or("", |e| e.domain().as_str());
            // Stopped by a click on another link, or handed over to a download: the page that is open stays.
            if domain == "WebKitNetworkError" && code == 302 || domain == "WebKitPolicyError" && code == 102 || domain == "WebKitMediaError" {
                me.failed.set(true);
                post(Ev::Loaded(id, false, false));
                return Some(true.to_value());
            }
            let gone = net::gone(host_of(&url)) || domain == "g-resolver-error-quark";
            me.sorry.set(Sorry::Coming(gone));
            sorry(raw(w), &url, gone, e.as_ref().map_or("", |e| e.message()), look);
            post(Ev::Loaded(id, false, gone));
            Some(true.to_value())
        });
        let me = self.parts.clone();
        self.on("load-failed-with-tls-errors", move |w, v| {
            let url = v[1].get::<String>().unwrap_or_default();
            me.sorry.set(Sorry::Coming(false));
            sorry(raw(w), &url, false, "TLS", look);
            post(Ev::Loaded(id, false, false));
            Some(true.to_value())
        });
        self.on("close", move |_, _| {
            post(Ev::CloseTab(id));
            None
        });
        for (signal, on) in [("enter-fullscreen", true), ("leave-fullscreen", false)] {
            self.on(signal, move |_, _| {
                post(Ev::PageFull(id, on));
                Some(false.to_value())
            });
        }
        self.on("web-process-terminated", move |_, _| {
            post(Ev::PageGone(id));
            None
        });
        let me = self.parts.clone();
        self.on("create", move |w, v| {
            let action = unsafe { gobject_ffi::g_value_get_boxed(v[1].to_glib_none().0) };
            let ask = wk!(webkit_navigation_action_get_request(action => Ptr) -> Ptr);
            let url = text(wk!(webkit_uri_request_get_uri(ask => Ptr) -> *const c_char));
            let chosen = me.chosen.take().contains(&url);
            if !chosen && wk!(webkit_navigation_action_is_user_gesture(action => Ptr) -> c_int) == 0 {
                post(Ev::PopupBlocked);
                return Some(None::<gtk::Widget>.to_value());
            }
            let behind = wk!(webkit_navigation_action_get_modifiers(action => Ptr) -> u32) & gdk::ModifierType::CONTROL_MASK.bits() != 0;
            let context = me.context.upgrade()?;
            // The page keeps its link to the opener, which "Sign in with ..." windows rely on.
            let settings = own_ref(wk!(webkit_web_view_get_settings(raw(w) => Ptr) -> Ptr));
            let new = View::make(context, Some(&settings), Some(w), look, new_id());
            let web = new.web.clone();
            post(Ev::NewWindow(id, Box::new(new), behind));
            Some(Some(web).to_value())
        });
        let me = self.parts.clone();
        self.on("decide-policy", move |w, v| {
            let decision = object(&v[1])?;
            let kind = unsafe { gobject_ffi::g_value_get_enum(v[2].to_glib_none().0) };
            if let Some(url) = no_way(&decision, kind) {
                wk!(webkit_policy_decision_ignore(raw(&decision) => Ptr));
                if !url.is_empty() {
                    let (w, me) = (w.clone(), me.clone());
                    glib::idle_add_local_once(move || {
                        let gone = net::gone(host_of(&url));
                        me.sorry.set(Sorry::Coming(gone));
                        sorry(raw(&w), &url, gone, "", look);
                    });
                }
                return Some(true.to_value());
            }
            Some(me.decide(&decision, kind).to_value())
        });
        let me = self.parts.clone();
        self.on("context-menu", move |_, v| {
            // GTK 3's version of the engine puts the event in between.
            let on = object(&v[3])?;
            let on = [wk!(webkit_hit_test_result_get_link_uri(raw(&on) => Ptr) -> *const c_char), wk!(webkit_hit_test_result_get_image_uri(raw(&on) => Ptr) -> *const c_char)];
            *me.chosen.borrow_mut() = on.into_iter().map(text).filter(|u| !u.is_empty()).collect();
            // The engine's words for these say "Window", and here they open tabs.
            let list = object(&v[1])?;
            let list = raw(&list);
            for i in 0..wk!(webkit_context_menu_get_n_items(list => Ptr) -> u32) {
                let old = wk!(webkit_context_menu_get_item_at_position(list => Ptr, i => u32) -> Ptr);
                let what = wk!(webkit_context_menu_item_get_stock_action(old => Ptr) -> c_int);
                let name = match what {
                    LINK_IN_WINDOW => c"Open Link in New Tab",
                    IMAGE_IN_WINDOW => c"Open Image in New Tab",
                    FRAME_IN_WINDOW => c"Open Frame in New Tab",
                    _ => continue,
                };
                let new = wk!(webkit_context_menu_item_new_from_stock_action_with_label(what => c_int, name.as_ptr() => *const c_char) -> Ptr);
                wk!(webkit_context_menu_insert(list => Ptr, new => Ptr, i as c_int => c_int));
                wk!(webkit_context_menu_remove(list => Ptr, old => Ptr));
            }
            Some(false.to_value())
        });
        self.on("permission-request", move |w, v| {
            let ask = object(&v[1])?;
            let what = ask.type_().name().to_string();
            let what = match what.as_str() {
                "WebKitGeolocationPermissionRequest" => "know where you are",
                "WebKitNotificationPermissionRequest" => "show notifications",
                "WebKitUserMediaPermissionRequest" if ask.property("is-for-video-device") => "use your camera",
                "WebKitUserMediaPermissionRequest" => "use your microphone",
                "WebKitWebsiteDataAccessPermissionRequest" => "use its cookies on this page",
                "WebKitPointerLockPermissionRequest" => {
                    wk!(webkit_permission_request_allow(raw(&ask) => Ptr));
                    return Some(true.to_value());
                }
                _ => {
                    wk!(webkit_permission_request_deny(raw(&ask) => Ptr));
                    return Some(true.to_value());
                }
            };
            post(Ev::Permission(host_of(&uri_of(raw(w))).into(), what, Permit(Some(ask))));
            Some(true.to_value())
        });
        // The size of text, with Ctrl and the wheel.
        self.web.connect_scroll_event(move |_, e| {
            if !e.state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            let d = match e.direction() {
                gdk::ScrollDirection::Up => -1.0,
                gdk::ScrollDirection::Down => 1.0,
                _ => e.scroll_deltas().map_or(0.0, |d| d.1),
            };
            post(Ev::Pinch(id, d));
            glib::Propagation::Stop
        });
        // The page tells which classes and ids it uses, and hears what to hide. Any page can call this, so expect nothing of it.
        let web = self.web.downgrade();
        self.parts.scripts.connect_local("script-message-with-reply-received::names", false, move |v| {
            let said = object(&v[1])?;
            let reply = unsafe { gobject_ffi::g_value_get_boxed(v[2].to_glib_none().0) };
            let page = web.upgrade().map(|w| uri_of(raw(&w))).unwrap_or_default();
            let names = wk!(jsc_value_to_string(raw(&said) => Ptr) -> *mut c_char);
            let hide = match text(names) {
                n if n.len() < 1 << 18 && BLOCKING.get() && !ads::is_youtube(host_of(&page)) => ads::hide_more(&page, &n),
                _ => vec![],
            };
            unsafe { glib::ffi::g_free(names as _) };
            let context = wk!(jsc_value_get_context(raw(&said) => Ptr) -> Ptr);
            let answer = own(wk!(jsc_value_new_string(context => Ptr, c(&hide.join("\n")).as_ptr() => *const c_char) -> Ptr));
            wk!(webkit_script_message_reply_return_value(reply => Ptr, raw(&answer) => Ptr));
            Some(true.to_value())
        });
        wk!(webkit_user_content_manager_register_script_message_handler_with_reply(raw(&self.parts.scripts) => Ptr, c"names".as_ptr() => *const c_char, std::ptr::null() => *const c_char) -> c_int);
        let find = own_ref(wk!(webkit_web_view_get_find_controller(raw(&self.web) => Ptr) -> Ptr));
        find.connect_local("found-text", false, move |v| {
            post(Ev::Found(id, v[1].get::<u32>().unwrap_or(0)));
            None
        });
        find.connect_local("failed-to-find-text", false, move |_| {
            post(Ev::Found(id, 0));
            None
        });
    }

    pub fn id(&self) -> u64 {
        self.parts.id
    }
    pub fn look(&self, l: Look) {
        paper(&self.web, if self.parts.used.get() { 0xffffff } else { l.paper });
    }
    /// Use the filter rules and switches as they are now. Pages that are open change when they load again.
    pub fn rules(&self) {
        self.parts.rules();
        self.parts.guard(&uri_of(raw(&self.web)));
    }
    pub fn go(&self, url: &str) {
        self.parts.site_rules(url);
        self.parts.guard(url);
        wk!(webkit_web_view_load_uri(raw(&self.web) => Ptr, c(url).as_ptr() => *const c_char));
    }
    pub fn back(&self) {
        wk!(webkit_web_view_go_back(raw(&self.web) => Ptr));
    }
    pub fn forward(&self) {
        wk!(webkit_web_view_go_forward(raw(&self.web) => Ptr));
    }
    pub fn reload(&self) {
        wk!(webkit_web_view_reload(raw(&self.web) => Ptr));
    }
    pub fn stop(&self) {
        wk!(webkit_web_view_stop_loading(raw(&self.web) => Ptr));
    }
    pub fn focus(&self) {
        self.web.grab_focus();
    }
    pub fn show(&mut self, on: bool) {
        self.shown = on;
        self.web.set_visible(on);
    }
    pub fn mute(&self, on: bool) {
        wk!(webkit_web_view_set_is_muted(raw(&self.web) => Ptr, on as c_int => c_int));
    }
    fn finder(&self) -> Ptr {
        wk!(webkit_web_view_get_find_controller(raw(&self.web) => Ptr) -> Ptr)
    }
    /// Look for words on the page. `Ev::Found` tells how often they are there.
    pub fn find(&self, words: &str) {
        // Capitals do not matter, and after the last one comes the first.
        wk!(webkit_find_controller_search(self.finder() => Ptr, c(words).as_ptr() => *const c_char, 1 | 16 => u32, 1000 => u32));
    }
    pub fn find_next(&self, back: bool) {
        if back {
            wk!(webkit_find_controller_search_previous(self.finder() => Ptr));
        } else {
            wk!(webkit_find_controller_search_next(self.finder() => Ptr));
        }
    }
    pub fn find_end(&self) {
        wk!(webkit_find_controller_search_finish(self.finder() => Ptr));
    }

    fn run(&self, js: &str, then: Option<Box<dyn FnOnce(String)>>) {
        let (f, job) = when_done(move |web, r| {
            let v = wk!(webkit_web_view_evaluate_javascript_finish(web => Ptr, r => *mut gio::ffi::GAsyncResult, std::ptr::null_mut() => Ptr) -> Ptr);
            let mut said = String::new();
            if !v.is_null() {
                let v = own(v);
                let s = wk!(jsc_value_to_string(raw(&v) => Ptr) -> *mut c_char);
                said = text(s);
                unsafe { glib::ffi::g_free(s as _) };
            }
            if let Some(then) = then {
                then(said);
            }
        });
        wk!(webkit_web_view_evaluate_javascript(raw(&self.web) => Ptr, c(js).as_ptr() => *const c_char, -1isize => isize, std::ptr::null() => *const c_char, std::ptr::null() => *const c_char, std::ptr::null_mut() => Ptr, f => gio::ffi::GAsyncReadyCallback, job => gpointer));
    }
    /// Show just the text of the page, or go back to normal.
    pub fn reader(&self, dark: bool) {
        self.run(&include_str!("reader.js").replace("DARK", if dark { "true" } else { "false" }), None);
    }
    pub fn exit_full(&self) {
        self.run("document.exitFullscreen&&document.exitFullscreen()", None);
    }
    /// Ask whether something was typed that would be lost. `Ev::Idle` follows when not.
    pub fn ask_idle(&self) {
        let id = self.parts.id;
        self.run(include_str!("typed.js"), Some(Box::new(move |said| post(Ev::Idle(id, said != "yes")))));
    }
    pub fn nap(&self) -> Nap {
        Nap(wk!(webkit_web_view_get_session_state(raw(&self.web) => Ptr) -> Ptr))
    }
    /// Go on where a sleeping tab was. False when there is nothing to go back to.
    pub fn wake(&self, n: &Nap, url: &str) -> bool {
        self.parts.site_rules(url);
        self.parts.guard(url);
        wk!(webkit_web_view_restore_session_state(raw(&self.web) => Ptr, n.0 => Ptr));
        let list = wk!(webkit_web_view_get_back_forward_list(raw(&self.web) => Ptr) -> Ptr);
        let item = wk!(webkit_back_forward_list_get_current_item(list => Ptr) -> Ptr);
        if item.is_null() {
            return false;
        }
        wk!(webkit_web_view_go_to_back_forward_list_item(raw(&self.web) => Ptr, item => Ptr));
        true
    }
    pub fn zoom_now(&self) -> i32 {
        (wk!(webkit_web_view_get_zoom_level(raw(&self.web) => Ptr) -> f64) * 100.0).round() as i32
    }
    /// Change the zoom by `step`, or reset it with 0. Returns the new percentage.
    pub fn zoom(&self, step: f64) -> i32 {
        let z = if step == 0.0 { 1.0 } else { (self.zoom_now() as f64 / 100.0 + step).clamp(0.25, 5.0) };
        wk!(webkit_web_view_set_zoom_level(raw(&self.web) => Ptr, z => f64));
        (z * 100.0).round() as i32
    }
}

impl Drop for View {
    fn drop(&mut self) {
        VIEWS.with_borrow_mut(|v| v.retain(|x| x.0 != self.web.as_ptr() as usize));
        crate::desk::desk().forget_page(&self.web);
        unsafe { self.web.destroy() };
    }
}

fn own_ref(p: Ptr) -> Object {
    unsafe { from_glib_none(p as *mut gobject_ffi::GObject) }
}

impl Inner {
    /// Whether a page may open, where, or whether it becomes a download. True: we have answered.
    fn decide(&self, decision: &Object, kind: c_int) -> bool {
        let d = raw(decision);
        if kind == 2 {
            if wk!(webkit_response_policy_decision_is_mime_type_supported(d => Ptr) -> c_int) == 0 {
                wk!(webkit_policy_decision_download(d => Ptr));
                return true;
            }
            return false;
        }
        let action = wk!(webkit_navigation_policy_decision_get_navigation_action(d => Ptr) -> Ptr);
        let ask = wk!(webkit_navigation_action_get_request(action => Ptr) -> Ptr);
        let url = text(wk!(webkit_uri_request_get_uri(ask => Ptr) -> *const c_char));
        let by_hand = wk!(webkit_navigation_action_is_user_gesture(action => Ptr) -> c_int) != 0;
        let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
        if !["http", "https", "about", "data", "blob", "file", "javascript", "webkit", "webkit-pdfjs-viewer", "resource", "ws", "wss"].contains(&scheme.as_str()) {
            wk!(webkit_policy_decision_ignore(d => Ptr));
            if by_hand {
                post(Ev::Outside(url));
            }
            return true;
        }
        let link = wk!(webkit_navigation_action_get_navigation_type(action => Ptr) -> c_int) == 0;
        let (button, keys) = (wk!(webkit_navigation_action_get_mouse_button(action => Ptr) -> u32), wk!(webkit_navigation_action_get_modifiers(action => Ptr) -> u32));
        let ctrl = keys & gdk::ModifierType::CONTROL_MASK.bits() != 0;
        if link && url.starts_with("http") && (button == 2 || button == 1 && ctrl) {
            let shift = keys & gdk::ModifierType::SHIFT_MASK.bits() != 0;
            wk!(webkit_policy_decision_ignore(d => Ptr));
            post(Ev::Link(self.id, url, if shift { OpenIn::Front } else { OpenIn::Behind }));
            return true;
        }
        if kind == 0 {
            self.site_rules(&url);
        }
        false
    }
}

/// Whether this is the answer of our own proxy that it cannot reach a site: the address when it is for the whole page, or nothing.
fn no_way(decision: &Object, kind: c_int) -> Option<String> {
    if kind != 2 {
        return None;
    }
    let answer = wk!(webkit_response_policy_decision_get_response(raw(decision) => Ptr) -> Ptr);
    if wk!(webkit_uri_response_get_status_code(answer => Ptr) -> u32) != net::NO_WAY {
        return None;
    }
    let whole = wk!(webkit_response_policy_decision_is_main_frame_main_resource(raw(decision) => Ptr) -> c_int) != 0;
    Some(if whole { text(wk!(webkit_uri_response_get_uri(answer => Ptr) -> *const c_char)) } else { String::new() })
}

/// A question from a page. Not answering it means no.
pub struct Permit(Option<Object>);

impl Permit {
    pub fn answer(mut self, yes: bool) {
        if let Some(p) = self.0.take() {
            if yes {
                wk!(webkit_permission_request_allow(raw(&p) => Ptr));
            } else {
                wk!(webkit_permission_request_deny(raw(&p) => Ptr));
            }
        }
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            wk!(webkit_permission_request_deny(raw(&p) => Ptr));
        }
    }
}

/// Our own page for a site that could not be opened.
fn sorry(web: Ptr, url: &str, gone: bool, why: &str, look: Look) {
    let clean = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let host = clean(host_of(url));
    let (head, body) = match () {
        _ if why == "TLS" => ("This connection is not private", format!("<b>{host}</b> did not prove that it is the real site. Someone may be listening in, or the clock of this computer is wrong.")),
        _ if gone => ("Site not found", format!("There is no site at <b>{host}</b>, or your DNS service blocks it. Check the spelling, or choose another DNS with the shield at the top.")),
        _ if net::silent() => ("The DNS service does not answer", "Check your internet connection, or choose another DNS with the shield at the top.".into()),
        _ => ("This page did not open", format!("<b>{host}</b> could not be reached. Check your internet connection, then try again.")),
    };
    let (bg, fg, dim) = if look.dark { ("#151f24", "#e9eff0", "#93a3aa") } else { ("#f3f6f6", "#182428", "#57676d") };
    let small = if gone || why == "TLS" { String::new() } else { clean(why) };
    let page = format!("<!doctype html><meta charset=utf-8><title>{host}</title><style>body{{background:{bg};color:{fg};font:16px/1.6 system-ui,sans-serif;display:grid;place-content:center;min-height:90vh;margin:0 24px}}main{{max-width:520px}}h1{{font-size:26px;margin:0 0 8px}}p{{color:{dim};margin:0 0 20px}}b{{color:{fg}}}a{{color:{fg};border:1px solid {dim};border-radius:9px;padding:9px 18px;text-decoration:none}}small{{display:block;color:{dim};margin-top:28px}}</style><main><h1>{head}</h1><p>{body}</p><a href=\"{}\">Try again</a><small>{small}</small></main>", clean(url));
    wk!(webkit_web_view_load_alternate_html(web => Ptr, c(&page).as_ptr() => *const c_char, c(url).as_ptr() => *const c_char, std::ptr::null() => *const c_char));
}

/// Show the desktop's print dialog. It waits for the person.
pub fn print(web: &gtk::Widget, window: &gtk::Window) {
    let p = own(wk!(webkit_print_operation_new(raw(web) => Ptr) -> Ptr));
    wk!(webkit_print_operation_run_dialog(raw(&p) => Ptr, raw(window) => Ptr) -> c_int);
}

// ---- downloads ----

#[derive(Clone, Copy, PartialEq)]
pub enum DlState { Running, Paused, Done, Failed(&'static str) }

pub struct DlInfo { pub got: u64, pub total: u64, pub state: DlState }

/// One download. The web engine starts it. A large one is handed over to `parts` when the site can send parts.
pub struct Op {
    pub url: String,
    pub path: PathBuf,
    kit: RefCell<Option<Object>>,
    state: Cell<DlState>,
    total: Cell<u64>,
    fast: RefCell<Option<Arc<Fetch>>>,
    /// `fast` does the work; the engine has stopped.
    moved: Cell<bool>,
}

impl Op {
    pub fn info(&self) -> DlInfo {
        if let (true, Some(f)) = (self.moved.get(), &*self.fast.borrow()) {
            let state = match f.state() {
                parts::State::Asking | parts::State::Running => DlState::Running,
                parts::State::Paused => DlState::Paused,
                parts::State::Failed(why) => DlState::Failed(why),
                parts::State::Done => {
                    if self.state.get() == DlState::Running {
                        let ok = std::fs::rename(side(&self.path), &self.path).is_ok();
                        self.state.set(if ok { DlState::Done } else { DlState::Failed("The file could not be written") });
                    }
                    self.state.get()
                }
            };
            return DlInfo { got: f.got.load(std::sync::atomic::Ordering::SeqCst), total: self.total.get(), state };
        }
        let got = self.kit.borrow().as_ref().map_or(0, |k| wk!(webkit_download_get_received_data_length(raw(k) => Ptr) -> u64));
        DlInfo { got, total: self.total.get(), state: self.state.get() }
    }
    /// The web engine itself cannot pause.
    pub fn can_pause(&self) -> bool {
        self.moved.get()
    }
    pub fn pause(&self) {
        self.fast.borrow().iter().for_each(|f| f.pause());
    }
    pub fn resume(&self) {
        self.fast.borrow().iter().for_each(|f| f.resume());
    }
    pub fn cancel(&self) {
        self.state.set(DlState::Failed("Canceled"));
        self.fast.borrow().iter().for_each(|f| f.cancel());
        if !self.moved.get() {
            self.kit.borrow().iter().for_each(|k| wk!(webkit_download_cancel(raw(k) => Ptr)));
        }
    }
}

/// Where a file is put together before it gets its name.
fn side(p: &Path) -> PathBuf {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    p.with_file_name(format!("{name}.part"))
}

pub fn clean_name(name: &str) -> String {
    let bad = |c: char| c < ' ' || c == '\u{7f}' || "\\/:*?\"<>|".contains(c) || ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c);
    let s: String = name.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    let s = s.trim().trim_start_matches('.');
    let n = s.chars().count();
    match n {
        0 => "download".into(),
        ..=120 => s.into(),
        _ => s.chars().take(100).chain(s.chars().skip(n - 20)).collect(),
    }
}

/// A name that is still free: "a.zip", "a (1).zip" and so on.
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, end) = match name.rsplit_once('.').filter(|p| !p.0.is_empty()) {
        Some((s, e)) if s.ends_with(".tar") => (s.trim_end_matches(".tar"), format!(".tar.{e}")),
        Some((s, e)) => (s, format!(".{e}")),
        None => (name, String::new()),
    };
    (0..).map(|n| dir.join(if n == 0 { name.to_string() } else { format!("{stem} ({n}){end}") })).find(|p| !p.exists() && !side(p).exists()).expect("some name is free")
}

pub fn download_dir() -> PathBuf {
    let home = glib::home_dir();
    let d = glib::user_special_dir(glib::UserDirectory::Downloads).filter(|d| *d != home).unwrap_or_else(|| home.join("Downloads"));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn download(kit: Object) {
    let from = wk!(webkit_download_get_web_view(raw(&kit) => Ptr) -> Ptr) as usize;
    let tab = VIEWS.with_borrow(|v| v.iter().find(|x| x.0 == from).map_or(0, |x| x.1));
    let op: Rc<RefCell<Option<Rc<Op>>>> = Default::default();
    let made = op.clone();
    kit.connect_local("decide-destination", false, move |v| {
        let kit = object(&v[0])?;
        let name = clean_name(&v[1].get::<Option<String>>().ok().flatten().unwrap_or_default());
        let path = free_path(&download_dir(), &name);
        wk!(webkit_download_set_destination(raw(&kit) => Ptr, c(&path.display().to_string()).as_ptr() => *const c_char));
        let ask = wk!(webkit_download_get_request(raw(&kit) => Ptr) -> Ptr);
        let got = wk!(webkit_download_get_response(raw(&kit) => Ptr) -> Ptr);
        let url = text(wk!(webkit_uri_response_get_uri(got => Ptr) -> *const c_char));
        let total = wk!(webkit_uri_response_get_content_length(got => Ptr) -> u64);
        let new = Rc::new(Op { url, path, kit: RefCell::new(Some(kit.clone())), state: Cell::new(DlState::Running), total: Cell::new(total), fast: Default::default(), moved: Cell::new(false) });
        *made.borrow_mut() = Some(new.clone());
        post(Ev::Download(tab, new.clone()));
        let verb = text(wk!(webkit_uri_request_get_http_method(ask => Ptr) -> *const c_char));
        if new.url.starts_with("http") && matches!(verb.as_str(), "" | "GET") && total >= parts::WORTH {
            hand_over(&kit, ask, new);
        }
        Some(true.to_value())
    });
    let o = op.clone();
    kit.connect_local("failed", false, move |v| {
        if let Some(o) = o.borrow().as_ref().filter(|o| !o.moved.get() && o.state.get() == DlState::Running) {
            let code = v[1].get::<glib::Error>().map_or(0, |e| unsafe { (*e.as_ptr()).code });
            o.fast.borrow().iter().for_each(|f| f.cancel());
            o.state.set(DlState::Failed(if code == 401 { "The file could not be written" } else { "The connection was lost" }));
        }
        None
    });
    kit.connect_local("finished", false, move |_| {
        if let Some(o) = op.borrow().as_ref().filter(|o| !o.moved.get() && o.state.get() == DlState::Running) {
            o.fast.borrow().iter().for_each(|f| f.cancel());
            o.state.set(DlState::Done);
        }
        None
    });
}

/// Ask the site for parts of the file. The engine goes on until the first of them has arrived, so nothing is lost if none does.
fn hand_over(kit: &Object, ask: Ptr, op: Rc<Op>) {
    let web = wk!(webkit_download_get_web_view(raw(kit) => Ptr) -> Ptr);
    if web.is_null() {
        return;
    }
    let mut headers = vec![];
    let settings = wk!(webkit_web_view_get_settings(web => Ptr) -> Ptr);
    headers.push(("User-Agent", text(wk!(webkit_settings_get_user_agent(settings => Ptr) -> *const c_char))));
    let sent = wk!(webkit_uri_request_get_http_headers(ask => Ptr) -> Ptr);
    if !sent.is_null() {
        let from = text(wk!(soup_message_headers_get_one(sent => Ptr, c"Referer".as_ptr() => *const c_char) -> *const c_char));
        if !from.is_empty() {
            headers.push(("Referer", from));
        }
    }
    let data = wk!(webkit_web_view_get_website_data_manager(web => Ptr) -> Ptr);
    let cookies = wk!(webkit_website_data_manager_get_cookie_manager(data => Ptr) -> Ptr);
    let url = op.url.clone();
    let (f, job) = when_done(move |jar, r| {
        let list = wk!(webkit_cookie_manager_get_cookies_finish(jar => Ptr, r => *mut gio::ffi::GAsyncResult, std::ptr::null_mut() => Ptr) -> *mut glib::ffi::GList);
        let mut all = vec![];
        let mut at = list;
        while !at.is_null() {
            let (k, next) = unsafe { ((*at).data as Ptr, (*at).next) };
            all.push(format!("{}={}", text(wk!(soup_cookie_get_name(k => Ptr) -> *const c_char)), text(wk!(soup_cookie_get_value(k => Ptr) -> *const c_char))));
            wk!(soup_cookie_free(k => Ptr));
            at = next;
        }
        unsafe { glib::ffi::g_list_free(list) };
        if !all.is_empty() {
            headers.push(("Cookie", all.join("; ")));
        }
        if op.state.get() != DlState::Running {
            return;
        }
        let want = Wanted { url: op.url.clone(), headers, size: op.total.get(), to: side(&op.path) };
        let (tx, rx) = async_channel();
        let fast = Fetch::start(want, tx);
        *op.fast.borrow_mut() = Some(fast.clone());
        rx(Box::new(move |good| {
            if !good || op.state.get() != DlState::Running {
                fast.cancel();
                return;
            }
            op.moved.set(true);
            op.kit.borrow().iter().for_each(|k| wk!(webkit_download_cancel(raw(k) => Ptr)));
        }));
    });
    wk!(webkit_cookie_manager_get_cookies(cookies => Ptr, c(&url).as_ptr() => *const c_char, std::ptr::null_mut() => Ptr, f => gio::ffi::GAsyncReadyCallback, job => gpointer));
}

/// One answer from another thread, heard on the main one.
#[allow(clippy::type_complexity)]
fn async_channel() -> (impl FnOnce(bool) + Send + 'static, impl FnOnce(Box<dyn FnOnce(bool)>)) {
    let (tx, rx) = std::sync::mpsc::channel();
    let send = move |v| {
        let _ = tx.send(v);
    };
    let hear = move |f: Box<dyn FnOnce(bool)>| {
        let mut f = Some(f);
        glib::timeout_add_local(std::time::Duration::from_millis(30), move || match rx.try_recv() {
            Ok(v) => {
                f.take().into_iter().for_each(|f| f(v));
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(_) => glib::ControlFlow::Break,
        });
    };
    (send, hear)
}

// ---- memory ----

fn own_bytes(pid: u32) -> u64 {
    // The share of this process: memory used by several counts in part.
    let read = |f: &str, key: &str| {
        let t = std::fs::read_to_string(format!("/proc/{pid}/{f}")).ok()?;
        t.lines().find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok())
    };
    read("smaps_rollup", "Pss:").or_else(|| read("status", "RssAnon:")).unwrap_or(0) << 10
}

/// Memory in MB: this app, and every process of the engine.
pub fn memory() -> (u64, u64) {
    let me = std::process::id();
    let mut parents = HashMap::new();
    for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if let Some(pid) = p.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) {
            // After the name in brackets come the state and then the parent.
            let up = std::fs::read_to_string(p.path().join("stat")).ok().and_then(|s| s.rsplit_once(") ")?.1.split(' ').nth(1)?.parse::<u32>().ok());
            parents.insert(pid, up.unwrap_or(0));
        }
    }
    let ours = |mut p: u32| {
        for _ in 0..8 {
            p = *parents.get(&p).unwrap_or(&0);
            if p == me {
                return true;
            }
        }
        false
    };
    let sum: u64 = parents.keys().filter(|p| ours(**p)).map(|p| own_bytes(*p)).sum();
    (own_bytes(me) >> 20, sum >> 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files() {
        assert_eq!(clean_name("../../.bashrc"), "_.._.bashrc");
        assert_eq!(clean_name(".."), "download");
        assert_eq!(clean_name(" a\u{202e}gpj.exe "), "a_gpj.exe");
        assert_eq!(clean_name(&"x".repeat(300)).len(), 120);
        let d = std::env::temp_dir().join(format!("blinkr-names-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["a.tar.gz", "b"] {
            std::fs::write(d.join(n), "").unwrap();
        }
        assert_eq!(free_path(&d, "a.tar.gz"), d.join("a (1).tar.gz"));
        assert_eq!(free_path(&d, "b"), d.join("b (1)"));
        assert_eq!(free_path(&d, "c.zip"), d.join("c.zip"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn memory_is_measured() {
        assert!(own_bytes(std::process::id()) > 1 << 20);
    }
}
