//! Drawing: a thin layer over GDI (text, plain fills) and GDI+ (anything with curves).
//! Icons are stroke paths kept in this file, so nothing depends on which icon font Windows has.
use std::ptr::null_mut;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::Shell::SHCreateMemStream;

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
pub fn hit(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
pub fn inset(r: &RECT, d: i32) -> RECT {
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}
/// 0xRRGGBB to the 0xBBGGRR that GDI wants.
pub fn cr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16 & 0xff)
}
/// Opaque GDI+ colour.
pub fn solid(rgb: u32) -> u32 {
    0xff00_0000 | rgb
}
pub fn alpha(rgb: u32, a: u32) -> u32 {
    a << 24 | rgb & 0xff_ffff
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| {
        let (x, y) = ((a >> s & 0xff) as f32, (b >> s & 0xff) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    c(16) | c(8) | c(0)
}

pub fn startup() {
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

pub struct Image(*mut GpBitmap);

impl Image {
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let s = unsafe { SHCreateMemStream(Some(b)) }?;
        let mut p = null_mut();
        unsafe { GdipCreateBitmapFromStream(&s, &mut p) };
        (!p.is_null()).then_some(Self(p))
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0 as _) };
    }
}

/// Off-screen bitmap the window is composed on, so nothing flickers.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(like: HDC, w: i32, h: i32) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(Some(like));
            let bmp = CreateCompatibleBitmap(like, w.max(1), h.max(1));
            let old = SelectObject(dc, bmp.into());
            Self { dc, bmp, old, w, h }
        }
    }
    /// From 0x00RRGGBB values, top row first.
    pub fn from_pixels(like: HDC, w: i32, h: i32, px: &[u32]) -> Self {
        let s = Self::new(like, w, h);
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
        unsafe { SetDIBitsToDevice(s.dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, px.as_ptr() as _, &info, DIB_RGB_COLORS) };
        s
    }
    pub fn copy_to(&self, dc: HDC) {
        self.copy_at(dc, 0, 0);
    }
    pub fn copy_at(&self, dc: HDC, x: i32, y: i32) {
        let _ = unsafe { BitBlt(dc, x, y, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY) };
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Font(pub HFONT);

impl Font {
    pub fn new(px: i32, weight: i32) -> Self {
        Self(unsafe {
            CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
        })
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Back, Forward, Reload, Stop, Home, Star, StarFull, Menu, Plus, Close, Min, Max, Restore, Search, Lock, Open, Clock,
    Download, Gear, Sound, Muted, Moon, Panel, Globe, Folder, Check, Pause, Play, Mark, Shield, Timer, Picture, Brush, Gauge, Keys, Info, Sliders, More,
}

/// Stroke paths on a 24 by 24 grid: M/L move and line, C bezier, O circle (centre, radius), Z close. `F` fills.
fn icon_path(i: Icon) -> &'static str {
    use Icon::*;
    match i {
        Back => "M 19 12 L 5 12 M 11 6 L 5 12 L 11 18",
        Forward => "M 5 12 L 19 12 M 13 6 L 19 12 L 13 18",
        Reload => "M 19 12 C 19 15.9 15.9 19 12 19 C 8.1 19 5 15.9 5 12 C 5 8.1 8.1 5 12 5 C 14.4 5 16.5 6.2 18 8 M 18.4 4 L 18.4 8.4 L 14 8.4",
        Stop | Close => "M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5",
        Home => "M 4 11 L 12 4.5 L 20 11 M 6.5 9.5 L 6.5 19 L 17.5 19 L 17.5 9.5",
        Star => "M 12 4 L 14.4 9.2 L 20 9.9 L 15.9 13.8 L 17 19.4 L 12 16.6 L 7 19.4 L 8.1 13.8 L 4 9.9 L 9.6 9.2 Z",
        StarFull => "F M 12 4 L 14.4 9.2 L 20 9.9 L 15.9 13.8 L 17 19.4 L 12 16.6 L 7 19.4 L 8.1 13.8 L 4 9.9 L 9.6 9.2 Z",
        Menu => "M 5 8 L 19 8 M 5 12 L 19 12 M 5 16 L 19 16",
        Plus => "M 12 5.5 L 12 18.5 M 5.5 12 L 18.5 12",
        Min => "M 7 12 L 17 12",
        Max => "M 7.5 7.5 L 16.5 7.5 L 16.5 16.5 L 7.5 16.5 Z",
        Restore => "M 7 9.5 L 14.5 9.5 L 14.5 17 L 7 17 Z M 9.5 9.5 L 9.5 7 L 17 7 L 17 14.5 L 14.5 14.5",
        Search => "O 11 11 5.5 M 15 15 L 19 19",
        Lock => "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 8.5 C 8.8 4.2 15.2 4.2 15.2 8.5 L 15.2 11",
        Open => "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 7.5 C 8.8 3.4 14.6 3.4 15.2 7",
        Clock => "O 12 12 7.5 M 12 7.8 L 12 12 L 15 14",
        Download => "M 12 4.5 L 12 15 M 7.5 10.8 L 12 15.2 L 16.5 10.8 M 5 19 L 19 19",
        Gear => "M 4 8 L 9 8 M 13.5 8 L 20 8 O 11.2 8 2.2 M 4 16 L 11 16 M 15.5 16 L 20 16 O 13.2 16 2.2",
        Sound => "M 5 10 L 8 10 L 12 6.5 L 12 17.5 L 8 14 L 5 14 Z M 15 9.5 C 16.6 11 16.6 13 15 14.5 M 17.5 7.2 C 20.3 10 20.3 14 17.5 16.8",
        Muted => "M 5 10 L 8 10 L 12 6.5 L 12 17.5 L 8 14 L 5 14 Z M 15.5 10 L 19.5 14 M 19.5 10 L 15.5 14",
        Moon => "M 18.5 14.2 C 13.5 16 8 11 9.8 5.5 C 6 7 4.6 11.5 6.6 15 C 9 19.4 16 19.4 18.5 14.2 Z",
        Panel => "M 5 6 L 19 6 L 19 18 L 5 18 Z M 10 6 L 10 18",
        Globe => "O 12 12 7.5 M 4.5 12 L 19.5 12 M 12 4.5 C 7.6 8.6 7.6 15.4 12 19.5 M 12 4.5 C 16.4 8.6 16.4 15.4 12 19.5",
        Folder => "M 4.5 7 L 10 7 L 12 9.2 L 19.5 9.2 L 19.5 18 L 4.5 18 Z",
        Check => "M 5.5 12.5 L 10 17 L 18.5 7.5",
        Pause => "M 9 7 L 9 17 M 15 7 L 15 17",
        Play => "M 8.5 6.5 L 17.5 12 L 8.5 17.5 Z",
        Shield => "M 12 4 L 18.5 6.4 L 18.5 11.5 C 18.5 15.6 15.8 18.4 12 20 C 8.2 18.4 5.5 15.6 5.5 11.5 L 5.5 6.4 Z",
        Timer => "O 12 13 6.5 M 12 9.5 L 12 13 L 14.5 13 M 10 3.8 L 14 3.8 M 12 3.8 L 12 6.4",
        Picture => "M 4.5 6 L 19.5 6 L 19.5 18 L 4.5 18 Z M 4.5 15.5 L 9.5 11 L 13 14.4 L 15.4 12.4 L 19.5 15.8 O 15.4 9.2 1",
        Brush => "M 18.6 5.4 L 11 13 M 11 13 C 8.4 11.6 6 13.4 6.2 16 C 6.3 17.6 5.6 18.4 4.6 18.9 C 8.4 20 12.4 18 11 13",
        Gauge => "M 5.6 17.5 C 2 12 5.5 5.5 12 5.5 C 18.5 5.5 22 12 18.4 17.5 M 12 14 L 15.6 9.6 O 12 14 1.2",
        Keys => "M 3.5 7 L 20.5 7 L 20.5 17 L 3.5 17 Z M 7 10.2 L 7.1 10.2 M 10.3 10.2 L 10.4 10.2 M 13.6 10.2 L 13.7 10.2 M 17 10.2 L 17.1 10.2 M 8.5 13.8 L 15.5 13.8",
        Info => "O 12 12 7.5 M 12 11.4 L 12 15.8 M 12 8.4 L 12 8.5",
        Sliders => "M 4 8 L 9 8 M 13.5 8 L 20 8 O 11.2 8 2.2 M 4 16 L 11 16 M 15.5 16 L 20 16 O 13.2 16 2.2",
        More => "M 7 6.5 L 12.5 12 L 7 17.5 M 12.5 6.5 L 18 12 L 12.5 17.5",
        Mark => "M 7 4.5 L 17 4.5 L 17 19.5 L 12 15.6 L 7 19.5 Z",
    }
}

pub const LEFT: DRAW_TEXT_FORMAT = DT_LEFT;
pub const CENTER: DRAW_TEXT_FORMAT = DT_CENTER;
pub const RIGHT: DRAW_TEXT_FORMAT = DT_RIGHT;

pub struct Canvas {
    pub dc: HDC,
    g: *mut GpGraphics,
}

fn pt(x: f32, y: f32) -> PointF {
    PointF { X: x, Y: y }
}

impl Canvas {
    pub fn new(dc: HDC) -> Self {
        let mut g = null_mut();
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        }
        Self { dc, g }
    }

    pub fn fill(&self, r: &RECT, rgb: u32) {
        unsafe {
            let b = CreateSolidBrush(cr(rgb));
            FillRect(self.dc, r, b);
            let _ = DeleteObject(b.into());
        }
    }

    fn with_path(&self, f: impl FnOnce(*mut GpPath)) {
        let mut p = null_mut();
        unsafe {
            GdipCreatePath(FillModeWinding, &mut p);
            f(p);
            GdipDeletePath(p);
        }
    }

    fn round_path(p: *mut GpPath, r: &RECT, radius: i32) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let d = (radius * 2).min(w).min(h).max(1);
        unsafe {
            GdipAddPathArcI(p, r.left, r.top, d, d, 180.0, 90.0);
            GdipAddPathArcI(p, r.right - d, r.top, d, d, 270.0, 90.0);
            GdipAddPathArcI(p, r.right - d, r.bottom - d, d, d, 0.0, 90.0);
            GdipAddPathArcI(p, r.left, r.bottom - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(p);
        }
    }

    fn paint_path(&self, p: *mut GpPath, argb: u32) {
        let mut b: *mut GpSolidFill = null_mut();
        unsafe {
            GdipCreateSolidFill(argb, &mut b);
            GdipFillPath(self.g, b as _, p);
            GdipDeleteBrush(b as _);
        }
    }

    pub fn round(&self, r: &RECT, radius: i32, argb: u32) {
        if r.right > r.left && r.bottom > r.top {
            self.with_path(|p| {
                Self::round_path(p, r, radius);
                self.paint_path(p, argb);
            });
        }
    }

    pub fn outline(&self, r: &RECT, radius: i32, width: f32, argb: u32) {
        self.with_path(|p| {
            Self::round_path(p, r, radius);
            self.stroke(p, width, argb);
        });
    }

    fn stroke(&self, p: *mut GpPath, width: f32, argb: u32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(argb, width, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(self.g, pen, p);
            GdipDeletePen(pen);
        }
    }

    /// Part of a circle, for progress rings. Degrees, clockwise from the top.
    pub fn arc(&self, r: &RECT, width: f32, argb: u32, from: f32, sweep: f32) {
        self.with_path(|p| {
            unsafe { GdipAddPathArcI(p, r.left, r.top, r.right - r.left, r.bottom - r.top, from - 90.0, sweep) };
            self.stroke(p, width, argb);
        });
    }

    pub fn icon(&self, i: Icon, cx: i32, cy: i32, size: i32, rgb: u32) {
        let k = size as f32 / 24.0;
        let (ox, oy) = (cx as f32 - size as f32 / 2.0, cy as f32 - size as f32 / 2.0);
        let mut words = icon_path(i).split_whitespace();
        let mut filled = false;
        self.with_path(|p| {
            let mut at = pt(0.0, 0.0);
            loop {
                let Some(op) = words.next() else { break };
                let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
                let mut xy = || {
                    let (x, y) = (n(), n());
                    pt(ox + x * k, oy + y * k)
                };
                unsafe {
                    match op {
                        "M" => {
                            GdipStartPathFigure(p);
                            at = xy();
                        }
                        "L" => {
                            let to = xy();
                            GdipAddPathLine(p, at.X, at.Y, to.X, to.Y);
                            at = to;
                        }
                        "C" => {
                            let (a, b, c) = (xy(), xy(), xy());
                            GdipAddPathBezier(p, at.X, at.Y, a.X, a.Y, b.X, b.Y, c.X, c.Y);
                            at = c;
                        }
                        "O" => {
                            let c = xy();
                            let r = n() * k;
                            GdipStartPathFigure(p);
                            GdipAddPathEllipse(p, c.X - r, c.Y - r, r * 2.0, r * 2.0);
                        }
                        "Z" => {
                            GdipClosePathFigure(p);
                        }
                        _ => filled = true,
                    }
                }
            }
            if filled {
                self.paint_path(p, solid(rgb));
            }
            self.stroke(p, 1.7 * k, solid(rgb));
        });
    }

    /// Filled polygon, used by the logo and the home page.
    pub fn poly(&self, pts: &[(f32, f32)], argb: u32) {
        let v: Vec<PointF> = pts.iter().map(|p| pt(p.0, p.1)).collect();
        self.with_path(|p| {
            unsafe { GdipAddPathPolygon(p, v.as_ptr(), v.len() as i32) };
            self.paint_path(p, argb);
        });
    }

    pub fn dot(&self, cx: f32, cy: f32, r: f32, argb: u32) {
        self.with_path(|p| {
            unsafe { GdipAddPathEllipse(p, cx - r, cy - r, r * 2.0, r * 2.0) };
            self.paint_path(p, argb);
        });
    }

    /// The mark: an open eye with three lashes. `back` is the colour behind it.
    pub fn logo(&self, x: i32, y: i32, size: i32, main: u32, back: u32) {
        let k = size as f32 / 100.0;
        let at = |p: (f32, f32)| (x as f32 + p.0 * k, y as f32 + p.1 * k);
        self.with_path(|p| {
            let v = [(4.0, 58.0), (24.0, 22.0), (76.0, 22.0), (96.0, 58.0), (76.0, 94.0), (24.0, 94.0), (4.0, 58.0)].map(at).map(|q| pt(q.0, q.1));
            unsafe { GdipAddPathBeziers(p, v.as_ptr(), v.len() as i32) };
            self.paint_path(p, solid(main));
        });
        let c = at((50.0, 58.0));
        self.dot(c.0, c.1, 19.0 * k, solid(back));
        let c = at((57.0, 51.0));
        self.dot(c.0, c.1, 6.5 * k, solid(main));
        self.with_path(|p| {
            for (a, b) in [((26.0, 24.0), (18.0, 11.0)), ((50.0, 19.0), (50.0, 4.0)), ((74.0, 24.0), (82.0, 11.0))] {
                let (a, b) = (at(a), at(b));
                unsafe {
                    GdipStartPathFigure(p);
                    GdipAddPathLine(p, a.0, a.1, b.0, b.1);
                }
            }
            self.stroke(p, 8.0 * k, solid(main));
        });
    }

    pub fn image(&self, i: &Image, r: &RECT) {
        unsafe { GdipDrawImageRectI(self.g, i.0 as _, r.left, r.top, r.right - r.left, r.bottom - r.top) };
    }

    fn draw(&self, s: &str, r: &mut RECT, f: &Font, rgb: u32, flags: DRAW_TEXT_FORMAT) {
        let mut b: Vec<u16> = s.encode_utf16().take(1200).collect();
        if b.is_empty() {
            return;
        }
        unsafe {
            SelectObject(self.dc, f.0.into());
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, cr(rgb));
            DrawTextW(self.dc, &mut b, r, flags | DT_NOPREFIX);
        }
    }

    /// One line, vertically centred, cut with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, r: &RECT, f: &Font, rgb: u32, align: DRAW_TEXT_FORMAT) {
        self.draw(s, &mut { *r }, f, rgb, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    pub fn para(&self, s: &str, r: &RECT, f: &Font, rgb: u32, align: DRAW_TEXT_FORMAT) {
        self.draw(s, &mut { *r }, f, rgb, align | DT_WORDBREAK);
    }

    pub fn width(&self, s: &str, f: &Font) -> i32 {
        let mut r = RECT::default();
        self.draw(s, &mut r, f, 0, DT_CALCRECT | DT_SINGLELINE);
        r.right
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.g) };
    }
}
