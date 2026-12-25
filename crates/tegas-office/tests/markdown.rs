//! Markdown import.

use proptest::prelude::*;
use tegas_office::{import_md, Import};

/// The draft of a Markdown file, which must have no error.
fn draft(text: &str) -> Import {
    let import = import_md(text.as_bytes()).unwrap();
    let report = tegas_core::check(import.tegas.as_bytes(), &Default::default());
    // A record needs sections and fields that the file did not have.
    let syntax: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| (1000..2000).contains(&d.code) && d.code != 1704)
        .collect();
    assert!(syntax.is_empty(), "{syntax:?}\n{}", import.tegas);
    import
}

#[test]
fn a_file_becomes_a_draft() {
    let import = draft(
        "# Title\n\n## Costs\n\nSome *words*, **more** and `code`.\n\n| Item | Amount |\n|---|---:|\n| Ink | 5 |\n| `a\\|b` | 6 |\n\n- one\n  1. two\n\n```sh\nls\n```\n\n![A view](img/a%2Db.png)\n",
    );
    for wanted in [
        "title: Title",
        "## Costs",
        "*words*",
        "**more**",
        "`code`",
        "| Item",
        "`a\\|b`",
        "- one",
        "1. two",
        "```sh\nls\n```",
        "![A view](img/a-b.png)",
    ] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
    assert!(!import.report.guesses.is_empty());
}

#[test]
fn formulas_of_the_subset_become_maths() {
    let import = draft(
        "## A\n\nInline $x^2$ and $`y_1`$.\n\n$$\\frac{1}{2}$$\n\n```math\n\\sum_i\ni\n```\n\nNot $\\href{a}$ here.\n\n```math\n\\def\\x{1}\n```\n\n## $z$\n",
    );
    for wanted in [
        "[`x^2`]{math}",
        "[`y_1`]{math}",
        "[`\\frac{1}{2}`]{math:block}",
        "[`\\sum_i i`]{math:block}",
        "`\\href{a}`",
        "```math\n\\def\\x{1}\n```",
        "## `z`",
    ] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("A formula was kept as code"), "{dropped}");
    assert!(dropped.contains("not in the maths subset"), "{dropped}");
}

#[test]
fn what_has_no_place_is_said() {
    let import = draft(
        "---\nkey: value\n---\n\n<script>alert(1)</script>\n\n> quoted\n\n[bad](javascript:alert(1)) ![x](https://a.example/x.png) ![up](../secret.png)\n\n[x]{money} \\{total} | {math}\n",
    );
    assert!(!import.tegas.contains("<script>"), "{}", import.tegas);
    assert!(!import.tegas.contains("javascript:"), "{}", import.tegas);
    assert!(!import.tegas.contains("!["), "{}", import.tegas);
    assert!(!import.tegas.contains("key: value"), "{}", import.tegas);
    // Text that looks like a Tegas mark stays text.
    assert!(
        import.tegas.contains("\\[x\\]\\{money\\}"),
        "{}",
        import.tegas
    );
    for wanted in ["HTML", "metadata", "quote", "javascript:", "../secret.png"] {
        assert!(
            import.report.dropped.iter().any(|d| d.contains(wanted)),
            "{wanted}: {:?}",
            import.report.dropped
        );
    }
}

#[test]
fn large_and_broken_input_is_refused() {
    assert!(import_md(&[0xff, 0xfe]).is_err());
    assert!(import_md(&vec![b'a'; tegas_core::MAX_BYTES + 1]).is_err());
    let wide = format!("{}|\n{}|\n", "|a".repeat(300), "|-".repeat(300));
    assert!(import_md(wide.as_bytes()).is_err());
    for text in [
        ">".repeat(100_000),
        "*a ".repeat(100_000),
        "[".repeat(100_000),
    ] {
        let _ = import_md(text.as_bytes());
    }
}

proptest! {
    #[test]
    fn no_input_panics(text in "([-#*_`$|<>!\\[\\]()\\\\:{}. a1\n\t=+~^é]|```math\n| \\$\\$|\\| ){0,200}") {
        let _ = import_md(text.as_bytes());
    }

    #[test]
    fn no_bytes_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2000)) {
        let _ = import_md(&bytes);
    }
}
