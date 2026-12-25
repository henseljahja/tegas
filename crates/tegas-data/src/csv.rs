//! One table of a document as CSV (RFC 4180, TARGETS 15). Values are written as
//! the document holds them. None is ever changed.

use tegas_core::ast::{BlockKind, Cell, CellContent, InlineKind, RowKind, Table};
use tegas_core::Report;

use crate::{stop, stop_unless, ExportError, Loss, Request};

/// The types whose values are numbers, also with a minus sign.
const NUMBERS: &[&str] = &[
    "count", "number", "percent", "money", "quantity", "size", "duration", "port",
];

/// A spreadsheet may run a text that starts with one of these (OWASP).
const TRIGGERS: &[char] = &['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];

/// The table that the request names: the only one, or the only one in the
/// section.
fn find<'a>(report: &'a Report, wanted: &[&str]) -> Result<&'a Table, ExportError> {
    if wanted.len() > 1 {
        return stop("A CSV file holds one table. Name one section.");
    }
    // The headings above the block: level and names.
    let mut above: Vec<(usize, &str, Option<&str>)> = Vec::new();
    let mut found = Vec::new();
    for block in report.document.iter().flat_map(|d| &d.blocks) {
        match &block.kind {
            BlockKind::Heading(h) => {
                above.retain(|a| a.0 < h.level);
                above.push((h.level, &h.key, h.id.as_deref()));
            }
            BlockKind::Table(table) => {
                let inside = |key: &&str| above.iter().any(|a| a.1 == *key || a.2 == Some(*key));
                if wanted.iter().all(inside) {
                    found.push(table);
                }
            }
            _ => {}
        }
    }
    match (found.as_slice(), wanted.first()) {
        ([table], _) => Ok(table),
        ([], Some(key)) => stop(format!("No table is in a section `{key}`.")),
        ([], None) => stop("The document has no table."),
        (_, Some(key)) => stop(format!(
            "There is more than one table in the section `{key}`. Name a section with one table."
        )),
        (_, None) => stop("There is more than one table. Name the section of one."),
    }
}

/// The text of a cell, and whether it is a typed number.
fn value(cell: &Cell, ty: &str) -> (String, bool) {
    let number = NUMBERS.contains(&ty);
    match &cell.content {
        CellContent::Value { raw, value, .. } => (raw.clone(), number && value.is_some()),
        CellContent::List(_) => (cell.plain_text(), number),
        CellContent::Rich(content) => {
            let typed = matches!(content.as_slice(), [one] if matches!(&one.kind,
                InlineKind::Value(v) if NUMBERS.contains(&v.type_name.as_str())));
            (cell.plain_text(), typed)
        }
        _ => (cell.plain_text(), false),
    }
}

fn field(text: &str, out: &mut String) {
    if text.contains([',', '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&text.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(text);
    }
}

pub fn table(report: &Report, request: &Request) -> Result<String, ExportError> {
    let table = find(report, request.sections)?;
    write(table, request.allows(Loss::FormulaCells))
}

/// The table at this place of the document, counted from 0, as CSV. It is for a
/// caller that lists the tables; `allow` names accepted losses.
pub fn table_at(report: &Report, index: usize, allow: &[Loss]) -> Result<String, ExportError> {
    let table = report
        .document
        .iter()
        .flat_map(|d| &d.blocks)
        .filter_map(|b| match &b.kind {
            BlockKind::Table(table) => Some(table),
            _ => None,
        })
        .nth(index);
    match table {
        Some(table) => write(table, allow.contains(&Loss::FormulaCells)),
        None => stop("That block is not there."),
    }
}

fn write(table: &Table, allowed: bool) -> Result<String, ExportError> {
    let check = |text: &str, column: &str, line: usize| {
        if !allowed && text.starts_with(TRIGGERS) {
            return stop_unless(
                format!(
                    "Line {line}, column `{column}`: a spreadsheet may run this text as a formula."
                ),
                Loss::FormulaCells,
            );
        }
        Ok(())
    };
    let mut out = String::new();
    for (i, column) in table.columns.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        check(&column.key, &column.key, column.span.start.line)?;
        field(&column.key, &mut out);
    }
    out.push_str("\r\n");
    // In a `{data}` table the type of the Value cell is in the Type cell.
    let types = table.column("type");
    for row in table.rows.iter().filter(|r| r.kind == RowKind::Data) {
        let start = out.len();
        for (i, (cell, column)) in row.cells.iter().zip(&table.columns).enumerate() {
            if i > 0 {
                out.push(',');
            }
            let written = match (&column.ty, types) {
                (Some(ty), _) => ty.name.clone(),
                (None, Some(at)) if column.key == "value" => {
                    row.cells.get(at).map_or(String::new(), Cell::plain_text)
                }
                _ => String::new(),
            };
            let (text, number) = value(cell, &written);
            if !number {
                check(&text, &column.key, row.span.start.line)?;
            }
            field(&text, &mut out);
        }
        // An empty line would be no record.
        if out.len() == start {
            out.push_str("\"\"");
        }
        out.push_str("\r\n");
    }
    Ok(out)
}
