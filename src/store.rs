//! Everything kept on disk, the address parser, and the ad and tracker list.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const NAME: &str = env!("BRAND_NAME");
pub const HISTORY_MAX: usize = 4000;

pub const ENGINES: [(&str, &str); 5] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Startpage", "https://www.startpage.com/do/search?q="),
];

/// Name, what it is good for, and its DNS-over-HTTPS address. The first follows Windows, the last is typed in.
pub const DNS: [(&str, &str, &str); 16] = [
    ("System", "Follows Windows", ""),
    ("Cloudflare", "1.1.1.1, no filter", "https://cloudflare-dns.com/dns-query"),
    ("Google", "8.8.8.8, no filter", "https://dns.google/dns-query"),
    ("Quad9", "9.9.9.9, blocks harmful sites", "https://dns.quad9.net/dns-query"),
    ("OpenDNS", "Cisco, 208.67.222.222, blocks phishing", "https://doh.opendns.com/dns-query"),
    ("AdGuard", "94.140.14.14, blocks ads and trackers", "https://dns.adguard-dns.com/dns-query"),
    ("NextDNS", "45.90.28.0, basic service", "https://chromium.dns.nextdns.io"),
    ("Control D", "76.76.2.0, no filter", "https://freedns.controld.com/p0"),
    ("CleanBrowsing", "185.228.168.9, blocks harmful sites", "https://doh.cleanbrowsing.org/doh/security-filter/"),
    ("AliDNS", "Alibaba, 223.5.5.5", "https://dns.alidns.com/dns-query"),
    ("Yandex", "77.88.8.8, basic mode, no filter", "https://common.dot.dns.yandex.net/dns-query"),
    ("DNS.SB", "185.222.222.222, no filter", "https://doh.dns.sb/dns-query"),
    ("Gcore", "95.85.95.85", "https://gcoredns.com/dns-query"),
    ("Cloudflare Family", "1.1.1.3, blocks malware, blocks adult sites", "https://family.cloudflare-dns.com/dns-query"),
    ("CleanBrowsing Family", "185.228.168.168, blocks adult sites", "https://doh.cleanbrowsing.org/doh/family-filter/"),
    ("Custom", "Your own server", ""),
];
pub const DNS_OWN: usize = DNS.len() - 1;
/// AdGuard, until something else is chosen.
pub const DNS_START: usize = 5;

mod dns_name {
    use super::DNS;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(n: &usize, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(DNS[(*n).min(DNS.len() - 1)].0)
    }
    /// A name that is not in the list means System.
    pub fn deserialize<'a, D: Deserializer<'a>>(d: D) -> Result<usize, D::Error> {
        let name = String::deserialize(d)?;
        Ok(DNS.iter().position(|e| e.0 == name).unwrap_or(0))
    }
}

/// Complete a typed DNS-over-HTTPS address. "1.1.1.1" or "dns.example" alone get the usual path.
pub fn doh_address(t: &str) -> Option<String> {
    let t = t.trim();
    let rest = t.strip_prefix("https://").unwrap_or(t);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let name = host.split_once(':').map_or(host, |(h, _)| h);
    let port_ok = host.split_once(':').is_none_or(|(_, p)| p.parse::<u16>().is_ok_and(|p| p > 0));
    let good = port_ok
        && name.contains('.')
        && name.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && path.bytes().all(|b| b.is_ascii_graphic());
    good.then(|| format!("https://{host}/{}", if path.is_empty() { "dns-query" } else { path }))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: usize,
    pub block: bool,
    /// Take ads out of YouTube.
    pub youtube: bool,
    /// Minutes before a tab you are not using goes to sleep. 0 = never.
    pub sleep_min: u64,
    pub restore: bool,
    /// 0 = follow Windows, 1 = dark, 2 = light.
    pub mode: u8,
    pub accent: usize,
    /// Tabs in a sidebar instead of across the top.
    pub tabs_side: bool,
    /// Sidebar collapsed to icons.
    pub rail: bool,
    /// Position in `DNS` (saved by name, so the list can change), and the address typed for the last entry.
    #[serde(with = "dns_name")]
    pub dns: usize,
    pub dns_own: String,
    /// Let the engine offer to save passwords.
    pub passwords: bool,
    /// Position in `scene::WALLS`.
    pub wall: usize,
    pub marks_bar: bool,
    /// The Home button opens `home_url` instead of our own page.
    pub home_site: bool,
    pub home_url: String,
    /// MB. Above it, tabs in the background go to sleep at once. 0 = off.
    pub mem_limit: u64,
    /// Minutes before an idle tab is dropped from memory. 0 = never.
    pub drop_min: u64,
    /// Minutes a Blink tab lives.
    pub blink_min: u64,
    /// For the greeting on the home page.
    pub name: String,
    /// The first-time tour has been seen.
    pub toured: bool,
    /// Which set of defaults these settings were made with. Files from before 0.6.0 do not say.
    #[serde(default)]
    pub rev: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: 0, block: true, youtube: true, sleep_min: 5, restore: true, mode: 0, accent: 0, tabs_side: false, rail: false, dns: DNS_START, dns_own: String::new(), passwords: false,
            wall: 1, marks_bar: true, home_site: true, home_url: HOME_START.into(), mem_limit: 800, drop_min: 0, blink_min: 10, name: String::new(), toured: false, rev: 1,
        }
    }
}

