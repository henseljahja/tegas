//! Export of one block: a table, a record, an operation or a config section.

use std::collections::BTreeSet;

use tegas_core::ast::{plain_text, BlockKind, RowKind, Table};
use tegas_core::json::Json;
use tegas_core::model::{Model, TypeRef};
use tegas_core::Report;
use tegas_data::{Loss, Request, Target};

/// A block that can be exported.
pub struct Exportable {
    /// Such as `table:0`, `record:Order`, `operation:createOrder`, `data:app`.
    pub id: String,
    pub title: String,
    pub line: usize,
    pub formats: &'static [&'static str],
}

/// The whole document, made by `Preview::document`.
const DOCUMENT: &[&str] = &["md", "latex"];
const TABLE: &[&str] = &["csv", "xlsx", "json", "yaml"];
const RECORD: &[&str] = &["json-schema", "openapi", "openapi-yaml", "proto"];
const OPERATION: &[&str] = &["openapi", "openapi-yaml"];
const DATA: &[&str] = &[
    "json",
    "yaml",
    "toml",
    "env",
    "properties",
    "compose",
    "kubernetes",
];

/// Every table with the heading above it and its first line.
fn tables(report: &Report) -> Vec<(String, usize, &Table)> {
    let mut heading = String::new();
    let mut out = Vec::new();
    for block in report.document.iter().flat_map(|d| &d.blocks) {
        match &block.kind {
            BlockKind::Heading(h) => heading = plain_text(&h.content),
            BlockKind::Table(t) => out.push((heading.clone(), block.span.start.line, t)),
            _ => {}
        }
    }
    out
}

pub fn list(report: &Report) -> Vec<Exportable> {
    let mut out = Vec::new();
    let mut add = |id: String, title: String, line: usize, formats| {
        out.push(Exportable {
            id,
            title,
            line,
            formats,
        })
    };
    for (n, (heading, line, _)) in tables(report).into_iter().enumerate() {
        add(format!("table:{n}"), heading, line, TABLE);
    }
    if let Some(model) = &report.model {
        for r in &model.records {
            add(
                format!("record:{}", r.name),
                r.name.clone(),
                r.pos.line,
                RECORD,
            );
        }
        for o in &model.operations {
            add(
                format!("operation:{}", o.name),
                o.name.clone(),
                o.pos.line,
                OPERATION,
            );
        }
    }
    for s in report.data.iter().flatten() {
        add(format!("data:{}", s.key), s.title.clone(), 0, DATA);
    }
    if let Some(document) = report.document.as_ref().filter(|_| !report.has_errors()) {
        let title = document.front_value("title").unwrap_or_default();
        add("document:".into(), title.into(), 1, DOCUMENT);
    }
    out
}

/// The records and enums that the named types need.
fn closure(model: &Model, start: Vec<&TypeRef>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<String> = Vec::new();
    let names = |t: &TypeRef, todo: &mut Vec<String>| {
        todo.push(t.name.clone());
        todo.extend(t.argument.clone());
    };
    for t in start {
        names(t, &mut todo);
    }
    while let Some(name) = todo.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        for record in model.records.iter().filter(|r| r.name == name) {
            for field in &record.fields {
                names(&field.ty, &mut todo);
            }
        }
    }
    seen
}

fn keep(model: &mut Model, needed: &BTreeSet<String>) {
    model.records.retain(|r| needed.contains(&r.name));
    model.enums.retain(|e| needed.contains(&e.name));
    model.services.clear();
}

fn cell_rows(table: &Table) -> (Vec<String>, Vec<Vec<String>>) {
    let head = table.columns.iter().map(|c| c.key.clone()).collect();
    let rows = table
        .rows
        .iter()
        .filter(|r| r.kind == RowKind::Data)
        .map(|r| r.cells.iter().map(|c| c.plain_text()).collect())
        .collect();
    (head, rows)
}

/// Every value stays text, as written. An empty cell is `null`.
fn value(text: &str) -> Json {
    if text.is_empty() {
        Json::Null
    } else {
        Json::str(text)
    }
}

fn json_rows(head: &[String], rows: &[Vec<String>]) -> String {
    let rows = rows
        .iter()
        .map(|row| {
            Json::Object(
                head.iter()
                    .zip(row)
                    .map(|(k, v)| (k.clone(), value(v)))
                    .collect(),
            )
        })
        .collect();
    Json::Array(rows).to_pretty() + "\n"
}

/// A JSON string is also a YAML string in double quotes.
fn yaml_rows(head: &[String], rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return "[]\n".into();
    }
    let mut out = String::new();
    for row in rows {
        for (i, (key, text)) in head.iter().zip(row).enumerate() {
            out.push_str(if i == 0 { "- " } else { "  " });
            out.push_str(&Json::str(key).to_compact());
            out.push_str(": ");
            out.push_str(&value(text).to_compact());
            out.push('\n');
        }
    }
    out
}

