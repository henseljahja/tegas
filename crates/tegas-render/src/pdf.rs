//! PDF output with Typst. The page layout is the fixed text of
//! `template.typ`. The document reaches it as values in `sys.inputs`, so its
//! text is never read as markup or code.

use sha2::{Digest, Sha256};
use tegas_core::ast::RowKind;
use tegas_core::Report;
use tegas_theme::{PageSize, Theme, FONTS};
use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Array, Bytes, Datetime, Dict, Duration, Smart, Str, Value};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};

use crate::model::{self, Block, Node};
use crate::palette::Palette;
use crate::{Attachments, RenderError, SignaturePage, Stamp};

pub(crate) const TEMPLATE: &str = include_str!("template.typ");

/// PDF/A-3b. An added signature page is not tagged, so no "a" level is claimed.
const STANDARD: PdfStandard = PdfStandard::A_3b;

struct Memory {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
}

impl World for Memory {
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

fn text(s: impl Into<String>) -> Value {
    Value::Str(Str::from(s.into()))
}

fn list(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(items.into_iter().collect::<Array>())
}

fn dict<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Dict(
        members
            .into_iter()
            .map(|(k, v)| (Str::from(k), v))
            .collect(),
    )
}

/// Lets a very long word break, so that it cannot run off the page.
fn breakable(words: &str, most: usize) -> String {
    let mut out = String::new();
    for piece in words.split_inclusive([' ', '\n']) {
        if piece.trim_end().chars().count() <= most {
            out.push_str(piece);
            continue;
        }
        for (i, c) in piece.chars().enumerate() {
            if i > 0 && i % 8 == 0 {
                out.push('\u{200b}');
            }
            out.push(c);
        }
    }
    out
}

/// `most` is the longest word left whole.
fn inline(nodes: &[Node], most: usize) -> Value {
    let one = |kind: &str, body: &[Node]| dict([("k", text(kind)), ("c", inline(body, most))]);
    list(nodes.iter().map(|node| match node {
        Node::Text(t) => text(breakable(t, most)),
        Node::Code(t) => dict([("k", text("code")), ("t", text(breakable(t, most)))]),
        Node::Emph(c) => one("emph", c),
        Node::Strong(c) => one("strong", c),
        Node::Keep(c) => one("keep", c),
        Node::Mono(c) => one("mono", c),
        Node::Url(url, c) => dict([
            ("k", text("url")),
            ("u", text(url.clone())),
            ("c", inline(c, most)),
        ]),
        Node::Jump(n, c) => dict([
            ("k", text("jump")),
            ("u", text(format!("t{n}"))),
            ("c", inline(c, most)),
        ]),
        Node::Anchor(n) => dict([("k", text("anchor")), ("u", text(format!("t{n}")))]),
    }))
}

fn visible_length(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Text(t) | Node::Code(t) => t.chars().count(),
            Node::Emph(c)
            | Node::Strong(c)
            | Node::Keep(c)
            | Node::Mono(c)
            | Node::Url(_, c)
            | Node::Jump(_, c) => visible_length(c),
            Node::Anchor(_) => 0,
        })
        .sum()
}

