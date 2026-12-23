//! Home page wallpapers. Each is a formula, not an image file, so the exe stays small and every size is sharp.
//! Two entries have no picture: "Tide" is drawn live by the home page, and "Plain" is just the page colour.
use crate::gfx::{mix, Surface};
use windows::Win32::Graphics::Gdi::HDC;

pub const WALLS: [&str; 8] = ["Tide", "Dusk", "Stargaze", "Moon dunes", "Reef", "Ink", "Sanskrit", "Plain"];
pub const TIDE: usize = 0;
const SANSKRIT: usize = 6;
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
fn pixel(n: usize, x: f32, y: f32, wide: f32, px: f32, accent: u32, verse: &Verse) -> u32 {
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
            // Sanskrit: a verse cut into temple stone and gilded, a lotus behind it, towers below.
            let (cx, cy) = (x - wide * 0.5, y - 0.42);
            let r = (cx * cx + cy * cy).sqrt();
            let grain = fbm(x * 5.0, y * 5.0, 5);
            let mut c = mix(grade(&[(0.0, 0x1a0e12), (0.55, 0x3a1a14), (0.85, 0x7a3a17), (1.0, 0xa85a1e)], y), 0x0d0608, 0.65 * smooth(0.3, 0.75, grain));
            let gold = mix(0xe2aa4a, 0x8f5a20, smooth(0.35, 0.65, fbm(x * 2.2 + 7.0, y * 2.2, 3)));
            // The three lines of the verse, over and over. They step back behind the clock and the search box.
            let row = (y / LINE).floor();
            let (cut, lip) = (verse.at(row as i32, x - wide * 0.5, y - row * LINE), verse.at(row as i32, x - wide * 0.5 - 0.0016, y - row * LINE - 0.0016));
            let calm = smooth(0.30, 0.62, (cx * cx * 0.55 + cy * cy).sqrt()) * (0.25 + 0.75 * smooth(0.92, 0.66, y));
            c = mix(c, 0x080304, lip * (0.25 + 0.4 * calm));
            c = mix(c, gold, cut * (0.10 + 0.52 * calm));
            c = mix(c, 0x080304, 0.5 * (1.0 - ((y - row * LINE) * px).min(1.6) / 1.6));
            // Lotus: rings of petals, each ring turned by half a petal.
            let turn = cx.atan2(-cy);
            let mut lotus = 0.0f32;
            for (count, inner, outer) in [(8.0f32, 0.075f32, 0.155f32), (16.0, 0.165, 0.245), (24.0, 0.255, 0.325)] {
                for half in [0.0, 0.5] {
                    let a = ((turn / std::f32::consts::TAU * count + half).rem_euclid(1.0) - 0.5) * 2.0;
                    let tip = inner + (outer - inner) * (1.0 - a.abs().powf(1.7)).max(0.0).sqrt();
                    lotus = lotus.max((1.3 - (r - tip).abs() * px * 0.8).clamp(0.0, 1.0) * if half == 0.0 { 1.0 } else { 0.45 });
                }
                lotus = lotus.max((1.2 - (r - inner).abs() * px).clamp(0.0, 1.0));
            }
            for ring in [0.338, 0.350] {
                lotus = lotus.max((1.3 - (r - ring).abs() * px).clamp(0.0, 1.0));
            }
            c = mix(c, gold, lotus * 0.30);
            // Temple towers: a curved spire, a ribbed disc and a finial.
            c = mix(c, 0xf0a24a, 0.30 * smooth(0.40, 0.0, (y - 0.98).abs()) * smooth(0.95, 0.1, cx.abs()));
            for (at, half, tall, tone) in TOWERS {
                let (dx, up) = ((cx - at).abs(), (1.0 - y) / tall);
                let ledge = 1.0 - 0.05 * smooth(0.72, 0.80, (up * 17.0).fract());
                let body = half * if up < 0.10 { 1.12 } else { (1.0 - 0.86 * up.min(1.0).powf(2.3)) * ledge };
                let reach = match up {
                    _ if up < 0.80 => body,
                    _ if up < 0.82 => half * 0.30,
                    _ if up < 0.875 => half * 0.56 * (1.0 - ((up - 0.8475) / 0.0275).powi(2)).max(0.0).sqrt().max(0.4),
                    _ if up < 0.935 => half * 0.22 * (1.0 - ((up - 0.905) / 0.03).powi(2)).max(0.0).sqrt().max(0.25),
                    _ => half * (1.0 - up).max(-1.0) * 0.9,
                };
                // Upright bands catch the lamp light along their edges.
                let band = if up < 0.80 { smooth(0.80, 1.0, (dx / body.max(1e-4) * 2.6).fract()) * 0.22 + 0.10 * smooth(0.72, 0.80, (up * 17.0).fract()) } else { 0.38 };
                c = mix(c, mix(tone, 0xc87a34, band), ((reach - dx) * px + 0.5).clamp(0.0, 1.0));
            }
            c = mix(c, 0x0c0507, edge(0.968));
            // Darker in the middle, for the words on top.
            mix(c, 0x0c0608, 0.45 * smooth(0.55, 0.0, (cx * cx * 0.6 + cy * cy * 1.4).sqrt()))
        }
    }
}

