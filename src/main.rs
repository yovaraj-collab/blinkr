#![cfg_attr(not(test), windows_subsystem = "windows")]
//! A small web browser: a native window drawn here in Rust, and web pages drawn by the WebView2
//! runtime that Windows already has. This file is the Windows side: start-up, window procedures, frame.
#[cfg(not(windows))]
compile_error!("This is a Windows program. Build it with --target x86_64-pc-windows-gnu or -msvc.");

mod ads;
mod app;
mod gfx;
mod scene;
mod shell;
mod store;
mod web;

use app::{dispatch, drain, key_to_cmd, App, Cmd, Ev, APP, MAIN, QUIET, WM_DRAIN};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use store::NAME;
use windows::core::{w, BOOL, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{TOOLTIPS_CLASSW, TTS_ALWAYSTIP, TTS_NOPREFIX, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("PortableBrowserMain");
const DROP: PCWSTR = w!("PortableBrowserSuggest");
const CARD: PCWSTR = w!("PortableBrowserCard");
const LINK: usize = 0x4c494e4b;

fn main() {
    let (mut private, mut url) = (false, None);
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--private" => private = true,
            _ if !a.starts_with('-') => url = Some(a),
            _ => {}
        }
    }
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = store::data_dir();
    // One normal window per data folder, or two copies would overwrite each other's history.
    let mut h = DefaultHasher::new();
    dir.hash(&mut h);
    let tag = HSTRING::from(format!("PortableBrowser-{:016x}", h.finish()));
    unsafe {
        let _only = (!private).then(|| CreateMutexW(None, false, &tag));
        if !private && GetLastError() == ERROR_ALREADY_EXISTS {
            return hand_over(&tag, url);
        }
        store::PrivateDir::sweep(&dir);
        // Dropped last, after the window and its engine are gone.
        let own = private.then(|| store::PrivateDir::new(&dir)).and_then(Result::ok);
        if private && own.is_none() {
            MessageBoxW(None, w!("The private window could not make its temporary folder."), &HSTRING::from(NAME), MB_OK | MB_ICONERROR);
            return;
        }
        let engine = own.as_ref().map_or_else(|| dir.join("Engine"), |p| p.path.clone());
        if let Err(e) = run(dir, engine, private, url, &tag) {
            MessageBoxW(None, &HSTRING::from(format!("{NAME} could not start.\n\n{e}")), &HSTRING::from(NAME), MB_OK | MB_ICONERROR);
        }
    }
}

/// Give the address to the window that is already open, and bring it forward.
unsafe fn hand_over(tag: &HSTRING, url: Option<String>) {
    let mut after = None;
    while let Ok(hwnd) = FindWindowExW(None, after, CLASS, PCWSTR::null()) {
        after = Some(hwnd);
        if GetPropW(hwnd, tag).is_invalid() {
            continue;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        if let Some(u) = &url {
            let c = COPYDATASTRUCT { dwData: LINK, cbData: u.len() as u32, lpData: u.as_ptr() as *mut _ };
            SendMessageW(hwnd, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
        }
        return;
    }
}

pub fn system_dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) };
    v == 0
}

fn windows_build() -> u32 {
    let (mut b, mut n) = ([0u16; 16], 32u32);
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    if r.is_err() {
        return 0;
    }
    String::from_utf16_lossy(&b).trim_end_matches('\0').parse().unwrap_or(0)
}

/// Match the frame, and the right-click menus, to the theme.
pub fn frame_theme(hwnd: HWND, dark: bool, bar: u32) {
    let (on, cap) = (BOOL::from(dark), gfx::cr(bar));
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cap as *const _ as _, 4);
        // Windows has no public call for dark menus. This one is exported by number only and has been
        // stable since build 18362, so older builds simply keep light menus.
        if windows_build() >= 18362 {
            if let Ok(lib) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
                if let (Some(set), Some(flush)) = (GetProcAddress(lib, PCSTR(135 as _)), GetProcAddress(lib, PCSTR(136 as _))) {
                    let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
                    let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
                    set(if dark { 2 } else { 3 });
                    flush();
                }
            }
        }
    }
}

