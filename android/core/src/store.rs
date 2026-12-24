//! The address parser, and the short list of ad and tracker hosts that works before the filter lists are there.

pub const ENGINES: [(&str, &str); 5] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Startpage", "https://www.startpage.com/do/search?q="),
];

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
    if low == "about:blank" || ["http://", "https://"].iter().any(|p| low.starts_with(p)) {
        return t.into();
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
            ("rice price", "https://www.google.com/search?q=rice+price"),
            ("münchen.de", "https://münchen.de"),
        ] {
            assert_eq!(resolve(i, 0), o);
        }
        for s in ["3.14", "a..b", "javascript:alert(1)", "file:///x", "node.js:abc", "what?", ".com"] {
            assert!(resolve(s, 0).starts_with("https://www.google.com/search"), "{s}");
        }
        assert!(resolve("x", 99).starts_with(ENGINES[4].1));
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
}
