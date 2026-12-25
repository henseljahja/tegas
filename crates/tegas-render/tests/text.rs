//! LaTeX and Markdown of hostile text. CI also compiles the `.tex`.

use tegas_render::{render_latex, render_markdown, Attachments};
use tegas_theme::Theme;

const HOSTILE: &str = include_str!("latex/hostile.tegas");

fn parts() -> (tegas_core::Report, Theme, Attachments) {
    let mut files = Attachments::new();
    files.insert("pic.png".into(), include_bytes!("latex/pic.png").to_vec());
    let names = vec!["pic.png".to_string()];
    let report = tegas_core::check(
        HOSTILE.as_bytes(),
        &tegas_core::Options {
            attachments: &names,
            ..Default::default()
        },
    );
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let id = tegas_theme::DEFAULT_THEME;
    let theme = Theme::parse(id, tegas_theme::builtin_theme(id).unwrap()).unwrap();
    (report, theme, files)
}

/// The names of the commands, each one that is not escaped.
fn commands(tex: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut rest = tex;
    while let Some(at) = rest.find('\\') {
        rest = &rest[at + 1..];
        let length = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        out.insert(rest[..length].to_string());
        rest = &rest[length.max(rest.chars().next().map_or(0, char::len_utf8))..];
    }
    out
}

#[test]
fn hostile_text_adds_no_latex_command() {
    let (report, theme, files) = parts();
    let made = render_latex(&report, &theme, &files).unwrap();
    let used = commands(&made.tex);
    for name in ["input", "write", "immediate", "csname", "catcode", "def"] {
        assert!(!used.contains(name), "\\{name} is in\n{}", made.tex);
    }
    // Not command names, so `commands` cannot see them.
    assert!(!made.tex.contains(r"\item["), "{}", made.tex);
    assert!(!made.tex.contains(r"\end{verbatim"), "{}", made.tex);
    assert_eq!(made.tex.matches(r"\end{document}").count(), 1);
    assert!(!made.tex.contains("verbatim}"));
    assert!(!made.tex.contains("^^"));
    assert_eq!(made.files.len(), 1);
    assert!(made.tex.contains(&format!("]{{{}}}", made.files[0].0)));
}

#[test]
fn a_gif_stops_latex() {
    let (report, theme, mut files) = parts();
    files.insert("pic.png".into(), b"GIF89a\x02\x00\x02\x00".to_vec());
    let error = render_latex(&report, &theme, &files).err().unwrap();
    assert!(error.to_string().contains("GIF"), "{error}");
}

#[test]
fn hostile_text_adds_no_markdown_or_html() {
    let (report, theme, _) = parts();
    let text = render_markdown(&report, &theme).unwrap();
    // Outside code, every `<` is escaped.
    let mut fence = None;
    for line in text.lines() {
        let ticks = line.trim_start().bytes().take_while(|&b| b == b'`').count();
        match fence {
            Some(open) if ticks >= open => fence = None,
            Some(_) => {}
            None if ticks >= 3 => fence = Some(ticks),
            None => {
                let outside: String = line.split('`').step_by(2).collect();
                for (at, _) in outside.match_indices('<') {
                    assert!(outside[..at].ends_with('\\'), "{line}");
                }
            }
        }
    }
    assert!(text.contains("\\<script\\>"), "{text}");
    assert!(text.contains("````\n\\end{verbatim}"), "{text}");
    // A `!` before a link would make a picture of it.
    assert!(text.contains("\\![x](https://a.example/x)"), "{text}");
    assert!(text.contains("(https://a.example/?a&amp;amp;b)"), "{text}");
}

