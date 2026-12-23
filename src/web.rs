//! The web engine: the WebView2 runtime that is already on the PC, driven over COM.
//! Engine callbacks never touch app state. They only `post` an event for the main loop.
use crate::ads::{self, Verdict};
use crate::app::{key_to_cmd, post, Ev};
use crate::store::{host_of, is_blocked};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, E_POINTER, HWND, RECT};
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};

pub type Env = ICoreWebView2Environment;
pub type Popup = (ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral);
type Res<T> = windows::core::Result<T>;

thread_local! {
    pub static BLOCKING: Cell<bool> = const { Cell::new(true) };
    /// Take ads out of YouTube.
    pub static YOUTUBE: Cell<bool> = const { Cell::new(true) };
    pub static BLOCK_COUNT: Cell<u64> = const { Cell::new(0) };
}

fn read(f: impl FnOnce(*mut PWSTR) -> Res<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

fn flag(f: impl FnOnce(*mut BOOL) -> Res<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

/// Microsoft's small loader library finds the installed runtime. Built with MSVC it is linked straight
/// into the exe. Built with MinGW, which cannot link that library, it is carried inside the exe and
/// written to the data folder when the first site opens.
#[cfg(target_env = "msvc")]
mod loader {
    use super::*;
    pub fn create(_: &Path, data: &HSTRING, opts: &ICoreWebView2EnvironmentOptions, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Res<()> {
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), data, opts, done) }
    }
    pub fn version(_: &Path) -> String {
        read(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) })
    }
}

#[cfg(not(target_env = "msvc"))]
mod loader {
    use super::*;
    use std::ffi::c_void;
    use windows::core::{s, HRESULT, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    static DLL: &[u8] = include_bytes!("../vendor/WebView2Loader.dll");

    fn find(dir: &Path, name: PCSTR) -> Res<unsafe extern "system" fn() -> isize> {
        let file = dir.join("WebView2Loader.dll");
        if std::fs::read(&file).ok().as_deref() != Some(DLL) {
            std::fs::write(&file, DLL)?;
        }
        unsafe {
            let lib = LoadLibraryW(&HSTRING::from(file.as_path()))?;
            GetProcAddress(lib, name).ok_or_else(windows::core::Error::from_thread)
        }
    }
    pub fn create(dir: &Path, data: &HSTRING, opts: &ICoreWebView2EnvironmentOptions, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Res<()> {
        type F = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
        let f: F = unsafe { std::mem::transmute(find(dir, s!("CreateCoreWebView2EnvironmentWithOptions"))?) };
        unsafe { f(PCWSTR::null(), PCWSTR(data.as_ptr()), opts.as_raw(), done.as_raw()).ok() }
    }
    pub fn version(dir: &Path) -> String {
        type F = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
        let Ok(f) = find(dir, s!("GetAvailableCoreWebView2BrowserVersionString")) else { return String::new() };
        let f: F = unsafe { std::mem::transmute(f) };
        read(|p| unsafe { f(PCWSTR::null(), p).ok() })
    }
}

/// Version of the installed runtime, or empty when there is none.
pub fn version(dir: &Path) -> String {
    loader::version(dir)
}

#[derive(PartialEq)]
pub enum DnsWrite { Ready, Busy, Failed }

/// WebView2 has no DNS setting of its own, but its Chromium core reads one from its "Local State" file
/// when it starts. So the choice is written there first, and only while no engine is using the folder.
/// Empty means: follow Windows.
pub fn write_dns(engine: &Path, url: &str) -> DnsWrite {
    let root = engine.join("EBWebView");
    let file = root.join("Local State");
    let read = || -> Option<serde_json::Value> { serde_json::from_slice(&std::fs::read(&file).ok()?).ok() };
    let old = read();
    let now = old.as_ref().and_then(|v| v.get("dns_over_https"));
    let want = serde_json::json!({ "mode": if url.is_empty() { "automatic" } else { "secure" }, "templates": url });
    if now == Some(&want) || url.is_empty() && now.is_none() {
        return DnsWrite::Ready;
    }
    // A running engine keeps this file open. One left by a crash can simply be removed.
    if let Err(e) = std::fs::remove_file(root.join("lockfile")) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return DnsWrite::Busy;
        }
    }
    let mut v = match read() {
        Some(v) if v.is_object() => v,
        _ if file.exists() => return DnsWrite::Failed, // not something we understand, so leave it alone
        _ => serde_json::json!({}),
    };
    v["dns_over_https"] = want;
    let _ = std::fs::create_dir_all(&root);
    if crate::store::save(&root, "Local State", &v) { DnsWrite::Ready } else { DnsWrite::Failed }
}

