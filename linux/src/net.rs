//! Everything the app itself does on the network: looking up addresses with the chosen DNS service, the small proxy
//! that makes the web engine use it, and fetching files.
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

static KNOWN: Mutex<Option<HashMap<String, (Vec<IpAddr>, Instant)>>> = Mutex::new(None);
/// Address of the DNS-over-HTTPS service. Empty: the computer's own DNS.
static SERVICE: RwLock<String> = RwLock::new(String::new());
/// Goes up when the DNS changes. Connections made before that are closed.
static AGE: AtomicU32 = AtomicU32::new(0);
static PORT: AtomicU16 = AtomicU16::new(0);
/// The DNS service itself could not be reached the last time.
static SILENT: AtomicBool = AtomicBool::new(false);
/// Names that turned out not to exist, and when that was.
static GONE: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Look names up with this service from now on. Empty: with the computer's own DNS.
pub fn use_dns(url: &str) {
    *SERVICE.write().unwrap_or_else(|e| e.into_inner()) = url.into();
    *lock(&KNOWN) = None;
    lock(&GONE).clear();
    SILENT.store(false, SeqCst);
    AGE.fetch_add(1, SeqCst);
}

/// The DNS service did not answer when it was last asked.
pub fn silent() -> bool {
    SILENT.load(SeqCst)
}
/// This name was just looked up, and there is no such site.
pub fn gone(host: &str) -> bool {
    lock(&GONE).iter().any(|g| g.0.eq_ignore_ascii_case(host) && g.1.elapsed() < Duration::from_secs(30))
}

// ---- getting files ----

fn agent(proxy: Option<ureq::Proxy>, wait: Duration) -> ureq::Agent {
    static ONCE: OnceLock<()> = OnceLock::new();
    #[allow(deprecated)] // the other provider needs a C compiler and is larger
    ONCE.get_or_init(|| drop(rustls::crypto::ring::default_provider().install_default()));
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .proxy(proxy)
        .http_status_as_error(false)
        .timeout_connect(Some(wait))
        .timeout_recv_response(Some(wait * 2))
        .user_agent("")
        .build()
        .into()
}

/// Goes the way the web pages go: through our own proxy when a DNS service is chosen, else through the computer's.
pub fn web(address: &str) -> ureq::Agent {
    let own = PORT.load(SeqCst);
    let use_own = own != 0 && !SERVICE.read().unwrap_or_else(|e| e.into_inner()).is_empty();
    let proxy = if use_own { Some(format!("http://127.0.0.1:{own}")) } else { system_proxy(address) };
    agent(proxy.and_then(|p| ureq::Proxy::new(&p).ok()), Duration::from_secs(20))
}

/// The proxy this computer uses for an address, if any. The desktop's settings and the environment both count.
pub fn system_proxy(address: &str) -> Option<String> {
    use gtk::gio::prelude::ProxyResolverExt;
    let found = gtk::gio::ProxyResolver::default().lookup(address, gtk::gio::Cancellable::NONE).ok()?;
    found.into_iter().map(String::from).find(|p| p.starts_with("http://") || p.starts_with("https://") || p.starts_with("socks"))
}

/// Get a small file. `tag` names the copy we have; nothing comes back when that is still the newest.
pub fn fetch(url: &str, tag: &str, most: u64) -> Result<Option<(Vec<u8>, String)>, ()> {
    // Nothing about the computer or the person goes along.
    let mut ask = web(url).get(url);
    if !tag.is_empty() {
        ask = ask.header("If-None-Match", tag);
    }
    let mut got = ask.call().map_err(drop)?;
    match got.status().as_u16() {
        304 => return Ok(None),
        200 => {}
        _ => return Err(()),
    }
    let tag = got.headers().get("etag").and_then(|t| t.to_str().ok()).unwrap_or("").to_string();
    let body = got.body_mut().with_config().limit(most).read_to_vec().map_err(drop)?;
    Ok(Some((body, tag)))
}

// ---- looking up names ----

/// Numbers, and names that only the home network knows.
fn is_local(host: &str) -> bool {
    !host.contains('.') || host.contains(':') || host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || [".local", ".lan", ".home.arpa", ".internal", ".localhost"].iter().any(|e| host.ends_with(e))
}

