//! Nothing is lost in silence: every word, number, currency sign and address of
//! a source is in the draft or in the list of what was left out.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use tegas_office::*;

/// Words, numbers and currency signs.
fn tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut word = String::new();
    for c in text.chars().chain([' ']) {
        let joins = word.chars().next().is_some_and(|f| {
            f.is_alphabetic() && c.is_alphabetic() || f.is_ascii_digit() && c.is_ascii_digit()
        });
        if !joins && !word.is_empty() {
            out.insert(std::mem::take(&mut word));
        }
        if c.is_alphanumeric() {
            word.push(c);
        } else if "$€£¥₹".contains(c) {
            out.insert(c.to_string());
        }
    }
    out
}

/// The addresses of links and pictures, in Markdown and in HTML.
fn addresses(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for mark in ["](", "href=\"", "src=\"", "]: ", "<https:", "<mailto:"] {
        for (at, _) in text.match_indices(mark) {
            let start = at + if mark.starts_with('<') { 1 } else { mark.len() };
            let rest = &text[start..];
            let end = rest.find([' ', ')', '"', '>', '\n']).unwrap_or(rest.len());
            out.push(&rest[..end]);
        }
    }
    out
}

/// The draft as it reads, without its escapes, and the notes.
fn kept(import: &Import) -> String {
    let mut out = String::new();
    let mut chars = import.tegas.chars().peekable();
    while let Some(c) = chars.next() {
        if !(c == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation)) {
            out.push(c);
        }
    }
    format!("{out}\n{}", import.report.dropped.join("\n"))
}

/// What of `wanted` the import neither kept nor named.
fn lost(import: &Import, wanted: &BTreeSet<String>) -> Vec<String> {
    let found = tokens(&kept(import));
    wanted.difference(&found).cloned().collect()
}

