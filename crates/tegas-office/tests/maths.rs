//! Formulas go to Word as Word maths and come back.

use tegas_office::*;

/// Every construct of the subset, as import writes it or close to it. The PDF
/// tests read the same file.
const FORMULAS: &str = include_str!("../../tegas-render/tests/common/formulas.txt");

fn document(body: &str) -> Vec<u8> {
    let text = format!("---\nformat: 1\nprofile: record@1.0\ntitle: Maths\ndate: 2026-12-24\nowner: Team\nstatus: accepted\n---\n\n## Context\n\n{body}\n\n## Decision\n\nNone.\n\n## Consequences\n\nNone.\n");
    tegas_core::format(text.as_bytes()).unwrap().into_bytes()
}

fn embedded() -> ExportOptions<'static> {
    ExportOptions {
        embed_source: true,
        ..ExportOptions::default()
    }
}

fn main_part(file: &[u8]) -> String {
    let package = zip::open(file).unwrap();
    String::from_utf8(package.parts["word/document.xml"].clone()).unwrap()
}

fn with_main(file: &[u8], text: String) -> Import {
    let mut parts: Vec<(String, Vec<u8>)> = zip::open(file).unwrap().parts.into_iter().collect();
    let main = parts.iter_mut().find(|p| p.0 == "word/document.xml");
    main.unwrap().1 = text.into_bytes();
    import_docx(&zip::write(&parts).unwrap(), &ImportOptions::default()).unwrap()
}

#[test]
fn every_construct_goes_to_word_and_back() {
    for formula in FORMULAS.lines() {
        let source = document(&format!("[`{formula}`]{{math:block}}"));
        let word = export_docx(&source, &embedded()).unwrap();
        assert!(main_part(&word).contains("<m:oMathPara><m:oMath>"));
        let import = import_docx(&word, &ImportOptions::default()).unwrap();
        assert!(
            matches!(import.source, EmbeddedSource::Match { .. }),
            "{formula}: {:?}",
            import.source
        );
        // The draft has the formula, and exporting it shows the same again.
        assert!(
            import.tegas.contains("{math:block}"),
            "{formula}:\n{}\n{:?}",
            import.tegas,
            import.report.dropped
        );
        let report = tegas_core::check(import.tegas.as_bytes(), &tegas_core::Options::default());
        let wrong: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code < 1600)
            .collect();
        assert!(wrong.is_empty(), "{formula}: {wrong:?}\n{}", import.tegas);
    }
}

#[test]
fn formulas_in_text_and_tables_keep_their_place() {
    let source = document(
        "Both [`a_1`]{math} and [`\\left| x \\right|`]{math}.\n\n- [`x^2`]{math:block}\n\n\
         | F {math} | Note |\n|---|---|\n| `\\|x\\|` | see [`y`]{math} |",
    );
    let word = export_docx(&source, &embedded()).unwrap();
    let import = import_docx(&word, &ImportOptions::default()).unwrap();
    assert!(
        matches!(import.source, EmbeddedSource::Match { .. }),
        "{:?}",
        import.source
    );
    for part in [
        "Both [`a_{1}`]{math} and [`\\left|x\\right|`]{math}.",
        "- [`x^{2}`]{math:block}",
        "[`\\|x\\|`]{math}",
        "see [`y`]{math}",
    ] {
        assert!(import.tegas.contains(part), "{part}\n{}", import.tegas);
    }
}

#[test]
fn an_edited_formula_does_not_give_the_source_back() {
    let source = document("[`\\frac{a}{2} + \\sqrt{b}`]{math:block}");
    let word = export_docx(&source, &embedded()).unwrap();
    let text = main_part(&word);
    for (from, to, expect) in [
        (">2<", ">3<", "\\frac{a}{3}"),
        ("<m:f>", "<m:phant><m:e/></m:phant><m:f>", "phant"),
        (
            "<m:f>",
            "<m:f><m:fPr><m:type m:val=\"noBar\"/></m:fPr>",
            "noBar",
        ),
        (
            "<m:t xml:space=\"preserve\">a<",
            "<w:rPr><w:vanish/></w:rPr><m:t xml:space=\"preserve\">a<",
            "[hidden]",
        ),
        (
            "<m:degHide m:val=\"1\"/></m:radPr><m:deg/>",
            "<m:degHide m:val=\"1\"/></m:radPr><m:deg><m:r><m:t>3</m:t></m:r></m:deg>",
            "hidden index",
        ),
    ] {
        assert!(text.contains(from), "{from} is not in {text}");
        let import = with_main(&word, text.replacen(from, to, 1));
        match import.source {
            EmbeddedSource::Differs { differences } => {
                let all = differences.join("\n");
                assert!(all.contains(expect), "{expect}: {all}");
            }
            other => panic!("{expect}: {other:?}"),
        }
    }
}