fn question(host: &str, kind: u16) -> Option<Vec<u8>> {
    let mut q = vec![0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in host.trim_end_matches('.').split('.') {
        if part.is_empty() || part.len() > 63 {
            return None;
        }
        q.push(part.len() as u8);
        q.extend(part.bytes());
    }
    q.push(0);
    q.extend(kind.to_be_bytes());
    q.extend([0, 1]);
    (q.len() < 280).then_some(q)
}

/// The addresses in an answer, and how many seconds they hold. None: not an answer. `kind` is 1 for A and 28 for AAAA.
fn answer(b: &[u8], kind: u16) -> Option<(Vec<IpAddr>, u32)> {
    let two = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]));
    let skip = |mut i: usize| loop {
        let n = *b.get(i)?;
        match n {
            0 => return Some(i + 1),
            192.. => return Some(i + 2),
            _ => i += n as usize + 1,
        }
    };
    if two(2)? & 0x8000 == 0 || !matches!(two(2)? & 15, 0 | 3) {
        return None;
    }
    let mut i = 12;
    for _ in 0..two(4)? {
        i = skip(i)? + 4;
    }
    let (mut found, mut hold) = (vec![], 3600);
    for _ in 0..two(6)? {
        i = skip(i)?;
        let (t, size) = (two(i)?, two(i + 8)? as usize);
        let data = b.get(i + 10..i + 10 + size)?;
        if t == kind {
            hold = hold.min(u32::from_be_bytes(b.get(i + 4..i + 8)?.try_into().ok()?));
            match kind {
                1 => found.push(IpAddr::from(<[u8; 4]>::try_from(data).ok()?)),
                _ => found.push(IpAddr::from(<[u8; 16]>::try_from(data).ok()?)),
            }
        }
        i += 10 + size;
    }
    Some((found, hold))
}

fn ask_service(service: &str, host: &str, kind: u16) -> Option<(Vec<IpAddr>, u32)> {
    static WEB: OnceLock<ureq::Agent> = OnceLock::new();
    // Only the address of the DNS service itself is looked up by the computer's own DNS.
    let web = WEB.get_or_init(|| agent(None, Duration::from_secs(5)));
    let q = question(host, kind)?;
    for _ in 0..2 {
        let got = web.post(service).header("Content-Type", "application/dns-message").header("Accept", "application/dns-message").send(&q[..]);
        // A connection that was kept open may have ended in the meantime, so a second try is worth it.
        let Ok(mut got) = got else { continue };
        if got.status().as_u16() != 200 {
            return None;
        }
        return answer(&got.body_mut().with_config().limit(65536).read_to_vec().ok()?, kind);
    }
    None
}

/// The addresses of a site. There is no quiet way back from the chosen service to the computer's own DNS.
fn lookup(host: &str, six: bool) -> Vec<IpAddr> {
    let host = host.to_ascii_lowercase();
    let service = SERVICE.read().unwrap_or_else(|e| e.into_inner()).clone();
    if service.is_empty() || is_local(&host) {
        return (host.as_str(), 0).to_socket_addrs().map(|l| l.map(|a| a.ip()).collect()).unwrap_or_default();
    }
    let key = if six { format!("{host} 6") } else { host.clone() };
    if let Some((list, until)) = lock(&KNOWN).as_ref().and_then(|k| k.get(&key)) {
        if Instant::now() < *until {
            return list.clone();
        }
    }
    let Some((list, hold)) = ask_service(&service, &host, if six { 28 } else { 1 }) else {
        SILENT.store(true, SeqCst);
        return vec![];
    };
    SILENT.store(false, SeqCst);
    let nothing = list.is_empty();
    // "0.0.0.0" is how a filtering service says no.
    let list: Vec<IpAddr> = list.into_iter().filter(|a| !a.is_unspecified()).collect();
    {
        let mut known = lock(&KNOWN);
        let known = known.get_or_insert_default();
        if known.len() > 2000 {
            known.clear();
        }
        let hold = if list.is_empty() { 15 } else { hold.clamp(30, 600) };
        known.insert(key, (list.clone(), Instant::now() + Duration::from_secs(hold as u64)));
    }
    // The few sites that have only the newer kind of address.
    if nothing && !six {
        return lookup(&host, true);
    }
    if list.is_empty() {
        let mut g = lock(&GONE);
        g.retain(|g| g.1.elapsed() < Duration::from_secs(30) && g.0 != host);
        g.push((host, Instant::now()));
    }
    list
}

// ---- the proxy ----
// The web engine cannot be given a DNS service, but it can be given a proxy. This is that proxy. It runs inside the app,
// answers to this computer only, looks names up as above, and passes the encrypted traffic on as it is.

const HEAD: usize = 32 * 1024;
/// What the proxy answers when it cannot reach a site. Sites do not use this number, so `web` can tell and shows our own page.
pub const NO_WAY: u32 = 599;

