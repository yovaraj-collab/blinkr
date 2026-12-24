//! Home page wallpapers. Each is a formula, not an image file, so the app stays small and every size is sharp.
//! Two entries have no picture: "Tide" is drawn live by the home page, and "Plain" is just the page colour.

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| {
        let (x, y) = ((a >> s & 0xff) as f32, (b >> s & 0xff) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    c(16) | c(8) | c(0)
}

/// Kept in the same order in Look.kt.
#[cfg_attr(not(test), allow(dead_code))]
pub const WALLS: [&str; 8] = ["Tide", "Dusk", "Stargaze", "Moon dunes", "Reef", "Ink", "Chola empire", "Plain"];
#[cfg(test)]
pub const TIDE: usize = 0;
const CHOLA: usize = 6;
#[cfg(test)]
const PLAIN: usize = 7;

#[cfg(test)]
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
            // Chola empire: a great temple tower at sunset, ships of the fleet on the sea, and an inscription in the stone.
            let cx = x - wide * 0.5;
            let mut c = grade(&[(0.0, 0x130a1e), (0.26, 0x35122a), (0.46, 0x7a2526), (0.60, 0xc85a28), (SEA, 0xf3b255)], y);
            c = mix(c, 0x2a0e22, 0.55 * smooth(0.50, 0.74, fbm(x * 1.3 + 3.0, y * 8.5, 5)) * smooth(0.02, 0.25, y));
            let sun = -0.555 * (wide / 1.55).min(1.25);
            let d = ((cx - sun).powi(2) + (y - SEA + 0.035).powi(2)).sqrt();
            c = mix(c, 0xffc46a, 0.65 * (-d * 4.2).exp());
            c = mix(c, 0xfff0c4, ((0.074 - d) * px + 0.5).clamp(0.0, 1.0));
            if y > SEA {
                // The sea: long swells, with the sun broken up on them.
                let down = (y - SEA) / (STONE - SEA);
                let swell = fbm(x * (9.0 - 5.0 * down), (y - SEA).sqrt() * 95.0, 3);
                c = mix(grade(&[(0.0, 0xb4562f), (0.25, 0x6a2a2c), (1.0, 0x1b0b1c)], down), 0x12070f, 0.55 * smooth(0.42, 0.62, swell));
                let path = smooth(0.05 + 0.16 * down, 0.0, (cx - sun).abs());
                c = mix(c, 0xffd685, path * smooth(0.40, 0.56, swell) * (0.95 - 0.35 * down));
            }
            for (at, line, size, tone) in SHIPS {
                c = mix(c, tone, ship((cx - at * (wide / 1.55).min(1.25)) / size, (y - line) / size, px * size));
            }
            // The shore the temple stands on.
            // On a tall screen the temple is smaller, to leave the sky to the clock and the search box.
            let (mid, small) = if wide < 0.8 { (0.055, 0.66) } else { (wide * 0.5 - 0.30, 1.0) };
            let shore = SEA + 0.030 + 0.19 * smooth(0.04, 0.62, mid - 0.14 - cx).powf(0.6) + 0.012 * (fbm(x * 14.0, 2.0, 3) - 0.5);
            c = mix(c, mix(0x3a1717, 0x12070d, smooth(0.0, 0.14, y - shore)), edge(shore));
            for (at, foot, tall, half) in [(mid - 0.215 * small, 0.800, 0.17 * small, 0.056 * small), (mid, 0.850, 0.735 * small, 0.205 * small)] {
                let (tone, cover) = tower((cx - at) / half, (foot - y) / tall, px * half);
                c = mix(c, tone, cover);
            }
            for (at, foot, tall, lean) in PALMS {
                let tall = tall * small;
                let p = palm((cx - (mid + at * small)) / tall, (foot - y) / tall, lean, px * tall);
                c = mix(c, 0x10060c, p);
            }
            // The plinth in front: mouldings, and two lines of the inscription, gilded.
            if y > STONE - 0.01 {
                let grain = fbm(x * 22.0, y * 22.0, 4);
                let v = (y - STONE) / (1.0 - STONE);
                let body = grade(&[(0.0, 0x8a4a26), (0.07, 0x5e2d1b), (0.13, 0x1c0b0c), (0.17, 0x4a2318), (0.90, 0x2c1412), (0.93, 0x120709), (1.0, 0x3a1b14)], v);
                let mut s = mix(body, 0x0d0608, 0.75 * smooth(0.40, 0.72, grain));
                for row in 0..2 {
                    let at = STONE + (1.0 - STONE) * 0.19 + row as f32 * LINE;
                    let (cut, lip) = (verse.at(row, cx, y - at), verse.at(row, cx + 0.0010, y - at + 0.0010));
                    s = mix(s, 0x070304, lip * 0.7);
                    s = mix(s, mix(0xf0b95c, 0xa8662a, smooth(0.35, 0.65, fbm(x * 3.0, y * 9.0, 3))), cut * 0.92);
                }
                c = mix(c, s, edge(STONE));
            }
            // Calm behind the clock and the search box.
            mix(c, 0x12080f, 0.34 * smooth(0.50, 0.08, (cx * cx * 0.8 + (y - 0.36) * (y - 0.36) * 1.9).sqrt()))
        }
    }
}