/// The bytes of one block in one format. `names` is one attached file name on
/// each line. `allow` names accepted losses.
pub fn export(
    source: &[u8],
    names: &str,
    mut report: Report,
    id: &str,
    format: &str,
    allow: &[Loss],
) -> Result<Vec<u8>, String> {
    if report.has_errors() {
        return Err("The document has errors. Fix them, then export again.".into());
    }
    let (kind, name) = id.split_once(':').ok_or("That block is not there.")?;
    let gone = || "That block is not there.".to_string();
    if kind == "table" {
        let n: usize = name.parse().map_err(|_| gone())?;
        if format == "xlsx" {
            // A table shows the name of a file, never its content.
            let files: Vec<_> = names.lines().map(|n| (n.into(), Vec::new())).collect();
            let options = tegas_office::ExportOptions {
                files: &files,
                ..Default::default()
            };
            return tegas_office::export_xlsx_table(source, &options, n).map_err(|e| e.message);
        }
        // The same writer and rule as `tegas export csv`.
        if format == "csv" {
            return tegas_data::csv_table(&report, n, allow)
                .map(String::into_bytes)
                .map_err(|e| e.to_string());
        }
        let all = tables(&report);
        let (head, rows) = cell_rows(all.get(n).ok_or_else(gone)?.2);
        return match format {
            "json" => Ok(json_rows(&head, &rows)),
            "yaml" => Ok(yaml_rows(&head, &rows)),
            _ => Err("A table cannot be written in that format.".into()),
        }
        .map(String::into_bytes);
    }
    let target = Target::from_name(format).ok_or("That format is not known.")?;
    let sections = [name];
    let mut request = Request::new(target);
    request.allow = allow;
    match kind {
        "data" => request.sections = &sections,
        "record" => {
            let model = report.model.as_mut().ok_or_else(gone)?;
            let record = model
                .records
                .iter()
                .find(|r| r.name == name)
                .ok_or_else(gone)?;
            let start = TypeRef {
                name: record.name.clone(),
                ..TypeRef::default()
            };
            let needed = closure(model, vec![&start]);
            keep(model, &needed);
            model.operations.clear();
            if target == Target::JsonSchema {
                request.record = Some(name);
            }
        }
        "operation" => {
            let model = report.model.as_mut().ok_or_else(gone)?;
            model.operations.retain(|o| o.name == name);
            let operation = model.operations.first().ok_or_else(gone)?;
            let start = operation
                .parameters
                .iter()
                .map(|p| &p.ty)
                .chain(operation.request.iter().map(|r| &r.ty))
                .chain(operation.responses.iter().filter_map(|r| r.ty.as_ref()))
                .chain(operation.errors.iter().filter_map(|e| e.ty.as_ref()))
                .collect();
            let needed = closure(model, start);
            keep(model, &needed);
        }
        _ => return Err(gone()),
    }
    tegas_data::export(&report, &request)
        .map(String::into_bytes)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE_DOC: &str = "---\nformat: 1\nprofile: record@1.0\ntitle: A\ndate: 2026-12-24\nowner: Hana\nstatus: accepted\n---\n\n## Context\n\nA.\n\n## Decision\n\nYes.\n\n## Consequences\n\nB.\n\n## Costs\n\n| Item {text} | Amount {money sum} |\n|---|---|\n| =1+1 | IDR 5 |\n| [Total]{total} | IDR 5 |\n";

    fn run(source: &str, id: &str, format: &str) -> Result<String, String> {
        let report = tegas_core::check(source.as_bytes(), &Default::default());
        export(source.as_bytes(), "", report, id, format, &[])
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    #[test]
    fn a_table_keeps_exact_text_without_totals_or_formulas() {
        // As `tegas export csv`: no value is changed, so this one stops.
        let error = run(TABLE_DOC, "table:0", "csv").unwrap_err();
        assert!(
            error.contains("may run this text as a formula")
                && error.contains("allow `formula-cells`"),
            "{error}"
        );
        let report = tegas_core::check(TABLE_DOC.as_bytes(), &Default::default());
        let csv = export(
            TABLE_DOC.as_bytes(),
            "",
            report,
            "table:0",
            "csv",
            &[Loss::FormulaCells],
        );
        assert_eq!(csv.unwrap(), b"item,amount\r\n=1+1,IDR 5\r\n");
        assert_eq!(
            run(TABLE_DOC, "table:0", "yaml").unwrap(),
            "- \"item\": \"=1+1\"\n  \"amount\": \"IDR 5\"\n"
        );
        assert!(run(TABLE_DOC, "table:0", "xlsx").unwrap().starts_with("PK"));
        assert!(run(TABLE_DOC, "table:9", "csv").is_err());
    }

    #[test]
    fn a_table_of_a_document_with_attachments_becomes_an_excel_file() {
        let source = include_bytes!("../../../conformance/samples/uat-payment-page-en.tegas");
        let names = "login.png\npay-card.png\npay-transfer.png\nrefund.png\nexpired.log";
        let options = tegas_core::Options {
            attachments: &names.lines().map(String::from).collect::<Vec<_>>(),
            ..Default::default()
        };
        let report = tegas_core::check(source, &options);
        let file = export(source, names, report, "table:1", "xlsx", &[]).unwrap();
        assert!(file.starts_with(b"PK"));
    }

    #[test]
    fn one_operation_and_one_record_leave_out_the_others() {
        let source = include_str!("../../../conformance/samples/api-orders-en.tegas");
        let report = tegas_core::check(source.as_bytes(), &Default::default());
        let blocks = list(&report);
        let ops: Vec<_> = blocks
            .iter()
            .filter(|b| b.id.starts_with("operation:"))
            .collect();
        assert!(ops.len() > 1);
        let one = run(source, &ops[0].id, "openapi").unwrap();
        assert!(one.contains(ops[0].id.trim_start_matches("operation:")));
        assert!(!one.contains(ops[1].id.trim_start_matches("operation:")));
        let record = blocks.iter().find(|b| b.id.starts_with("record:")).unwrap();
        assert!(run(source, &record.id, "json-schema").is_ok());
    }
}
