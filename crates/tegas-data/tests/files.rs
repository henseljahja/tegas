//! Targets beyond the conformance cases, checks of files and imports.

use tegas_data::{check_file, export, import, Format, Loss, Request, Target};

fn document(body: &str) -> String {
    format!("---\nformat: 1\nprofile: blank@1.0\ntitle: Test\n---\n\n{body}")
}

fn report(body: &str) -> tegas_core::Report {
    let blank = |id: &str| {
        if id == "blank@1.0" {
            std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../conformance/profiles/blank@1.0.json"
            ))
            .ok()
        } else {
            tegas_core::builtin_profile(id)
        }
    };
    let options = tegas_core::Options {
        profiles: &blank,
        ..Default::default()
    };
    let report = tegas_core::check(document(body).as_bytes(), &options);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    report
}

fn data(rows: &str) -> tegas_core::Report {
    report(&format!(
        "## Settings {{data}}\n\n| Key | Type | Value |\n|---|---|---|\n{rows}"
    ))
}

#[test]
fn properties() {
    let r =
        data("| app.name | text | a=b c |\n| app.path | quoted | \" é\" |\n| port | port | 80 |\n");
    assert_eq!(
        export(&r, &Request::new(Target::Properties)).unwrap(),
        "app.name=a=b c\napp.path=\\ \\u00e9\nport=80\n"
    );
    for rows in [
        "| \"a.b\" | text | x |\n",
        "| a | text list | x, y |\n",
        "| a | null | null |\n",
        "| a | secret-ref | env:A |\n",
    ] {
        assert!(
            export(&data(rows), &Request::new(Target::Properties)).is_err(),
            "{rows}"
        );
    }
}

#[test]
fn big_numbers_only_in_json_and_only_when_allowed() {
    let r = data("| n | count | 12345678901234567890 |\n");
    let error = export(&r, &Request::new(Target::Json)).unwrap_err();
    assert_eq!(error.loss, Some(Loss::BigNumbers));
    let mut request = Request::new(Target::Json);
    request.allow = &[Loss::BigNumbers];
    assert!(export(&r, &request)
        .unwrap()
        .contains("12345678901234567890"));
    request.target = Target::Yaml;
    assert_eq!(export(&r, &request).unwrap_err().loss, None);
}

#[test]
fn a_document_with_errors_is_not_exported() {
    let r = tegas_core::check(b"nothing", &tegas_core::Options::default());
    assert!(export(&r, &Request::new(Target::Json)).is_err());
}

#[test]
fn sizes_for_platforms() {
    let r = data("| apiVersion | text | v1 |\n| kind | text | X |\n| a | size | 2 TiB |\n| b | size | 5 B |\n| c | size | 3 kB |\n");
    let kube = export(&r, &Request::new(Target::Kubernetes)).unwrap();
    assert!(kube.ends_with("a: \"2Ti\"\nb: 5\nc: \"3k\"\n"), "{kube}");
    let r = data(
        "| services.db.image | text | db |\n| x-a | size | 2 TiB |\n| x-b | size | 5 B |\n| x-c | size | 3 kB |\n",
    );
    let compose = export(&r, &Request::new(Target::Compose)).unwrap();
    assert!(
        compose.ends_with("x-a: \"2048g\"\nx-b: \"5b\"\nx-c: \"3000b\"\n"),
        "{compose}"
    );
}

const MODEL: &str = "## Api {api}\n\n| Key | Value |\n|---|---|\n| version | 1.0 |\n| package | a.b |\n\n\
## Payment {record}\n\n| Field | Type | Number | Presence | Limits | Oneof | Wire |\n|---|---|---|---|---|---|---|\n\
| id | uuid | 1 | required | | | |\n| amount | money | 2 | required | currency IDR; min IDR 1 | | |\n\
| count | count | 3 | optional | max 9 | | int64 |\n| lines | record:Line list | 4 | optional | | | |\n\
| note | text | 5 | optional nullable | | | |\n\n\
## Line {record}\n\n| Field | Type | Number | Presence |\n|---|---|---|---|\n| sku | text | 1 | required |\n";

fn model_report() -> tegas_core::Report {
    // The limits are in the order of the spec.
    report(&MODEL.replace("currency IDR; min IDR 1", "min IDR 1; currency IDR"))
}

fn checked(text: &str, format: Format) -> Vec<(usize, usize, String)> {
    check_file(&model_report(), "Payment", text.as_bytes(), format)
        .unwrap()
        .into_iter()
        .map(|d| (d.pos.line, d.pos.column, d.code_name()))
        .collect()
}

