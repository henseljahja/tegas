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

/// Found by the fuzz target `office`.
#[test]
fn a_mark_beside_a_character_that_is_left_out_makes_no_error() {
    for text in ["a\u{1}*b* c", "a *b*\u{200D}c", "a\u{1}\u{2}**b**\u{3}c"] {
        let import = draft(text);
        assert!(!import.tegas.contains('*'), "{}", import.tegas);
    }
}

/// Found by the fuzz target `office`, as are the tests below.
#[test]
fn bold_italic_text_keeps_only_the_bold() {
    let import = draft("## A\n\n***a*** and _**b**_\n");
    assert!(import.tegas.contains("**a** and **b**"), "{}", import.tegas);
    said(&import, "Italic was left out of bold text");
}

#[test]
fn the_marks_of_a_link_go_around_it() {
    let import = draft("## A\n\n[**a**](https://a.example) [*`b`*](https://b.example)\n");
    for wanted in ["**[a](https://a.example)**", "*[`b`](https://b.example)*"] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
}

#[test]
fn code_spans_side_by_side_become_one() {
    let import = draft("## A\n\n`a`~~`b`~~ and $~$$~$\n\n\\``c`\n");
    for wanted in ["`ab`", "`~~`", "\\``c`"] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
}

#[test]
fn characters_that_nfc_changes_make_no_error() {
    for text in [
        "a\u{1FEF}b",
        "```\n\u{1FEF}\u{1FEF}\u{1FEF}\n```",
        "=\u{338} <\u{1}\u{338}",
        "a \\<\u{338} **b**\\>\u{338}",
        "e\u{301}**b**",
    ] {
        draft(text);
    }
}

#[test]
fn a_formula_or_code_that_a_cell_cannot_hold_stays_text() {
    let import = draft("| a | b |\n|---|---|\n| $\\\\|\\\\def$ | `y\\\\\\|` |\n");
    said(&import, "A formula was kept as text");
    said(&import, "A code mark was left out");
}

#[test]
fn the_language_of_a_code_block_is_in_lower_case() {
    let import = draft("```Rust\n```\n\n~~~a_b\nx\n~~~\n");
    assert!(import.tegas.contains("```rust\n```"), "{}", import.tegas);
    said(&import, "the name of the language of a code block: a_b");
}

#[test]
fn a_draft_with_a_line_over_the_limit_is_refused_and_says_where() {
    let word = "w".repeat(70_000);
    let cases = [
        (
            word.clone(),
            "A paragraph before the first section has a word, link or code that is too long. Break it up",
        ),
        (
            format!("## A\n\n1. {word}\n"),
            "A list item in the section `A` has a word, link or code that is too long. Break it up",
        ),
        (
            format!("## A\n\n| a |\n|---|\n| {word} |\n"),
            "Row 2 of table 1 in the section `A` is too long. Shorten its cells",
        ),
        (
            format!("## A\n\n## B\n\n```\n## not a heading\n{word}\n```\n"),
            "A line of a code block in the section `B` is too long. Break it up",
        ),
        (
            format!("## A\n\n## {word}\n"),
            "A heading in the section `A` is too long. Shorten it",
        ),
        (format!("# {word}\n"), "The title is too long. Shorten it"),
    ];
    for (text, wanted) in cases {
        let error = import_md(text.as_bytes()).unwrap_err();
        assert_eq!(error.message, wanted);
    }
}

/// The lines of a draft after its front matter and heading.
fn body(import: &Import) -> Vec<&str> {
    let (_, body) = import.tegas.split_once("## A\n\n").unwrap();
    assert!(body
        .lines()
        .all(|l| l.chars().count() <= tegas_core::MAX_LINE));
    body.lines().collect()
}

#[test]
fn a_long_paragraph_is_wrapped_at_spaces() {
    let max = tegas_core::MAX_LINE;
    let words = "word ".repeat(30_000);
    for (before, first, indent) in [("", "", ""), ("- ", "- ", "  "), ("- a\n\n  ", "  ", "  ")] {
        let import = draft(&format!("## A\n\n{before}{words}\n"));
        let lines = body(&import);
        let at = lines.iter().position(|l| l.contains("word")).unwrap();
        let lines = &lines[at..];
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with(&format!("{first}word")));
        for line in &lines[1..] {
            assert!(line.starts_with(&format!("{indent}word")));
        }
        assert_eq!(lines.join(" ").matches("word").count(), 30_000);
    }
    // A line that is just at the limit is not broken.
    let full = format!("{} b", "a".repeat(max - 2));
    assert_eq!(body(&draft(&format!("## A\n\n{full}\n"))), [full.as_str()]);
}

