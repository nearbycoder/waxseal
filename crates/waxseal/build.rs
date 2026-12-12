//! Windows: embeds the app icon and version information in `waxseal.exe`, and sets an 8 MiB
//! main-thread stack matching macOS and Linux.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/waxseal.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // MSVC defaults to a 1 MiB main-thread stack, which unoptimized debug builds exceed
        // during headless UI rendering. Match macOS/Linux's 8 MiB stack.
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }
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
