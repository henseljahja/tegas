//! Messages say what is wrong and show a right value. The words are not part
//! of the spec, so the conformance cases do not compare them.

use tegas_core::Options;

fn messages(body: &str) -> String {
    let input = format!("---\nformat: 1\nprofile: blank@1.0\ntitle: T\n---\n\n{body}");
    let profiles =
        |_: &str| Some(include_bytes!("../../../conformance/profiles/blank@1.0.json").to_vec());
    let options = Options {
        profiles: &profiles,
        ..Options::default()
    };
    tegas_core::check(input.as_bytes(), &options)
        .diagnostics
        .iter()
        .map(|d| format!("{} {}\n", d.code_name(), d.message))
        .collect()
}

#[test]
fn wrong_spellings_show_a_right_one() {
    for (value, right) in [
        ("[KWD 1.5]{money}", "KWD has 3 decimals: KWD 1.500"),
        ("[USD 6.00]{money}", "USD 1 when they are zero"),
        ("[JPY 1.5]{money}", "JPY has no decimals"),
        ("[90m]{duration}", "1h30m"),
        ("[1024 MiB]{size}", "1 GiB"),
        ("[31/12/2026]{date}", "2026-12-31"),
        ("[maybe]{enum:result}", "Use one of: pass, fail"),
    ] {
        let found = messages(&format!("{value}\n"));
        assert!(found.contains("T1502"), "{value}: {found}");
        assert!(found.contains(right), "{value}: {found}");
    }
}

#[test]
fn a_wrong_word_in_the_front_matter_shows_the_right_ones() {
    let input = b"---\nformat: 1\nprofile: record@1.0\ntitle: T\nstatus: maybe\n---\n";
    let report = tegas_core::check(input, &Options::default());
    let found = report.diagnostics.iter().find(|d| d.code == 1502).unwrap();
    assert!(found.message.contains("Use one of: proposed"), "{found:?}");
}

#[test]
fn sums_and_products_are_right_spellings() {
    let found = messages(
        "| Item | Amount {money sum} |\n|------|--------------------|\n| a    | USD 0.10           |\n| b    | USD 0.20           |\n| [T]{total} | USD 1 |\n",
    );
    assert!(
        found.contains("The rows add up to USD 0.30, but the cell says USD 1."),
        "{found}"
    );
    let input = b"---\nformat: 1\nprofile: deliverable@1.0\ntitle: T\n---\n\n## Cost\n\n| Item | Qty {count} | Unit price {money} | Amount {money sum} |\n|---|---|---|---|\n| a | 3 | USD 0.10 | USD 1 |\n";
    let report = tegas_core::check(input, &Options::default());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.starts_with("The product is USD 0.30.")),
        "{:?}",
        report.diagnostics
    );
}
