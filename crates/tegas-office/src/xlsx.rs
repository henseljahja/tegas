//! Writing an Excel file: one sheet for each table.

use std::collections::HashSet;
use std::fmt::Write;

use tegas_core::ast::{Block, BlockKind, Cell, CellContent, Column, RowKind, Table, TypeSpec};
use tegas_core::decimal::Decimal;
use tegas_core::value::{self, TypeName, Value};

use crate::docx::{content_types, core_props, relationships, root_rels, theme_part, PROPS_TYPE};
use crate::render::{Loaded, Sections};
use crate::xml::{esc, HEAD};
use crate::{embed, zip, OfficeError};

const S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const MIME: &str = "application/vnd.openxmlformats-officedocument.";
/// The longest text Excel keeps in a cell.
const MAX_TEXT: usize = 32767;

#[derive(Debug, PartialEq)]
enum Out {
    Blank,
    Text(String),
    Number { value: String, format: String },
    Bool(bool),
}

/// The column letters for an index from 0.
pub(crate) fn letters(mut index: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (index % 26) as u8);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

/// Days from 1970-01-01 (the civil calendar).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The Excel number of a date. Before 1 March 1900 Excel counts wrongly.
fn date_serial(raw: &str) -> Option<i64> {
    let mut parts = raw.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let serial = days(y, m, d) - days(1899, 12, 30);
    (serial >= 61).then_some(serial)
}

/// A time of day as a part of a day, to 17 places.
fn time_serial(raw: &str) -> Option<String> {
    let mut parts = raw.split(':').map(|p| p.parse::<u128>().ok());
    let (h, m) = (parts.next()??, parts.next()??);
    let s = parts.next().flatten().unwrap_or(0);
    let seconds = h * 3600 + m * 60 + s;
    let scaled = seconds * 100_000_000_000_000_000 / 86_400;
    Some(format!("0.{scaled:017}"))
}

/// A percent as a fraction: the point moves two places to the left.
fn hundredth(number: &Decimal) -> String {
    number
        .mul(&Decimal::parse("0.01").unwrap_or_default())
        .to_string()
}

fn significant(number: &str) -> usize {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    digits.trim_matches('0').len()
}

fn places(number: &str) -> usize {
    number.split_once('.').map_or(0, |p| p.1.len())
}

fn grouped(places: usize) -> String {
    if places == 0 {
        "#,##0".into()
    } else {
        format!("#,##0.{}", "0".repeat(places))
    }
}

/// The text before and after the digits of a shown amount.
fn around(shown: &str) -> (&str, &str) {
    let start = shown.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let end = shown
        .rfind(|c: char| c.is_ascii_digit())
        .map_or(shown.len(), |i| i + 1);
    (&shown[..start], &shown[end..])
}

fn literal(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("\"{}\"", text.replace('"', ""))
    }
}

struct Writer<'a> {
    doc: &'a Loaded<'a>,
    allow_long: bool,
    /// Cell styles: number format code and whether it is bold or a heading.
    styles: Vec<(String, u8)>,
}

const PLAIN: u8 = 0;
const BOLD: u8 = 1;
const HEADING: u8 = 2;
const QUOTED: u8 = 3;