#[test]
fn a_wrapped_line_does_not_start_a_block() {
    let filler = "a".repeat(tegas_core::MAX_LINE - 1);
    for (word, wanted) in [("-", "\\- z"), ("+", "\\+ z"), ("12.", "12\\. z")] {
        let import = draft(&format!("## A\n\n{filler} {word} z\n"));
        assert_eq!(body(&import), [filler.as_str(), wanted]);
    }
}

#[test]
fn a_code_span_link_or_formula_stays_on_one_line() {
    for (written, kept) in [
        ("`c d`", "`c d`"),
        ("[c d](https://a.example)", "[c d](https://a.example)"),
        (
            "**[`c ]d`](https://a.example)**",
            "**[`c ]d`](https://a.example)**",
        ),
        ("$x + y$", "[`x + y`]{math}"),
    ] {
        let filler = "a".repeat(tegas_core::MAX_LINE - 4);
        let import = draft(&format!("## A\n\n{filler} {written} z\n"));
        assert_eq!(body(&import), [filler.as_str(), &format!("{kept} z")]);
    }
}

#[test]
fn code_spans_that_join_in_a_cell_make_no_cell_border() {
    for text in [
        "`a\\`~~`\\|b`~~",
        "`a\\`$\\|\\def$",
        "`a\\`~~`\\|b\\`~~`\\|c`",
    ] {
        let import = draft(&format!("## A\n\n| N |\n|---|\n| {text} |\n"));
        assert!(import.tegas.contains("`a\\`\\|"), "{}", import.tegas);
        said(&import, "A code mark was left out");
    }
}

#[test]
fn a_norm_in_a_cell_stays_a_formula() {
    let import = draft("## A\n\n| N |\n|---|\n| $\\\\|x\\\\| + \\\\|2\\\\|$ |\n");
    let wanted = "[`\\Vert x\\Vert + \\Vert2\\Vert`]{math}";
    assert!(import.tegas.contains(wanted), "{}", import.tegas);
}

#[test]
fn a_list_after_a_paragraph_of_an_item_counts_from_1() {
    let import = draft("1. a\n\n   1. b\n\n   c\n\n   1. d\n");
    assert!(import.tegas.contains("1. d"), "{}", import.tegas);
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

#[test]
fn rules_in_the_body_are_not_metadata() {
    let text = "Intro.\n\n---\nThe price is USD 5.\n\n## Terms\n\nPay.\n\n---\n";
    let import = draft(text);
    for wanted in ["Intro.", "USD 5", "## Terms", "Pay."] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
    let dropped = import.report.dropped.join("\n");
    assert!(!dropped.contains("metadata"), "{dropped}");
}

#[test]
fn an_inline_tag_does_not_join_values() {
    let import = draft(
        "## A\n\n| N | P |\n|---|---|\n| 10<br>20 | 10<sup>6</sup> |\n\nfirst<br/>second, 1<!-- n -->2.\n",
    );
    assert!(import.tegas.contains("10 20"), "{}", import.tegas);
    assert!(!import.tegas.contains("1020"), "{}", import.tegas);
    assert!(!import.tegas.contains("106"), "{}", import.tegas);
    assert!(import.tegas.contains("first second"), "{}", import.tegas);
    assert!(import.tegas.contains("10\\<sup>6"), "{}", import.tegas);
    assert!(import.tegas.contains(", 12."), "{}", import.tegas);
}

#[test]
fn a_lost_link_of_a_picture_is_said() {
    let import = draft("## A\n\n[![view](a.png)](https://x.example/page)\n");
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("https://x.example/page"), "{dropped}");
}

#[test]
fn a_formula_with_a_backtick_stays_text() {
    let import = draft("## A\n\nSee $\\text{`x'}$ here.\n");
    assert!(import.tegas.contains("here."), "{}", import.tegas);
    assert!(!import.tegas.contains("{math}"), "{}", import.tegas);
}