/// Where the sea begins, and the stone in front of it.
const SEA: f32 = 0.655;
const STONE: f32 = 0.868;
/// Height of one line of the inscription, in picture heights.
const LINE: f32 = 0.050;
/// Place from the middle, waterline, size, colour. The far ones come first.
const SHIPS: [(f32, f32, f32, u32); 4] = [(0.02, 0.668, 0.045, 0x7a3226), (-0.36, 0.674, 0.055, 0x5a2222), (-0.665, 0.697, 0.105, 0x2c1016), (-0.265, 0.800, 0.200, 0x16080e)];
/// Place from the big tower, foot, height, lean.
const PALMS: [(f32, f32, f32, f32); 5] = [(-0.285, 0.835, 0.15, -0.10), (-0.325, 0.850, 0.20, 0.08), (0.235, 0.862, 0.24, 0.12), (0.275, 0.868, 0.31, -0.08), (-0.245, 0.866, 0.13, 0.14)];

/// How much of the point a ship covers. `x` and `y` are counted in ship lengths, from the middle of the waterline.
fn ship(x: f32, y: f32, px: f32) -> f32 {
    if x.abs() > 0.75 || !(-1.05..0.02).contains(&y) {
        return 0.0;
    }
    let (up, soft) = (-y, |d: f32| (d * px + 0.5).clamp(0.0, 1.0));
    let mut c = 0.0f32;
    // Hull: a long curve, higher at the stern, with a raised bow.
    let rim = 0.085 + 0.42 * x * x * x.abs() * if x < 0.0 { 1.25 } else { 1.0 } + 0.055 * smooth(-0.33, -0.40, x);
    let keel = (0.95 * (x.abs() - 0.40).max(0.0)).powf(1.15);
    c = c.max(soft(rim - up) * soft(up - keel) * soft(0.58 - x.abs()));
    // Two masts, their sails full of wind from the left.
    for (at, tall, wide) in [(-0.12f32, 0.88f32, 0.185f32), (0.25, 0.68, 0.150)] {
        c = c.max(soft(0.0075 - (x - at).abs()) * soft(tall - up) * soft(up - 0.05));
        let t = (up - 0.20) / (tall - 0.27);
        if (0.0..1.0).contains(&t) {
            let push = 0.075 * (1.0 - (2.0 * t - 1.0).powi(2));
            let half = wide * (1.0 - 0.30 * t);
            let seam = ((t * 5.0).fract() - 0.5).abs() > 0.47;
            c = c.max(soft(half - (x - at - push * 0.8).abs()) * if seam { 0.55 } else { 0.93 });
        }
        // A pennant.
        let far = x - at;
        if (0.0..0.17).contains(&far) {
            c = c.max(soft(0.022 * (1.0 - far / 0.17) - (up - tall + 0.012 + 0.018 * (far * 40.0).sin()).abs()));
        }
    }
    // Oars.
    let oar = ((x + up * 0.5) * 17.0).fract();
    if up < 0.075 && x.abs() < 0.34 && (0.42..0.58).contains(&oar) {
        c = c.max(0.8);
    }
    c
}

