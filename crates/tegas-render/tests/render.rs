//! Outputs checked from outside. Needs `pdftotext` (poppler).

use std::io::Write;
use std::process::{Command, Stdio};

use tegas_core::ast::{Block, BlockKind, CellContent, Inline, InlineKind};
use tegas_core::profile::field_label;
use tegas_core::value::TypeName;
use tegas_render::{
    append_signature_page, engine_version, render_html, render_pdf, Attachments, RenderError,
    SignaturePage, Stamp,
};
use tegas_theme::Locale;

#[path = "common/cases.rs"]
mod cases;
#[path = "common/outputs.rs"]
mod outputs;

use outputs::theme;

fn pdf_text(pdf: &[u8]) -> String {
    let mut child = Command::new("pdftotext")
        .args(["-raw", "-enc", "UTF-8", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("pdftotext is needed for this test");
    let mut input = child.stdin.take().unwrap();
    let bytes = pdf.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&bytes));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// Without spaces and break points, so that line wrapping does not matter.
fn packed(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{200b}')
        .collect()
}

/// The texts a reader must find, worked out from the document tree alone.
struct Expected<'a> {
    locale: &'a Locale,
    words: Vec<String>,
    /// A formula is set as maths, not as its source. HTML keeps the source.
    formulas: Vec<String>,
}

impl Expected<'_> {
    fn text(&mut self, text: &str) {
        self.words.extend(text.split_whitespace().map(String::from));
    }

    fn value(&mut self, ty: &str, raw: &str, data: bool) {
        match TypeName::from_name(ty) {
            Some(TypeName::Math) if !data => self.formulas.push(raw.to_string()),
            Some(ty) if !data => {
                let shown = self.locale.display(ty, raw).unwrap();
                self.text(&shown);
            }
            _ => self.text(raw),
        }
    }

    fn inline(&mut self, content: &[Inline], data: bool) {
        for node in content {
            match &node.kind {
                InlineKind::Text(t) | InlineKind::Code(t) => self.text(t),
                InlineKind::SoftBreak => {}
                InlineKind::Emphasis(c) | InlineKind::Strong(c) => self.inline(c, data),
                InlineKind::Link { content, .. } => self.inline(content, data),
                InlineKind::Value(v) => self.value(&v.type_name, &v.raw, data),
            }
        }
    }

    fn blocks(&mut self, blocks: &[Block], mut data: bool) {
        let mut open = 0;
        for block in blocks {
            match &block.kind {
                BlockKind::Heading(h) => {
                    if data && open > 0 && h.level <= open {
                        data = false;
                    }
                    if !data && h.tag.is_some() {
                        data = true;
                        open = h.level;
                    }
                    self.inline(&h.content, data);
                }
                BlockKind::Paragraph(c) => self.inline(c, data),
                BlockKind::ValueText { raw, .. } => self.text(raw),
                BlockKind::Image { alt, .. } => self.text(alt),
                BlockKind::List { items, .. } => {
                    for item in items {
                        self.blocks(&item.blocks, data);
                    }
                }
                BlockKind::Code { text, .. } => self.text(text),
                BlockKind::Table(table) => {
                    for column in &table.columns {
                        self.text(&column.name);
                    }
                    for row in &table.rows {
                        for (cell, column) in row.cells.iter().zip(&table.columns) {
                            let ty = column.ty.as_ref().map_or("", |t| t.name.as_str());
                            match &cell.content {
                                CellContent::Blank => {}
                                CellContent::Rich(c) => self.inline(c, data),
                                CellContent::Value { raw, .. } => self.value(ty, raw, data),
                                CellContent::List(items) => {
                                    for item in items {
                                        self.value(ty, &item.raw, data);
                                    }
                                }
                                CellContent::Marker { label } => self.text(label),
                            }
                        }
                    }
                }
                BlockKind::Broken(_) => panic!("broken block"),
            }
        }
    }
}

