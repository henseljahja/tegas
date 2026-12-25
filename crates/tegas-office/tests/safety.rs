//! Changed files, hostile files and values that Excel would change.

use proptest::prelude::*;
use tegas_office::*;

const SOURCE: &str = "---\nformat: 1\nprofile: record@1.0\ntitle: Choice\ndate: 2026-12-24\nowner: Team\nstatus: accepted\n---\n\n## Context\n\nThe fee is [IDR 1500000]{money} for one year.\n\n## Decision\n\n| Item {text} | Code {text} | Amount {money sum} |\n|-------------|-------------|--------------------|\n| =1+1        | 007         | IDR 1000000        |\n| Testing     | +62         | IDR 500000         |\n| [Jumlah]{total} |         | IDR 1500000        |\n\n## Consequences\n\nNone.\n";

fn source() -> Vec<u8> {
    tegas_core::format(SOURCE.as_bytes()).unwrap().into_bytes()
}

fn embedded() -> ExportOptions<'static> {
    ExportOptions {
        embed_source: true,
        tables_only: true,
        ..ExportOptions::default()
    }
}

/// The options to write only the tables of `SOURCE`.
fn tables_only() -> ExportOptions<'static> {
    ExportOptions {
        tables_only: true,
        ..ExportOptions::default()
    }
}

/// The file with one text replaced in one part.
fn change(file: &[u8], part: &str, from: &str, to: &str) -> Vec<u8> {
    let mut parts: Vec<(String, Vec<u8>)> = zip::open(file).unwrap().parts.into_iter().collect();
    let found = parts.iter_mut().find(|p| p.0 == part).unwrap();
    let text = String::from_utf8(found.1.clone()).unwrap();
    assert!(text.contains(from), "{from} is not in {text}");
    found.1 = text.replacen(from, to, 1).into_bytes();
    zip::write(&parts).unwrap()
}

fn differences(import: Import) -> String {
    match import.source {
        EmbeddedSource::Differs { differences } => differences.join("\n"),
        other => panic!("expected differences, got {other:?}"),
    }
}

fn word_changed(part: &str, from: &str, to: &str) -> String {
    let word = export_docx(&source(), &embedded()).unwrap();
    let changed = change(&word, part, from, to);
    differences(import_docx(&changed, &ImportOptions::default()).unwrap())
}

#[test]
fn an_edited_word_file_does_not_give_the_source_back() {
    let main = "word/document.xml";
    assert!(word_changed(main, "for one year", "for ten years").contains("ten years"));
    assert!(word_changed("word/header1.xml", "Choice", "Other").contains("header: Other"));
    let hidden = word_changed(
        main,
        "<w:rPr></w:rPr><w:t xml:space=\"preserve\">None.",
        "<w:rPr><w:vanish/></w:rPr><w:t xml:space=\"preserve\">None.",
    );
    assert!(hidden.contains("[hidden]"), "{hidden}");
    let white = word_changed(
        main,
        "<w:rPr></w:rPr><w:t xml:space=\"preserve\">None.",
        "<w:rPr><w:color w:val=\"FFFFFF\"/></w:rPr><w:t xml:space=\"preserve\">None.",
    );
    assert!(white.contains("[hidden]"), "{white}");
    let tracked = word_changed(
        main,
        "</w:body>",
        "<w:p><w:del><w:r><w:delText>old</w:delText></w:r></w:del></w:p></w:body>",
    );
    assert!(tracked.contains("tracked change"), "{tracked}");
    let boxed = word_changed(
        main,
        "</w:body>",
        "<w:p><w:r><w:pict><v>Paid</v></w:pict></w:r></w:p></w:body>",
    );
    assert!(boxed.contains("Paid"), "{boxed}");
}

#[test]
fn an_edited_excel_file_does_not_give_the_source_back() {
    let excel = export_xlsx(&source(), &embedded()).unwrap();
    for (from, to, expect) in [
        ("<v>1000000</v>", "<v>9000000</v>", "9000000"),
        ("SUBTOTAL(9,C2:C3)", "SUBTOTAL(9,C2:C2)", "C2:C2"),
        (">Testing<", ">Other<", "Other"),
        ("<row r=\"2\">", "<row r=\"2\" hidden=\"1\">", "hidden"),
    ] {
        let changed = change(&excel, "xl/worksheets/sheet1.xml", from, to);
        let found = differences(import_xlsx(&changed, &ImportOptions::default()).unwrap());
        assert!(found.contains(expect), "{found}");
    }
    let changed = change(&excel, "xl/styles.xml", "Rp", "$");
    assert!(differences(import_xlsx(&changed, &ImportOptions::default()).unwrap()).contains("$"));
}

