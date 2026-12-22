//! Keep optional native resources out of the standalone startup closure.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // The binary supplies checked, lazy CBLAS forwarders. Other artifacts
        // keep their usual vendor linkage and do not receive this link flag.
        println!("cargo:rustc-link-arg-bin=kerykeion=-Wl,-dead_strip_dylibs");
    }
}