/// `engine` is where cookies, cache and site data go. `dir` is the app's data folder.
pub fn create_env(dir: &Path, engine: &Path) -> Res<()> {
    let opts = CoreWebView2EnvironmentOptions::default();
    unsafe {
        // Same-site tabs share a process, and the disk cache stays at 100 MB. A large file is downloaded in several parts at
        // the same time when its server allows that; the engine can do it, but older ones leave it off.
        let mut args = String::from("--process-per-site --disk-cache-size=104857600 --enable-features=ParallelDownloading");
        if let Ok(more) = std::env::var("BROWSER_ENGINE_ARGS") {
            args = format!("{args} {more}");
        }
        opts.set_additional_browser_arguments(args);
        opts.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
    }
    let opts: ICoreWebView2EnvironmentOptions = opts.into();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|hr, env| {
        post(Ev::EnvReady(hr.and_then(|_| env.ok_or_else(|| E_POINTER.into()))));
        Ok(())
    }));
    loader::create(dir, &HSTRING::from(engine), &opts, &done)
}

pub fn create_view(env: &Env, hwnd: HWND, id: u64, private: bool) -> Res<()> {
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
        post(Ev::ViewReady(id, hr.and_then(|_| c.ok_or_else(|| E_POINTER.into()))));
        Ok(())
    }));
    unsafe {
        let env: ICoreWebView2Environment10 = env.cast()?;
        let o = env.CreateCoreWebView2ControllerOptions()?;
        o.SetIsInPrivateModeEnabled(private)?;
        env.CreateCoreWebView2ControllerWithOptions(hwnd, &o, &done)
    }
}

/// Look of the engine: dark or light, the colour behind unpainted pages, password saving.
#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    pub paper: u32,
    pub passwords: bool,
}

pub struct View {
    ctl: ICoreWebView2Controller,
    web: ICoreWebView2,
    pub asleep: bool,
    pub shown: bool,
    /// A page has started to draw, so the colour behind it is white again, as pages expect.
    used: Rc<Cell<bool>>,
    /// Page scripts for filter rules: the site each one is for, and the engine's name for it. YouTube's is under "".
    scripts: Scripts,
}

fn paper(c: &ICoreWebView2Controller2, rgb: u32) {
    let _ = unsafe { c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: (rgb >> 16) as u8, G: (rgb >> 8) as u8, B: rgb as u8 }) };
}

impl Drop for View {
    fn drop(&mut self) {
        let _ = unsafe { self.ctl.Close() };
    }
}

fn stream_bytes(s: &IStream) -> Vec<u8> {
    let (mut out, mut buf) = (vec![], [0u8; 4096]);
    unsafe {
        let _ = s.Seek(0, STREAM_SEEK_SET, None);
        loop {
            let mut n = 0u32;
            let _ = s.Read(buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut n));
            if n == 0 || out.len() > 1 << 20 {
                return out;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
    }
}

type Scripts = Rc<RefCell<HashMap<String, String>>>;

/// Have the engine run a script at the start of every page and frame, before the page's own.
fn add_script(web: &ICoreWebView2, scripts: &Scripts, site: &str, js: &str) {
    if js.is_empty() {
        return;
    }
    let (slot, key, view) = (scripts.clone(), site.to_string(), web.clone());
    slot.borrow_mut().insert(key.clone(), String::new());
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, name| {
        match slot.borrow_mut().get_mut(&key) {
            Some(n) if n.is_empty() => *n = name,
            // The rules changed in the meantime.
            _ => { let _ = unsafe { view.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(name)) }; }
        }
        Ok(())
    }));
    if unsafe { web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) }.is_err() {
        scripts.borrow_mut().remove(site);
    }
}

fn drop_scripts(web: &ICoreWebView2, scripts: &Scripts) {
    for name in scripts.take().into_values().filter(|n| !n.is_empty()) {
        let _ = unsafe { web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(name)) };
    }
}

/// A page or frame is about to open: have the script for its site ready. False when it already was, or is not needed.
fn site_rules(web: &ICoreWebView2, scripts: &Scripts, url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    if !BLOCKING.get() || !url.starts_with("http") || ads::is_youtube(&host) || scripts.borrow().contains_key(&host) {
        return false;
    }
    if scripts.borrow().len() > 40 {
        drop_scripts(web, scripts);
        youtube_rules(web, scripts);
    }
    add_script(web, scripts, &host, &ads::site_script(&host));
    true
}

