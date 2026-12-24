//! Awkward input gives a result or an error, never a panic.

use proptest::prelude::*;
use tegas_core::json::Json;
use tegas_data::{check_file, import, Format};

const RECORD: &[u8] = b"---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n\
## D {data}\n\n| Key | Type | Value |\n|---|---|---|\n| a | count | 1 |\n\n\
## R {record}\n\n| Field | Type | Presence |\n|---|---|---|\n| a | count | optional |\n";

fn run(bytes: &[u8]) {
    let report = tegas_core::check(RECORD, &tegas_core::Options::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    for format in [Format::Json, Format::Yaml, Format::Toml] {
        let _ = check_file(&report, "R", bytes, format);
        let _ = import(bytes, format, "T");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn any_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        run(&bytes);
    }

    #[test]
    fn any_marks(text in "[ \\n\\ta1\\-:?\\[\\]{},\"'#&*!|>%@`=.<_+\\\\é\\u{feff}\\r]{0,120}") {
        run(text.as_bytes());
    }

    #[test]
    fn any_yaml_shape(lines in proptest::collection::vec(
        "( {0,6})(- )?(a|b|password|\"x y\"|1|<<)?(: )?(1|x|\\||>-|\\[|\\{|null|'|0x1|2026-01-01| env:A)?", 0..12))
    {
        run(lines.join("\n").as_bytes());
    }
}

fn json_value() -> impl Strategy<Value = Json> {
    // Precomposed or combining-free text, so that all of it is NFC.
    let text = "[ -~\\n\\t\\r\u{200b}é€😀]{0,12}";
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<bool>().prop_map(Json::Bool),
        "-?(0|[1-9][0-9]{0,20})(\\.[0-9]{1,3})?([eE][+-]?[0-9]{1,2})?".prop_map(Json::Number),
        text.prop_map(Json::String),
    ];
    leaf.prop_recursive(4, 24, 4, move |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(Json::Array),
            proptest::collection::btree_map(text, inner, 0..4)
                .prop_map(|m| Json::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    /// Every JSON map can be imported. `import` itself refuses to give a
    /// document whose data differs from what it read.
    #[test]
    fn any_json_map_imports(members in proptest::collection::btree_map("[a-z .\"|\\\\`*_{}#-]{0,8}", json_value(), 1..5)) {
        let value = Json::Object(members.into_iter().collect());
        let text = value.to_compact();
        let result = import(text.as_bytes(), Format::Json, "T");
        prop_assert!(result.is_ok(), "{}: {:?}", text, result.err());
    }
}
