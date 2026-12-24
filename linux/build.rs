//! Reads brand.txt and hands it to the code.
fn main() {
    println!("cargo:rerun-if-changed=brand.txt");
    let text = std::fs::read_to_string("brand.txt").expect("brand.txt is missing");
    let lines: Vec<(&str, &str)> = text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect();
    for k in ["name", "tagline", "author", "website", "copyright"] {
        println!("cargo:rustc-env=BRAND_{}={}", k.to_uppercase(), lines.iter().find(|l| l.0 == k).map_or("", |l| l.1));
    }
}