impl Writer<'_> {
    fn style(&mut self, format: &str, kind: u8) -> usize {
        let key = (format.to_string(), kind);
        match self.styles.iter().position(|s| *s == key) {
            Some(i) => i,
            None => {
                self.styles.push(key);
                self.styles.len() - 1
            }
        }
    }

    /// The format of an amount of money, as the theme writes the currency.
    fn money_format(
        &self,
        currency: &str,
        amount: &Decimal,
    ) -> Result<(String, usize), OfficeError> {
        let locale = self.doc.theme.locale(self.doc.lang());
        let show = |text: &str| {
            locale
                .money(currency, &Decimal::parse(text).unwrap_or_default())
                .map_err(|e| OfficeError::new(e.to_string()))
        };
        let zero = show("0")?;
        let fraction = amount.to_string().contains('.')
            || zero.chars().filter(char::is_ascii_digit).count() > 1;
        let digits = if fraction {
            value::currency_digits(currency).unwrap_or(0)
        } else {
            0
        };
        let number = grouped(digits);
        let (positive, negative) = (show("1")?, show("-1")?);
        let part = |shown: &str| {
            let (before, after) = around(shown);
            format!("{}{number}{}", literal(before), literal(after))
        };
        Ok((format!("{};{}", part(&positive), part(&negative)), digits))
    }

    /// One value as Excel can hold it without change, else as text.
    fn typed(&self, ty: TypeName, raw: &str, place: &str) -> Result<Out, OfficeError> {
        use TypeName::*;
        let text = || Out::Text(raw.to_string());
        let number = |exact: String, format: String| -> Result<Out, OfficeError> {
            if significant(&exact) > 15 {
                if self.allow_long {
                    return Ok(text());
                }
                return Err(OfficeError::new(format!(
                    "{place}: `{raw}` has more than 15 digits and Excel would change it. Allow long numbers to write it as text"
                )));
            }
            // Excel formats hold at most 30 places.
            if places(&exact) > 30 {
                return Ok(text());
            }
            Ok(Out::Number {
                value: exact,
                format,
            })
        };
        Ok(match ty {
            Count | Number | Money | Quantity | Percent | Bool => {
                match value::check(ty, raw, None) {
                    Some(Value::Bool(b)) => Out::Bool(b),
                    Some(Value::Money { currency, amount }) => {
                        let (format, _) = self.money_format(&currency, &amount)?;
                        number(amount.to_string(), format)?
                    }
                    Some(Value::Quantity { number: n, unit }) => {
                        let exact = n.to_string();
                        let format = format!("{} {}", grouped(places(&exact)), literal(&unit));
                        number(exact, format)?
                    }
                    Some(Value::Number(n)) if ty == Percent => {
                        let shown = places(&n.to_string());
                        number(hundredth(&n), format!("{}%", grouped(shown)))?
                    }
                    Some(Value::Number(n)) => {
                        let exact = n.to_string();
                        let format = grouped(places(&exact));
                        number(exact, format)?
                    }
                    _ => text(),
                }
            }
            Date => match value::check(ty, raw, None).and_then(|_| date_serial(raw)) {
                Some(serial) => Out::Number {
                    value: serial.to_string(),
                    format: "yyyy-mm-dd".into(),
                },
                None => text(),
            },
            Time => match value::check(ty, raw, None).and_then(|_| time_serial(raw)) {
                Some(value) => Out::Number {
                    value,
                    format: if raw.len() > 5 { "hh:mm:ss" } else { "hh:mm" }.into(),
                },
                None => text(),
            },
            _ => text(),
        })
    }

    fn value(
        &self,
        cell: &Cell,
        column: &Column,
        verbatim: bool,
        place: &str,
    ) -> Result<Out, OfficeError> {
        let ty = column.ty.as_ref().and_then(TypeSpec::known);
        Ok(match (&cell.content, ty) {
            (CellContent::Blank, _) => Out::Blank,
            (CellContent::Value { raw, .. }, Some(ty)) if !verbatim => {
                self.typed(ty, raw, place)?
            }
            _ => Out::Text(self.doc.cell_text(cell, column, verbatim)?),
        })
    }

    fn cell(
        &mut self,
        out: &mut String,
        at: &str,
        value: &Out,
        kind: u8,
        formula: Option<&str>,
    ) -> Result<(), OfficeError> {
        let formula = formula.map_or(String::new(), |f| format!("<f>{f}</f>"));
        match value {
            Out::Blank => {}
            Out::Text(text) => {
                if text.chars().count() > MAX_TEXT {
                    return Err(OfficeError::new(format!(
                        "Cell {at} is longer than an Excel cell can hold. Make it shorter"
                    )));
                }
                // Text that would be read as a formula when typed keeps a
                // quote prefix, so editing the cell does not turn it into one.
                let risky = text.starts_with(['=', '+', '-', '@']);
                let kind = if risky && kind == PLAIN { QUOTED } else { kind };
                let style = self.style("@", kind);
                let _ = write!(
                    out,
                    "<c r=\"{at}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    esc(&escape_text(text))
                );
            }
            Out::Number { value, format } => {
                let style = self.style(format, kind);
                let _ = write!(
                    out,
                    "<c r=\"{at}\" s=\"{style}\">{formula}<v>{value}</v></c>"
                );
            }
            Out::Bool(b) => {
                let style = self.style("General", kind);
                let _ = write!(
                    out,
                    "<c r=\"{at}\" s=\"{style}\" t=\"b\"><v>{}</v></c>",
                    u8::from(*b)
                );
            }
        }
        Ok(())
    }

    fn sheet(&mut self, table: &Table, verbatim: bool, name: &str) -> Result<String, OfficeError> {
        if table.columns.len() > 16384 || table.rows.len() >= 1_048_576 {
            return Err(OfficeError::new(format!(
                "The table `{name}` is larger than an Excel sheet. Split it"
            )));
        }
        let mut widths: Vec<usize> = table
            .columns
            .iter()
            .map(|c| c.name.chars().count())
            .collect();
        let mut data = String::from("<row r=\"1\">");
        for (i, column) in table.columns.iter().enumerate() {
            let at = format!("{}1", letters(i));
            self.cell(
                &mut data,
                &at,
                &Out::Text(column.name.clone()),
                HEADING,
                None,
            )?;
        }
        data.push_str("</row>");
        // The first row after the last subtotal.
        let mut start = 2;
        // For each column, the last row with a value written as text.
        let mut as_text = vec![0; table.columns.len()];
        for (r, row) in table.rows.iter().enumerate() {
            let line = r + 2;
            let _ = write!(data, "<row r=\"{line}\">");
            let kind = if row.kind == RowKind::Data {
                PLAIN
            } else {
                BOLD
            };
            for (i, (cell, column)) in row.cells.iter().zip(&table.columns).enumerate() {
                let at = format!("{}{line}", letters(i));
                let place = format!("Sheet `{name}`, cell {at}");
                let value = self.value(cell, column, verbatim, &place)?;
                let from = if row.kind == RowKind::Total { 2 } else { start };
                let formula = (row.kind != RowKind::Data
                    && column.sum
                    && matches!(value, Out::Number { .. })
                    && from < line
                    // A formula would skip a value that is written as text.
                    && as_text[i] < from)
                    .then(|| format!("SUBTOTAL(9,{0}{from}:{0}{1})", letters(i), line - 1));
                self.cell(&mut data, &at, &value, kind, formula.as_deref())?;
                if matches!(value, Out::Text(_)) {
                    as_text[i] = line;
                }
                widths[i] =
                    widths[i].max(self.doc.cell_text(cell, column, verbatim)?.chars().count());
            }
            data.push_str("</row>");
            if row.kind == RowKind::Subtotal {
                start = line + 1;
            }
        }
        let columns: String = widths
            .iter()
            .enumerate()
            .map(|(i, w)| {
                format!(
                    "<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>",
                    i + 1,
                    (w + 4).clamp(10, 60)
                )
            })
            .collect();
        let orientation = if widths.iter().sum::<usize>() > 80 {
            "landscape"
        } else {
            "portrait"
        };
        // `&` starts a code in headers and footers.
        let plain = |t: &str| t.replace('&', "&&").chars().take(100).collect::<String>();
        let title = plain(self.doc.title());
        let footer = self
            .doc
            .document
            .front_value("version")
            .map_or_else(|| title.clone(), |v| format!("{title} | {}", plain(v)));
        let paper = match self.doc.theme.page_size {
            tegas_theme::PageSize::A4 => 9,
            tegas_theme::PageSize::A5 => 11,
            tegas_theme::PageSize::Letter => 1,
            tegas_theme::PageSize::Legal => 5,
        };
        Ok(format!(
            "{HEAD}<worksheet xmlns=\"{S}\"><sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>\
             <sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>\
             <sheetFormatPr defaultRowHeight=\"15\"/><cols>{columns}</cols><sheetData>{data}</sheetData>\
             <pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>\
             <pageSetup paperSize=\"{paper}\" orientation=\"{orientation}\" fitToWidth=\"1\" fitToHeight=\"0\"/>\
             <headerFooter><oddHeader>&amp;L{}</oddHeader><oddFooter>&amp;L{}&amp;R&amp;P / &amp;N</oddFooter></headerFooter></worksheet>",
            esc(&title),
            esc(&footer)
        ))
    }

    fn style_part(&self) -> String {
        let mut formats: Vec<&str> = Vec::new();
        let mut xfs = String::new();
        for (format, kind) in &self.styles {
            let id = match format.as_str() {
                "General" => 0,
                "@" => 49,
                other => {
                    let at = formats.iter().position(|f| *f == other).unwrap_or_else(|| {
                        formats.push(other);
                        formats.len() - 1
                    });
                    164 + at
                }
            };
            let (font, fill) = match *kind {
                BOLD => (1, 0),
                HEADING => (1, 2),
                _ => (0, 0),
            };
            let quote = if *kind == QUOTED {
                " quotePrefix=\"1\""
            } else {
                ""
            };
            let _ = write!(
                xfs,
                "<xf numFmtId=\"{id}\" fontId=\"{font}\" fillId=\"{fill}\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"{quote}><alignment vertical=\"top\" wrapText=\"1\"/></xf>"
            );
        }
        let formats: String = formats
            .iter()
            .enumerate()
            .map(|(i, f)| {
                format!(
                    "<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>",
                    164 + i,
                    esc(f)
                )
            })
            .collect();
        let theme = &self.doc.theme;
        let font = |bold: &str| {
            format!(
                "<font>{bold}<sz val=\"11\"/><color theme=\"1\"/><name val=\"{}\"/><family val=\"2\"/><scheme val=\"minor\"/></font>",
                esc(&theme.text_font)
            )
        };
        format!(
            "{HEAD}<styleSheet xmlns=\"{S}\"><numFmts>{formats}</numFmts><fonts>{}{}</fonts>\
             <fills><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill>\
             <fill><patternFill patternType=\"solid\"><fgColor theme=\"2\"/><bgColor indexed=\"64\"/></patternFill></fill></fills>\
             <borders><border/></borders><cellStyleXfs><xf/></cellStyleXfs><cellXfs>{xfs}</cellXfs>\
             <cellStyles><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
            font(""),
            font("<b/>")
        )
    }
}

