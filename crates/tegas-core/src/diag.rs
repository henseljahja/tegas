//! Diagnostics: stable codes, positions and the kind of fix.

use crate::json::Json;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// `Safe`: `fmt` repairs it and the meaning stays. `Meaning`: a person or an AI
/// must choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Safe,
    Meaning,
}

impl Fix {
    pub fn name(self) -> &'static str {
        match self {
            Fix::Safe => "safe",
            Fix::Meaning => "meaning",
        }
    }
}

/// A line and a column, both from 1. Columns count characters in the clean text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub column: usize,
}

pub const fn pos(line: usize, column: usize) -> Pos {
    Pos { line, column }
}

/// From a position to right after the last character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: Pos,
    pub end: Pos,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The number of the rule: 1602 is T1602.
    pub code: u16,
    pub severity: Severity,
    pub pos: Pos,
    pub fix: Fix,
    /// Plain English. The words are not part of the spec.
    pub message: String,
}

impl Diagnostic {
    pub fn code_name(&self) -> String {
        format!("T{}", self.code)
    }

    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::str(self.code_name())),
            ("severity".into(), Json::str(self.severity.name())),
            ("line".into(), Json::num(self.pos.line)),
            ("column".into(), Json::num(self.pos.column)),
            ("fix".into(), Json::str(self.fix.name())),
            ("message".into(), Json::str(self.message.clone())),
        ])
    }
}

/// A list of diagnostics as one JSON array.
pub fn to_json(list: &[Diagnostic]) -> Json {
    Json::Array(list.iter().map(Diagnostic::to_json).collect())
}

/// Every rule of the format: code, name, default severity and fix.
pub const RULES: &[(u16, &str, &str)] = &[
    (1001, "not-utf8", "Save the file as UTF-8."),
    (1002, "byte-order-mark", "Remove the byte order mark, or run `tegas fmt`."),
    (1003, "line-ending", "End lines with a plain line feed, or run `tegas fmt`."),
    (1004, "not-nfc", "Write the text in Unicode form NFC."),
    (1005, "hidden-character", "Remove the hidden or look-alike character."),
    (1006, "trailing-space", "Remove the spaces at the end of the line."),
    (1007, "final-newline", "End the file with exactly one line feed."),
    (1008, "tab", "Use spaces instead of the tab."),
    (1009, "too-big", "Make it smaller. See the limits in the spec."),
    (1101, "front-matter-missing", "Start the file with front matter between two `---` lines."),
    (1102, "front-matter-syntax", "Write each line as `key: value`, with `format` first and `---` at the end."),
    (1103, "front-matter-repeated", "Keep one line for each key."),
    (1104, "front-matter-required", "Add `format`, `profile` and `title`."),
    (1105, "format-unsupported", "This program knows only `format: 1`."),
    (1201, "spacing", "Run `tegas fmt`."),
    (1301, "block-not-allowed", "Quotes, horizontal lines and indented code are not in Tegas. Use a paragraph or a code block."),
    (1302, "heading-syntax", "Write a heading as `## Text`, with plain text, code or values."),
    (1303, "heading-level", "Start at `##` and go one level deeper at a time."),
    (1304, "list-structure", "Indent the line to where the text of its list item starts, or end the list with a blank line."),
    (1305, "list-number", "Number the items 1, 2, 3."),
    (1306, "code-block", "Use a closed block with three backticks and an optional language."),
    (1307, "table-shape", "Give every row the same number of cells, end each line with `|` and put a divider under the header."),
    (1401, "stray-mark", "Close the mark, or put a backslash before it."),
    (1402, "bad-escape", "Write `\\\\` for a backslash."),
    (1403, "html", "HTML is not allowed. Put a backslash before the character."),
    (1404, "bad-link", "Link to `#section`, `https://`, `http://` or `mailto:`."),
    (1405, "bad-image", "Put an image alone on its line: `![description](file.png)`."),
    (1406, "bad-emphasis", "Use `*` or `**` around whole words."),
    (1501, "unknown-type", "Use a type, enum or record that exists."),
    (1502, "bad-value", "Write the value in the one spelling of its type."),
    (1503, "bad-type-use", "Remove the option or argument, or use another type."),
    (1504, "secret-in-file", "Never put a secret in the file. Use a reference such as `env:NAME`."),
    (1601, "column-name", "Give each column its own name, with an optional `{type}`."),
    (1602, "total-mismatch", "Check the rows and the total."),
    (1603, "untagged-total", "Tag the row with `[label]{total}`."),
    (1604, "mixed-units", "Use one currency or unit in a summed column."),
    (1605, "total-row-cell", "In a total row fill the summed cells and leave the others blank."),
    (1606, "total-placement", "Put the marker in the first cell, with data rows above it and a `sum` column."),
    (1607, "blank-cell", "Fill the cell, or mark the column `optional`."),
    (1701, "name-repeated", "Give each id, term and heading id its own name."),
    (1702, "unknown-reference", "Point at a name or section that exists once."),
    (1703, "unused-term", "Use the term with `[term]{ref}`, or remove the mark."),
    (1704, "attachment-missing", "Attach the file with exactly this name."),
    (1801, "data-key-repeated", "Set each key once."),
    (1802, "data-conflict", "A key path cannot go through a value or a closed map."),
    (1803, "data-content", "Give the section the content that its tag needs."),
    (1804, "tag-place", "Use a known tag at its place."),
    (1805, "key-syntax", "Write a key path such as `a.b.\"c.d\"`."),
    (1806, "embedded-json", "Write valid JSON without repeated keys."),
    (1807, "data-not-as-record", "Make the data fit the record."),
    (1901, "model-table", "Give the section one table with the right columns or keys."),
    (1902, "field-number", "Use each field number once, in range and not reserved."),
    (1903, "bad-limits", "Write limits such as `min 1; max 9`, in the order of the spec."),
    (1904, "model-name-repeated", "Give each part its own name."),
    (1905, "route-parameters", "Make the names in the path and the `path` parameters the same."),
    (1906, "oneof", "A oneof group needs two or more optional single fields."),
    (1907, "number-changed", "This breaks old programs. Keep the old shape, or reserve the number."),
    (2001, "profile-unknown", "Use a profile this program has, or give its folder."),
    (2002, "profile-invalid", "Fix the profile file."),
    (2003, "field-required", "Add the front matter line."),
    (2004, "section-required", "Add the section, or give a heading that id."),
    (2005, "column-required", "Add the table or column."),
    (2006, "cell-required", "Fill the cell."),
    (2007, "not-unique", "Use a different value."),
    (2008, "too-few", "Add more."),
    (2009, "total-required", "Add a `[Total]{total}` row."),
    (2010, "product-mismatch", "Check the factors and the result."),
    (2011, "wrong-type", "Use the type that the profile fixes."),
    (2012, "unknown-field", "Check the spelling of the key."),
    (2013, "total-not-equal", "Make the total and the front matter value the same."),
    (2014, "section-empty", "Write the content of the section under its heading."),
];

