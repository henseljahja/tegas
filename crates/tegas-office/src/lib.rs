//! Word (.docx) and Excel (.xlsx) output and import for Tegas documents.
//!
//! This crate reads no files, network, clock or environment. The caller gives
//! the bytes. What each target cannot express is listed in `README.md`.
//!
//! Export needs a document without errors. Import is extraction: it gives a
//! draft in Tegas text, a report of what was guessed or dropped, and it always
//! needs a person to confirm it. An embedded source is only handed back when
//! it shows the same content as the file.

#![forbid(unsafe_code)]

mod compare;
mod docx;
mod draft;
mod embed;
mod guess;
mod ink;
mod limits;
mod omml;
mod read_docx;
mod read_md;
mod read_xlsx;
mod render;
mod xlsx;
mod xml;
pub mod zip;

use std::fmt;

use tegas_core::ast::BlockKind;
use tegas_core::diag::Diagnostic;

/// What export is given besides the source.
#[derive(Clone, Copy)]
pub struct ExportOptions<'a> {
    /// Gives the bytes of the profile `name@version`.
    pub profiles: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Gives the bytes of the theme `name@version`.
    pub themes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// The attached files: the path used in the document, and the bytes.
    pub files: &'a [(String, Vec<u8>)],
    /// Put the source inside the file. Off by default. Anyone who gets the
    /// file can then read the whole source, also what the file does not show.
    pub embed_source: bool,
    /// Excel only: write a number with more than 15 digits as text. Without
    /// this such a number is an error.
    pub allow_long_numbers: bool,
    /// Excel only: write the tables and leave out everything else. Without
    /// this, a document with other content is an error.
    pub tables_only: bool,
}

/// The theme bytes built into the program.
pub fn builtin_themes(id: &str) -> Option<Vec<u8>> {
    tegas_theme::builtin_theme(id).map(<[u8]>::to_vec)
}

impl Default for ExportOptions<'_> {
    fn default() -> Self {
        ExportOptions {
            profiles: &tegas_core::builtin_profile,
            themes: &builtin_themes,
            files: &[],
            embed_source: false,
            allow_long_numbers: false,
            tables_only: false,
        }
    }
}

/// What import is given besides the file.
#[derive(Clone, Copy)]
pub struct ImportOptions<'a> {
    /// Gives the bytes of the theme `name@version`.
    pub themes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

impl Default for ImportOptions<'_> {
    fn default() -> Self {
        ImportOptions {
            themes: &builtin_themes,
        }
    }
}

/// Why a file could not be written or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficeError {
    /// Plain English: what is wrong and what to do.
    pub message: String,
    /// Set when the document has errors.
    pub diagnostics: Vec<Diagnostic>,
}

impl OfficeError {
    pub(crate) fn new(message: impl Into<String>) -> OfficeError {
        OfficeError {
            message: message.into(),
            diagnostics: Vec::new(),
        }
    }
}

impl fmt::Display for OfficeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OfficeError {}

/// The type guessed for one table column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess {
    /// The table, counted from 1.
    pub table: usize,
    pub column: String,
    /// A type name of the format, such as `money`.
    pub ty: &'static str,
    /// From 0 to 100.
    pub confidence: u8,
    /// True if the draft uses the type. Otherwise the column is left as text.
    pub applied: bool,
    pub note: String,
}

/// What happened to the content on the way in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub guesses: Vec<Guess>,
    /// Things that are in the file and not in the draft, or were changed.
    pub dropped: Vec<String>,
}

/// The result of comparing an embedded source with what the file shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmbeddedSource {
    /// The file holds no source.
    None,
    /// The source shows the same content. These are its exact bytes.
    Match {
        source: Vec<u8>,
        /// Parts of the source that the file does not show, so they could not
        /// be compared.
        not_compared: Vec<String>,
    },
    /// The file was changed. The source is not given back.
    Differs { differences: Vec<String> },
    /// There is a source part, but it cannot be read or shown.
    Unreadable { reason: String },
}

/// The result of an import.
#[derive(Clone, Debug)]
pub struct Import {
    /// A draft in Tegas text.
    pub tegas: String,
    /// Images to attach: path in the draft, and bytes.
    pub files: Vec<(String, Vec<u8>)>,
    pub report: ImportReport,
    pub source: EmbeddedSource,
    /// Always true. An import is extraction, and a person must check it.
    pub needs_confirmation: bool,
}

/// Writes a Word file.
pub fn export_docx(source: &[u8], options: &ExportOptions) -> Result<Vec<u8>, OfficeError> {
    let doc = render::load(source, options)?;
    docx::write(&doc, options.embed_source.then_some(source))
}

/// Writes an Excel file with one sheet for each table. A document with more
/// than headings and tables needs `tables_only`.
pub fn export_xlsx(source: &[u8], options: &ExportOptions) -> Result<Vec<u8>, OfficeError> {
    let doc = render::load(source, options)?;
    let more = doc
        .document
        .blocks
        .iter()
        .any(|b| !matches!(b.kind, BlockKind::Heading(_) | BlockKind::Table(_)));
    if !options.tables_only && (more || !doc.fields()?.is_empty()) {
        return Err(OfficeError::new(
            "An Excel file holds only the tables, so the other content of the document would be lost. Ask for tables only, or export to Word",
        ));
    }
    xlsx::write(
        &doc,
        options.embed_source.then_some(source),
        options.allow_long_numbers,
        None,
    )
}

/// Writes an Excel file with one table of the document, counted from 0 in the
/// order of the document. The source is never put inside.
pub fn export_xlsx_table(
    source: &[u8],
    options: &ExportOptions,
    table: usize,
) -> Result<Vec<u8>, OfficeError> {
    let doc = render::load(source, options)?;
    xlsx::write(&doc, None, options.allow_long_numbers, Some(table))
}

/// Refuses a draft that is over a limit of the format (SPEC section 16). A
/// paragraph, row or line of code is not broken to make it fit.
fn checked(import: Import) -> Result<Import, OfficeError> {
    let long = |line: &str| line.chars().count() > tegas_core::MAX_LINE;
    if import.tegas.len() > tegas_core::MAX_BYTES {
        return Err(limits::too_much("much text"));
    }
    if import.tegas.lines().any(long) {
        return Err(OfficeError::new(
            "The file has a paragraph, row or line that is too long. Break it up",
        ));
    }
    Ok(import)
}

/// Reads a Word file.
pub fn import_docx(bytes: &[u8], options: &ImportOptions) -> Result<Import, OfficeError> {
    let package = zip::open(bytes)?;
    let read = read_docx::read(&package)?;
    let source = match embed::find(&package) {
        Err(reason) => EmbeddedSource::Unreadable { reason },
        Ok(None) => EmbeddedSource::None,
        Ok(Some(source)) => compare::docx(source, &read, options),
    };
    checked(draft::from_docx(read, source))
}

/// Reads a Markdown file (GFM). There is no embedded source.
pub fn import_md(bytes: &[u8]) -> Result<Import, OfficeError> {
    checked(draft::from_docx(
        read_md::read(bytes)?,
        EmbeddedSource::None,
    ))
}

/// Reads an Excel file.
pub fn import_xlsx(bytes: &[u8], options: &ImportOptions) -> Result<Import, OfficeError> {
    let package = zip::open(bytes)?;
    let read = read_xlsx::read(&package)?;
    let source = match embed::find(&package) {
        Err(reason) => EmbeddedSource::Unreadable { reason },
        Ok(None) => EmbeddedSource::None,
        Ok(Some(source)) => compare::xlsx(source, &read, options),
    };
    checked(draft::from_xlsx(read, source))
}