fn blocks(source: &[Block], attachments: &Attachments) -> Result<Value, RenderError> {
    let mut out = Vec::new();
    for block in source {
        out.push(match block {
            Block::Heading { level, content } => dict([
                ("k", text("heading")),
                ("level", Value::Int(*level as i64 - 1)),
                ("c", inline(content, 40)),
            ]),
            Block::Paragraph(c) => dict([("k", text("par")), ("c", inline(c, 60))]),
            Block::List {
                ordered,
                tight,
                items,
            } => {
                let mut all = Vec::new();
                for item in items {
                    all.push(blocks(item, attachments)?);
                }
                dict([
                    ("k", text("list")),
                    ("ordered", Value::Bool(*ordered)),
                    ("tight", Value::Bool(*tight)),
                    ("items", list(all)),
                ])
            }
            Block::Code { language, text: t } => dict([
                ("k", text("code")),
                ("lang", text(language.clone())),
                // The last line feed would show as an empty line.
                ("t", text(breakable(t.strip_suffix('\n').unwrap_or(t), 56))),
            ]),
            Block::Image { anchor, alt, path } => {
                let (bytes, _) = model::image(path, attachments)?;
                dict([
                    ("k", text("image")),
                    ("u", text(format!("t{anchor}"))),
                    ("anchor", Value::Bool(*anchor > 0)),
                    ("alt", text(alt.clone())),
                    ("data", Value::Bytes(Bytes::new(bytes.to_vec()))),
                ])
            }
            Block::Table { columns, rows } => {
                let head = columns
                    .iter()
                    .map(|c| dict([("name", text(breakable(&c.name, 24)))]));
                let lines = rows.iter().map(|row| {
                    let total: usize = row.cells.iter().map(|c| visible_length(c)).sum();
                    dict([
                        ("total", Value::Bool(row.kind != RowKind::Data)),
                        // A short row stays on one page.
                        ("whole", Value::Bool(total < 600)),
                        ("cells", list(row.cells.iter().map(|c| inline(c, 32)))),
                    ])
                });
                dict([
                    ("k", text("table")),
                    ("head", list(head)),
                    ("right", list(columns.iter().map(|c| Value::Bool(c.right)))),
                    ("rows", list(lines)),
                ])
            }
        });
    }
    Ok(list(out))
}

/// The settings that come from the theme. Only checked lengths and colours are
/// written as code here; nothing from a document.
fn preamble(theme: &Theme) -> String {
    let colors = Palette::of(theme);
    let paper = match theme.page_size {
        PageSize::A4 => "a4",
        PageSize::A5 => "a5",
        PageSize::Letter => "us-letter",
        PageSize::Legal => "us-legal",
    };
    let m = &theme.margin;
    let s = &theme.sizes;
    let color = |c: &str| {
        let hex: String = c.chars().filter(char::is_ascii_hexdigit).collect();
        format!("rgb(\"{hex}\")")
    };
    format!(
        "#let th = (paper: \"{paper}\", margin: (top: {}, right: {}, bottom: {}, left: {}), \
         size: {}, code: {}, table: {}, title: {}, headings: ({}, {}, {}, {}, {}), \
         leading: ({} - 1) * 1em, text: {}, muted: {}, accent: {}, line: {}, fill: {}, \
         background: {})\n",
        m.top,
        m.right,
        m.bottom,
        m.left,
        s.text,
        s.code,
        s.table,
        s.title,
        s.headings[0],
        s.headings[1],
        s.headings[2],
        s.headings[3],
        s.headings[4],
        theme.line_height,
        color(&colors.text),
        color(&colors.muted),
        color(&colors.accent),
        color(&colors.line),
        color(&colors.fill),
        color(&colors.background),
    )
}

/// The language and region for Typst, from a tag such as `en-GB`.
fn language(tag: Option<&str>) -> (String, Value) {
    let mut parts = tag.unwrap_or("en").split('-');
    let lang = parts
        .next()
        .filter(|l| matches!(l.len(), 2 | 3) && l.bytes().all(|b| b.is_ascii_alphabetic()))
        .unwrap_or("en");
    let region = parts
        .find(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_alphabetic()))
        .map_or(Value::None, text);
    (lang.to_ascii_lowercase(), region)
}

fn messages(errors: &[SourceDiagnostic]) -> String {
    errors
        .first()
        .map_or_else(|| "unknown error".into(), |e| e.message.to_string())
}

