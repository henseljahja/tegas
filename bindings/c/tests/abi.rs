//! The boundary: NULL, bad UTF-8, wrong lengths, double use and threads.

use tegas_c::{tegas_answer, tegas_call, tegas_free};

const FMT: &[u8] = br#"{"op":"fmt","document":"LS0tCmZvcm1hdDogMQpwcm9maWxlOiByZWNvcmRAMS4wCnRpdGxlOiBBCi0tLQo="}"#;

fn call(request: &[u8]) -> u64 {
    // SAFETY: the pointer and length are of one slice.
    unsafe { tegas_call(request.as_ptr(), request.len()) }
}

fn read(number: u64) -> Option<String> {
    let mut length = usize::MAX;
    // SAFETY: `length` is a local `usize`; the bytes are read before any free.
    unsafe {
        let bytes = tegas_answer(number, &mut length);
        if bytes.is_null() {
            assert_eq!(length, 0);
            return None;
        }
        let bytes = std::slice::from_raw_parts(bytes, length);
        Some(String::from_utf8(bytes.to_vec()).expect("answers are UTF-8"))
    }
}

fn refused(number: u64, why: &str) {
    let answer = read(number).expect("there is an answer");
    assert!(answer.starts_with(r#"{"exit-code":2,"#), "{answer}");
    assert!(answer.contains(why), "{answer}");
    assert_eq!(tegas_free(number), 1);
}

#[test]
fn null() {
    for length in [0, 7, usize::MAX] {
        // SAFETY: NULL is allowed with any length.
        refused(unsafe { tegas_call(std::ptr::null(), length) }, "NULL");
    }
    let number = call(FMT);
    // SAFETY: a NULL `length` is allowed.
    assert!(unsafe { tegas_answer(number, std::ptr::null_mut()) }.is_null());
    assert_eq!(tegas_free(number), 1);
}

#[test]
fn bad_utf8() {
    refused(call(&[0xff, 0xfe, b'{']), "not UTF-8");
    refused(
        call(&FMT.iter().chain(&[0xc3]).copied().collect::<Vec<_>>()),
        "not UTF-8",
    );
}

#[test]
fn wrong_lengths() {
    refused(call(b""), "not JSON");
    // Shorter than the buffer: only those bytes are read.
    // SAFETY: the length is within the slice.
    refused(
        unsafe { tegas_call(FMT.as_ptr(), FMT.len() - 1) },
        "not JSON",
    );
    // Longer than the limit: refused before any byte is read.
    for length in [tegas_api::MAX_REQUEST + 1, usize::MAX] {
        // SAFETY: the bytes are not read for such a length.
        refused(unsafe { tegas_call(FMT.as_ptr(), length) }, "too large");
    }
    // A zero byte does not end the request.
    refused(call(b"{}\0"), "not JSON");
}

#[test]
fn double_use() {
    let first = call(FMT);
    assert!(read(first).unwrap().starts_with(r#"{"exit-code":0,"#));
    assert_eq!(tegas_free(first), 1);
    assert_eq!(tegas_free(first), 0);
    assert_eq!(read(first), None);
    let second = call(FMT);
    assert_ne!(first, second);
    // Freeing the old number again leaves the new answer alone.
    assert_eq!(tegas_free(first), 0);
    assert!(read(second).is_some());
    assert_eq!(tegas_free(second), 1);
    for unknown in [0, u64::MAX] {
        assert_eq!(tegas_free(unknown), 0);
        assert_eq!(read(unknown), None);
    }
}

#[test]
fn threads_and_a_small_stack() {
    let threads: Vec<_> = (0..8)
        .map(|_| {
            std::thread::Builder::new()
                .stack_size(64 << 10)
                .spawn(|| {
                    for _ in 0..20 {
                        let number = call(FMT);
                        assert!(read(number).is_some());
                        assert_eq!(tegas_free(number), 1);
                    }
                })
                .unwrap()
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
}