#[test]
fn every_sample_shows_all_its_text() {
    let theme = theme();
    for (name, report, files) in cases::samples() {
        assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
        let pdf = render_pdf(&report, &theme, &files, &cases::stamp()).unwrap();
        let text = packed(&pdf_text(&pdf));
        let document = report.document.as_ref().unwrap();
        let mut expected = Expected {
            locale: theme.locale(document.front_value("lang")),
            words: Vec::new(),
            formulas: Vec::new(),
        };
        expected.text(document.front_value("title").unwrap());
        for field in &document.front {
            if !matches!(field.key.as_str(), "format" | "title" | "lang" | "theme") {
                let ty = report
                    .profile
                    .as_ref()
                    .and_then(|p| p.fields.get(&field.key))
                    .and_then(|(ty, _)| TypeName::from_name(ty));
                // The label is shown, never the key (SPEC 14.4).
                let lang = document
                    .front_value("lang")
                    .unwrap_or_else(|| theme.default_locale());
                let label = field_label(report.profile.as_ref(), &field.key, lang);
                expected.text(&label);
                match ty {
                    Some(ty) => expected.text(&expected.locale.display(ty, &field.raw).unwrap()),
                    None => expected.text(&field.raw),
                }
            }
        }
        expected.blocks(&document.blocks, false);
        // Each word is there at least as often as the document has it, also
        // counting the places inside longer words.
        let words: Vec<String> = expected.words.iter().map(|w| packed(w)).collect();
        for word in words.iter().collect::<std::collections::BTreeSet<_>>() {
            let wanted: usize = words.iter().map(|w| w.matches(word.as_str()).count()).sum();
            let found = text.matches(word.as_str()).count();
            assert!(
                found >= wanted,
                "{name}: `{word}` is there {found} times, not {wanted}"
            );
        }
        let html = render_html(&report, &theme, &files).unwrap();
        assert!(!html.contains("<script"), "{name}");
        for formula in expected.formulas {
            let escaped = formula
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let annotation =
                format!("<annotation encoding=\"application/x-tex\">{escaped}</annotation>");
            assert!(html.contains(&annotation), "{name}: {formula}");
        }
    }
}

#[test]
fn front_matter_is_shown_with_labels_in_the_language_of_the_document() {
    let theme = theme();
    for (lang, label, other) in [
        ("id", "Tanggal berlaku", "Effective date"),
        ("en-GB", "Effective date", "Tanggal berlaku"),
        // A language that the profile has no labels for gets the plain words.
        ("fr", "Effective date", "Tanggal berlaku"),
    ] {
        let source = format!(
            "---\nformat: 1\nprofile: contract@1.0\ntitle: A\nlang: {lang}\nnumber: 7\ndate: 2026-12-24\neffective-date: 2027-01-01\nvalue: IDR 5\n---\n\n\
             ## Parties\n\n| Name {{text}} | Role | Address | Representative |\n|---|---|---|---|\n| A | a | a | a |\n| B | b | b | b |\n\n\
             ## Definitions\n\n[Work]{{term}} is the [Work]{{ref}}.\n\n## Scope\n\nText.\n\n\
             ## Payment\n\n| Milestone | Amount {{money sum}} |\n|---|---|\n| One | IDR 5 |\n| [Total]{{total}} | IDR 5 |\n\n\
             ## Term\n\nText.\n\n## Termination\n\nText.\n\n## Disputes\n\nText.\n\n\
             ## Signers\n\n| Name {{text}} | Organisation {{text}} | Email {{email}} |\n|---|---|---|\n| A | A | a@client.example |\n| B | B | b@vendor.example |\n"
        );
        let files = Attachments::new();
        let report = cases::report(&source, &files);
        let html = render_html(&report, &theme, &files).unwrap();
        assert!(
            html.contains(&format!("<dt>{label}</dt>")),
            "{lang}: {:?}",
            report.diagnostics
        );
        assert!(!html.contains(&format!("<dt>{other}</dt>")), "{lang}");
        assert!(!html.contains("effective-date"), "{lang}");
    }
}

#[test]
fn the_same_input_gives_the_same_bytes_and_the_stamp_is_used() {
    let (_, report, files) = cases::samples().next().unwrap();
    let theme = theme();
    let render = |stamp: &Stamp| render_pdf(&report, &theme, &files, stamp).unwrap();
    let first = render(&cases::stamp());
    assert_eq!(first, render(&cases::stamp()));
    let mut later = cases::stamp();
    later.minute = 31;
    assert_ne!(first, render(&later));
    let mut other = cases::stamp();
    other.id = "another".into();
    assert_ne!(first, render(&other));
    assert!(String::from_utf8_lossy(&first).contains("<pdfaid:part>3</pdfaid:part>"));
    later.month = 13;
    assert!(matches!(
        render_pdf(&report, &theme, &files, &later),
        Err(RenderError::BadInput(_))
    ));
    assert!(engine_version().contains("typst 0.15.1"));
}

const HOSTILE: &[&str] = &[
    "#read(\"/etc/passwd\")",
    "#eval(\"1+1\")",
    "$ x^2 $",
    "#panic()",
    "\"); #panic(); (\"",
    "// not a comment",
    "<script>alert(1)</script>",
    "\" onerror=\"alert(1)",
    "@nothing = -- ---",
];

