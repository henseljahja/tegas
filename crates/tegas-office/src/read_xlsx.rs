//! Reading what an Excel file shows.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use roxmltree::Node;
use tegas_core::decimal::Decimal;

use crate::ink::{self, Rgb};
use crate::limits::{self, note, MAX_GRID, MAX_TEXT_BYTES};
use crate::xml::{self, attr, child, children};
use crate::zip::Package;
use crate::OfficeError;

/// The most cells read from one file.
const MAX_CELLS: usize = 500_000;
/// The longest number format and sheet name. Excel allows no more.
const MAX_LABEL: usize = 255;
/// The most kinds of rich text look in one string.
const MAX_INKS: usize = 64;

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
    /// The text is tiny, or in the colour of the cell.
    pub unseen: bool,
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

/// One part of a number format: a character that is shown as it is (`true`)
/// or one that is a code.
pub(crate) fn tokens(format: &str) -> Vec<(bool, char)> {
    let mut out = Vec::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.extend(chars.by_ref().take_while(|&c| c != '"').map(|c| (true, c))),
            '\\' => out.extend(chars.next().map(|c| (true, c))),
            // Room as wide as the next character, or filled with it.
            '_' | '*' => {
                out.push((false, c));
                out.extend(chars.next().map(|c| (false, c)));
            }
            '[' => {
                out.push((false, c));
                for c in chars.by_ref() {
                    out.push((false, c.to_ascii_lowercase()));
                    if c == ']' {
                        break;
                    }
                }
            }
            // Excel shows these as they are, with or without quotes.
            '$' | '-' | '+' | '(' | ')' | ':' | ' ' | '!' | '^' | '&' | '\'' | '~' | '{' | '}'
            | '<' | '>' | '=' => out.push((true, c)),
            c => out.push((false, c.to_ascii_lowercase())),
        }
    }
    out
}