#[test]
fn excel_text_is_never_a_formula_and_totals_are() {
    let excel = export_xlsx(&source(), &tables_only()).unwrap();
    let parts = zip::open(&excel).unwrap().parts;
    let sheet = String::from_utf8(parts["xl/worksheets/sheet1.xml"].clone()).unwrap();
    assert_eq!(sheet.matches("<f>").count(), 1, "{sheet}");
    assert!(sheet.contains("<f>SUBTOTAL(9,C2:C3)</f><v>1500000</v>"));
    assert!(sheet.contains(">=1+1</t>"));
    assert!(sheet.contains(">007</t>"));
    let import = import_xlsx(&excel, &ImportOptions::default()).unwrap();
    assert!(import.tegas.contains("007"), "{}", import.tegas);
    assert!(import.tegas.contains("{money sum}"), "{}", import.tegas);
    assert!(import.tegas.contains("[Jumlah]{total}"), "{}", import.tegas);
}

#[test]
fn long_numbers_are_an_error_unless_allowed() {
    let text = SOURCE
        .replace("IDR 1000000 ", "IDR 1234567890123456 ")
        .replace(
            "| IDR 1500000        |\n\n## Cons",
            "| IDR 1234567890623456 |\n\n## Cons",
        );
    let text = tegas_core::format(text.as_bytes()).unwrap();
    let error = export_xlsx(text.as_bytes(), &tables_only()).unwrap_err();
    assert!(error.message.contains("15 digits"), "{error:?}");
    let allowed = ExportOptions {
        allow_long_numbers: true,
        ..tables_only()
    };
    let excel = export_xlsx(text.as_bytes(), &allowed).unwrap();
    let parts = zip::open(&excel).unwrap().parts;
    let sheet = String::from_utf8(parts["xl/worksheets/sheet1.xml"].clone()).unwrap();
    assert!(sheet.contains(">IDR 1234567890123456</t>"), "{sheet}");
}

#[test]
fn a_document_with_errors_is_not_exported() {
    let bad = SOURCE.replace("| IDR 1500000        |\n\n## Cons", "| IDR 1 |\n\n## Cons");
    let error = export_docx(bad.as_bytes(), &ExportOptions::default()).unwrap_err();
    assert!(!error.diagnostics.is_empty());
}

fn word_parts() -> Vec<(String, Vec<u8>)> {
    let word = export_docx(&source(), &ExportOptions::default()).unwrap();
    zip::open(&word).unwrap().parts.into_iter().collect()
}

fn refused(parts: &[(String, Vec<u8>)]) -> String {
    let file = zip::write(parts).unwrap();
    import_docx(&file, &ImportOptions::default())
        .unwrap_err()
        .message
}

