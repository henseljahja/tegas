//! The default style gives the bytes that were recorded before the other
//! styles were made.

use sha2::{Digest, Sha256};
use tegas_render::{render_html, render_latex, render_markdown, Attachments, SignaturePage, Stamp};

#[path = "common/cases.rs"]
mod cases;
#[path = "common/outputs.rs"]
mod outputs;

fn line(bytes: &[u8], name: &str) -> String {
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{hash}  {name}\n")
}

#[test]
fn the_default_style_gives_the_recorded_bytes() {
    let mut found: String = (0..outputs::DEFAULT)
        .map(|i| line(&outputs::output(i).unwrap(), &outputs::name(i)))
        .collect();
    let theme = outputs::theme();
    let files = cases::attachments(&[]);
    let report = cases::report(&cases::maths_document(), &files);
    let html = render_html(&report, &theme, &files).unwrap();
    found += &line(html.as_bytes(), "maths-constructs.html");
    for (name, report, files) in cases::samples() {
        let markdown = render_markdown(&report, &theme).unwrap();
        found += &line(markdown.as_bytes(), &format!("{name}.md"));
        let latex = render_latex(&report, &theme, &files).unwrap();
        found += &line(latex.tex.as_bytes(), &format!("{name}.tex"));
    }
    // Only for a change that is meant to alter the default output.
    if std::env::var_os("TEGAS_BLESS").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/default-style.sha256"
        );
        std::fs::write(path, &found).unwrap();
    }
    let recorded = include_str!("golden/default-style.sha256");
    for (now, then) in found.lines().zip(recorded.lines()) {
        assert_eq!(now, then);
    }
    assert_eq!(found, recorded);
}