#[test]
fn check_json() {
    let good = r#"{"id": "123e4567-e89b-42d3-a456-426614174000", "amount": "IDR 5", "count": 3, "note": null}"#;
    assert_eq!(checked(good, Format::Json), []);
    let bad = "{\n  \"id\": \"123e4567-e89b-42d3-a456-426614174000\",\n  \"amount\": \"USD 5\",\n  \"é\": 1, \"count\": 10,\n  \"lines\": [{}]\n}\n";
    let at = |l, c| (l, c, "T1807".to_string());
    assert_eq!(
        checked(bad, Format::Json),
        [at(3, 13), at(4, 3), at(4, 20), at(5, 13)]
    );
    assert_eq!(checked("[]", Format::Json), [at(1, 1)]);
}

#[test]
fn check_yaml_and_toml() {
    let yaml = "id: 123e4567-e89b-42d3-a456-426614174000\namount: IDR 5\ncount: \"3\"\n";
    assert_eq!(checked(yaml, Format::Yaml), [(3, 8, "T1807".to_string())]);
    let toml = "id = \"123e4567-e89b-42d3-a456-426614174000\"\namount = \"IDR 5\"\ncount = 1_0\n\n[[lines]]\nsku = 1\n";
    assert_eq!(
        checked(toml, Format::Toml),
        [(3, 9, "T1807".to_string()), (6, 7, "T1807".to_string())]
    );
}

#[test]
fn files_that_cannot_be_read() {
    let r = model_report();
    let cases: [(&str, Format); 12] = [
        ("{\"a\": 1,}", Format::Json),
        ("{\"a\": 1, \"a\": 2}", Format::Json),
        ("{\"a\": 01}", Format::Json),
        ("a: 1\na: 2\n", Format::Yaml),
        ("a: &x 1\nb: *x\n", Format::Yaml),
        ("a: !thing 1\n", Format::Yaml),
        ("<<: {a: 1}\n", Format::Yaml),
        ("---\na: 1\n---\nb: 2\n", Format::Yaml),
        ("a: [", Format::Yaml),
        ("a = inf\n", Format::Toml),
        ("a = 1\na = 2\n", Format::Toml),
        ("", Format::Json),
    ];
    for (text, format) in cases {
        assert!(
            check_file(&r, "Payment", text.as_bytes(), format).is_err(),
            "{text}"
        );
    }
    let deep = "[".repeat(100_000);
    for format in [Format::Json, Format::Yaml] {
        assert!(check_file(&r, "Payment", deep.as_bytes(), format).is_err());
    }
    let deep = format!("a = {deep}");
    assert!(check_file(&r, "Payment", deep.as_bytes(), Format::Toml).is_err());
    assert!(check_file(&r, "Payment", &[0xff], Format::Json).is_err());
    assert!(check_file(&r, "Nothing", b"{}", Format::Json).is_err());
}

fn proto(body: &str, allow: &[Loss]) -> Result<String, tegas_data::ExportError> {
    let mut request = Request::new(Target::Proto);
    request.allow = allow;
    export(&report(body), &request)
}

#[test]
fn proto_losses_and_compiler() {
    let body = model_report();
    let error = export(&body, &Request::new(Target::Proto)).unwrap_err();
    assert_eq!(error.loss, Some(Loss::Nullable));
    let mut request = Request::new(Target::Proto);
    request.allow = &[Loss::Nullable];
    let text = export(&body, &request).unwrap();
    assert!(text.contains("optional string note = 5;"), "{text}");
    compile("allowed", &text);
    let cases = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/cases/targets/proto/out.proto"
    );
    compile("conformance", &std::fs::read_to_string(cases).unwrap());

    let clash = "## Api {api}\n\n| Key | Value |\n|---|---|\n| version | 1.0 |\n| package | a |\n\n\
## Kind {enum}\n\n| Value | Number |\n|---|---|\n| a | 0 |\n\n\
## R {record}\n\n| Field | Type | Number | Presence |\n|---|---|---|---|\n| Kind | enum:Kind | 1 | required |\n";
    assert!(proto(clash, &[]).is_err());
}

fn compile(name: &str, text: &str) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("out.proto"), text).unwrap();
    protox::compile(["out.proto"], [&dir]).unwrap();
}