fn compile(
    theme: &Theme,
    data: Value,
    stamp: &Stamp,
    standard: PdfStandard,
) -> Result<Vec<u8>, RenderError> {
    let date = Datetime::from_ymd_hms(
        i32::from(stamp.year),
        stamp.month,
        stamp.day,
        stamp.hour,
        stamp.minute,
        stamp.second,
    )
    .filter(|_| (1..=9999).contains(&stamp.year))
    .ok_or(RenderError::BadInput("The date is not a real date"))?;

    let fonts: Vec<Font> = FONTS
        .iter()
        .flat_map(|family| family.files)
        .flat_map(|file| Font::iter(Bytes::new(file.bytes)))
        .collect();
    let mut inputs = Dict::new();
    inputs.insert(Str::from("doc"), data);
    let world = Memory {
        library: LazyHash::new(Library::builder().with_inputs(inputs).build()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
        main: Source::detached(preamble(theme) + TEMPLATE),
    };
    let result = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|e| RenderError::Engine(messages(&e)))
        .and_then(|document| {
            let options = PdfOptions {
                ident: Smart::Custom(stamp.id.clone()),
                creator: Smart::Custom(Some("Tegas".to_string())),
                timestamp: Some(Timestamp::new_utc(date)),
                standards: PdfStandards::new(&[standard])
                    .map_err(|e| RenderError::Engine(e.message().to_string()))?,
                ..PdfOptions::default()
            };
            typst_pdf::pdf(&document, &options).map_err(|e| RenderError::Engine(messages(&e)))
        });
    // The engine keeps results between calls. Do not let them pile up.
    comemo::evict(0);
    result
}

fn document_data(
    report: &Report,
    theme: &Theme,
    attachments: &Attachments,
) -> Result<Value, RenderError> {
    let model = model::build(report, theme)?;
    let (lang, region) = language(model.lang.as_deref());
    Ok(dict([
        ("kind", text("document")),
        ("title", text(model.title.clone())),
        ("lang", text(lang)),
        ("region", region),
        ("font", text(theme.text_font.clone())),
        ("mono", text(theme.code_font.clone())),
        (
            "meta",
            list(
                model
                    .meta
                    .iter()
                    .map(|(k, v)| list([text(k.clone()), text(breakable(v, 40))])),
            ),
        ),
        ("blocks", blocks(&model.blocks, attachments)?),
    ]))
}

/// A tagged PDF/A-3b of a document that has no errors. The same input gives
/// the same bytes.
pub fn render_pdf(
    report: &Report,
    theme: &Theme,
    attachments: &Attachments,
    stamp: &Stamp,
) -> Result<Vec<u8>, RenderError> {
    let data = document_data(report, theme, attachments)?;
    compile(theme, data, stamp, STANDARD)
}

/// Adds a signature page after the last page, as an incremental update. Every
/// byte of `pdf` stays where it was. `pdf` should come from [`render_pdf`].
///
/// The added page is not tagged.
pub fn append_signature_page(
    pdf: &[u8],
    page: &SignaturePage,
    theme: &Theme,
    stamp: &Stamp,
) -> Result<Vec<u8>, RenderError> {
    if page.title.is_empty() {
        return Err(RenderError::BadInput("The signature page needs a title"));
    }
    if page.rows.iter().any(|r| r.len() != page.columns.len()) {
        return Err(RenderError::BadInput(
            "Each row of the signature page needs one cell for each column",
        ));
    }
    let (lang, region) = language(page.lang.as_deref());
    let strings = |all: &[String]| list(all.iter().map(|s| text(breakable(s, 60))));
    let data = dict([
        ("kind", text("signature")),
        ("title", text(page.title.clone())),
        ("lang", text(lang)),
        ("region", region),
        ("font", text(theme.text_font.clone())),
        ("mono", text(theme.code_font.clone())),
        ("intro", strings(&page.intro)),
        (
            "head",
            list(
                page.columns
                    .iter()
                    .map(|c| dict([("name", text(breakable(c, 24)))])),
            ),
        ),
        (
            "right",
            list(page.columns.iter().map(|_| Value::Bool(false))),
        ),
        (
            "rows",
            list(page.rows.iter().map(|row| {
                dict([
                    ("total", Value::Bool(false)),
                    ("whole", Value::Bool(true)),
                    (
                        "cells",
                        list(row.iter().map(|c| list([text(breakable(c, 32))]))),
                    ),
                ])
            })),
        ),
        (
            "facts",
            list(
                page.facts
                    .iter()
                    .map(|(k, v)| list([text(k.clone()), text(breakable(v, 72))])),
            ),
        ),
        ("notes", strings(&page.notes)),
    ]);
    let extra = compile(theme, data, stamp, STANDARD)?;
    append(pdf, &extra).map_err(RenderError::Pdf)
}

