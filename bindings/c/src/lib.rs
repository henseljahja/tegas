//! The C ABI of Tegas. `include/tegas.h` says how to use it.
//!
//! This is the only crate of Tegas with `unsafe` code. It is kept to two
//! places, each with its rule beside it: reading the bytes of the request, and
//! writing the length of an answer.
//!
//! An answer is named by a number, not given away as memory. Rust keeps the
//! memory, so freeing twice, freeing a number that was never given, or asking
//! for a freed answer does no harm. Numbers are never used again.

#![deny(unsafe_op_in_unsafe_fn)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tegas_api::{failure, MAX_REQUEST};

type Answers = BTreeMap<u64, Box<[u8]>>;

/// The answers that are not yet freed, by number.
fn answers() -> MutexGuard<'static, Answers> {
    static ANSWERS: Mutex<Answers> = Mutex::new(BTreeMap::new());
    // Nothing can panic while the lock is held, and a map stays whole.
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps an answer and gives its number, which is never 0.
fn keep(answer: String) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    answers().insert(number, answer.into_bytes().into_boxed_slice());
    number
}

/// Answers one request. See `tegas.h`.
///
/// # Safety
///
/// `request` is NULL, or points to `length` bytes that can be read and that do
/// not change during the call.
#[no_mangle]
pub unsafe extern "C" fn tegas_call(request: *const u8, length: usize) -> u64 {
    if request.is_null() {
        return keep(failure("the request is NULL"));
    }
    // Checked before the bytes are touched. This also keeps the length within
    // `isize::MAX`, which a slice needs.
    if length > MAX_REQUEST {
        return keep(failure("the request is too large"));
    }
    // SAFETY: not NULL, and `u8` needs no alignment. The caller promises
    // `length` readable bytes that do not change; the slice does not outlive
    // this call.
    let bytes = unsafe { std::slice::from_raw_parts(request, length) };
    keep(match std::str::from_utf8(bytes) {
        // `call` catches every panic, so none crosses this boundary.
        Ok(text) => tegas_api::call(text),
        Err(_) => failure("the request is not UTF-8"),
    })
}

/// The bytes of an answer. See `tegas.h`.
///
/// # Safety
///
/// `length` is NULL, or points to a `size_t` that can be written.
#[no_mangle]
pub unsafe extern "C" fn tegas_answer(number: u64, length: *mut usize) -> *const u8 {
    if length.is_null() {
        return std::ptr::null();
    }
    let (bytes, size) = match answers().get(&number) {
        // The box does not move while it is in the map, so the pointer holds
        // until `tegas_free`.
        Some(answer) => (answer.as_ptr(), answer.len()),
        None => (std::ptr::null(), 0),
    };
    // SAFETY: not NULL, and the caller promises a writable, aligned `size_t`.
    unsafe { length.write(size) };
    bytes
}

/// Frees an answer: 1 if it was there, else 0. See `tegas.h`.
#[no_mangle]
pub extern "C" fn tegas_free(number: u64) -> i32 {
    i32::from(answers().remove(&number).is_some())
}
