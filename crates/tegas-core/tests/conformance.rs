//! Runs every case and sample in `conformance` (see its README). The `out.*`
//! files of `targets` belong to the export crate and are not compared here.

use std::fs;
use std::path::{Path, PathBuf};

use tegas_core::json::{self, Json};
use tegas_core::Options;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(path: &Path) -> Json {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    json::parse(&text, 100).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn strings(value: Option<&Json>) -> Vec<String> {
    match value {
        Some(Json::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    }
}

/// The same JSON, with the members of each object in name order.
fn sorted(value: &Json) -> Json {
    match value {
        Json::Object(members) => {
            let mut members: Vec<_> = members
                .iter()
                .map(|(k, v)| (k.clone(), sorted(v)))
                .collect();
            members.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Object(members)
        }
        Json::Array(items) => Json::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn profiles(id: &str) -> Option<Vec<u8>> {
    fs::read(root().join(format!("conformance/profiles/{id}.json")))
        .ok()
        .or_else(|| tegas_core::builtin_profile(id))
}

/// `[code, severity, line, column, fix]` for each diagnostic.
fn brief(list: &Json) -> Vec<String> {
    let Json::Array(items) = list else {
        panic!("diagnostics are a list");
    };
    items
        .iter()
        .map(|d| {
            let get = |k: &str| match d.get(k) {
                Some(Json::String(s)) => s.clone(),
                Some(Json::Number(n)) => n.clone(),
                _ => String::new(),
            };
            ["code", "severity", "line", "column", "fix"]
                .map(get)
                .join(" ")
        })
        .collect()
}

fn data_json(report: &tegas_core::Report) -> Json {
    Json::Array(
        report
            .data
            .iter()
            .flatten()
            .map(|d| {
                Json::Object(vec![
                    ("title".into(), Json::str(d.title.clone())),
                    ("key".into(), Json::str(d.key.clone())),
                    ("value".into(), d.value.to_json()),
                ])
            })
            .collect(),
    )
}

fn run_case(dir: &Path, failures: &mut Vec<String>) {
    let name = dir
        .strip_prefix(root())
        .unwrap_or(dir)
        .display()
        .to_string();
    let mut fail = |what: String| failures.push(format!("{name}: {what}"));
    let case = load(&dir.join("case.json"));
    let input = fs::read(dir.join("input.tegas")).expect("input");
    let attachments = strings(case.get("attachments"));
    let baseline = fs::read(dir.join("baseline.tegas")).ok();
    let report = tegas_core::check(
        &input,
        &Options {
            profiles: &profiles,
            attachments: &attachments,
            baseline: baseline.as_deref(),
        },
    );

    let found = brief(&tegas_core::diag::to_json(&report.diagnostics));
    let wanted = brief(&load(&dir.join("diagnostics.json")));
    if found != wanted {
        fail(format!("diagnostics\n  want {wanted:?}\n  got  {found:?}"));
    }

    let format = case.get("format").and_then(Json::as_str).unwrap_or("");
    let expected = match format {
        "unchanged" => Some(input.clone()),
        "changed" => Some(fs::read(dir.join("formatted.tegas")).expect("formatted")),
        _ => None,
    };
    match (tegas_core::format(&input), expected) {
        (Ok(out), Some(want)) => {
            if out.as_bytes() != want {
                fail(format!(
                    "fmt\n  want {:?}\n  got  {out:?}",
                    String::from_utf8_lossy(&want)
                ));
            } else if tegas_core::format(out.as_bytes()).ok() != Some(out.clone()) {
                fail("fmt is not idempotent".into());
            }
        }
        (Err(_), None) => {}
        (Ok(out), None) => fail(format!("fmt should refuse, got {out:?}")),
        (Err(list), Some(_)) => fail(format!("fmt refused: {:?}", list.first())),
    }

    let tree_file = dir.join("tree.json");
    if tree_file.exists() {
        let positions = case.get("tree-positions") != Some(&Json::Bool(false));
        let found = report
            .document
            .as_ref()
            .map_or(Json::Null, |d| d.to_json(positions));
        let wanted = load(&tree_file);
        if sorted(&found) != sorted(&wanted) {
            fail(format!(
                "tree\n  want {}\n  got  {}",
                sorted(&wanted).to_compact(),
                sorted(&found).to_compact()
            ));
        }
    }
    let data_file = dir.join("data.json");
    if data_file.exists() {
        let (found, wanted) = (data_json(&report), load(&data_file));
        if found != wanted {
            fail(format!(
                "data\n  want {}\n  got  {}",
                wanted.to_compact(),
                found.to_compact()
            ));
        }
    }
    let model_file = dir.join("model.json");
    if model_file.exists() {
        let found = report.model.as_ref().map_or(Json::Null, |m| m.to_json());
        let wanted = load(&model_file);
        if sorted(&found) != sorted(&wanted) {
            fail(format!(
                "model\n  want {}\n  got  {}",
                sorted(&wanted).to_compact(),
                sorted(&found).to_compact()
            ));
        }
    }
}

fn folders(path: PathBuf) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(&path)
        .expect("a folder of cases")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

#[test]
fn cases() {
    let mut failures = Vec::new();
    let mut count = 0;
    for group in folders(root().join("conformance/cases")) {
        for case in folders(group) {
            count += 1;
            run_case(&case, &mut failures);
        }
    }
    assert!(count > 300, "only {count} cases were found");
    assert!(
        failures.is_empty(),
        "{} failures in {count} cases:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn samples() {
    let folder = root().join("conformance/samples");
    let Json::Array(list) = load(&folder.join("samples.json")) else {
        panic!("samples.json is a list");
    };
    let mut failures = Vec::new();
    for sample in &list {
        let name = sample.get("file").and_then(Json::as_str).expect("file");
        let input = fs::read(folder.join(name)).expect("sample");
        let attachments = strings(sample.get("attachments"));
        let report = tegas_core::check(
            &input,
            &Options {
                profiles: &profiles,
                attachments: &attachments,
                baseline: None,
            },
        );
        if !report.diagnostics.is_empty() {
            let found = brief(&tegas_core::diag::to_json(&report.diagnostics));
            failures.push(format!("{name}: {found:?}"));
        }
        if tegas_core::format(&input).ok().map(String::into_bytes) != Some(input.clone()) {
            failures.push(format!("{name}: fmt changes it"));
        }
        if let Some(file) = sample.get("data").and_then(Json::as_str) {
            if data_json(&report) != load(&folder.join(file)) {
                failures.push(format!("{name}: data differs"));
            }
        }
    }
    assert!(!list.is_empty());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
