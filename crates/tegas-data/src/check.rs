//! A JSON, YAML or TOML file against a record of a document (SPEC 12.7).

use tegas_core::data::fit_record;
use tegas_core::diag::{Diagnostic, Pos};

use crate::read::{fault, read, FileError, Format};

/// Checks a file against a record. The diagnostics have code T1807 and their
/// places are in the checked file. An empty list means that the file fits.
pub fn check_file(
    report: &tegas_core::Report,
    record: &str,
    bytes: &[u8],
    format: Format,
) -> Result<Vec<Diagnostic>, FileError> {
    if report.has_errors() {
        return Err(fault(
            Pos::default(),
            "The Tegas document has errors. Fix them first: run `tegas check`.",
        ));
    }
    let file = read(bytes, format)?;
    let value = match file.documents.as_slice() {
        [value] => value,
        [_, second, ..] => {
            return Err(fault(
                second.at,
                "The file holds several YAML documents. Check one at a time.",
            ))
        }
        [] => return Err(fault(Pos::default(), "The file has no value.")),
    };
    fit_record(report, record, value).ok_or_else(|| {
        let names: Vec<&str> = report
            .model
            .iter()
            .flat_map(|m| m.records.iter().map(|r| r.name.as_str()))
            .collect();
        fault(
            Pos::default(),
            format!(
                "The document has no record `{record}`. It has: {}.",
                names.join(", ")
            ),
        )
    })
}
