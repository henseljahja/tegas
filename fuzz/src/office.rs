//! Import of Word, Excel and Markdown files.

use tegas_core::diag::Severity;
use tegas_office::{import_docx, import_md, import_xlsx, zip, Import, ImportOptions, OfficeError};

use crate::entries::split;

/// A draft must be confirmed by a person, and the core can read it: it has no
/// error of syntax (SPEC section 2: T10xx, T11xx, T13xx and T14xx). Its values
/// and totals are those of the file, so they may be wrong.
fn draft(result: Result<Import, OfficeError>) {
    let Ok(import) = result else { return };
    assert!(import.needs_confirmation);
    let report = tegas_core::check(import.tegas.as_bytes(), &Default::default());
    let syntax: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && matches!(d.code / 100, 10 | 11 | 13 | 14))
        .collect();
    assert!(syntax.is_empty(), "{syntax:?}\n{}", import.tegas);
}

fn zipped(bytes: &[u8]) {
    let options = ImportOptions::default();
    draft(import_docx(bytes, &options));
    draft(import_xlsx(bytes, &options));
}

/// Any bytes as a Word, an Excel and a Markdown file.
pub fn office(data: &[u8]) {
    zipped(data);
    draft(import_md(data));
}

/// The parts of a Word or Excel file in a good zip.
pub fn office_entries(data: &[u8]) {
    if let Ok(file) = zip::write(&split(data)) {
        zipped(&file);
    }
}
