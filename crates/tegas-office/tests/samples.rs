//! Every sample document goes to Word and Excel and back.
//!
//! Set `TEGAS_OFFICE_OUT` to a directory to keep the files, for the checks
//! with LibreOffice, python-docx and openpyxl in `tests/interop.sh`.

use std::fs;
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tegas_office::*;

fn samples() -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/samples");
    let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "tegas"))
        .map(|p| {
            (
                p.file_stem().unwrap().to_string_lossy().into_owned(),
                fs::read(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out.push((
        "office-features".into(),
        include_bytes!("data/features.tegas").to_vec(),
    ));
    out
}

/// The attached files of a sample. Images get a real picture.
fn files(source: &[u8]) -> Vec<(String, Vec<u8>)> {
    let document = tegas_core::parse(source).document.unwrap();
    document
        .referenced_files()
        .into_iter()
        .map(|path| (path, include_bytes!("data/picture.png").to_vec()))
        .collect()
}

fn keep(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("TEGAS_OFFICE_OUT") {
        fs::write(PathBuf::from(dir).join(name), bytes).unwrap();
    }
}

fn same(source: &[u8], import: &Import, name: &str) {
    match &import.source {
        EmbeddedSource::Match { source: found, .. } => assert_eq!(found, source, "{name}"),
        other => panic!("{name}: {other:?}"),
    }
    assert!(import.needs_confirmation);
}

#[test]
fn word_and_excel_round_trip() {
    for (name, source) in samples() {
        let files = files(&source);
        let options = ExportOptions {
            files: &files,
            embed_source: true,
            tables_only: true,
            ..ExportOptions::default()
        };
        let word = export_docx(&source, &options).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(word, export_docx(&source, &options).unwrap());
        keep(&format!("{name}.docx"), &word);
        let import = import_docx(&word, &ImportOptions::default()).unwrap();
        same(&source, &import, &name);
        let draft = tegas_core::parse(import.tegas.as_bytes());
        let syntax: Vec<_> = draft.diagnostics.iter().filter(|d| d.code < 1500).collect();
        assert!(syntax.is_empty(), "{name}: {syntax:?}\n{}", import.tegas);
        keep(&format!("{name}.docx.draft"), import.tegas.as_bytes());

        match export_xlsx(&source, &options) {
            Ok(excel) => {
                keep(&format!("{name}.xlsx"), &excel);
                let import = import_xlsx(&excel, &ImportOptions::default()).unwrap();
                same(&source, &import, &name);
                let draft = tegas_core::parse(import.tegas.as_bytes());
                let syntax: Vec<_> = draft.diagnostics.iter().filter(|d| d.code < 1500).collect();
                assert!(syntax.is_empty(), "{name}: {syntax:?}\n{}", import.tegas);
                keep(&format!("{name}.xlsx.draft"), import.tegas.as_bytes());
            }
            Err(e) => assert!(e.message.contains("no table"), "{name}: {e}"),
        }
    }
}

#[test]
fn source_is_not_embedded_unless_asked() {
    let (_, source) = samples().pop().unwrap();
    let files = files(&source);
    let options = ExportOptions {
        files: &files,
        ..ExportOptions::default()
    };
    let word = export_docx(&source, &options).unwrap();
    assert!(!zip::open(&word)
        .unwrap()
        .parts
        .keys()
        .any(|k| k.starts_with("customXml")));
    let import = import_docx(&word, &ImportOptions::default()).unwrap();
    assert_eq!(import.source, EmbeddedSource::None);
}

/// The default style gives the files that were recorded before the other
/// styles were made.
#[test]
fn the_default_style_gives_the_recorded_bytes() {
    let mut found = String::new();
    let mut line = |bytes: Vec<u8>, name: String| {
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        found.push_str(&format!("{hash}  {name}\n"));
    };
    for (name, source) in samples() {
        let files = files(&source);
        let options = ExportOptions {
            files: &files,
            tables_only: true,
            ..ExportOptions::default()
        };
        line(
            export_docx(&source, &options).unwrap(),
            format!("{name}.docx"),
        );
        if let Ok(excel) = export_xlsx(&source, &options) {
            line(excel, format!("{name}.xlsx"));
        }
    }
    // Only for a change that is meant to alter the default output.
    if std::env::var_os("TEGAS_BLESS").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/default-style.sha256"
        );
        fs::write(path, &found).unwrap();
    }
    assert_eq!(found, include_str!("data/default-style.sha256"));
}

/// The same text of a file in every style: it opens, its source still counts as
/// the same content, and reading it without the source gives the same draft.
#[test]
fn every_style_reads_back_as_the_default_one() {
    for (name, source) in samples() {
        let files = files(&source);
        let text = String::from_utf8(source).unwrap();
        let styled = |id: &str| {
            // `format` stays the first key.
            let front = format!("\ntheme: {id}\nprofile:");
            text.replacen("\nprofile:", &front, 1).into_bytes()
        };
        let draft = |source: &[u8]| {
            let options = ExportOptions {
                files: &files,
                ..ExportOptions::default()
            };
            let word = export_docx(source, &options).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            import_docx(&word, &ImportOptions::default()).unwrap().tegas
        };
        // A sample that names its own theme keeps it.
        if text.contains("\ntheme: ") {
            continue;
        }
        let plain = draft(&styled(tegas_theme::DEFAULT_THEME));
        for (id, _) in &tegas_theme::BUILTIN_THEMES[1..] {
            let source = styled(id);
            let options = ExportOptions {
                files: &files,
                embed_source: true,
                ..ExportOptions::default()
            };
            let word = export_docx(&source, &options).unwrap();
            keep(&format!("{name}-{id}.docx"), &word);
            let import = import_docx(&word, &ImportOptions::default()).unwrap();
            same(&source, &import, &format!("{name} {id}"));
            assert_eq!(draft(&source), plain, "{name} {id}");
        }
    }
}

/// SPEC 15, Spans: Word shows the units in the language of the document.
#[test]
fn a_span_in_word_is_in_the_language_of_the_document() {
    let (_, source) = samples()
        .into_iter()
        .find(|s| s.0 == "contract-pengadaan-id")
        .unwrap();
    let word = export_docx(&source, &ExportOptions::default()).unwrap();
    let parts = zip::open(&word).unwrap().parts;
    let text = String::from_utf8(parts["word/document.xml"].clone()).unwrap();
    assert!(text.contains("45\u{a0}hari") && !text.contains("45\u{a0}days"));
}
