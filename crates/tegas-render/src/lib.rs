//! HTML, PDF, LaTeX and Markdown output for checked Tegas documents.
//!
//! This crate reads no files, network, clock or environment. The caller gives
//! the checked document, the theme, the attached files, the date and the id.
//! The same input gives the same bytes.
//!
//! All document text reaches the PDF engine as data, never as markup or code,
//! and is escaped in HTML.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

use sha2::{Digest, Sha256};

mod html;
mod latex;
mod latex_font;
mod markdown;
mod mathml;
mod model;
mod pdf;

pub use html::{fonts_left_out, render_html};
pub use latex::{render_latex, Latex};
pub use markdown::render_markdown;
pub use pdf::{append_signature_page, render_pdf, MAX_PDF_STREAM};

/// The attached files by the name the document uses.
pub type Attachments = BTreeMap<String, Vec<u8>>;

/// The date written into a PDF, in UTC, and the id of the document. Both come
/// from the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Any stable text that names the document, such as a hash. It is not
    /// written into the PDF; only a hash of it is.
    pub id: String,
}

/// What the signature page shows. Every text is printed exactly as given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignaturePage {
    pub title: String,
    /// The language of the texts, such as `en` or `id`.
    pub lang: Option<String>,
    /// Paragraphs before the table.
    pub intro: Vec<String>,
    /// The column names of the table of signers. Empty for no table.
    pub columns: Vec<String>,
    /// Each row has one cell for each column.
    pub rows: Vec<Vec<String>>,
    /// Name and value pairs, such as the statement hash.
    pub facts: Vec<(String, String)>,
    /// Paragraphs at the end, such as how to verify.
    pub notes: Vec<String>,
}

/// Why nothing was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The check found errors, or gave no document.
    HasErrors,
    /// The theme is not the one the document names.
    WrongTheme { wanted: String, given: String },
    /// An image is not among the attached files.
    MissingAttachment(String),
    /// An image cannot be used.
    BadImage { name: String, why: &'static str },
    /// A value cannot be printed in the locale.
    Value(tegas_theme::DisplayError),
    /// The date or the signature page is wrong.
    BadInput(&'static str),
    /// The document is too big to export as PDF.
    TooLarge(&'static str),
    /// Something does not fit on the page, so it would be cut off.
    DoesNotFit(&'static str),
    /// The LaTeX file would not show the whole document.
    Latex(String),
    /// The PDF engine refused.
    Engine(String),
    /// The PDF to add a page to cannot be read.
    Pdf(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use RenderError::*;
        match self {
            HasErrors => f.write_str("The document has errors. Fix them, then export again"),
            WrongTheme { wanted, given } => write!(
                f,
                "The document names the theme `{wanted}`, but `{given}` was given"
            ),
            MissingAttachment(name) => {
                write!(f, "The image `{name}` is not attached. Attach the file")
            }
            BadImage { name, why } => write!(f, "The image `{name}` cannot be used. {why}"),
            Value(error) => error.fmt(f),
            BadInput(why) => f.write_str(why),
            TooLarge(why) => write!(f, "The document is too big for PDF export. {why}"),
            DoesNotFit(why) => write!(f, "The PDF cannot be made without losing content. {why}"),
            Engine(why) => write!(f, "The PDF cannot be made: {why}"),
            Latex(why) => f.write_str(why),
            Pdf(why) => write!(f, "The PDF cannot be read: {why}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Raise this with every change that can give other PDF bytes for the same
/// input: the template, the code that feeds it, value display, the fonts or the
/// engine. The test `golden_pdf_layout` fails until it is raised.
const LAYOUT: u32 = 8;

/// Names what made a PDF. Another value may give other bytes for the same
/// input. It holds the layout number and a hash of the template and the fonts.
pub fn engine_version() -> String {
    let mut hash = Sha256::new();
    hash.update(pdf::TEMPLATE);
    // The list of hashes, so that a build without some of the fonts names the
    // same engine.
    hash.update(tegas_theme::FONT_SUMS);
    hash.update(pdf::SYMBOLS);
    for file in tegas_theme::MATHS.files {
        hash.update(file.bytes);
    }
    let hash: String = hash
        .finalize()
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect();
    // Not the version of the package: a new release of the program with the same
    // PDF bytes must name the same engine.
    format!("tegas-render; typst 0.15.1; lopdf 0.48.0; layout {LAYOUT} {hash}")
}

#[cfg(test)]
#[path = "../tests/common/cases.rs"]
mod cases;