#[test]
fn hostile_files_are_refused() {
    let mut entities = word_parts();
    for p in &mut entities {
        if p.0 == "word/document.xml" {
            p.1 = b"<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><a>&x;</a>".to_vec();
        }
    }
    assert!(refused(&entities).contains("document type"));

    let mut deep = word_parts();
    for p in &mut deep {
        if p.0 == "word/document.xml" {
            p.1 = format!("{}{}", "<a>".repeat(100_000), "</a>".repeat(100_000)).into_bytes();
        }
    }
    assert!(refused(&deep).contains("deeply"));

    let mut macros = word_parts();
    macros.push(("word/vbaProject.bin".into(), vec![1, 2, 3]));
    assert!(refused(&macros).contains("macros"));

    for name in ["../evil.xml", "/abs.xml", "a\\b.xml", "WORD/document.xml"] {
        let mut path = word_parts();
        path.push((name.into(), vec![]));
        assert!(refused(&path).contains("cannot be read"), "{name}");
    }

    let mut bomb = word_parts();
    bomb.push(("big.xml".into(), vec![0; 8 * 1024 * 1024]));
    assert!(refused(&bomb).contains("zip bomb"));

    let mut huge = word_parts();
    huge.push(("big.xml".into(), vec![0; zip::MAX_PART + 1]));
    assert!(refused(&huge).contains("too large"));

    let mut wide = word_parts();
    let many: String = (0..200_000).map(|i| format!(" a{i}=\"\"")).collect();
    for p in &mut wide {
        if p.0 == "word/document.xml" {
            p.1 = format!("<a{many}/>").into_bytes();
        }
    }
    assert!(refused(&wide).contains("attributes"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn damaged_zips_never_panic(at in any::<prop::sample::Index>(), byte in any::<u8>(), cut in any::<prop::sample::Index>()) {
        let mut file = export_docx(&source(), &embedded()).unwrap();
        let i = at.index(file.len());
        file[i] = byte;
        let _ = import_docx(&file, &ImportOptions::default());
        file.truncate(cut.index(file.len()));
        let _ = import_docx(&file, &ImportOptions::default());
    }

    #[test]
    fn damaged_parts_never_panic(which in any::<prop::sample::Index>(), at in any::<prop::sample::Index>(), insert in "[<>/\"=a-z0-9:& ]{0,12}", excel in any::<bool>()) {
        let file = if excel {
            export_xlsx(&source(), &embedded()).unwrap()
        } else {
            export_docx(&source(), &embedded()).unwrap()
        };
        let mut parts: Vec<(String, Vec<u8>)> = zip::open(&file).unwrap().parts.into_iter().collect();
        let part = which.index(parts.len());
        let data = &mut parts[part].1;
        let i = at.index(data.len().max(1)).min(data.len());
        data.splice(i..(i + insert.len() / 2).min(data.len()), insert.bytes());
        let file = zip::write(&parts).unwrap();
        if excel {
            let _ = import_xlsx(&file, &ImportOptions::default());
        } else {
            let _ = import_docx(&file, &ImportOptions::default());
        }
    }
}

#[test]
fn an_escape_in_document_text_stays_text_in_excel() {
    let text = SOURCE.replace("| Testing     |", "| `_x0041_`   |");
    let text = tegas_core::format(text.as_bytes()).unwrap();
    let excel = export_xlsx(text.as_bytes(), &embedded()).unwrap();
    let parts = zip::open(&excel).unwrap().parts;
    let sheet = String::from_utf8(parts["xl/worksheets/sheet1.xml"].clone()).unwrap();
    assert!(sheet.contains(">_x005F_x0041_</t>"), "{sheet}");
    let import = import_xlsx(&excel, &ImportOptions::default()).unwrap();
    assert!(matches!(import.source, EmbeddedSource::Match { .. }));
    assert!(import.tegas.contains("x0041"), "{}", import.tegas);
}

// Cases from the review of 2026-12-24.

const NONE_RUN: &str = "<w:t xml:space=\"preserve\">None.</w:t></w:r>";

fn word_import(part: &str, from: &str, to: &str) -> Import {
    let word = export_docx(&source(), &embedded()).unwrap();
    let changed = change(&word, part, from, to);
    import_docx(&changed, &ImportOptions::default()).unwrap()
}

/// Runs added after the text `None.`
fn after_none(added: &str) -> Import {
    word_import("word/document.xml", NONE_RUN, &format!("{NONE_RUN}{added}"))
}

fn differs(import: &Import) -> bool {
    matches!(import.source, EmbeddedSource::Differs { .. })
}

const FEE: &str = "<w:r><w:t>The fee is IDR 9.</w:t></w:r>";

fn field(instruction: &str) -> String {
    format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>{instruction}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{FEE}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>")
}

#[test]
fn text_added_in_a_field_or_an_unknown_element_is_found() {
    let ruby = "<w:r><w:ruby><w:rt><w:r><w:t>x</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>Fee IDR 9</w:t></w:r></w:rubyBase></w:ruby></w:r>";
    for added in [
        format!("<w:fldSimple w:instr=\" PAGE \">{FEE}</w:fldSimple>"),
        field(" PAGE "),
        ruby.to_string(),
        "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>QUOTE \"IDR 9\"</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>".to_string(),
        "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>QUOTE \"IDR 9\"</w:instrText></w:r>".to_string(),
        "<w:r><w:pgNum/></w:r>".to_string(),
        "<w:subDoc/>".to_string(),
    ] {
        let import = after_none(&added);
        assert!(differs(&import), "{added}");
        assert!(!import.report.dropped.is_empty(), "{added}");
    }
    assert!(after_none(&field(" PAGE ")).tegas.contains("IDR 9"));
    // A page field in a footer can carry a format that writes other words.
    let import = word_import(
        "word/footer1.xml",
        "w:instr=\" PAGE \"",
        "w:instr=\" PAGE \\# &quot;'IDR 9'&quot; \"",
    );
    assert!(differs(&import));
}

#[test]
fn text_made_invisible_in_word_is_found() {
    let main = "word/document.xml";
    let styles = "word/styles.xml";
    let rpr = format!("<w:rPr></w:rPr>{}", &NONE_RUN[..NONE_RUN.len() - 6]);
    let look = |added: &str| rpr.replace("<w:rPr></w:rPr>", &format!("<w:rPr>{added}</w:rPr>"));
    let cases = [
        (
            styles,
            "<w:rPrDefault><w:rPr>".to_string(),
            "<w:rPrDefault><w:rPr><w:vanish/>".to_string(),
        ),
        (
            styles,
            "<w:name w:val=\"Normal\"/><w:qFormat/>".to_string(),
            "<w:name w:val=\"Normal\"/><w:qFormat/><w:rPr><w:vanish/></w:rPr>".to_string(),
        ),
        (
            main,
            rpr.clone(),
            look("<w:color w:val=\"FFFFFF\"/><w:shd w:val=\"clear\" w:fill=\"FFFFFF\"/>"),
        ),
        (main, rpr.clone(), look("<w:color w:val=\"FEFEFE\"/>")),
        (
            main,
            rpr.clone(),
            look("<w:color w:val=\"000000\" w:themeColor=\"background1\"/>"),
        ),
        (
            main,
            rpr.clone(),
            look("<w:color w:val=\"000000\"/><w:highlight w:val=\"black\"/>"),
        ),
        (
            "word/theme/theme1.xml",
            "<a:dk1><a:srgbClr val=\"".to_string(),
            "<a:dk1><a:srgbClr val=\"FFFFFF\"/></a:dk1><a:x><a:srgbClr val=\"".to_string(),
        ),
    ];
    for (part, from, to) in cases {
        let word = export_docx(&source(), &embedded()).unwrap();
        let mut changed = change(&word, part, &from, &to);
        if part.contains("theme") {
            changed = change(&changed, part, "</a:dk1><a:lt1>", "</a:x><a:lt1>");
        }
        let import = import_docx(&changed, &ImportOptions::default()).unwrap();
        assert!(differs(&import), "{to}");
        assert!(
            import.report.dropped.iter().any(|d| d.contains("Hidden")),
            "{to}: {:?}",
            import.report.dropped
        );
    }
    // White text on a dark fill can be read.
    let visible = word_import(
        main,
        &rpr,
        &look("<w:color w:val=\"FFFFFF\"/><w:shd w:val=\"clear\" w:fill=\"000000\"/>"),
    );
    assert!(!visible.report.dropped.iter().any(|d| d.contains("Hidden")));
}

#[test]
fn a_change_of_text_direction_or_list_marker_is_found() {
    for tag in ["bdo", "dir"] {
        let word = export_docx(&source(), &embedded()).unwrap();
        let run = format!("<w:r><w:rPr></w:rPr>{NONE_RUN}");
        let changed = change(
            &word,
            "word/document.xml",
            &run,
            &format!("<w:{tag} w:val=\"rtl\">{run}</w:{tag}>"),
        );
        let import = import_docx(&changed, &ImportOptions::default()).unwrap();
        assert!(differs(&import), "{tag}");
    }
    let listed = SOURCE.replace("\nNone.\n", "\n- None.\n");
    let listed = tegas_core::format(listed.as_bytes()).unwrap();
    let word = export_docx(listed.as_bytes(), &embedded()).unwrap();
    let changed = change(
        &word,
        "word/numbering.xml",
        "w:val=\"\u{2022}\"",
        "w:val=\"IDR 9\"",
    );
    assert!(differs(
        &import_docx(&changed, &ImportOptions::default()).unwrap()
    ));
}

/// A workbook made by hand.
fn workbook(shared: &str, styles: &str, sheet: &str) -> Vec<u8> {
    let ns = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
    let export = export_xlsx(&source(), &tables_only()).unwrap();
    let mut parts = zip::open(&export).unwrap().parts;
    let sst = format!("<sst {ns}>{shared}</sst>");
    parts.insert("xl/sharedStrings.xml".into(), sst.into_bytes());
    let sheet = format!("<worksheet {ns}>{sheet}</worksheet>");
    parts.insert("xl/worksheets/sheet1.xml".into(), sheet.into_bytes());
    if !styles.is_empty() {
        parts.insert(
            "xl/styles.xml".into(),
            format!("<styleSheet {ns}>{styles}</styleSheet>").into_bytes(),
        );
    }
    let rels = String::from_utf8(parts["xl/_rels/workbook.xml.rels"].clone()).unwrap();
    let rels = rels.replace("</Relationships>", "<Relationship Id=\"rId99\" Type=\"x/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>");
    parts.insert("xl/_rels/workbook.xml.rels".into(), rels.into_bytes());
    zip::write(&parts.into_iter().collect::<Vec<_>>()).unwrap()
}

fn too_large(file: &[u8]) {
    let error = import_xlsx(file, &ImportOptions::default())
        .map(|i| i.tegas.len())
        .unwrap_err();
    assert!(error.message.contains("too"), "{error}");
}

#[test]
fn text_used_many_times_does_not_fill_the_memory() {
    // Text that does not pack well, so that the zip limits pass.
    let long: String = (0u32..32_000)
        .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26))
        .collect();
    let cells: String = (1..=3000)
        .map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"s\"><v>0</v></c></row>"))
        .collect();
    too_large(&workbook(
        &format!("<si><t>{long}</t></si>"),
        "",
        &format!("<sheetData>{cells}</sheetData>"),
    ));
}

