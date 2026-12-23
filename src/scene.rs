//! Home page wallpapers. Each is a formula, not an image file, so the exe stays small and every size is sharp.
//! Two entries have no picture: "Tide" is drawn live by the home page, and "Plain" is just the page colour.
use crate::gfx::{mix, Surface};
use windows::Win32::Graphics::Gdi::HDC;

pub const WALLS: [&str; 8] = ["Tide", "Dusk", "Stargaze", "Moon dunes", "Reef", "Ink", "Songket", "Plain"];
pub const TIDE: usize = 0;
const PLAIN: usize = 7;

/// Has a picture of its own, always dark enough for white text.
pub fn painted(n: usize) -> bool {
    n != TIDE && n < PLAIN
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (ix, iy) = (ix as i32, iy as i32);
    let top = hash(ix, iy) + (hash(ix + 1, iy) - hash(ix, iy)) * sx;
    let low = hash(ix, iy + 1) + (hash(ix + 1, iy + 1) - hash(ix, iy + 1)) * sx;
    top + (low - top) * sy
}

/// Several sizes of noise on top of each other. 0 to 1, mostly near the middle.
fn fbm(mut x: f32, mut y: f32, layers: u32) -> f32 {
    let (mut sum, mut amp) = (0.0, 0.5);
    for _ in 0..layers {
        sum += noise(x, y) * amp;
        (x, y, amp) = (x * 2.03 + 17.3, y * 2.03 + 9.1, amp * 0.5);
    }
    sum
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn grade(stops: &[(f32, u32)], v: f32) -> u32 {
    let n = stops.iter().position(|s| s.0 >= v).unwrap_or(stops.len() - 1).max(1);
    let (a, b) = (stops[n - 1], stops[n]);
    mix(a.1, b.1, ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0))
}

