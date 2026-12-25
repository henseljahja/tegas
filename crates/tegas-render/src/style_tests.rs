//! Every released style with every sample and with the cases at the edges of
//! its choices.

use super::*;
use crate::cases;
use tegas_theme::{Tables, Wide, BUILTIN_THEMES, DEFAULT_THEME};

fn themes() -> Vec<(&'static str, Theme)> {
    BUILTIN_THEMES
        .iter()
        .map(|(id, bytes)| (*id, Theme::parse(id, bytes).unwrap()))
        .collect()
}

/// Each style on a thread of its own, as there is much to lay out.
fn each_style(test: impl Fn(&str, &Theme) + Sync) {
    std::thread::scope(|scope| {
        for (id, theme) in themes() {
            let test = &test;
            scope.spawn(move || test(id, &theme));
        }
    });
}

/// One run of text on one page.
struct Run {
    x: f64,
    y: f64,
    item: TextItem,
}

struct Page {
    width: f64,
    height: f64,
    runs: Vec<Run>,
}

type Source = (String, Report, Attachments);

fn read(name: &str, text: &str, files: &[&str]) -> Source {
    let files = cases::attachments(files);
    let report = cases::report(text, &files);
    assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
    (name.to_string(), report, files)
}

/// The samples, and every construct of maths.
fn all_documents() -> Vec<Source> {
    let mut all: Vec<Source> = cases::SAMPLES
        .iter()
        .map(|(name, text, files)| read(name, text, files))
        .collect();
    all.push(read("maths", &cases::maths_document(), &[]));
    all.push(read("nested maths", &cases::nested_document(), &[]));
    all
}

fn pages(theme: &Theme, (name, report, files): &Source) -> Vec<Page> {
    let (data, maths) = document_data(report, theme, files).unwrap();
    let document = typst::compile::<PagedDocument>(&world(theme, data, maths))
        .output
        .unwrap_or_else(|e| panic!("{name}: {}", messages(&e)));
    let out = document
        .pages()
        .iter()
        .map(|page| {
            let mut all = Vec::new();
            super::runs(&page.frame, Point::zero(), &mut all);
            let runs = all.into_iter().map(|(at, item)| Run {
                x: at.x.to_pt(),
                y: at.y.to_pt(),
                item: item.clone(),
            });
            Page {
                width: page.frame.width().to_pt(),
                height: page.frame.height().to_pt(),
                runs: runs.collect(),
            }
        })
        .collect();
    comemo::evict(10);
    out
}

/// No run is outside its page, and no two runs are printed over each other.
fn assert_readable(id: &str, name: &str, pages: &[Page]) {
    let maths = |r: &Run| r.item.font.info().family == tegas_theme::MATHS.name;
    for (number, page) in pages.iter().enumerate() {
        let boxes: Vec<_> = page
            .runs
            .iter()
            .map(|r| {
                let size = r.item.size.to_pt();
                (r.x, r.x + r.item.width().to_pt(), r.y - 0.6 * size, r.y, r)
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            let text = a.4.item.text.as_str();
            assert!(
                a.0 > -0.5 && a.1 < page.width + 0.5 && a.2 > -0.5 && a.3 < page.height,
                "{id} {name}: page {number}: `{text}` leaves the page"
            );
            for b in &boxes[i + 1..] {
                if maths(a.4) && maths(b.4) {
                    continue;
                }
                let across = a.1.min(b.1) - a.0.max(b.0);
                let down = a.3.min(b.3) - a.2.max(b.2);
                assert!(
                    across < 0.6 || down < 0.6,
                    "{id} {name}: page {number}: `{text}` is over `{}`",
                    b.4.item.text
                );
            }
        }
    }
}

/// The families a style may use: its own and the symbols font, and the maths
/// font in a document with a formula. A missing family would be replaced.
fn assert_fonts(id: &str, name: &str, theme: &Theme, maths: bool, pages: &[Page]) {
    let mut allowed: Vec<String> = [&theme.text_font, &theme.code_font, &theme.heading_font]
        .map(|font| engine_font(font).unwrap())
        .to_vec();
    let symbols = Font::iter(Bytes::new(SYMBOLS)).next().unwrap();
    allowed.push(symbols.info().family.clone());
    if maths {
        allowed.push(tegas_theme::MATHS.name.into());
    }
    for run in pages.iter().flat_map(|p| &p.runs) {
        let family = &run.item.font.info().family;
        assert!(
            allowed.contains(family),
            "{id} {name}: `{}` is in {family}",
            run.item.text
        );
    }
}

/// All text in the order it is laid out, without spaces, the foot of the pages
/// and the names of table columns, which a new page repeats.
fn words(theme: &Theme, source: &Source, pages: &[Page]) -> String {
    let pt = |length: &tegas_theme::Length| {
        let number: f64 = length.number.to_string().parse().unwrap();
        match length.unit {
            tegas_theme::Unit::Mm => number * 72.0 / 25.4,
            tegas_theme::Unit::Pt => number,
        }
    };
    let packed = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != MARK)
            .collect()
    };
    let mut out = String::new();
    for page in pages {
        let low = page.height - pt(&theme.margin.bottom) + 1.0;
        for run in page.runs.iter().filter(|r| r.y < low) {
            out.push_str(&packed(&run.item.text));
        }
    }
    let model = model::build(&source.1, theme).unwrap();
    for block in &model.blocks {
        if let Block::Table { columns, .. } = block {
            let head: String = columns.iter().map(|c| packed(&c.name)).collect();
            out = out.replace(&head, "");
        }
    }
    out
}

