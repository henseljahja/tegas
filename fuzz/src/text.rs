//! The text of a `.tegas` file.

use tegas_core::json::Json;
use tegas_core::{Options, Report};

fn profile(id: &str) -> Option<Vec<u8>> {
    std::fs::read(crate::repo(&format!("conformance/profiles/{id}.json")))
        .ok()
        .or_else(|| tegas_core::builtin_profile(id))
}

fn check(input: &[u8]) -> Report {
    tegas_core::check(
        input,
        &Options {
            profiles: &profile,
            ..Options::default()
        },
    )
}

/// The tree without positions, and the findings that are not about layout.
fn meaning(input: &[u8]) -> (Option<Json>, Vec<u16>) {
    let report = check(input);
    let mut codes: Vec<u16> = report
        .diagnostics
        .iter()
        .map(|d| d.code)
        .filter(|&c| !(1002..=1201).contains(&c) || (1101..1200).contains(&c))
        .collect();
    codes.sort_unstable();
    (report.document.map(|d| d.to_json(false)), codes)
}

/// As `crates/tegas-core/tests/robust.rs`: `fmt` is stable and keeps the meaning.
pub fn text(data: &[u8]) {
    if let Some(document) = &check(data).document {
        document.to_json(true).to_compact();
    }
    let Ok(formatted) = tegas_core::format(data) else {
        return;
    };
    let again = tegas_core::format(formatted.as_bytes());
    assert_eq!(
        again.as_ref().ok(),
        Some(&formatted),
        "fmt is not idempotent"
    );
    let (tree, codes) = meaning(data);
    let (new_tree, new_codes) = meaning(formatted.as_bytes());
    assert_eq!(tree, new_tree, "fmt changed the tree:\n{formatted}");
    assert_eq!(codes, new_codes, "fmt changed the findings:\n{formatted}");
}
