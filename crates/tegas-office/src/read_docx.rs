//! Reading what a Word file shows.

use std::collections::{BTreeMap, HashMap, HashSet};

use roxmltree::Node;

use crate::embed::hash;
use crate::xml::{self, attr, child, children, Rel};
use crate::zip::Package;
use crate::OfficeError;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub struck: bool,
    pub hidden: bool,
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Title,
    Heading(usize),
    Text,
    Bullet(usize),
    Number(usize, u32),
    Continue(usize),
    Code,
}

#[derive(Debug, Default)]
pub(crate) struct Cell {
    pub runs: Vec<Run>,
    pub merged: bool,
}

#[derive(Debug)]
pub(crate) enum Block {
    Paragraph(Kind, Vec<Run>),
    Table {
        rows: Vec<Vec<Cell>>,
        header: bool,
        /// The table of front matter fields that export writes.
        fields: bool,
    },
    Image {
        alt: String,
        sha: String,
        kind: &'static str,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Default)]
pub(crate) struct Docx {
    pub lang: Option<String>,
    pub blocks: Vec<Block>,
    /// Text outside the body: headers, footers, notes and comments.
    pub around: Vec<(&'static str, String)>,
    /// Things that have no place in a draft. They also count as content when
    /// a source is compared.
    pub odd: Vec<String>,
}

#[derive(Clone, Copy, Default)]
struct Style {
    kind: Option<Kind>,
    code: bool,
    hidden: bool,
    struck: bool,
}

struct Reader<'p> {
    package: &'p Package,
    rels: BTreeMap<String, Rel>,
    styles: HashMap<String, Style>,
    lists: HashMap<(String, usize), Level>,
    /// The next number, by shared list definition and level.
    counters: HashMap<(String, usize), u32>,
    /// The lists that have been used, by list and level.
    started: HashSet<(String, usize)>,
    bookmarks: HashMap<String, String>,
    out: Docx,
}

/// A switch such as `<w:b/>`, which `w:val="0"` turns off.
fn on(properties: Option<Node>, name: &str) -> Option<bool> {
    let node = child(properties?, name)?;
    Some(!matches!(attr(node, "val"), Some("0" | "false" | "none")))
}

fn value<'a>(properties: Option<Node<'a, '_>>, name: &str) -> Option<&'a str> {
    attr(child(properties?, name)?, "val")
}

fn monospace(font: &str) -> bool {
    let font = font.to_ascii_lowercase();
    ["mono", "courier", "consolas", "menlo"]
        .iter()
        .any(|m| font.contains(m))
}

/// Text that a reader cannot see: white without a fill, or tiny.
fn invisible(properties: Option<Node>) -> bool {
    let white = value(properties, "color").is_some_and(|c| c.eq_ignore_ascii_case("ffffff"))
        && properties.and_then(|p| child(p, "shd")).is_none();
    let tiny = value(properties, "sz")
        .and_then(|s| s.parse::<u32>().ok())
        .is_some_and(|s| s < 8);
    white || tiny
}

fn read_styles(bytes: &[u8]) -> Result<HashMap<String, Style>, OfficeError> {
    let doc = xml::parse(bytes)?;
    let mut raw: HashMap<&str, (Style, Option<&str>)> = HashMap::new();
    for node in children(doc.root_element(), "style") {
        let Some(id) = attr(node, "styleId") else {
            continue;
        };
        let name = value(Some(node), "name").unwrap_or(id).to_ascii_lowercase();
        let number = |prefix: &str| {
            name.strip_prefix(prefix)
                .map(str::trim)
                .and_then(|n| {
                    if n.is_empty() {
                        Some(1)
                    } else {
                        n.parse().ok()
                    }
                })
                .map(|n: usize| n.min(9))
        };
        let kind = if name == "title" {
            Some(Kind::Title)
        } else if let Some(n) = number("heading ") {
            Some(Kind::Heading(n))
        } else if let Some(n) = number("list continue") {
            Some(Kind::Continue(n))
        } else if name.contains("code") || name.contains("preformatted") {
            Some(Kind::Code)
        } else {
            None
        };
        let text = child(node, "rPr");
        let style = Style {
            kind,
            code: value(Some(node), "name").is_some_and(|n| n == "Code Char"),
            hidden: on(text, "vanish").unwrap_or(false) || invisible(text),
            struck: on(text, "strike").unwrap_or(false) || on(text, "dstrike").unwrap_or(false),
        };
        raw.insert(id, (style, value(Some(node), "basedOn")));
    }
    let mut out = HashMap::new();
    for (id, (style, parent)) in &raw {
        let mut style = *style;
        let mut next = *parent;
        // A limit, because styles can point at each other.
        for _ in 0..16 {
            let Some((up, above)) = next.and_then(|p| raw.get(p)) else {
                break;
            };
            style.hidden |= up.hidden;
            style.struck |= up.struck;
            style.kind = style.kind.or(up.kind);
            next = *above;
        }
        out.insert(id.to_string(), style);
    }
    Ok(out)
}

fn read_lists(bytes: &[u8]) -> Result<HashMap<(String, usize), Level>, OfficeError> {
    let doc = xml::parse(bytes)?;
    let level = |node: Node| {
        attr(node, "ilvl")
            .and_then(|l| l.parse::<usize>().ok())
            .filter(|&l| l < 9)
    };
    let mut kinds = HashMap::new();
    for list in children(doc.root_element(), "abstractNum") {
        for lvl in children(list, "lvl") {
            if let (Some(id), Some(l)) = (attr(list, "abstractNumId"), level(lvl)) {
                let bullet = value(Some(lvl), "numFmt") == Some("bullet");
                let start = value(Some(lvl), "start")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1);
                kinds.insert((id, l), (bullet, start));
            }
        }
    }
    let mut out = HashMap::new();
    for num in children(doc.root_element(), "num") {
        let (Some(id), Some(list)) = (attr(num, "numId"), value(Some(num), "abstractNumId")) else {
            continue;
        };
        for l in 0..9 {
            if let Some(&(bullet, start)) = kinds.get(&(list, l)) {
                let level = Level {
                    shared: list.to_string(),
                    bullet,
                    start,
                    again: None,
                };
                out.insert((id.to_string(), l), level);
            }
        }
        for change in children(num, "lvlOverride") {
            let start = value(Some(change), "startOverride").and_then(|s| s.parse().ok());
            if let (Some(l), Some(start)) = (level(change), start) {
                if let Some(entry) = out.get_mut(&(id.to_string(), l)) {
                    entry.again = Some(start);
                }
            }
        }
    }
    Ok(out)
}

/// One level of one list.
#[derive(Clone)]
struct Level {
    /// The definition that lists share. They count on together.
    shared: String,
    bullet: bool,
    start: u32,
    /// The number this list starts again at.
    again: Option<u32>,
}

#[derive(Default)]
struct Paragraph {
    runs: Vec<Run>,
    images: Vec<Block>,
    /// The instruction of an open field, and whether its result is skipped.
    field: Vec<(String, bool)>,
}

impl Paragraph {
    fn push(&mut self, run: Run) {
        if run.text.is_empty() || self.field.iter().any(|f| f.1) {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            let same = Run {
                text: run.text.clone(),
                ..last.clone()
            } == run;
            if same {
                last.text.push_str(&run.text);
                return;
            }
        }
        self.runs.push(run);
    }
}

fn page_field(instruction: &str) -> bool {
    matches!(
        instruction.split_whitespace().next(),
        Some("PAGE" | "NUMPAGES" | "SECTIONPAGES")
    )
}

impl Reader<'_> {
    fn odd(&mut self, what: impl Into<String>) {
        self.out.odd.push(what.into());
    }