/// A palm: colour is the caller's. `x` and `up` are counted in palm heights, from its foot.
fn palm(x: f32, up: f32, lean: f32, px: f32) -> f32 {
    if x.abs() > 0.65 || !(-0.01..1.25).contains(&up) {
        return 0.0;
    }
    let bend = lean * up * up;
    let mut c = ((0.018 - 0.007 * up - (x - bend).abs()) * px + 0.5).clamp(0.0, 1.0) * f32::from(up < 0.99);
    let (dx, dy) = (x - lean, up - 0.98);
    for i in 0..11 {
        // Each leaf leaves the crown at its own angle and hangs down towards its end.
        let a = -0.55 + i as f32 * 0.425;
        let (ca, sa) = (a.cos(), a.sin());
        let long = 0.36 + 0.07 * hash(i, (lean * 100.0) as i32);
        let t = (dx * ca.signum() / (ca.abs().max(0.22) * long)).clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            continue;
        }
        let mid = long * (sa * t - (0.55 + 0.35 * sa.max(0.0)) * t * t);
        let comb = 0.55 + 0.45 * ((t * 26.0).fract() - 0.5).abs() * 2.0;
        c = c.max(((0.040 * (1.0 - t).powf(0.7) * t.powf(0.35) * comb - (dy - mid).abs()) * px + 0.5).clamp(0.0, 1.0));
    }
    c
}

/// A temple tower in the way of the one Rajaraja built at Thanjavur: two storeys, thirteen tiers of small shrines, a dome.
/// `x` counts half widths from the middle, `up` heights from the ground. Gives colour and cover.
fn tower(x: f32, up: f32, px: f32) -> (u32, f32) {
    if x.abs() > 1.2 || !(0.0..1.0).contains(&up) {
        return (0, 0.0);
    }
    const TIERS: f32 = 13.0;
    let (ax, ledge) = (x.abs(), |f: f32, a: f32, b: f32| smooth(a - 0.02, a, f) * smooth(b + 0.02, b, f));
    // Outline, then light and shade: `dark` for recesses, `glow` for edges that catch the sun.
    let mut reach;
    let (mut dark, mut glow) = (0.0f32, 0.0f32);
    if up < 0.20 {
        let v = up / 0.20;
        reach = 0.96 + 0.09 * f32::from(v < 0.10) + 0.05 * (ledge(v, 0.50, 0.56) + ledge(v, 0.93, 1.0));
        let bay = (x * 5.5 + 0.5).rem_euclid(1.0) - 0.5;
        let f = (v * 2.0).fract();
        if v > 0.12 {
            // Niches between the pilasters.
            let arch = 0.26 * (1.0 - ((f - 0.55).max(0.0) / 0.25).powi(2)).max(0.0).sqrt();
            dark = if (0.15..0.80).contains(&f) && bay.abs() < arch { 0.75 } else { 0.0 };
            glow = 0.5 * smooth(0.42, 0.48, bay.abs());
        }
        glow = glow.max(0.7 * (ledge(v, 0.50, 0.56) + ledge(v, 0.93, 1.0)));
    } else if up < 0.80 {
        let v = (up - 0.20) / 0.60 * TIERS;
        let (tier, f) = (v.floor(), v.fract());
        let half = 0.90 - 0.62 * tier / (TIERS - 1.0);
        // Each tier: a low wall, a cornice, and a row of little domed shrines on it.
        let count = 2.0 * (8.4 - tier * 0.42).floor() + 1.0; // always odd
        let q = ((x / half * 0.5 + 0.5) * count).clamp(0.0, count - 0.01);
        let (cell, side) = (q.floor(), (q.fract() - 0.5) * 2.0);
        let broad = f32::from((cell - (count - 1.0) / 2.0).abs() < 1.1); // those in the middle are larger
        let dome = 0.62 + (0.28 + 0.10 * broad) * (1.0 - (side.abs() * 0.95).powi(2)).max(0.0).sqrt();
        reach = if f < 0.34 { half * 0.965 } else if f < 0.50 { half * 1.015 } else { half };
        if f < 0.34 {
            dark = 0.40 + 0.35 * f32::from(side.abs() < 0.45);
        } else if f < 0.50 {
            glow = 0.75 * smooth(0.36, 0.48, f);
        } else if f > dome {
            dark = 0.85;
            // The corner ones are round, so the outline steps in above them.
            if cell < 0.5 || cell > count - 1.5 {
                reach = half * (1.0 - 1.0 / count * (1.0 - (1.0 - ((f - 0.62) / 0.38).powi(2)).max(0.0).sqrt()) * 1.4);
            }
        } else {
            glow = 0.45 * smooth(0.10, 0.0, dome - f);
            dark = 0.55 * smooth(0.42, 0.26, (side * side + ((f - 0.60) * 2.4).powi(2)).sqrt());
        }
    } else if up < 0.832 {
        reach = 0.185;
        dark = 0.6;
    } else if up < 0.930 {
        // The dome: a wide brim, then a swelling octagon with a horseshoe arch on its face.
        let v = (up - 0.832) / 0.098;
        reach = 0.275 * (1.0 - (0.93 * v).powf(3.0)).max(0.0).powf(0.62) + 0.055 * smooth(0.20, 0.0, v);
        // The sides of the octagon, and the arch.
        let rib = ((x.abs() / reach.max(0.01)) - 0.42).abs();
        let arch = ((x / 0.095).powi(2) + ((v - 0.34) / 0.30).powi(2)).sqrt();
        dark = (0.65 * smooth(0.74, 0.62, arch)).max(0.22 * f32::from(x > 0.42 * reach));
        glow = (0.7 * smooth(0.20, 0.0, (arch - 0.90).abs())).max(0.45 * smooth(0.035, 0.0, rib)).max(0.5 * smooth(0.18, 0.06, v));
    } else {
        // The finial.
        let v = (up - 0.930) / 0.070;
        reach = match v {
            _ if v < 0.14 => 0.135,
            _ if v < 0.24 => 0.045,
            _ if v < 0.62 => 0.088 * (1.0 - ((v - 0.43) / 0.19).powi(2)).max(0.0).sqrt() + 0.02,
            _ => 0.034 * (1.0 - v) / 0.38,
        };
        glow = 0.9;
    }
    // The sun is low on the left.
    let turn = x / reach.max(0.02);
    let lit = smooth(0.75, -1.05, turn) * (0.45 + 0.55 * smooth(0.0, 0.5, up)) + 0.35 * smooth(0.86, 0.98, -turn);
    let lit = lit * (1.0 - 0.80 * dark) + glow * (0.16 + 0.34 * smooth(0.9, -0.6, turn));
    let tone = grade(&[(0.0, 0x1a0a10), (0.35, 0x57241b), (0.75, 0xb9622c), (1.0, 0xf0a94e)], lit.min(1.0));
    (tone, ((reach - ax) * px + 0.5).clamp(0.0, 1.0))
}

