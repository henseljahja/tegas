//! The shape of the requests and the answers.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tegas_core::json::{parse, Json};

fn ask(request: &str) -> Json {
    parse(&tegas_api::call(request), 64).expect("an answer is always JSON")
}

fn code(answer: &Json) -> &str {
    match answer.get("exit-code") {
        Some(Json::Number(n)) => n,
        _ => panic!("no exit code"),
    }
}

#[test]
fn a_wrong_request_is_answered_and_not_run() {
    for request in [
        "",
        "[]",
        "{",
        r#"{"op":"sign"}"#,
        r#"{"op":"fmt"}"#,
        r#"{"op":"fmt","document":"@@"}"#,
        r#"{"op":"fmt","document":"","extra":1}"#,
        r#"{"op":"export","document":"","to":"exe"}"#,
        r#"{"op":"import","file":"","name":"a.txt"}"#,
        r#"{"op":"verify","sealed":"","roots":{"other":[]}}"#,
    ] {
        let answer = ask(request);
        assert_eq!(code(&answer), "2", "{request}");
        assert!(answer.get("error").is_some(), "{request}");
    }
}

#[test]
fn a_panic_is_answered() {
    let answer = parse(&tegas_api::guard(|| panic!("boom")), 4).unwrap();
    assert_eq!(code(&answer), "2");
}

#[test]
fn a_broken_sealed_file_fails() {
    let request = format!(
        r#"{{"op":"verify","sealed":"{}"}}"#,
        STANDARD.encode(b"not a zip")
    );
    assert_eq!(code(&ask(&request)), "1");
}
