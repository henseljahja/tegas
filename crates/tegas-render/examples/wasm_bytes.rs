//! Lets node drive a `wasm32-unknown-unknown` build for the byte test. See
//! `tests/wasm.rs`.

use std::cell::RefCell;

use tegas_render::{Attachments, SignaturePage, Stamp};

#[path = "../tests/common/cases.rs"]
mod cases;
#[path = "../tests/common/outputs.rs"]
mod outputs;

thread_local!(static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) });

/// Makes output `index`. Returns its length, or 0 past the last one.
#[no_mangle]
pub extern "C" fn render_case(index: usize) -> usize {
    let bytes = outputs::output(index).unwrap_or_default();
    OUT.with(|o| {
        *o.borrow_mut() = bytes;
        o.borrow().len()
    })
}

#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}