#[test]
fn a_sparse_sheet_does_not_fill_the_memory() {
    let mut cells =
        String::from("<row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"GR1\"><v>1</v></c></row>");
    for r in 2..=20_000 {
        cells.push_str(&format!(
            "<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c></row>"
        ));
    }
    too_large(&workbook(
        "",
        "",
        &format!("<sheetData>{cells}</sheetData>"),
    ));
}

#[test]
fn a_sparse_word_table_does_not_fill_the_memory() {
    let cell = "<w:tc><w:p/></w:tc>";
    let table = format!(
        "<w:tbl><w:tr>{}</w:tr>{}</w:tbl></w:body>",
        cell.repeat(200),
        format!("<w:tr>{cell}</w:tr>").repeat(10_000)
    );
    let mut parts = word_parts();
    let part = parts
        .iter_mut()
        .find(|p| p.0 == "word/document.xml")
        .unwrap();
    part.1 = String::from_utf8(part.1.clone())
        .unwrap()
        .replace("</w:body>", &table)
        .into_bytes();
    assert!(refused(&parts).contains("too"));
}

/// Fails if the work takes far longer than it should.
fn quickly(what: &str, work: impl FnOnce()) {
    let start = std::time::Instant::now();
    work();
    let took = start.elapsed();
    assert!(took.as_secs() < 8, "{what} took {took:?}");
}

