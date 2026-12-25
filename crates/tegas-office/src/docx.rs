//! Writing a Word file.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use tegas_core::ast::{Block, BlockKind, CellContent, Inline, InlineKind, RowKind, Table};
use tegas_core::value::TypeName;
use tegas_theme::{
    Edge, Footer, Headings, Layout, Length, PageSize, Palette, Tables, Theme, Title, Unit,
};

use crate::omml::{self, NS as M};
use crate::render::{Loaded, Sections};
use crate::xml::{esc, HEAD};
use crate::{embed, zip, OfficeError};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const MIME: &str = "application/vnd.openxmlformats-officedocument.";

/// Thousandths of a length in its own unit.
fn milli(length: &Length) -> u64 {
    let text = length.number.to_string();
    let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
    let frac: String = frac.chars().chain("000".chars()).take(3).collect();
    whole.parse::<u64>().unwrap_or(0) * 1000 + frac.parse::<u64>().unwrap_or(0)
}

/// Twentieths of a point.
fn twips(length: &Length) -> u64 {
    match length.unit {
        Unit::Pt => milli(length) * 20 / 1000,
        Unit::Mm => milli(length) * 7200 / 127_000,
    }
}

fn half_points(length: &Length) -> u64 {
    twips(length) / 10
}

struct Page {
    width: u64,
    height: u64,
    /// The width between the margins.
    text: u64,
    tall: u64,
}

fn page(theme: &Theme) -> Page {
    let (width, height) = match theme.page_size {
        PageSize::A4 => (11906, 16838),
        PageSize::A5 => (8391, 11906),
        PageSize::Letter => (12240, 15840),
        PageSize::Legal => (12240, 20160),
    };
    let m = &theme.margin;
    Page {
        width,
        height,
        text: width - twips(&m.left) - twips(&m.right),
        tall: height - twips(&m.top) - twips(&m.bottom),
    }
}

fn hex(color: &str) -> &str {
    color.trim_start_matches('#')
}

/// A fill in a colour of the theme part, for a paragraph or a cell.
fn shade(color: &str, name: &str) -> String {
    format!(
        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\" w:themeFill=\"{name}\"/>",
        hex(color)
    )
}

/// One line of a border, `size` in eighths of a point.
fn edge(side: &str, kind: &str, size: u32, space: u32, color: &str, name: &str) -> String {
    format!(
        "<w:{side} w:val=\"{kind}\" w:sz=\"{size}\" w:space=\"{space}\" w:color=\"{}\" w:themeColor=\"{name}\"/>",
        hex(color)
    )
}

/// The pixel size of a PNG or JPEG picture.
fn picture(bytes: &[u8]) -> Option<(&'static str, u64, u64)> {
    let be = |at: usize, n: usize| {
        bytes
            .get(at..at + n)
            .map(|s| s.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b)))
    };
    let found = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("png", be(16, 4)?, be(20, 4)?)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut at = 2;
        loop {
            if *bytes.get(at)? != 0xFF {
                return None;
            }
            let marker = *bytes.get(at + 1)?;
            if marker == 0xFF {
                at += 1;
                continue;
            }
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                break ("jpeg", be(at + 7, 2)?, be(at + 5, 2)?);
            }
            at += 2 + be(at + 2, 2)? as usize;
        }
    } else {
        return None;
    };
    (found.1 > 0 && found.2 > 0 && found.1 <= 100_000 && found.2 <= 100_000).then_some(found)
}

#[derive(Clone, Copy, Default)]
struct Look<'a> {
    bold: bool,
    italic: bool,
    code: bool,
    style: Option<&'a str>,
    /// A smaller size in half points, for a table that is too wide.
    size: Option<u64>,
}

/// One text run. Line breaks and tabs become their elements.
fn run(out: &mut String, text: &str, look: Look) {
    out.push_str("<w:r><w:rPr>");
    if let Some(style) = look.style.or(look.code.then_some("CodeChar")) {
        let _ = write!(out, "<w:rStyle w:val=\"{style}\"/>");
    }
    if look.bold {
        out.push_str("<w:b/>");
    }
    if look.italic {
        out.push_str("<w:i/>");
    }
    if let Some(size) = look.size {
        let _ = write!(out, "<w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>");
    }
    out.push_str("</w:rPr>");
    for (i, piece) in text.split('\t').enumerate() {
        if i > 0 {
            out.push_str("<w:tab/>");
        }
        let _ = write!(out, "<w:t xml:space=\"preserve\">{}</w:t>", esc(piece));
    }
    out.push_str("</w:r>");
}