#[test]
fn a_numbered_list_starts_again_at_one() {
    let import = draft("## A\n\n1. one\n\n   ```\n   x\n   ```\n\n2. two\n");
    assert!(!import.tegas.contains("2. two"), "{}", import.tegas);
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("numbered list"), "{dropped}");

    let import = draft("## A\n\n5. one\n6. two\n");
    for wanted in ["1. one", "2. two"] {
        assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
    }
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("numbered list"), "{dropped}");
}

#[test]
fn dollar_amounts_are_not_formulas() {
    for text in [
        "It costs $5-$10 now",
        "$5/$10",
        "It costs $5 (was $7)",
        "US$5 and US$ 6",
    ] {
        for body in [
            format!("## A\n\n{text}\n"),
            format!("## A\n\n| N | P |\n|---|---|\n| Ink | {text} |\n"),
        ] {
            let import = draft(&body);
            assert!(import.tegas.contains(text), "{text}\n{}", import.tegas);
            assert!(!import.tegas.contains("{math}"), "{}", import.tegas);
        }
    }
    // A formula beside punctuation or a space is still one.
    let import = draft("## A\n\n($x$), $y$-axis and $z$ 1\n");
    assert_eq!(
        import.tegas.matches("{math}").count(),
        3,
        "{}",
        import.tegas
    );
}

#[test]
fn a_rule_at_the_top_is_not_metadata() {
    for text in [
        "---\nThe price is USD 5.\n\n## Terms\n\nPay.\n\n---\n",
        "---\n# Offer\n\nThe price is USD 5.\n\n## Terms\n\nPay.\n\n---\n",
    ] {
        let import = draft(text);
        for wanted in ["USD 5", "## Terms", "Pay."] {
            assert!(import.tegas.contains(wanted), "{wanted}\n{}", import.tegas);
        }
        let dropped = import.report.dropped.join("\n");
        assert!(!dropped.contains("metadata"), "{dropped}");
    }
    let import = draft("---\n# a comment\ntags:\n  - a\n---\n\n## A\n");
    assert!(!import.tegas.contains("tags"), "{}", import.tegas);
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("metadata"), "{dropped}");
}

#[test]
fn what_a_title_cannot_hold_is_said() {
    let import = draft("# The $\\frac{1}{2}$ ~~old~~ rule\n\n## A\n");
    let dropped = import.report.dropped.join("\n");
    assert!(
        dropped.contains("A formula in the title was kept as LaTeX source: \\frac{1}{2}"),
        "{dropped}"
    );
    assert!(dropped.contains("Struck-out text"), "{dropped}");
}

fn said(import: &Import, wanted: &str) {
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains(wanted), "{wanted}\n{dropped}");
}

#[test]
fn a_lost_link_of_a_title_is_said() {
    let import = draft("# [Offer](https://client.example/offer)\n\n## A\n");
    assert!(import.tegas.contains("title: Offer"), "{}", import.tegas);
    said(&import, "A link was left out: https://client.example/offer");
}

#[test]
fn what_a_header_cell_cannot_hold_is_said() {
    let import = draft(
        "## A\n\n| [Price](https://client.example/list) | $x_1$ | ~~Old~~ |\n|---|---|---|\n| a | b | c |\n",
    );
    said(&import, "A link was left out: https://client.example/list");
    said(
        &import,
        "A formula in a header cell was kept as LaTeX source: x_1",
    );
    said(&import, "Struck-out text");
}

#[test]
fn a_lost_link_of_a_typed_column_is_said() {
    let import = draft(
        "## A\n\n| Amount | Issue |\n|---|---|\n| [Rp 5.000.000](https://client.example/inv/1) | [123](https://client.example/issues/123) |\n",
    );
    assert!(import.tegas.contains("{money}"), "{}", import.tegas);
    assert!(import.tegas.contains("{count}"), "{}", import.tegas);
    said(&import, "A link was left out: https://client.example/inv/1");
    said(
        &import,
        "A link was left out: https://client.example/issues/123",
    );
    // A link that stays is not said to be left out.
    let import = draft("# T\n\n## A\n\n| Name |\n|---|\n| [Ink](https://client.example/ink) |\n");
    assert!(
        import.tegas.contains("[Ink](https://client.example/ink)"),
        "{}",
        import.tegas
    );
    assert!(
        import.report.dropped.is_empty(),
        "{:?}",
        import.report.dropped
    );
}

