//! The Node add-on: one function, JSON in and out.

use napi_derive::napi;

/// Answers one request of `tegas-api`.
#[napi]
pub fn call(request: String) -> String {
    tegas_api::call(&request)
}
