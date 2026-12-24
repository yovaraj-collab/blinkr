//! Fetching a large file in several parts at the same time, which helps where a site limits the speed of a connection.
//! The web engine downloads with one connection only. It hands a file over to this when the site can send parts.
use crate::net;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const LANES: u64 = 3;
/// Smaller parts are not worth a connection.
const LEAST: u64 = 1 << 20;
/// Files from this size on are worth handing over.
pub const WORTH: u64 = 4 << 20;

/// What to fetch. The headers are those the web page would have sent.
pub struct Wanted {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub size: u64,
    pub to: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Asking, Running, Paused, Done, Failed(&'static str) }

struct Part { at: AtomicU64, end: u64 }

pub struct Fetch {
    want: Wanted,
    state: Mutex<State>,
    parts: Vec<Part>,
    tag: Mutex<String>,
    stop: AtomicBool,
    /// Connections are still open.
    busy: AtomicBool,
    pub got: AtomicU64,
}

enum Halt { Stopped, Changed, Refused, Lost, Disk(std::io::Error) }

impl Halt {
    fn text(&self) -> &'static str {
        match self {
            Halt::Stopped => "Canceled",
            Halt::Changed => "The file changed on the site. Start again",
            Halt::Refused => "The site refused to go on",
            Halt::Lost => "The connection was lost",
            Halt::Disk(e) if e.kind() == std::io::ErrorKind::StorageFull => "Not enough disk space",
            Halt::Disk(_) => "The file could not be written",
        }
    }
}

/// Start and full size, from "bytes 0-99/1234".
fn range(s: &str) -> Option<(u64, u64)> {
    let (part, all) = s.strip_prefix("bytes ")?.split_once('/')?;
    Some((part.split_once('-')?.0.parse().ok()?, all.parse().ok()?))
}

impl Fetch {
    /// Begin. `known` hears once whether the site really sends parts; if not, nothing was written.
    pub fn start(want: Wanted, known: impl FnOnce(bool) + Send + 'static) -> Arc<Self> {
        let n = (want.size / LEAST).clamp(1, LANES);
        let parts = (0..n).map(|i| Part { at: AtomicU64::new(want.size * i / n), end: want.size * (i + 1) / n }).collect();
        let f = Arc::new(Self { want, state: Mutex::new(State::Asking), parts, tag: Default::default(), stop: Default::default(), busy: Default::default(), got: Default::default() });
        let me = f.clone();
        std::thread::spawn(move || {
            let first = me.ask(0);
            let good = first.is_ok();
            if good {
                me.set(State::Running);
            }
            known(good);
            if let Ok(r) = first {
                me.run(Some(r));
            }
        });
        f
    }

    pub fn state(&self) -> State {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn set(&self, s: State) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }
    pub fn pause(&self) {
        if self.state() == State::Running {
            self.set(State::Paused);
            self.stop.store(true, SeqCst);
        }
    }
    pub fn resume(self: &Arc<Self>) {
        if self.state() == State::Paused {
            self.set(State::Running);
            let me = self.clone();
            std::thread::spawn(move || {
                // The connections from before the pause end first. They look at `stop` at least every few seconds.
                while me.busy.load(SeqCst) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                if me.state() == State::Running {
                    me.stop.store(false, SeqCst);
                    me.run(None::<std::io::Empty>);
                }
            });
        }
    }
    pub fn cancel(&self) {
        let was = self.state();
        self.set(State::Failed("Canceled"));
        self.stop.store(true, SeqCst);
        if was == State::Paused {
            let _ = std::fs::remove_file(&self.want.to);
        }
    }

    fn ask(&self, i: usize) -> Result<impl Read + Send + 'static, Halt> {
        let p = &self.parts[i];
        let from = p.at.load(SeqCst);
        let tag = self.tag.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut r = net::web(&self.want.url).get(&self.want.url).header("Accept-Encoding", "identity").header("Range", format!("bytes={from}-{}", p.end - 1));
        for (k, v) in &self.want.headers {
            r = r.header(*k, v);
        }
        if !tag.is_empty() {
            r = r.header("If-Range", &tag);
        }
        let r = r.config().timeout_recv_body(None).build().call().map_err(|_| Halt::Lost)?;
        let head = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
        match r.status().as_u16() {
            206 if range(head("content-range")) == Some((from, self.want.size)) => {}
            200 if !tag.is_empty() => return Err(Halt::Changed),
            _ => return Err(Halt::Refused),
        }
        if tag.is_empty() {
            // Parts fit together only when they are of the same version of the file.
            let new = Some(head("etag")).filter(|t| !t.is_empty() && !t.starts_with("W/")).unwrap_or(head("last-modified"));
            if new.is_empty() {
                return Err(Halt::Refused);
            }
            *self.tag.lock().unwrap_or_else(|e| e.into_inner()) = new.into();
        }
        Ok(r.into_body().into_with_config().limit(u64::MAX).reader())
    }

