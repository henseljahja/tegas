//! Reading what an Excel file shows.

use std::collections::{BTreeMap, HashMap};

use roxmltree::Node;
use tegas_core::decimal::Decimal;

use crate::xml::{self, attr, child, children};
use crate::zip::Package;
use crate::OfficeError;

/// The most cells read from one file.
const MAX_CELLS: usize = 500_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Empty,
    Text(String),
    Number(String),
    Bool(bool),
    Error(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub value: Value,
    pub formula: Option<String>,
    /// The number format code.
    pub format: String,
    pub hidden: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Sheet {
    pub name: String,
    /// By row and column, both from 0.
    pub cells: BTreeMap<(u32, u32), Cell>,
    pub around: Vec<String>,
    pub odd: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Xlsx {
    pub sheets: Vec<Sheet>,
    pub odd: Vec<String>,
}

/// A number as at most 15 significant digits, which is what Excel keeps.
pub(crate) fn number(text: &str) -> Option<String> {
    if text.len() > 400 {
        return None;
    }
    let plain = Decimal::parse_json(text)?.to_string();
    let (sign, rest) = match plain.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", plain.as_str()),
    };
    let point = rest.find('.').unwrap_or(rest.len());
    let mut digits: Vec<u8> = rest.bytes().filter(u8::is_ascii_digit).collect();
    let Some(first) = digits.iter().position(|&d| d != b'0') else {
        return Some("0".into());
    };
    let mut point = point;
    let keep = first + 15;
    if digits.len() > keep {
        let up = digits[keep] >= b'5';
        for d in &mut digits[keep..] {
            *d = b'0';
        }
        if up {
            let mut i = keep;
            loop {
                if i == 0 {
                    digits.insert(0, b'1');
                    point += 1;
                    break;
                }
                i -= 1;
                if digits[i] == b'9' {
                    digits[i] = b'0';
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
    }
    let all = String::from_utf8_lossy(&digits);
    let (whole, frac) = all.split_at(point.min(all.len()));
    let frac = frac.trim_end_matches('0');
    Some(if frac.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac}")
    })
}

/// Undoes the `_x0041_` escapes of a cell text.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 2..at + 6)
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .filter(|_| rest.as_bytes().get(at + 6) == Some(&b'_'))
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .and_then(char::from_u32);
        match code {
            Some(c) => {
                out.push(c);
                rest = &rest[at + 7..];
            }
            None => {
                out.push('_');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of a string item: its own text or that of its runs.
fn rich(node: Node) -> String {
    let mut out = String::new();
    for part in node.children().filter(Node::is_element) {
        match part.tag_name().name() {
            "t" => out.push_str(part.text().unwrap_or("")),
            "r" => {
                for t in children(part, "t") {
                    out.push_str(t.text().unwrap_or(""));
                }
            }
            _ => {}
        }
    }
    unescape(&out)
}

/// `B3` as row and column from 0.
fn position(at: &str) -> Option<(u32, u32)> {
    let letters = at.bytes().take_while(u8::is_ascii_uppercase).count();
    if !(1..=3).contains(&letters) {
        return None;
    }
    let column = at
        .bytes()
        .take(letters)
        .fold(0u32, |n, b| n * 26 + u32::from(b - b'A') + 1);
    let row: u32 = at.get(letters..)?.parse().ok()?;
    Some((row.checked_sub(1)?, column - 1))
}

fn builtin_format(id: &str) -> &'static str {
    match id {
        "1" => "0",
        "2" => "0.00",
        "3" => "#,##0",
        "4" => "#,##0.00",
        "9" => "0%",
        "10" => "0.00%",
        "14" => "yyyy-mm-dd",
        "15" | "16" | "17" => "d-mmm-yy",
        "18" | "20" => "hh:mm",
        "19" | "21" => "hh:mm:ss",
        "22" => "yyyy-mm-dd hh:mm",
        "49" => "@",
        _ => "General",
    }
}

fn formats(bytes: &[u8]) -> Result<Vec<String>, OfficeError> {
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let custom: HashMap<&str, &str> = child(root, "numFmts")
        .into_iter()
        .flat_map(|n| children(n, "numFmt"))
        .filter_map(|f| Some((attr(f, "numFmtId")?, attr(f, "formatCode")?)))
        .collect();
    Ok(child(root, "cellXfs")
        .into_iter()
        .flat_map(|n| children(n, "xf"))
        .map(|xf| {
            let id = attr(xf, "numFmtId").unwrap_or("0");
            custom
                .get(id)
                .copied()
                .unwrap_or(builtin_format(id))
                .to_string()
        })
        .collect())
}

fn off(node: Node, name: &str) -> bool {
    matches!(attr(node, name), Some("1" | "true"))
}

fn sheet(
    bytes: &[u8],
    name: &str,
    shared: &[String],
    formats: &[String],
    left: &mut usize,
) -> Result<Sheet, OfficeError> {
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let mut out = Sheet {
        name: name.to_string(),
        ..Sheet::default()
    };
    let narrow: Vec<(u32, u32)> = child(root, "cols")
        .into_iter()
        .flat_map(|n| children(n, "col"))
        .filter(|c| off(*c, "hidden") || attr(*c, "width") == Some("0"))
        .filter_map(|c| Some((attr(c, "min")?.parse().ok()?, attr(c, "max")?.parse().ok()?)))
        .collect();
    let data = child(root, "sheetData");
    for row in data.into_iter().flat_map(|d| children(d, "row")) {
        let row_hidden = off(row, "hidden") || attr(row, "ht") == Some("0");
        for c in children(row, "c") {
            let Some(at) = attr(c, "r").and_then(position) else {
                return Err(OfficeError::new(
                    "A cell has no address. Save the file again from Excel",
                ));
            };
            let raw = child(c, "v").and_then(|v| v.text()).unwrap_or("");
            let value = match attr(c, "t").unwrap_or("n") {
                "s" => raw
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| shared.get(i))
                    .map(|s| Value::Text(s.clone()))
                    .ok_or_else(|| OfficeError::new("A shared text is missing"))?,
                "inlineStr" => Value::Text(child(c, "is").map(rich).unwrap_or_default()),
                "str" => Value::Text(unescape(raw)),
                "b" => Value::Bool(raw == "1"),
                "e" => Value::Error(raw.to_string()),
                _ if raw.is_empty() => Value::Empty,
                _ => number(raw).map_or_else(|| Value::Error(raw.to_string()), Value::Number),
            };
            let formula = child(c, "f").map(|f| f.text().unwrap_or("(shared)").to_string());
            if formula.is_none() && (value == Value::Empty || value == Value::Text(String::new())) {
                continue;
            }
            *left = left.checked_sub(1).ok_or_else(|| {
                OfficeError::new("The file has too many cells. Split it into smaller files")
            })?;
            let format = attr(c, "s")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|s| formats.get(s))
                .cloned()
                .unwrap_or_else(|| "General".into());
            let column = at.1 + 1;
            let hidden = row_hidden || narrow.iter().any(|&(a, b)| a <= column && column <= b);
            out.cells.insert(
                at,
                Cell {
                    value,
                    formula,
                    format,
                    hidden,
                },
            );
        }
    }
    for node in root.children().filter(Node::is_element) {
        match node.tag_name().name() {
            "mergeCells" => out.odd.extend(
                children(node, "mergeCell")
                    .map(|m| format!("merged cells {}", attr(m, "ref").unwrap_or(""))),
            ),
            "conditionalFormatting" => out.odd.push(format!(
                "conditional formatting {}",
                attr(node, "sqref").unwrap_or("")
            )),
            "headerFooter" => {
                for part in node.children().filter(Node::is_element) {
                    let text = part.text().unwrap_or("");
                    if !text.is_empty() {
                        out.around.push(text.to_string());
                    }
                }
            }
            "drawing" | "legacyDrawing" | "oleObjects" | "controls" | "picture" => out
                .odd
                .push("drawing, comment, picture or embedded object".into()),
            _ => {}
        }
    }
    Ok(out)
}

pub(crate) fn read(package: &Package) -> Result<Xlsx, OfficeError> {
    let main = xml::main_part(package, "xl/")?;
    let rels = xml::rels(package, &main)?;
    let part = |kind: &str| {
        rels.values()
            .find(|r| r.kind == kind && !r.external)
            .and_then(|r| package.get(&r.target))
    };
    let mut shared = Vec::new();
    if let Some(bytes) = part("sharedStrings") {
        let doc = xml::parse(bytes)?;
        shared = children(doc.root_element(), "si").map(rich).collect();
    }
    let formats = part("styles").map(formats).transpose()?.unwrap_or_default();
    let bytes = package
        .get(&main)
        .ok_or_else(|| OfficeError::new("The workbook part is missing"))?;
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let mut out = Xlsx::default();
    let mut left = MAX_CELLS;
    let mut total = 0;
    for node in child(root, "sheets")
        .into_iter()
        .flat_map(|n| children(n, "sheet"))
    {
        let name = attr(node, "name").unwrap_or("");
        let target = node
            .attributes()
            .find(|a| a.name() == "id" && a.namespace().is_some())
            .and_then(|a| rels.get(a.value()))
            .filter(|r| !r.external);
        let Some(bytes) = target.and_then(|r| package.get(&r.target)) else {
            return Err(OfficeError::new(format!("The sheet `{name}` is missing")));
        };
        // Many sheets may point at one part, so the work is limited too.
        total += bytes.len();
        if total > crate::zip::MAX_TOTAL {
            return Err(OfficeError::new("The workbook is too large"));
        }
        let mut read = sheet(bytes, name, &shared, &formats, &mut left)?;
        if attr(node, "state").is_some_and(|s| s != "visible") {
            read.odd.push("the sheet is hidden".into());
        }
        out.sheets.push(read);
    }
    for r in rels.values() {
        if matches!(
            r.kind.as_str(),
            "externalLink" | "connections" | "pivotCacheDefinition"
        ) {
            out.odd
                .push("link to another file or data connection".into());
        }
    }
    for name in child(root, "definedNames")
        .into_iter()
        .flat_map(|n| children(n, "definedName"))
    {
        let label = attr(name, "name").unwrap_or("");
        if !label.starts_with("_xlnm.") {
            out.odd.push(format!("named range {label}"));
        }
    }
    Ok(out)
}
