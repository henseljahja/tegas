//! The document as both outputs see it: values already printed, links already
//! resolved. Nothing here is markup.

use std::collections::{BTreeMap, HashMap, HashSet};

use tegas_core::ast::{
    Block as Source, BlockKind, Cell, CellContent, Column, Inline, InlineKind, RowKind, Table,
};
use tegas_core::math;
use tegas_core::profile::{field_label, Profile};
use tegas_core::value::TypeName;
use tegas_core::Report;
use tegas_theme::{Locale, Theme, DEFAULT_THEME};

use crate::RenderError;

#[derive(Clone)]
pub(crate) enum Node {
    Text(String),
    Code(String),
    Emph(Vec<Node>),
    Strong(Vec<Node>),
    /// An `https`, `http` or `mailto` address.
    Url(String, Vec<Node>),
    /// A link to the anchor with this number.
    Jump(usize, Vec<Node>),
    /// The place a link or `ref` goes to.
    Anchor(usize),
    /// Kept on one line.
    Keep(Vec<Node>),
    /// Set in the code font.
    Mono(Vec<Node>),
    Math(Box<Formula>),
}

#[derive(Clone)]
pub(crate) struct Formula {
    pub tree: Vec<math::Node>,
    /// The source, for readers that cannot show maths.
    pub source: String,
}

pub(crate) enum Block {
    Heading {
        level: usize,
        content: Vec<Node>,
    },
    Paragraph(Vec<Node>),
    /// A formula on its own line.
    Math(Formula),
    List {
        ordered: bool,
        tight: bool,
        items: Vec<Vec<Block>>,
    },
    Code {
        language: String,
        text: String,
    },
    Image {
        anchor: usize,
        alt: String,
        path: String,
    },
    Table {
        columns: Vec<Head>,
        rows: Vec<Line>,
    },
}

pub(crate) struct Head {
    pub name: String,
    /// Numbers align right.
    pub right: bool,
}

pub(crate) struct Line {
    pub kind: RowKind,
    pub cells: Vec<Vec<Node>>,
}

pub(crate) struct Model {
    pub title: String,
    /// The `lang` of the document, else the tag of the theme's default locale.
    pub lang: String,
    /// The other front matter fields: label and printed value.
    pub meta: Vec<(String, String)>,
    pub blocks: Vec<Block>,
    /// The document has a formula, so it needs the maths font.
    pub maths: bool,
}

struct Build<'a> {
    locale: &'a Locale,
    /// Explicit heading ids, `id` and `term` values.
    names: HashMap<String, usize>,
    /// The explicit heading ids. These are section keys, as `keys` are.
    ids: HashMap<String, usize>,
    /// Section keys of headings without an id, when only one heading has it.
    keys: HashMap<String, usize>,
    /// The anchor of the first picture of each file.
    images: BTreeMap<String, usize>,
    /// The picture anchors already put in place.
    placed: HashSet<usize>,
    next: usize,
    maths: bool,
}

/// True for each top-level block inside a tagged data or model section, where
/// every value is printed as written.
fn tagged(blocks: &[Source]) -> Vec<bool> {
    let mut open: Option<usize> = None;
    blocks
        .iter()
        .map(|block| {
            if let BlockKind::Heading(h) = &block.kind {
                if open.is_some_and(|level| h.level <= level) {
                    open = None;
                }
                if open.is_none() && h.tag.is_some() {
                    open = Some(h.level);
                }
            }
            open.is_some()
        })
        .collect()
}

/// An address that is safe to follow.
pub(crate) fn safe_url(address: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|s| address.starts_with(s))
        && address.bytes().all(|b| (b'!'..=b'~').contains(&b))
}