    fn copy(&self, i: usize, mut from: impl Read, file: &File) -> Result<(), Halt> {
        let p = &self.parts[i];
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let at = p.at.load(SeqCst);
            if at >= p.end {
                return Ok(());
            }
            if self.stop.load(SeqCst) {
                return Err(Halt::Stopped);
            }
            let most = buf.len().min((p.end - at) as usize);
            let n = from.read(&mut buf[..most]).map_err(|_| Halt::Lost)?;
            if n == 0 {
                return Err(Halt::Lost);
            }
            file.write_all_at(&buf[..n], at).map_err(Halt::Disk)?;
            p.at.fetch_add(n as u64, SeqCst);
            self.got.fetch_add(n as u64, SeqCst);
        }
    }

    /// One part, from start to end. After a broken connection it goes on, with pauses that grow.
    fn lane(&self, i: usize, first: Option<impl Read>, file: &File) -> Result<(), Halt> {
        let mut last = match first {
            Some(r) => match self.copy(i, r, file) {
                Err(Halt::Lost) => Halt::Lost,
                other => return other,
            },
            None => Halt::Lost,
        };
        for wait in [0, 1, 3, 8, 15, 30] {
            for _ in 0..wait * 5 {
                if self.stop.load(SeqCst) {
                    return Err(Halt::Stopped);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if self.parts[i].at.load(SeqCst) >= self.parts[i].end {
                return Ok(());
            }
            match self.ask(i).and_then(|r| self.copy(i, r, file)) {
                Err(e @ (Halt::Lost | Halt::Refused)) => last = e, // too many connections, perhaps: try again later
                other => return other,
            }
        }
        Err(last)
    }

    fn run(&self, first: Option<impl Read + Send>) {
        self.busy.store(true, SeqCst);
        let r = OpenOptions::new().write(true).create(true).truncate(false).open(&self.want.to).map_err(Halt::Disk).and_then(|file| {
            let mut first = first;
            std::thread::scope(|s| {
                let lanes: Vec<_> = (0..self.parts.len())
                    .map(|i| {
                        let (first, file) = (first.take(), &file);
                        s.spawn(move || {
                            let r = self.lane(i, first, file);
                            if matches!(r, Err(Halt::Changed | Halt::Disk(_))) {
                                self.stop.store(true, SeqCst); // the others need not go on
                            }
                            r
                        })
                    })
                    .collect();
                let mut all = lanes.into_iter().map(|l| l.join().unwrap_or(Err(Halt::Lost))).filter_map(Result::err).collect::<Vec<_>>();
                all.sort_by_key(|e| matches!(e, Halt::Stopped)); // the real reason first
                all.into_iter().next().map_or_else(|| file.sync_data().map_err(Halt::Disk), Err)
            })
        });
        self.busy.store(false, SeqCst);
        let now = self.state();
        match r {
            _ if matches!(now, State::Failed(_)) => drop(std::fs::remove_file(&self.want.to)),
            Err(Halt::Stopped) => {} // paused
            Ok(()) => self.set(State::Done),
            Err(e) => {
                let _ = std::fs::remove_file(&self.want.to);
                self.set(State::Failed(e.text()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    fn byte(i: u64) -> u8 {
        (i * 7 + i / 251) as u8
    }

    /// A small site. `cut`: each answer ends early after this many bytes, for the first few.
    fn site(size: u64, parts: bool, cut: usize) -> (String, Arc<AtomicUsize>) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/f", door.local_addr().unwrap().port());
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        std::thread::spawn(move || {
            for c in door.incoming() {
                let (mut c, k) = (c.unwrap(), n.fetch_add(1, SeqCst));
                std::thread::spawn(move || {
                    let mut b = [0u8; 2000];
                    let l = c.read(&mut b).unwrap();
                    let text = String::from_utf8_lossy(&b[..l]).to_lowercase();
                    let r = text.split("range: bytes=").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|r| r.split_once('-')).unwrap();
                    let (a, z): (u64, u64) = (r.0.parse().unwrap(), r.1.parse().unwrap());
                    if !parts {
                        return drop(c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n").as_bytes()));
                    }
                    let mut body: Vec<u8> = (a..=z).map(byte).collect();
                    let _ = c.write_all(format!("HTTP/1.1 206 P\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{z}/{size}\r\nETag: \"q\"\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                    if cut > 0 && k < 4 {
                        body.truncate(cut);
                    }
                    let _ = c.write_all(&body);
                });
            }
        });
        (url, asked)
    }
    fn get(url: &str, size: u64, name: &str) -> (Arc<Fetch>, PathBuf, bool) {
        let to = std::env::temp_dir().join(format!("blinkr-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&to);
        let (tx, rx) = std::sync::mpsc::channel();
        let f = Fetch::start(Wanted { url: url.into(), headers: vec![("Cookie", "a=b".into())], size, to: to.clone() }, move |ok| tx.send(ok).unwrap());
        (f, to, rx.recv().unwrap())
    }
    fn wait(f: &Fetch) -> State {
        for _ in 0..200 {
            if !matches!(f.state(), State::Running | State::Asking) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        f.state()
    }

    #[test]
    fn three_parts_make_the_file() {
        let _turn = net::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let size = 5_000_003;
        for cut in [0, 100_000] {
            let (url, asked) = site(size, true, cut);
            let (f, to, ok) = get(&url, size, &format!("parts{cut}"));
            assert!(ok && wait(&f) == State::Done && f.got.load(SeqCst) == size);
            assert!(std::fs::read(&to).unwrap().iter().enumerate().all(|(i, b)| *b == byte(i as u64)));
            assert!(asked.load(SeqCst) == 3 || cut > 0);
            std::fs::remove_file(to).unwrap();
        }
    }

    #[test]
    fn a_site_without_parts_is_left_to_the_engine() {
        let _turn = net::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (url, _) = site(5_000_000, false, 0);
        let (_f, to, ok) = get(&url, 5_000_000, "whole");
        assert!(!ok && !to.exists());
    }

    #[test]
    fn ranges() {
        assert_eq!(range("bytes 5-9/10"), Some((5, 10)));
        assert_eq!(range("bytes */10"), None);
        assert_eq!(range("bytes 5-9/*"), None);
    }
}