#[test]
fn a_formula_outside_the_subset_is_reported() {
    let word = export_docx(&document("[`x`]{math:block}"), &ExportOptions::default()).unwrap();
    let text = main_part(&word).replace(
        "<m:oMath>",
        "<m:oMath><m:sPre><m:sub/><m:sup/><m:e/></m:sPre>",
    );
    let import = with_main(&word, text);
    assert!(
        import.report.dropped.iter().any(|d| d.contains("sPre")),
        "{:?}",
        import.report.dropped
    );
    assert!(!import.tegas.contains("{math"), "{}", import.tegas);
}

#[test]
fn a_spreadsheet_cell_holds_the_source() {
    let source = document("| F {math} |\n|---|\n| `=x^2` |");
    let options = ExportOptions {
        tables_only: true,
        embed_source: true,
        ..ExportOptions::default()
    };
    let excel = export_xlsx(&source, &options).unwrap();
    let import = import_xlsx(&excel, &ImportOptions::default()).unwrap();
    assert!(
        matches!(import.source, EmbeddedSource::Match { .. }),
        "{:?}",
        import.source
    );
    assert!(import.tegas.contains("=x^2"), "{}", import.tegas);
}

#[test]
fn a_cell_without_a_left_side_gets_an_unseen_one() {
    let source = document("[`\\begin{aligned} a &= b \\\\ &= c \\end{aligned}`]{math:block}");
    let word = export_docx(&source, &ExportOptions::default()).unwrap();
    // Both cells with `=`, and the empty one.
    assert_eq!(main_part(&word).matches('\u{200b}').count(), 3);
}

/// The import of a Word file whose one formula is `maths`, with `from` also
/// replaced in another part.
fn read_maths(maths: &str, part: &str, from: &str, to: &str) -> Import {
    let word = export_docx(&document("[`x`]{math:block}"), &ExportOptions::default()).unwrap();
    let mut parts: Vec<(String, Vec<u8>)> = zip::open(&word).unwrap().parts.into_iter().collect();
    for (name, bytes) in &mut parts {
        let mut text = String::from_utf8_lossy(bytes).into_owned();
        if name == "word/document.xml" {
            let start = text.find("<m:oMath>").unwrap() + "<m:oMath>".len();
            let end = text.find("</m:oMath>").unwrap();
            text.replace_range(start..end, maths);
        } else if name != part {
            continue;
        }
        if name == part {
            assert!(text.contains(from), "{from}");
            text = text.replacen(from, to, 1);
        }
        *bytes = text.into_bytes();
    }
    import_docx(&zip::write(&parts).unwrap(), &ImportOptions::default()).unwrap()
}

fn read(maths: &str) -> Import {
    read_maths(maths, "", "", "")
}

fn r(text: &str) -> String {
    format!("<m:r><m:t xml:space=\"preserve\">{text}</m:t></m:r>")
}

fn has(import: &Import, formula: &str) {
    let wanted = format!("[`{formula}`]{{math:block}}");
    assert!(
        import.tegas.contains(&wanted),
        "{wanted}\n{}\n{:?}",
        import.tegas,
        import.report.dropped
    );
}

#[test]
fn an_alignment_mark_inside_a_run_is_not_a_sign() {
    let import = read(&format!("<m:eqArr><m:e>{}</m:e></m:eqArr>", r("a&amp;=b")));
    has(&import, r"\begin{aligned}a&=b\end{aligned}");
}