unsafe fn run(dir: PathBuf, engine: PathBuf, private: bool, url: Option<String>, tag: &HSTRING) -> windows::core::Result<()> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    gfx::startup();
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let class = WNDCLASSW {
        hInstance: inst,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
        lpszClassName: CLASS,
        lpfnWndProc: Some(main_proc),
        style: CS_DBLCLKS,
        ..Default::default()
    };
    RegisterClassW(&class);
    RegisterClassW(&WNDCLASSW { lpszClassName: DROP, lpfnWndProc: Some(drop_proc), style: CS_DROPSHADOW, ..class });
    RegisterClassW(&WNDCLASSW { lpszClassName: CARD, lpfnWndProc: Some(card_proc), style: CS_DROPSHADOW, ..class });

    let d = GetDpiForSystem() as i32;
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(NAME), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT, CW_USEDEFAULT, 1180 * d / 96, 760 * d / 96, None, None, Some(inst), None,
    )?;
    MAIN.set(hwnd);
    if !private {
        let _ = SetPropW(hwnd, tag, Some(HANDLE(1 as _)));
    }
    let edit = CreateWindowExW(
        WINDOW_EX_STYLE(0), w!("EDIT"), None, WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        0, 0, 10, 10, Some(hwnd), None, Some(inst), None,
    )?;
    let drop = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, DROP, None, WS_POPUP, 0, 0, 10, 10, Some(hwnd), None, Some(inst), None)?;
    let tip = CreateWindowExW(
        WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(hwnd), None, Some(inst), None,
    ).unwrap_or_default();
    let card = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, CARD, None, WS_POPUP, 0, 0, 10, 10, Some(hwnd), None, Some(inst), None)?;
    let round = DWMWCP_ROUND;
    for w in [drop, card] {
        let _ = DwmSetWindowAttribute(w, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
    }

    APP.set(Some(App::new(hwnd, edit, drop, card, tip, dir, engine, private, GetDpiForWindow(hwnd) as i32)));
    // The tabs must exist first: showing the window sends WM_SIZE at once.
    let place = APP.with_borrow_mut(|a| {
        let a = a.as_mut()?;
        a.start(url);
        a.saved_place()
    });
    let big = place.is_some_and(|p| {
        let r = RECT { left: p.0, top: p.1, right: p.2, bottom: p.3 };
        // The monitor may be gone. The title bar has to stay reachable.
        let bar = RECT { bottom: r.top + 40, ..r };
        if r.right - r.left < 300 || r.bottom - r.top < 200 || MonitorFromRect(&bar, MONITOR_DEFAULTTONULL).is_invalid() {
            return false;
        }
        let wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: r, ..Default::default() };
        let _ = SetWindowPlacement(hwnd, &wp);
        p.4
    });
    let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    let _ = ShowWindow(hwnd, if big { SW_SHOWMAXIMIZED } else { SW_SHOWDEFAULT });
    drain();
    SetTimer(Some(hwnd), app::TIMER_TICK, 5000, None);

    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        if !keys(&m, hwnd, edit) {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

/// Shortcuts, and the special keys of the address box. True when the key is used up.
unsafe fn keys(m: &MSG, hwnd: HWND, edit: HWND) -> bool {
    if m.hwnd != hwnd && m.hwnd != edit {
        return false;
    }
    // On our own pages, just start typing to search.
    if m.message == WM_CHAR && m.hwnd == hwnd && m.wParam.0 > 32 {
        dispatch(Ev::Cmd(Cmd::Address));
        SendMessageW(edit, WM_CHAR, Some(m.wParam), Some(m.lParam));
        return true;
    }
    if m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN {
        return false;
    }
    let vk = m.wParam.0 as u16;
    let ev = match (key_to_cmd(vk), VIRTUAL_KEY(vk)) {
        (Some(c), _) => Ev::Cmd(c),
        (_, VK_RETURN) if m.hwnd == edit => Ev::Enter(GetKeyState(VK_MENU.0 as i32) < 0),
        (_, VK_ESCAPE) if m.hwnd == edit => Ev::Esc,
        (_, VK_DOWN) if m.hwnd == edit => Ev::Arrow(1),
        (_, VK_UP) if m.hwnd == edit => Ev::Arrow(-1),
        _ => return false,
    };
    dispatch(ev);
    true
}

fn xy(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}

fn client_xy(hwnd: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = xy(l);
    let mut p = POINT { x, y };
    let _ = unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

/// Thickness of the invisible resize border.
unsafe fn border(hwnd: HWND) -> i32 {
    let d = GetDpiForWindow(hwnd).max(96);
    GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
}

/// We draw the title area ourselves, so tell Windows which parts drag, resize and maximise.
unsafe fn frame_hit(hwnd: HWND, lp: LPARAM) -> u32 {
    let (x, y) = client_xy(hwnd, lp);
    let at = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.frame_at(x, y)))).unwrap_or(0);
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    let b = border(hwnd);
    if at != 0 && y < b * 2 / 3 && !IsZoomed(hwnd).as_bool() {
        return if x < b * 2 { HTTOPLEFT } else if x > r.right - b * 2 { HTTOPRIGHT } else { HTTOP };
    }
    match at {
        1 => HTCAPTION,
        2 => HTMAXBUTTON, // lets Windows 11 show its snap layouts
        _ => HTCLIENT,
    }
}

unsafe fn track(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: hwnd, dwHoverTime: 0 };
    let _ = TrackMouseEvent(&mut t);
}

