//! The outputs compared between native and wasm: each sample as PDF, one with a
//! signature page, each sample as HTML, two PDFs of maths (every construct,
//! and each nesting at the limit), and why nested binomials give no PDF.
// Each test uses a part of this.
#![allow(dead_code)]

use tegas_render::{append_signature_page, render_html, render_pdf};
use tegas_theme::{builtin_theme, Theme, DEFAULT_THEME};

use crate::cases;

pub fn theme() -> Theme {
    Theme::parse(DEFAULT_THEME, builtin_theme(DEFAULT_THEME).unwrap()).unwrap()
}

pub const COUNT: usize = cases::SAMPLES.len() * 2 + 4;

/// The file name of an output.
pub fn name(index: usize) -> String {
    let n = cases::SAMPLES.len();
    if index < n {
        format!("{}.pdf", cases::SAMPLES[index].0)
    } else if index < 2 * n {
        format!("{}.html", cases::SAMPLES[index - n].0)
    } else if index == 2 * n {
        "signature-page.pdf".into()
    } else if index == 2 * n + 1 {
        "maths-constructs.pdf".into()
    } else if index == 2 * n + 2 {
        "maths-nested.pdf".into()
    } else {
        "maths-too-tall.txt".into()
    }
}

/// `None` past the last output. A failure panics, so no output is skipped.
pub fn output(index: usize) -> Option<Vec<u8>> {
    if index >= COUNT {
        return None;
    }
    let theme = theme();
    let n = cases::SAMPLES.len();
    if index == 2 * n + 3 {
        let files = cases::attachments(&[]);
        let report = cases::report(&cases::tall_document(), &files);
        let error = render_pdf(&report, &theme, &files, &cases::stamp()).unwrap_err();
        return Some(error.to_string().into_bytes());
    }
    if index > 2 * n {
        let files = cases::attachments(&[]);
        let text = if index == 2 * n + 1 {
            cases::maths_document()
        } else {
            cases::nested_document()
        };
        let report = cases::report(&text, &files);
        return Some(render_pdf(&report, &theme, &files, &cases::stamp()).unwrap());
    }
    let (_, text, files) = cases::SAMPLES[if index == 2 * n { 0 } else { index % n }];
    let files = cases::attachments(files);
    let report = cases::report(text, &files);
    let stamp = cases::stamp();
    Some(if index < n {
        render_pdf(&report, &theme, &files, &stamp).unwrap()
    } else if index < 2 * n {
        render_html(&report, &theme, &files).unwrap().into_bytes()
    } else {
        let pdf = render_pdf(&report, &theme, &files, &stamp).unwrap();
        append_signature_page(&pdf, &cases::signature_page(), &theme, &stamp).unwrap()
    })
}
