//! The cases of `conformance/cases/targets`.

use std::fs;
use std::path::PathBuf;

use tegas_core::json::{self, Json};
use tegas_data::{export, Request, Target};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn profile(id: &str) -> Option<Vec<u8>> {
    ["conformance/profiles", "profiles"]
        .iter()
        .find_map(|dir| fs::read(root().join(dir).join(format!("{id}.json"))).ok())
}

/// Members in one order, so that JSON can be compared as SPEC TARGETS 9 says.
fn sorted(value: Json) -> Json {
    match value {
        Json::Array(items) => Json::Array(items.into_iter().map(sorted).collect()),
        Json::Object(members) => {
            let mut members: Vec<_> = members.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            members.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Object(members)
        }
        other => other,
    }
}

#[test]
fn target_cases() {
    let mut failures = Vec::new();
    let mut count = 0;
    for entry in fs::read_dir(root().join("conformance/cases/targets")).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let case = fs::read_to_string(dir.join("case.json")).unwrap();
        let case = json::parse(&case, 8).unwrap();
        let input = fs::read(dir.join("input.tegas")).unwrap();
        let options = tegas_core::Options {
            profiles: &profile,
            ..Default::default()
        };
        let report = tegas_core::check(&input, &options);
        assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
        let Some(Json::Object(targets)) = case.get("targets") else {
            panic!("{name}: no targets");
        };
        for (target_name, expected) in targets {
            count += 1;
            let target = Target::from_name(target_name).unwrap();
            let mut request = Request::new(target);
            let record = case.get("record").and_then(Json::as_str);
            request.record = record;
            if target == Target::JsonSchema && record.is_none() {
                request.record = report
                    .model
                    .as_ref()
                    .and_then(|m| m.records.first())
                    .map(|r| r.name.as_str());
            }
            let got = export(&report, &request);
            if expected.as_str() == Some("stops") {
                if let Ok(text) = got {
                    failures.push(format!("{name} {target_name}: should stop, wrote\n{text}"));
                }
                continue;
            }
            let file = match target {
                Target::Kubernetes => "out.kubernetes.yaml".to_string(),
                Target::Compose => "out.compose.yaml".to_string(),
                Target::OpenApiJson => "out.openapi.json".to_string(),
                Target::JsonSchema => "out.schema.json".to_string(),
                _ => format!("out.{target_name}"),
            };
            let wanted = fs::read_to_string(dir.join(file)).unwrap();
            let got = match got {
                Ok(text) => text,
                Err(error) => {
                    failures.push(format!("{name} {target_name}: stopped: {error}"));
                    continue;
                }
            };
            let same = match target {
                Target::Json | Target::OpenApiJson | Target::JsonSchema => {
                    sorted(json::parse(&got, 64).unwrap())
                        == sorted(json::parse(&wanted, 64).unwrap())
                        // The order of keys matters for data.
                        && (target != Target::Json
                            || json::parse(&got, 64) == json::parse(&wanted, 64))
                }
                _ => got == wanted,
            };
            if !same {
                failures.push(format!("{name} {target_name}: differs, wrote\n{got}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(count >= 40, "only {count} exports were run");
}