/// Writes `text` as plain text in Tegas.
fn escaped(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let special = "\\`*_[]{}<&~!|#".contains(c);
            special.then_some('\\').into_iter().chain([c])
        })
        .collect()
}

#[test]
fn hostile_text_stays_text() {
    let theme = theme();
    for hostile in HOSTILE {
        let plain = escaped(hostile);
        let code = hostile.replace('`', "");
        let source = format!(
            "---\nformat: 1\nprofile: blank@1.0\ntitle: {hostile}\n---\n\n## {plain}\n\n\
             {plain} and [{plain}](https://site.example/) and `{code}`\n\n- {plain}\n\n\
             ![{hostile}](shot.png)\n\n```typ\n{code}\n```\n\n\
             | A {{text}} | B |\n|---|---|\n| {plain} | {plain} |\n"
        );
        // An alt text or a title is plain text, so brackets there are refused.
        let files = cases::attachments(&["shot.png"]);
        let mut report = cases::report(&source, &files);
        if report.has_errors() {
            let safe = source.replace(&format!("![{hostile}]"), "![a picture]");
            report = cases::report(&safe, &files);
        }
        assert!(!report.has_errors(), "{hostile}: {:?}", report.diagnostics);
        let pdf = render_pdf(&report, &theme, &files, &cases::stamp())
            .unwrap_or_else(|e| panic!("{hostile}: {e}"));
        let text = packed(&pdf_text(&pdf));
        assert!(
            text.matches(&packed(hostile)).count() >= 6,
            "{hostile}: {text}"
        );
        assert!(!text.contains("root:"), "{hostile}");
        let html = render_html(&report, &theme, &files).unwrap();
        assert!(!html.contains("<script"), "{hostile}");
        assert!(!html.contains("\" onerror=\""), "{hostile}");
    }
}

#[test]
fn unsafe_link_addresses_are_refused_or_dropped() {
    let files = Attachments::new();
    let source =
        "---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n[go](https://site.example/)\n";
    let report = cases::report(
        &source.replace("https://site.example/", "javascript:alert"),
        &files,
    );
    assert_eq!(
        render_html(&report, &theme(), &files),
        Err(RenderError::HasErrors)
    );
    // A tree changed by hand is not trusted either.
    let mut report = cases::report(source, &files);
    for block in &mut report.document.as_mut().unwrap().blocks {
        if let BlockKind::Paragraph(content) = &mut block.kind {
            if let InlineKind::Link { address, .. } = &mut content[0].kind {
                *address = "javascript:alert(1)".into();
            }
        }
    }
    let html = render_html(&report, &theme(), &files).unwrap();
    assert!(!html.contains("javascript:"));
    assert!(html.contains("<p>go</p>"));
}

#[test]
fn a_document_with_errors_or_a_missing_picture_is_refused() {
    let theme = theme();
    let stamp = cases::stamp();
    let (_, text, files) = cases::SAMPLES[0];
    let files = cases::attachments(files);
    let broken = cases::report(&text.replace("| pass  ", "| maybe "), &files);
    assert!(broken.has_errors());
    assert_eq!(
        render_pdf(&broken, &theme, &files, &stamp),
        Err(RenderError::HasErrors)
    );
    assert_eq!(
        render_html(&broken, &theme, &files),
        Err(RenderError::HasErrors)
    );
    let report = cases::report(text, &files);
    let mut fewer = files.clone();
    fewer.remove("pay-card.png");
    assert!(matches!(
        render_pdf(&report, &theme, &fewer, &stamp),
        Err(RenderError::MissingAttachment(_))
    ));
    for bytes in [
        b"not a picture".to_vec(),
        b"\x89PNG\r\n\x1a\n".to_vec(),
        cases::png(8, 8)[..40].to_vec(),
        vec![0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff],
    ] {
        let mut wrong = files.clone();
        wrong.insert("pay-card.png".into(), bytes);
        assert!(render_pdf(&report, &theme, &wrong, &stamp).is_err());
    }
}

/// A character no built-in font has must not turn into an empty box.
#[test]
fn a_character_without_a_glyph_is_an_error() {
    let files = Attachments::new();
    let report = cases::report(
        "---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n\u{65e5}\u{672c}\n",
        &files,
    );
    assert!(matches!(
        render_pdf(&report, &theme(), &files, &cases::stamp()),
        Err(RenderError::Engine(_))
    ));
}