/// The LaTeX of a record whose context is `body`.
fn latex(body: &str) -> Result<String, String> {
    let source = format!("---\nformat: 1\nprofile: record@1.0\ntitle: A\ndate: 2026-12-24\nowner: B\nstatus: accepted\n---\n\n## Context\n\n{body}\n\n## Decision\n\nC.\n\n## Consequences\n\nD.\n");
    let report = tegas_core::check(source.as_bytes(), &Default::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let id = tegas_theme::DEFAULT_THEME;
    let theme = Theme::parse(id, tegas_theme::builtin_theme(id).unwrap()).unwrap();
    render_latex(&report, &theme, &Attachments::new())
        .map(|made| made.tex)
        .map_err(|e| e.to_string())
}

#[test]
fn a_character_that_latex_cannot_show_stops_the_export() {
    for (body, c) in [
        ("A ✓ mark.", "✓"),
        ("Cyrillic Ж.", "Ж"),
        ("| A {text} |\n|---|\n| ✗ |", "✗"),
        ("```\n漢\n```", "漢"),
        (r"[`\text{α}`]{math}", "α"),
    ] {
        let error = latex(body).unwrap_err();
        assert!(error.contains(c), "{body}: {error}");
        assert!(error.contains("U+"), "{error}");
    }
    let fine = latex("Café — “naïve” €5.").unwrap();
    assert!(fine.contains("naïve"), "{fine}");
}

#[test]
fn formulas_use_a_font_with_every_letter() {
    let tex = latex(r"[`\mathbb{1} \mathcal{a}`]{math:block}").unwrap();
    assert!(tex.contains(r"\usepackage{unicode-math}"), "{tex}");
    assert!(
        tex.contains(r"\setmathfont{STIXTwoMath-Regular.otf}"),
        "{tex}"
    );
    assert!(!tex.contains("amssymb"), "{tex}");
    assert!(!latex("No maths.").unwrap().contains("unicode-math"));
}

#[test]
fn a_table_that_cannot_fit_stops_latex() {
    let table = |columns: usize, value: &str| {
        let head: String = (0..columns).map(|i| format!(" C{i} {{money}} |")).collect();
        let row = format!(" {value} |").repeat(columns);
        format!("|{head}\n|{}\n|{row}", "---|".repeat(columns))
    };
    for body in [
        table(6, "IDR 150000000"),
        table(13, "IDR 1500000"),
        table(40, "IDR 1"),
    ] {
        let error = latex(&body).unwrap_err();
        assert!(
            error.contains("too wide") && error.contains("C0"),
            "{error}"
        );
    }
    latex(&table(3, "IDR 150000000")).unwrap();
    latex(&table(5, "IDR 5")).unwrap();
    // One wide value takes room from narrow columns.
    let uneven = format!(
        "| A {{text}} | B {{text}} | C {{text}} | D {{text}} | E {{text}} |\n|---|---|---|---|---|\n| {} | b | c | d | e |",
        "x".repeat(24)
    );
    let tex = latex(&uneven).unwrap();
    let widths: Vec<&str> = tex.split("p{").skip(1).take(5).collect();
    assert!(widths[1..].iter().any(|w| *w != widths[0]), "{tex}");
    assert!(!tex.contains(r"\allowbreak"), "{tex}");
    // Long words break to fit. A money value never does.
    let words = format!(
        "| A {{text}} | B {{text}} | C {{money}} |\n|---|---|---|\n| {} | {} | IDR 150000000 |",
        "x".repeat(60),
        "y".repeat(60)
    );
    let tex = latex(&words).unwrap();
    assert!(tex.contains(r"x\allowbreak{}x"), "{tex}");
    assert!(tex.contains(r"\mbox{Rp"), "{tex}");
    assert!(!tex.contains(r"0\allowbreak{}"), "{tex}");
}

#[test]
fn short_words_of_a_latex_table_stay_whole() {
    let tex = latex(
        "| ID | Scenario | Expected | Actual | Result | Evidence | Time |\n|---|---|---|---|---|---|---|\n| WH-01 | Scan a pallet | Stock goes up | Stock goes up | blocked | labels/label-roll.png | 45 |",
    )
    .unwrap();
    // The text gets smaller first. Only the long path may break.
    assert!(
        tex.contains(r"\begingroup\small") || tex.contains(r"\begingroup\footnotesize"),
        "{tex}"
    );
    for word in ["Scenario", "Expected", "Actual", "Result", "WH-01"] {
        assert!(tex.contains(word), "{word}\n{tex}");
    }
}

/// A table with `columns` plain columns, and the cell in each.
fn text_table(columns: usize, cell: &str) -> Result<String, String> {
    let head: String = (0..columns).map(|i| format!(" C{i} |")).collect();
    let row = format!(" {cell} |").repeat(columns);
    latex(&format!("|{head}\n|{}\n|{row}", "---|".repeat(columns)))
}

#[test]
fn a_narrow_latex_cell_breaks_between_its_pieces() {
    // Each piece fits its column; together they do not.
    let tex = text_table(5, "`server.port`/`SERVER_PORT`").unwrap();
    assert!(
        tex.contains(r"\texttt{server.port}\allowbreak{}/\allowbreak{}\texttt{SERVER\_PORT}"),
        "{tex}"
    );
    let tex = text_table(4, "[IDR 150000000]{money}/kilogram").unwrap();
    assert!(tex.contains(r"}\allowbreak{}/kilogram"), "{tex}");
    // Words that fit their column get no place to break.
    let tex = text_table(2, "`a`/`b`").unwrap();
    assert!(!tex.contains("allowbreak"), "{tex}");
}

#[test]
fn text_before_a_kept_value_does_not_count_as_kept() {
    // Five values fit the page, but not five values with the text joined to them.
    text_table(5, "IDR 5").unwrap();
    text_table(4, "kilogram/[IDR 150000000]{money}").unwrap();
}

/// docs/targets/latex.md: the width is only estimated, so no formula on its own
/// line stops the export.
#[test]
fn a_wide_formula_does_not_stop_latex() {
    let words = "i".repeat(80);
    latex(&format!("[`\\text{{{words}}}`]{{math:block}}")).unwrap();
}
