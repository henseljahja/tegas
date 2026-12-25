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

/// A profile of the conformance files, which asks for no section.
fn blank() -> String {
    STANDARD.encode(include_bytes!(
        "../../../conformance/profiles/blank@1.0.json"
    ))
}

/// A PNG of one pixel.
const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAX+XDSwAAAABJRU5ErkJggg==";

fn document(body: &str) -> String {
    STANDARD.encode(format!(
        "---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n{body}\n"
    ))
}

#[test]
fn a_file_that_is_not_named_changes_nothing() {
    let document = document("![A dot](a.png)");
    // More than the limit of all attached files, and never used.
    let profile = blank();
    let large = STANDARD.encode(vec![0u8; 105 << 20]);
    let extra = ("unused.bin", large.as_str());
    for op in [r#""op":"check""#, r#""op":"export","to":"html""#] {
        let answer = ask(&format!(
            r#"{{{op},"document":"{document}","profiles":{{"blank@1.0":"{profile}"}},"attachments":{{"a.png":"{DOT}","{}":"{}"}}}}"#,
            extra.0, extra.1
        ));
        assert_eq!(
            code(&answer),
            "0",
            "{op} {}: {}",
            extra.0,
            answer.to_compact()
        );
    }
}

#[test]
fn a_file_that_differs_only_by_case_makes_the_named_one_missing() {
    let profile = blank();
    let document = document("![A dot](a.png)");
    for op in [r#""op":"check""#, r#""op":"export","to":"html""#] {
        let answer = ask(&format!(
            r#"{{{op},"document":"{document}","profiles":{{"blank@1.0":"{profile}"}},"attachments":{{"a.png":"{DOT}","A.png":"{DOT}"}}}}"#
        ));
        assert_eq!(code(&answer), "1", "{op}: {}", answer.to_compact());
        assert!(answer.to_compact().contains("T1704"));
    }
}

#[test]
fn two_named_files_that_differ_by_case_are_missing() {
    let profile = blank();
    let document = document("![A dot](a.png)\n\n![A dot](A.png)");
    let answer = ask(&format!(
        r#"{{"op":"export","to":"html","document":"{document}","profiles":{{"blank@1.0":"{profile}"}},"attachments":{{"a.png":"{DOT}","A.png":"{DOT}"}}}}"#
    ));
    assert_eq!(code(&answer), "1");
    assert!(answer.to_compact().contains("T1704"));
}

#[test]
fn a_wrong_schema_is_answered_with_both_lists() {
    let answer = ask(&format!(
        r#"{{"op":"check","document":"{}","against":"x","name":"a.json","data":"e30="}}"#,
        STANDARD.encode("nope")
    ));
    assert_eq!(code(&answer), "1");
    assert_eq!(answer.get("diagnostics"), Some(&Json::Array(Vec::new())));
    assert!(matches!(answer.get("schema-diagnostics"), Some(Json::Array(l)) if !l.is_empty()));
}

#[test]
fn a_newer_item_has_no_other_member() {
    let answer = ask(r#"{"op":"verify","sealed":"","newer":[{"name":"n","data":"eA==","zzz":1}]}"#);
    assert_eq!(code(&answer), "2");
    assert!(answer.to_compact().contains("zzz"));
}

/// The largest files that `tegas verify` reads fit in one request.
#[test]
fn the_request_limit_covers_verify() {
    // Final PDF, sealed file and two sealed files of `--newer`, as base64, and
    // room for the lists of keys and trust.
    let files = tegas_seal::MAX_FINAL + 3 * tegas_seal::MAX_SEALED;
    let needed = files.div_ceil(3) * 4 + (16 << 20);
    assert!(tegas_api::MAX_REQUEST >= needed, "needs {needed}");
}

#[test]
fn a_wide_formula_is_warned_at_latex_export() {
    let formula = format!("[`\\text{{{}}}`]{{math:block}}", "i".repeat(80));
    let request = format!(
        r#"{{"op":"export","to":"latex","document":"{}","profiles":{{"blank@1.0":"{}"}}}}"#,
        document(&formula),
        blank()
    );
    let answer = ask(&request);
    assert_eq!(code(&answer), "0", "{answer:?}");
    let Some(Json::Array(warnings)) = answer.get("warnings") else {
        panic!("no warnings: {answer:?}");
    };
    assert!(!warnings.is_empty(), "{answer:?}");
}