/// Markdown files, each with the words that are only its syntax. Words differ
/// from each other and from those of the notes, so that none hides another.
const CASES: &[(&str, &str)] = &[
    ("# Alder\n\n## Birch\n\nCedar **doum** *elm* ~~fig~~ `gum` 101.\n", ""),
    ("# **Alder** [Birch](https://a.example/1) `cedar` $x_2$\n\n## *Doum* ![elm](fig.png)\n", "$"),
    // Tables with too many cells.
    ("| Alder | Price |\n|---|---|\n| Birch | 5 | cedar 77 |\n", ""),
    ("| Alder | Doum |\n|---|---|\n| elm | fig | gum | €9 [hazel](https://a.example/2) |\n| a | x | y |\n", ""),
    ("> | Alder | Doum |\n> |---|---|\n> | elm | fig | gum |\n", ""),
    ("- | Alder |\n  |---|\n  | elm | fig |\n", ""),
    ("| Alder |\n|---|\n| elm | ![fig](gum.png) | <b>hazel</b> | [ivy][juniper] |\n\n[juniper]: https://a.example/3\n", ""),
    // Links and pictures in every place.
    ("| [Alder](https://a.example/h) | ![Birch](b.png) |\n|---|---|\n| [Cedar](https://a.example/c) ![Doum](d.png) | [![Elm](e.png)](https://a.example/e) |\n", ""),
    ("- [Alder](https://a.example/l \"birch 12\")\n  - ![Cedar](c.png \"doum\")\n    1. [![](e.png)](https://a.example/f)\n", ""),
    ("> [Alder](birch/cedar.md) and <https://a.example/auto> and <mailto:doum@elm.example>\n", ""),
    ("![Alder [Birch](https://a.example/in) cedar](d.png)\n\n![Elm ![fig](gum.png) hazel](ivy.png)\n", ""),
    ("[![Alder](a%20b.png)](ftp://juniper.example/kale) [](https://a.example/empty)\n", "20"),
    ("## [Alder](https://a.example/t)\n\n![](data:image/png;base64,AAAA)\n", ""),
    // Nested lists, quotes and task marks.
    ("3. Alder\n4. Birch\n\n   > Cedar 42\n\n   - [x] Doum\n     - [ ] Elm\n", ""),
    ("> > Alder\n> ## Birch\n> ```sh cedar=\"doum\"\n> elm 8\n> ```\n", ""),
    // Footnotes, which are not turned on.
    ("Alder[^birch] cedar[^2].\n\n[^birch]: Doum elm 1999.\n\n[^2]: fig\n", ""),
    // HTML.
    ("<div title=\"alder\">\nBirch <a href=\"https://a.example/html\">cedar</a> 64\n</div>\n\nDoum <!-- elm 3 --> fig <br title=\"gum\"> <img src=\"hazel.png\">.\n", ""),
    ("<!-- alder\nbirch 500 -->\n\n| Cedar |\n|---|\n| <!-- doum --> <i>elm</i> |\n", ""),
    // Code fences and maths.
    ("```alder birch\ncedar $5\n```\n\n~~~an-exceedingly-long-name-of-a-language-doum\nelm\n~~~\n\n    fig 7\n", ""),
    ("```math\n\\def\\alder{1}\n```\n\n```math\nx^2\n```\n", "math"),
    // Reference definitions.
    ("[Alder][one] and [two].\n\n[one]: https://a.example/one \"birch\"\n[two]: https://a.example/two\n[cedar]: https://a.example/unused \"doum 31\"\n[one]: https://a.example/again\n", "one"),
    ("> [alder]: https://a.example/quoted\n\n- [birch]:\n  https://a.example/listed\n\n[cedar]:\nhttps://a.example/next\n'doum\nelm'\n", ""),
    // Dollar signs.
    ("Range $5 - US$ 10 and $5/US$ 10 and $5 - A$ 10.\n", ""),
    ("Price range: $$-$$$\n", ""),
    ("From $$ to $$$ today.\n", ""),
    ("$HOME/$USER and $AAPL/$TSLA\n\nBetween $5/$ each, or $-$ or $5$ flat.\n", ""),
    ("| Alder | Birch |\n|---|---|\n| $$-$$ | $5 - US$ 10 |\n| $$5 and US$$ cedar | Rp 7, £2, ¥3, ₹4 |\n", ""),
    ("## $HOME/$USER and $$-$$\n\n- $5 to R$ 6\n\n> $€5-$ x\n", ""),
    // Metadata and other marks.
    ("---\ntitle: Alder\nprice: $5 birch\n---\n\nCedar\n\n---\n\nDoum  \nelm\\\nfig\n", "title"),
];

