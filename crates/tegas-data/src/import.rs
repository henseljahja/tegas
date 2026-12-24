//! A YAML, JSON or TOML file as a Tegas config document. Import is
//! extraction: what had to be guessed is listed.

use std::collections::HashSet;

use tegas_core::data::{holds_secret, secret_key, Data, Placed, PlacedValue};
use tegas_core::diag::{pos, Pos};
use tegas_core::json::Json;
use tegas_core::value::{check, is_forbidden, TypeName};

use crate::read::{fault, read, FileError, Format};

/// Something the user has to confirm. The place is in the imported file, or
/// 0 and 0 for the whole file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess {
    pub line: usize,
    pub column: usize,
    /// The key path, or empty.
    pub key: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    /// The Tegas document in the standard form.
    pub document: String,
    pub guesses: Vec<Guess>,
}

/// A value as it goes into the document.
enum Node {
    Scalar(Json),
    /// A TOML date or time, with its type.
    Date(TypeName, String),
    /// A reference in place of a secret.
    Secret(String),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

struct Prepare<'a> {
    dates: &'a [Pos],
    guesses: Vec<Guess>,
    /// The places of the values that were not copied.
    hidden: Vec<Pos>,
    /// The variable names that a reference already has.
    used: HashSet<String>,
}

/// The variables that the file itself already refers to.
fn references(value: &Placed, used: &mut HashSet<String>) {
    match &value.value {
        PlacedValue::Object(members) => members.iter().for_each(|(_, v)| references(v, used)),
        PlacedValue::Array(items) => items.iter().for_each(|v| references(v, used)),
        PlacedValue::Scalar(Json::String(s)) => {
            if let Some(name) = s.strip_prefix("env:") {
                used.insert(name.to_string());
            }
        }
        PlacedValue::Scalar(_) => {}
    }
}

fn private_key(text: &str) -> bool {
    text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----")
}

fn variable(path: &str) -> String {
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let name = name.trim_matches('_');
    match name.chars().next() {
        Some(c) if !c.is_ascii_digit() => name.to_string(),
        _ => format!("SECRET_{name}"),
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

impl Prepare<'_> {
    fn guess(&mut self, at: Pos, key: &str, message: impl Into<String>) {
        self.guesses.push(Guess {
            line: at.line,
            column: at.column,
            key: key.to_string(),
            message: message.into(),
        });
    }

    fn secret(&mut self, at: Pos, path: &str) -> Node {
        let wanted = variable(path);
        let mut name = wanted.clone();
        let mut n = 1;
        while !self.used.insert(name.clone()) {
            n += 1;
            name = format!("{wanted}_{n}");
        }
        let reference = format!("env:{name}");
        self.hidden.push(at);
        if n > 1 {
            self.guess(
                at,
                path,
                format!("`env:{wanted}` is already in use, so this secret is `{reference}`."),
            );
        }
        self.guess(
            at,
            path,
            format!(
                "This looks like a secret, so its value was not copied. The document says `{reference}`. Set that variable, or change the reference."
            ),
        );
        Node::Secret(reference)
    }

    /// `under` is set below a secret key, and says whether a number is fine.
    fn node(&mut self, from: &Placed, path: &str, under: Option<bool>) -> Node {
        match &from.value {
            PlacedValue::Object(members) => {
                let named = members.iter().find_map(|(k, v)| match &v.value {
                    PlacedValue::Scalar(Json::String(name)) if k == "name" => name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
                        .then_some(name.as_str()),
                    _ => None,
                });
                Node::Map(
                    members
                        .iter()
                        .map(|(key, v)| {
                            let mut own = secret_key(key);
                            if own.is_none() && key == "value" {
                                own = named.and_then(secret_key);
                            }
                            // Everything below a secret key is secret. A
                            // number is fine only if each such key allows it.
                            let under = match (under, own) {
                                (Some(a), Some(b)) => Some(a && b),
                                (a, b) => a.or(b),
                            };
                            let path = join(path, key);
                            if private_key(key) || holds_secret(key) {
                                self.guess(v.key_at, "", "A key holds a secret.");
                            }
                            (key.clone(), self.node(v, &path, under))
                        })
                        .collect(),
                )
            }
            PlacedValue::Array(items) => Node::List(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| self.node(v, &format!("{path}.{i}"), under))
                    .collect(),
            ),
            PlacedValue::Scalar(value) => {
                if let Some(tokens) = under {
                    let fine = match value {
                        Json::Null | Json::Bool(_) => true,
                        Json::Number(_) => tokens,
                        Json::String(s) => s.is_empty(),
                        _ => false,
                    };
                    if !fine {
                        return match value {
                            Json::String(s) if check(TypeName::SecretRef, s, None).is_some() => {
                                Node::Secret(s.clone())
                            }
                            _ => self.secret(from.at, path),
                        };
                    }
                }
                if let Json::String(s) = value {
                    if holds_secret(s) || private_key(s) {
                        return self.secret(from.at, path);
                    }
                    if self.dates.contains(&from.at) {
                        let kinds = [TypeName::Date, TypeName::Datetime, TypeName::Time];
                        if let Some(ty) = kinds.iter().find(|t| check(**t, s, None).is_some()) {
                            self.guess(
                                from.at,
                                path,
                                format!("A TOML date or time is written as `{}`.", ty.name()),
                            );
                            return Node::Date(*ty, s.clone());
                        }
                    }
                }
                Node::Scalar(value.clone())
            }
        }
    }
}

