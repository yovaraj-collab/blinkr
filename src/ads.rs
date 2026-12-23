//! Ad blocking the way Brave does it: Brave's engine (the `adblock` crate) with the community's filter lists.
//! The lists are downloaded into the data folder and refreshed while the browser runs, so a change on a site
//! can be answered without a new version of the app. Until the first download, `store::BLOCKED` and
//! `youtube.js` do a simpler job.
use crate::store::{host_of, load, now, save};
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use adblock::Engine;
use base64::prelude::{Engine as _, BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_TIMER};

const FROM: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/";
/// File, address below `FROM`, and whether its rules may use the scripts marked "trusted" in scriptlets.js.
/// Those can change what a site runs, so only uBlock Origin's own lists get them, as in Brave.
const LISTS: [(&str, &str, bool); 6] = [
    ("ublock-ads.txt", "filters/filters.min.txt", true),
    ("ublock-quick-fixes.txt", "filters/quick-fixes.txt", true),
    ("ublock-unbreak.txt", "filters/unbreak.min.txt", true),
    ("ublock-privacy.txt", "filters/privacy.min.txt", true),
    ("easylist.txt", "thirdparties/easylist.txt", false),
    ("easyprivacy.txt", "thirdparties/easyprivacy.txt", false),
];
const TRUSTED: PermissionMask = PermissionMask::from_bits(1);
const EVERY: u64 = 6 * 3600;
const RETRY: Duration = Duration::from_secs(15 * 60);
const MAX_LIST: usize = 32 << 20;
/// The lists, made ready for the engine. Reading this takes milliseconds, the lists themselves much longer.
const READY: &str = "engine.dat";
const LIBRARY: &str = include_str!("scriptlets.js");
const YOUTUBE: [&str; 7] = ["www.youtube.com", "m.youtube.com", "music.youtube.com", "tv.youtube.com", "www.youtube-nocookie.com", "www.youtubekids.com", "youtube.com"];

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct State {
    /// The app that made `READY`. Another version may read the lists differently.
    app: String,
    /// When the server was last asked, in seconds since 1970.
    checked: u64,
    /// The server's name for the copy of each list we have.
    #[serde(default)]
    tags: HashMap<String, String>,
}

/// Keeps the lists fresh. Files are read and lists prepared on a thread of their own.
pub struct Keeper {
    dir: PathBuf,
    window: isize,
    first: Option<JoinHandle<Option<Vec<u8>>>>,
    job: Option<JoinHandle<Result<Option<Vec<u8>>, ()>>>,
    tried: Option<Instant>,
    pub failed: bool,
    checked: u64,
}

impl Keeper {
    pub fn new(dir: &Path, window: HWND) -> Self {
        let dir = dir.join("Filters");
        let state: State = load(&dir, "state.json").unwrap_or_default();
        let file = dir.join(READY);
        let first = (state.app == env!("CARGO_PKG_VERSION")).then(|| std::thread::spawn(move || std::fs::read(file).ok()));
        Self { dir, window: window.0 as isize, first, job: None, tried: None, failed: false, checked: state.checked }
    }

    /// Use the lists from last time. Called when the first page is about to open.
    pub fn ready(&mut self) {
        if let Some(raw) = self.first.take().and_then(|j| j.join().ok()).flatten() {
            if !use_rules(&raw) {
                let _ = std::fs::remove_file(self.dir.join(READY)); // damaged, so have it made again
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// When the lists were last compared with the server, or 0.
    pub fn checked(&self) -> u64 {
        if loaded() || self.first.is_some() { self.checked } else { 0 }
    }

    /// Look at the server now, or only when it is time. A private window never does: the normal one keeps the files.
    pub fn refresh(&mut self, now_please: bool) {
        let due = now().saturating_sub(self.checked()) >= EVERY && self.tried.is_none_or(|t| t.elapsed() > RETRY);
        if self.job.is_none() && (now_please || due) {
            let dir = self.dir.clone();
            self.tried = Some(Instant::now());
            let window = self.window;
            self.job = Some(std::thread::spawn(move || {
                let r = update(&dir);
                // Do not wait for the next tick to use them. The thread is all but done when the window hears of it.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(50));
                    let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_TIMER, WPARAM(crate::app::TIMER_TICK), LPARAM(0)) };
                });
                r
            }));
        }
    }

    /// True when new rules are in use.
    pub fn poll(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return false;
        }
        let r = self.job.take().and_then(|j| j.join().ok()).unwrap_or(Err(()));
        self.failed = r.is_err();
        if r.is_ok() {
            self.checked = now();
        }
        r.ok().flatten().is_some_and(|raw| {
            self.first = None;
            use_rules(&raw)
        })
    }
}