    fn inline(&mut self, node: Node, paragraph: &mut Paragraph, base: &Run) {
        for node in node.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "r" => self.run(node, paragraph, base),
                "hyperlink" => {
                    let link = match (attr(node, "id"), attr(node, "anchor")) {
                        (Some(id), _) => self.rels.get(id).map(|r| r.target.clone()),
                        (None, Some(anchor)) => Some(format!(
                            "#{}",
                            self.bookmarks.get(anchor).map_or(anchor, String::as_str)
                        )),
                        _ => None,
                    };
                    let base = Run {
                        link,
                        ..base.clone()
                    };
                    self.inline(node, paragraph, &base);
                }
                "fldSimple" => {
                    let instruction = attr(node, "instr").unwrap_or("");
                    if !page_field(instruction) {
                        self.odd(format!("field: {}", instruction.trim()));
                        self.inline(node, paragraph, base);
                    }
                }
                "del" | "moveFrom" => {
                    self.odd("tracked change: removed text");
                    self.inline(node, paragraph, base);
                }
                "ins" | "moveTo" => {
                    self.odd("tracked change: added text");
                    self.inline(node, paragraph, base);
                }
                "oMath" | "oMathPara" => {
                    let text: String = node
                        .descendants()
                        .filter(|n| n.tag_name().name() == "t")
                        .filter_map(|n| n.text())
                        .collect();
                    self.odd(format!("formula: {text}"));
                }
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.inline(node, paragraph, base);
                }
                "pPr" => {}
                _ => self.inline(node, paragraph, base),
            }
        }
    }

    fn run(&mut self, node: Node, paragraph: &mut Paragraph, base: &Run) {
        let properties = child(node, "rPr");
        let style = value(properties, "rStyle")
            .and_then(|s| self.styles.get(s))
            .copied()
            .unwrap_or_default();
        let font = properties
            .and_then(|p| child(p, "rFonts"))
            .and_then(|f| attr(f, "ascii"));
        let look = Run {
            text: String::new(),
            bold: base.bold || on(properties, "b").unwrap_or(false),
            italic: base.italic || on(properties, "i").unwrap_or(false),
            code: base.code || style.code || font.is_some_and(monospace),
            struck: base.struck
                || style.struck
                || on(properties, "strike").unwrap_or(false)
                || on(properties, "dstrike").unwrap_or(false),
            hidden: base.hidden
                || style.hidden
                || on(properties, "vanish").unwrap_or(false)
                || invisible(properties),
            link: base.link.clone(),
        };
        let text = |t: &str| Run {
            text: t.to_string(),
            ..look.clone()
        };
        for part in node.children().filter(Node::is_element) {
            match part.tag_name().name() {
                "t" | "delText" => paragraph.push(text(part.text().unwrap_or(""))),
                "tab" | "ptab" => paragraph.push(text("\t")),
                "br" | "cr" => {
                    if attr(part, "type").is_none() {
                        paragraph.push(text("\n"));
                    }
                }
                "noBreakHyphen" => paragraph.push(text("-")),
                "sym" => self.odd(format!("symbol: {}", attr(part, "char").unwrap_or(""))),
                "fldChar" => match attr(part, "fldCharType") {
                    Some("begin") => paragraph.field.push((String::new(), false)),
                    Some("separate") => {
                        if let Some(field) = paragraph.field.last_mut() {
                            field.1 = page_field(&field.0);
                            if !field.1 {
                                let what = format!("field: {}", field.0.trim());
                                self.odd(what);
                            }
                        }
                    }
                    _ => {
                        paragraph.field.pop();
                    }
                },
                "instrText" => {
                    if let Some(field) = paragraph.field.last_mut() {
                        field.0.push_str(part.text().unwrap_or(""));
                    }
                }
                "drawing" => self.drawing(part, paragraph),
                "pict" | "object" => {
                    let shape: String = part
                        .descendants()
                        .filter_map(|n| attr(n, "string").or_else(|| n.text()))
                        .collect();
                    self.odd(format!("drawing or embedded object: {}", shape.trim()));
                }
                "footnoteReference" | "endnoteReference" | "commentReference" => {
                    self.odd("note or comment mark");
                }
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.inline(part, paragraph, base);
                }
                _ => {}
            }
        }
    }

    fn drawing(&mut self, node: Node, paragraph: &mut Paragraph) {
        let find = |name: &str| node.descendants().find(|n| n.tag_name().name() == name);
        let alt = find("docPr")
            .and_then(|n| attr(n, "descr"))
            .unwrap_or("")
            .to_string();
        let package = self.package;
        let bytes = find("blip")
            .and_then(|n| attr(n, "embed"))
            .and_then(|id| self.rels.get(id))
            .filter(|r| !r.external)
            .and_then(|r| package.get(&r.target));
        for text in node.descendants().filter(|n| n.tag_name().name() == "t") {
            self.odd(format!("text in a drawing: {}", text.text().unwrap_or("")));
        }
        let kind = bytes.and_then(|b| {
            if b.starts_with(b"\x89PNG") {
                Some("png")
            } else if b.starts_with(&[0xFF, 0xD8]) {
                Some("jpg")
            } else {
                None
            }
        });
        match (bytes, kind) {
            (Some(bytes), Some(kind)) => paragraph.images.push(Block::Image {
                alt,
                sha: hash(bytes),
                kind,
                bytes: bytes.to_vec(),
            }),
            _ => self.odd(format!("shape, chart or unknown picture: {alt}")),
        }
    }

    fn paragraph(&mut self, node: Node) -> (Kind, Paragraph) {
        let properties = child(node, "pPr");
        let style = value(properties, "pStyle")
            .and_then(|s| self.styles.get(s))
            .copied()
            .unwrap_or_default();
        let mut kind = style.kind.unwrap_or(Kind::Text);
        let numbering = properties.and_then(|p| child(p, "numPr"));
        let list = value(numbering, "numId").filter(|&n| n != "0");
        if let (Some(list), false) = (list, matches!(kind, Kind::Heading(_))) {
            let level = value(numbering, "ilvl")
                .and_then(|l| l.parse::<usize>().ok())
                .unwrap_or(0)
                .min(8);
            let key = (list.to_string(), level);
            kind = match self.lists.get(&key) {
                Some(found) if !found.bullet => {
                    let shared = (found.shared.clone(), level);
                    let again = found.again.filter(|_| self.started.insert(key.clone()));
                    let number = again
                        .or_else(|| self.counters.get(&shared).copied())
                        .unwrap_or(found.start);
                    self.counters
                        .insert(shared.clone(), number.saturating_add(1));
                    // A deeper level starts again below the next item.
                    self.counters.retain(|k, _| k.0 != shared.0 || k.1 <= level);
                    Kind::Number(level, number)
                }
                _ => Kind::Bullet(level),
            };
        }
        let base = Run {
            hidden: style.hidden,
            struck: style.struck,
            ..Run::default()
        };
        let mut paragraph = Paragraph::default();
        self.inline(node, &mut paragraph, &base);
        (kind, paragraph)
    }

    fn table(&mut self, node: Node) {
        let mut rows = Vec::new();
        let mut header = false;
        for (r, row) in node
            .descendants()
            .filter(|n| n.tag_name().name() == "tr")
            .filter(|n| n.ancestors().find(|a| a.tag_name().name() == "tbl") == Some(node))
            .enumerate()
        {
            let properties = child(row, "trPr");
            if r == 0 {
                header = on(properties, "tblHeader").unwrap_or(false);
            }
            if on(properties, "hidden").unwrap_or(false) {
                self.odd("hidden table row");
            }
            let mut cells = Vec::new();
            for cell in row.descendants().filter(|n| {
                n.tag_name().name() == "tc"
                    && n.ancestors().find(|a| a.tag_name().name() == "tr") == Some(row)
            }) {
                let properties = child(cell, "tcPr");
                let mut out = Cell {
                    merged: properties.is_some_and(|p| {
                        child(p, "gridSpan").is_some()
                            || child(p, "vMerge").is_some()
                            || child(p, "hMerge").is_some()
                    }),
                    ..Cell::default()
                };
                for p in cell.descendants().filter(|n| n.tag_name().name() == "p") {
                    if p.ancestors().find(|a| a.tag_name().name() == "tc") != Some(cell) {
                        continue;
                    }
                    let (_, mut paragraph) = self.paragraph(p);
                    if !paragraph.images.is_empty() {
                        self.odd("picture in a table cell");
                    }
                    if !out.runs.is_empty() && !paragraph.runs.is_empty() {
                        out.runs.push(Run {
                            text: "\n".into(),
                            ..Run::default()
                        });
                    }
                    out.runs.append(&mut paragraph.runs);
                }
                if cell.descendants().any(|n| n.tag_name().name() == "tbl") {
                    self.odd("table inside a table");
                    let text: String = cell
                        .descendants()
                        .filter(|n| n.tag_name().name() == "t")
                        .filter_map(|n| n.text())
                        .collect();
                    self.odd(format!("cell with a table: {text}"));
                }
                cells.push(out);
            }
            rows.push(cells);
        }
        let fields = child(node, "tblPr")
            .and_then(|p| child(p, "tblCaption"))
            .is_some_and(|c| attr(c, "val") == Some("tegas-fields"));
        self.out.blocks.push(Block::Table {
            rows,
            header,
            fields,
        });
    }

    fn body(&mut self, node: Node) {
        for node in node.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "p" => {
                    let (kind, paragraph) = self.paragraph(node);
                    if !paragraph.runs.is_empty() || kind == Kind::Code {
                        self.out.blocks.push(Block::Paragraph(kind, paragraph.runs));
                    }
                    self.out.blocks.extend(paragraph.images);
                }
                "tbl" => self.table(node),
                "sectPr" => {}
                "altChunk" => self.odd("imported text block (altChunk)"),
                "AlternateContent" => {
                    self.odd("alternate content");
                    self.body(node);
                }
                _ => self.body(node),
            }
        }
    }

    /// The text of a header, footer, note or comment part.
    fn side(&mut self, part: &str, what: &'static str) -> Result<(), OfficeError> {
        let package = self.package;
        let Some(bytes) = package.get(part) else {
            return Ok(());
        };
        let doc = xml::parse(bytes)?;
        let own = xml::rels(package, part)?;
        let main = std::mem::replace(&mut self.rels, own);
        for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
            let (_, paragraph) = self.paragraph(p);
            let text: String = paragraph
                .runs
                .iter()
                .map(|r| {
                    let mark = if r.hidden { "[hidden] " } else { "" };
                    format!("{mark}{}", r.text)
                })
                .collect();
            if !paragraph.images.is_empty() {
                self.odd(format!("picture in a {what}"));
            }
            let entry = (what, text);
            if !entry.1.trim().is_empty() && !self.out.around.contains(&entry) {
                self.out.around.push(entry);
            }
        }
        self.rels = main;
        Ok(())
    }
}

