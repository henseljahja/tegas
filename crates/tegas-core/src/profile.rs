//! Profiles (section 14): what a kind of document must have.

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

use crate::ast::*;
use crate::check::Facts;
use crate::decimal::Decimal;
use crate::diag::{pos, Pos, Sink};
use crate::front::Front;
use crate::inline::split_type;
use crate::json::{self, Json};
use crate::value::{self, TypeName, Value};

type Type = (String, Option<String>);

#[derive(Debug)]
pub struct Profile {
    pub name: String,
    pub version: String,
    pub title: String,
    pub untagged_warning: bool,
    pub fields: HashMap<String, Type>,
    pub enums: HashMap<String, Vec<String>>,
    /// Section key, column key, type and `list`.
    pub columns: HashMap<String, HashMap<String, (Type, bool)>>,
    pub rules: Vec<Rule>,
    /// Language tag, front matter key and the label that is shown for it.
    pub labels: HashMap<String, HashMap<String, String>>,
    /// True if the program knows these bytes as a released profile.
    pub released: bool,
}

#[derive(Debug)]
pub struct When {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug)]
pub enum Rule {
    RequiredField(String, Option<When>),
    RequiredSection(String),
    RequiredColumn(String, String, Option<When>),
    Unique(String, String),
    MinSection(String, usize),
    MinType(TypeName, usize),
    MinTags(Vec<String>, usize),
    /// A section, and a column that the total row must add up.
    TotalRequired(String, Option<String>),
    Product(String, [String; 2], String),
    TotalEquals(String, String, String),
}

/// The released profiles that this program knows, by file name.
const RELEASED: &str = include_str!("../../../profiles/SHA256SUMS");

fn released_hash(file: &str) -> Option<&'static str> {
    RELEASED.lines().find_map(|line| {
        let (hash, name) = line.split_once("  ")?;
        (name == file).then_some(hash)
    })
}

fn members<'a>(json: &'a Json, needed: &[&str], optional: &[&str]) -> Option<&'a Json> {
    let Json::Object(all) = json else {
        return None;
    };
    let known = all
        .iter()
        .all(|(k, _)| needed.contains(&k.as_str()) || optional.contains(&k.as_str()));
    (known && needed.iter().all(|n| json.get(n).is_some())).then_some(json)
}

fn text(json: &Json, name: &str) -> Option<String> {
    json.get(name)?.as_str().map(String::from)
}

fn integer(json: &Json, name: &str) -> Option<usize> {
    match json.get(name)? {
        Json::Number(n) => n.parse().ok(),
        _ => None,
    }
}

fn texts(json: &Json) -> Option<Vec<String>> {
    match json {
        Json::Array(items) => items.iter().map(|i| i.as_str().map(String::from)).collect(),
        _ => None,
    }
}

fn entries(json: Option<&Json>) -> Option<&[(String, Json)]> {
    match json {
        None => Some(&[]),
        Some(Json::Object(all)) => Some(all),
        Some(_) => None,
    }
}

impl Profile {
    /// Reads the bytes of the profile `name@version`.
    pub fn parse(id: &str, bytes: &[u8]) -> Result<Profile, &'static str> {
        let file = format!("{id}.json");
        let released = match released_hash(&file) {
            Some(hash) => {
                let found: String = Sha256::digest(bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                if found != hash {
                    return Err("this is a changed copy of a released profile");
                }
                true
            }
            None => false,
        };
        let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8")?;
        let json = json::parse(text, 32)?;
        let mut profile =
            Profile::from_json(&json).ok_or("a member is wrong, missing or unknown")?;
        profile.released = released;
        if format!("{}@{}", profile.name, profile.version) != id {
            return Err("the name or version is not that of the file");
        }
        Ok(profile)
    }

