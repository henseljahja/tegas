//! The bodies of the fuzz targets. They are here, and not in `fuzz_targets/`,
//! so that they also build and run without nightly Rust (`examples/smoke.rs`).
//!
//! Every body must not panic. What else it holds stands above it.

mod entries;
mod office;
mod seal;
mod text;

pub use entries::{join, split, Entry};
pub use office::{office, office_entries};
pub use seal::{final_pdf, lists, sealed, sealed_entries, CASES};
pub use text::text;

use std::path::PathBuf;

/// A path from the root of the repository.
pub fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(path)
}

/// Reads a file of the repository.
pub fn read(path: &str) -> Vec<u8> {
    std::fs::read(repo(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The files in a folder of the repository and below, in order.
pub fn files(folder: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(repo(folder))
        .unwrap_or_else(|e| panic!("{folder}: {e}"))
        .map(|e| e.expect("entry"))
        .collect();
    names.sort_by_key(std::fs::DirEntry::file_name);
    for entry in names {
        let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out
}