#[test]
fn repeated_parts_and_marks_are_read_in_linear_time() {
    // Stored once, but named by many relationships.
    let mut parts = word_parts();
    let lines: String = (0..2000)
        .map(|i| format!("<w:p><w:r><w:t>line {i}</w:t></w:r></w:p>"))
        .collect();
    for p in &mut parts {
        let text = String::from_utf8_lossy(&p.1).into_owned();
        if p.0 == "word/header1.xml" {
            p.1 = text
                .replace("</w:hdr>", &format!("{lines}</w:hdr>"))
                .into_bytes();
        }
        if p.0 == "word/_rels/document.xml.rels" {
            let many: String = (0..3000)
                .map(|i| {
                    format!("<Relationship Id=\"h{i}\" Type=\"x/header\" Target=\"header1.xml\"/>")
                })
                .collect();
            p.1 = text
                .replace("</Relationships>", &format!("{many}</Relationships>"))
                .into_bytes();
        }
    }
    let file = zip::write(&parts).unwrap();
    quickly("headers", || {
        drop(import_docx(&file, &ImportOptions::default()))
    });

    // Many runs that join into one.
    let mut parts = word_parts();
    let runs = "<w:r><w:t>word </w:t></w:r>".repeat(60_000);
    let part = parts
        .iter_mut()
        .find(|p| p.0 == "word/document.xml")
        .unwrap();
    part.1 = String::from_utf8(part.1.clone())
        .unwrap()
        .replace("</w:body>", &format!("<w:p>{runs}</w:p></w:body>"))
        .into_bytes();
    let file = zip::write(&parts).unwrap();
    quickly("runs", || {
        drop(import_docx(&file, &ImportOptions::default()))
    });

    let merges: String = (0..60_000)
        .map(|i| format!("<mergeCell ref=\"A{i}:B{i}\"/>"))
        .collect();
    let file = workbook(
        "",
        "",
        &format!("<sheetData/><mergeCells>{merges}</mergeCells>"),
    );
    quickly("merges", || {
        drop(import_xlsx(&file, &ImportOptions::default()))
    });

    let columns: String = (0..100_000)
        .map(|i| format!("<col min=\"{0}\" max=\"{0}\" hidden=\"1\"/>", i + 10))
        .collect();
    let cells: String = (1..=50_000)
        .map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c></row>"))
        .collect();
    let file = workbook(
        "",
        "",
        &format!("<cols>{columns}</cols><sheetData>{cells}</sheetData>"),
    );
    quickly("columns", || {
        drop(import_xlsx(&file, &ImportOptions::default()))
    });
}

#[test]
fn text_that_points_many_times_at_one_thing_is_limited() {
    // A long address used by many links.
    let mut parts = word_parts();
    let links =
        "<w:hyperlink r:id=\"big\"><w:r><w:t>x</w:t></w:r></w:hyperlink><w:r><w:t>y</w:t></w:r>"
            .repeat(2000);
    let address: String = (0u32..100_000)
        .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26))
        .collect();
    for p in &mut parts {
        let text = String::from_utf8_lossy(&p.1).into_owned();
        if p.0 == "word/document.xml" {
            p.1 = text
                .replace("</w:body>", &format!("<w:p>{links}</w:p></w:body>"))
                .into_bytes();
        }
        if p.0 == "word/_rels/document.xml.rels" {
            p.1 = text.replace("</Relationships>", &format!("<Relationship Id=\"big\" Type=\"x/hyperlink\" TargetMode=\"External\" Target=\"https://shop.example/{address}\"/></Relationships>")).into_bytes();
        }
    }
    assert!(refused(&parts).contains("too"));
}