/// Every ASCII punctuation character may be escaped. The standard form drops
/// the escapes that are not needed.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The escapes of `quoted` (SPEC 7.7).
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if is_forbidden(c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn path_text(path: &[String]) -> String {
    let parts: Vec<String> = path
        .iter()
        .map(|p| {
            let bare = !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
            if bare {
                p.clone()
            } else {
                quoted(p)
            }
        })
        .collect();
    parts.join(".")
}

fn is_text(s: &str) -> bool {
    check(TypeName::Text, s, None).is_some() && !s.chars().any(is_forbidden)
}

/// The type and value text of a cell, if a key table can say this value.
fn cell(node: &Node) -> Option<(TypeName, String)> {
    Some(match node {
        Node::Scalar(Json::Null) => (TypeName::Null, "null".into()),
        Node::Scalar(Json::Bool(b)) => (TypeName::Bool, b.to_string()),
        Node::Scalar(Json::Number(n)) => {
            let ty = [TypeName::Count, TypeName::Number]
                .into_iter()
                .find(|t| check(*t, n, None).is_some())?;
            (ty, n.clone())
        }
        Node::Scalar(Json::String(s)) if is_text(s) => (TypeName::Text, s.clone()),
        Node::Scalar(Json::String(s)) => (TypeName::Quoted, quoted(s)),
        Node::Date(ty, s) => (*ty, s.clone()),
        Node::Secret(s) => (TypeName::SecretRef, s.clone()),
        Node::Map(m) if m.is_empty() => (TypeName::Empty, "map".into()),
        Node::List(l) if l.is_empty() => (TypeName::Empty, "list".into()),
        _ => return None,
    })
}

/// A list of values of one type, for a `list` cell.
fn list_cell(items: &[Node]) -> Option<(TypeName, String)> {
    let cells: Vec<(TypeName, String)> = items.iter().map(cell).collect::<Option<_>>()?;
    let ty = cells.first()?.0;
    let listable = !ty.is_data_only() && cells.iter().all(|c| c.0 == ty);
    let texts: Vec<String> = cells.iter().map(|c| escape(&c.1)).collect();
    listable.then(|| (ty, texts.join(", ")))
}

/// Text that reads better as a code block than as one quoted line.
fn block_text(s: &str) -> bool {
    s.contains('\n') && !s.chars().any(|c| c != '\n' && c != '\t' && is_forbidden(c))
}

/// A value of a `{json}` block. A secret there can only be empty.
fn to_json(node: &Node) -> Json {
    match node {
        Node::Scalar(v) => v.clone(),
        Node::Date(_, s) => Json::str(s.as_str()),
        Node::Secret(_) => Json::str(""),
        Node::List(l) => Json::Array(l.iter().map(to_json).collect()),
        Node::Map(m) => Json::Object(m.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()),
    }
}

fn holds_reference(node: &Node) -> bool {
    match node {
        Node::Secret(_) => true,
        Node::List(l) => l.iter().any(holds_reference),
        Node::Map(m) => m.iter().any(|m| holds_reference(&m.1)),
        _ => false,
    }
}

/// A heading with the body that goes under it.
enum Later<'n> {
    Items(Vec<String>, &'n [Node]),
    Text(Vec<String>, &'n str),
    Json(Vec<String>, &'n Node),
}

struct Writer {
    out: String,
    guesses: Vec<Guess>,
}

impl Writer {
    fn guess(&mut self, key: &str, message: &str) {
        self.guesses.push(Guess {
            line: 0,
            column: 0,
            key: key.to_string(),
            message: message.to_string(),
        });
    }

    fn rows<'n>(
        &mut self,
        members: &'n [(String, Node)],
        path: &[String],
        rows: &mut Vec<String>,
        later: &mut Vec<Later<'n>>,
    ) {
        for (key, node) in members {
            let path = [path, std::slice::from_ref(key)].concat();
            let row = |ty: &str, value: String| {
                format!("| {} | {ty} | {value} |", escape(&path_text(&path)))
            };
            let deep = path.len() >= 32;
            match node {
                Node::Scalar(Json::String(s)) if block_text(s) && !deep => {
                    later.push(Later::Text(path, s));
                }
                Node::Map(inner) if !inner.is_empty() && !deep => {
                    self.rows(inner, &path, rows, later);
                }
                Node::List(items) if !items.is_empty() => {
                    if let Some((ty, value)) = list_cell(items) {
                        rows.push(row(&format!("{} list", ty.name()), value));
                    } else if items
                        .iter()
                        .all(|i| matches!(i, Node::Map(m) if !m.is_empty()))
                    {
                        later.push(Later::Items(path, items));
                    } else {
                        later.push(Later::Json(path, node));
                    }
                }
                _ => match cell(node) {
                    Some((ty, value)) => rows.push(row(ty.name(), escape(&value))),
                    None => later.push(Later::Json(path, node)),
                },
            }
        }
    }

    /// The key table and sub-headings of a map. Its heading is at `level`.
    fn map(&mut self, members: &[(String, Node)], level: usize) {
        let mut rows = Vec::new();
        let mut later = Vec::new();
        self.rows(members, &[], &mut rows, &mut later);
        if !rows.is_empty() {
            self.out
                .push_str("\n| Key | Type | Value |\n|---|---|---|\n");
            for row in rows {
                self.out.push_str(&row);
                self.out.push('\n');
            }
        }
        for part in later {
            let marks = "#".repeat(level + 1);
            match part {
                Later::Items(path, items) if level < 6 => {
                    for item in items {
                        if let Node::Map(inner) = item {
                            self.heading(&marks, &path, "item");
                            self.map(inner, level + 1);
                        }
                    }
                }
                Later::Text(path, text) if level < 6 => {
                    let tag = if text.ends_with('\n') {
                        "string"
                    } else {
                        "string trim"
                    };
                    self.heading(&marks, &path, tag);
                    self.code("", text.strip_suffix('\n').unwrap_or(text), text.is_empty());
                }
                Later::Json(path, node) if level < 6 => self.json(&marks, &path, node),
                Later::Items(path, _) | Later::Text(path, _) | Later::Json(path, _) => {
                    // Headings stop at level 6, so nothing below can go on.
                    self.guess(&path_text(&path), "This is nested too deep to import.");
                }
            }
        }
    }

    fn json(&mut self, marks: &str, path: &[String], node: &Node) {
        let name = path_text(path);
        self.guess(
            &name,
            "A key table cannot say this value, so it is kept as a `{json}` block. Its values have no Tegas types.",
        );
        if holds_reference(node) {
            self.guess(&name, "A secret in this block is left empty.");
        }
        self.heading(marks, path, "json");
        let mut text = String::new();
        for c in to_json(node).to_pretty().chars() {
            if c != '\n' && is_forbidden(c) {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    text.push_str(&format!("\\u{unit:04x}"));
                }
            } else {
                text.push(c);
            }
        }
        self.code("json", &text, false);
    }

    fn heading(&mut self, marks: &str, path: &[String], tag: &str) {
        let path = escape(&path_text(path));
        self.out.push_str(&format!("\n{marks} {path} {{{tag}}}\n"));
    }

    fn code(&mut self, language: &str, text: &str, empty: bool) {
        let longest = text
            .lines()
            .map(|l| l.trim_start().chars().take_while(|&c| c == '`').count())
            .max()
            .unwrap_or(0);
        let fence = "`".repeat(longest.max(2) + 1);
        self.out.push_str(&format!("\n{fence}{language}\n"));
        if !empty {
            self.out.push_str(text);
            self.out.push('\n');
        }
        self.out.push_str(&fence);
        self.out.push('\n');
    }
}

/// Whether the checked data says what was read. The order of keys may differ.
fn same(node: &Node, value: &Json) -> bool {
    match (node, value) {
        (Node::Secret(r), Json::String(s)) => s == r || s.is_empty(),
        (Node::List(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Node::Map(a), Json::Object(b)) => {
            let b: std::collections::HashMap<&str, &Json> =
                b.iter().map(|m| (m.0.as_str(), &m.1)).collect();
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k.as_str()).is_some_and(|w| same(v, w)))
        }
        (Node::Scalar(a), b) => a == b,
        (Node::Date(_, a), Json::String(b)) => a == b,
        _ => false,
    }
}

