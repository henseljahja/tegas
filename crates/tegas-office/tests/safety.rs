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
    let excel = export_xlsx(&source(), &ExportOptions::default()).unwrap();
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
    let error = export_xlsx(text.as_bytes(), &ExportOptions::default()).unwrap_err();
    assert!(error.message.contains("15 digits"), "{error:?}");
    let allowed = ExportOptions {
        allow_long_numbers: true,
        ..ExportOptions::default()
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
