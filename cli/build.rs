//! A larger stack for the main thread. Windows gives it 1 MB, too little for
//! evaluating deeply nested or recursive formulas in a debug build.

fn main() {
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