/// Colour at x, y, both counted in picture heights. `wide` is the width, `px` the height in pixels.
fn pixel(n: usize, x: f32, y: f32, wide: f32, px: f32, accent: u32) -> u32 {
    let edge = |at: f32| ((y - at) * px + 0.5).clamp(0.0, 1.0);
    match n {
        1 => {
            // Dusk: a low sun behind rows of misty hills.
            let mut c = grade(&[(0.0, 0x211f45), (0.3, 0x5b3c70), (0.52, 0xb85a6c), (0.68, 0xe98f68), (1.0, 0xf4bd7f)], y);
            c = mix(c, 0x3a2b5a, smooth(0.52, 0.72, fbm(x * 1.6, y * 7.0, 4)) * 0.45);
            let d = ((x - wide * 0.70).powi(2) + (y - 0.56).powi(2)).sqrt();
            c = mix(c, 0xffd59a, 0.55 * (-d * 6.0).exp());
            c = mix(c, 0xffefcf, ((0.085 - d) * px + 0.5).clamp(0.0, 1.0));
            for i in 0..5 {
                let f = i as f32;
                let top = 0.60 + f * 0.085 + (fbm(x * (1.5 + f * 0.35) + f * 13.7, f * 3.1, 5) - 0.5) * 0.24;
                let body = mix(0xa65a68, 0x15132c, f / 4.0);
                c = mix(c, mix(body, 0xe08d70, (0.45 - f * 0.1) * smooth(0.0, 0.16, y - top)), edge(top));
            }
            c
        }
        2 => {
            // Stargaze: the milky way over a line of pines.
            let mut c = grade(&[(0.0, 0x05070f), (0.55, 0x0f1c33), (0.85, 0x24405a), (1.0, 0x35586a)], y);
            let far = (y - 0.62 + (x - wide * 0.5) * 0.45).abs();
            let band = (-far * far * 26.0).exp() * smooth(0.25, 0.75, fbm(x * 4.0, y * 4.0, 5));
            c = mix(c, 0x9a92c8, band * 0.55);
            for (cells, big) in [(70.0, 0.9), (34.0, 1.5)] {
                let (gx, gy) = ((x * cells).floor(), (y * cells).floor());
                let pick = hash(gx as i32, gy as i32 + 900);
                if pick > 0.93 - band * 0.35 {
                    let (sx, sy) = ((gx + 0.2 + 0.6 * hash(gx as i32 + 77, gy as i32)) / cells, (gy + 0.2 + 0.6 * hash(gx as i32, gy as i32 + 77)) / cells);
                    let d = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() * px;
                    c = mix(c, 0xf2f4ff, (big * (px / 800.0).max(0.6) + 0.4 - d).clamp(0.0, 1.0) * (0.35 + 0.65 * hash(gx as i32 + 5, gy as i32)));
                }
            }
            for (step, low, tone) in [(0.052f32, 0.90f32, 0x0d1a26), (0.075, 0.97, 0x060c14)] {
                let base = low + (fbm(x * 1.3, low * 9.0, 3) - 0.5) * 0.12;
                c = mix(c, tone, edge(base));
                for k in -1..=1 {
                    let i = (x / step).floor() + k as f32;
                    let r = hash(i as i32, (low * 100.0) as i32);
                    let (mid, tall) = ((i + 0.3 + 0.4 * r) * step, step * (1.7 + 1.9 * r));
                    let down = (y - (base - tall)) / tall;
                    if (0.0..1.1).contains(&down) {
                        let reach = step * 0.55 * down * (0.62 + 0.38 * (down * 7.0).fract());
                        c = mix(c, tone, ((reach - (x - mid).abs()) * px + 0.5).clamp(0.0, 1.0));
                    }
                }
            }
            c
        }
        3 => {
            // Moon dunes: silver light on one side of every ridge.
            let mut c = grade(&[(0.0, 0x0a1226), (0.5, 0x23385c), (0.75, 0x5b7396)], y);
            let (dx, dy) = (x - wide * 0.24, y - 0.24);
            let d = (dx * dx + dy * dy).sqrt();
            c = mix(c, 0xb9cdee, 0.4 * (-d * 7.0).exp());
            let bite = ((dx - 0.032).powi(2) + (dy + 0.018).powi(2)).sqrt();
            c = mix(c, 0xf3f0e2, ((0.062 - d) * px + 0.5).clamp(0.0, 1.0) * ((bite - 0.055) * px + 0.5).clamp(0.0, 1.0));
            for i in 0..4 {
                let f = i as f32;
                // Sharp crests between soft hollows. The shadow line runs down from each crest at a slant.
                let ridge = |x: f32| 0.60 + f * 0.115 + 0.05 * (x * (1.7 - f * 0.2) + f * 2.3).sin() - 0.10 * (1.0 - (x * (2.3 - f * 0.25) + f * 1.9).sin().abs()).powi(2);
                let top = ridge(x);
                let at = x - (y - top).max(0.0) * 0.9 - 0.02 * (y * 14.0 + f).sin();
                let slope = (ridge(at + 0.004) - ridge(at - 0.004)) / 0.008;
                let lit = smooth(-0.10, 0.10, slope);
                let near = f / 3.0;
                let body = mix(mix(0x3e5276, 0x131c33, near), mix(0x9fb0cc, 0x5a6c90, near), lit);
                let ripple = ((y - top) * 210.0 / (1.0 + f * 0.4) + fbm(x * 9.0, y * 9.0, 2) * 9.0).sin();
                let body = mix(body, 0x0b1224, (ripple * 0.5 + 0.5) * 0.12 + smooth(0.0, 0.5, y - top) * 0.5);
                c = mix(c, body, edge(top));
            }
            c
        }
        4 => {
            // Reef: light falling through water.
            let mut c = grade(&[(0.0, 0x1c8fa3), (0.35, 0x0d5f80), (0.75, 0x07304f), (1.0, 0x041c33)], y);
            let turn = (x - wide * 0.58) / (y + 0.55);
            let ray = smooth(0.45, 0.8, noise(turn * 9.0 + 40.0, 0.0) * 0.6 + noise(turn * 23.0, 4.0) * 0.4);
            c = mix(c, 0xa8f0e4, ray * 0.34 * (1.0 - y).powi(2));
            c = mix(c, 0xc8fff4, 0.35 * smooth(0.10, 0.0, y) * noise(x * 14.0, y * 40.0));
            let (gx, gy) = ((x * 11.0).floor(), (y * 11.0).floor());
            if hash(gx as i32 + 31, gy as i32) > 0.86 {
                let r = 0.004 + 0.011 * hash(gx as i32, gy as i32 + 3);
                let d = ((x - (gx + 0.5) / 11.0).powi(2) + (y - (gy + 0.5) / 11.0).powi(2)).sqrt();
                c = mix(c, 0xd9fff8, ((1.0 - ((d - r) * px).abs() * 0.8).max(0.0)) * 0.45);
                c = mix(c, 0xd9fff8, ((r - d) * px).clamp(0.0, 1.0) * 0.07);
            }
            for (f, tone, tip) in [(0.0, 0x0b3d57, 0x1a5f72), (1.0, 0x5a2348, 0x9a3f5f), (2.0, 0x03121f, 0x0a2a3d)] {
                let branch = 0.05 * (x * (31.0 + f * 9.0) + f * 5.0).sin().abs() * noise(x * 6.0 + f * 7.0, 1.0);
                let top = 0.80 + f * 0.055 - (fbm(x * 2.4 + f * 21.0, f, 4) - 0.42) * 0.34 - branch;
                c = mix(c, mix(tip, tone, smooth(0.0, 0.07, y - top)), edge(top));
            }
            c
        }
        5 => {
            // Ink: slow swirls in the theme colour.
            let (qx, qy) = (fbm(x * 1.7, y * 1.7, 4), fbm(x * 1.7 + 5.2, y * 1.7 + 1.3, 4));
            let r = fbm(x * 1.7 + 3.4 * qx, y * 1.7 + 3.4 * qy, 5);
            let c = mix(0x0a0e14, mix(accent, 0x0a0e14, 0.35), smooth(0.34, 0.72, r));
            let c = mix(c, mix(accent, 0x1a1440, 0.6), smooth(0.45, 0.75, qy) * 0.6);
            mix(c, mix(accent, 0xffffff, 0.35), smooth(0.60, 0.78, r) * 0.35)
        }
        _ => {
            // Songket: gold thread on dark red cloth.
            let size = 0.17;
            let row = (y / size).floor();
            let (u, v) = ((x / size + 0.5 * (row as i32 & 1) as f32).rem_euclid(1.0) - 0.5, (y / size).rem_euclid(1.0) - 0.5);
            let aa = 1.6 / (size * px);
            let line = |d: f32, w: f32| 1.0 - smooth(w, w + aa, d.abs());
            let far = u.abs() + v.abs();
            let r = (u * u + v * v).sqrt();
            let petal = 0.115 + 0.055 * (v.atan2(u) * 8.0).cos();
            let mut gold = line(far - 0.47, 0.014).max(line(far - 0.40, 0.006)).max(1.0 - smooth(petal, petal + aa, r));
            gold = gold.max(line(r - 0.215, 0.008));
            let (cu, cv) = (0.5 - u.abs(), 0.5 - v.abs());
            gold = gold.max(1.0 - smooth(0.07, 0.07 + aa, cu + cv));
            if r < 0.04 {
                gold = 0.0;
            }
            let cloth = mix(0x4a1024, 0x300918, smooth(0.2, 0.5, far));
            let weave = 0.86 + 0.14 * (if (y * 260.0) as i32 & 1 == 0 { x * 260.0 } else { x * 260.0 + 1.5 } * 1.05).sin();
            let c = mix(cloth, mix(0xd9a441, 0x8a5a1c, fbm(x * 3.0, y * 3.0, 3)), gold);
            // Darker in the middle, where the clock and search box sit.
            let mid = ((x - wide * 0.5).powi(2) * 0.9 + (y - 0.45).powi(2) * 1.6).sqrt();
            mix(0x14050b, c, weave * (0.34 + 0.5 * smooth(0.1, 0.75, mid)))
        }
    }
}

