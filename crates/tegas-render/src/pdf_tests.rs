//! Checks on the laid out pages, before they become PDF bytes.

use super::*;
use crate::cases;
use typst::layout::Abs;

fn theme() -> Theme {
    Theme::parse(
        tegas_theme::DEFAULT_THEME,
        tegas_theme::builtin_theme(tegas_theme::DEFAULT_THEME).unwrap(),
    )
    .unwrap()
}

/// Typst's own accessibility checks: title, heading order, alt texts and
/// table headers.
#[test]
fn samples_pass_the_accessibility_checks() {
    let theme = theme();
    for (name, report, attachments) in cases::samples() {
        let (data, maths) = document_data(&report, &theme, &attachments).unwrap();
        for standard in [PdfStandard::Ua_1, PdfStandard::A_3a] {
            compile(&theme, data.clone(), &cases::stamp(), standard, maths)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

/// One run of text on one page.
struct Run {
    x: Abs,
    y: Abs,
    item: TextItem,
}

/// The text of each page as laid out, with the page width and height.
fn pages(source: &str, files: &[&str]) -> Vec<(Abs, Abs, Vec<Run>)> {
    let files = cases::attachments(files);
    let report = cases::report(source, &files);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let theme = theme();
    let (data, maths) = document_data(&report, &theme, &files).unwrap();
    let document = typst::compile::<PagedDocument>(&world(&theme, data, maths))
        .output
        .unwrap_or_else(|e| panic!("{}", messages(&e)));
    document
        .pages()
        .iter()
        .map(|page| {
            let mut all = Vec::new();
            super::runs(&page.frame, Point::zero(), &mut all);
            let all = all.into_iter().map(|(at, item)| Run {
                x: at.x,
                y: at.y,
                item: item.clone(),
            });
            (page.frame.width(), page.frame.height(), all.collect())
        })
        .collect()
}

fn document(body: &str) -> String {
    format!("---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n{body}")
}

fn money_table(columns: usize, amount: &str) -> String {
    let head: String = (0..columns).map(|i| format!(" C{i} {{money}} |")).collect();
    let row: String = (0..columns).map(|_| format!(" {amount} |")).collect();
    document(&format!(
        "| Item |{head}\n|---|{}\n| Thing |{row}\n",
        "---|".repeat(columns)
    ))
}

fn in_formula(run: &Run) -> bool {
    run.item.font.info().family == tegas_theme::MATHS.name
}

/// No run is outside its page, and no two runs are printed over each other.
fn assert_readable(name: &str, source: &str, files: &[&str]) {
    for (number, (width, height, runs)) in pages(source, files).iter().enumerate() {
        let boxes: Vec<_> = runs
            .iter()
            .map(|r| {
                let size = r.item.size.to_pt();
                let (x, y) = (r.x.to_pt(), r.y.to_pt());
                (x, x + r.item.width().to_pt(), y - 0.6 * size, y, r)
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            let text = a.4.item.text.as_str();
            assert!(
                a.0 > -0.5 && a.1 < width.to_pt() + 0.5 && a.2 > -0.5 && a.3 < height.to_pt(),
                "{name}: page {number}: `{text}` leaves the page"
            );
            for b in &boxes[i + 1..] {
                // Inside a formula, scripts, accents and roots are set into
                // each other. Text over a formula still fails.
                if in_formula(a.4) && in_formula(b.4) {
                    continue;
                }
                let across = a.1.min(b.1) - a.0.max(b.0);
                let down = a.3.min(b.3) - a.2.max(b.2);
                assert!(
                    across < 0.6 || down < 0.6,
                    "{name}: page {number}: `{text}` is over `{}`",
                    b.4.item.text
                );
            }
        }
    }
}

#[test]
fn samples_stay_on_the_page_without_overlap() {
    for (name, text, files) in cases::SAMPLES {
        assert_readable(name, text, files);
    }
}

/// Every glyph is the one the font has for its character, so that no font
/// feature can show another character.
#[test]
fn no_character_is_shown_as_another() {
    let source = document(
        "| Code | Note |\n|---|---|\n| web2x4 | A 10x200x3 board at 0x7fff |\n\n\
         Mail ops2x1@client.example about 3x3, 1/2, -> and != now.\n\n## Size 2x4\n",
    );
    let mut wrong = Vec::new();
    for (_, _, runs) in pages(&source, &[]) {
        for run in runs {
            for glyph in &run.item.glyphs {
                let range = usize::from(glyph.range.start)..usize::from(glyph.range.end);
                let mut chars = run.item.text[range].chars();
                let (Some(c), None) = (chars.next(), chars.next()) else {
                    continue;
                };
                let plain = run.item.font.ttf().glyph_index(c);
                if plain.map(|g| g.0) != Some(glyph.id) {
                    wrong.push((run.item.text.to_string(), c));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn wide_money_tables_are_readable() {
    for (columns, amount) in [
        (9, "IDR 1250000000"),
        (10, "IDR 1250000000"),
        (9, "IDR 123456789012345"),
    ] {
        assert_readable(
            &format!("{columns} x {amount}"),
            &money_table(columns, amount),
            &[],
        );
    }
}

#[test]
fn a_table_that_cannot_fit_is_an_error() {
    let theme = theme();
    for columns in [30, 60] {
        let line =
            |word: &str| -> String { (0..columns).map(|i| format!(" {word}{i} |")).collect() };
        let source = document(&format!(
            "|{}\n|{}\n|{}\n",
            line("Column"),
            "---|".repeat(columns),
            line("value")
        ));
        let files = Attachments::new();
        let report = cases::report(&source, &files);
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let made = render_pdf(&report, &theme, &files, &cases::stamp());
        assert!(
            matches!(made, Err(RenderError::DoesNotFit(_))),
            "{columns}: {:?}",
            made.map(|b| b.len())
        );
    }
}

#[test]
fn long_titles_stay_on_the_page() {
    let words: String = (0..120).map(|i| format!("titleword{i:02} ")).collect();
    for title in [
        format!("{}ENDTITLE", "T".repeat(200)),
        format!("{words}ENDTITLE"),
    ] {
        let source = format!("---\nformat: 1\nprofile: blank@1.0\ntitle: {title}\n---\n\nBody.\n");
        assert_readable("title", &source, &[]);
    }
}

#[test]
fn long_words_and_values_stay_on_the_page() {
    let long = "W".repeat(70);
    let source = document(&format!(
        "## {long}\n\n{long}\n\n```\n{long}\n```\n\n![{long}](a.png)\n\n| A | B |\n|---|---|\n| {long} | {long} |\n"
    ));
    assert_readable("long words", &source, &["a.png"]);
}