/// `_x0041_` in a cell means the letter A to Excel, so such text is escaped.
fn escape_text(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        let code = c == '_'
            && bytes.get(i + 1) == Some(&b'x')
            && bytes.get(i + 6) == Some(&b'_')
            && bytes[i + 2..i + 6].iter().all(u8::is_ascii_hexdigit);
        if code {
            out.push_str("_x005F_");
        } else {
            out.push(c);
        }
    }
    out
}

/// The start of a text, at most `units` long as Excel counts (UTF-16).
fn cut(text: &str, units: usize) -> &str {
    let mut used = 0;
    for (at, c) in text.char_indices() {
        used += c.len_utf16();
        if used > units {
            return &text[..at];
        }
    }
    text
}

/// A safe sheet name that no other sheet has, in any case of letters.
fn sheet_name(wanted: &str, used: &mut HashSet<String>) -> String {
    let clean: String = wanted
        .chars()
        .map(|c| {
            if "[]:*?/\\".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trim = |s: &str| {
        s.trim_matches(|c: char| c == '\'' || c.is_whitespace())
            .to_string()
    };
    let mut base = trim(cut(&clean, 31));
    if base.is_empty() || base.eq_ignore_ascii_case("history") {
        base = format!("{base} table").trim().to_string();
    }
    let mut name = base.clone();
    let mut n = 1;
    while !used.insert(name.to_lowercase()) {
        n += 1;
        let tail = format!(" {n}");
        name = format!("{}{tail}", cut(&base, 31 - tail.len()).trim_end());
    }
    name
}

/// Every table with the text of the heading above it.
fn tables<'a>(blocks: &'a [Block], title: &str) -> Vec<(String, bool, &'a Table)> {
    let mut sections = Sections::default();
    let mut heading = title.to_string();
    let mut out = Vec::new();
    for block in blocks {
        let verbatim = sections.verbatim(block);
        match &block.kind {
            BlockKind::Heading(h) => heading = tegas_core::ast::plain_text(&h.content),
            BlockKind::Table(t) => out.push((heading.clone(), verbatim, t)),
            _ => {}
        }
    }
    out
}

pub(crate) fn write(
    doc: &Loaded,
    source: Option<&[u8]>,
    allow_long: bool,
    only: Option<usize>,
) -> Result<Vec<u8>, OfficeError> {
    let mut found = tables(&doc.document.blocks, doc.title());
    if let Some(n) = only {
        found = found.into_iter().skip(n).take(1).collect();
    }
    if found.is_empty() {
        return Err(OfficeError::new(
            "The document has no table, so there is nothing to put in Excel",
        ));
    }
    let mut w = Writer {
        doc,
        allow_long,
        styles: vec![("General".into(), PLAIN)],
    };
    let text = |name: String, body: String| (name, body.into_bytes());
    let mut used = HashSet::new();
    let mut parts = Vec::new();
    let mut sheets = String::new();
    let mut titles = String::new();
    let mut rels = Vec::new();
    let sheet_type = format!("{MIME}spreadsheetml.worksheet+xml");
    let mut names = Vec::new();
    for (i, (heading, verbatim, table)) in found.iter().enumerate() {
        let n = i + 1;
        let name = sheet_name(heading, &mut used);
        parts.push(text(
            format!("xl/worksheets/sheet{n}.xml"),
            w.sheet(table, *verbatim, &name)?,
        ));
        let _ = write!(
            sheets,
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            esc(&name)
        );
        let _ = write!(
            titles,
            "<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">'{}'!$1:$1</definedName>",
            esc(&name.replace('\'', "''"))
        );
        rels.push((
            format!("rId{n}"),
            format!("{REL}worksheet"),
            format!("worksheets/sheet{n}.xml"),
            false,
        ));
        names.push(format!("xl/worksheets/sheet{n}.xml"));
    }
    for (kind, target) in [("styles", "styles.xml"), ("theme", "theme/theme1.xml")] {
        rels.push((
            format!("rId{}", rels.len() + 1),
            format!("{REL}{kind}"),
            target.into(),
            false,
        ));
    }
    let mut overrides = vec![
        (
            "xl/workbook.xml",
            format!("{MIME}spreadsheetml.sheet.main+xml"),
        ),
        ("xl/styles.xml", format!("{MIME}spreadsheetml.styles+xml")),
        ("xl/theme/theme1.xml", format!("{MIME}theme+xml")),
    ];
    overrides.extend(names.iter().map(|n| (n.as_str(), sheet_type.clone())));
    if let Some(source) = source {
        rels.push((
            format!("rId{}", rels.len() + 1),
            format!("{REL}customXml"),
            "../customXml/item1.xml".into(),
            false,
        ));
        overrides.push(("customXml/itemProps1.xml", PROPS_TYPE.to_string()));
        parts.extend(embed::parts(source, &[]));
    }
    let workbook = format!(
        "{HEAD}<workbook xmlns=\"{S}\" xmlns:r=\"{R}\"><sheets>{sheets}</sheets><definedNames>{titles}</definedNames><calcPr calcId=\"191029\"/></workbook>"
    );
    parts.extend([
        text("[Content_Types].xml".into(), content_types(&overrides)),
        text("_rels/.rels".into(), root_rels("xl/workbook.xml")),
        text(
            "docProps/core.xml".into(),
            core_props(doc.title(), doc.lang()),
        ),
        text("xl/workbook.xml".into(), workbook),
        text("xl/_rels/workbook.xml.rels".into(), relationships(&rels)),
        text("xl/styles.xml".into(), w.style_part()),
        text("xl/theme/theme1.xml".into(), theme_part(&doc.theme)),
    ]);
    zip::write(&parts)
}
