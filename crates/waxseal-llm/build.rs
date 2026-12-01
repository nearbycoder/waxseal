//! ggml's Metal backend uses `@available(macOS …)` checks. With a deployment target below the
//! SDK (we support macOS 13), clang compiles them into calls to `__isPlatformVersionAtLeast`,
//! which lives in clang's compiler-rt — a library rustc's link line doesn't include. Link it.
fn main() {
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let Ok(out) = std::process::Command::new("clang").arg("--print-resource-dir").output() else {
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let lib = std::path::Path::new(&dir).join("lib/darwin/libclang_rt.osx.a");
    if lib.is_file() {
        println!("cargo:rustc-link-arg={}", lib.display());
    }
}