/// Fetch what changed. Gives back the prepared rules when they are new.
fn update(dir: &Path) -> Result<Option<Vec<u8>>, ()> {
    std::fs::create_dir_all(dir).map_err(drop)?;
    let old: State = load(dir, "state.json").unwrap_or_default();
    let mut missed = false;
    let mut state = State { app: env!("CARGO_PKG_VERSION").into(), checked: now(), tags: old.tags };
    let mut stale = old.app != state.app || !dir.join(READY).exists();
    let base = std::env::var("BROWSER_FILTER_LISTS").unwrap_or_else(|_| FROM.into());
    for (file, from, _) in LISTS {
        let have = dir.join(file);
        let tag = state.tags.get(file).filter(|_| have.exists()).cloned().unwrap_or_default();
        let (body, tag) = match fetch(&format!("{base}{from}"), &tag) {
            Ok(None) => continue,
            Ok(Some((body, tag))) if looks_right(&body) => (body, tag),
            // Go on with the copy from last time, and ask again soon.
            _ if have.exists() => {
                state.checked = old.checked;
                missed = true;
                continue;
            }
            _ => return Err(()),
        };
        let tmp = dir.join(format!("{file}.tmp"));
        std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, have)).map_err(drop)?;
        state.tags.insert(file.into(), tag);
        // Should something fail before the end, the next try must prepare the rules again.
        save(dir, "state.json", &State { app: String::new(), checked: 0, tags: state.tags.clone() });
        stale = true;
    }
    let raw = stale.then(|| -> Result<_, ()> {
        let mut texts = vec![];
        for (file, _, trusted) in LISTS {
            texts.push((std::fs::read_to_string(dir.join(file)).map_err(drop)?, trusted));
        }
        let raw = prepare(texts);
        let tmp = dir.join("engine.tmp");
        std::fs::write(&tmp, &raw).and_then(|_| std::fs::rename(&tmp, dir.join(READY))).map_err(drop)?;
        Ok(raw)
    }).transpose()?;
    save(dir, "state.json", &state);
    if missed && raw.is_none() { Err(()) } else { Ok(raw) }
}

/// A sign-in page of a hotel network must not replace a list.
fn looks_right(body: &[u8]) -> bool {
    std::str::from_utf8(body).is_ok_and(|t| (t.starts_with('!') || t.starts_with("[Adblock")) && t.lines().count() > 100)
}

fn prepare(texts: Vec<(String, bool)>) -> Vec<u8> {
    let mut set = FilterSet::new(false);
    for (text, trusted) in texts {
        let permissions = if trusted { TRUSTED } else { PermissionMask::default() };
        set.add_filter_list(for_us(&text), ParseOptions { permissions, ..Default::default() });
    }
    Engine::new_with_filter_set(set).serialize()
}

