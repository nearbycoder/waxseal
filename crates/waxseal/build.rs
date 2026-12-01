//! Windows: embeds the app icon and version information in `waxseal.exe`.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/waxseal.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/icons/waxseal.ico");
        res.set("ProductName", "Waxseal");
        res.set("FileDescription", "Waxseal");
        res.set("InternalName", "waxseal");
        res.set("OriginalFilename", "waxseal.exe");
        res.set("LegalCopyright", "Copyright © 2026 the Waxseal authors");
        if let Err(e) = res.compile() {
            panic!("embedding the Windows resources: {e}");
        }
    }
}
