//! Offering the app to Windows as a browser. Only done when asked for, only for this user, and it can be undone.
use crate::store::NAME;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

fn client() -> String {
    format!("Software\\Clients\\StartMenuInternet\\{NAME}")
}
fn kind() -> String {
    format!("Software\\Classes\\{NAME}Page")
}

fn put(key: &str, name: &str, value: &str) -> bool {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) }.is_ok()
}

pub fn registered() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\RegisteredApplications"), &HSTRING::from(NAME), RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn register() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.display();
    let (client, kind) = (client(), kind());
    let caps = format!("{client}\\Capabilities");
    let open = format!("\"{exe}\" \"%1\"");
    let page = format!("{NAME}Page");
    let mut ok = put(&kind, "", &format!("{NAME} page"))
        && put(&kind, "URL Protocol", "")
        && put(&format!("{kind}\\DefaultIcon"), "", &format!("{exe},0"))
        && put(&format!("{kind}\\shell\\open\\command"), "", &open)
        && put(&client, "", NAME)
        && put(&format!("{client}\\DefaultIcon"), "", &format!("{exe},0"))
        && put(&format!("{client}\\shell\\open\\command"), "", &format!("\"{exe}\""))
        && put(&caps, "ApplicationName", NAME)
        && put(&caps, "ApplicationIcon", &format!("{exe},0"))
        && put(&caps, "ApplicationDescription", env!("BRAND_TAGLINE"));
    for p in ["http", "https"] {
        ok &= put(&format!("{caps}\\URLAssociations"), p, &page);
    }
    for p in [".htm", ".html"] {
        ok &= put(&format!("{caps}\\FileAssociations"), p, &page);
    }
    ok &= put("Software\\RegisteredApplications", NAME, &caps);
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    ok
}

pub fn unregister() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w!("Software\\RegisteredApplications"), &HSTRING::from(NAME));
        for k in [client(), kind()] {
            let k = HSTRING::from(k);
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_browser_entries_come_and_go() {
        assert!(!registered());
        assert!(register() && registered());
        unregister();
        assert!(!registered());
        let gone = |k: String| unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(k), None, RRF_RT_ANY, None, None, None) }.is_err();
        assert!(gone(client()) && gone(kind()));
    }
}