/// A format code with one spelling for what it shows. Programs differ in how
/// they quote.
pub(crate) fn canonical(format: &str) -> String {
    let mut out = String::new();
    for (literal, c) in tokens(format) {
        if literal {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The colours a workbook can name.
struct Colours {
    theme: HashMap<String, Rgb>,
    /// The palette, if the workbook has its own.
    indexed: Vec<Option<Rgb>>,
}

impl Colours {
    fn of(&self, node: Node) -> Option<Rgb> {
        if let Some(value) = attr(node, "rgb") {
            return ink::rgb(value);
        }
        let found = if let Some(at) = attr(node, "theme") {
            // Excel counts the light colours first.
            let name = match at {
                "0" => "lt1",
                "1" => "dk1",
                "2" => "lt2",
                "3" => "dk2",
                "4" => "accent1",
                "5" => "accent2",
                "6" => "accent3",
                "7" => "accent4",
                "8" => "accent5",
                "9" => "accent6",
                "10" => "hlink",
                "11" => "folHlink",
                _ => return None,
            };
            self.theme.get(name).copied()?
        } else {
            let at: usize = attr(node, "indexed")?.parse().ok()?;
            match self.indexed.get(at) {
                Some(found) => (*found)?,
                None => match at {
                    0 | 8 => ink::BLACK,
                    1 | 9 => ink::WHITE,
                    _ => return None,
                },
            }
        };
        Some(ink::tint(found, attr(node, "tint").map_or(0, thousandths)))
    }
}

/// A tint from -1 to 1 as a whole number of thousandths.
fn thousandths(text: &str) -> i32 {
    let Some(number) = Decimal::parse_json(text).filter(|_| text.len() < 40) else {
        return 0;
    };
    let text = number.to_string();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.as_str()),
    };
    let (whole, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let frac: String = frac.chars().chain("000".chars()).take(3).collect();
    let whole: i32 = whole.parse().unwrap_or(1);
    sign * (whole.min(1) * 1000 + frac.parse::<i32>().unwrap_or(0))
}

/// The colour and whether the letters are too small to read.
type Ink = (Option<Rgb>, bool);

fn font(node: Node, colours: &Colours) -> Ink {
    let tiny = child(node, "sz")
        .and_then(|s| attr(s, "val"))
        .and_then(Decimal::parse_json)
        .zip(Decimal::parse("4"))
        .is_some_and(|(size, least)| size < least);
    (child(node, "color").and_then(|c| colours.of(c)), tiny)
}

fn unseen(ink: Ink, fill: Rgb) -> bool {
    ink.1 || ink.0.is_some_and(|c| ink::alike(c, fill))
}

/// What a cell style says.
#[derive(Clone)]
struct Format {
    code: String,
    font: Ink,
    fill: Rgb,
}

impl Default for Format {
    fn default() -> Self {
        Format {
            code: "General".into(),
            font: (None, false),
            fill: ink::WHITE,
        }
    }
}

fn formats(bytes: &[u8], colours: &mut Colours) -> Result<Vec<Format>, OfficeError> {
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let list = |group: &str, item: &'static str| {
        child(root, group)
            .into_iter()
            .flat_map(move |n| children(n, item))
    };
    colours.indexed = child(root, "colors")
        .and_then(|c| child(c, "indexedColors"))
        .into_iter()
        .flat_map(|n| children(n, "rgbColor"))
        .map(|c| attr(c, "rgb").and_then(ink::rgb))
        .collect();
    let custom: HashMap<&str, &str> = list("numFmts", "numFmt")
        .filter_map(|f| Some((attr(f, "numFmtId")?, attr(f, "formatCode")?)))
        .collect();
    if custom.values().any(|c| c.chars().count() > MAX_LABEL) {
        return Err(limits::too_much("long number formats"));
    }
    let fonts: Vec<Ink> = list("fonts", "font").map(|f| font(f, colours)).collect();
    let fills: Vec<Rgb> = list("fills", "fill")
        .map(|f| {
            child(f, "patternFill")
                .filter(|p| attr(*p, "patternType") == Some("solid"))
                .and_then(|p| child(p, "fgColor"))
                .and_then(|c| colours.of(c))
                .unwrap_or(ink::WHITE)
        })
        .collect();
    Ok(list("cellXfs", "xf")
        .map(|xf| {
            let id = attr(xf, "numFmtId").unwrap_or("0");
            let at = |name: &str| attr(xf, name).and_then(|v| v.parse::<usize>().ok());
            Format {
                code: custom
                    .get(id)
                    .copied()
                    .unwrap_or(builtin_format(id))
                    .to_string(),
                font: fonts
                    .get(at("fontId").unwrap_or(0))
                    .copied()
                    .unwrap_or_default(),
                fill: fills
                    .get(at("fillId").unwrap_or(0))
                    .copied()
                    .unwrap_or(ink::WHITE),
            }
        })
        .collect())
}

/// A string item with the looks of its runs.
#[derive(Default)]
struct Item {
    text: String,
    inks: BTreeSet<Ink>,
}

fn item(node: Node, colours: &Colours) -> Item {
    let mut inks = BTreeSet::new();
    for properties in children(node, "r").filter_map(|r| child(r, "rPr")) {
        if inks.len() <= MAX_INKS {
            inks.insert(font(properties, colours));
        }
    }
    Item {
        text: rich(node),
        inks,
    }
}

impl Item {
    fn unseen(&self, fill: Rgb) -> bool {
        self.inks.len() > MAX_INKS || self.inks.iter().any(|&i| unseen(i, fill))
    }
}

fn off(node: Node, name: &str) -> bool {
    matches!(attr(node, name), Some("1" | "true"))
}

/// A width or height below one, which shows nothing.
fn closed(size: Option<&str>) -> bool {
    size.is_some_and(|s| s == "0" || s.starts_with("0."))
}

/// What reading the sheets has used up.
struct Used {
    cells: usize,
    text: usize,
    grid: usize,
}

fn sheet(
    bytes: &[u8],
    name: &str,
    shared: &[Item],
    formats: &[Format],
    colours: &Colours,
    used: &mut Used,
) -> Result<Sheet, OfficeError> {
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let mut out = Sheet {
        name: name.to_string(),
        ..Sheet::default()
    };
    let mut ranges: Vec<(u32, u32)> = child(root, "cols")
        .into_iter()
        .flat_map(|n| children(n, "col"))
        .filter(|c| off(*c, "hidden") || closed(attr(*c, "width")))
        .filter_map(|c| Some((attr(c, "min")?.parse().ok()?, attr(c, "max")?.parse().ok()?)))
        .collect();
    // Joined, so that each cell is looked up quickly.
    ranges.sort_unstable();
    let mut narrow: Vec<(u32, u32)> = Vec::new();
    for (a, b) in ranges {
        match narrow.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => narrow.push((a, b)),
        }
    }
    let data = child(root, "sheetData");
    for row in data.into_iter().flat_map(|d| children(d, "row")) {
        let row_hidden = off(row, "hidden") || closed(attr(row, "ht"));
        for c in children(row, "c") {
            let Some(at) = attr(c, "r").and_then(position) else {
                return Err(OfficeError::new(
                    "A cell has no address. Save the file again from Excel",
                ));
            };
            let raw = child(c, "v").and_then(|v| v.text()).unwrap_or("");
            let format = attr(c, "s")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let format = formats.get(format).cloned().unwrap_or_default();
            let mut hard_to_see = unseen(format.font, format.fill);
            let value = match attr(c, "t").unwrap_or("n") {
                "s" => {
                    let found = raw
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| shared.get(i))
                        .ok_or_else(|| OfficeError::new("A shared text is missing"))?;
                    hard_to_see |= found.unseen(format.fill);
                    // Counted before it is copied.
                    if used.text.saturating_add(found.text.len()) > MAX_TEXT_BYTES {
                        return Err(limits::too_much("much text"));
                    }
                    Value::Text(found.text.clone())
                }
                "inlineStr" => {
                    let found = child(c, "is").map(|n| item(n, colours)).unwrap_or_default();
                    hard_to_see |= found.unseen(format.fill);
                    Value::Text(found.text)
                }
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
            used.cells += 1;
            if used.cells > MAX_CELLS {
                return Err(limits::too_much("many cells"));
            }
            let text = match &value {
                Value::Text(t) | Value::Error(t) => t.len(),
                _ => 0,
            };
            let formula_len = formula.as_ref().map_or(0, String::len);
            used.text = used.text.saturating_add(text + formula_len);
            if used.text > MAX_TEXT_BYTES {
                return Err(limits::too_much("much text"));
            }
            let column = at.1 + 1;
            let hidden = row_hidden || narrow.iter().any(|&(a, b)| a <= column && column <= b);
            out.cells.insert(
                at,
                Cell {
                    value,
                    formula,
                    format: format.code,
                    hidden,
                    unseen: hard_to_see,
                },
            );
        }
    }
    let rows: BTreeSet<u32> = out.cells.keys().map(|k| k.0).collect();
    let columns = out.cells.keys().map(|k| k.1);
    let width = match (columns.clone().min(), columns.max()) {
        (Some(left), Some(right)) => (right - left + 1).min(200),
        _ => 0,
    };
    used.grid = used
        .grid
        .saturating_add(rows.len().saturating_mul(width as usize));
    if used.grid > MAX_GRID {
        return Err(limits::too_much("large tables"));
    }
    for node in root.children().filter(Node::is_element) {
        match node.tag_name().name() {
            "mergeCells" => {
                for m in children(node, "mergeCell") {
                    let at = attr(m, "ref").unwrap_or("");
                    note(&mut out.odd, &format!("merged cells {at}"));
                }
            }
            "conditionalFormatting" => {
                let at = attr(node, "sqref").unwrap_or("");
                note(&mut out.odd, &format!("conditional formatting {at}"));
            }
            "sheetViews" => {
                for view in children(node, "sheetView") {
                    if matches!(attr(view, "showZeros"), Some("0" | "false")) {
                        note(&mut out.odd, "zero values are not shown");
                    }
                    if off(view, "showFormulas") {
                        note(&mut out.odd, "formulas are shown instead of results");
                    }
                }
            }
            "headerFooter" => {
                for part in node.children().filter(Node::is_element) {
                    let text = part.text().unwrap_or("");
                    if !text.is_empty() {
                        out.around.push(text.to_string());
                    }
                }
            }
            "drawing" | "legacyDrawing" | "oleObjects" | "controls" | "picture" => {
                note(&mut out.odd, "drawing, comment, picture or embedded object");
            }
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
    let mut colours = Colours {
        theme: ink::theme(part("theme"))?,
        indexed: Vec::new(),
    };
    let formats = part("styles")
        .map(|b| formats(b, &mut colours))
        .transpose()?
        .unwrap_or_default();
    let mut shared = Vec::new();
    if let Some(bytes) = part("sharedStrings") {
        let doc = xml::parse(bytes)?;
        shared = children(doc.root_element(), "si")
            .map(|n| item(n, &colours))
            .collect();
    }
    let bytes = package
        .get(&main)
        .ok_or_else(|| OfficeError::new("The workbook part is missing"))?;
    let doc = xml::parse(bytes)?;
    let root = doc.root_element();
    let mut out = Xlsx::default();
    let mut used = Used {
        cells: 0,
        text: 0,
        grid: 0,
    };
    let mut total = 0;
    for node in child(root, "sheets")
        .into_iter()
        .flat_map(|n| children(n, "sheet"))
    {
        let name = attr(node, "name").unwrap_or("");
        // The name is repeated for every cell of the sheet.
        if name.chars().count() > MAX_LABEL {
            return Err(limits::too_much("long sheet names"));
        }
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
        let mut read = sheet(bytes, name, &shared, &formats, &colours, &mut used)?;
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
            note(&mut out.odd, "link to another file or data connection");
        }
    }
    for name in child(root, "definedNames")
        .into_iter()
        .flat_map(|n| children(n, "definedName"))
    {
        let label = attr(name, "name").unwrap_or("");
        if !label.starts_with("_xlnm.") {
            note(&mut out.odd, &format!("named range {label}"));
        }
    }
    Ok(out)
}