impl<'a> Build<'a> {
    fn number(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    /// Finds everything a link can go to, before any link is made.
    fn collect(&mut self, blocks: &[Source], tagged: Option<&[bool]>) {
        let mut seen_keys = HashSet::new();
        for (i, block) in blocks.iter().enumerate() {
            let data = tagged.is_some_and(|t| t[i]);
            match &block.kind {
                BlockKind::Heading(h) => {
                    if let Some(id) = &h.id {
                        let n = self.number();
                        self.names.insert(id.clone(), n);
                        self.ids.insert(id.clone(), n);
                    } else if !h.key.is_empty() {
                        if seen_keys.insert(h.key.clone()) {
                            let n = self.number();
                            self.keys.insert(h.key.clone(), n);
                        } else {
                            self.keys.remove(&h.key);
                        }
                    }
                    self.collect_inline(&h.content, data);
                }
                BlockKind::Paragraph(content) => self.collect_inline(content, data),
                BlockKind::Image { path, .. } => {
                    let n = self.number();
                    self.images.entry(path.clone()).or_insert(n);
                }
                BlockKind::List { items, .. } => {
                    for item in items {
                        let flags = vec![data; item.blocks.len()];
                        self.collect(&item.blocks, Some(&flags));
                    }
                }
                BlockKind::Table(table) if !data => {
                    for row in &table.rows {
                        for (cell, column) in row.cells.iter().zip(&table.columns) {
                            match &cell.content {
                                CellContent::Rich(content) => self.collect_inline(content, false),
                                CellContent::Value { raw, .. } => {
                                    self.name_value(type_name(column), raw)
                                }
                                CellContent::List(items) => {
                                    for item in items {
                                        self.name_value(type_name(column), &item.raw);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn name_value(&mut self, ty: &str, raw: &str) {
        if matches!(ty, "id" | "term") && !self.names.contains_key(raw) {
            let n = self.number();
            self.names.insert(raw.to_string(), n);
        }
    }

    fn collect_inline(&mut self, content: &[Inline], data: bool) {
        for node in content {
            match &node.kind {
                InlineKind::Value(v) if !data => self.name_value(&v.type_name, &v.raw),
                InlineKind::Emphasis(c) | InlineKind::Strong(c) => self.collect_inline(c, data),
                InlineKind::Link { content, .. } => self.collect_inline(content, data),
                _ => {}
            }
        }
    }

    fn value(&mut self, ty: &str, raw: &str, data: bool) -> Result<Vec<Node>, RenderError> {
        use TypeName::*;
        let ty = TypeName::from_name(ty);
        if ty == Some(Math) && !data {
            return Ok(vec![Node::Math(Box::new(self.formula(raw)?))]);
        }
        let shown = match ty {
            Some(ty) if !data => self.locale.display(ty, raw).map_err(RenderError::Value)?,
            _ => raw.to_string(),
        };
        let length = shown.chars().count();
        let mut out = vec![Node::Text(shown)];
        let short = matches!(
            ty,
            Some(
                Count
                    | Number
                    | Percent
                    | Money
                    | Quantity
                    | Size
                    | Date
                    | Time
                    | Month
                    | Period
                    | Span
            )
        ) && length <= 48;
        if short {
            out = vec![Node::Keep(out)];
        }
        if matches!(
            ty,
            Some(Id | Ref | Hash | Path | Route | Cron | Regex | Uuid | SecretRef | Ip | Cidr)
        ) {
            out = vec![Node::Mono(out)];
        }
        if data {
            return Ok(out);
        }
        match ty {
            Some(Id | Term) => {
                if let Some(&n) = self.names.get(raw) {
                    out.insert(0, Node::Anchor(n));
                }
            }
            Some(Ref) => {
                if let Some(&n) = self.names.get(raw) {
                    out = vec![Node::Jump(n, out)];
                }
            }
            Some(Evidence) => {
                if let Some(&n) = self.images.get(raw) {
                    out = vec![Node::Jump(n, out)];
                }
            }
            _ => {}
        }
        Ok(out)
    }

    fn formula(&mut self, source: &str) -> Result<Formula, RenderError> {
        // The check has read it, with its place: `aligned` only as a block.
        let tree = math::parse(source, true).map_err(|_| RenderError::HasErrors)?;
        self.maths = true;
        Ok(Formula {
            tree,
            source: source.to_string(),
        })
    }

    fn inline(&mut self, content: &[Inline], data: bool) -> Result<Vec<Node>, RenderError> {
        let mut out = Vec::new();
        for node in content {
            match &node.kind {
                InlineKind::Text(t) => out.push(Node::Text(t.clone())),
                InlineKind::SoftBreak => out.push(Node::Text(" ".into())),
                InlineKind::Code(t) => out.push(Node::Code(t.clone())),
                InlineKind::Emphasis(c) => out.push(Node::Emph(self.inline(c, data)?)),
                InlineKind::Strong(c) => out.push(Node::Strong(self.inline(c, data)?)),
                InlineKind::Link { address, content } => {
                    let body = self.inline(content, data)?;
                    let target = address
                        .strip_prefix('#')
                        // A section only, never an `id` or `term` value.
                        .and_then(|k| self.ids.get(k).or_else(|| self.keys.get(k)));
                    match target {
                        Some(&n) => out.push(Node::Jump(n, body)),
                        None if safe_url(address) => out.push(Node::Url(address.clone(), body)),
                        None => out.extend(body),
                    }
                }
                InlineKind::Value(v) => out.extend(self.value(&v.type_name, &v.raw, data)?),
            }
        }
        Ok(out)
    }

    fn cell(&mut self, cell: &Cell, column: &Column, data: bool) -> Result<Vec<Node>, RenderError> {
        Ok(match &cell.content {
            CellContent::Blank => Vec::new(),
            CellContent::Rich(content) => self.inline(content, data)?,
            CellContent::Value { raw, .. } => self.value(type_name(column), raw, data)?,
            CellContent::List(items) => {
                let mut out = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(Node::Text(", ".into()));
                    }
                    out.extend(self.value(type_name(column), &item.raw, data)?);
                }
                out
            }
            CellContent::Marker { label } => vec![Node::Text(label.clone())],
        })
    }

    fn table(&mut self, table: &Table, data: bool) -> Result<Block, RenderError> {
        use TypeName::*;
        let columns = table
            .columns
            .iter()
            .map(|c| Head {
                name: c.name.clone(),
                right: matches!(
                    TypeName::from_name(type_name(c)),
                    Some(Count | Number | Percent | Money | Quantity | Size | Duration | Port)
                ),
            })
            .collect();
        let mut rows = Vec::new();
        for row in &table.rows {
            let mut cells = Vec::new();
            for (cell, column) in row.cells.iter().zip(&table.columns) {
                cells.push(self.cell(cell, column, data)?);
            }
            rows.push(Line {
                kind: row.kind,
                cells,
            });
        }
        Ok(Block::Table { columns, rows })
    }

    fn block(&mut self, block: &Source, data: bool) -> Result<Block, RenderError> {
        Ok(match &block.kind {
            BlockKind::Heading(h) => {
                let mut content = self.inline(&h.content, data)?;
                let anchor = match &h.id {
                    Some(id) => self.ids.get(id),
                    None => self.keys.get(&h.key),
                };
                if let Some(&n) = anchor {
                    content.insert(0, Node::Anchor(n));
                }
                Block::Heading {
                    level: h.level.clamp(2, 6),
                    content,
                }
            }
            BlockKind::Paragraph(content) => match content.as_slice() {
                [Inline {
                    kind: InlineKind::Value(v),
                    ..
                }] if !data && v.type_name == "math" && v.argument.is_some() => {
                    Block::Math(self.formula(&v.raw)?)
                }
                _ => Block::Paragraph(self.inline(content, data)?),
            },
            BlockKind::ValueText { raw, .. } => Block::Paragraph(vec![Node::Text(raw.clone())]),
            BlockKind::Image { alt, path } => Block::Image {
                // Only the first picture of a file is a link target.
                anchor: match self.images.get(path) {
                    Some(&n) if self.placed.insert(n) => n,
                    _ => 0,
                },
                alt: alt.clone(),
                path: path.clone(),
            },
            BlockKind::List { ordered, items } => {
                let loose = items.iter().any(|item| {
                    item.blocks.iter().skip(1).any(|b| {
                        matches!(
                            b.kind,
                            BlockKind::Paragraph(_)
                                | BlockKind::Code { .. }
                                | BlockKind::Image { .. }
                        )
                    })
                });
                let mut out = Vec::new();
                for item in items {
                    let blocks = item
                        .blocks
                        .iter()
                        .map(|b| self.block(b, data))
                        .collect::<Result<Vec<_>, _>>()?;
                    out.push(blocks);
                }
                Block::List {
                    ordered: *ordered,
                    tight: !loose,
                    items: out,
                }
            }
            BlockKind::Code { language, text } => Block::Code {
                language: language.clone(),
                text: text.clone(),
            },
            BlockKind::Table(table) => self.table(table, data)?,
            BlockKind::Broken(_) => return Err(RenderError::HasErrors),
        })
    }
}

fn type_name(column: &Column) -> &str {
    column.ty.as_ref().map_or("", |t| t.name.as_str())
}

fn front_value(
    key: &str,
    raw: &str,
    profile: Option<&Profile>,
    locale: &Locale,
) -> Result<String, RenderError> {
    match profile
        .and_then(|p| p.fields.get(key))
        .and_then(|(name, _)| TypeName::from_name(name))
    {
        Some(ty) => locale.display(ty, raw).map_err(RenderError::Value),
        None => Ok(raw.to_string()),
    }
}

pub(crate) fn build(report: &Report, theme: &Theme) -> Result<Model, RenderError> {
    let document = match &report.document {
        Some(document) if !report.has_errors() => document,
        _ => return Err(RenderError::HasErrors),
    };
    let wanted = document.front_value("theme").unwrap_or(DEFAULT_THEME);
    let given = format!("{}@{}", theme.name, theme.version);
    // A document without `theme` may be shown with any theme the caller picks.
    if document.front_value("theme").is_some() && wanted != given {
        return Err(RenderError::WrongTheme {
            wanted: wanted.to_string(),
            given,
        });
    }
    let lang = document.front_value("lang").map(String::from);
    let locale = theme.locale(lang.as_deref());

    let shown_lang = lang
        .clone()
        .unwrap_or_else(|| theme.default_locale().to_string());
    let mut meta = Vec::new();
    for field in &document.front {
        if !matches!(field.key.as_str(), "format" | "title" | "lang" | "theme") {
            let shown = front_value(&field.key, &field.raw, report.profile.as_ref(), locale)?;
            let label = field_label(report.profile.as_ref(), &field.key, &shown_lang);
            meta.push((label, shown));
        }
    }

    let mut build = Build {
        locale,
        names: HashMap::new(),
        ids: HashMap::new(),
        keys: HashMap::new(),
        images: BTreeMap::new(),
        placed: HashSet::new(),
        next: 0,
        maths: false,
    };
    let flags = tagged(&document.blocks);
    build.collect(&document.blocks, Some(&flags));
    let mut blocks = Vec::new();
    for (block, data) in document.blocks.iter().zip(&flags) {
        blocks.push(build.block(block, *data)?);
    }
    Ok(Model {
        title: document
            .front_value("title")
            .unwrap_or_default()
            .to_string(),
        lang: shown_lang,
        meta,
        blocks,
        maths: build.maths,
    })
}

/// What is known of an attached image.
pub(crate) struct Picture {
    pub mime: &'static str,
    pub pixels: u64,
}

/// An attached image that both outputs can show.
pub(crate) fn image<'a>(
    path: &str,
    attachments: &'a crate::Attachments,
) -> Result<(&'a [u8], Picture), RenderError> {
    const MAX_PIXELS: u64 = 40_000_000;
    let bytes = attachments
        .get(path)
        .ok_or_else(|| RenderError::MissingAttachment(path.to_string()))?;
    let bad = |why| RenderError::BadImage {
        name: path.to_string(),
        why,
    };
    let (mime, size) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let side = |at| {
            bytes
                .get(at..at + 4)
                .and_then(|b| b.try_into().ok())
                .map(|b| u64::from(u32::from_be_bytes(b)))
        };
        ("image/png", side(16).zip(side(20)))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let side = |at| {
            bytes
                .get(at..at + 2)
                .and_then(|b| b.try_into().ok())
                .map(|b| u64::from(u16::from_le_bytes(b)))
        };
        ("image/gif", side(6).zip(side(8)))
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", jpeg_size(bytes))
    } else {
        return Err(bad("Use a PNG, JPEG or GIF file"));
    };
    match size {
        Some((w, h)) if w > 0 && h > 0 && w.saturating_mul(h) <= MAX_PIXELS => Ok((
            bytes,
            Picture {
                mime,
                pixels: w * h,
            },
        )),
        Some(_) => Err(bad("Use a picture of at most 40 million pixels")),
        None => Err(bad("The file is damaged")),
    }
}

/// The width and height in the first frame header of a JPEG.
fn jpeg_size(bytes: &[u8]) -> Option<(u64, u64)> {
    let two = |at: usize| {
        let b = bytes.get(at..at + 2)?;
        Some(u64::from(b[0]) << 8 | u64::from(b[1]))
    };
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xff => at += 1,
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                return Some((two(at + 7)?, two(at + 5)?));
            }
            0x01 | 0xd0..=0xd8 => at += 2,
            _ => at += 2 + usize::try_from(two(at + 2)?).ok()?,
        }
    }
}