fn excel_changed(part: &str, from: &str, to: &str) -> String {
    let excel = export_xlsx(&source(), &embedded()).unwrap();
    let changed = change(&excel, part, from, to);
    differences(import_xlsx(&changed, &ImportOptions::default()).unwrap())
}

#[test]
fn text_made_invisible_in_excel_is_found() {
    let styles = "xl/styles.xml";
    for (from, to) in [
        ("<color theme=\"1\"/>", "<color rgb=\"FFFFFFFF\"/>"),
        ("<color theme=\"1\"/>", "<color theme=\"0\"/>"),
        ("<color theme=\"1\"/>", "<color indexed=\"9\"/>"),
        ("<sz val=\"11\"/>", "<sz val=\"1\"/>"),
    ] {
        let found = excel_changed(styles, from, to);
        assert!(found.contains("cannot be seen"), "{to}: {found}");
    }
    let found = excel_changed(
        "xl/worksheets/sheet1.xml",
        "workbookViewId=\"0\"",
        "workbookViewId=\"0\" showZeros=\"0\"",
    );
    assert!(found.contains("zero"), "{found}");
}

#[test]
fn a_format_that_shows_something_else_is_found() {
    let percent = SOURCE
        .replace("IDR 1000000 ", "2.5% ")
        .replace("{money sum}", "{text}")
        .replace("| IDR 500000 ", "| 1% ")
        .replace("| IDR 1500000        |\n\n## Cons", "|        |\n\n## Cons");
    let percent = tegas_core::format(
        percent
            .replace("| [Jumlah]{total} |         |        |\n", "")
            .replace("{text}          |", "{percent}|")
            .as_bytes(),
    )
    .unwrap();
    let percent = percent.replace("Amount {text}", "Amount {percent}");
    let excel = export_xlsx(percent.as_bytes(), &embedded()).unwrap();
    let changed = change(&excel, "xl/styles.xml", "#,##0.0%", "#,##0.0\\%");
    differences(import_xlsx(&changed, &ImportOptions::default()).unwrap());

    let excel = export_xlsx(&source(), &embedded()).unwrap();
    let changed = change(
        &excel,
        "xl/styles.xml",
        "&quot;Rp &quot;#,##0",
        "&quot;Rp #,##0&quot;",
    );
    differences(import_xlsx(&changed, &ImportOptions::default()).unwrap());
}