/// Typst's own checks for PDF/UA-1, PDF/A-3a and PDF/A-3b, the page, the fonts
/// and the words of every style with every sample.
#[test]
fn every_style_shows_every_sample() {
    let documents = all_documents();
    let plain = Theme::parse(
        DEFAULT_THEME,
        tegas_theme::builtin_theme(DEFAULT_THEME).unwrap(),
    )
    .unwrap();
    let expected: Vec<String> = documents
        .iter()
        .map(|source| words(&plain, source, &pages(&plain, source)))
        .collect();
    each_style(|id, theme| {
        for (source, expected) in documents.iter().zip(&expected) {
            let (name, report, files) = source;
            let (data, maths) = document_data(report, theme, files).unwrap();
            for standard in [PdfStandard::Ua_1, PdfStandard::A_3a, STANDARD] {
                compile(theme, data.clone(), &cases::stamp(), standard, maths)
                    .unwrap_or_else(|e| panic!("{id} {name}: {e}"));
            }
            let pages = pages(theme, source);
            assert_readable(id, name, &pages);
            assert_fonts(id, name, theme, maths, &pages);
            assert_eq!(&words(theme, source, &pages), expected, "{id} {name}");
        }
    });
}

/// The title and headings are in the heading font, text in the text font and
/// code in the code font.
#[test]
fn each_part_is_in_the_font_of_its_kind() {
    let source = read(
        "fonts",
        "---\nformat: 1\nprofile: blank@1.0\ntitle: Titleword\n---\n\n## Headword\n\nBodyword `codeword`\n",
        &[],
    );
    each_style(|id, theme| {
        let pages = pages(theme, &source);
        for (word, font) in [
            ("Titleword", &theme.heading_font),
            ("Headword", &theme.heading_font),
            ("Bodyword", &theme.text_font),
            ("codeword", &theme.code_font),
        ] {
            let run = pages
                .iter()
                .flat_map(|p| &p.runs)
                .find(|r| r.item.text.contains(word))
                .unwrap();
            let wanted = engine_font(font).unwrap();
            assert_eq!(run.item.font.info().family, wanted, "{id} {word}");
        }
    });
}

fn blank(front: &str, body: &str) -> String {
    format!("---\nformat: 1\nprofile: blank@1.0\n{front}---\n\n{body}")
}

/// A document of a profile with two front matter fields of any text.
fn with_facts(name: &str, front: &str, body: &str) -> Source {
    let label = "l".repeat(80);
    let profile = format!(
        r#"{{"profile-format": 1, "rule-set": 1, "name": "facts", "version": "1.0",
            "title": "Facts", "untagged-total": "error",
            "fields": {{"note": "text", "{label}": "text"}}, "rules": []}}"#
    );
    let text = format!("---\nformat: 1\nprofile: facts@1.0\n{front}---\n\n{body}");
    let report = tegas_core::check(
        text.as_bytes(),
        &tegas_core::Options {
            profiles: &|_| Some(profile.clone().into_bytes()),
            ..Default::default()
        },
    );
    assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
    (name.to_string(), report, Attachments::new())
}