pub(crate) fn read(package: &Package) -> Result<Docx, OfficeError> {
    let main = xml::main_part(package, "word/")?;
    let rels = xml::rels(package, &main)?;
    let part = |kind: &str| {
        rels.values()
            .find(|r| r.kind == kind && !r.external)
            .and_then(|r| package.get(&r.target))
    };
    let styles = part("styles")
        .map(read_styles)
        .transpose()?
        .unwrap_or_default();
    let lists = part("numbering")
        .map(read_lists)
        .transpose()?
        .unwrap_or_default();
    let mut lang = None;
    if let Some(bytes) = part("styles") {
        lang = xml::parse(bytes)?
            .descendants()
            .find(|n| n.tag_name().name() == "lang")
            .and_then(|n| attr(n, "val"))
            .map(String::from);
    }
    let sides: Vec<(String, &'static str)> = rels
        .values()
        .filter_map(|r| {
            let what = match r.kind.as_str() {
                "header" => "header",
                "footer" => "footer",
                "footnotes" => "footnote",
                "endnotes" => "endnote",
                "comments" => "comment",
                _ => return None,
            };
            Some((r.target.clone(), what))
        })
        .collect();
    let ole = rels
        .values()
        .filter(|r| {
            matches!(
                r.kind.as_str(),
                "oleObject" | "package" | "aFChunk" | "control"
            )
        })
        .count();
    let bytes = package
        .get(&main)
        .ok_or_else(|| OfficeError::new("The document part is missing"))?;
    let doc = xml::parse(bytes)?;
    let mut bookmarks = HashMap::new();
    for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
        for mark in p
            .descendants()
            .filter(|n| n.tag_name().name() == "bookmarkStart")
        {
            if let Some(name) = attr(mark, "name") {
                let text: String = p
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                bookmarks.insert(name.to_string(), text);
            }
        }
    }
    let mut reader = Reader {
        package,
        rels,
        styles,
        lists,
        counters: HashMap::new(),
        started: HashSet::new(),
        bookmarks,
        out: Docx {
            lang,
            ..Docx::default()
        },
    };
    let root = doc.root_element();
    if child(root, "background").is_some() {
        reader.odd("page background");
    }
    if let Some(body) = child(root, "body") {
        reader.body(body);
    }
    for (target, what) in sides {
        reader.side(&target, what)?;
    }
    for _ in 0..ole {
        reader.odd("embedded file or control");
    }
    Ok(reader.out)
}