#[test]
fn the_signature_page_keeps_every_earlier_byte() {
    let theme = theme();
    let stamp = cases::stamp();
    let (_, report, files) = cases::samples().next().unwrap();
    let pdf = render_pdf(&report, &theme, &files, &stamp).unwrap();
    let page = cases::signature_page();
    let signed = append_signature_page(&pdf, &page, &theme, &stamp).unwrap();
    assert!(signed.starts_with(&pdf));
    assert_eq!(
        signed,
        append_signature_page(&pdf, &page, &theme, &stamp).unwrap()
    );
    let pages = |bytes: &[u8]| lopdf::Document::load_mem(bytes).unwrap().get_pages().len();
    assert_eq!(pages(&signed), pages(&pdf) + 1);
    let text = packed(&pdf_text(&signed));
    for part in ["rina@client.example", "preview"] {
        assert!(text.contains(part), "{part}");
    }
    assert!(text.contains(&page.facts[0].1));

    let mut uneven = page.clone();
    uneven.rows[0].pop();
    assert!(append_signature_page(&pdf, &uneven, &theme, &stamp).is_err());
    assert!(append_signature_page(&pdf, &SignaturePage::default(), &theme, &stamp).is_err());
    // Damaged input is an error, never a panic.
    let mut damaged: Vec<Vec<u8>> = vec![Vec::new(), b"%PDF-1.7\n".to_vec()];
    damaged.extend((1..20).map(|i| pdf[..pdf.len() * i / 20].to_vec()));
    damaged.extend((0..40).map(|i| {
        let mut bytes = pdf.clone();
        let at = bytes.len() - 1 - i * 37;
        bytes[at] ^= 0x15;
        bytes
    }));
    for bytes in damaged {
        if let Ok(out) = append_signature_page(&bytes, &page, &theme, &stamp) {
            assert!(out.starts_with(&bytes));
        }
    }
}

/// The HTML without the font data, which is the same in every file.
fn without_fonts(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find("data:font/ttf;base64,") {
        let start = at + "data:font/ttf;base64,".len();
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        rest = &rest[rest.find(')').unwrap()..];
    }
    out.push_str(rest);
    out
}

#[test]
fn golden_html() {
    let files = Attachments::from([("shot.png".to_string(), cases::png(4, 4))]);
    let report = cases::report(include_str!("golden/page.tegas"), &files);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let html = render_html(&report, &theme(), &files).unwrap();
    let html = without_fonts(&html);
    // To accept a wanted change: `TEGAS_BLESS=1 cargo test`, then read the diff.
    if std::env::var_os("TEGAS_BLESS").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/page.html"),
            &html,
        )
        .unwrap();
    }
    assert_eq!(html, include_str!("golden/page.html"));
}

/// For each value of each layout choice, the lines that it adds to the HTML of
/// the default values, and takes from it.
#[test]
fn golden_html_of_each_layout_choice() {
    use tegas_theme::{Edge, Facts, Footer, Headings, Tables, Title, Wide};
    let files = Attachments::from([("shot.png".to_string(), cases::png(4, 4))]);
    let report = cases::report(include_str!("golden/page.tegas"), &files);
    let plain = theme();
    let html =
        |theme: &tegas_theme::Theme| without_fonts(&render_html(&report, theme, &files).unwrap());
    let base = html(&plain);
    let mut found = String::new();
    macro_rules! each {
        ($member:ident, $type:ident) => {
            for value in &$type::ALL[1..] {
                let mut theme = plain.clone();
                theme.layout.$member = *value;
                let now = html(&theme);
                found += &format!("== {} {}\n", stringify!($member), value.name());
                for (sign, one, other) in [("-", &base, &now), ("+", &now, &base)] {
                    for line in one.lines().filter(|l| !other.lines().any(|o| o == *l)) {
                        found += &format!("{sign}{line}\n");
                    }
                }
            }
        };
    }
    each!(title, Title);
    each!(facts, Facts);
    each!(headings, Headings);
    each!(tables, Tables);
    each!(edge, Edge);
    each!(footer, Footer);
    each!(wide, Wide);
    if std::env::var_os("TEGAS_BLESS").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/layouts.html");
        std::fs::write(path, &found).unwrap();
    }
    assert_eq!(found, include_str!("golden/layouts.html"));
}