struct Writer<'a> {
    doc: &'a Loaded<'a>,
    page: Page,
    body: String,
    /// Relationships of the main part: id, type, target, external.
    rels: Vec<(String, String, String, bool)>,
    media: Vec<(String, Vec<u8>)>,
    bookmarks: HashMap<String, String>,
    /// One `w:num` for each numbered list, by level.
    numbered: Vec<usize>,
    pictures: usize,
    /// The choices of the theme, as far as this document can use them.
    layout: Layout,
    colors: Palette,
    /// The text now written is on a band of the accent colour.
    on_accent: bool,
}

impl Writer<'_> {
    fn rel(&mut self, kind: &str, target: &str, external: bool) -> String {
        let id = format!("rId{}", self.rels.len() + 1);
        self.rels
            .push((id.clone(), format!("{REL}{kind}"), target.into(), external));
        id
    }

    fn inlines(
        &mut self,
        out: &mut String,
        content: &[Inline],
        look: Look,
        verbatim: bool,
    ) -> Result<(), OfficeError> {
        for node in content {
            match &node.kind {
                InlineKind::Text(t) => run(out, t, look),
                InlineKind::SoftBreak => run(out, " ", look),
                InlineKind::Code(t) => run(out, t, Look { code: true, ..look }),
                InlineKind::Emphasis(c) => self.inlines(
                    out,
                    c,
                    Look {
                        italic: true,
                        ..look
                    },
                    verbatim,
                )?,
                InlineKind::Strong(c) => {
                    self.inlines(out, c, Look { bold: true, ..look }, verbatim)?
                }
                InlineKind::Link { address, content } => {
                    match address.strip_prefix('#') {
                        Some(key) => {
                            let name = self.bookmarks.get(key).cloned().unwrap_or_default();
                            let _ = write!(out, "<w:hyperlink w:anchor=\"{name}\">");
                        }
                        None => {
                            let id = self.rel("hyperlink", address, true);
                            let _ = write!(out, "<w:hyperlink r:id=\"{id}\">");
                        }
                    }
                    let link = Look {
                        style: Some(if self.on_accent {
                            "HyperlinkOnAccent"
                        } else {
                            "Hyperlink"
                        }),
                        ..look
                    };
                    self.inlines(out, content, link, verbatim)?;
                    out.push_str("</w:hyperlink>");
                }
                InlineKind::Value(v) if v.type_name == "math" && !verbatim => {
                    formula(out, &v.raw, v.argument.is_some())?;
                }
                InlineKind::Value(v) => {
                    let text = match TypeName::from_name(&v.type_name) {
                        Some(ty) if !verbatim => self.doc.show(ty, &v.raw)?,
                        _ => v.raw.clone(),
                    };
                    run(out, &text, look);
                }
            }
        }
        Ok(())
    }

    fn paragraph(&mut self, properties: &str, runs: &str) {
        let _ = write!(self.body, "<w:p><w:pPr>{properties}</w:pPr>{runs}</w:p>");
    }

    fn text_paragraph(&mut self, style: &str, text: &str) {
        let mut runs = String::new();
        run(&mut runs, text, Look::default());
        self.paragraph(&format!("<w:pStyle w:val=\"{style}\"/>"), &runs);
    }

    /// `level` is the list depth of the blocks, 0 outside lists.
    fn block(&mut self, block: &Block, verbatim: bool, level: usize) -> Result<(), OfficeError> {
        let indent = |level: usize| {
            if level == 0 {
                String::new()
            } else {
                format!("<w:ind w:left=\"{}\"/>", level * 720)
            }
        };
        match &block.kind {
            BlockKind::Heading(h) => {
                let mut runs = String::new();
                let name = self.bookmarks.get(&h.key).cloned();
                let at = block.span.start.line;
                if let Some(name) = &name {
                    let _ = write!(runs, "<w:bookmarkStart w:id=\"{at}\" w:name=\"{name}\"/>");
                }
                let style = h.level.saturating_sub(1).clamp(1, 5);
                self.on_accent = style == 1 && self.layout.headings == Headings::Band;
                self.inlines(&mut runs, &h.content, Look::default(), verbatim)?;
                self.on_accent = false;
                if name.is_some() {
                    let _ = write!(runs, "<w:bookmarkEnd w:id=\"{at}\"/>");
                }
                self.paragraph(&format!("<w:pStyle w:val=\"Heading{style}\"/>"), &runs);
            }
            BlockKind::Paragraph(content) => {
                let mut runs = String::new();
                self.inlines(&mut runs, content, Look::default(), verbatim)?;
                let style = if level == 0 {
                    String::new()
                } else {
                    let n = if level == 1 {
                        String::new()
                    } else {
                        level.to_string()
                    };
                    format!("<w:pStyle w:val=\"ListContinue{n}\"/>")
                };
                self.paragraph(&style, &runs);
            }
            BlockKind::ValueText { raw, .. } => {
                let mut runs = String::new();
                run(&mut runs, raw, Look::default());
                self.paragraph("", &runs);
            }
            BlockKind::List { ordered, items } => {
                let num = if *ordered {
                    self.numbered.push(level);
                    self.numbered.len() + 1
                } else {
                    1
                };
                for item in items {
                    let number = format!(
                        "<w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num}\"/></w:numPr>"
                    );
                    let mut blocks = item.blocks.iter();
                    let mut runs = String::new();
                    match blocks.next().map(|b| &b.kind) {
                        Some(BlockKind::Paragraph(c)) => {
                            self.inlines(&mut runs, c, Look::default(), verbatim)?
                        }
                        Some(BlockKind::ValueText { raw, .. }) => {
                            run(&mut runs, raw, Look::default())
                        }
                        _ => {}
                    }
                    self.paragraph(&number, &runs);
                    for more in blocks {
                        self.block(more, verbatim, level + 1)?;
                    }
                }
            }
            BlockKind::Code { text, .. } => {
                for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
                    let mut runs = String::new();
                    run(&mut runs, line, Look::default());
                    self.paragraph(
                        &format!("<w:pStyle w:val=\"TegasCode\"/>{}", indent(level)),
                        &runs,
                    );
                }
            }
            BlockKind::Image { alt, path } => self.image(alt, path, &indent(level))?,
            BlockKind::Table(table) => self.table(table, verbatim)?,
            BlockKind::Broken(_) => {
                return Err(OfficeError::new(
                    "The document has a block with errors. Fix it and export again",
                ))
            }
        }
        Ok(())
    }

    fn image(&mut self, alt: &str, path: &str, indent: &str) -> Result<(), OfficeError> {
        let bytes = self
            .doc
            .files
            .iter()
            .find(|f| f.0 == path)
            .map(|f| &f.1)
            .ok_or_else(|| {
                OfficeError::new(format!("The image `{path}` is not attached. Attach it"))
            })?;
        let (kind, w, h) = picture(bytes).ok_or_else(|| {
            OfficeError::new(format!(
                "The image `{path}` is not a PNG or JPEG. Convert it"
            ))
        })?;
        self.pictures += 1;
        let n = self.pictures;
        let name = format!("media/image{n}.{kind}");
        let id = self.rel("image", &name, false);
        self.media.push((format!("word/{name}"), bytes.clone()));
        // 9525 EMU is one pixel, 635 EMU is one twip.
        let (mut cx, mut cy) = (w * 9525, h * 9525);
        for (limit, horizontal) in [(self.page.text * 635, true), (self.page.tall * 571, false)] {
            let size = if horizontal { cx } else { cy };
            if size > limit {
                cx = (u128::from(cx) * u128::from(limit) / u128::from(size)) as u64;
                cy = (u128::from(cy) * u128::from(limit) / u128::from(size)) as u64;
            }
        }
        let (cx, cy, alt) = (cx.max(1), cy.max(1), esc(alt));
        let drawing = format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
             <wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
             <pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><pic:cNvPicPr/></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
             </pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        );
        self.paragraph(indent, &drawing);
        Ok(())
    }

    /// Column widths. Each column first gets room for its longest word, so
    /// that a value stays on one line, and the rest follows the text length.
    /// A table that does not fit gets smaller letters, down to 7 pt, which
    /// is the second result.
    fn widths(&self, longest: &[(usize, usize)]) -> (Vec<u64>, Option<u64>) {
        // A character is about 0.55 of the font size. 170 is the cell margin.
        let normal = half_points(&self.doc.theme.sizes.table);
        let room = self.page.text.saturating_sub(170 * longest.len() as u64);
        let letters: u64 = longest.iter().map(|c| c.1.min(60) as u64).sum();
        let size = (room * 10 / (letters * 55).max(1)).clamp(14.min(normal), normal);
        let letter = size * 55 / 10;
        let smaller = (size < normal).then_some(size);
        let mut widths: Vec<u64> = longest
            .iter()
            .map(|c| c.1.min(60) as u64 * letter + 170)
            .collect();
        let needed: u64 = widths.iter().sum();
        if needed >= self.page.text {
            // Only the columns with the longest words are made narrower, so
            // that short values stay on one line.
            let mut sorted = widths.clone();
            sorted.sort_unstable();
            let mut left = self.page.text;
            let mut cap = 0;
            for (i, &width) in sorted.iter().enumerate() {
                cap = left / (sorted.len() - i) as u64;
                if width > cap {
                    break;
                }
                left -= width;
            }
            return (widths.iter().map(|&w| w.min(cap)).collect(), smaller);
        }
        let weights: Vec<u64> = longest.iter().map(|c| c.0.clamp(1, 40) as u64).collect();
        let sum: u64 = weights.iter().sum::<u64>().max(1);
        for (width, weight) in widths.iter_mut().zip(weights) {
            *width += (self.page.text - needed) * weight / sum;
        }
        (widths, smaller)
    }

    fn grid(&mut self, widths: &[u64], caption: &str) {
        let _ = write!(
            self.body,
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TegasTable\"/><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>{caption}</w:tblPr><w:tblGrid>",
            widths.iter().sum::<u64>()
        );
        for w in widths {
            let _ = write!(self.body, "<w:gridCol w:w=\"{w}\"/>");
        }
        self.body.push_str("</w:tblGrid>");
    }

    fn cell(&mut self, width: u64, properties: &str, style: &str, runs: &str) {
        let _ = write!(
            self.body,
            "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>{properties}</w:tcPr><w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{runs}</w:p></w:tc>"
        );
    }

    fn table(&mut self, table: &Table, verbatim: bool) -> Result<(), OfficeError> {
        // For each column: the longest text and the longest word.
        let measure = |text: &str| {
            let word = text.split([' ', '\n']).map(|w| w.chars().count()).max();
            (text.chars().count(), word.unwrap_or(0))
        };
        let mut longest: Vec<(usize, usize)> =
            table.columns.iter().map(|c| measure(&c.name)).collect();
        for row in &table.rows {
            for ((cell, column), longest) in row.cells.iter().zip(&table.columns).zip(&mut longest)
            {
                let (all, mut word) = measure(&self.doc.cell_text(cell, column, verbatim)?);
                // Totals are bold, and bold letters are wider.
                if row.kind != RowKind::Data {
                    word = (word * 6).div_ceil(5);
                }
                *longest = (longest.0.max(all), longest.1.max(word));
            }
        }
        let (widths, size) = self.widths(&longest);
        self.grid(&widths, "");
        self.body
            .push_str("<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>");
        let head = match self.layout.tables {
            Tables::Rows | Tables::Grid => shade(&self.colors.fill, "background2"),
            Tables::Open => format!(
                "<w:tcBorders>{}</w:tcBorders>",
                edge("bottom", "single", 4, 0, &self.colors.text, "text1")
            ),
            Tables::Stripes => shade(&self.colors.accent, "accent1"),
        };
        for (column, &width) in table.columns.iter().zip(&widths) {
            let mut runs = String::new();
            let look = Look {
                size,
                ..Look::default()
            };
            run(&mut runs, &column.name, look);
            self.cell(width, &head, "TableHeading", &runs);
        }
        self.body.push_str("</w:tr>");
        for (place, row) in table.rows.iter().enumerate() {
            self.body.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            // Every second row is filled, but never a total row.
            let stripe = self.layout.tables == Tables::Stripes
                && place % 2 == 1
                && row.kind == RowKind::Data;
            let fill = if stripe {
                shade(&self.colors.fill, "background2")
            } else {
                String::new()
            };
            let look = Look {
                bold: row.kind != RowKind::Data,
                size,
                ..Look::default()
            };
            for ((cell, column), &width) in row.cells.iter().zip(&table.columns).zip(&widths) {
                let mut runs = String::new();
                match &cell.content {
                    CellContent::Rich(content) => {
                        self.inlines(&mut runs, content, look, verbatim)?
                    }
                    CellContent::Blank => {}
                    CellContent::Value { raw, .. }
                        if !verbatim
                            && column
                                .ty
                                .as_ref()
                                .and_then(tegas_core::ast::TypeSpec::known)
                                == Some(TypeName::Math) =>
                    {
                        formula(&mut runs, raw, false)?;
                    }
                    _ => {
                        let text = self.doc.cell_text(cell, column, verbatim)?;
                        run(&mut runs, &text, look);
                    }
                }
                let number = !verbatim
                    && column
                        .ty
                        .as_ref()
                        .and_then(tegas_core::ast::TypeSpec::known)
                        .is_some_and(TypeName::can_sum)
                    && !matches!(cell.content, CellContent::Marker { .. });
                let style = if number { "TableNumber" } else { "TableText" };
                self.cell(width, &fill, style, &runs);
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        // Word joins two tables without a paragraph between them.
        self.paragraph("<w:pStyle w:val=\"TableText\"/>", "");
        Ok(())
    }

    fn fields(&mut self, fields: &[(String, String)]) -> Result<(), OfficeError> {
        // The paragraph after a cover ends its page.
        let end = if self.layout.title == Title::Cover {
            "<w:r><w:br w:type=\"page\"/></w:r>"
        } else {
            ""
        };
        if fields.is_empty() {
            if !end.is_empty() {
                self.paragraph("", end);
            }
            return Ok(());
        }
        let widths = [self.page.text / 4, self.page.text - self.page.text / 4];
        self.grid(&widths, "<w:tblCaption w:val=\"tegas-fields\"/>");
        for (key, value) in fields {
            self.body.push_str("<w:tr>");
            for (text, width) in [key, value].into_iter().zip(widths) {
                let mut runs = String::new();
                run(&mut runs, text, Look::default());
                self.cell(width, "", "TableText", &runs);
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        self.paragraph("<w:pStyle w:val=\"TableText\"/>", end);
        Ok(())
    }
}

/// A formula as Word maths. The export has checked the document.
fn formula(out: &mut String, source: &str, block: bool) -> Result<(), OfficeError> {
    let tree = tegas_core::math::parse(source, true)
        .map_err(|e| OfficeError::new(format!("A formula is wrong: {}", e.message)))?;
    omml::write(&tree, block, out);
    Ok(())
}

/// The bookmark name of each section key. An explicit id wins.
fn bookmarks(blocks: &[Block]) -> HashMap<String, String> {
    let mut found: BTreeMap<&str, (bool, usize)> = BTreeMap::new();
    for block in blocks {
        if let BlockKind::Heading(h) = &block.kind {
            let explicit = h.id.is_some();
            let entry = found
                .entry(&h.key)
                .or_insert((explicit, block.span.start.line));
            if explicit && !entry.0 {
                *entry = (true, block.span.start.line);
            }
        }
    }
    found
        .into_iter()
        .map(|(key, (_, line))| (key.to_string(), format!("_tg{line}")))
        .collect()
}

fn style(id: &str, name: &str, paragraph: &str, text: &str) -> String {
    format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{text}</w:rPr></w:style>"
    )
}

fn styles(theme: &Theme, layout: Layout, lang: Option<&str>) -> String {
    let c = Palette::of(theme);
    let color = |value: &str, name: &str| {
        format!(
            "<w:color w:val=\"{}\" w:themeColor=\"{name}\"/>",
            hex(value)
        )
    };
    let size = |n: u64| format!("<w:sz w:val=\"{n}\"/><w:szCs w:val=\"{n}\"/>");
    let major = "<w:rFonts w:asciiTheme=\"majorHAnsi\" w:hAnsiTheme=\"majorHAnsi\" w:eastAsiaTheme=\"majorEastAsia\" w:cstheme=\"majorBidi\"/>";
    let code = format!(
        "<w:rFonts w:ascii=\"{0}\" w:hAnsi=\"{0}\" w:cs=\"{0}\"/>",
        esc(&theme.code_font)
    );
    let line = milli(&Length {
        number: theme.line_height.clone(),
        unit: Unit::Pt,
    }) * 240
        / 1000;
    let lang = lang.map_or(String::new(), |l| format!("<w:lang w:val=\"{}\"/>", esc(l)));
    let border = |side: &str| edge(side, "single", 4, 0, &c.line, "accent2");
    let fill = shade(&c.fill, "background2");
    let mut out = format!(
        "{HEAD}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\" w:eastAsiaTheme=\"minorEastAsia\" w:cstheme=\"minorBidi\"/>{}{}{lang}</w:rPr></w:rPrDefault>\
         <w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"{line}\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>",
        color(&c.text, "text1"),
        size(half_points(&theme.sizes.text)),
    );
    let accent = shade(&c.accent, "accent1");
    // Text on the accent colour is in the background colour.
    let (on_title, on_band) = (
        matches!(layout.title, Title::Band | Title::Cover),
        layout.headings == Headings::Band,
    );
    let ink = |on_accent: bool| {
        if on_accent {
            color(&c.background, "background1")
        } else {
            color(&c.accent, "accent1")
        }
    };
    let title = match layout.title {
        Title::Plain | Title::Side => "<w:spacing w:after=\"200\"/>".to_string(),
        Title::Band => format!("{accent}<w:spacing w:after=\"200\"/>"),
        Title::Centered => format!(
            "<w:pBdr>{}</w:pBdr><w:spacing w:after=\"200\"/><w:jc w:val=\"center\"/>",
            edge("bottom", "double", 12, 4, &c.accent, "accent1")
        ),
        Title::Cover => format!(
            "{accent}<w:spacing w:before=\"{}\" w:after=\"400\"/>",
            page(theme).tall * 3 / 10
        ),
    };
    out.push_str(&style(
        "Title",
        "Title",
        &title,
        &format!(
            "{major}<w:b/>{}{}",
            ink(on_title),
            size(half_points(&theme.sizes.title))
        ),
    ));
    for (i, heading) in theme.sizes.headings.iter().enumerate() {
        let n = i + 1;
        // The layout is for level 2; `centered` also takes level 3.
        let line = |side: &str, size: u32, space: u32| {
            format!(
                "<w:pBdr>{}</w:pBdr>",
                edge(side, "single", size, space, &c.accent, "accent1")
            )
        };
        let (before, after) = match layout.headings {
            Headings::Ruled if i == 0 => (line("top", 12, 4), ""),
            Headings::Marker if i == 0 => (line("left", 32, 6), ""),
            Headings::Band if i == 0 => (accent.clone(), ""),
            Headings::Centered if i < 2 => (String::new(), "<w:jc w:val=\"center\"/>"),
            _ => (String::new(), ""),
        };
        out.push_str(&style(
            &format!("Heading{n}"),
            &format!("heading {n}"),
            &format!("<w:keepNext/><w:keepLines/>{before}<w:spacing w:before=\"240\" w:after=\"120\"/>{after}<w:outlineLvl w:val=\"{i}\"/>"),
            &format!("{major}<w:b/>{}{}", ink(on_band && i == 0), size(half_points(heading))),
        ));
    }
    let table = size(half_points(&theme.sizes.table));
    let tight = "<w:spacing w:before=\"20\" w:after=\"20\" w:line=\"240\" w:lineRule=\"auto\"/>";
    out.push_str(&style("TableText", "Table Text", tight, &table));
    out.push_str(&style(
        "TableNumber",
        "Table Number",
        &format!("{tight}<w:jc w:val=\"right\"/>"),
        &table,
    ));
    out.push_str(&style(
        "TableHeading",
        "Table Heading",
        &format!("<w:keepNext/>{tight}"),
        &if layout.tables == Tables::Stripes {
            format!("<w:b/>{}{table}", color(&c.background, "background1"))
        } else {
            format!("<w:b/>{table}")
        },
    ));
    out.push_str(&style(
        "ListParagraph",
        "List Paragraph",
        "<w:spacing w:after=\"60\"/>",
        "",
    ));
    for n in 1..=5 {
        let (id, name) = if n == 1 {
            ("ListContinue".to_string(), "List Continue".to_string())
        } else {
            (format!("ListContinue{n}"), format!("List Continue {n}"))
        };
        out.push_str(&style(
            &id,
            &name,
            &format!("<w:ind w:left=\"{}\"/>", n * 720),
            "",
        ));
    }
    out.push_str(&style(
        "TegasCode",
        "Tegas Code",
        &format!("{fill}<w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>"),
        &format!("{code}{}", size(half_points(&theme.sizes.code))),
    ));
    out.push_str(&style(
        "Header",
        "header",
        "",
        &format!("{}{table}", color(&c.muted, "text2")),
    ));
    let align = if layout.footer == Footer::Centered {
        "center"
    } else {
        "right"
    };
    let rule = if layout.footer == Footer::Ruled {
        format!(
            "<w:pBdr>{}</w:pBdr>",
            edge("top", "single", 6, 4, &c.accent, "accent1")
        )
    } else {
        String::new()
    };
    // This file has always set its foot as large as table text. A theme that
    // gives its own foot size is followed.
    let foot = match half_points(&theme.sizes.footer) {
        16 => table.clone(),
        own => size(own),
    };
    out.push_str(&style(
        "Footer",
        "footer",
        &format!("{rule}<w:jc w:val=\"{align}\"/>"),
        &format!("{}{foot}", color(&c.muted, "text2")),
    ));
    let mut lines: String = match layout.tables {
        Tables::Rows | Tables::Grid => ["top", "left", "bottom", "right", "insideH", "insideV"]
            .map(border)
            .concat(),
        Tables::Open => ["top", "bottom"]
            .map(|side| edge(side, "single", 8, 0, &c.text, "text1"))
            .concat(),
        Tables::Stripes => String::new(),
    };
    if !lines.is_empty() {
        lines = format!("<w:tblBorders>{lines}</w:tblBorders>");
    }
    if on_band {
        let _ = write!(
            out,
            "<w:style w:type=\"character\" w:styleId=\"HyperlinkOnAccent\"><w:name w:val=\"Hyperlink On Accent\"/><w:rPr>{}<w:u w:val=\"single\"/></w:rPr></w:style>",
            color(&c.background, "background1")
        );
    }
    let _ = write!(
        out,
        "<w:style w:type=\"character\" w:styleId=\"CodeChar\"><w:name w:val=\"Code Char\"/><w:rPr>{code}</w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr>{}<w:u w:val=\"single\"/></w:rPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TegasTable\"><w:name w:val=\"Tegas Table\"/><w:tblPr>{lines}\
         <w:tblCellMar><w:left w:w=\"80\" w:type=\"dxa\"/><w:right w:w=\"80\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style></w:styles>",
        color(&c.accent, "hyperlink"),
    );
    out
}

/// The theme part, with the colours and fonts that styles name.
pub(crate) fn theme_part(theme: &Theme) -> String {
    let c = Palette::of(theme);
    let colors: String = [
        ("dk1", &c.text),
        ("lt1", &c.background),
        ("dk2", &c.muted),
        ("lt2", &c.fill),
        ("accent1", &c.accent),
        ("accent2", &c.line),
        ("accent3", &c.accent),
        ("accent4", &c.accent),
        ("accent5", &c.accent),
        ("accent6", &c.accent),
        ("hlink", &c.accent),
        ("folHlink", &c.accent),
    ]
    .iter()
    .map(|(name, color)| format!("<a:{name}><a:srgbClr val=\"{}\"/></a:{name}>", hex(color)))
    .collect();
    let font = |name: &str| {
        format!(
            "<a:latin typeface=\"{}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>",
            esc(name)
        )
    };
    let (major, minor) = (font(&theme.heading_font), font(&theme.text_font));
    let fills = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let lines =
        "<a:ln w=\"6350\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>".repeat(3);
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    let name = esc(&theme.name);
    format!(
        "{HEAD}<a:theme xmlns:a=\"{A}\" name=\"{name}\"><a:themeElements><a:clrScheme name=\"{name}\">{colors}</a:clrScheme>\
         <a:fontScheme name=\"{name}\"><a:majorFont>{major}</a:majorFont><a:minorFont>{minor}</a:minorFont></a:fontScheme>\
         <a:fmtScheme name=\"{name}\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst>\
         <a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"
    )
}

fn numbering(numbered: &[usize]) -> String {
    let mut out = format!("{HEAD}<w:numbering xmlns:w=\"{W}\">");
    for (id, bullet) in [(0, true), (1, false)] {
        let _ = write!(out, "<w:abstractNum w:abstractNumId=\"{id}\">");
        for level in 0..6 {
            let (format, text) = if bullet {
                ("bullet", ["\u{2022}", "\u{2013}"][level % 2].to_string())
            } else {
                ("decimal", format!("%{}.", level + 1))
            };
            let _ = write!(
                out,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                720 * (level + 1)
            );
        }
        out.push_str("</w:abstractNum>");
    }
    out.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>");
    for (i, level) in numbered.iter().enumerate() {
        let _ = write!(
            out,
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>",
            i + 2
        );
    }
    out.push_str("</w:numbering>");
    out
}

pub(crate) fn core_props(title: &str, lang: Option<&str>) -> String {
    let lang = lang.map_or(String::new(), |l| {
        format!("<dc:language>{}</dc:language>", esc(l))
    });
    format!(
        "{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:title>{}</dc:title>{lang}</cp:coreProperties>",
        esc(title)
    )
}

/// The content types: the fixed defaults and the parts with their own type.
pub(crate) fn content_types(overrides: &[(&str, String)]) -> String {
    let mut out = format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>"
    );
    for (part, kind) in overrides {
        let _ = write!(
            out,
            "<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>"
        );
    }
    out.push_str("</Types>");
    out
}

pub(crate) fn relationships(rels: &[(String, String, String, bool)]) -> String {
    let mut out = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"
    );
    for (id, kind, target, external) in rels {
        let mode = if *external {
            " TargetMode=\"External\""
        } else {
            ""
        };
        let _ = write!(
            out,
            "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
            esc(target)
        );
    }
    out.push_str("</Relationships>");
    out
}