#[test]
fn a_space_between_digits_is_kept() {
    has(&read(&r("2 3")), r"2\,3");
    has(&read(&format!("{}{}", r("2 "), r("3"))), r"2\,3");
    has(&read(&r("a + 3")), "a+3");
}

#[test]
fn a_limit_is_read_only_where_the_subset_has_one() {
    for (tag, base) in [("limLow", "x"), ("limUpp", "x"), ("limLow", "AB")] {
        let import = read(&format!(
            "<m:{tag}><m:e>{}</m:e><m:lim>{}</m:lim></m:{tag}>",
            r(base),
            r("n")
        ));
        assert!(!import.tegas.contains("{math:block}"), "{}", import.tegas);
        let dropped = import.report.dropped.join("\n");
        assert!(dropped.contains("limit"), "{dropped}");
    }
    let sum = format!(
        "<m:limUpp><m:e><m:limLow><m:e>{}</m:e><m:lim>{}</m:lim></m:limLow></m:e><m:lim>{}</m:lim></m:limUpp>",
        r("∑"),
        r("i"),
        r("n")
    );
    has(&read(&sum), r"\sum _{i}^{n}");
}

#[test]
fn a_bracket_in_the_index_of_a_root_stays_inside() {
    let root = format!(
        "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
        r("[2]"),
        r("x")
    );
    has(&read(&root), r"\sqrt[{[2]}]{x}");
}

#[test]
fn a_matrix_is_aligned_only_when_its_columns_alternate() {
    let matrix = |sides: &[&str]| {
        let columns: String = sides
            .iter()
            .map(|s| {
                format!(
                    "<m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{s}\"/></m:mcPr></m:mc>"
                )
            })
            .collect();
        let cells: String = sides
            .iter()
            .map(|_| format!("<m:e>{}</m:e>", r("a")))
            .collect();
        format!("<m:m><m:mPr><m:mcs>{columns}</m:mcs></m:mPr><m:mr>{cells}</m:mr></m:m>")
    };
    has(
        &read(&matrix(&["right", "right"])),
        r"\begin{matrix}a&a\end{matrix}",
    );
    has(
        &read(&matrix(&["right", "left"])),
        r"\begin{aligned}a&a\end{aligned}",
    );
}

#[test]
fn a_struck_or_style_hidden_formula_is_not_the_same() {
    let source = document("[`a+b`]{math:block}");
    let word = export_docx(&source, &embedded()).unwrap();
    let text = main_part(&word);
    let from = "<m:t xml:space=\"preserve\">a<";
    assert!(text.contains(from));
    let marked = |look: &str| text.replacen(from, &format!("<w:rPr>{look}</w:rPr>{from}"), 1);
    let struck = with_main(&word, marked("<w:strike/>"));
    assert!(
        !matches!(struck.source, EmbeddedSource::Match { .. }),
        "{:?}",
        struck.source
    );
    let dropped = struck.report.dropped.join("\n");
    assert!(dropped.contains("Struck-out text"), "{dropped}");

    // A character style that hides.
    let mut parts: Vec<(String, Vec<u8>)> = zip::open(&word).unwrap().parts.into_iter().collect();
    for (name, bytes) in &mut parts {
        let mut part = String::from_utf8_lossy(bytes).into_owned();
        match name.as_str() {
            "word/document.xml" => part = marked("<w:rStyle w:val=\"Gone\"/>"),
            "word/styles.xml" => {
                part = part.replace(
                    "</w:styles>",
                    "<w:style w:type=\"character\" w:styleId=\"Gone\"><w:name w:val=\"Gone\"/><w:rPr><w:vanish/></w:rPr></w:style></w:styles>",
                )
            }
            _ => continue,
        }
        *bytes = part.into_bytes();
    }
    let hidden = import_docx(&zip::write(&parts).unwrap(), &ImportOptions::default()).unwrap();
    assert!(
        !matches!(hidden.source, EmbeddedSource::Match { .. }),
        "{:?}",
        hidden.source
    );
    let dropped = hidden.report.dropped.join("\n");
    assert!(dropped.contains("Hidden text"), "{dropped}");
}
