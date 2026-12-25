//! The document tree.

use crate::diag::{Pos, Span};
use crate::value::{TypeName, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub front: Vec<Field>,
    pub blocks: Vec<Block>,
}

impl Document {
    pub fn front_value(&self, key: &str) -> Option<&str> {
        self.front
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.raw.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub raw: String,
    pub value: Option<Value>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub span: Span,
    pub kind: BlockKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(Box<Heading>),
    Paragraph(Vec<Inline>),
    /// The one value text of a bullet in a `{values}` list.
    ValueText {
        raw: String,
        span: Span,
    },
    Image {
        alt: String,
        path: String,
    },
    List {
        ordered: bool,
        items: Vec<Item>,
    },
    Code {
        language: String,
        /// Each line ends with a line feed.
        text: String,
    },
    Table(Table),
    /// A block with a syntax error, as its source lines.
    Broken(String),
}

impl Block {
    /// A heading with a syntax error. It ends the section before it, and what
    /// follows belongs to no tagged section (SPEC 2). Only a heading gives a
    /// broken block that starts with `#` and less than four spaces.
    pub fn is_broken_heading(&self) -> bool {
        matches!(&self.kind, BlockKind::Broken(text)
            if text.trim_start_matches(' ').starts_with('#')
                && text.len() - text.trim_start_matches(' ').len() < 4)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    /// 2 to 6. A wrong level (T1303) can be 1.
    pub level: usize,
    /// The section key.
    pub key: String,
    /// The explicit id.
    pub id: Option<String>,
    pub tag: Option<String>,
    pub argument: Option<String>,
    pub options: Vec<String>,
    pub content: Vec<Inline>,
    /// The parts of the key path, for headings that have one.
    pub path: Option<Vec<String>>,
}

impl Heading {
    pub fn has_key_path(&self) -> bool {
        matches!(
            self.tag.as_deref(),
            Some("map" | "item" | "list" | "values" | "string" | "json")
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub span: Span,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

impl Table {
    pub fn column(&self, key: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.key == key)
    }
}

/// The type written in a header cell or a Type cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeSpec {
    pub name: String,
    pub argument: Option<String>,
    pub pos: Pos,
}

impl TypeSpec {
    pub fn known(&self) -> Option<TypeName> {
        TypeName::from_name(&self.name)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub key: String,
    pub ty: Option<TypeSpec>,
    /// `list`, `sum` and `optional`, in this order.
    pub list: bool,
    pub sum: bool,
    pub optional: bool,
    /// The key was written with `#`.
    pub explicit_key: bool,
    pub span: Span,
    /// The cell as written, kept by `fmt` for a header that is wrong.
    pub source: String,
    /// Set for a header with a wrong shape, option or argument.
    pub problem: Option<HeaderProblem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderProblem {
    Shape,
    Option,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Data,
    Subtotal,
    Total,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    pub cells: Vec<Cell>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub span: Span,
    pub content: CellContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellContent {
    Blank,
    Rich(Vec<Inline>),
    Value {
        raw: String,
        value: Option<Value>,
        /// Written as inline code.
        code: bool,
    },
    List(Vec<ListItem>),
    /// The marker of a total or subtotal row.
    Marker {
        label: String,
    },
}

impl Cell {
    /// The text a reader sees.
    pub fn plain_text(&self) -> String {
        match &self.content {
            CellContent::Blank => String::new(),
            CellContent::Rich(content) => plain_text(content),
            CellContent::Value { raw, .. } => raw.clone(),
            CellContent::List(items) => items
                .iter()
                .map(|i| i.raw.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            CellContent::Marker { label } => label.clone(),
        }
    }

    pub fn value(&self) -> Option<&Value> {
        match &self.content {
            CellContent::Value { value, .. } => value.as_ref(),
            _ => None,
        }
    }

    pub fn is_blank(&self) -> bool {
        self.content == CellContent::Blank
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub raw: String,
    pub value: Option<Value>,
    pub pos: Pos,
    /// The item holds a comma that is not followed by a space (T1502).
    pub bad_comma: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    pub span: Span,
    pub kind: InlineKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineKind {
    Text(String),
    SoftBreak,
    Code(String),
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    Link {
        address: String,
        content: Vec<Inline>,
    },
    Value(Box<InlineValue>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineValue {
    pub type_name: String,
    pub argument: Option<String>,
    pub raw: String,
    pub value: Option<Value>,
    pub content_pos: Pos,
    pub type_pos: Pos,
    /// Written as inline code.
    pub code: bool,
}

/// The text without marks. Values and links give their text.
pub fn plain_text(content: &[Inline]) -> String {
    let mut out = String::new();
    push_plain(content, &mut out);
    out
}

fn push_plain(content: &[Inline], out: &mut String) {
    for node in content {
        match &node.kind {
            InlineKind::Text(t) | InlineKind::Code(t) => out.push_str(t),
            InlineKind::SoftBreak => out.push(' '),
            InlineKind::Emphasis(c) | InlineKind::Strong(c) => push_plain(c, out),
            InlineKind::Link { content, .. } => push_plain(content, out),
            InlineKind::Value(v) => out.push_str(&v.raw),
        }
    }
}

impl Document {
    /// The names of the files that images and `evidence` values point at.
    pub fn referenced_files(&self) -> Vec<String> {
        let mut out = std::collections::BTreeSet::new();
        referenced(&self.blocks, &mut out);
        out.into_iter().collect()
    }
}

fn referenced(blocks: &[Block], out: &mut std::collections::BTreeSet<String>) {
    for block in blocks {
        match &block.kind {
            BlockKind::Image { path, .. } => {
                out.insert(path.clone());
            }
            BlockKind::Heading(h) => referenced_inline(&h.content, out),
            BlockKind::Paragraph(content) => referenced_inline(content, out),
            BlockKind::List { items, .. } => {
                for item in items {
                    referenced(&item.blocks, out);
                }
            }
            BlockKind::Table(t) => {
                for row in &t.rows {
                    for (cell, column) in row.cells.iter().zip(&t.columns) {
                        let evidence = column.ty.as_ref().is_some_and(|t| t.name == "evidence");
                        match &cell.content {
                            CellContent::Rich(content) => referenced_inline(content, out),
                            CellContent::Value { raw, .. } if evidence => {
                                out.insert(raw.clone());
                            }
                            CellContent::List(items) if evidence => {
                                out.extend(items.iter().map(|i| i.raw.clone()));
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

fn referenced_inline(content: &[Inline], out: &mut std::collections::BTreeSet<String>) {
    for node in content {
        match &node.kind {
            InlineKind::Value(v) if v.type_name == "evidence" => {
                out.insert(v.raw.clone());
            }
            InlineKind::Emphasis(c) | InlineKind::Strong(c) => referenced_inline(c, out),
            _ => {}
        }
    }
}