/// Adds the pages of `extra` to `base` without changing its bytes.
fn append(base: &[u8], extra: &[u8]) -> Result<Vec<u8>, String> {
    use lopdf::{Document, IncrementalDocument, Object};
    let fail = |e: lopdf::Error| e.to_string();
    if !base.starts_with(b"%PDF-") {
        return Err("this is not a PDF".into());
    }
    let previous = Document::load_mem(base).map_err(fail)?;
    if previous.is_encrypted() {
        return Err("it is encrypted".into());
    }
    let mut add = Document::load_mem(extra).map_err(fail)?;
    if previous
        .max_id
        .checked_add(add.max_id)
        .is_none_or(|n| n > i32::MAX as u32)
    {
        return Err("it has too many objects".into());
    }
    add.renumber_objects_with(previous.max_id + 1);
    let pages_id = previous
        .catalog()
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(fail)?;
    let new_pages: Vec<_> = add.get_pages().into_values().collect();
    let identifier = previous
        .trailer
        .get(b"ID")
        .and_then(Object::as_array)
        .ok()
        .and_then(|a| a.first().cloned());

    let mut update = IncrementalDocument::create_from(base.to_vec(), previous);
    update
        .opt_clone_object_to_new_document(pages_id)
        .map_err(fail)?;
    let target = &mut update.new_document;
    for (id, object) in &add.objects {
        target.set_object(*id, object.clone());
    }
    for id in &new_pages {
        let page = target
            .get_object_mut(*id)
            .and_then(Object::as_dict_mut)
            .map_err(fail)?;
        page.set("Parent", pages_id);
        // The new page is not in the old structure tree.
        page.remove(b"StructParents");
    }
    let pages = target
        .get_object_mut(pages_id)
        .and_then(Object::as_dict_mut)
        .map_err(fail)?;
    let count = pages.get(b"Count").and_then(Object::as_i64).map_err(fail)?;
    let count = count
        .checked_add(new_pages.len() as i64)
        .ok_or("the page count is wrong")?;
    pages.set("Count", count);
    pages
        .get_mut(b"Kids")
        .and_then(Object::as_array_mut)
        .map_err(fail)?
        .extend(new_pages.iter().map(|id| Object::Reference(*id)));
    target.max_id = add.max_id;
    // The second half of the file id changes with an update.
    if let Some(first) = identifier {
        let changed = Sha256::digest(extra)[..16].to_vec();
        target.trailer.set(
            "ID",
            vec![
                first,
                Object::String(changed, lopdf::StringFormat::Hexadecimal),
            ],
        );
    }

    let mut out = Vec::new();
    update.save_to(&mut out).map_err(|e| e.to_string())?;
    if !out.starts_with(base) {
        return Err("the earlier bytes would change".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Typst's own accessibility checks: title, heading order, alt texts and
    /// table headers.
    #[test]
    fn samples_pass_the_accessibility_checks() {
        let theme = Theme::parse(
            tegas_theme::DEFAULT_THEME,
            tegas_theme::builtin_theme(tegas_theme::DEFAULT_THEME).unwrap(),
        )
        .unwrap();
        for (name, report, attachments) in crate::cases::samples() {
            let data = document_data(&report, &theme, &attachments).unwrap();
            for standard in [PdfStandard::Ua_1, PdfStandard::A_3a] {
                compile(&theme, data.clone(), &crate::cases::stamp(), standard)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            }
        }
    }
}