/// Titles and front matter at the limits of the forms that may not run over a
/// page, long words, and code in a heading.
#[test]
fn the_edges_of_every_title_and_heading_form() {
    let long = "W".repeat(400);
    let label = "l".repeat(80);
    let title = |n: usize| format!("{}x", &"word ".repeat(30)[..n - 1]);
    // A heading cannot hold a link, so it has code.
    let body =
        "## A `code` in a heading\n\n### And `code` in one\n\nA [link](https://site.example/).\n";
    // Labels and values of the front matter with this many characters together.
    let plain = themes().remove(0).1;
    let much = |name: &str, wanted: usize| {
        let note = |n: usize| format!("title: T\nnote: {}x\n", &"word ".repeat(200)[..n - 1]);
        let count = |source: &Source| -> usize {
            let model = model::build(&source.1, &plain).unwrap();
            let chars = |(k, v): &(String, String)| k.chars().count() + v.chars().count();
            model.meta.iter().map(chars).sum()
        };
        let other = count(&with_facts(name, &note(100), body)) - 100;
        let source = with_facts(name, &note(wanted - other), body);
        assert_eq!(count(&source), wanted);
        source
    };
    let documents = [
        // `profile` is always shown, so a PDF has at least that fact.
        with_facts("one fact", "title: T\n", body),
        with_facts("two facts", "title: T\nnote: one\n", body),
        with_facts("120", &format!("title: {}\n", title(120)), body),
        with_facts("121", &format!("title: {}\n", title(121)), body),
        much("600", 600),
        much("601", 601),
        with_facts("long word", &format!("title: {long}\nnote: {long}\n"), body),
        with_facts("long label", &format!("title: T\n{label}: value\n"), body),
    ];
    each_style(|id, theme| {
        for source in &documents {
            let pages = pages(theme, source);
            assert_readable(id, &source.0, &pages);
            assert_fonts(id, &source.0, theme, false, &pages);
        }
    });
}

#[test]
fn a_long_table_keeps_every_row_in_every_style() {
    let rows: String = (1..=120)
        .map(|i| format!("| row{i:03} | IDR 1000 |\n"))
        .collect();
    let source = read(
        "long table",
        &blank(
            "title: A\n",
            &format!("## Rows\n\n| Numberhead | Amount {{money sum}} |\n|---|---|\n{rows}| [Jumlah]{{total}} | IDR 120000 |\n"),
        ),
        &[],
    );
    each_style(|id, theme| {
        let pages = pages(theme, &source);
        assert_readable(id, &source.0, &pages);
        assert!(pages.len() > 1, "{id}");
        let all: String = pages
            .iter()
            .flat_map(|p| &p.runs)
            .map(|r| r.item.text.as_str())
            .collect();
        for part in ["row001", "row120", "Jumlah", "120.000"] {
            assert!(all.contains(part), "{id}: {part}");
        }
        let with_rows = |p: &&Page| p.runs.iter().any(|r| r.item.text.starts_with("row"));
        for page in pages.iter().filter(with_rows) {
            let head = page.runs.iter().any(|r| r.item.text.contains("Numberhead"));
            assert!(head, "{id}: a page without the head");
        }
    });
}

/// A turned table takes the headings right before it along.
#[test]
fn a_turned_table_keeps_its_heading() {
    let head: String = (0..10).map(|i| format!(" C{i} {{money}} |")).collect();
    let row = " IDR 1250000000 |".repeat(10);
    let source = read(
        "wide table",
        &blank(
            "title: A\n",
            &format!(
                "Text.\n\n## Upperhead\n\n### Lowerhead\n\n|{head}\n|{}\n|{row}\n",
                "---|".repeat(10)
            ),
        ),
        &[],
    );
    each_style(|id, theme| {
        let pages = pages(theme, &source);
        assert_readable(id, &source.0, &pages);
        let page = |word: &str| {
            pages
                .iter()
                .position(|p| p.runs.iter().any(|r| r.item.text.contains(word)))
                .unwrap()
        };
        if theme.layout.wide == Wide::Turn {
            assert_eq!(page("Upperhead"), page("C0"), "{id}");
            assert_eq!(page("Lowerhead"), page("C0"), "{id}");
        }
    });
}

