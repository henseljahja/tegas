//! The WebAssembly module of the Node package: one function, JSON in and out.

#![forbid(unsafe_code)]

use wasm_bindgen::prelude::wasm_bindgen;

/// Answers one request of `tegas-api`.
#[wasm_bindgen]
pub fn call(request: &str) -> String {
    tegas_api::call(request)
}
