//! Windows gives the main thread a 1 MB stack, Linux and macOS 8 MB. The UI runs on the main thread, so a frame
//! deep enough to pass 1 MB would crash only on Windows, as a stack overflow with no message. Link the Windows
//! binary with an 8 MB stack, like the other systems.

/// Main thread stack on Windows (bytes), the Linux and macOS default.
const WINDOWS_MAIN_STACK: u32 = 8 * 1024 * 1024;

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    if target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:{WINDOWS_MAIN_STACK}");
    } else {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,{WINDOWS_MAIN_STACK}");
    }
}