/// Every currency of the spec with its symbol, a negative amount and a total
/// row give the same text in each style.
#[test]
fn money_looks_the_same_in_every_style() {
    const SYMBOLS: [(&str, &str); 16] = [
        ("IDR", "Rp"),
        ("USD", "US$"),
        ("EUR", "€"),
        ("GBP", "£"),
        ("JPY", "¥"),
        ("CNY", "CN¥"),
        ("SGD", "S$"),
        ("MYR", "RM"),
        ("AUD", "A$"),
        ("NZD", "NZ$"),
        ("HKD", "HK$"),
        ("INR", "₹"),
        ("KRW", "₩"),
        ("THB", "฿"),
        ("PHP", "₱"),
        ("VND", "₫"),
    ];
    let map: Vec<String> = SYMBOLS
        .iter()
        .map(|(code, symbol)| format!("\"{code}\": \"{symbol}\""))
        .collect();
    let with_symbols = |bytes: &[u8], id: &str| {
        let text = std::str::from_utf8(bytes).unwrap();
        let (name, _) = id.split_once('@').unwrap();
        let text = text
            .replace(&format!("\"name\": \"{name}\""), "\"name\": \"own\"")
            .replace("\"IDR\": \"Rp\"", &map.join(", "));
        Theme::parse("own@1.0", text.as_bytes()).unwrap()
    };
    let tables: String = SYMBOLS
        .iter()
        .map(|(code, _)| {
            format!("## {code}\n\n| Item | A {{money sum}} |\n|---|---|\n| One | {code} -12 |\n| [Total]{{total}} | {code} -12 |\n\n")
        })
        .collect();
    let source = read("money", &blank("title: A\n", &tables), &[]);
    let mut expected = None;
    for (id, bytes) in BUILTIN_THEMES {
        let theme = with_symbols(bytes, id);
        let pages = pages(&theme, &source);
        assert_readable(id, "money", &pages);
        let text = words(&theme, &source, &pages);
        for (_, symbol) in SYMBOLS {
            assert!(
                text.contains(&format!("-{symbol}12")),
                "{id}: {symbol}: {text}"
            );
        }
        assert_eq!(expected.get_or_insert(text.clone()), &text, "{id}");
    }
}

/// The added page is that of the default theme, whatever the style of the
/// pages before it, and it has no layout choices.
#[test]
fn a_signature_page_after_each_style_is_the_one_of_today() {
    let (_, report, files) = cases::samples().next().unwrap();
    let plain = Theme::parse(
        DEFAULT_THEME,
        tegas_theme::builtin_theme(DEFAULT_THEME).unwrap(),
    )
    .unwrap();
    let last = |style: &Theme| {
        let pdf = render_pdf(&report, style, &files, &cases::stamp()).unwrap();
        let signed =
            append_signature_page(&pdf, &cases::signature_page(), &plain, &cases::stamp()).unwrap();
        assert!(signed.starts_with(&pdf));
        let document = lopdf::Document::load_mem(&signed).unwrap();
        let page = *document.get_pages().values().last().unwrap();
        document.get_page_content(page)
    };
    let today = last(&plain);
    for (id, theme) in themes() {
        assert_eq!(last(&theme), today, "{id}");
    }
}

/// The added page has no layout choices, also with a theme that has them.
#[test]
fn a_signature_page_ignores_the_layout() {
    let (_, report, files) = cases::samples().next().unwrap();
    let styled = Theme::parse("bold@1.0", tegas_theme::builtin_theme("bold@1.0").unwrap()).unwrap();
    assert_eq!(styled.layout.tables, Tables::Stripes);
    let mut plain = styled.clone();
    plain.layout = Layout::default();
    let pdf = render_pdf(&report, &styled, &files, &cases::stamp()).unwrap();
    let add = |theme: &Theme| {
        append_signature_page(&pdf, &cases::signature_page(), theme, &cases::stamp()).unwrap()
    };
    assert_eq!(add(&styled), add(&plain));
}