/// What the Home button opens until something else is chosen.
pub const HOME_START: &str = "https://www.google.com/";

impl Settings {
    /// Bring settings from an older version up to the present defaults, once.
    pub fn upgrade(&mut self) {
        if self.rev == 0 && !self.home_site && self.home_url.is_empty() {
            (self.home_site, self.home_url) = (true, HOME_START.into());
        }
        self.rev = 1;
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DlDone {
    pub path: String,
    pub url: String,
    pub bytes: u64,
    pub time: u64,
    pub note: String,
}

#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<Mark>,
    pub active: usize,
}

/// left, top, right, bottom, maximised
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place(pub i32, pub i32, pub i32, pub i32, pub bool);

fn writable(d: &Path) -> bool {
    let probe = d.join(format!(".probe-{}", std::process::id()));
    std::fs::create_dir_all(d).is_ok() && std::fs::write(&probe, b"").is_ok() && std::fs::remove_file(&probe).is_ok()
}

/// Portable first: a "<Name> Data" folder beside the exe. If that place is read-only
/// (Program Files, a locked USB stick), fall back to the user's local app data.
pub fn data_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(format!("{NAME} Data"))));
    match beside {
        Some(d) if writable(&d) => d,
        _ => {
            let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join(NAME);
            let _ = std::fs::create_dir_all(&local);
            local
        }
    }
}

/// The engine folder of a private window. It lives only as long as this value.
pub struct PrivateDir {
    pub path: PathBuf,
    alive: Option<std::fs::File>,
}

const ALIVE: &str = "in-use";

