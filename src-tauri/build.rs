fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/mac_device.m");
        cc::Build::new()
            .file("src/mac_device.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("sv_mac_device");
        for framework in ["Foundation", "Security", "LocalAuthentication"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    let manifest = tauri_build::AppManifest::new().commands(&["vault"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to build the application manifest");
}