#[test]
fn a_changed_number_is_not_exported() {
    let old = document(&MODEL.replace("currency IDR; min IDR 1", "min IDR 1; currency IDR"));
    let blank = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../conformance/profiles/blank@1.0.json"
    ))
    .unwrap();
    let profiles = |_: &str| Some(blank.clone());
    for new in [
        old.replace("| sku | text | 1 |", "| sku | text | 2 |"),
        old.replace("| sku | text | 1 |", "| code | text | 1 |"),
    ] {
        let options = tegas_core::Options {
            profiles: &profiles,
            baseline: Some(old.as_bytes()),
            ..Default::default()
        };
        let report = tegas_core::check(new.as_bytes(), &options);
        assert!(report.diagnostics.iter().any(|d| d.code == 1907));
        let mut request = Request::new(Target::Proto);
        request.allow = Loss::ALL;
        assert!(export(&report, &request).is_err());
    }
}

/// The data of an imported document, as compact JSON.
fn imported(text: &str, format: Format) -> (Vec<String>, tegas_data::Imported) {
    let out = import(text.as_bytes(), format, "Test").unwrap();
    let report = tegas_core::check(out.document.as_bytes(), &tegas_core::Options::default());
    assert!(
        !report.has_errors(),
        "{}\n{:?}",
        out.document,
        report.diagnostics
    );
    let data = report.data.unwrap();
    (
        data.iter()
            .map(|d| d.value.to_json().to_compact())
            .collect(),
        out,
    )
}

#[test]
fn import_keeps_every_value() {
    let json = r##"{"name":"web","a.b":{"c d":[1,2]},"f":1.50,"e":1e3,"big":123456789012345678901234567890,
"t":" x ","empty":"","none":null,"yes":true,"m":{},"l":[],"mix":[1,"a",[2]],"items":[{"n":"a","sub":{"k":[{"z":1}]}},{"n":"b"}],
"script":"#!/bin/sh\n```\necho 'a | b' \\\n","trim":"one\ntwo","marks":"*a* _b_ [c]{d} `e` <f> &amp; g|h \\","com":["a,b","c, d"],"zw":"a\u200bb","nul":[null,null],"env":"env:HOME"}"##;
    let (data, out) = imported(json, Format::Json);
    let got = tegas_core::json::parse(&data[0], 64).unwrap();
    let wanted = tegas_core::json::parse(json, 64).unwrap();
    for key in [
        "f", "e", "big", "t", "script", "trim", "marks", "com", "zw", "items", "a.b", "mix",
    ] {
        assert_eq!(got.get(key), wanted.get(key), "{key}\n{}", out.document);
    }
    assert!(out.document.contains("{json}"));
    assert!(!out.guesses.is_empty());
    assert_eq!(
        tegas_core::format(out.document.as_bytes()).unwrap(),
        out.document
    );
}

#[test]
fn import_never_copies_a_secret() {
    let yaml = "db:\n  password: hunter2x\n  url: postgres://app:hunter3x@db.example/x\nenv:\n  - name: API_TOKEN\n    value: hunter4x\nmix:\n  - [1]\n  - {secret: hunter5x}\nmax_tokens: 5\nkeys:\n  api_keys: [hunter6x, hunter7x]\npem: |\n  -----BEGIN PRIVATE KEY-----\n  hunter8x\nsecret: 0987654321\ntoken: 0x1f2e3d\n";
    let (data, out) = imported(yaml, Format::Yaml);
    assert!(!out.document.contains("hunter"), "{}", out.document);
    let guesses = format!("{:?}", out.guesses);
    for secret in ["hunter", "0987654321", "0x1f2e3d"] {
        assert!(!guesses.contains(secret), "{guesses}");
        assert!(!out.document.contains(secret), "{}", out.document);
    }
    assert!(data[0].contains("env:DB_PASSWORD"), "{}", data[0]);
}

