//! Throwaway PDF engine test. One function per case, same code on every target.

use lopdf::{Document, IncrementalDocument, Object};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Dict, Duration, Smart, Str, Value};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};

const SAMPLE: &str = include_str!("../sample.typ");
const STRESS: &str = include_str!("../stress.typ");
const PAGE: &str = include_str!("../page.typ");
const FONTS: [&[u8]; 3] = [
    include_bytes!("../fonts/HostGrotesk.ttf"),
    include_bytes!("../fonts/HostGrotesk-Italic.ttf"),
    include_bytes!("../fonts/JetBrainsMono.ttf"),
];

struct Mem {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
}

impl World for Mem {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, _: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

struct Opts {
    standard: Option<PdfStandard>,
    attach: bool,
    date: bool,
    ident: &'static str,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            standard: None,
            attach: false,
            date: true,
            ident: "tegas-spike",
        }
    }
}

fn render(text: &str, o: &Opts) -> Result<Vec<u8>, String> {
    let fonts: Vec<Font> = FONTS
        .iter()
        .flat_map(|d| Font::iter(Bytes::new(*d)))
        .collect();
    let mut inputs = Dict::new();
    if o.attach {
        inputs.insert(Str::from("attach"), Value::Str(Str::from("1")));
    }
    let world = Mem {
        library: LazyHash::new(Library::builder().with_inputs(inputs).build()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
        main: Source::detached(text),
    };
    let warned = typst::compile::<PagedDocument>(&world);
    for w in &warned.warnings {
        eprintln!("warning: {}", w.message);
    }
    let doc = warned
        .output
        .map_err(|e| format!("compile: {}", e[0].message))?;
    let standards = match o.standard {
        Some(s) => PdfStandards::new(&[s]).map_err(|e| format!("standard: {}", e.message()))?,
        None => PdfStandards::default(),
    };
    let timestamp = o.date.then(|| {
        Timestamp::new_utc(Datetime::from_ymd_hms(2026, 12, 24, 9, 30, 0).expect("fixed date"))
    });
    let options = PdfOptions {
        ident: Smart::Custom(o.ident.to_string()),
        creator: Smart::Custom(Some("tegas-spike".to_string())),
        timestamp,
        standards,
        ..PdfOptions::default()
    };
    typst_pdf::pdf(&doc, &options).map_err(|e| format!("export: {}", e[0].message))
}

/// Append the pages of `extra` to `base` as a PDF incremental update.
fn append(base: &[u8], extra: &[u8]) -> Result<Vec<u8>, lopdf::Error> {
    let prev = Document::load_mem(base)?;
    let mut add = Document::load_mem(extra)?;
    add.renumber_objects_with(prev.max_id + 1);
    let pages_id = prev.catalog()?.get(b"Pages")?.as_reference()?;
    let new_pages: Vec<_> = add.get_pages().into_values().collect();

    let mut inc = IncrementalDocument::create_from(base.to_vec(), prev);
    inc.opt_clone_object_to_new_document(pages_id)?;
    for (id, object) in &add.objects {
        inc.new_document.set_object(*id, object.clone());
    }
    for id in &new_pages {
        let page = inc.new_document.get_object_mut(*id)?.as_dict_mut()?;
        page.set("Parent", pages_id);
        // The new page is not in the old structure tree.
        page.remove(b"StructParents");
    }
    let pages = inc.new_document.get_object_mut(pages_id)?.as_dict_mut()?;
    let count = pages.get(b"Count")?.as_i64()?;
    pages.set("Count", count + new_pages.len() as i64);
    pages
        .get_mut(b"Kids")?
        .as_array_mut()?
        .extend(new_pages.iter().map(|id| Object::Reference(*id)));
    inc.new_document.max_id = add.max_id;

    let mut out = Vec::new();
    inc.save_to(&mut out)?;
    Ok(out)
}

pub const STANDARDS: [(&str, PdfStandard); 12] = [
    ("a-1b", PdfStandard::A_1b),
    ("a-1a", PdfStandard::A_1a),
    ("a-2b", PdfStandard::A_2b),
    ("a-2u", PdfStandard::A_2u),
    ("a-2a", PdfStandard::A_2a),
    ("a-3b", PdfStandard::A_3b),
    ("a-3u", PdfStandard::A_3u),
    ("a-3a", PdfStandard::A_3a),
    ("a-4", PdfStandard::A_4),
    ("a-4f", PdfStandard::A_4f),
    ("a-4e", PdfStandard::A_4e),
    ("ua-1", PdfStandard::Ua_1),
];

pub fn cases() -> Vec<String> {
    let mut list: Vec<String> = ["plain", "attach", "stress", "nodate", "otherident"]
        .map(String::from)
        .to_vec();
    for (name, _) in STANDARDS {
        list.push(name.to_string());
        list.push(format!("{name}+attach"));
    }
    for base in ["plain", "a-2b", "a-3b+attach"] {
        list.push(format!("append:{base}"));
    }
    list
}

pub fn run(case: &str) -> Result<Vec<u8>, String> {
    if let Some(base) = case.strip_prefix("append:") {
        let first = run(base)?;
        let standard = base.split('+').next().and_then(standard_named);
        let page = render(
            PAGE,
            &Opts {
                standard,
                ..Opts::default()
            },
        )?;
        return append(&first, &page).map_err(|e| format!("append: {e}"));
    }
    let mut o = Opts::default();
    let mut text = SAMPLE;
    match case {
        "plain" => {}
        "attach" => o.attach = true,
        "stress" => text = STRESS,
        "nodate" => o.date = false,
        "otherident" => o.ident = "another-document",
        other => {
            let name = other.trim_end_matches("+attach");
            o.standard = Some(standard_named(name).ok_or("unknown case")?);
            o.attach = other.ends_with("+attach");
        }
    }
    render(text, &o)
}

fn standard_named(name: &str) -> Option<PdfStandard> {
    STANDARDS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// Plain exports so node can drive the wasm32-unknown-unknown build without bindings.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod exports {
    use std::cell::RefCell;

    thread_local!(static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) });

    /// Runs case number `index`. Returns the length, or 0 if the case is an error.
    #[no_mangle]
    pub extern "C" fn render_case(index: usize) -> usize {
        let cases = super::cases();
        let bytes = cases
            .get(index)
            .and_then(|c| super::run(c).ok())
            .unwrap_or_default();
        OUT.with(|o| {
            *o.borrow_mut() = bytes;
            o.borrow().len()
        })
    }

    #[no_mangle]
    pub extern "C" fn out_ptr() -> *const u8 {
        OUT.with(|o| o.borrow().as_ptr())
    }
}