#[test]
fn dollar_text_that_is_kept_is_said() {
    let import = draft("## A\n\n**$5**-**$10** and 10$\\mu$m\n");
    said(
        &import,
        "Text between dollar signs was kept as text: $5**-**$",
    );
    said(
        &import,
        "Text between dollar signs was kept as text: $\\mu$",
    );
}

#[test]
fn a_formula_of_words_is_said() {
    let import = draft("## A\n\nIt costs $5. Prices are in US$.\n");
    said(&import, "has words: 5. Prices are in US");
    let import = draft("# T\n\n## A\n\n$a + b = c$, $\\sin x$ and $$x$$\n");
    assert!(
        import.report.dropped.is_empty(),
        "{:?}",
        import.report.dropped
    );
}

#[test]
fn lines_read_as_metadata_are_counted() {
    let import = draft("---\nPrice: USD 5.\n\n## Terms\n\nPay.\n\n---\n\n## A\n");
    said(
        &import,
        "the metadata at the top (6 lines, the first is `Price: USD 5.`)",
    );
}

#[test]
fn a_lost_link_of_a_formula_is_said() {
    let import = draft(
        "## A\n\nSee [$x_1$](https://client.example/proof).\n\n| Name | Proof |\n|---|---|\n| a | [$y_1$](https://client.example/cell) |\n",
    );
    assert!(import.tegas.contains("[`x_1`]{math}"), "{}", import.tegas);
    assert!(import.tegas.contains("[`y_1`]{math}"), "{}", import.tegas);
    said(&import, "A link was left out: https://client.example/proof");
    said(&import, "A link was left out: https://client.example/cell");
}

#[test]
fn a_link_without_text_is_said() {
    let import = draft(
        "## A\n\nBuild [![](badge.png)](https://ci.example/run) and [](https://a.example).\n",
    );
    said(&import, "a link with no text: https://ci.example/run");
    said(&import, "a link with no text: https://a.example");
    // A linked picture alone is said once.
    let import = draft("## A\n\n[![](a.png)](https://x.example)\n");
    let dropped = import.report.dropped.join("\n");
    assert!(!dropped.contains("no text"), "{dropped}");
}

#[test]
fn titles_and_code_block_lines_are_said() {
    let import = draft(
        "## A\n\n[Offer](https://a.example \"valid until 1 May\")\n\n![A view](a.png \"taken in June\")\n\n```sh title=\"run me\"\nls\n```\n",
    );
    said(&import, "the title of a link: valid until 1 May");
    said(&import, "the title of a picture: taken in June");
    said(
        &import,
        "the rest of the line that opens a code block: title=\"run me\"",
    );
}

#[test]
fn a_formula_of_one_word_between_spaces_is_said() {
    let import = draft("## A\n\nPay $5 or 6$.\n");
    said(&import, "has words: 5 or 6");
}

#[test]
fn a_lost_code_mark_of_a_title_is_said() {
    let import = draft("# The `fmt` command\n\n## A\n");
    assert!(
        import.tegas.contains("title: The fmt command"),
        "{}",
        import.tegas
    );
    said(&import, "A code mark was left out");
}

#[test]
fn a_dollar_amount_read_as_a_formula_is_said() {
    for (text, wanted) in [
        ("Range $5 - US$ 10", "has words: 5 - US"),
        ("$5/US$ 10", "has words: 5/US"),
        ("$5 - A$ 10", "money or a name: $5 - A$"),
        ("$5/$ each", "money or a name: $5/$"),
        ("$HOME/$USER", "has words: HOME/"),
        ("$AAPL/$TSLA", "has words: AAPL/"),
        ("Price range: $$-$$$", "double dollar signs: $$-$$"),
        ("From $$ to $$$ today", "double dollar signs: $$to$$"),
    ] {
        said(&draft(&format!("## A\n\n{text}\n")), wanted);
        let table = format!("## A\n\n| N | P |\n|---|---|\n| Ink | {text} |\n");
        said(&draft(&table), wanted);
    }
    said(&draft("## A\n\n$$-$$\n"), "double dollar signs: $$-$$");
}

