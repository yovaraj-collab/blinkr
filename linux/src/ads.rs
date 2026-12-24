//! Ad blocking the way Brave does it: Brave's engine (the `adblock` crate) with the community's filter lists.
//! The lists are downloaded into the data folder and refreshed while the browser runs, so a change on a site
//! can be answered without a new version of the app. Until the first download, `store::BLOCKED` and
//! `youtube.js` do a simpler job.
//! What may be loaded is decided inside the web engine: the rules are translated for it once, see `web::Shield`. What a page
//! hides, and the scripts a page gets, are looked up here.
use crate::store::{host_of, load, now, save, BLOCKED};
use adblock::lists::{FilterSet, ParseOptions, RuleTypes};
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use adblock::Engine;
use base64::prelude::{Engine as _, BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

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
const MAX_LIST: u64 = 32 << 20;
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
    /// How many rules the web engine got.
    #[serde(default)]
    rules: usize,
}

/// New rules: for this engine, and as text for the web engine.
pub struct Rules { ready: Vec<u8>, web: Vec<u8> }

/// Keeps the lists fresh. Files are read and lists prepared on a thread of their own.
pub struct Keeper {
    dir: PathBuf,
    first: Option<JoinHandle<Option<Vec<u8>>>>,
    job: Option<JoinHandle<Result<Option<Rules>, ()>>>,
    tried: Option<Instant>,
    pub failed: bool,
    checked: u64,
    pub rules: usize,
}

impl Keeper {
    pub fn new(dir: &Path) -> Self {
        let dir = dir.join("Filters");
        let state: State = load(&dir, "state.json").unwrap_or_default();
        let file = dir.join(READY);
        let first = (state.app == env!("CARGO_PKG_VERSION")).then(|| std::thread::spawn(move || std::fs::read(file).ok()));
        Self { dir, first, job: None, tried: None, failed: false, checked: state.checked, rules: state.rules }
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
            self.job = Some(std::thread::spawn(move || {
                let r = update(&dir);
                // Do not wait for the next tick to use them. The thread is all but done when the window hears of it.
                gtk::glib::timeout_add_once(Duration::from_millis(50), || crate::app::dispatch(crate::app::Ev::Tick));
                r
            }));
        }
    }

    /// The web engine cannot use what was prepared for it, so have it all made again from the lists.
    pub fn redo(&mut self) {
        let _ = std::fs::remove_file(self.dir.join(READY));
        self.refresh(true);
    }

    /// New rules, when there are any. This engine uses them already; the rest is for the web engine.
    pub fn poll(&mut self) -> Option<Vec<u8>> {
        if !self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return None;
        }
        let r = self.job.take().and_then(|j| j.join().ok()).unwrap_or(Err(()));
        self.failed = r.is_err();
        if r.is_ok() {
            self.checked = now();
        }
        let new = r.ok().flatten()?;
        self.first = None;
        self.rules = load::<State>(&self.dir, "state.json").map_or(0, |s| s.rules);
        use_rules(&new.ready).then_some(new.web)
    }
}

