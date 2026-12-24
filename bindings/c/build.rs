//! On macOS a shared library records the path that programs load it from. Without
//! this it is the path of this build.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libtegas_c.dylib");
    }
}
