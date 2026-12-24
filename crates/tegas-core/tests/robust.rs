//! No input may make the core panic or run away, and `fmt` must be stable and
//! keep the meaning.

use std::fs;
use std::path::Path;
use std::time::Instant;

use proptest::prelude::*;
use tegas_core::diag::Severity;
use tegas_core::json::Json;
use tegas_core::Options;

const FRONT: &str = "---\nformat: 1\nprofile: blank@1.0\ntitle: T\n---\n\n";

fn blank(_: &str) -> Option<Vec<u8>> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/profiles/blank@1.0.json"),
    )
    .ok()
}

fn check(input: &[u8]) -> tegas_core::Report {
    tegas_core::check(
        input,
        &Options {
            profiles: &blank,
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

fn exercise(input: &[u8]) -> Result<(), TestCaseError> {
    let report = check(input);
    if let Some(document) = &report.document {
        document.to_json(true).to_compact();
    }
    let Ok(formatted) = tegas_core::format(input) else {
        return Ok(());
    };
    let again = tegas_core::format(formatted.as_bytes());
    prop_assert_eq!(
        again.as_ref().ok(),
        Some(&formatted),
        "fmt is not idempotent"
    );
    let (tree, codes) = meaning(input);
    let (new_tree, new_codes) = meaning(formatted.as_bytes());
    prop_assert_eq!(tree, new_tree, "fmt changed the tree:\n{}", formatted);
    prop_assert_eq!(codes, new_codes, "fmt changed the findings:\n{}", formatted);
    Ok(())
}

/// Pieces that hit the grammar much more often than random bytes do.
fn piece() -> impl Strategy<Value = String> {
    let words = prop::sample::select(vec![
        "a",
        "b1",
        " ",
        " ",
        "  ",
        "\n",
        "\n",
        "\n\n",
        "*",
        "**",
        "_",
        "`",
        "[",
        "]",
        "{",
        "}",
        "(",
        ")",
        "\\",
        "|",
        "|",
        "#",
        "## ",
        "### ",
        "- ",
        "1. ",
        "2. ",
        "> ",
        "---",
        "===",
        "```",
        "~",
        "!",
        "![",
        "<",
        "&",
        ";",
        ":",
        ",",
        ", ",
        ".",
        "=",
        "+",
        "é",
        "e\u{301}",
        "😀",
        "\t",
        "\r\n",
        "text",
        "money",
        "IDR 5",
        "1",
        "0",
        "-",
        "]{text}",
        "]{money}",
        "]{total}",
        "{data}",
        "{map}",
        "{item}",
        "{list}",
        "{values:text}",
        "{string}",
        "{json}",
        "{record}",
        "{enum}",
        "{operation}",
        "{sum}",
        " {money sum}",
        " {id}",
        " {text list}",
        "| Key | Type | Value |\n|---|---|---|\n",
        "| Field | Type | Presence |\n|-|-|-|\n",
        "| a {count sum} |\n|-|\n",
        "password",
        "https://",
        "@",
        "\"",
        "   ",
        "    ",
    ]);
    words.prop_map(String::from)
}

fn document() -> impl Strategy<Value = String> {
    prop::collection::vec(piece(), 0..60).prop_map(|p| format!("{FRONT}{}\n", p.concat()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn any_bytes(input in prop::collection::vec(any::<u8>(), 0..400)) {
        exercise(&input)?;
    }

    #[test]
    fn any_text_after_front_matter(body in "\\PC{0,200}") {
        exercise(format!("{FRONT}{body}\n").as_bytes())?;
    }

    #[test]
    fn grammar_pieces(input in document()) {
        exercise(input.as_bytes())?;
    }
}

/// Every conformance input, cut and joined at any place.
fn corpus() -> Vec<String> {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/cases");
    let mut out = Vec::new();
    for group in fs::read_dir(cases).expect("cases") {
        for case in fs::read_dir(group.expect("group").path()).expect("group") {
            let file = case.expect("case").path().join("input.tegas");
            if let Ok(text) = fs::read_to_string(file) {
                out.push(text);
            }
        }
    }
    out.sort();
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn mutated_cases(
        pick in any::<prop::sample::Index>(),
        edits in prop::collection::vec((any::<prop::sample::Index>(), piece(), 0usize..4), 1..4),
    ) {
        static CORPUS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let corpus = CORPUS.get_or_init(corpus);
        let mut text: Vec<char> = corpus[pick.index(corpus.len())].chars().collect();
        for (at, new, cut) in edits {
            let at = at.index(text.len() + 1);
            let end = (at + cut).min(text.len());
            text.splice(at..end, new.chars());
        }
        exercise(text.iter().collect::<String>().as_bytes())?;
    }
}

/// Runs a hostile input, which must end in good time.
fn hostile(name: &str, body: &str) -> tegas_core::Report {
    let input = format!("{FRONT}{body}");
    let start = Instant::now();
    let report = check(input.as_bytes());
    let _ = tegas_core::format(input.as_bytes());
    // Generous, for a slow build on a busy machine. Quadratic code takes far longer.
    assert!(
        start.elapsed().as_secs() < 30,
        "{name}: {:?}",
        start.elapsed()
    );
    report
}

fn codes(report: &tegas_core::Report) -> Vec<u16> {
    report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn size_limits() {
    let big = vec![b'a'; tegas_core::MAX_BYTES + 1];
    assert_eq!(codes(&check(&big)), [1009]);
    let long = "a".repeat(tegas_core::MAX_LINE + 1);
    assert_eq!(codes(&hostile("long line", &long)), [1009]);
    let digits = format!("[{}]{{count}}\n", "9".repeat(101));
    assert_eq!(codes(&hostile("digits", &digits)), [1502]);
}

#[test]
fn nesting_limits() {
    let list: String = (0..5000)
        .map(|i| format!("{}- a\n", "  ".repeat(i.min(40))))
        .collect();
    assert_eq!(codes(&hostile("deep list", &list)), [1009]);
    let json = format!(
        "## A {{data}}\n\n### b {{json}}\n\n```json\n{}\n```\n",
        "[".repeat(60_000)
    );
    assert_eq!(codes(&hostile("deep json", &json)), [1806]);
    let regex = format!("[`{}`]{{regex}}\n", "(".repeat(60_000));
    assert_eq!(codes(&hostile("deep regex", &regex)), [1502]);
}

#[test]
fn many_of_everything() {
    let rows = "| 1 |\n".repeat(200_000);
    hostile("rows", &format!("| A {{count sum}} |\n|---|\n{rows}"));
    let wide = "a".repeat(900);
    hostile("padding", &format!("| {wide} |\n|---|\n{rows}"));
    hostile("marks", &"*a ".repeat(20_000));
    hostile("ticks", &format!("[{}\n", "`".repeat(60_000)));
    hostile("ampersands", &"&".repeat(60_000));
    hostile("quotes", &"> a\n".repeat(200_000));
    hostile("headings", &"## a\n\n".repeat(100_000));
    hostile("broken lists", &"- a\nb\n\n".repeat(100_000));
    let keys: String = (0..150_000)
        .map(|i| format!("| k{i} | count | 1 |\n"))
        .collect();
    hostile(
        "keys",
        &format!("## A {{data}}\n\n| Key | Type | Value |\n|---|---|---|\n{keys}"),
    );
    let fields: String = (0..40_000)
        .map(|i| format!("| f{i} | text | required |\n"))
        .collect();
    let items = "| 1 |\n".repeat(40_000);
    hostile(
        "records",
        &format!(
            "## A {{data:R}}\n\n### l {{list}}\n\n| x {{count}} |\n|---|\n{items}\n## R {{record}}\n\n| Field | Type | Presence |\n|---|---|---|\n| l | record:S list | required |\n\n## S {{record}}\n\n| Field | Type | Presence |\n|---|---|---|\n{fields}"
        ),
    );

    // Each cell uses the last value of a long enum list.
    let values: String = (0..60_000).map(|i| format!("| v{i} |\n")).collect();
    let cells = "| v59999 |\n".repeat(60_000);
    let report = hostile(
        "enum",
        &format!(
            "## E {{enum}}\n\n| Value |\n|---|\n{values}\n## T\n\n| A {{enum:E}} |\n|---|\n{cells}"
        ),
    );
    assert!(!codes(&report).contains(&1502));

    // One large pattern, used by very many values.
    let bullets = "- a\n".repeat(500_000);
    let report = hostile("pattern", &patterned(&bullets));
    assert!(!codes(&report).contains(&1807));
}

/// A list of values under a record with a large pattern.
fn patterned(bullets: &str) -> String {
    format!(
        "## A {{data:R}}\n\n### l {{values:text}}\n\n{bullets}\n## R {{record}}\n\n| Field | Type | Presence | Limits |\n|---|---|---|---|\n| l | text list | required | `pattern (a?){{1000}}(a?){{600}}` |\n"
    )
}

/// Different values need new work, and the work for a document has a limit.
#[test]
fn pattern_work_has_a_limit() {
    let bullets: String = (1..=400)
        .map(|i| format!("- {}\n", "a".repeat(i)))
        .collect();
    let report = hostile("pattern work", &patterned(&bullets));
    let found = codes(&report);
    assert_eq!(found.iter().filter(|&&c| c == 1903).count(), 1, "{found:?}");
    assert!(!found.contains(&1807), "{found:?}");
}