/// Fetch what changed. Gives back the prepared rules when they are new.
fn update(dir: &Path) -> Result<Option<Rules>, ()> {
    std::fs::create_dir_all(dir).map_err(drop)?;
    let old: State = load(dir, "state.json").unwrap_or_default();
    let mut missed = false;
    let mut state = State { app: env!("CARGO_PKG_VERSION").into(), checked: now(), tags: old.tags, rules: old.rules };
    let mut stale = old.app != state.app || !dir.join(READY).exists();
    let base = std::env::var("BROWSER_FILTER_LISTS").unwrap_or_else(|_| FROM.into());
    for (file, from, _) in LISTS {
        let have = dir.join(file);
        let tag = state.tags.get(file).filter(|_| have.exists()).cloned().unwrap_or_default();
        let (body, tag) = match crate::net::fetch(&format!("{base}{from}"), &tag, MAX_LIST) {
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
        save(dir, "state.json", &State { tags: state.tags.clone(), ..Default::default() });
        stale = true;
    }
    let raw = stale.then(|| -> Result<_, ()> {
        let mut texts = vec![];
        for (file, _, trusted) in LISTS {
            texts.push((std::fs::read_to_string(dir.join(file)).map_err(drop)?, trusted));
        }
        let (web, n) = for_web(&texts)?;
        state.rules = n;
        let ready = prepare(texts);
        let tmp = dir.join("engine.tmp");
        std::fs::write(&tmp, &ready).and_then(|_| std::fs::rename(&tmp, dir.join(READY))).map_err(drop)?;
        Ok(Rules { ready, web })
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
        // The web engine has the rules about loading. Only those that switch hiding off for a page matter here too.
        let rest: String = for_us(&text).lines().filter(|l| ["##", "#@#", "#?#", "hide"].iter().any(|m| l.contains(m))).flat_map(|l| [l, "\n"]).collect();
        set.add_filter_list(rest, ParseOptions { permissions, ..Default::default() });
    }
    Engine::new_with_filter_set(set).serialize()
}

/// The web engine takes this many rules at most.
const MOST: usize = 150_000;

/// The rules about what may be loaded, in the form the web engine understands, and their number.
fn for_web(texts: &[(String, bool)]) -> Result<(Vec<u8>, usize), ()> {
    let mut set = FilterSet::new(true); // "true" keeps the text of each rule, which the translation needs
    for (text, _) in texts {
        set.add_filter_list(for_us(text), ParseOptions { rule_types: RuleTypes::NetworkOnly, ..Default::default() });
    }
    let (mut rules, _) = set.into_content_blocking()?;
    // Exceptions come last, and they matter most. A shorter list keeps those.
    let extra = rules.len().saturating_sub(MOST);
    rules.drain(..extra);
    let n = rules.len();
    Ok((serde_json::to_vec(&rules).map_err(drop)?, n))
}

/// The same, for the time before the lists have been downloaded.
pub fn first_rules() -> Vec<u8> {
    let rule = |h: &str| serde_json::json!({
        "trigger": { "url-filter": format!("^[^:]+:(//)?([^/]+\\.)?{}[/:]", h.replace('.', "\\.")), "load-type": ["third-party"] },
        "action": { "type": "block" },
    });
    serde_json::Value::Array(BLOCKED.iter().map(|h| rule(h)).collect()).to_string().into_bytes()
}

/// Lists hold parts for one kind of browser only, between "!#if" and "!#endif". Keep ours.
fn for_us(text: &str) -> String {
    let is = |word: &str| matches!(word, "env_safari" | "ext_ublock" | "cap_user_stylesheet" | "true");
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

fn use_rules(raw: &[u8]) -> bool {
    let mut e = Engine::default();
    if e.deserialize(raw).is_err() {
        return false;
    }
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
    e.use_resources(stubs.collect::<Vec<_>>());
    ENGINE.set(Some(e));
    true
}

pub fn loaded() -> bool {
    ENGINE.with_borrow(|e| e.is_some())
}

pub fn is_youtube(host: &str) -> bool {
    ["youtube.com", "youtube-nocookie.com", "youtubekids.com"].iter().any(|d| host.strip_suffix(d).is_some_and(|p| p.is_empty() || p.ends_with('.')))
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
    ads + "\n" + include_str!("start.js") + "\n" + include_str!("note.js")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(trusted: &str, other: &str) {
        assert!(use_rules(&prepare(vec![(trusted.into(), true), (other.into(), false)])));
    }

    #[test]
    fn rules_are_translated_for_the_web_engine() {
        let (raw, n) = for_web(&[("||ads.test^$script,redirect=noopjs\n@@||track.test/ok^\n".into(), true), ("||track.test^$third-party\nnews.test##.promo\n".into(), false)]).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!((n, v.as_array().unwrap().len()), (3, 3));
        assert_eq!(v[2]["action"]["type"], "ignore-previous-rules");
        let first: serde_json::Value = serde_json::from_slice(&first_rules()).unwrap();
        assert_eq!(first[0]["trigger"]["url-filter"], "^[^:]+:(//)?([^/]+\\.)?doubleclick\\.net[/:]");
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
        let t = "! note\na\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_mobile && env_safari\nd\n!#if cap_html_filtering\ne\n!#endif\n!#endif\n!#if (ext_ublock || adguard)\nf\n!#endif\n";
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
