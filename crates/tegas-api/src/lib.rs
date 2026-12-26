//! The Tegas engine with JSON in and out, for bindings to other languages.
//! `README.md` lists the requests and answers.
//!
//! No rules live here: every answer comes from the crates that the `tegas`
//! command uses. Signing is not offered. Signatures are **previews**.

#![forbid(unsafe_code)]

mod ops;
mod request;

/// The PDF engine of the command, from the same source file, so that `verify`
/// makes the same PDF in every language.
#[path = "../../tegas-cli/src/engine.rs"]
mod engine;

use tegas_core::json::Json;

/// The longest request, in bytes: 700 MiB. As base64 it holds the largest files
/// that `tegas verify` reads (the final PDF, the sealed file and the files of
/// `--newer`), and the lists of keys and trust.
pub const MAX_REQUEST: usize = 734_003_200;

/// The stack of one call, the usual size of the main thread of the command.
#[cfg(not(target_family = "wasm"))]
const STACK: usize = 8 << 20;

/// Answers one request. It never panics: a failure inside is answered with
/// `exit-code` 2 and an `error`.
pub fn call(request: &str) -> String {
    guard(|| ops::run(request))
}

/// The answer for a call that could not run.
pub fn failure(message: &str) -> String {
    Json::Object(vec![
        ("exit-code".into(), Json::num(2)),
        ("error".into(), Json::str(message)),
    ])
    .to_compact()
}

/// WebAssembly has no threads, and a panic there is a trap that the caller
/// catches. Its stack is set when the module is built.
#[cfg(target_family = "wasm")]
pub fn guard(work: impl FnOnce() -> Result<Json, String> + Send) -> String {
    work().map_or_else(|message| failure(&message), |json| json.to_compact())
}

/// Runs `work` on its own thread, so that neither a panic nor a small stack of
/// the caller reaches the other language.
#[cfg(not(target_family = "wasm"))]
pub fn guard(work: impl FnOnce() -> Result<Json, String> + Send) -> String {
    let answer = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        match thread.spawn_scoped(scope, work) {
            Ok(running) => running.join().unwrap_or_else(|_| {
                Err("Tegas failed inside. Please report the input that caused it".into())
            }),
            Err(error) => Err(format!("cannot start a thread: {error}")),
        }
    });
    match answer {
        Ok(json) => json.to_compact(),
        Err(message) => failure(&message),
    }
}