unsafe fn paint(hwnd: HWND, f: impl FnOnce(&mut App, HDC)) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut a) => {
            if let Some(a) = a.as_mut() {
                f(a, dc);
            }
        }
        Err(_) => app::REPAINT.set(true),
    });
    let _ = EndPaint(hwnd, &ps);
    if app::REPAINT.get() && APP.with(|a| a.try_borrow().is_ok()) {
        app::REPAINT.set(false);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let on_max = wp.0 as u32 == HTMAXBUTTON;
    match msg {
        WM_DRAIN => drain(),
        WM_PAINT => paint(hwnd, |a, dc| a.paint(dc)),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT => {
            let (fg, bg, brush) = app::EDIT_LOOK.get();
            if brush.is_invalid() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            SetTextColor(HDC(wp.0 as _), fg);
            SetBkColor(HDC(wp.0 as _), bg);
            return LRESULT(brush.0 as isize);
        }
        WM_COMMAND if lp.0 != 0 => match (wp.0 >> 16) as u32 {
            EN_CHANGE if !QUIET.get() => dispatch(Ev::Typed),
            EN_KILLFOCUS => dispatch(Ev::Blur),
            _ => {}
        },
        WM_KEYDOWN => dispatch(Ev::Key(wp.0 as u16)),
        WM_SIZE => dispatch(Ev::Size(wp.0 as u32 == SIZE_MINIMIZED)),
        WM_MOVE => dispatch(Ev::Moved),
        WM_SETFOCUS => dispatch(Ev::Focus),
        WM_TIMER => dispatch(match wp.0 {
            app::TIMER_SPIN => Ev::Spin,
            app::TIMER_DL => Ev::DlTick,
            app::TIMER_ENGINE => Ev::EngineWait,
            app::TIMER_TIP => Ev::Tip,
            app::TIMER_CARD => Ev::CardTime,
            _ => Ev::Tick,
        }),
        WM_SETTINGCHANGE => dispatch(Ev::Theme),
        WM_NCCALCSIZE if wp.0 != 0 => {
            // Windows keeps the left, right and bottom borders; the title bar's space becomes ours.
            let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            let framed = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            p.rgrc[0].top = top + if framed && IsZoomed(hwnd).as_bool() { border(hwnd) } else { 0 };
            return r;
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            return if r.0 as u32 == HTCLIENT { LRESULT(frame_hit(hwnd, lp) as isize) } else { r };
        }
        WM_NCMOUSEMOVE => {
            track(hwnd, TME_LEAVE | TME_NONCLIENT);
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::Move(x, y, false));
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_NCMOUSELEAVE => {
            dispatch(Ev::Leave);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_max => {
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::Down(x, y, 0));
        }
        WM_NCLBUTTONUP if on_max => {
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::Up(x, y));
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(hwnd);
            let (x, y) = xy(lp);
            dispatch(Ev::Down(x, y, 0));
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let (x, y) = xy(lp);
            dispatch(Ev::Up(x, y));
        }
        WM_MBUTTONDOWN | WM_RBUTTONUP => {
            let (x, y) = xy(lp);
            dispatch(Ev::Down(x, y, if msg == WM_MBUTTONDOWN { 1 } else { 2 }));
        }
        WM_MOUSEMOVE => {
            track(hwnd, TME_LEAVE);
            let (x, y) = xy(lp);
            dispatch(Ev::Move(x, y, wp.0 & 1 != 0));
        }
        WM_MOUSELEAVE => dispatch(Ev::Leave),
        WM_MOUSEWHEEL => dispatch(Ev::Wheel((wp.0 >> 16) as i16 as i32)),
        WM_XBUTTONUP => {
            dispatch(Ev::Cmd(if (wp.0 >> 16) & 1 != 0 { Cmd::Back } else { Cmd::Forward }));
            return LRESULT(1);
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            dispatch(Ev::Dpi((wp.0 & 0xffff) as i32));
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_GETMINMAXINFO => {
            let d = GetDpiForWindow(hwnd).max(96) as i32;
            (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 600 * d / 96, y: 420 * d / 96 };
        }
        WM_COPYDATA => {
            let c = &*(lp.0 as *const COPYDATASTRUCT);
            if c.dwData == LINK && !c.lpData.is_null() && c.cbData < 8192 {
                let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                app::post(Ev::Go(String::from_utf8_lossy(b).into_owned()));
            }
            return LRESULT(1);
        }
        WM_ENDSESSION => dispatch(Ev::SaveAll),
        // Letting go of Alt after a shortcut such as Alt+P would open a window menu that takes every
        // key after it. Alt+Space still opens it: there the character comes along.
        WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_KEYMENU as usize && lp.0 == 0 => {}
        WM_CLOSE => dispatch(Ev::Cmd(Cmd::Quit)),
        WM_DESTROY => {
            let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
            drop(app);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn drop_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd, |a, dc| a.paint_suggest(dc, hwnd)),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => APP.with(|a| {
            if let Ok(mut a) = a.try_borrow_mut() {
                if let Some(a) = a.as_mut() {
                    a.suggest_hover(xy(lp).1);
                }
            }
        }),
        WM_LBUTTONDOWN => {
            let i = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.suggest_at(xy(lp).1)))).unwrap_or(-1);
            dispatch(Ev::Suggest(i));
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

/// The card about a finished download.
unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd, |a, dc| a.paint_card(dc, hwnd)),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            track(hwnd, TME_LEAVE);
            dispatch(Ev::CardMove(Some(xy(lp))));
        }
        WM_MOUSELEAVE => dispatch(Ev::CardMove(None)),
        WM_LBUTTONUP => {
            let (x, y) = xy(lp);
            dispatch(Ev::CardDown(x, y));
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}