    fn from_json(json: &Json) -> Option<Profile> {
        let needed = [
            "profile-format",
            "rule-set",
            "name",
            "version",
            "title",
            "untagged-total",
            "rules",
        ];
        members(json, &needed, &["fields", "enums", "columns", "labels"])?;
        (integer(json, "profile-format")? == 1 && integer(json, "rule-set")? == 1).then_some(())?;
        let name = text(json, "name").filter(|n| value::is_slug(n))?;
        let version = text(json, "version").filter(|v| {
            v.split_once('.')
                .is_some_and(|(a, b)| value::is_int(a) && value::is_int(b))
        })?;
        let untagged_warning = match text(json, "untagged-total")?.as_str() {
            "error" => false,
            "warning" => true,
            _ => return None,
        };
        let mut enums = HashMap::new();
        for (list, values) in entries(json.get("enums"))? {
            let values = texts(values)?;
            (value::is_slug(list) && values.iter().all(|v| value::is_enum_value(v)))
                .then_some(())?;
            enums.insert(list.clone(), values);
        }
        let type_of = |text: &str, column: bool| -> Option<(Type, bool)> {
            let (first, list) = match text.strip_suffix(" list") {
                Some(first) if column => (first, true),
                _ => (text, false),
            };
            let (name, argument) = split_type(first, false)?;
            let ty = TypeName::from_name(name)?;
            let allowed = !ty.is_data_only()
                // A formula is only written where the document says so.
                && ty != TypeName::Math
                && (column || !matches!(ty, TypeName::Term | TypeName::Ref | TypeName::Evidence));
            let argument_fits = match argument {
                Some(a) => ty == TypeName::Enum && enums.contains_key(a),
                None => ty != TypeName::Enum,
            };
            (allowed && argument_fits)
                .then(|| ((name.to_string(), argument.map(String::from)), list))
        };
        let mut fields = HashMap::new();
        for (key, ty) in entries(json.get("fields"))? {
            let core = ["format", "profile", "title", "lang", "theme"];
            (value::is_slug(key) && !core.contains(&key.as_str())).then_some(())?;
            fields.insert(key.clone(), type_of(ty.as_str()?, false)?.0);
        }
        let mut columns = HashMap::new();
        for (section, map) in entries(json.get("columns"))? {
            let mut out = HashMap::new();
            for (column, ty) in entries(Some(map))? {
                out.insert(column.clone(), type_of(ty.as_str()?, true)?);
            }
            columns.insert(section.clone(), out);
        }
        let mut labels = HashMap::new();
        for (tag, map) in entries(json.get("labels"))? {
            value::check(TypeName::Language, tag, None)?;
            let mut out = HashMap::new();
            for (key, label) in entries(Some(map))? {
                // A label is one line of text, for a key that is shown.
                let label = label.as_str().filter(|l| {
                    !l.trim().is_empty()
                        && l.chars().count() <= 80
                        && !l.chars().any(char::is_control)
                })?;
                (key == "profile" || fields.contains_key(key)).then_some(())?;
                out.insert(key.clone(), label.to_string());
            }
            labels.insert(tag.clone(), out);
        }
        let Json::Array(rules) = json.get("rules")? else {
            return None;
        };
        let rules = rules.iter().map(rule).collect::<Option<Vec<_>>>()?;
        Some(Profile {
            name,
            version,
            title: text(json, "title")?,
            untagged_warning,
            fields,
            enums,
            columns,
            rules,
            labels,
            released: false,
        })
    }
}

