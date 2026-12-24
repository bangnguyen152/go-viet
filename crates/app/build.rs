use std::env;
use std::fs;
use std::path::Path;

const RELEASES: &str = "https://github.com/bangnguyen152/go-viet/releases";

fn main() {
    let directory = env::var("CARGO_MANIFEST_DIR").unwrap();
    let directory = Path::new(&directory);
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/go-viet.ico");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        directory.join("app.manifest").display()
    );

    // Icon in Explorer, and the name Task Manager and Startup apps show.
    winresource::WindowsResource::new()
        .set_icon("assets/go-viet.ico")
        .set("ProductName", "Gõ Việt")
        .set("FileDescription", "Gõ Việt")
        .set("OriginalFilename", "go-viet.exe")
        .compile()
        .expect("rc.exe from the Windows SDK is required");

    update_settings(directory);
}

/// Where updates come from and whose signature they need. Fixed at build time:
/// nothing on the user's PC can point the program somewhere else.
fn update_settings(directory: &Path) {
    let key_file = directory.join("../../packaging/update.pub");
    println!("cargo:rerun-if-changed={}", key_file.display());
    // Empty until the release key exists; updating is then switched off.
    let mut key = fs::read_to_string(key_file)
        .ok()
        .and_then(|text| text.lines().nth(1).map(str::to_string))
        .unwrap_or_default();
    let mut url = RELEASES.to_string();
    let mut version = env::var("CARGO_PKG_VERSION").unwrap();
    if env::var_os("CARGO_FEATURE_UPDATE_TEST").is_some() {
        let read = |name: &str| {
            println!("cargo:rerun-if-env-changed={name}");
            env::var(name).unwrap_or_default()
        };
        key = read("GO_VIET_TEST_KEY");
        url = read("GO_VIET_TEST_URL");
        version = read("GO_VIET_TEST_VERSION");
    }
    println!("cargo:rustc-env=UPDATE_KEY={}", key.trim());
    println!("cargo:rustc-env=UPDATE_URL={url}");
    println!("cargo:rustc-env=APP_VERSION={version}");
}
