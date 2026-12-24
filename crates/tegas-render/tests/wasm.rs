//! The same input gives the same bytes natively and in wasm. Build the wasm
//! first, then run the ignored test:
//!
//! ```sh
//! cargo build -p tegas-render --release --example wasm_bytes --target wasm32-unknown-unknown
//! cargo test -p tegas-render --release --test wasm -- --ignored
//! ```

use std::path::PathBuf;
use std::process::Command;

use tegas_render::{Attachments, SignaturePage, Stamp};

#[path = "common/cases.rs"]
mod cases;
#[path = "common/outputs.rs"]
mod outputs;

#[test]
#[ignore = "needs the wasm build and node; see the top of this file"]
fn native_and_wasm_give_the_same_bytes() {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let target = tmp.parent().unwrap();
    let wasm = target.join("wasm32-unknown-unknown/release/examples/wasm_bytes.wasm");
    assert!(wasm.exists(), "build the wasm first: {}", wasm.display());
    let out = tmp.join("wasm-bytes");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let status = Command::new("node")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/wasm.mjs"))
        .arg(&wasm)
        .arg(&out)
        .status()
        .expect("run node");
    assert!(status.success());
    for index in 0..outputs::COUNT {
        let native = outputs::output(index).unwrap();
        let other = std::fs::read(out.join(index.to_string())).unwrap();
        assert!(native == other, "output {index} differs");
    }
}