/// Paint a wallpaper, using every processor core.
pub fn render(like: HDC, n: usize, w: i32, h: i32, accent: u32) -> Surface {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    // Small previews are the full picture shrunk, or its detail would turn to noise.
    let fine = if h < 200 { 5 } else { 1 };
    let mut px = vec![0u32; w * h];
    let cores = std::thread::available_parallelism().map_or(2, |c| c.get()).min(16);
    let rows = h.div_ceil(cores * 4);
    let next = std::sync::Mutex::new(px.chunks_mut(rows * w).enumerate());
    std::thread::scope(|s| {
        for _ in 0..cores {
            s.spawn(|| loop {
                let Some((part, out)) = next.lock().ok().and_then(|mut n| n.next()) else { return };
                for (i, p) in out.iter_mut().enumerate() {
                    let (x, y) = (i % w, part * rows + i / w);
                    let k = (h * fine) as f32;
                    let mut sum = [0u32; 3];
                    for j in 0..fine * fine {
                        let (sx, sy) = ((x * fine + j % fine) as f32 + 0.5, (y * fine + j / fine) as f32 + 0.5);
                        let c = pixel(n, sx / k, sy / k, w as f32 / h as f32, k, accent);
                        for (s, shift) in sum.iter_mut().zip([16, 8, 0]) {
                            *s += c >> shift & 255;
                        }
                    }
                    let all = (fine * fine) as u32;
                    *p = (sum[0] / all) << 16 | (sum[1] / all) << 8 | sum[2] / all;
                }
            });
        }
    });
    Surface::from_pixels(like, w as i32, h as i32, &px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpapers_leave_white_text_readable() {
        for n in (0..WALLS.len()).filter(|&n| painted(n)) {
            // The strip behind the clock and the date.
            let mut sum = 0.0;
            for i in 0..400 {
                let (x, y) = (0.55 + (i % 20) as f32 * 0.025, 0.12 + (i / 20) as f32 * 0.015);
                let c = pixel(n, x, y, 1.6, 800.0, 0x54c7b4);
                sum += (c >> 16 & 255) as f32 * 0.3 + (c >> 8 & 255) as f32 * 0.59 + (c & 255) as f32 * 0.11;
            }
            assert!(sum / 400.0 < 130.0, "{} is too bright: {}", WALLS[n], sum / 400.0);
        }
    }
}