fn youtube_rules(web: &ICoreWebView2, scripts: &Scripts) {
    if YOUTUBE.get() {
        add_script(web, scripts, "", &ads::youtube_script());
    }
}

/// Whether to let a request through. `page` is the page or frame that asks. YouTube has a switch of its own.
fn judge(url: &str, page: &str, kind: &str, method: &str) -> Verdict {
    let on = if ads::is_youtube(host_of(page)) { YOUTUBE.get() } else { BLOCKING.get() };
    match on {
        true if ads::loaded() => ads::judge(url, page, kind, method),
        true if is_blocked(url) => Verdict::Block,
        _ => Verdict::Pass,
    }
}

/// The filter lists' word for what is asked for.
fn kind_of(c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match c {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xhr",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

impl View {
    pub fn new(ctl: ICoreWebView2Controller, env: &Env, id: u64, look: Look) -> Res<Self> {
        let web = unsafe { ctl.CoreWebView2()? };
        let v = Self { ctl, web, asleep: false, shown: true, used: Default::default(), scripts: Default::default() };
        v.look(look);
        v.hook(env, id)?;
        v.rules();
        Ok(v)
    }

    fn hook(&self, env: &Env, id: u64) -> Res<()> {
        let (web, ctl) = (&self.web, &self.ctl);
        let t = &mut 0i64;
        unsafe {
            web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::Title(id, read(|p| w.DocumentTitle(p))));
                }
                Ok(())
            })), t)?;
            web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::Source(id, read(|p| w.Source(p))));
                }
                Ok(())
            })), t)?;
            let (scripts, late) = (self.scripts.clone(), Rc::new(Cell::new(false)));
            let hurry = late.clone();
            web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |w, a| {
                if let (Some(w), Some(a)) = (w, a) {
                    // The engine only uses a new script from the next page on. This page gets it as it arrives.
                    let url = read(|p| a.Uri(p));
                    late.set(site_rules(&w, &scripts, &url));
                }
                post(Ev::Loading(id));
                Ok(())
            })), t)?;
            let scripts = self.scripts.clone();
            // The engine stops a frame a little late, so its request is refused as well.
            let stopped: Rc<RefCell<HashSet<String>>> = Default::default();
            let stop = stopped.clone();
            web.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |w, a| {
                let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
                let url = read(|p| a.Uri(p));
                if url.starts_with("http") && !matches!(judge(&url, &read(|p| w.Source(p)), "subdocument", "GET"), Verdict::Pass) {
                    stop.borrow_mut().insert(url);
                    return a.SetCancel(true);
                }
                site_rules(&w, &scripts, &url);
                Ok(())
            })), t)?;
            web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |w, a| {
                let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
                // Any page can send messages, so expect nothing of them.
                let said = read(|p| a.TryGetWebMessageAsString(p));
                let page = read(|p| a.Source(p));
                if let Some(names) = said.strip_prefix("names\n").filter(|n| n.len() < 1 << 18 && BLOCKING.get() && !ads::is_youtube(host_of(&page))) {
                    let hide = ads::hide_more(&page, names);
                    if !hide.is_empty() {
                        w.PostWebMessageAsString(&HSTRING::from(format!("hide\n{}", hide.join("\n"))))?;
                    }
                }
                Ok(())
            })), t)?;
            let (used, c2) = (self.used.clone(), ctl.cast::<ICoreWebView2Controller2>().ok());
            web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |w, _| {
                if let (true, Some(w)) = (hurry.take(), w) {
                    let js = ads::site_script(&host_of(&read(|p| w.Source(p))).to_ascii_lowercase());
                    let _ = w.ExecuteScript(&HSTRING::from(js), None);
                }
                if let (false, Some(c)) = (used.replace(true), &c2) {
                    paper(c, 0xffffff);
                }
                Ok(())
            })), t)?;
            web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                let mut why = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let ok = a.is_some_and(|a| {
                    let _ = a.WebErrorStatus(&mut why);
                    flag(|p| a.IsSuccess(p))
                });
                post(Ev::Loaded(id, ok, why == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED));
                Ok(())
            })), t)?;
            web.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::Nav(id, flag(|p| w.CanGoBack(p)), flag(|p| w.CanGoForward(p))));
                }
                Ok(())
            })), t)?;
            web.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                post(Ev::CloseTab(id));
                Ok(())
            })), t)?;
            web.add_ContainsFullScreenElementChanged(&ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::PageFull(id, flag(|p| w.ContainsFullScreenElement(p))));
                }
                Ok(())
            })), t)?;
            web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                a.SetHandled(true)?;
                if !flag(|p| a.IsUserInitiated(p)) {
                    post(Ev::PopupBlocked);
                    return Ok(());
                }
                // Keep the request open until a new tab exists, then hand that tab to the engine.
                // The page keeps its link to the opener, which "Sign in with ..." windows rely on.
                let d = a.GetDeferral()?;
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0 && GetKeyState(VK_SHIFT.0 as i32) >= 0;
                post(Ev::NewWindow(id, (a, d), ctrl));
                Ok(())
            })), t)?;
            web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| {
                let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(a) = a {
                    a.ProcessFailedKind(&mut k)?;
                }
                match k {
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => post(Ev::EngineGone),
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => post(Ev::PageGone(id)),
                    _ => {}
                }
                Ok(())
            })), t)?;
            if let Ok(w) = web.cast::<ICoreWebView2_4>() {
                w.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |_, a| {
                    let Some(a) = a else { return Ok(()) };
                    a.SetHandled(true)?; // no engine pop-up; it shows on the Downloads page
                    post(Ev::Download(id, a.DownloadOperation()?));
                    Ok(())
                })), t)?;
            }
            if let Ok(w) = web.cast::<ICoreWebView2_8>() {
                w.add_IsDocumentPlayingAudioChanged(&IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                        post(Ev::Audio(id, flag(|p| w.IsDocumentPlayingAudio(p))));
                    }
                    Ok(())
                })), t)?;
            }
            if let Ok(w) = web.cast::<ICoreWebView2_15>() {
                w.add_FaviconChanged(&FaviconChangedEventHandler::create(Box::new(move |w, _| {
                    let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                    w.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                        post(Ev::Favicon(id, s.map(|s| stream_bytes(&s)).unwrap_or_default()));
                        Ok(())
                    })))
                })), t)?;
            }
            web.AddWebResourceRequestedFilter(windows::core::w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            let env = env.clone();
            web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |w, a| {
                let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                a.ResourceContext(&mut ctx)?;
                if !BLOCKING.get() && !YOUTUBE.get() {
                    return Ok(());
                }
                let req = a.Request()?;
                let url = read(|p| req.Uri(p));
                if !url.starts_with("http") {
                    return Ok(());
                }
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    if stopped.borrow_mut().remove(&url) {
                        a.SetResponse(&env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new())?)?;
                        BLOCK_COUNT.set(BLOCK_COUNT.get() + 1);
                        return Ok(());
                    }
                    return Ok(());
                }
                let from = req.Headers().map(|h| read(|p| h.GetHeader(windows::core::w!("Referer"), p))).unwrap_or_default();
                let page = if from.is_empty() { read(|p| w.Source(p)) } else { from };
                let (code, why, head, body) = match judge(&url, &page, kind_of(ctx), &read(|p| req.Method(p))) {
                    Verdict::Pass => return Ok(()),
                    Verdict::Block => (403, "Blocked", String::new(), vec![]),
                    Verdict::Instead(kind, body) => (200, "OK", format!("Content-Type: {kind}\r\nAccess-Control-Allow-Origin: *"), body),
                };
                let body = (!body.is_empty()).then(|| SHCreateMemStream(Some(&body))).flatten();
                a.SetResponse(&env.CreateWebResourceResponse(body.as_ref(), code, &HSTRING::from(why), &HSTRING::from(head))?)?;
                BLOCK_COUNT.set(BLOCK_COUNT.get() + 1);
                Ok(())
            })), t)?;
            ctl.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut k = COREWEBVIEW2_KEY_EVENT_KIND::default();
                a.KeyEventKind(&mut k)?;
                if k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || k == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    let mut vk = 0;
                    a.VirtualKey(&mut vk)?;
                    if let Some(c) = key_to_cmd(vk as u16) {
                        a.SetHandled(true)?;
                        post(Ev::Cmd(c));
                    }
                }
                Ok(())
            })), t)
        }
    }

    pub fn look(&self, l: Look) {
        unsafe {
            if let Ok(p) = self.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) {
                let _ = p.SetPreferredColorScheme(if l.dark { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT });
            }
            if let Ok(c) = self.ctl.cast::<ICoreWebView2Controller2>() {
                paper(&c, if self.used.get() { 0xffffff } else { l.paper });
            }
            if let Ok(s) = self.web.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
                let _ = s.SetIsPasswordAutosaveEnabled(l.passwords);
            }
        }
    }
    /// Use the filter rules and switches as they are now. Pages that are open change when they load again.
    pub fn rules(&self) {
        drop_scripts(&self.web, &self.scripts);
        youtube_rules(&self.web, &self.scripts);
    }
    /// Give this view to the page that asked for a new window.
    pub fn adopt(&self, p: &Popup) {
        let _ = unsafe { p.0.SetNewWindow(&self.web) };
    }
    pub fn go(&self, url: &str) -> bool {
        site_rules(&self.web, &self.scripts, url);
        unsafe { self.web.Navigate(&HSTRING::from(url)).is_ok() }
    }
    pub fn back(&self) {
        let _ = unsafe { self.web.GoBack() };
    }
    pub fn forward(&self) {
        let _ = unsafe { self.web.GoForward() };
    }
    pub fn reload(&self) {
        let _ = unsafe { self.web.Reload() };
    }
    pub fn stop(&self) {
        let _ = unsafe { self.web.Stop() };
    }
    pub fn bounds(&self, r: RECT) {
        let _ = unsafe { self.ctl.SetBounds(r) };
    }
    pub fn moved(&self) {
        let _ = unsafe { self.ctl.NotifyParentWindowPositionChanged() };
    }
    pub fn focus(&self) {
        let _ = unsafe { self.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }
    pub fn show(&mut self, on: bool) {
        self.shown = on;
        unsafe {
            if on && self.asleep {
                if let Ok(w) = self.web.cast::<ICoreWebView2_3>() {
                    let _ = w.Resume();
                }
                self.memory(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                self.asleep = false;
            }
            let _ = self.ctl.SetIsVisible(on);
        }
    }
    fn memory(&self, level: COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_19>() {
            let _ = unsafe { w.SetMemoryUsageTargetLevel(level) };
        }
    }
    /// Freeze the page's scripts and ask the engine to give memory back. The page stays as it was.
    pub fn sleep(&mut self) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_3>() {
            let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
            self.asleep = unsafe { w.TrySuspend(&done) }.is_ok();
            if self.asleep {
                self.memory(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
        }
    }
    pub fn mute(&self, on: bool) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_8>() {
            let _ = unsafe { w.SetIsMuted(on) };
        }
    }
    pub fn print(&self) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_16>() {
            let _ = unsafe { w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) };
        }
    }
    /// Open the engine's own find bar.
    pub fn find(&self, env: &Env) -> Res<()> {
        unsafe {
            let o = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
            let f = self.web.cast::<ICoreWebView2_28>()?.Find()?;
            f.Start(&o, &FindStartCompletedHandler::create(Box::new(|_| Ok(()))))
        }
    }
    /// Run a script as if the person had clicked on the page. Some features insist on that.
    fn run(&self, js: &str) {
        let args = serde_json::json!({ "expression": js, "userGesture": true, "awaitPromise": false }).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(args), &done) };
    }
    /// Float the page's video in a small window above everything, or put it back.
    pub fn float_video(&self) {
        self.run(include_str!("float.js"));
    }
    /// Show just the text of the page, or go back to normal.
    pub fn reader(&self, dark: bool) {
        self.run(&include_str!("reader.js").replace("DARK", if dark { "true" } else { "false" }));
    }
    /// The engine's own list of tabs and what each one uses.
    pub fn task_manager(&self) -> bool {
        self.web.cast::<ICoreWebView2_6>().and_then(|w| unsafe { w.OpenTaskManagerWindow() }).is_ok()
    }
    pub fn exit_full(&self) {
        let _ = unsafe { self.web.ExecuteScript(windows::core::w!("document.exitFullscreen&&document.exitFullscreen()"), None) };
    }
    pub fn zoom_now(&self) -> i32 {
        let mut z = 1.0;
        let _ = unsafe { self.ctl.ZoomFactor(&mut z) };
        (z * 100.0).round() as i32
    }
    /// Change the zoom by `step`, or reset it with 0. Returns the new percentage.
    pub fn zoom(&self, step: f64) -> i32 {
        let mut z = 1.0;
        unsafe {
            let _ = self.ctl.ZoomFactor(&mut z);
            z = if step == 0.0 { 1.0 } else { (z + step).clamp(0.25, 5.0) };
            let _ = self.ctl.SetZoomFactor(z);
        }
        (z * 100.0).round() as i32
    }
    pub fn clear_data(&self) {
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(|hr| {
            post(Ev::Cleared(hr.is_ok()));
            Ok(())
        }));
        let r = self.web.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).and_then(|p| p.cast::<ICoreWebView2Profile2>()).and_then(|p| unsafe { p.ClearBrowsingDataAll(&done) });
        if r.is_err() {
            post(Ev::Cleared(false));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum DlState { Running, Paused, Done, Failed(&'static str) }

pub struct DlInfo {
    pub path: String,
    pub got: u64,
    pub total: u64,
    pub state: DlState,
}

pub fn dl_info(op: &ICoreWebView2DownloadOperation) -> DlInfo {
    let (mut got, mut total) = (0i64, 0i64);
    let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
    let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    unsafe {
        let _ = op.BytesReceived(&mut got);
        let _ = op.TotalBytesToReceive(&mut total);
        let _ = op.State(&mut st);
        let _ = op.InterruptReason(&mut why);
    }
    let state = match (st, why) {
        (COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, _) => DlState::Running,
        (COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, _) => DlState::Done,
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED) => DlState::Paused,
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED) => DlState::Failed("Canceled"),
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE) => DlState::Failed("Not enough disk space"),
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED) => DlState::Failed("Blocked by the security check"),
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN) => DlState::Failed("The connection was lost"),
        _ => DlState::Failed("The download did not finish"),
    };
    DlInfo { path: read(|p| unsafe { op.ResultFilePath(p) }), got: got.max(0) as u64, total: total.max(0) as u64, state }
}