pub(crate) fn root_rels(main: &str) -> String {
    relationships(&[
        (
            "rId1".into(),
            format!("{REL}officeDocument"),
            main.into(),
            false,
        ),
        (
            "rId2".into(),
            "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties"
                .into(),
            "docProps/core.xml".into(),
            false,
        ),
    ])
}

pub(crate) const PROPS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.customXmlProperties+xml";

pub(crate) fn write(doc: &Loaded, source: Option<&[u8]>) -> Result<Vec<u8>, OfficeError> {
    let fields = doc.fields()?;
    let layout = doc.theme.layout_for(doc.title(), &fields);
    let mut w = Writer {
        doc,
        page: page(&doc.theme),
        body: String::new(),
        rels: Vec::new(),
        media: Vec::new(),
        bookmarks: bookmarks(&doc.document.blocks),
        numbered: Vec::new(),
        pictures: 0,
        layout,
        colors: Palette::of(&doc.theme),
        on_accent: false,
    };
    for (kind, target) in [
        ("styles", "styles.xml"),
        ("numbering", "numbering.xml"),
        ("theme", "theme/theme1.xml"),
        ("header", "header1.xml"),
        ("footer", "footer1.xml"),
        ("settings", "settings.xml"),
    ] {
        w.rel(kind, target, false);
    }
    w.text_paragraph("Title", doc.title());
    w.fields(&fields)?;
    let mut sections = Sections::default();
    for block in &doc.document.blocks {
        let verbatim = sections.verbatim(block);
        w.block(block, verbatim, 0)?;
    }
    if source.is_some() {
        w.rel("customXml", "../customXml/item1.xml", false);
    }

    let m = &doc.theme.margin;
    // Page edges are page borders, at most 12 pt thick.
    let accent = &w.colors.accent;
    let side =
        |name: &str, size: u32, space: u32| edge(name, "single", size, space, accent, "accent1");
    let borders = match layout.edge {
        Edge::None => String::new(),
        Edge::Top => side("top", 96, 0),
        Edge::Side => side("left", 96, 0),
        Edge::Frame => ["top", "left", "bottom", "right"]
            .map(|name| side(name, 6, 23))
            .concat(),
    };
    let borders = if borders.is_empty() {
        borders
    } else {
        format!("<w:pgBorders w:offsetFrom=\"page\">{borders}</w:pgBorders>")
    };
    // The header and footer part ids follow the order above.
    let document = format!(
        "{HEAD}<w:document xmlns:w=\"{W}\" xmlns:m=\"{M}\" xmlns:r=\"{R}\" xmlns:a=\"{A}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{}\
         <w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId4\"/><w:footerReference w:type=\"default\" r:id=\"rId5\"/><w:pgSz w:w=\"{}\" w:h=\"{}\"/>\
         <w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/>{borders}</w:sectPr></w:body></w:document>",
        w.body,
        w.page.width,
        w.page.height,
        twips(&m.top),
        twips(&m.right),
        twips(&m.bottom),
        twips(&m.left),
    );
    let part = |tag: &str, style: &str, runs: &str| {
        format!("{HEAD}<w:{tag} xmlns:w=\"{W}\"><w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{runs}</w:p></w:{tag}>")
    };
    let mut header = String::new();
    run(&mut header, doc.title(), Look::default());
    let mut footer = String::new();
    let version = doc.document.front_value("version");
    let lead = match version {
        Some(v) => format!("{} | {v} | ", doc.title()),
        None => format!("{} | ", doc.title()),
    };
    run(&mut footer, &lead, Look::default());
    footer.push_str("<w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple>");
    run(&mut footer, " / ", Look::default());
    footer.push_str("<w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>1</w:t></w:r></w:fldSimple>");

    let word = |name: &str| format!("{MIME}wordprocessingml.{name}+xml");
    let mut overrides = vec![
        ("word/document.xml", word("document.main")),
        ("word/styles.xml", word("styles")),
        ("word/numbering.xml", word("numbering")),
        ("word/settings.xml", word("settings")),
        ("word/header1.xml", word("header")),
        ("word/footer1.xml", word("footer")),
        ("word/theme/theme1.xml", format!("{MIME}theme+xml")),
    ];
    if source.is_some() {
        overrides.push(("customXml/itemProps1.xml", PROPS_TYPE.to_string()));
    }
    let text = |name: &str, body: String| (name.to_string(), body.into_bytes());
    let mut parts = vec![
        text("[Content_Types].xml", content_types(&overrides)),
        text("_rels/.rels", root_rels("word/document.xml")),
        text("docProps/core.xml", core_props(doc.title(), doc.lang())),
        text("word/document.xml", document),
        text("word/_rels/document.xml.rels", relationships(&w.rels)),
        text("word/styles.xml", styles(&doc.theme, layout, doc.lang())),
        text("word/numbering.xml", numbering(&w.numbered)),
        text(
            "word/settings.xml",
            format!(
                "{HEAD}<w:settings xmlns:w=\"{W}\"><w:defaultTabStop w:val=\"720\"/></w:settings>"
            ),
        ),
        text("word/theme/theme1.xml", theme_part(&doc.theme)),
        text("word/header1.xml", part("hdr", "Header", &header)),
        text("word/footer1.xml", part("ftr", "Footer", &footer)),
    ];
    if let Some(source) = source {
        let images: Vec<(String, String)> = doc
            .document
            .referenced_files()
            .into_iter()
            .filter_map(|path| {
                let file = doc.files.iter().find(|f| f.0 == path)?;
                Some((path, embed::hash(&file.1)))
            })
            .collect();
        parts.extend(embed::parts(source, &images));
    }
    parts.extend(w.media);
    zip::write(&parts)
}
