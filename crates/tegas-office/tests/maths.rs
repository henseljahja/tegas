//! Formulas go to Word as Word maths and come back.

use tegas_office::*;

/// Every construct of the subset, as import writes it or close to it.
const FORMULAS: &[&str] = &[
    r"E = mc^2 - 3.5*x/2",
    r"\alpha \varepsilon \Gamma \infty \partial \to \le \Vert \{ \} \% \# \_ \& \$ a|b",
    r"\frac{a+1}{2} + \sqrt{x} + \sqrt[3]{8} + \binom{n}{k}",
    r"\sum_{i=1}^{n} i^2 \prod_k \int_0^1 x\,dx \oint_C \bigcup_i \bigcap^n",
    r"\lim_{n \to \infty} a_n \max_x f \sin x \operatorname{rank} A",
    r"f'(x) + y''^2_0 + {}^{14}C + x_{i_j}",
    r"\left( \frac{a}{b} \right] \left\{ x \right. \left. x \right| \left\langle y \right\rangle \left\Vert z \right\Vert",
    r"\mathbb{R2} \mathcal{AB} \mathbf{v1} \mathrm{d} \mathrm{AB} \text{if café 100\%} x",
    r"\hat{x} \bar{y} \vec{v} \tilde{n} \dot{q} \ddot{q} \overline{AB} \underline{x+y}",
    r"a \, b \; c \quad d \qquad e",
    r"\begin{matrix} a & b \\ c & d \end{matrix} \begin{pmatrix} 1 \end{pmatrix} \begin{bmatrix} & 1 \end{bmatrix}",
    r"\begin{Bmatrix} 1 \end{Bmatrix} \begin{vmatrix} 1 \end{vmatrix} \begin{Vmatrix} 1 \end{Vmatrix}",
    r"|x| = \begin{cases} x & x \ge 0 \\ -x & \text{otherwise} \end{cases}",
    r"\begin{aligned} a &= b & c &= d \\ e &= f & g &= h \end{aligned}",
];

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
    for formula in FORMULAS {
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