/// Height of one line of the verse, in picture heights.
const LINE: f32 = 0.0885;
/// Place from the middle, half the width, height, colour. The far ones come first.
const TOWERS: [(f32, f32, f32, u32); 7] = [
    (-0.35, 0.050, 0.23, 0x3a1a14), (0.36, 0.052, 0.25, 0x3a1a14), (0.88, 0.052, 0.24, 0x3a1a14),
    (-0.80, 0.072, 0.35, 0x220e0d), (0.63, 0.080, 0.38, 0x220e0d), (-0.57, 0.092, 0.42, 0x14080a), (0.0, 0.056, 0.17, 0x14080a),
];

/// "From the unreal lead me to the real, from darkness to light, from death to immortality."
/// The Pavamana mantra of the Brihadaranyaka Upanishad, as outlines, so it looks the same on every PC.
/// One line of the file is one line of the verse: its width, then closed shapes of x y pairs. 400 units are one em.
const VERSE: &str = include_str!("../assets/verse.txt");

/// The verse drawn at the size it is needed: how much of each pixel the letters cover.
struct Verse {
    lines: Vec<(usize, Vec<u8>)>,
    high: usize,
    px: f32,
}

impl Verse {
    fn new(px: f32) -> Self {
        let high = (LINE * px).ceil() as usize;
        let k = LINE * px / 640.0; // units to pixels
        let lines = VERSE.lines().filter_map(|l| {
            let (wide, shapes) = l.split_once('|')?;
            let w = ((wide.parse::<f32>().ok()? + 150.0) * k).ceil() as usize; // and a gap before it starts again
            let mut sides = vec![];
            for s in shapes.split(';') {
                let n: Vec<f32> = s.split(' ').filter_map(|v| v.parse().ok()).collect();
                let p: Vec<(f32, f32)> = n.chunks_exact(2).map(|p| (p[0] * k, (p[1] + 440.0) * k)).collect();
                sides.extend((0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])));
            }
            const FINE: usize = 4;
            let mut sum = vec![0.0f32; w * high];
            for sub in 0..high * FINE {
                let y = (sub as f32 + 0.5) / FINE as f32;
                let mut hits: Vec<(f32, i32)> = sides
                    .iter()
                    .filter(|(a, b)| (a.1 <= y) != (b.1 <= y))
                    .map(|(a, b)| (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), if a.1 < b.1 { 1 } else { -1 }))
                    .collect();
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut depth = 0;
                for i in 0..hits.len().saturating_sub(1) {
                    depth += hits[i].1;
                    let (a, b) = (hits[i].0.max(0.0), hits[i + 1].0.min(w as f32));
                    if depth != 0 && b > a {
                        for x in a as usize..(b.ceil() as usize).min(w) {
                            let part = (b.min(x as f32 + 1.0) - a.max(x as f32)).max(0.0);
                            sum[sub / FINE * w + x] += part / FINE as f32;
                        }
                    }
                }
            }
            Some((w, sum.iter().map(|v| (v.min(1.0) * 255.0) as u8).collect()))
        });
        Self { lines: lines.collect(), high, px }
    }

    /// `x` from the middle of the picture, `y` from the top of the row, both in picture heights.
    fn at(&self, row: i32, x: f32, y: f32) -> f32 {
        let Some((w, ink)) = self.lines.get(row.rem_euclid(3) as usize) else { return 0.0 };
        // Every second row starts half a line further on.
        let shift = if row & 1 == 0 { *w as f32 * 0.5 } else { 0.0 };
        let (x, y) = ((x * self.px + shift).floor() as i64, y * self.px);
        if y < 0.0 || y as usize >= self.high {
            return 0.0;
        }
        ink[y as usize * w + x.rem_euclid(*w as i64) as usize] as f32 / 255.0
    }
}

/// Paint a wallpaper, using every processor core.
pub fn render(like: HDC, n: usize, w: i32, h: i32, accent: u32) -> Surface {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    // Small previews are the full picture shrunk, or its detail would turn to noise.
    let fine = if h < 200 { 5 } else { 1 };
    let verse = &if n == SANSKRIT { Verse::new((h * fine) as f32) } else { Verse { lines: vec![], high: 0, px: 0.0 } };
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
                        let c = pixel(n, sx / k, sy / k, w as f32 / h as f32, k, accent, verse);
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
        let verse = Verse::new(800.0);
        for n in (0..WALLS.len()).filter(|&n| painted(n)) {
            // The strip behind the clock and the date.
            let mut sum = 0.0;
            for i in 0..400 {
                let (x, y) = (0.55 + (i % 20) as f32 * 0.025, 0.12 + (i / 20) as f32 * 0.015);
                let c = pixel(n, x, y, 1.6, 800.0, 0x54c7b4, &verse);
                sum += (c >> 16 & 255) as f32 * 0.3 + (c >> 8 & 255) as f32 * 0.59 + (c & 255) as f32 * 0.11;
            }
            assert!(sum / 400.0 < 130.0, "{} is too bright: {}", WALLS[n], sum / 400.0);
        }
    }

    #[test]
    fn verse_has_three_lines_of_letters() {
        let v = Verse::new(800.0);
        assert_eq!(v.lines.len(), 3);
        for (w, ink) in &v.lines {
            let part = ink.iter().map(|&i| i as f32).sum::<f32>() / 255.0 / ink.len() as f32;
            assert!(ink.len() == w * v.high && (0.05..0.4).contains(&part), "{part}");
        }
    }
}
