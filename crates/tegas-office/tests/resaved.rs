//! Files that LibreOffice saved again. Run by `tests/interop.sh`.

use std::fs;
use std::path::PathBuf;

use tegas_office::*;

#[test]
#[ignore = "needs the files that tests/interop.sh makes"]
fn resaved_files_compare_by_content() {
    let dir = PathBuf::from(std::env::var("TEGAS_OFFICE_AGAIN").unwrap());
    let mut failed = Vec::new();
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let bytes = fs::read(&path).unwrap();
        let import = if path.extension().is_some_and(|x| x == "docx") {
            import_docx(&bytes, &ImportOptions::default())
        } else {
            import_xlsx(&bytes, &ImportOptions::default())
        }
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        count += 1;
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        match import.source {
            EmbeddedSource::Match { .. } => {}
            // LibreOffice writes the text `_x0041_` of a Word file as
            // `_x005F_x0041_`. That changes what the file shows, so it must be
            // reported, and nothing else may be.
            EmbeddedSource::Differs { differences }
                if name == "office-features.docx"
                    && differences.len() == 2
                    && differences[1].contains("_x005F_x0041_") =>
            {
                count -= 1;
            }
            EmbeddedSource::Differs { differences } => {
                failed.push(format!("{name}:\n  {}", differences.join("\n  ")))
            }
            other => failed.push(format!("{name}: {other:?}")),
        }
    }
    println!("{} of {count} resaved files match", count - failed.len());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
