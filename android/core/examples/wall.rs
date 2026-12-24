//! Writes a wallpaper as a picture: cargo run --release --example wall -- 6 540 1100 out.ppm
#[path = "../src/scene.rs"]
#[allow(dead_code)]
mod scene;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (n, w, h) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    out.extend(scene::render(n, w, h, 0x54c7b4).iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
    std::fs::write(&a[4], out).unwrap();
}