/// The collector used while checking.
#[derive(Default)]
pub(crate) struct Sink {
    pub list: Vec<Diagnostic>,
}

impl Sink {
    pub fn add(&mut self, code: u16, at: Pos, detail: impl AsRef<str>) {
        let (mut severity, mut fix) = (Severity::Error, Fix::Meaning);
        if matches!(code, 1002..=1004 | 1006 | 1007 | 1201) {
            severity = Severity::Warning;
            fix = Fix::Safe;
        }
        if code == 1703 {
            severity = Severity::Warning;
        }
        self.push(code, severity, fix, at, detail.as_ref());
    }

    pub fn warn(&mut self, code: u16, at: Pos, detail: impl AsRef<str>) {
        self.push(code, Severity::Warning, Fix::Meaning, at, detail.as_ref());
    }

    fn push(&mut self, code: u16, severity: Severity, fix: Fix, at: Pos, detail: &str) {
        let advice = RULES.iter().find(|r| r.0 == code).map_or("", |r| r.2);
        let mut message = String::from(detail);
        if !message.is_empty() {
            message.push_str(". ");
        }
        message.push_str(advice);
        self.list.push(Diagnostic {
            code,
            severity,
            pos: at,
            fix,
            message,
        });
    }

    pub fn has_error_below(&self, code: u16) -> bool {
        self.list
            .iter()
            .any(|d| d.severity == Severity::Error && d.code < code)
    }

    /// Sorted by line, column and code. Some rules report once at one
    /// position.
    pub fn finish(mut self) -> Vec<Diagnostic> {
        self.list.sort_by_key(|d| (d.pos, d.code));
        self.list.dedup_by(|a, b| {
            a.pos == b.pos && a.code == b.code && matches!(a.code, 1504 | 1807 | 1907)
        });
        self.list
    }
}