/// What is shown for a front matter key, in the language `lang`: the label of
/// the profile for that tag or for its language, else the key in plain words
/// (SPEC 14.4).
pub fn field_label(profile: Option<&Profile>, key: &str, lang: &str) -> String {
    let language = lang.split_once('-').map_or(lang, |(first, _)| first);
    let given = profile.and_then(|p| {
        [lang, language]
            .iter()
            .find_map(|tag| p.labels.get(*tag)?.get(key))
    });
    if let Some(label) = given {
        return label.clone();
    }
    let words = key.replace('-', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn when(json: &Json, key: &str) -> Option<When> {
    let when = members(json.get("when")?, &[key, "in"], &[])?;
    Some(When {
        name: text(when, key)?,
        values: texts(when.get("in")?)?,
    })
}

fn rule(json: &Json) -> Option<Rule> {
    let has = |name: &str| json.get(name).is_some();
    let only = |list: &[&str]| members(json, list, &[]);
    let t = |name: &str| text(json, name);
    Some(match text(json, "kind")?.as_str() {
        "required" if has("field") => {
            only(&["kind", "field"])?;
            Rule::RequiredField(t("field")?, None)
        }
        "required" if has("column") => {
            only(&["kind", "section", "column"])?;
            Rule::RequiredColumn(t("section")?, t("column")?, None)
        }
        "required" => {
            only(&["kind", "section"])?;
            Rule::RequiredSection(t("section")?)
        }
        "required-when" if has("field") => {
            only(&["kind", "field", "when"])?;
            Rule::RequiredField(t("field")?, Some(when(json, "field")?))
        }
        "required-when" => {
            only(&["kind", "section", "column", "when"])?;
            Rule::RequiredColumn(t("section")?, t("column")?, Some(when(json, "column")?))
        }
        "unique" => {
            only(&["kind", "section", "column"])?;
            Rule::Unique(t("section")?, t("column")?)
        }
        "min-count" if has("section") => {
            only(&["kind", "section", "min"])?;
            Rule::MinSection(t("section")?, integer(json, "min")?)
        }
        "min-count" if has("type") => {
            only(&["kind", "type", "min"])?;
            Rule::MinType(TypeName::from_name(&t("type")?)?, integer(json, "min")?)
        }
        "min-count" => {
            only(&["kind", "tags", "min"])?;
            Rule::MinTags(texts(json.get("tags")?)?, integer(json, "min")?)
        }
        "total-required" if has("column") => {
            only(&["kind", "section", "column"])?;
            Rule::TotalRequired(t("section")?, Some(t("column")?))
        }
        "total-required" => {
            only(&["kind", "section"])?;
            Rule::TotalRequired(t("section")?, None)
        }
        "product" => {
            only(&["kind", "section", "factors", "result"])?;
            let factors: [String; 2] = texts(json.get("factors")?)?.try_into().ok()?;
            Rule::Product(t("section")?, factors, t("result")?)
        }
        "total-equals" => {
            only(&["kind", "section", "column", "field"])?;
            Rule::TotalEquals(t("section")?, t("column")?, t("field")?)
        }
        _ => return None,
    })
}

/// One section with its key and the ordinary tables in it.
struct Part<'a> {
    at: Pos,
    tables: Vec<(Pos, &'a Table)>,
    /// Something other than headings is under the heading (SPEC 14.3).
    content: bool,
}

/// Whether a block is content, so that a section that holds it is not empty.
fn is_content(block: &BlockKind) -> bool {
    match block {
        BlockKind::Heading(_) => false,
        BlockKind::Code { text, .. } => !text.trim().is_empty(),
        BlockKind::Table(t) => !t.rows.is_empty(),
        _ => true,
    }
}

fn parts(blocks: &[Block]) -> HashMap<&str, Vec<Part<'_>>> {
    let mut out: HashMap<&str, Vec<Part>> = HashMap::new();
    // The open sections: level, key and place in its list.
    let mut open: Vec<(usize, &str, usize)> = Vec::new();
    let mut tagged = false;
    for block in blocks {
        if is_content(&block.kind) {
            for &(_, key, i) in &open {
                if let Some(part) = out.get_mut(key).and_then(|l| l.get_mut(i)) {
                    part.content = true;
                }
            }
        }
        match &block.kind {
            BlockKind::Heading(h) => {
                while open.last().is_some_and(|o| o.0 >= h.level) {
                    open.pop();
                }
                tagged = h.tag.is_some();
                let list = out.entry(h.key.as_str()).or_default();
                list.push(Part {
                    at: block.span.start,
                    tables: Vec::new(),
                    content: false,
                });
                open.push((h.level, h.key.as_str(), list.len() - 1));
            }
            BlockKind::Table(t) if !tagged => {
                // Headings go from level 2 to 6, so this is a few steps.
                for &(_, key, i) in &open {
                    if let Some(part) = out.get_mut(key).and_then(|l| l.get_mut(i)) {
                        part.tables.push((block.span.start, t));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn data_rows(table: &Table) -> impl Iterator<Item = &Row> {
    table.rows.iter().filter(|r| r.kind == RowKind::Data)
}

fn number_of(value: &Value) -> Option<(&Decimal, &str, TypeName)> {
    match value {
        Value::Money { currency, amount } => Some((amount, currency, TypeName::Money)),
        Value::Quantity { number, unit } => Some((number, unit, TypeName::Quantity)),
        Value::Number(d) => Some((d, "", TypeName::Number)),
        _ => None,
    }
}

fn product(table: &Table, at: Pos, names: (&[String; 2], &str), sink: &mut Sink) {
    let (factors, result) = names;
    let (Some(a), Some(b), Some(r)) = (
        table.column(&factors[0]),
        table.column(&factors[1]),
        table.column(result),
    ) else {
        return;
    };
    let ty = |i: usize| table.columns[i].ty.as_ref().map_or("", |t| t.name.as_str());
    let other = if ty(a) == "count" { b } else { a };
    let counted = ty(a) == "count" || ty(b) == "count";
    let numeric = matches!(ty(other), "count" | "number" | "money" | "quantity");
    let single = [a, b, r].iter().all(|&i| !table.columns[i].list);
    if !counted || !numeric || ty(r) != ty(other) || !single {
        sink.add(2010, at, "These columns cannot be multiplied");
        return;
    }
    let kind = TypeName::from_name(ty(other)).unwrap_or(TypeName::Number);
    for row in data_rows(table) {
        let get = |i: usize| row.cells[i].value().and_then(number_of);
        let (Some(x), Some(y), Some(z)) = (get(a), get(b), get(r)) else {
            continue;
        };
        let unit = if ty(a) == "count" { y.1 } else { x.1 };
        let wanted = x.0.mul(y.0);
        if &wanted != z.0 || unit != z.1 {
            sink.add(
                2010,
                row.cells[r].span.start,
                format!("The product is {}", value::spell(kind, unit, &wanted)),
            );
        }
    }
}

/// A column that a rule needs added up must have `sum`, and a value in the
/// total row. False if it has no `sum`. A table without the column is fine here.
fn summed(table: &Table, key: &str, code: u16, sink: &mut Sink) -> bool {
    let Some(n) = table.column(key) else {
        return true;
    };
    let column = &table.columns[n];
    if !column.sum {
        let at = column.ty.as_ref().map_or(column.span.start, |t| t.pos);
        let detail = format!("The column `{key}` must be added up. Add `sum` to its header");
        sink.add(code, at, detail);
        return false;
    }
    for row in table.rows.iter().filter(|r| r.kind == RowKind::Total) {
        if row.cells[n].is_blank() {
            let detail = format!("The total of `{key}` is blank");
            sink.add(code, row.cells[n].span.start, detail);
        }
    }
    true
}

/// The front matter and section rules of a profile (T20xx).
pub(crate) fn check(
    profile: &Profile,
    front: &Front,
    blocks: &[Block],
    facts: &Facts,
    sink: &mut Sink,
) {
    let name_at = front.field("profile").map_or(pos(1, 1), |f| {
        pos(f.span.start.line, f.span.end.column - f.raw.chars().count())
    });
    let close = pos(front.close, 1);
    let core = ["format", "profile", "title", "lang", "theme"];
    for field in &front.fields {
        if !core.contains(&field.key.as_str()) && !profile.fields.contains_key(&field.key) {
            sink.add(
                2012,
                field.span.start,
                format!("`{}` is not known", field.key),
            );
        }
    }
    let parts = parts(blocks);
    let empty = Vec::new();
    let part = |key: &str| parts.get(key).unwrap_or(&empty);

    for (section, columns) in &profile.columns {
        for p in part(section) {
            for (_, table) in &p.tables {
                for c in &table.columns {
                    let Some(((name, argument), list)) = columns.get(&c.key) else {
                        continue;
                    };
                    let same = c.ty.as_ref().is_some_and(|t| {
                        &t.name == name && &t.argument == argument && c.list == *list
                    });
                    if !same {
                        let at = c.ty.as_ref().map_or(c.span.start, |t| t.pos);
                        sink.add(2011, at, format!("The column `{}` must be {name}", c.key));
                    }
                }
            }
        }
    }

    for rule in &profile.rules {
        match rule {
            Rule::RequiredField(field, condition) => {
                let holds = condition.as_ref().is_none_or(|w| {
                    front
                        .field(&w.name)
                        .is_some_and(|f| w.values.contains(&f.raw))
                });
                if holds && front.field(field).is_none() {
                    sink.add(2003, close, format!("`{field}` is needed"));
                }
            }
            Rule::RequiredSection(section) => {
                if part(section).is_empty() {
                    sink.add(2004, name_at, format!("The section `{section}` is needed"));
                }
                for p in part(section).iter().filter(|p| !p.content) {
                    let detail = format!(
                        "The section `{section}` is needed and has nothing under its heading. Write its content there"
                    );
                    sink.add(2014, p.at, detail);
                }
            }
            Rule::RequiredColumn(section, column, condition) => {
                for p in part(section) {
                    if p.tables.is_empty() && condition.is_none() {
                        sink.add(2005, p.at, format!("`{section}` needs a table"));
                    }
                    for (at, table) in &p.tables {
                        required_column(*at, table, column, condition.as_ref(), sink);
                    }
                }
            }
            Rule::Unique(section, column) => {
                for p in part(section) {
                    let mut seen = HashSet::new();
                    for (_, table) in &p.tables {
                        let Some(n) = table.column(column) else {
                            continue;
                        };
                        for row in data_rows(table) {
                            let cell = &row.cells[n];
                            if !cell.is_blank() && !seen.insert(cell.plain_text()) {
                                sink.add(2007, cell.span.start, "This value is there twice");
                            }
                        }
                    }
                }
            }
            Rule::MinSection(section, min) => {
                for p in part(section) {
                    let rows: usize = p.tables.iter().map(|t| data_rows(t.1).count()).sum();
                    if rows < *min {
                        sink.add(2008, p.at, format!("`{section}` needs {min} rows"));
                    }
                }
            }
            Rule::MinType(ty, min) => {
                if facts.values.get(ty).copied().unwrap_or(0) < *min {
                    sink.add(
                        2008,
                        name_at,
                        format!("{min} values of type {} are needed", ty.name()),
                    );
                }
            }
            Rule::MinTags(tags, min) => {
                let found = blocks
                    .iter()
                    .filter(|b| match &b.kind {
                        BlockKind::Heading(h) => h.tag.as_ref().is_some_and(|t| tags.contains(t)),
                        _ => false,
                    })
                    .count();
                if found < *min {
                    sink.add(
                        2008,
                        name_at,
                        format!("{min} headings tagged {} are needed", tags.join(" or ")),
                    );
                }
            }
            Rule::TotalRequired(section, column) => {
                // The results of a product in this section are what to add up.
                let results = profile.rules.iter().filter_map(|r| match r {
                    Rule::Product(s, _, result) if s == section => Some(result),
                    _ => None,
                });
                for p in part(section) {
                    for (at, table) in &p.tables {
                        if !table.rows.iter().any(|r| r.kind == RowKind::Total) {
                            sink.add(2009, *at, "This table needs a total row");
                            continue;
                        }
                        for key in column.iter().chain(results.clone()) {
                            summed(table, key, 2009, sink);
                        }
                    }
                }
            }
            Rule::Product(section, factors, result) => {
                for p in part(section) {
                    for (at, table) in &p.tables {
                        product(table, *at, (factors, result), sink);
                    }
                }
            }
            Rule::TotalEquals(section, column, field) => {
                let Some(wanted) = front.field(field).and_then(|f| f.value.as_ref()) else {
                    continue;
                };
                for p in part(section) {
                    for (_, table) in &p.tables {
                        let Some(n) = table.column(column) else {
                            continue;
                        };
                        if !summed(table, column, 2013, sink) {
                            continue;
                        }
                        for row in table.rows.iter().filter(|r| r.kind == RowKind::Total) {
                            let cell = &row.cells[n];
                            if cell.value().is_some_and(|v| v != wanted) {
                                sink.add(
                                    2013,
                                    cell.span.start,
                                    format!("The total is not the same as `{field}`"),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

fn required_column(at: Pos, table: &Table, column: &str, when: Option<&When>, sink: &mut Sink) {
    let found = table.column(column);
    let other = when.and_then(|w| table.column(&w.name));
    let mut missing = false;
    for row in data_rows(table) {
        let holds = match when {
            None => true,
            Some(w) => other.is_some_and(|o| w.values.contains(&row.cells[o].plain_text())),
        };
        if !holds {
            continue;
        }
        match found {
            Some(n) => {
                if row.cells[n].is_blank() {
                    sink.add(
                        2006,
                        row.cells[n].span.start,
                        format!("`{column}` is needed"),
                    );
                }
            }
            None => missing = true,
        }
    }
    if found.is_none() && (when.is_none() || missing) {
        sink.add(2005, at, format!("The column `{column}` is needed"));
    }
}