#[test]
fn a_match_says_that_pictures_are_not_proven() {
    let text = SOURCE.replace("\nNone.\n", "\n![A square](square.png)\n");
    let text = tegas_core::format(text.as_bytes()).unwrap();
    let files = vec![(
        "square.png".to_string(),
        include_bytes!("data/picture.png").to_vec(),
    )];
    let options = ExportOptions {
        files: &files,
        ..embedded()
    };
    let word = export_docx(text.as_bytes(), &options).unwrap();
    match import_docx(&word, &ImportOptions::default())
        .unwrap()
        .source
    {
        EmbeddedSource::Match { not_compared, .. } => assert!(
            not_compared.iter().any(|n| n.contains("Pictures")),
            "{not_compared:?}"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_total_over_a_value_written_as_text_is_not_a_formula() {
    let text = SOURCE
        .replace("IDR 1000000 ", "IDR 1234567890123456 ")
        .replace("IDR 500000 ", "IDR -1234567890123000 ")
        .replace(
            "| IDR 1500000        |\n\n## Cons",
            "| IDR 456 |\n\n## Cons",
        );
    let text = tegas_core::format(text.as_bytes()).unwrap();
    let options = ExportOptions {
        allow_long_numbers: true,
        ..tables_only()
    };
    let excel = export_xlsx(text.as_bytes(), &options).unwrap();
    let parts = zip::open(&excel).unwrap().parts;
    let sheet = String::from_utf8(parts["xl/worksheets/sheet1.xml"].clone()).unwrap();
    assert!(!sheet.contains("<f>"), "{sheet}");
    assert!(sheet.contains("<v>456</v>"), "{sheet}");
}

#[test]
fn excel_needs_leave_to_drop_content() {
    let error = export_xlsx(&source(), &ExportOptions::default()).unwrap_err();
    assert!(error.message.contains("tables only"), "{error}");
    let only = "---\nformat: 1\nprofile: config@1.0\ntitle: Tables\n---\n\n## One {data}\n\n| Key | Type  | Value | Note |\n|-----|-------|-------|------|\n| a   | count | 1     |      |\n";
    let only = tegas_core::format(only.as_bytes()).unwrap();
    export_xlsx(only.as_bytes(), &ExportOptions::default()).unwrap();
}

#[test]
fn a_long_sheet_name_is_cut_by_what_excel_counts() {
    let text = SOURCE.replace(
        "## Decision",
        &format!("## Decision\n\n### {}", "\u{1F600}".repeat(31)),
    );
    let text = tegas_core::format(text.as_bytes()).unwrap();
    let excel = export_xlsx(text.as_bytes(), &tables_only()).unwrap();
    let parts = zip::open(&excel).unwrap().parts;
    let book = String::from_utf8(parts["xl/workbook.xml"].clone()).unwrap();
    let name = book
        .split("<sheet name=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert!(name.encode_utf16().count() <= 31, "{name}");
}

#[test]
fn a_line_break_in_word_code_stays_a_line_break() {
    let mut parts = word_parts();
    let code = "<w:p><w:pPr><w:pStyle w:val=\"TegasCode\"/></w:pPr><w:r><w:t>a</w:t><w:br/><w:t>```</w:t><w:br w:type=\"textWrapping\"/><w:t>## Injected</w:t></w:r></w:p></w:body>";
    let part = parts
        .iter_mut()
        .find(|p| p.0 == "word/document.xml")
        .unwrap();
    part.1 = String::from_utf8(part.1.clone())
        .unwrap()
        .replace("</w:body>", code)
        .into_bytes();
    let import = import_docx(&zip::write(&parts).unwrap(), &ImportOptions::default()).unwrap();
    assert!(
        import.tegas.contains("````\na\n```\n## Injected\n````"),
        "{}",
        import.tegas
    );
}

#[test]
fn what_a_word_code_block_cannot_hold_is_said() {
    let mut parts = word_parts();
    let code = "<w:p><w:pPr><w:pStyle w:val=\"TegasCode\"/></w:pPr><w:r><w:t xml:space=\"preserve\">pay 5 </w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r><w:hyperlink w:anchor=\"terms\"><w:r><w:rPr><w:strike/></w:rPr><w:t>now</w:t></w:r></w:hyperlink></w:p></w:body>";
    let part = parts
        .iter_mut()
        .find(|p| p.0 == "word/document.xml")
        .unwrap();
    part.1 = String::from_utf8(part.1.clone())
        .unwrap()
        .replace("</w:body>", code)
        .into_bytes();
    let import = import_docx(&zip::write(&parts).unwrap(), &ImportOptions::default()).unwrap();
    assert!(
        import.tegas.contains("```\npay 5 now\n```"),
        "{}",
        import.tegas
    );
    let dropped = import.report.dropped.join("\n");
    for wanted in [
        "Hidden text was left out",
        "A link was left out: #terms",
        "Struck-out text",
    ] {
        assert!(dropped.contains(wanted), "{wanted}\n{dropped}");
    }
}

/// The import of the file with content added to the last paragraph, and with a
/// link added to the relationships.
fn linked(added: &str) -> String {
    let word = export_docx(&source(), &embedded()).unwrap();
    let word = change(
        &word,
        "word/document.xml",
        NONE_RUN,
        &format!("{NONE_RUN}{added}"),
    );
    let rel = "<Relationship Id=\"rIdX\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://client.example/offer\" TargetMode=\"External\"/></Relationships>";
    let word = change(
        &word,
        "word/_rels/document.xml.rels",
        "</Relationships>",
        rel,
    );
    let import = import_docx(&word, &ImportOptions::default()).unwrap();
    import.report.dropped.join("\n")
}

#[test]
fn a_lost_link_of_a_word_picture_or_formula_is_said() {
    let picture = |inside: &str| {
        format!("<w:r><w:drawing><wp:inline xmlns:wp=\"urn:wp\" xmlns:a=\"urn:a\"><wp:docPr id=\"1\" name=\"p\" descr=\"logo\">{inside}</wp:docPr></wp:inline></w:drawing></w:r>")
    };
    let around = |inside: &str| format!("<w:hyperlink r:id=\"rIdX\">{inside}</w:hyperlink>");
    let wanted = "the link of a picture: https://client.example/offer";
    for added in [
        around(&picture("")),
        picture("<a:hlinkClick r:id=\"rIdX\"/>"),
    ] {
        let dropped = linked(&added);
        assert!(dropped.contains(wanted), "{added}\n{dropped}");
    }
    let formula = "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x</m:t></m:r></m:oMath>";
    let dropped = linked(&around(formula));
    assert!(
        dropped.contains("A link was left out: https://client.example/offer"),
        "{dropped}"
    );
    for (added, wanted) in [
        (
            "<w:hyperlink r:id=\"rIdNone\"><w:r><w:t>y</w:t></w:r></w:hyperlink>",
            "a link whose address is missing",
        ),
        (
            "<w:hyperlink r:id=\"rIdX\" w:tooltip=\"until May\"><w:r><w:t>y</w:t></w:r></w:hyperlink>",
            "the title of a link: until May",
        ),
        (
            "<w:hyperlink r:id=\"rIdX\" w:anchor=\"price\"><w:r><w:t>y</w:t></w:r></w:hyperlink>",
            "the place inside a linked page: price",
        ),
    ] {
        let dropped = linked(added);
        assert!(dropped.contains(wanted), "{wanted}\n{dropped}");
    }
}

#[test]
fn what_else_a_word_picture_or_footer_loses_is_said() {
    let dropped = linked("<w:r><w:drawing><wp:inline xmlns:wp=\"urn:wp\" xmlns:a=\"urn:a\"><wp:docPr id=\"1\" name=\"p\" title=\"June view\"><a:hlinkClick r:id=\"rIdNone\" tooltip=\"old list\"/></wp:docPr></wp:inline></w:drawing></w:r>");
    for wanted in [
        "the title of a picture: June view",
        "the title of a link: old list",
        "a link whose address is missing",
    ] {
        assert!(dropped.contains(wanted), "{wanted}\n{dropped}");
    }
    let dropped = linked("<w:hyperlink r:id=\"rIdX\"><w:r><w:pict/></w:r></w:hyperlink>");
    let wanted = "the link of a picture: https://client.example/offer";
    assert!(dropped.contains(wanted), "{dropped}");
    let import = word_import(
        "word/footer1.xml",
        "</w:p>",
        "<w:hyperlink w:anchor=\"terms\"><w:r><w:t>Terms</w:t></w:r></w:hyperlink></w:p>",
    );
    let dropped = import.report.dropped.join("\n");
    assert!(dropped.contains("link in a footer: #terms"), "{dropped}");
}

#[test]
fn many_link_definitions_are_read_in_linear_time() {
    // Each is unused, and every second one is used as well.
    let unused: String = (0..100_000).map(|i| format!("[u{i}]: h\n")).collect();
    let links: String = (0..100_000).map(|i| format!("[a{i}] ")).collect();
    let used: String = (0..100_000).map(|i| format!("[a{i}]: h\n")).collect();
    for text in [unused, format!("{links}\n\n{used}")] {
        quickly("definitions", || {
            drop(import_md(text.as_bytes()));
        });
    }
}

#[test]
fn a_lost_link_in_a_skipped_part_of_a_word_file_is_said() {
    let link = "<w:hyperlink r:id=\"rIdX\"><w:r><w:t>offer</w:t></w:r></w:hyperlink>";
    let textbox = format!(
        "<w:r><w:drawing><w:txbxContent><w:p>{link}</w:p></w:txbxContent></w:drawing></w:r>"
    );
    let shape = "<w:r><mc:AlternateContent xmlns:mc=\"urn:mc\"><mc:Choice><w:drawing><wp:anchor xmlns:wp=\"urn:wp\" xmlns:a=\"urn:a\"><wp:docPr id=\"1\" name=\"s\"><a:hlinkClick r:id=\"rIdX\"/></wp:docPr></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r>";
    let old = format!(
        "<w:r><w:pict><v:textbox xmlns:v=\"urn:v\"><w:txbxContent><w:p>{link}</w:p></w:txbxContent></v:textbox></w:pict></w:r>"
    );
    for added in [textbox.as_str(), shape, old.as_str()] {
        let dropped = linked(added);
        assert!(
            dropped.contains("https://client.example/offer"),
            "{added}\n{dropped}"
        );
    }
    // A table inside a table.
    let shape = "<w:r><w:pict><v:shape xmlns:v=\"urn:v\" href=\"https://client.example/map\"/></w:pict></w:r>";
    let inner = format!("<w:tbl><w:tr><w:tc><w:p>{link}{shape}</w:p></w:tc></w:tr></w:tbl>");
    // The paragraph with `None.` stays first, and a table follows it.
    let dropped = linked(&format!(
        "</w:p><w:tbl><w:tr><w:tc>{inner}<w:p/></w:tc></w:tr></w:tbl><w:p>"
    ));
    for wanted in ["https://client.example/offer", "https://client.example/map"] {
        assert!(dropped.contains(wanted), "{wanted}\n{dropped}");
    }
}
