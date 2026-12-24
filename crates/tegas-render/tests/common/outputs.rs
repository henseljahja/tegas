//! The outputs compared between native and wasm: each sample as PDF, one with a
//! signature page, and each sample as HTML.
// Each test uses a part of this.
#![allow(dead_code)]

use tegas_render::{append_signature_page, render_html, render_pdf};
use tegas_theme::{builtin_theme, Theme, DEFAULT_THEME};

use crate::cases;

pub fn theme() -> Theme {
    Theme::parse(DEFAULT_THEME, builtin_theme(DEFAULT_THEME).unwrap()).unwrap()
}

pub const COUNT: usize = cases::SAMPLES.len() * 2 + 1;

/// `None` past the last output. A failure panics, so no output is skipped.
pub fn output(index: usize) -> Option<Vec<u8>> {
    if index >= COUNT {
        return None;
    }
    let theme = theme();
    let n = cases::SAMPLES.len();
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