#[test]
fn nothing_of_a_markdown_file_is_lost_in_silence() {
    let mut failures = Vec::new();
    for (text, syntax) in CASES {
        let import = import_md(text.as_bytes()).unwrap();
        let mut wanted = tokens(text);
        for word in tokens(syntax) {
            wanted.remove(&word);
        }
        let mut missing = lost(&import, &wanted);
        let kept = kept(&import);
        for address in addresses(text) {
            // The name of a picture is decoded.
            let decoded = address.replace("%20", " ");
            if !kept.contains(address) && !kept.contains(&decoded) {
                missing.push(address.to_string());
            }
        }
        if !missing.is_empty() {
            failures.push(format!(
                "{text:?}\n  lost {missing:?}\n  draft {:?}\n  notes {:?}",
                import.tegas, import.report.dropped
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const MATHS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

/// The text that a part of a Word file shows. Formulas are read into LaTeX,
/// which `maths.rs` checks.
fn word_text(xml: &str) -> String {
    let doc = roxmltree::Document::parse(xml).unwrap();
    let mut out = String::new();
    for node in doc.descendants() {
        match node.tag_name().name() {
            "t" if node.tag_name().namespace() != Some(MATHS) => {
                out.push_str(node.text().unwrap_or(""));
            }
            "p" | "br" | "tab" => out.push(' '),
            "Relationship" if node.attribute("TargetMode") == Some("External") => {
                out.push(' ');
                out.push_str(node.attribute("Target").unwrap_or(""));
            }
            _ => {}
        }
    }
    out
}

/// A typed column spells a value in the way of the format.
fn respelled(word: &str) -> bool {
    const RESPELLED: &[&str] = &[
        "Rp",
        "US",
        "$",
        "€",
        "januari",
        "februari",
        "maret",
        "april",
        "mei",
        "juni",
        "juli",
        "agustus",
        "september",
        "oktober",
        "november",
        "desember",
        "january",
        "february",
        "march",
        "may",
        "june",
        "july",
        "august",
        "october",
        "december",
        "yes",
        "no",
        "ya",
        "tidak",
    ];
    RESPELLED.iter().any(|r| r.eq_ignore_ascii_case(word))
}

/// A check of less than the Markdown one, on files that export wrote. A word
/// counts if it is anywhere in the draft or the notes. A number counts if its
/// digits are anywhere in all their digits together, so a lost short number is
/// hardly ever seen. Currency signs, month names and yes or no are not checked.
#[test]
fn the_words_of_word_samples_are_in_the_draft_or_the_notes() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/samples");
    let picture = include_bytes!("data/picture.png");
    let mut sources: Vec<Vec<u8>> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "tegas"))
        .map(|p| fs::read(p).unwrap())
        .collect();
    sources.push(include_bytes!("data/features.tegas").to_vec());
    let mut failures = BTreeSet::new();
    for source in sources {
        let files: Vec<_> = tegas_core::parse(&source)
            .document
            .unwrap()
            .referenced_files()
            .into_iter()
            .map(|path| (path, picture.to_vec()))
            .collect();
        let options = ExportOptions {
            files: &files,
            ..ExportOptions::default()
        };
        let word = export_docx(&source, &options).unwrap();
        let import = import_docx(&word, &ImportOptions::default()).unwrap();
        let shown: String = zip::open(&word)
            .unwrap()
            .parts
            .iter()
            .filter(|p| p.0.starts_with("word/"))
            .filter(|p| p.0.ends_with(".xml") || p.0.ends_with(".rels"))
            .filter_map(|p| std::str::from_utf8(p.1).ok())
            .map(word_text)
            .collect::<Vec<_>>()
            .join(" ");
        // Money, dates and numbers of a typed column have other marks, so the
        // digits are compared without them.
        let digits = |s: &str| -> String { s.chars().filter(char::is_ascii_digit).collect() };
        let all = digits(&kept(&import));
        for word in lost(&import, &tokens(&shown)) {
            let number = word.chars().all(|c| c.is_ascii_digit());
            if !respelled(&word) && !(number && all.contains(&word)) {
                failures.insert(word);
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn a_long_paragraph_of_a_source_imports_from_its_word_file() {
    // Each source line is within the limit, and each paragraph is over it.
    let lines = "alder birch cedar doum elm fig gum hazel\n".repeat(2000);
    let lines = lines.trim_end();
    let item = lines.replace('\n', "\n  ");
    let source = format!(
        "---\nformat: 1\nprofile: record@1.0\ntitle: Long\ndate: 2026-12-24\nowner: Team\nstatus: accepted\n---\n\n## Context\n\n{lines}\n\n- {item}\n\n## Decision\n\nNone.\n\n## Consequences\n\nNone.\n"
    );
    let options = ExportOptions {
        embed_source: true,
        ..ExportOptions::default()
    };
    let word = export_docx(source.as_bytes(), &options).unwrap();
    let import = import_docx(&word, &ImportOptions::default()).unwrap();
    let EmbeddedSource::Match { source: kept, .. } = &import.source else {
        panic!("{:?}", import.source);
    };
    assert_eq!(kept, source.as_bytes());
    let report = tegas_core::check(import.tegas.as_bytes(), &Default::default());
    assert!(
        !report.diagnostics.iter().any(|d| d.code < 1500),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(import.tegas.matches("alder").count(), 4000);
}
