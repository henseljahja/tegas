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
    for name in [
        "input",
        "write",
        "item[",
        "end{verbatim}",
        "immediate",
        "csname",
        "catcode",
        "def",
    ] {
        assert!(!used.contains(name), "\\{name} is in\n{}", made.tex);
    }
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
}
