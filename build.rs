//! Reads brand.txt, exposes it to the code, and stamps the icon, version info and manifest into the exe.
use std::collections::HashMap;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=brand.txt");
    println!("cargo:rerun-if-changed=assets/app.ico");
    let text = std::fs::read_to_string("brand.txt").expect("brand.txt is missing");
    let brand: HashMap<&str, &str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect();
    let get = |k: &str| brand.get(k).copied().unwrap_or("");
    for k in ["name", "tagline", "author", "website", "copyright"] {
        println!("cargo:rustc-env=BRAND_{}={}", k.to_uppercase(), get(k));
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico");
    res.set_manifest(MANIFEST);
    res.set("ProductName", get("name"));
    res.set("FileDescription", &format!("{} browser", get("name")));
    res.set("CompanyName", get("author"));
    res.set("LegalCopyright", get("copyright"));
    res.set("OriginalFilename", &format!("{}.exe", get("name")));
    res.compile().expect("could not embed the icon and version info");
}
