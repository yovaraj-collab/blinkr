//! Ad blocking the way Brave does it: Brave's engine (the `adblock` crate) with the community's filter lists.
//! Filters.kt downloads the lists. This prepares them and answers questions about requests and pages.
//! Until the first download, `store::BLOCKED` and `youtube.js` do a simpler job.
use crate::store::{host_of, is_blocked};
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use adblock::Engine;
use base64::prelude::{Engine as _, BASE64_STANDARD};
use std::path::Path;
use std::sync::RwLock;

/// The files Filters.kt keeps, and whether their rules may use the scripts marked "trusted" in scriptlets.js.
/// Those can change what a site runs, so only uBlock Origin's own lists get them, as in Brave.
const LISTS: [(&str, bool); 6] = [
    ("ublock-ads.txt", true),
    ("ublock-quick-fixes.txt", true),
    ("ublock-unbreak.txt", true),
    ("ublock-privacy.txt", true),
    ("easylist.txt", false),
    ("easyprivacy.txt", false),
];
const TRUSTED: PermissionMask = PermissionMask::from_bits(1);
/// The lists, made ready for the engine. Reading this takes milliseconds, the lists themselves much longer.
const READY: &str = "engine.dat";
const LIBRARY: &str = include_str!("scriptlets.js");
const YOUTUBE: [&str; 7] = ["www.youtube.com", "m.youtube.com", "music.youtube.com", "tv.youtube.com", "www.youtube-nocookie.com", "www.youtubekids.com", "youtube.com"];

static ENGINE: RwLock<Option<Engine>> = RwLock::new(None);

fn with<T>(f: impl FnOnce(Option<&Engine>) -> T) -> T {
    f(ENGINE.read().unwrap_or_else(|e| e.into_inner()).as_ref())
}

/// Use the rules prepared last time.
pub fn open(dir: &Path) -> bool {
    std::fs::read(dir.join(READY)).is_ok_and(|raw| use_rules(&raw))
}

/// Prepare the downloaded lists, keep the result for next time, and use it.
pub fn build(dir: &Path) -> bool {
    let texts: Option<Vec<_>> = LISTS.iter().map(|(file, trusted)| Some((std::fs::read_to_string(dir.join(file)).ok()?, *trusted))).collect();
    let Some(texts) = texts else { return false };
    let raw = prepare(texts);
    let tmp = dir.join("engine.tmp");
    std::fs::write(&tmp, &raw).and_then(|_| std::fs::rename(&tmp, dir.join(READY))).is_ok() && use_rules(&raw)
}

/// A sign-in page of a hotel network must not replace a list.
pub fn looks_right(body: &[u8]) -> bool {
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
    let is = |word: &str| matches!(word, "env_chromium" | "env_mobile" | "ext_ublock" | "cap_user_stylesheet" | "true");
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
    *ENGINE.write().unwrap_or_else(|e| e.into_inner()) = Some(e);
    true
}

pub fn loaded() -> bool {
    with(|e| e.is_some())
}

pub enum Verdict {
    Pass,
    Block,
    /// Answer with this instead: its type, and its content.
    Instead(String, Vec<u8>),
}

/// `kind` is the engine's word for what is asked for, such as "script". `page` is the address of the page that asks.
pub fn judge(url: &str, page: &str, kind: &str, method: &str) -> Verdict {
    with(|e| {
        let Some(e) = e else { return if is_blocked(url) { Verdict::Block } else { Verdict::Pass } };
        let Ok(r) = Request::new(url, page, kind, method) else { return Verdict::Pass };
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
    with(|e| {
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
    [ads.as_str(), include_str!("start.js"), include_str!("note.js")].join("\n")
}

/// The page tells which classes and ids it uses, one per line as ".name" or "#name". Gives back what to hide.
pub fn hide_more(page: &str, names: &str) -> Vec<String> {
    let of = |mark: char| names.lines().filter_map(move |n| n.strip_prefix(mark)).collect::<Vec<_>>();
    with(|e| {
        let Some(e) = e else { return vec![] };
        let r = e.url_cosmetic_resources(&format!("https://{}/", host_of(page)));
        if r.generichide { vec![] } else { e.hidden_class_id_selectors(of('.'), of('#'), &r.exceptions) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine is shared, so these tests take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn rules(trusted: &str, other: &str) {
        assert!(use_rules(&prepare(vec![(trusted.into(), true), (other.into(), false)])));
    }

    #[test]
    fn phone_site_is_asked_without_ads() {
        // With lists or without them, because those cover only the computer site.
        assert!(youtube_script().contains("adPlaybackContext"));
    }

    #[test]
    fn requests_are_judged() {
        let _turn = TURN.lock();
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
        let _turn = TURN.lock();
        rules("a.test##+js(trusted-set, x, 1)\n", "a.test##+js(trusted-set, y, 2)\na.test##+js(set, z, true)\na.test##.promo\n");
        let s = site_script("a.test");
        assert!(s.contains(r#"trustedSet("x", "1")"#) && !s.contains(r#"trustedSet("y""#) && s.contains(r#"setConstant("z", "true")"#));
        assert!(s.contains(r#"[".promo"]"#) && s.contains("function trap(") && !s.contains("function noRtc("));
        assert!(site_script("b.test").contains("hide([], [], true)"));
    }

    #[test]
    fn classes_are_looked_up() {
        let _turn = TURN.lock();
        rules("quiet.test#@#.ad-box\n@@||off.test^$generichide\n", "##.ad-box\n###ad-top\n");
        assert_eq!(hide_more("https://a.test/", ".x\n.ad-box\n#ad-top").len(), 2);
        assert_eq!(hide_more("https://quiet.test/", ".ad-box").len(), 0);
        assert_eq!(hide_more("https://off.test/", ".ad-box").len(), 0);
    }

    #[test]
    fn parts_for_other_browsers_are_left_out() {
        let t = "! note\na\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_firefox && env_chromium\nd\n!#if cap_html_filtering\ne\n!#endif\n!#endif\n!#if (ext_ublock || adguard)\nf\n!#endif\n";
        assert_eq!(for_us(t), "a\nc\nd\nf\n");
    }

    #[test]
    fn strange_downloads_are_refused() {
        assert!(!looks_right(b"<html>Sign in</html>") && !looks_right(b"! short\n"));
        assert!(looks_right(format!("! Title\n{}", "||a.b^\n".repeat(200)).as_bytes()));
    }
}
