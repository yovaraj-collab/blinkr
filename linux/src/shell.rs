//! The app's place on the desktop: its icon among the other apps, and being the default browser. A portable app has
//! neither until it is asked to. It is a small file and an icon in the person's own folder, and both can be taken away again.
use crate::store::NAME;
use gtk::glib;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// The window tells the desktop this name, and the desktop finds the icon by it.
pub const ID: &str = "blinkr";
const KINDS: [&str; 4] = ["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml"];

fn files() -> (PathBuf, PathBuf) {
    let d = glib::user_data_dir();
    (d.join("applications").join(format!("{ID}.desktop")), d.join("icons/hicolor/256x256/apps").join(format!("{ID}.png")))
}

pub fn registered() -> bool {
    files().0.exists()
}

/// A path as the "Exec" line wants it.
fn quoted(p: &str) -> String {
    let mut s = String::from("\"");
    for c in p.chars() {
        match c {
            '\\' => s += "\\\\\\\\",
            '"' | '`' | '$' => { s += "\\\\"; s.push(c) }
            '%' => s += "%%",
            c => s.push(c),
        }
    }
    s + "\""
}

fn entry(exe: &str) -> String {
    let exe = quoted(exe);
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName={NAME}\nGenericName=Web Browser\nComment={}\nExec={exe} %u\nIcon={ID}\nTerminal=false\nStartupNotify=true\nStartupWMClass={ID}\nCategories=Network;WebBrowser;\nMimeType={};\nActions=private;\n\n[Desktop Action private]\nName=New private window\nExec={exe} --private\n",
        env!("BRAND_TAGLINE"), KINDS.join(";")
    )
}

fn quiet(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Add the app to the desktop's list of apps. True when it is there now.
pub fn register() -> bool {
    let (app, icon) = files();
    let Ok(exe) = std::env::current_exe() else { return false };
    let put = |p: &PathBuf, b: &[u8]| p.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(p, b).is_ok();
    let ok = put(&icon, ICON) && put(&app, entry(&exe.to_string_lossy()).as_bytes());
    if let Some(d) = app.parent() {
        quiet("update-desktop-database", &[&d.to_string_lossy()]);
    }
    ok
}

/// Make it the browser that opens links. True when the desktop agreed.
pub fn make_default() -> bool {
    let name = format!("{ID}.desktop");
    quiet("xdg-settings", &["set", "default-web-browser", &name]) || quiet("xdg-mime", &["default", &name, KINDS[0], KINDS[1]]) || by_ourselves(&name)
}

/// For a desktop without those two programs.
fn by_ourselves(name: &str) -> bool {
    use gtk::gio::{prelude::AppInfoExt, AppInfo};
    let me = AppInfo::all().into_iter().find(|a| a.id().is_some_and(|i| i == name));
    me.is_some_and(|a| KINDS[..2].iter().all(|k| a.set_as_default_for_type(k).is_ok()))
}

pub fn unregister() {
    let (app, icon) = files();
    let _ = std::fs::remove_file(&app);
    let _ = std::fs::remove_file(icon);
    if let Some(d) = app.parent() {
        quiet("update-desktop-database", &[&d.to_string_lossy()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strange_folders_are_quoted() {
        assert_eq!(quoted("/home/a b/50%/$x"), "\"/home/a b/50%%/\\\\$x\"");
        let e = entry("/opt/blinkr");
        assert!(e.contains("Exec=\"/opt/blinkr\" %u\n") && e.contains("MimeType=x-scheme-handler/http;") && e.contains("text/html;"));
    }
}
