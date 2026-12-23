//! A larger stack for the main thread (Windows gives it 1 MB, too little for
//! evaluating deeply nested or recursive formulas in a debug build), and on
//! Windows the app icon inside the .exe, for Explorer and the taskbar; and the
//! user guide as one web page built into the app (see guide.rs).

#[path = "guide.rs"]
mod guide;

fn main() {
    println!("cargo:rerun-if-changed=../assets/vnomen.ico");
    println!("cargo:rerun-if-changed=../docs/manual");
    println!("cargo:rerun-if-changed=guide.rs");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("guide.html");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    if let Err(e) = guide::build(std::path::Path::new("../docs/manual"), &out, &version) {
        panic!("building the user guide from docs/manual failed: {e}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/vnomen.ico");
        // what Windows shows for the program: Task Manager, Properties, Settings → Apps
        res.set("FileDescription", "vNomen");
        res.set("ProductName", "vNomen");
        res.set("InternalName", "vnomen");
        res.set("OriginalFilename", "vnomen.exe");
        if let Err(e) = res.compile() {
            // no resource compiler: the .exe keeps the default icon, the window still has its own
            println!("cargo:warning=app icon not embedded in the .exe: {e}");
        }
    }
    const STACK: u32 = 64 << 20;
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // 8 MB otherwise
        println!("cargo:rustc-link-arg-bins=-Wl,-stack_size,{STACK:#x}");
    }
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:{STACK}"),
        Ok("gnu") if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") => {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}")
        }
        _ => {}
    }
}