/// Lists hold parts for one kind of browser only, between "!#if" and "!#endif". Keep ours.
fn for_us(text: &str) -> String {
    let is = |word: &str| matches!(word, "env_chromium" | "ext_ublock" | "cap_user_stylesheet" | "true");
    let term = |t: &str| {
        let t = t.trim();
        t.strip_prefix('!').map_or_else(|| is(t), |t| !is(t.trim()))
    };
    let (mut out, mut open) = (String::with_capacity(text.len()), Vec::<bool>::new());
    for line in text.lines() {
        if let Some(c) = line.strip_prefix("!#if ") {
            let c = c.trim().trim_matches(['(', ')']);
            open.push(c.split("||").any(|any| any.split("&&").all(term)));
        } else if line.starts_with("!#else") {
            if let Some(o) = open.last_mut() {
                *o = !*o;
            }
        } else if line.starts_with("!#endif") {
            open.pop();
        } else if !line.starts_with('!') && open.iter().all(|&o| o) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The scripts of scriptlets.js: the text they share, and then name, other names, trusted, code.
fn library() -> (&'static str, Vec<(Vec<&'static str>, bool, &'static str)>) {
    let mut parts = LIBRARY.split("\n/// ").skip(1).filter_map(|p| p.split_once('\n'));
    let kit = parts.next().map_or("", |p| p.1);
    let rest = parts.map(|(head, code)| {
        let mut names: Vec<_> = head.split_whitespace().collect();
        let trusted = names.last() == Some(&"trusted");
        if trusted {
            names.pop();
        }
        (names, trusted, code)
    });
    (kit, rest.collect())
}

/// What stands in for a blocked file that a page cannot do without.
const STANDINS: [(&str, &[&str], MimeType, &[u8]); 5] = [
    ("noop.js", &["noopjs"], MimeType::ApplicationJavascript, b"(() => {})();"),
    ("noop.txt", &["nooptext", "empty"], MimeType::TextPlain, b""),
    ("noop.html", &["noopframe"], MimeType::TextHtml, b"<!DOCTYPE html><title></title>"),
    ("noop.css", &["noopcss"], MimeType::TextCss, b""),
    ("1x1.gif", &["1x1-transparent.gif", "2x2.png", "3x2.png", "32x32.png"], MimeType::ImageGif, b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\0\0\0!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;"),
];

fn use_rules(raw: &[u8]) -> bool {
    let mut e = Engine::default();
    if e.deserialize(raw).is_err() {
        return false;
    }
    let own = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let stubs = library().1.into_iter().filter_map(|(names, trusted, code)| {
        // The engine only has to write down the calls. `script` puts the code in front of them, once.
        let head = code.split_once('(')?.0;
        Some(Resource {
            name: format!("{}.js", names[0]),
            aliases: names[1..].iter().map(|n| format!("{n}.js")).collect(),
            kind: ResourceType::Mime(MimeType::ApplicationJavascript),
            content: BASE64_STANDARD.encode(format!("{head}() {{}}")),
            dependencies: vec![],
            permission: if trusted { TRUSTED } else { Default::default() },
        })
    });
    let files = STANDINS.into_iter().map(|(name, also, kind, body)| Resource {
        name: name.into(),
        aliases: own(also),
        kind: ResourceType::Mime(kind),
        content: BASE64_STANDARD.encode(body),
        dependencies: vec![],
        permission: Default::default(),
    });
    e.use_resources(stubs.chain(files).collect::<Vec<_>>());
    ENGINE.set(Some(e));
    true
}

pub fn loaded() -> bool {
    ENGINE.with_borrow(|e| e.is_some())
}

pub fn is_youtube(host: &str) -> bool {
    ["youtube.com", "youtube-nocookie.com", "youtubekids.com"].iter().any(|d| host.strip_suffix(d).is_some_and(|p| p.is_empty() || p.ends_with('.')))
}

pub enum Verdict {
    Pass,
    Block,
    /// Answer with this instead: its type, and its content.
    Instead(String, Vec<u8>),
}

/// `kind` is the engine's word for what is asked for, such as "script". `page` is the address of the page that asks.
pub fn judge(url: &str, page: &str, kind: &str, method: &str) -> Verdict {
    ENGINE.with_borrow(|e| {
        let (Some(e), Ok(r)) = (e, Request::new(url, page, kind, method)) else { return Verdict::Pass };
        let r = e.check_network_request(&r);
        let instead = r.redirect.as_deref().and_then(|d| d.strip_prefix("data:")?.split_once(";base64,"));
        match instead.and_then(|(kind, b)| Some((kind.to_string(), BASE64_STANDARD.decode(b).ok()?))) {
            Some((kind, body)) => Verdict::Instead(kind, body),
            None if r.should_block() => Verdict::Block,
            None => Verdict::Pass,
        }
    })
}

/// What a page of each host needs: calls to scriptlets, and what to hide. Empty when there is nothing to do.
/// The script checks the host itself, because the engine runs it in every page and frame.
fn script(hosts: &[&str]) -> String {
    let mut cases = String::new();
    ENGINE.with_borrow(|e| {
        let Some(e) = e else { return };
        for h in hosts {
            let r = e.url_cosmetic_resources(&format!("https://{h}/"));
            // Skip the empty functions made by `use_rules`.
            let calls = r.injected_script.find("try {\n").map_or("", |i| &r.injected_script[i..]);
            let mut hide: Vec<_> = r.hide_selectors.iter().collect();
            hide.sort();
            let mut acts: Vec<serde_json::Value> = r.procedural_actions.iter().filter_map(|a| serde_json::from_str(a).ok()).collect();
            acts.sort_by_key(|a| a.to_string());
            if calls.is_empty() && hide.is_empty() && acts.is_empty() && r.generichide {
                continue;
            }
            let json = |v: serde_json::Value| v.to_string();
            cases += &format!("{}: () => {{\n{calls}hide({}, {}, {});\n}},\n", json((*h).into()), json(serde_json::json!(hide)), json(acts.into()), !r.generichide);
        }
    });
    if cases.is_empty() {
        return cases;
    }
    let (kit, all) = library();
    let used: String = all.iter().filter(|(_, _, code)| code.split_once('(').is_some_and(|(f, _)| cases.contains(&format!("\n{}(", f.trim_start_matches("function "))))).map(|x| x.2).collect();
    format!("(() => {{\n'use strict';\nconst todo = {{\n{cases}}}[location.hostname];\nif (!todo) return;\n{kit}\n{}\n{used}\ntodo();\n}})();", include_str!("hide.js"))
}

/// For the other sites, asked for when a page is about to open.
pub fn site_script(host: &str) -> String {
    script(&[host])
}

/// For YouTube, where being too late would show the ad. It is therefore there before any page opens.
pub fn youtube_script() -> String {
    let ads = if loaded() { script(&YOUTUBE) } else { include_str!("youtube.js").into() };
    ads + "\n" + include_str!("note.js")
}

/// The page tells which classes and ids it uses, one per line as ".name" or "#name". Gives back what to hide.
pub fn hide_more(page: &str, names: &str) -> Vec<String> {
    let of = |mark: char| names.lines().filter_map(move |n| n.strip_prefix(mark)).collect::<Vec<_>>();
    ENGINE.with_borrow(|e| {
        let Some(e) = e else { return vec![] };
        let r = e.url_cosmetic_resources(&format!("https://{}/", host_of(page)));
        if r.generichide { vec![] } else { e.hidden_class_id_selectors(of('.'), of('#'), &r.exceptions) }
    })
}

struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// Get a file. `tag` names the copy we have; nothing comes back when that is still the newest.
fn fetch(url: &str, tag: &str) -> Result<Option<(Vec<u8>, String)>, ()> {
    let open = |h: *mut core::ffi::c_void| if h.is_null() { Err(()) } else { Ok(Handle(h)) };
    let (secure, rest) = url.strip_prefix("https://").map(|r| (true, r)).or_else(|| url.strip_prefix("http://").map(|r| (false, r))).ok_or(())?;
    let (host, path) = rest.split_once('/').ok_or(())?;
    let (host, port) = host.split_once(':').map_or(Some((host, if secure { 443 } else { 80 })), |(h, p)| Some((h, p.parse().ok()?))).ok_or(())?;
    unsafe {
        // Nothing about the PC or the person goes along.
        let s = open(WinHttpOpen(w!("filter-list-updater"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 15000, 15000, 30000, 30000).map_err(drop)?;
        let unpack = (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_le_bytes();
        let _ = WinHttpSetOption(Some(s.0), WINHTTP_OPTION_DECOMPRESSION, Some(&unpack));
        let c = open(WinHttpConnect(s.0, &HSTRING::from(host), port, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = open(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), None, None, std::ptr::null(), flags))?;
        let head: Vec<u16> = if tag.is_empty() { vec![] } else { format!("If-None-Match: {tag}\r\n").encode_utf16().collect() };
        WinHttpSendRequest(r.0, (!head.is_empty()).then_some(&head[..]), None, 0, 0, 0).map_err(drop)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(drop)?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut size, std::ptr::null_mut()).map_err(drop)?;
        match status {
            304 => return Ok(None),
            200 => {}
            _ => return Err(()),
        }
        let mut name = [0u16; 256];
        let mut size = size_of_val(&name) as u32;
        let has = WinHttpQueryHeaders(r.0, WINHTTP_QUERY_ETAG, PCWSTR::null(), Some(name.as_mut_ptr() as _), &mut size, std::ptr::null_mut()).is_ok();
        let tag = if has { PWSTR(name.as_mut_ptr()).to_string().unwrap_or_default() } else { String::new() };
        let mut body = vec![];
        loop {
            let (mut part, mut n) = ([0u8; 16384], 0);
            WinHttpReadData(r.0, part.as_mut_ptr() as _, part.len() as u32, &mut n).map_err(drop)?;
            if n == 0 {
                return Ok(Some((body, tag)));
            }
            body.extend_from_slice(&part[..n as usize]);
            if body.len() > MAX_LIST {
                return Err(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(trusted: &str, other: &str) {
        assert!(use_rules(&prepare(vec![(trusted.into(), true), (other.into(), false)])));
    }

    #[test]
    fn requests_are_judged() {
        rules("||ads.test^$script,redirect=noopjs\n", "||track.test^$third-party\n@@||track.test/ok^\n/banner.$image\n");
        let v = |u: &str, k: &str| match judge(u, "https://news.test/a", k, "GET") {
            Verdict::Pass => "pass".to_string(),
            Verdict::Block => "block".into(),
            Verdict::Instead(k, b) => format!("{k} {}", b.len()),
        };
        assert_eq!(v("https://track.test/x", "script"), "block");
        assert_eq!(v("https://track.test/ok", "script"), "pass");
        assert_eq!(v("https://ads.test/x.js", "script"), "application/javascript 13");
        assert_eq!(v("https://news.test/banner.png", "image"), "block");
        assert_eq!(v("https://news.test/banner.png", "script"), "pass");
        assert!(matches!(judge("not an address", "", "script", "GET"), Verdict::Pass));
    }

    #[test]
    fn only_trusted_lists_get_trusted_scripts() {
        rules("a.test##+js(trusted-set, x, 1)\n", "a.test##+js(trusted-set, y, 2)\na.test##+js(set, z, true)\na.test##.promo\n");
        let s = site_script("a.test");
        assert!(s.contains(r#"trustedSet("x", "1")"#) && !s.contains(r#"trustedSet("y""#) && s.contains(r#"setConstant("z", "true")"#));
        assert!(s.contains(r#"[".promo"]"#) && s.contains("function trap(") && !s.contains("function noRtc("));
        assert!(site_script("b.test").contains("hide([], [], true)"));
    }

    #[test]
    fn classes_are_looked_up() {
        rules("quiet.test#@#.ad-box\n@@||off.test^$generichide\n", "##.ad-box\n###ad-top\n");
        assert_eq!(hide_more("https://a.test/", ".x\n.ad-box\n#ad-top").len(), 2);
        assert_eq!(hide_more("https://quiet.test/", ".ad-box").len(), 0);
        assert_eq!(hide_more("https://off.test/", ".ad-box").len(), 0);
    }

    #[test]
    fn parts_for_other_browsers_are_left_out() {
        let t = "! note\na\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_mobile && env_chromium\nd\n!#if cap_html_filtering\ne\n!#endif\n!#endif\n!#if (ext_ublock || adguard)\nf\n!#endif\n";
        assert_eq!(for_us(t), "a\nc\nd\nf\n");
    }

    #[test]
    fn strange_downloads_are_refused() {
        assert!(!looks_right(b"<html>Sign in</html>") && !looks_right(b"! short\n"));
        assert!(looks_right(format!("! Title\n{}", "||a.b^\n".repeat(200)).as_bytes()));
    }

    #[test]
    fn youtube_names() {
        assert!(is_youtube("www.youtube.com") && is_youtube("youtube.com") && !is_youtube("notyoutube.com"));
    }
}
