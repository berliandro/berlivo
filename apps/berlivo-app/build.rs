//! Embeds the Windows icon and version metadata into berlivo-app.exe so
//! Explorer, the taskbar, Start Menu shortcuts and file properties show the
//! real Berlivo identity instead of a generic executable icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/berlivo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/berlivo.ico");
    res.set("ProductName", "Berlivo");
    res.set("FileDescription", "Berlivo - cloud voice-to-text");
    res.set("OriginalFilename", "berlivo-app.exe");
    res.set("InternalName", "berlivo-app");
    res.set("CompanyName", "Berliandro");
    res.set("LegalCopyright", "Copyright (c) Berliandro");
    res.set("FileVersion", &version);
    res.set("ProductVersion", &version);
    res.set_language(0x0409); // English (US)
    res.compile()
        .expect("compiling Berlivo Windows icon + version resources");
}
