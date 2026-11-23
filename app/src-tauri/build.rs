const COMMON_CONTROLS_DEPENDENCY: &str = "/MANIFESTDEPENDENCY:type='win32' \
    name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
    processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'";

fn targets_msvc() -> bool {
    std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|target_env| target_env == "msvc")
}

fn windows_attributes() -> tauri_build::WindowsAttributes {
    if targets_msvc() {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg={COMMON_CONTROLS_DEPENDENCY}");
        tauri_build::WindowsAttributes::new_without_app_manifest()
    } else {
        tauri_build::WindowsAttributes::new()
    }
}

fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows_attributes()))
        .unwrap_or_else(|error| panic!("failed to run the Tauri build script: {error:#}"));
}
