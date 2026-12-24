//! Limits on what a small file can grow into when it is read.

use crate::OfficeError;

/// The most bytes of cell text or link text, counting each use.
pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;
/// The most bytes of pictures, counting each use.
pub(crate) const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
/// The most cells of the tables in a draft, empty ones too.
pub(crate) const MAX_GRID: usize = 1_000_000;
/// The most things without a place in a draft that are listed.
const MAX_ODD: usize = 1000;

pub(crate) fn too_much(what: &str) -> OfficeError {
    OfficeError::new(format!(
        "The file has too {what}. Split it into smaller files"
    ))
}

/// Adds to a list that has a limited length, with short entries.
pub(crate) fn note(list: &mut Vec<String>, what: &str) {
    if list.len() < MAX_ODD {
        list.push(what.chars().take(500).collect());
    } else if list.len() == MAX_ODD {
        list.push("more things that have no place in a draft".into());
    }
}