/// Where the proxy listens. It is started the first time.
pub fn proxy_port() -> std::io::Result<u16> {
    let now = PORT.load(SeqCst);
    if now != 0 {
        return Ok(now);
    }
    let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = door.local_addr()?.port();
    std::thread::Builder::new().name("proxy".into()).stack_size(128 << 10).spawn(move || {
        for c in door.incoming() {
            let Ok(c) = c else {
                std::thread::sleep(Duration::from_millis(50)); // out of file handles, most likely
                continue;
            };
            let _ = std::thread::Builder::new().name("proxy-line".into()).stack_size(192 << 10).spawn(move || drop(serve(c)));
        }
    })?;
    PORT.store(port, SeqCst);
    Ok(port)
}

struct Ask { tunnel: bool, host: String, port: u16, first: Vec<u8> }

fn head_end(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

/// Understand a request. A plain one is rewritten for the site itself, and its connection is used once.
fn parse(all: &[u8], end: usize) -> Option<Ask> {
    let text = std::str::from_utf8(&all[..end - 4]).ok()?;
    let mut lines = text.split("\r\n");
    let ask: Vec<&str> = lines.next()?.split(' ').collect();
    let [verb, target, _] = ask[..] else { return None };
    let tunnel = verb == "CONNECT";
    let rest = if tunnel { target } else { target.get(..7).filter(|p| p.eq_ignore_ascii_case("http://")).map(|_| &target[7..])? };
    let (place, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let place = place.rsplit('@').next()?;
    let (host, port) = match place.rsplit_once(':').filter(|p| !p.1.contains(']')) {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (place, if tunnel { 443 } else { 80 }),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']').to_string();
    if host.is_empty() || port == 0 {
        return None;
    }
    let body = &all[end..];
    if tunnel {
        return Some(Ask { tunnel, host, port, first: body.to_vec() });
    }
    let mut head = format!("{verb} {}{path} HTTP/1.1\r\n", if path.starts_with('/') { "" } else { "/" });
    let drop = ["proxy-connection:", "connection:", "proxy-authorization:", "keep-alive:"];
    for l in lines.filter(|l| !drop.iter().any(|d| l.get(..d.len()).is_some_and(|s| s.eq_ignore_ascii_case(d)))) {
        head += l;
        head += "\r\n";
    }
    head += "Connection: close\r\n\r\n";
    Some(Ask { tunnel, host, port, first: [head.as_bytes(), body].concat() })
}

/// The headers of an answer, changed to say that this connection is used once. None while they are not complete.
fn once(b: &[u8]) -> Option<Vec<u8>> {
    let mut from = 0;
    loop {
        let end = from + head_end(&b[from..])?;
        let mut lines = b[from..end - 4].split(|c| *c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
        let first = lines.next()?;
        // "100 Continue" and the like come before the real answer.
        if first.get(9) == Some(&b'1') && first.get(9..12) != Some(b"101") {
            from = end;
            continue;
        }
        let mut out = b[..from].to_vec();
        out.extend(first);
        let go_on = first.get(9..12) == Some(b"101"); // a web socket: the connection stays
        if !go_on {
            out.extend(b"\r\nConnection: close");
        }
        for l in lines {
            let is = |d: &[u8]| l.len() >= d.len() && l[..d.len()].eq_ignore_ascii_case(d);
            if go_on || !is(b"connection:") && !is(b"keep-alive:") {
                out.extend(b"\r\n");
                out.extend(l);
            }
        }
        out.extend(b"\r\n\r\n");
        out.extend(&b[end..]);
        return Some(out);
    }
}

fn dial(host: &str, port: u16) -> Option<TcpStream> {
    for six in [false, true] {
        let list = lookup(host, six);
        for (i, a) in list.iter().enumerate() {
            let wait = Duration::from_secs(if i + 1 < list.len() { 4 } else { 15 });
            if let Ok(s) = TcpStream::connect_timeout(&SocketAddr::new(*a, port), wait) {
                return Some(s);
            }
        }
        if list.is_empty() || SERVICE.read().map_or(true, |s| s.is_empty()) || is_local(host) {
            break;
        }
    }
    None
}

fn serve(mut near: TcpStream) -> std::io::Result<()> {
    near.set_nodelay(true)?;
    near.set_read_timeout(Some(Duration::from_secs(300)))?;
    let (mut head, mut part) = (vec![], [0u8; 4096]);
    let end = loop {
        let n = near.read(&mut part)?;
        if n == 0 {
            return Ok(());
        }
        head.extend(&part[..n]);
        if let Some(e) = head_end(&head) {
            break e;
        }
        if head.len() > HEAD {
            return near.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    };
    let age = AGE.load(SeqCst);
    let Some(ask) = parse(&head, end) else {
        return near.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    drop(head);
    let Some(mut far) = dial(&ask.host, ask.port) else {
        return near.write_all(format!("HTTP/1.1 {NO_WAY} No way\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
    };
    far.set_nodelay(true)?;
    if ask.tunnel {
        near.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?;
    }
    far.write_all(&ask.first)?;
    pass(near, far, !ask.tunnel, age)
}

/// Carry bytes both ways until both ends are done. `plain`: the answer's headers still have to be changed.
fn pass(near: TcpStream, far: TcpStream, plain: bool, age: u32) -> std::io::Result<()> {
    near.set_nonblocking(true)?;
    far.set_nonblocking(true)?;
    let ends = [&near, &far];
    // What was read from one end and waits to be written to the other.
    let mut wait: [(Vec<u8>, usize); 2] = [(vec![], 0), (vec![], 0)];
    let (mut read_done, mut write_done) = ([false; 2], [false; 2]);
    let mut early = plain.then(Vec::new);
    let mut buf = vec![0u8; 32 << 10];
    let mut idle = Instant::now();
    loop {
        for i in 0..2 {
            if read_done[i] && wait[i].0.is_empty() && !write_done[i] {
                write_done[i] = true;
                let _ = ends[1 - i].shutdown(std::net::Shutdown::Write);
            }
        }
        if write_done == [true; 2] {
            return Ok(());
        }
        let mut fds = [0, 1].map(|i| {
            let read = if !read_done[i] && wait[i].0.is_empty() { libc::POLLIN } else { 0 };
            let write = if !wait[1 - i].0.is_empty() { libc::POLLOUT } else { 0 };
            // A negative number leaves an end out that has nothing to do, or its hang-up would be reported without end.
            libc::pollfd { fd: if read | write != 0 { ends[i].as_raw_fd() } else { -1 }, events: read | write, revents: 0 }
        });
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, 5000) };
        if n < 0 && std::io::Error::last_os_error().kind() != ErrorKind::Interrupted || AGE.load(SeqCst) != age {
            return Ok(());
        }
        if n <= 0 {
            if idle.elapsed() > Duration::from_secs(if read_done[0] || read_done[1] { 60 } else { 3600 }) {
                return Ok(());
            }
            continue;
        }
        idle = Instant::now();
        for i in 0..2 {
            let mut end = ends[i];
            if fds[i].revents & (libc::POLLOUT | libc::POLLERR) != 0 && !wait[1 - i].0.is_empty() {
                let w = &mut wait[1 - i];
                match end.write(&w.0[w.1..]) {
                    Ok(n) => w.1 += n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
                if w.1 == w.0.len() {
                    *w = (vec![], 0);
                }
            }
            if fds[i].events & libc::POLLIN == 0 || fds[i].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0 {
                continue;
            }
            let n = match end.read(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e),
            };
            read_done[i] = n == 0;
            if let (1, Some(e)) = (i, &mut early) {
                // Some sites keep the connection open although they were asked not to. The engine must not send its next
                // request here, because that may be for another site.
                e.extend(&buf[..n]);
                match once(e) {
                    Some(new) => wait[1] = (new, 0),
                    None if read_done[1] || e.len() > HEAD * 2 => wait[1] = (std::mem::take(e), 0),
                    None => continue,
                }
                early = None;
                continue;
            }
            // Straight on, without a copy, when the other end can take it.
            let mut other = ends[1 - i];
            let sent = other.write(&buf[..n]).unwrap_or(0);
            if sent < n {
                wait[i] = (buf[sent..n].to_vec(), 0);
            }
        }
    }
}

/// Held by tests that go over the network: a new choice of the DNS service closes the open connections of the whole program.
#[cfg(test)]
pub static TURN: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_and_answers() {
        let q = question("a.example", 1).unwrap();
        assert_eq!(&q[12..], b"\x01a\x07example\x00\x00\x01\x00\x01");
        let mut a = q.clone();
        a[2] = 0x81;
        a[7] = 2;
        a.extend(b"\xc0\x0c\x00\x05\x00\x01\x00\x00\x00\x3c\x00\x04\x01b\xc0\x0e"); // another name first
        a.extend(b"\xc0\x0c\x00\x01\x00\x01\x00\x00\x00\x78\x00\x04\x05\x06\x07\x08");
        assert_eq!(answer(&a, 1), Some((vec!["5.6.7.8".parse().unwrap()], 120)));
        assert_eq!(answer(&a[..a.len() - 1], 1), None);
        a[3] = 3;
        a[7] = 0;
        assert_eq!(answer(&a, 1).unwrap().0.len(), 0); // no such name
        a[3] = 2;
        assert_eq!(answer(&a, 1), None); // the service has trouble
        assert!(question("a..b", 1).is_none());
    }

    #[test]
    fn requests() {
        let p = |s: &str| parse(s.as_bytes(), head_end(s.as_bytes()).unwrap());
        let a = p("CONNECT a.example:443 HTTP/1.1\r\nHost: a.example\r\n\r\n").unwrap();
        assert!(a.tunnel && a.host == "a.example" && a.port == 443 && a.first.is_empty());
        let a = p("GET http://b.example:8080/x?y HTTP/1.1\r\nHost: b.example:8080\r\nProxy-Connection: keep-alive\r\n\r\nbody").unwrap();
        assert!(!a.tunnel && a.host == "b.example" && a.port == 8080);
        assert_eq!(String::from_utf8(a.first).unwrap(), "GET /x?y HTTP/1.1\r\nHost: b.example:8080\r\nConnection: close\r\n\r\nbody");
        assert_eq!(p("CONNECT [::1]:443 HTTP/1.1\r\n\r\n").unwrap().host, "::1");
        for bad in ["GET / HTTP/1.1\r\n\r\n", "GET ftp://a/ HTTP/1.1\r\n\r\n", "CONNECT a:x HTTP/1.1\r\n\r\n", "\r\n\r\n"] {
            assert!(p(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn answers_are_used_once() {
        let o = |s: &str| once(s.as_bytes()).map(|v| String::from_utf8(v).unwrap());
        assert_eq!(o("HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nA: b\r\n\r\nxy").unwrap(), "HTTP/1.1 200 OK\r\nConnection: close\r\nA: b\r\n\r\nxy");
        assert_eq!(o("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 204 No\r\n\r\n").unwrap(), "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 204 No\r\nConnection: close\r\n\r\n");
        assert_eq!(o("HTTP/1.1 101 S\r\nConnection: Upgrade\r\n\r\n").unwrap(), "HTTP/1.1 101 S\r\nConnection: Upgrade\r\n\r\n");
        assert!(o("HTTP/1.1 200 OK\r\nA").is_none());
    }

    #[test]
    fn local_names() {
        assert!(["router", "nas.local", "127.0.0.1", "::1", "x.localhost"].iter().all(|h| is_local(h)));
        assert!(!is_local("example.com"));
    }

    #[test]
    fn proxy_carries_a_page() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let site = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = site.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in site.incoming() {
                let mut c = c.unwrap();
                let mut b = [0u8; 1000];
                let n = c.read(&mut b).unwrap();
                assert!(b[..n].starts_with(b"GET /page HTTP/1.1"));
                c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 300000\r\n\r\n").unwrap();
                c.write_all(&[b'z'; 300000]).unwrap();
            }
        });
        let mut c = TcpStream::connect(("127.0.0.1", proxy_port().unwrap())).unwrap();
        c.write_all(format!("GET http://127.0.0.1:{port}/page HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
        let mut all = vec![];
        c.read_to_end(&mut all).unwrap();
        assert!(all.starts_with(b"HTTP/1.1 200 OK\r\nConnection: close") && all.ends_with(&[b'z'; 300000]));
        a_missing_site_gets_an_answer();
    }

    /// Not a test of its own, because the choice of the DNS service counts for the whole program.
    fn a_missing_site_gets_an_answer() {
        let dns = TcpListener::bind("127.0.0.1:0").unwrap();
        let service = format!("http://{}/dns-query", dns.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in dns.incoming() {
                let mut c = c.unwrap();
                let mut b = [0u8; 2000];
                while !matches!(c.read(&mut b), Ok(0) | Err(_)) {
                    // "No such name", without an address.
                    let no = [0, 0, 0x81, 0x83, 0, 0, 0, 0, 0, 0, 0, 0];
                    if b.windows(4).any(|w| w == b"\r\n\r\n") {
                        c.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 12\r\n\r\n").unwrap();
                        c.write_all(&no).unwrap();
                        break;
                    }
                }
            }
        });
        use_dns(&service);
        let mut c = TcpStream::connect(("127.0.0.1", proxy_port().unwrap())).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        c.write_all(b"CONNECT gone.example:443 HTTP/1.1\r\n\r\n").unwrap();
        let mut said = String::new();
        c.read_to_string(&mut said).unwrap();
        assert!(said.starts_with("HTTP/1.1 599"), "{said}");
        assert!(gone("gone.example") && !silent());
        use_dns("");
    }
}