impl PrivateDir {
    pub fn new(dir: &Path) -> std::io::Result<Self> {
        let path = dir.join(format!("Private-{}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0); // nobody else can open or delete it
        let alive = Some(o.open(path.join(ALIVE))?);
        Ok(Self { path, alive })
    }
    /// Remove what a private window left behind when it could not clean up, such as after a power cut.
    pub fn sweep(dir: &Path) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("Private-") {
                let gone = match std::fs::remove_file(e.path().join(ALIVE)) {
                    Err(x) => x.kind() == std::io::ErrorKind::NotFound,
                    Ok(()) => true,
                };
                if gone {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        self.alive = None;
        // The engine needs a moment to let go of its files.
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

pub fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let path = dir.join(name);
    let raw = std::fs::read(&path).ok()?;
    serde_json::from_slice(&raw)
        .map_err(|_| {
            // Keep a damaged file instead of overwriting it with defaults.
            let _ = std::fs::rename(&path, dir.join(format!("{name}.damaged")));
        })
        .ok()
}

/// Write to a temporary file, then swap it in, so a crash cannot leave half a file.
pub fn save<T: Serialize + ?Sized>(dir: &Path, name: &str, v: &T) -> bool {
    let tmp = dir.join(format!("{name}.tmp"));
    serde_json::to_vec(v).is_ok_and(|raw| std::fs::write(&tmp, raw).is_ok() && std::fs::rename(&tmp, dir.join(name)).is_ok())
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn encode_query(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        match b {
            b' ' => out.push('+'),
            _ if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
        out
    })
}

/// Turn what was typed into an address, or into a search when it does not look like one.
pub fn resolve(input: &str, engine: usize) -> String {
    let t = input.trim();
    let low = t.to_ascii_lowercase();
    if low == "about:blank" || ["http://", "https://", "file:///", "view-source:"].iter().any(|p| low.starts_with(p)) {
        return t.into();
    }
    let b = t.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return format!("file:///{}", t.replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23"));
    }
    let head = t.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = head.rsplit_once(':').map_or((head, None), |(h, p)| (h, Some(p)));
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
    if port_ok && !t.contains(char::is_whitespace) {
        if host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok() {
            return format!("http://{t}");
        }
        let labels: Vec<&str> = host.split('.').collect();
        let clean = labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'));
        let tld = labels.last().copied().unwrap_or("");
        if labels.len() > 1 && clean && (tld.starts_with("xn--") || tld.chars().count() > 1 && tld.chars().all(char::is_alphabetic)) {
            return format!("https://{t}");
        }
    }
    format!("{}{}", ENGINES[engine.min(ENGINES.len() - 1)].1, encode_query(t))
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let auth = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = auth.rsplit_once('@').map_or(auth, |x| x.1);
    if host.starts_with('[') {
        return host.split_inclusive(']').next().unwrap_or(host);
    }
    host.split(':').next().unwrap_or("")
}

/// Bookmarks first, then recent history, without repeats.
pub fn suggest(q: &str, marks: &[Mark], history: &[Visit], max: usize) -> Vec<Mark> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<Mark> = vec![];
    if q.is_empty() {
        return out;
    }
    let all = marks.iter().map(|m| (&m.url, &m.title)).chain(history.iter().rev().map(|v| (&v.url, &v.title)));
    for (url, title) in all {
        if (url.to_lowercase().contains(&q) || title.to_lowercase().contains(&q)) && !out.iter().any(|o| o.url == *url) {
            out.push(Mark { url: url.clone(), title: title.clone() });
            if out.len() == max {
                break;
            }
        }
    }
    out
}

/// Where Chromium browsers keep their profiles, under the local or the roaming app data folder.
const OTHERS: [(&str, bool, &str); 6] = [
    ("Google Chrome", true, "Google/Chrome/User Data"),
    ("Microsoft Edge", true, "Microsoft/Edge/User Data"),
    ("Brave", true, "BraveSoftware/Brave-Browser/User Data"),
    ("Vivaldi", true, "Vivaldi/User Data"),
    ("Opera", false, "Opera Software/Opera Stable"),
    ("Opera GX", false, "Opera Software/Opera GX Stable"),
];

/// Bookmarks of other browsers on this PC, one entry for each profile that has any. Their files are only read.
pub fn other_marks() -> Vec<(String, Vec<Mark>)> {
    let base = |local| std::env::var_os(if local { "LOCALAPPDATA" } else { "APPDATA" }).map(PathBuf::from);
    OTHERS.iter().filter_map(|&(name, local, path)| Some(marks_under(name, &base(local)?.join(path)))).flatten().collect()
}

fn marks_under(name: &str, root: &Path) -> Vec<(String, Vec<Mark>)> {
    let mut dirs = vec![root.to_path_buf()];
    dirs.extend(std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("Bookmarks").is_file()));
    dirs.sort();
    let mut out: Vec<(String, Vec<Mark>)> = vec![];
    for d in dirs {
        let Some(v) = std::fs::read(d.join("Bookmarks")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let mut found = vec![];
        for part in ["bookmark_bar", "other", "synced"] {
            collect_marks(&v["roots"][part], &mut found, 0);
        }
        if !found.is_empty() {
            let profile = d.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((if out.is_empty() { name.into() } else { format!("{name} ({profile})") }, found));
        }
    }
    out
}

fn collect_marks(v: &serde_json::Value, out: &mut Vec<Mark>, depth: u32) {
    if let Some(u) = v["url"].as_str().filter(|u| u.starts_with("http")) {
        let title = v["name"].as_str().filter(|t| !t.is_empty()).unwrap_or(u);
        out.push(Mark { url: u.into(), title: title.into() });
    }
    if depth < 40 {
        v["children"].as_array().into_iter().flatten().for_each(|c| collect_marks(c, out, depth + 1));
    }
}

pub fn size_text(b: u64) -> String {
    const U: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} bytes");
    }
    let (mut v, mut i) = (b as f64 / 1024.0, 0);
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    if v < 10.0 { format!("{v:.1} {}", U[i]) } else { format!("{v:.0} {}", U[i]) }
}

/// Ad networks and trackers loaded by other sites. Matched on the host and its subdomains.
pub const BLOCKED: &[&str] = &[
    // ad serving and exchanges
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "googletagservices.com", "2mdn.net",
    "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "criteo.com", "criteo.net", "taboola.com", "outbrain.com",
    "rubiconproject.com", "pubmatic.com", "openx.net", "casalemedia.com", "indexww.com", "contextweb.com", "lijit.com",
    "sonobi.com", "adform.net", "smartadserver.com", "bidswitch.net", "yieldmo.com", "sharethrough.com", "3lift.com",
    "teads.tv", "mgid.com", "revcontent.com", "media.net", "adroll.com", "gumgum.com", "improvedigital.com", "onetag.com",
    "smaato.net", "inmobi.com", "applovin.com", "serving-sys.com", "advertising.com", "ads.yahoo.com", "ads-twitter.com",
    "ads.linkedin.com", "yieldlab.net", "adkernel.com", "undertone.com", "zemanta.com", "admixer.net", "emxdgt.com",
    // pop-ups
    "propellerads.com", "popads.net", "popcash.net", "adsterra.com", "exoclick.com", "hilltopads.net", "clickadu.com",
    // tracking and analytics
    "google-analytics.com", "googletagmanager.com", "scorecardresearch.com", "quantserve.com", "moatads.com", "hotjar.com",
    "mouseflow.com", "fullstory.com", "crazyegg.com", "chartbeat.com", "demdex.net", "bluekai.com", "crwdcntrl.net",
    "agkn.com", "rlcdn.com", "everesttech.net", "tapad.com", "liadm.com", "id5-sync.com", "mixpanel.com", "amplitude.com",
    "segment.io", "heapanalytics.com", "clarity.ms", "mc.yandex.ru", "analytics.tiktok.com", "bat.bing.com", "nr-data.net",
    "parsely.com", "permutive.com", "krxd.net", "eyeota.net", "exelator.com", "adsafeprotected.com", "doubleverify.com",
];

pub fn is_blocked(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    BLOCKED.iter().any(|d| host.strip_suffix(d).is_some_and(|p| p.is_empty() || p.ends_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_searches() {
        for (i, o) in [
            ("example.com", "https://example.com"),
            (" https://a.b/c ", "https://a.b/c"),
            ("localhost:3000/x", "http://localhost:3000/x"),
            ("192.168.1.1", "http://192.168.1.1"),
            ("shop.co.uk/find?q=a b", "https://www.google.com/search?q=shop.co.uk%2Ffind%3Fq%3Da+b"),
            ("shop.co.uk/find?q=a", "https://shop.co.uk/find?q=a"),
            ("C:\\a b\\x.html", "file:///C:/a%20b/x.html"),
            ("rice price", "https://www.google.com/search?q=rice+price"),
            ("münchen.de", "https://münchen.de"),
        ] {
            assert_eq!(resolve(i, 0), o);
        }
        for s in ["3.14", "a..b", "javascript:alert(1)", "node.js:abc", "what?", ".com"] {
            assert!(resolve(s, 0).starts_with("https://www.google.com/search"), "{s}");
        }
        assert!(resolve("x", 99).starts_with(ENGINES[4].1));
    }

    #[test]
    fn other_browsers_bookmarks() {
        let d = std::env::temp_dir().join(format!("browser-marks-{}", std::process::id()));
        let file = r#"{"roots":{"bookmark_bar":{"children":[{"name":"A","url":"https://a.b/"},{"name":"F","children":[{"name":"","url":"https://c.d/"},{"name":"x","url":"javascript:1"}]}]},"other":{"children":[]}}}"#;
        for p in ["Default", "Profile 1"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
            std::fs::write(d.join(p).join("Bookmarks"), file).unwrap();
        }
        let v = marks_under("Chrome", &d);
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Chrome", "Chrome (Profile 1)"]);
        assert_eq!(v[0].1, [Mark { url: "https://a.b/".into(), title: "A".into() }, Mark { url: "https://c.d/".into(), title: "https://c.d/".into() }]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(marks_under("Chrome", &d).is_empty());
    }

    #[test]
    fn dns_is_saved_by_name() {
        let set = Settings { dns: 5, ..Default::default() };
        let text = serde_json::to_string(&set).unwrap();
        assert!(text.contains("\"dns\":\"AdGuard\""), "{text}");
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap().dns, 5);
        assert_eq!(serde_json::from_str::<Settings>("{\"dns\":\"Gone\"}").unwrap().dns, 0);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().dns, DNS_START);
        assert_eq!(DNS[DNS_START].0, "AdGuard");
    }

    #[test]
    fn older_settings_get_the_new_home_once() {
        let up = |s: &str| {
            let mut v: Settings = serde_json::from_str(s).unwrap();
            v.upgrade();
            (v.home_site, v.home_url)
        };
        assert_eq!(up(r#"{"home_site":false,"home_url":""}"#), (true, HOME_START.into()));
        assert_eq!(up(r#"{"home_site":true,"home_url":"https://a.b/"}"#), (true, "https://a.b/".into()));
        assert_eq!(up(r#"{"home_site":false,"home_url":"https://a.b/"}"#), (false, "https://a.b/".into()));
        assert_eq!(up(r#"{"home_site":false,"home_url":"","rev":1}"#), (false, String::new()));
    }

    #[test]
    fn dns_addresses() {
        for (i, o) in [
            ("1.1.1.1", "https://1.1.1.1/dns-query"),
            (" https://dns.nextdns.io/abc123 ", "https://dns.nextdns.io/abc123"),
            ("dns.google/", "https://dns.google/dns-query"),
            ("127.0.0.1:8443/dns-query{?dns}", "https://127.0.0.1:8443/dns-query{?dns}"),
        ] {
            assert_eq!(doh_address(i).as_deref(), Some(o));
        }
        for s in ["", "http://dns.google/dns-query", "https://", "not an address", "a.b:x/", "a..b", "dns.google/a b"] {
            assert_eq!(doh_address(s), None, "{s}");
        }
        for d in &DNS[1..DNS_OWN] {
            assert!(d.2.starts_with("https://") && doh_address(d.2).is_some(), "{}", d.0); // used as written, a path is optional
        }
    }

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://u:p@a.com:81/x?y@z"), "a.com");
        assert_eq!(host_of("http://[::1]:80/"), "[::1]");
        assert_eq!(host_of("about:blank"), "");
    }

    #[test]
    fn blocks_only_the_right_hosts() {
        assert!(is_blocked("https://ad.doubleclick.net/x") && is_blocked("https://DoubleClick.net"));
        for u in ["https://notdoubleclick.net/", "https://example.com/?u=https://ad.doubleclick.net/", "https://doubleclick.net@example.com/"] {
            assert!(!is_blocked(u), "{u}");
        }
    }

    #[test]
    fn suggestions_have_no_repeats() {
        let m = [Mark { url: "https://y.com/".into(), title: "Yes".into() }];
        let v = |u: &str| Visit { url: u.into(), title: "yes".into(), time: 0 };
        let h = [v("https://y.com/"), v("https://z.com/")];
        assert_eq!(suggest("YES", &m, &h, 9).len(), 2);
        assert_eq!(suggest("yes", &m, &h, 1).len(), 1);
        assert!(suggest(" ", &m, &h, 9).is_empty());
    }

    #[test]
    fn save_load_and_damaged_files() {
        let d = std::env::temp_dir().join(format!("browser-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(save(&d, "s.json", &Settings { engine: 2, ..Default::default() }));
        assert_eq!(load::<Settings>(&d, "s.json").unwrap().engine, 2);
        std::fs::write(d.join("s.json"), "{\"engine\":").unwrap();
        assert!(load::<Settings>(&d, "s.json").is_none() && d.join("s.json.damaged").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn private_folder_is_removed_and_live_ones_are_kept() {
        let d = std::env::temp_dir().join(format!("browser-private-{}", std::process::id()));
        let left = d.join("Private-0");
        std::fs::create_dir_all(&left).unwrap();
        std::fs::write(left.join("cookies"), "x").unwrap();
        let p = PrivateDir::new(&d).unwrap();
        PrivateDir::sweep(&d);
        assert!(!left.exists() && p.path.exists());
        let path = p.path.clone();
        drop(p);
        assert!(!path.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(500), "500 bytes");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(50 << 20), "50 MB");
    }
}