/// Makes a `config@1.0` document from a file. `title` is its title. Each YAML
/// document becomes one `{data}` section.
pub fn import(bytes: &[u8], format: Format, title: &str) -> Result<Imported, FileError> {
    let file = read(bytes, format)?;
    let mut prepare = Prepare {
        dates: &file.dates,
        guesses: Vec::new(),
        hidden: Vec::new(),
        used: HashSet::new(),
    };
    for document in &file.documents {
        references(document, &mut prepare.used);
    }
    let commented = format != Format::Json
        && String::from_utf8_lossy(bytes)
            .lines()
            .any(|l| l.trim_start().starts_with('#') || l.contains(" #"));
    if commented {
        prepare.guess(Pos::default(), "", "Comments are not kept.");
    }
    let mut roots = Vec::new();
    for document in &file.documents {
        match prepare.node(document, "", None) {
            Node::Map(members) if !members.is_empty() => roots.push(members),
            // An empty YAML document between two `---` lines.
            Node::Scalar(Json::Null) => {}
            _ => {
                return Err(fault(
                    document.at,
                    "A data section needs a map with at least one key at its root.",
                ))
            }
        }
    }
    // A note of the reader can quote a value, so none is kept for a secret.
    for (at, message) in &file.notes {
        if !prepare.hidden.contains(at) {
            prepare.guess(*at, "", message.clone());
        }
    }
    if roots.is_empty() {
        return Err(fault(pos(1, 1), "The file has no value."));
    }

    let title: String = title.chars().filter(|&c| !is_forbidden(c)).collect();
    let title = match title.trim() {
        "" => "Imported configuration",
        title => title,
    };
    let mut writer = Writer {
        out: format!("---\nformat: 1\nprofile: config@1.0\ntitle: {title}\n---\n"),
        guesses: prepare.guesses,
    };
    for (i, root) in roots.iter().enumerate() {
        let number = if roots.len() > 1 {
            format!(" {}", i + 1)
        } else {
            String::new()
        };
        writer
            .out
            .push_str(&format!("\n## Settings{number} {{data}}\n"));
        writer.map(root, 2);
    }

    let failed = |why: String| {
        fault(
            Pos::default(),
            format!("The file cannot be written as a Tegas document. {why}"),
        )
    };
    let formatted = tegas_core::format(writer.out.as_bytes())
        .map_err(|d| failed(d.first().map(|d| d.message.clone()).unwrap_or_default()))?;
    let report = tegas_core::check(formatted.as_bytes(), &tegas_core::Options::default());
    let sections = report.data.as_deref().filter(|_| !report.has_errors());
    let Some(sections) = sections else {
        let first = report.diagnostics.first();
        return Err(failed(first.map(|d| d.message.clone()).unwrap_or_default()));
    };
    let kept = sections.len() == roots.len()
        && roots.into_iter().zip(sections).all(|(root, section)| {
            let value: &Data = &section.value;
            same(&Node::Map(root), &value.to_json())
        });
    if !kept {
        return Err(failed(
            "Some value would change, for example by being nested too deep.".into(),
        ));
    }
    Ok(Imported {
        document: formatted,
        guesses: writer.guesses,
    })
}