#[test]
fn import_yaml_documents_and_toml() {
    let yaml = "# c\nkind: A\nmode: 0755\non: yes\n---\nkind: B\n";
    let (data, out) = imported(yaml, Format::Yaml);
    assert_eq!(data[0], r#"{"kind":"A","mode":"0755","on":"yes"}"#);
    assert_eq!(data[1], r#"{"kind":"B"}"#);
    assert!(out
        .guesses
        .iter()
        .any(|g| g.line == 3 && g.message.contains("0755")));
    assert!(out.guesses.iter().any(|g| g.message.contains("Comments")));
    let toml = "when = 2026-12-24 09:30:00Z\nday = 2026-12-24\nn = 0x10\n[server]\nport = 8080\n[[server.mounts]]\npath = \"/data\"\n";
    let (data, _) = imported(toml, Format::Toml);
    assert_eq!(
        data[0],
        r#"{"when":"2026-12-24T09:30:00Z","day":"2026-12-24","n":16,"server":{"port":8080,"mounts":[{"path":"/data"}]}}"#
    );
}

#[test]
fn import_refuses_what_is_not_a_map() {
    for (text, format) in [
        ("[1]", Format::Json),
        ("{}", Format::Json),
        ("a", Format::Yaml),
        ("", Format::Toml),
    ] {
        assert!(import(text.as_bytes(), format, "x").is_err(), "{text}");
    }
}

#[test]
fn import_copies_nothing_below_a_secret_key() {
    let yaml = [
        "secrets:\n  db: zzSECRET1\n",
        "password:\n  current: zzSECRET2\n",
        "token:\n  value: zzSECRET3\n",
        "credentials:\n  - user: zzSECRET4\n    pass: zzSECRET5\n",
        "api_keys:\n  - key: zzSECRET6\n",
        "secret:\n  deep:\n    er: [[{x: zzSECRET7}]]\n  max_tokens: 98765\n",
    ];
    let toml = "[password]\nold=\"zzSECRET8\"\nday=2026-12-24\n";
    let inputs = yaml.map(|y| (y, Format::Yaml));
    for (text, format) in inputs.into_iter().chain([(toml, Format::Toml)]) {
        let (_, out) = imported(text, format);
        let guesses = format!("{:?}", out.guesses);
        for secret in ["zzSECRET", "98765", "2026-12-24"] {
            assert!(!out.document.contains(secret), "{}", out.document);
            assert!(!guesses.contains(secret), "{guesses}");
        }
        assert!(out.document.contains("env:"), "{}", out.document);
    }
}

#[test]
fn import_gives_each_secret_its_own_variable() {
    let yaml = "\"a.password\": x1\n\"A.PASSWORD\": x2\na:\n  password: x3\na_password: x4\nkept:\n  password: env:B_PASSWORD\nb:\n  password: x5\n";
    let (data, out) = imported(yaml, Format::Yaml);
    let mut names: Vec<&str> = data[0]
        .split('"')
        .filter(|p| p.starts_with("env:"))
        .collect();
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!((all, names.len()), (6, 6), "{}", data[0]);
    let told = out.guesses.iter().filter(|g| g.message.contains("already"));
    assert_eq!(told.count(), 4, "{:?}", out.guesses);
}

fn api(body: &str) -> String {
    format!("## Api {{api}}\n\n| Key | Value |\n|---|---|\n| version | 1.0 |\n| package | a.v1 |\n\n{body}")
}

/// Either the export stops, or an independent compiler reads the file.
fn stops_or_compiles(body: &str) {
    if let Ok(text) = proto(&api(body), &[]) {
        compile("keyword", &text);
    }
}

#[test]
fn proto_keywords_as_type_names() {
    for word in [
        "repeated",
        "optional",
        "required",
        "oneof",
        "reserved",
        "option",
        "map",
        "group",
        "message",
        "enum",
        "extensions",
        "extend",
        "stream",
        "service",
        "rpc",
        "syntax",
        "import",
        "package",
        "returns",
        "to",
        "max",
        "public",
        "weak",
        "true",
    ] {
        stops_or_compiles(&format!(
            "## {word} {{record}}\n\n| Field | Type | Number | Presence |\n|---|---|---|---|\n| a | bool | 1 | required |\n\n\
## R {{record}}\n\n| Field | Type | Number | Presence |\n|---|---|---|---|\n| b | record:{word} | 1 | required |\n\n\
## S {{service}}\n\n| Method | Request | Response |\n|---|---|---|\n| M | record:{word} | record:{word} |\n"
        ));
        stops_or_compiles(&format!(
            "## {word} {{enum}}\n\n| Value | Number |\n|---|---|\n| z | 0 |\n\n\
## R {{record}}\n\n| Field | Type | Number | Presence |\n|---|---|---|---|\n| b | enum:{word} | 1 | required |\n"
        ));
    }
}

#[test]
fn proto_stops_at_what_does_not_compile() {
    let record = |rows: &str| {
        format!("## R {{record}}\n\n| Field | Type | Number | Presence | Oneof |\n|---|---|---|---|---|\n{rows}")
    };
    for group in ["pay method", "a\\{b\\}", "1a", "a.b", "é"] {
        let rows = format!(
            "| a | bool | 1 | optional | {group} |\n| b | bool | 2 | optional | {group} |\n"
        );
        assert!(proto(&api(&record(&rows)), &[]).is_err(), "{group}");
    }
    let empty = "## Kind {enum}\n\n| Value | Number |\n|---|---|\n";
    assert!(proto(&api(empty), &[]).is_err());
    let one = record("| z | bool | 1 | optional | |\n");
    for name in ["a.b", "c-d"] {
        let body = format!("{one}\n### Not used again {{reserved}}\n\n| Number | Name |\n|---|---|\n| | {name} |\n");
        assert!(proto(&api(&body), &[]).is_err(), "{name}");
    }
    for (a, b) in [("foo_bar", "foobar"), ("fooBar", "foo_bar"), ("Ab", "a_b")] {
        let rows = format!("| {a} | bool | 1 | optional | |\n| {b} | bool | 2 | optional | |\n");
        assert!(proto(&api(&record(&rows)), &[]).is_err(), "{a} {b}");
    }
}

#[test]
fn a_record_does_not_replace_a_profile_enum() {
    // The test profile has the enum `result`.
    let report = report(
        "## Api {api}\n\n| Key | Value |\n|---|---|\n| version | 1.0 |\n\n\
## result {record}\n\n| Field | Type | Presence |\n|---|---|---|\n| a | bool | required |\n\n\
## R {record}\n\n| Field | Type | Presence |\n|---|---|---|\n| x | enum:result | required |\n| y | record:result | required |\n",
    );
    assert!(export(&report, &Request::new(Target::OpenApiJson)).is_err());
    let mut request = Request::new(Target::JsonSchema);
    request.record = Some("R");
    assert!(export(&report, &request).is_err());
}

#[test]
fn a_long_yaml_key() {
    let key = |n: usize| data(&format!("| {} | text | x |\n", "k".repeat(n)));
    assert!(export(&key(1024), &Request::new(Target::Yaml)).is_ok());
    assert!(export(&key(1025), &Request::new(Target::Yaml)).is_err());
    // The quotes count.
    let quoted = data(&format!("| \"a b{}\" | text | x |\n", "k".repeat(1020)));
    assert!(export(&quoted, &Request::new(Target::Yaml)).is_err());
}

#[test]
fn numbers_outside_the_range_of_a_double() {
    let json = |n: &str| {
        report(&format!(
            "## A {{data}}\n\n### b {{json}}\n\n```json\n{{\"n\": {n}}}\n```\n"
        ))
    };
    let zeros = "0".repeat(400);
    for n in [
        format!("1{zeros}.0"),
        "999999999999999e300".to_string(),
        "10e300".to_string(),
        format!("0.{zeros}1"),
        "0.1e-300".to_string(),
    ] {
        assert!(
            export(&json(&n), &Request::new(Target::Yaml)).is_err(),
            "{n}"
        );
    }
    for n in ["1e300", "0.01e300", "1.5e-300", "0.0", "1000.0"] {
        assert!(export(&json(n), &Request::new(Target::Yaml)).is_ok(), "{n}");
    }
}

#[test]
fn csv_takes_a_section_and_names_the_loss_for_formulas() {
    let source = "---\nformat: 1\nprofile: record@1.0\ntitle: A\ndate: 2026-12-24\nowner: Hana\nstatus: accepted\n---\n\n## Context\n\nA.\n\n## Decision\n\nYes.\n\n## Consequences\n\nB.\n\n## Costs\n\n| Item {text} |\n|-------------|\n| =1+1        |\n| \\@SUM(A1)   |\n| ＝1         |\n| -1+2        |\n| +62         |\n\n## Parts\n\n| Item {text} |\n|-------------|\n| \"a\", b      |\n";
    let report = tegas_core::check(source.as_bytes(), &Default::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let write = |sections: &[&str], allow: &[tegas_data::Loss]| {
        let mut request = tegas_data::Request::new(tegas_data::Target::Csv);
        request.sections = sections;
        request.allow = allow;
        tegas_data::export(&report, &request)
    };
    assert_eq!(
        write(&["parts"], &[]).unwrap(),
        "item\r\n\"\"\"a\"\", b\"\r\n"
    );
    let stopped = write(&["costs"], &[]).unwrap_err();
    assert_eq!(stopped.loss, Some(tegas_data::Loss::FormulaCells));
    // Allowed, and not one character is changed.
    assert_eq!(
        write(&["costs"], &[tegas_data::Loss::FormulaCells]).unwrap(),
        "item\r\n=1+1\r\n@SUM(A1)\r\n＝1\r\n-1+2\r\n+62\r\n"
    );
    for sections in [&[][..], &["none"], &["costs", "parts"]] {
        assert!(write(sections, &[]).is_err(), "{sections:?}");
    }
}
