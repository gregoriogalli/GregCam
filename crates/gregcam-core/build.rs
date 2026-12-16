fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // GREGCAM_SKIP_NATIVE=1 permette `cargo check` per macOS da altri sistemi.
    println!("cargo:rerun-if-env-changed=GREGCAM_SKIP_NATIVE");
    if target_os == "macos" && std::env::var_os("GREGCAM_SKIP_NATIVE").is_none() {
        println!("cargo:rerun-if-changed=native/uvc_macos.c");
        println!("cargo:rerun-if-changed=native/uvc_macos.h");
        cc::Build::new()
            .file("native/uvc_macos.c")
            .flag("-Wall")
            .compile("gregcam_uvc");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
    }
}