/// "திருமகள் போலப் பெருநிலச் செல்வியுந் தனக்கே யுரிமை பூண்டமை மனக்கொள": that, as well as the goddess of fortune, the goddess
/// of the great earth had become his own. The opening of the inscriptions of Rajaraja I in the Thanjavur temple, as
/// outlines, so it looks the same on every phone.
/// One line of the file is one line of the text: its width, then closed shapes of x y pairs. 400 units are one em.
const VERSE: &str = include_str!("../assets/verse.txt");

/// The text drawn at the size it is needed: how much of each pixel the letters cover.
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
                let p: Vec<(f32, f32)> = n.chunks_exact(2).map(|p| (p[0] * k, (p[1] + 420.0) * k)).collect();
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
        let Some((w, ink)) = self.lines.get(row.rem_euclid(2) as usize) else { return 0.0 };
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
pub fn render(n: usize, w: i32, h: i32, accent: u32) -> Vec<u32> {
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    // Small previews are the full picture shrunk, or its detail would turn to noise.
    let fine = if h < 200 { 5 } else { 1 };
    let verse = &if n == CHOLA { Verse::new((h * fine) as f32) } else { Verse { lines: vec![], high: 0, px: 0.0 } };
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
                    *p = 0xff00_0000 | (sum[0] / all) << 16 | (sum[1] / all) << 8 | sum[2] / all;
                }
            });
        }
    });
    px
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
    fn inscription_has_two_lines_of_letters() {
        let v = Verse::new(800.0);
        assert_eq!(v.lines.len(), 2);
        for (w, ink) in &v.lines {
            let part = ink.iter().map(|&i| i as f32).sum::<f32>() / 255.0 / ink.len() as f32;
            assert!(ink.len() == w * v.high && (0.05..0.4).contains(&part), "{part}");
        }
    }
}