#[test]
fn a_cell_after_the_last_column_is_said() {
    let import = draft("## A\n\n| Item | Price |\n|---|---|\n| Ink | 5 | paid in cash |\n");
    said(
        &import,
        "text after the last column of a table row: paid in cash",
    );
    let import = draft("## A\n\n| N | P |\n|---|---|\n| a | x | y |\n");
    said(&import, "text after the last column of a table row: y");
    // Rows that fit, with and without the outer pipes, say nothing.
    let import = draft("# T\n\n## A\n\n| N | P |\n|---|---|\n| a | x |\nb | y\n| c |\n| d \\| |\n");
    assert!(
        import.report.dropped.is_empty(),
        "{:?}",
        import.report.dropped
    );
}

#[test]
fn lost_bold_and_code_marks_are_said() {
    for text in [
        "# The **only** rule\n\n## A\n",
        "## The *only* rule\n",
        "## A\n\n| **N** |\n|---|\n| a |\n",
        "## A\n\n| N |\n|---|\n| **5** |\n| 6 |\n",
    ] {
        said(&draft(text), "Bold or italic was left out");
    }
    for text in [
        "## A\n\n| `N` |\n|---|\n| a |\n",
        "## A\n\n| N |\n|---|\n| `5` |\n| 6 |\n",
    ] {
        said(&draft(text), "A code mark was left out");
    }
}

#[test]
fn a_definition_that_no_link_uses_is_said() {
    let import = draft("## A\n\n[terms]: https://client.example/terms\n");
    said(
        &import,
        "nothing uses: [terms]: https://client.example/terms",
    );
    // The second definition of a label is not used either.
    let import = draft("## A\n\n[a]\n\n[a]: https://a.example\n[a]: https://b.example\n");
    said(&import, "nothing uses: [a]: https://b.example");
    let import = draft("# T\n\n## A\n\n[x][a]\n\n[a]: https://a.example\n");
    assert!(
        import.report.dropped.is_empty(),
        "{:?}",
        import.report.dropped
    );
}

#[test]
fn what_is_left_out_is_quoted() {
    said(&draft("<div>\nPay 5\n</div>\n"), "HTML: Pay 5");
    said(&draft("a <!-- pay 6 --> b\n"), "HTML: <!-- pay 6 -->");
    said(&draft("---\nk: v\nfee: 7\n---\n"), "metadata: fee: 7");
    said(
        &draft("![a ![b](in.png) c](out.png)\n"),
        "description of a picture: in.png",
    );
    said(&draft("5. a\n"), "5 became 1");
}

#[test]
fn text_that_only_looks_like_a_definition_gets_no_note() {
    for text in [
        "## A\n\nOak[^1].\n\n[^1]: See the report.\n",
        "## A\n\n[Note]: see the list below\n",
        "## A\n\n[a]\n\n[a]: https://a.example\n\n[a]: see below\n",
        "## A\n\n- [Note]: see the list below\n",
    ] {
        let import = draft(text);
        let dropped = import.report.dropped.join("\n");
        assert!(!dropped.contains("nothing uses"), "{text:?}\n{dropped}");
    }
}

#[test]
fn much_html_does_not_push_a_check_out_of_the_list() {
    let lines: String = (0..250).map(|i| format!("<td>{i}</td>\n")).collect();
    let import = draft(&format!("## A\n\n<table>\n{lines}</table>\n\n$-$ each\n"));
    said(&import, "may be money or a name: $-$");
    said(&import, "More things were left out than are listed");
}

#[test]
fn a_formula_that_ends_in_an_operator_is_checked() {
    for (text, formula) in [
        ("## A\n\n$A/${B}\n", "A/"),
        ("## A\n\n$X/$ month\n", "X/"),
        ("## A\n\n$A-$ (old)\n", "A-"),
        ("## A\n\n$A,$ then\n", "A,"),
    ] {
        said(
            &draft(text),
            &format!("may be money or a name: ${formula}$"),
        );
    }
    let import = draft("## A\n\n$x^+$ and $A^*$ and $x_-$\n");
    let raised = import.report.dropped.join("\n");
    assert!(!raised.contains("may be money"), "{raised}");
}
