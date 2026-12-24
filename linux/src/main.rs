//! A small web browser: a window drawn here in Rust, and web pages drawn by the WebKitGTK library that Linux desktops share.
//! This file is the start: options, one window for each data folder, and the main loop.
#[cfg(not(target_os = "linux"))]
compile_error!("This is the Linux version. The one for Windows has its own source.");

mod ads;
mod app;
mod desk;
mod gfx;
mod net;
mod parts;
mod scene;
mod shell;
mod store;
mod web;

use app::{App, Ev, APP};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::time::Duration;
use store::NAME;

fn main() {
    let (mut private, mut url) = (false, None);
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--private" => private = true,
            "--version" => return println!("{NAME} {}", env!("CARGO_PKG_VERSION")),
            "--help" | "-h" => return println!("{NAME} {}\n\n  blinkr [address]            open the browser, or a tab in the window that is open\n  blinkr --private [address]  open a private window\n\nEverything is kept in the folder \"{NAME} Data\" beside the program.", env!("CARGO_PKG_VERSION")),
            _ if !a.starts_with('-') => url = Some(address(a)),
            _ => {}
        }
    }
    let token = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"].iter().find_map(|k| std::env::var(k).ok()).unwrap_or_default();
    // Web pages stay white with some of NVIDIA's drivers when the engine shares pictures with the graphics card directly.
    if std::path::Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: nothing else runs yet.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    // Two pools of memory are plenty for a few quiet threads, and leave less of it lying unused.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) };
    let dir = store::data_dir();
    // One normal window per data folder, or two copies would overwrite each other's history.
    let door = if private { None } else { Some(UnixListener::bind_addr(&name_of(&dir))) };
    let door = match door {
        Some(Ok(d)) => Some(d),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::AddrInUse => {
            if hand_over(&dir, url.as_deref(), &token) {
                return;
            }
            None // the other one does not answer, or belongs to someone else
        }
        _ => None,
    };
    gtk::glib::set_prgname(Some(shell::ID));
    gtk::glib::set_application_name(NAME);
    if gtk::init().is_err() {
        eprintln!("{NAME} needs a desktop. No display was found.");
        std::process::exit(1);
    }
    let desk = desk::Desk::open();
    if let Some(d) = door {
        listen(d);
    }
    APP.set(Some(App::new(dir, private)));
    let place = APP.with_borrow_mut(|a| {
        let a = a.as_mut()?;
        a.start(url);
        a.saved_place()
    });
    desk.show(place);
    app::drain();
    desk.timer(app::TIMER_TICK, Some(5000), || Ev::Tick);
    unsafe {
        // Keep the session when the computer shuts down or the program is ended.
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            gtk::glib::unix_signal_add_local(s, || {
                app::dispatch(Ev::QuitNow);
                gtk::glib::ControlFlow::Continue
            });
        }
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    gtk::main();
}

/// A file that is named on the command line becomes an address.
fn address(a: String) -> String {
    match std::fs::canonicalize(&a) {
        Ok(p) if !a.contains("://") && (a.contains('/') || p.is_file()) => gtk::glib::filename_to_uri(&p, None).map_or(a, |u| u.to_string()),
        _ => a,
    }
}

/// The name under which the open window can be reached. It is not a file, so it is gone when the program is.
fn name_of(dir: &std::path::Path) -> SocketAddr {
    let mut h = DefaultHasher::new();
    dir.hash(&mut h);
    let name = format!("blinkr-{}-{:016x}", unsafe { libc::getuid() }, h.finish());
    SocketAddr::from_abstract_name(name).expect("the name is short")
}

/// Whether the other end belongs to the same person.
fn is_mine(s: &UnixStream) -> bool {
    let mut c = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut n = size_of::<libc::ucred>() as u32;
    let r = unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut c as *mut _ as _, &mut n) };
    r == 0 && c.uid == unsafe { libc::getuid() }
}

/// Give the address to the window that is already open, and bring it forward.
fn hand_over(dir: &std::path::Path, url: Option<&str>, token: &str) -> bool {
    let Ok(mut s) = UnixStream::connect_addr(&name_of(dir)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut ok = [0u8; 2];
    is_mine(&s) && s.write_all(format!("{token}\n{}\n", url.unwrap_or("")).as_bytes()).is_ok() && s.read_exact(&mut ok).is_ok() && &ok == b"ok"
}

fn listen(door: UnixListener) {
    std::thread::spawn(move || {
        for s in door.incoming() {
            let Ok(mut s) = s else { continue };
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let (mut said, mut part) = (vec![], [0u8; 1024]);
            while is_mine(&s) && said.iter().filter(|b| **b == b'\n').count() < 2 && said.len() < 16384 {
                match s.read(&mut part) {
                    Ok(n) if n > 0 => said.extend(&part[..n]),
                    _ => break,
                }
            }
            let said = String::from_utf8_lossy(&said).into_owned();
            let mut lines = said.lines();
            let (Some(token), Some(url)) = (lines.next(), lines.next()) else { continue };
            let (token, url) = (token.to_string(), url.to_string());
            let _ = s.write_all(b"ok");
            gtk::glib::MainContext::default().invoke(move || {
                desk::desk().present(&token);
                if !url.is_empty() {
                    app::dispatch(Ev::Go(url));
                }
            });
        }
    });
}
