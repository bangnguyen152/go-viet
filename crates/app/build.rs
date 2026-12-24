fn main() {
    let manifest =
        std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.manifest");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/go-viet.ico");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );

    // Icon in Explorer, and the name Task Manager and Startup apps show.
    winresource::WindowsResource::new()
        .set_icon("assets/go-viet.ico")
        .set("ProductName", "Gõ Việt")
        .set("FileDescription", "Gõ Việt")
        .set("OriginalFilename", "go-viet.exe")
        .compile()
        .expect("rc.exe from the Windows SDK is required");
}