pub fn dl_url(op: &ICoreWebView2DownloadOperation) -> String {
    read(|p| unsafe { op.Uri(p) })
}

fn private_bytes(pid: u32) -> u64 {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        // Newer Windows gives the same figure Task Manager shows. Older versions only know the total reserved.
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        m.cb = size_of_val(&m) as u32;
        let new = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, m.cb).is_ok();
        let small = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = new || GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, small).is_ok();
        let _ = CloseHandle(h);
        match (new, ok) {
            (true, _) => m.PrivateWorkingSetSize as u64,
            (_, true) => m.PrivateUsage as u64,
            _ => 0,
        }
    }
}

/// Memory in MB: this app, and every process of the engine.
pub fn memory(env: Option<&Env>) -> (u64, u64) {
    let own = private_bytes(std::process::id());
    let mut sum = 0;
    if let Some(list) = env.and_then(|e| e.cast::<ICoreWebView2Environment8>().ok()).and_then(|e| unsafe { e.GetProcessInfos() }.ok()) {
        let mut n = 0;
        let _ = unsafe { list.Count(&mut n) };
        for p in (0..n).filter_map(|i| unsafe { list.GetValueAtIndex(i) }.ok()) {
            let mut pid = 0;
            let _ = unsafe { p.ProcessId(&mut pid) };
            sum += private_bytes(pid as u32);
        }
    }
    (own >> 20, sum >> 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_choice_is_written_and_the_rest_is_kept() {
        let d = std::env::temp_dir().join(format!("browser-dns-{}", std::process::id()));
        let root = d.join("EBWebView");
        assert!(write_dns(&d, "") == DnsWrite::Ready && !root.exists()); // nothing to do, nothing touched
        assert!(write_dns(&d, "https://a.b/q") == DnsWrite::Ready);
        std::fs::write(root.join("Local State"), r#"{"os_crypt":{"k":"v"}}"#).unwrap();
        assert!(write_dns(&d, "https://a.b/q") == DnsWrite::Ready);
        let get = || -> serde_json::Value { serde_json::from_slice(&std::fs::read(root.join("Local State")).unwrap()).unwrap() };
        assert_eq!(get()["dns_over_https"], serde_json::json!({"mode": "secure", "templates": "https://a.b/q"}));
        assert_eq!(get()["os_crypt"]["k"], "v");
        assert!(write_dns(&d, "") == DnsWrite::Ready);
        assert_eq!(get()["dns_over_https"]["mode"], "automatic");
        std::fs::write(root.join("Local State"), "garbage").unwrap();
        assert!(write_dns(&d, "https://a.b/q") == DnsWrite::Failed);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