#[test]
fn a_long_table_repeats_its_header() {
    let rows: String = (1..=120).map(|i| format!("| {i} | IDR 1000 |\n")).collect();
    let source = format!(
        "---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n\
         | Number | Amount {{money sum}} |\n|---|---|\n{rows}| [Jumlah]{{total}} | IDR 120000 |\n"
    );
    let files = Attachments::new();
    let report = cases::report(&source, &files);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let pdf = render_pdf(&report, &theme(), &files, &cases::stamp()).unwrap();
    let pages = lopdf::Document::load_mem(&pdf).unwrap().get_pages().len();
    assert!(pages > 1);
    let text = pdf_text(&pdf);
    assert_eq!(text.matches("Number Amount").count(), pages);
    assert!(text.contains("Rp 120.000"));
}

/// A stream that inflates far beyond what this engine writes is refused before
/// it fills the memory.
#[test]
fn a_pdf_with_a_huge_packed_stream_is_refused() {
    use lopdf::{dictionary, Document, Stream};
    let theme = theme();
    let stamp = cases::stamp();
    let (_, report, files) = cases::samples().next().unwrap();
    let pdf = render_pdf(&report, &theme, &files, &stamp).unwrap();
    let mut document = Document::load_mem(&pdf).unwrap();
    let mut bomb = Stream::new(
        // The writer leaves out object streams, so the type is set afterwards.
        dictionary! { "Type" => "ObjStX", "N" => 0, "First" => 0 },
        vec![b' '; 100 * 1024 * 1024],
    );
    bomb.compress().unwrap();
    document.add_object(bomb);
    let mut base = Vec::new();
    document.save_to(&mut base).unwrap();
    let at = base.windows(6).position(|w| w == b"ObjStX").unwrap();
    base[at + 5] = b'm';
    assert!(base.len() < 4 * 1024 * 1024);
    assert!(append_signature_page(&base, &cases::signature_page(), &theme, &stamp).is_err());
}

#[test]
fn every_nesting_at_the_limit_becomes_a_pdf() {
    let files = Attachments::new();
    let report = cases::report(&cases::nested_document(), &files);
    let pdf = render_pdf(&report, &theme(), &files, &cases::stamp()).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    let report = cases::report(&cases::tall_document(), &files);
    let error = render_pdf(&report, &theme(), &files, &cases::stamp()).unwrap_err();
    assert!(matches!(error, RenderError::DoesNotFit(_)), "{error}");
}

#[test]
fn a_script_on_a_relation_stays_at_its_corner() {
    let files = Attachments::new();
    let text = "---\nformat: 1\nprofile: blank@1.0\ntitle: A\n---\n\n[`a =^{QQQ} b`]{math:block}\n";
    let report = cases::report(text, &files);
    let pdf = render_pdf(&report, &theme(), &files, &cases::stamp()).unwrap();
    let mut child = Command::new("pdftotext")
        .args(["-bbox", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("pdftotext is needed for this test");
    child.stdin.take().unwrap().write_all(&pdf).unwrap();
    let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    // The left and right edge of the first word that holds `sign`.
    let edges = |sign: char| {
        let line = out
            .lines()
            .find(|l| l.contains("<word") && l.split('>').nth(1).is_some_and(|w| w.contains(sign)))
            .unwrap_or_else(|| panic!("no `{sign}` in {out}"));
        let get = |name: &str| -> f64 {
            let at = line.find(name).unwrap() + name.len() + 2;
            line[at..].split('"').next().unwrap().parse().unwrap()
        };
        (get("xMin"), get("xMax"))
    };
    let script = ['Q', '𝑄'].into_iter().find(|&q| out.contains(q)).unwrap();
    assert!(edges(script).0 >= edges('=').1 - 0.5, "{out}");
}

/// SPEC 15, Spans: the units are in the language of the document.
#[test]
fn a_span_is_shown_in_the_language_of_the_document() {
    let theme = theme();
    for (name, shown, not) in [
        ("contract-pengadaan-id", "45 hari", "45 days"),
        ("contract-software-en", "10 working days", "10 hari kerja"),
    ] {
        let (_, report, files) = cases::samples().find(|s| s.0 == name).unwrap();
        let pdf = render_pdf(&report, &theme, &files, &cases::stamp()).unwrap();
        for out in [
            pdf_text(&pdf),
            render_html(&report, &theme, &files).unwrap(),
            tegas_render::render_markdown(&report, &theme).unwrap(),
            tegas_render::render_latex(&report, &theme, &files)
                .unwrap()
                .tex,
        ] {
            // HTML and LaTeX may join the words with a space that does not break.
            let out = out.replace(['\u{a0}', '~'], " ");
            let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(out.contains(shown) && !out.contains(not), "{name}: {out}");
        }
    }
}
