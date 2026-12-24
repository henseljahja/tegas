//! Models (section 13): records, enums, operations, services and the API.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::check::{check_value, EnumList, Enums};
use crate::decimal::Decimal;
use crate::diag::{pos, Pos, Sink};
use crate::inline::split_type;
use crate::json::Json;
use crate::pattern::{self, Matcher};
use crate::section::Section;
use crate::value::{self, TypeName, Value};

/// The whole model of a document. Positions are kept for the baseline check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub api: Option<Api>,
    pub enums: Vec<EnumDef>,
    pub records: Vec<Record>,
    pub operations: Vec<Operation>,
    pub services: Vec<Service>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Api {
    pub version: Option<String>,
    pub server: Option<String>,
    pub package: Option<String>,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reserved {
    pub numbers: Vec<(i64, i64)>,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnumDef {
    pub name: String,
    pub values: Vec<EnumValue>,
    pub reserved: Reserved,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnumValue {
    pub value: String,
    pub number: Option<i64>,
    pub note: Option<String>,
    pub pos: Pos,
    pub number_pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub fields: Vec<Field>,
    pub reserved: Reserved,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeRef {
    pub name: String,
    pub argument: Option<String>,
    pub list: bool,
    pub map: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub min: Option<String>,
    pub max: Option<String>,
    pub currency: Vec<String>,
    pub min_length: Option<String>,
    pub max_length: Option<String>,
    pub min_items: Option<String>,
    pub max_items: Option<String>,
    pub pattern: Option<String>,
    /// The type of the field, which reads `min` and `max`.
    ty: Option<TypeName>,
}

/// A count in a limit, as a size.
pub(crate) fn size_of(text: &str) -> usize {
    text.parse().unwrap_or(usize::MAX)
}

/// The number of a value and its currency or unit, to compare with limits.
fn amount(value: &Value) -> Option<(&Decimal, &str)> {
    match value {
        Value::Number(d) => Some((d, "")),
        Value::Money { currency, amount } => Some((amount, currency)),
        Value::Quantity { number, unit } => Some((number, unit)),
        Value::Size { bytes } => Some((bytes, "")),
        Value::Duration { nanoseconds } => Some((nanoseconds, "")),
        _ => None,
    }
}

/// `min` and `max` of a percent are numbers without `%`.
fn limit_value(ty: TypeName, text: &str) -> Option<Value> {
    let ty = if ty == TypeName::Percent {
        TypeName::Number
    } else {
        ty
    };
    value::check(ty, text, None)
}

impl Limits {
    /// Whether one value is inside the limits. Item counts are not checked here.
    /// A `pattern` that cannot be checked does not put a value outside.
    pub fn allows(&self, value: &Value) -> bool {
        self.check(value, &mut Matcher::default()) != Some(false)
    }

    /// Like `allows`, with the patterns of one document. `None` if the value
    /// is inside all other limits but its pattern was not checked.
    pub(crate) fn check(&self, value: &Value, patterns: &mut Matcher) -> Option<bool> {
        let Some(ty) = self.ty else {
            return Some(true);
        };
        if let Value::Text(text) = value {
            let n = text.chars().count();
            if ty == TypeName::Text {
                let fits = self.min_length.as_ref().is_none_or(|m| n >= size_of(m))
                    && self.max_length.as_ref().is_none_or(|m| n <= size_of(m));
                return match &self.pattern {
                    Some(p) if fits => patterns.matches(p, text),
                    _ => Some(fits),
                };
            }
        }
        let Some((number, unit)) = amount(value) else {
            return Some(true);
        };
        if ty == TypeName::Money
            && !self.currency.is_empty()
            && !self.currency.iter().any(|c| c == unit)
        {
            return Some(false);
        }
        let inside = |limit: &Option<String>, low: bool| {
            let Some(limit) = limit.as_ref().and_then(|l| limit_value(ty, l)) else {
                return true;
            };
            amount(&limit)
                .is_none_or(|(n, u)| u == unit && if low { number >= n } else { number <= n })
        };
        Some(inside(&self.min, true) && inside(&self.max, false))
    }

    fn is_empty(&self) -> bool {
        let Limits {
            min,
            max,
            currency,
            min_length,
            max_length,
            min_items,
            max_items,
            pattern,
            ty: _,
        } = self;
        currency.is_empty()
            && [
                min, max, min_length, max_length, min_items, max_items, pattern,
            ]
            .iter()
            .all(|l| l.is_none())
    }

    /// `limit *("; " limit)` in the order of the table (T1903).
    fn parse(text: &str, ty: &TypeRef) -> Option<Limits> {
        const ORDER: [&str; 8] = [
            "min",
            "max",
            "currency",
            "min-length",
            "max-length",
            "min-items",
            "max-items",
            "pattern",
        ];
        // A record has no type name here. It can only limit its items.
        let base = TypeName::from_name(&ty.name);
        let mut limits = Limits {
            ty: base,
            ..Limits::default()
        };
        let mut rest = text;
        let mut next = 0;
        loop {
            let (word, after) = rest.split_once(' ')?;
            let place = next + ORDER.get(next..)?.iter().position(|w| *w == word)?;
            next = place + 1;
            let (argument, more) = match after.split_once("; ") {
                Some((a, m)) if word != "pattern" => (a, Some(m)),
                _ => (after, None),
            };
            use TypeName::*;
            let numeric = base.filter(|b| {
                matches!(
                    b,
                    Count | Number | Percent | Money | Quantity | Size | Duration
                )
            });
            let fits = match word {
                "min" | "max" => numeric.is_some_and(|b| limit_value(b, argument).is_some()),
                "currency" => {
                    base == Some(Money)
                        && argument
                            .split(' ')
                            .all(|c| value::currency_digits(c).is_some())
                }
                "pattern" => {
                    base == Some(Text)
                        && value::is_regex(argument)
                        && pattern::size(argument) <= pattern::MAX_SIZE
                }
                _ => {
                    let applies = if word.ends_with("length") {
                        base == Some(Text)
                    } else {
                        ty.list || ty.map
                    };
                    applies && value::is_int(argument) && argument.len() <= 18
                }
            };
            if !fits {
                return None;
            }
            let value = Some(argument.to_string());
            match word {
                "min" => limits.min = value,
                "max" => limits.max = value,
                "currency" => limits.currency = argument.split(' ').map(String::from).collect(),
                "min-length" => limits.min_length = value,
                "max-length" => limits.max_length = value,
                "min-items" => limits.min_items = value,
                "max-items" => limits.max_items = value,
                _ => limits.pattern = value,
            }
            match more {
                Some(more) => rest = more,
                None => break,
            }
        }
        let ordered = |low: &Option<String>, high: &Option<String>| match (low, high) {
            (Some(l), Some(h)) => size_of(l) <= size_of(h),
            _ => true,
        };
        if !ordered(&limits.min_length, &limits.max_length)
            || !ordered(&limits.min_items, &limits.max_items)
        {
            return None;
        }
        // `min`, `max` and `currency` agree on the currency and the unit.
        let read = |l: &Option<String>| l.as_ref().and_then(|l| limit_value(base?, l));
        let (min, max) = (read(&limits.min), read(&limits.max));
        let low = min.as_ref().and_then(amount);
        let high = max.as_ref().and_then(amount);
        if let (Some((l, lu)), Some((h, hu))) = (low, high) {
            if lu != hu || l > h {
                return None;
            }
        }
        if !limits.currency.is_empty() {
            let outside = |v: Option<(&Decimal, &str)>| {
                v.is_some_and(|v| !limits.currency.iter().any(|c| c == v.1))
            };
            if outside(low) || outside(high) {
                return None;
            }
        }
        Some(limits)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: TypeRef,
    pub number: Option<i64>,
    pub presence: String,
    pub limits: Limits,
    pub default: Option<String>,
    pub oneof: Option<String>,
    pub wire: Option<String>,
    pub note: Option<String>,
    pub pos: Pos,
    pub number_pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub location: String,
    pub ty: TypeRef,
    pub presence: String,
    pub limits: Limits,
    pub default: Option<String>,
    pub note: Option<String>,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub media_type: String,
    pub ty: TypeRef,
    pub presence: String,
    pub note: Option<String>,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub media_type: Option<String>,
    pub ty: Option<TypeRef>,
    pub note: Option<String>,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub code: String,
    pub ty: Option<TypeRef>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Operation {
    pub name: String,
    pub method: String,
    pub path: String,
    pub summary: Option<String>,
    pub auth: Option<String>,
    pub deprecated: Option<bool>,
    pub parameters: Vec<Parameter>,
    pub request: Vec<Request>,
    pub responses: Vec<Response>,
    pub errors: Vec<ApiError>,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// `None` for `empty`.
    pub record: Option<String>,
    pub stream: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Method {
    pub name: String,
    pub request: Message,
    pub response: Message,
    pub note: Option<String>,
    pub pos: Pos,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub methods: Vec<Method>,
    pub pos: Pos,
}

/// One row of a model table, by column key.
struct Row<'a> {
    keys: &'a HashMap<&'a str, usize>,
    cells: &'a [Cell],
}

impl Row<'_> {
    fn cell(&self, key: &str) -> Option<&Cell> {
        self.keys.get(key).map(|&i| &self.cells[i])
    }

    fn text(&self, key: &str) -> Option<String> {
        self.cell(key)
            .filter(|c| !c.is_blank())
            .map(Cell::plain_text)
    }

    fn at(&self, key: &str) -> Pos {
        self.cell(key)
            .or_else(|| self.cells.first())
            .map_or_else(Pos::default, |c| c.span.start)
    }

    /// The text of a cell that may not be blank.
    fn need(&self, key: &str, sink: &mut Sink) -> Option<String> {
        let text = self.text(key);
        if text.is_none() {
            sink.add(1607, self.at(key), "This cell needs a value");
        }
        text
    }

    /// Checks a cell against a list of words or a shape.
    fn word(&self, key: &str, fits: impl Fn(&str) -> bool, sink: &mut Sink) -> Option<String> {
        let text = self.need(key, sink)?;
        if fits(&text) {
            Some(text)
        } else {
            sink.add(
                1502,
                self.at(key),
                format!("`{text}` is not a right `{key}`"),
            );
            None
        }
    }

    fn note(&self) -> Option<String> {
        self.text("note").filter(|n| !n.is_empty())
    }
}

/// The names that a type in a model can use.
struct Names<'a> {
    records: HashSet<String>,
    enums: HashMap<String, EnumList>,
    patterns: RefCell<&'a mut Matcher>,
    /// The profile is not known, so a list may be in it.
    unknown_profile: bool,
}

impl Names<'_> {
    /// `type [":" argument] [" list" / " map"]`
    fn type_cell(
        &self,
        row: &Row,
        key: &str,
        containers: bool,
        sink: &mut Sink,
    ) -> Option<TypeRef> {
        let text = row.need(key, sink)?;
        let at = row.at(key);
        let (first, rest) = match text.split_once(' ') {
            Some((a, b)) => (a, Some(b)),
            None => (text.as_str(), None),
        };
        let Some((name, argument)) = split_type(first, false) else {
            sink.add(
                1501,
                at,
                format!("`{text}` does not have the shape of a type"),
            );
            return None;
        };
        let known = TypeName::from_name(name);
        if known.is_none() && name != "record" {
            sink.add(1501, at, format!("`{name}` is not a type"));
            return None;
        }
        let misused = known.is_some_and(|t| t.is_data_only() || t.is_document_only())
            || rest.is_some_and(|r| !containers || (r != "list" && r != "map"));
        let named = matches!(name, "enum" | "record");
        if misused || named != argument.is_some() {
            sink.add(1503, at, format!("`{text}` uses a type in a wrong way"));
            return None;
        }
        if let Some(a) = argument {
            let exists = if name == "record" {
                self.records.contains(a)
            } else {
                self.enums.contains_key(a)
            };
            let may_be_in_profile = name == "enum" && self.unknown_profile;
            if !(exists || may_be_in_profile) {
                sink.add(1501, at, format!("There is no {name} `{a}`"));
                return None;
            }
        }
        Some(TypeRef {
            name: name.to_string(),
            argument: argument.map(String::from),
            list: rest == Some("list"),
            map: rest == Some("map"),
        })
    }

    /// The `limits` and `default` cells of a field or parameter.
    fn limits(
        &self,
        row: &Row,
        ty: Option<&TypeRef>,
        presence: Option<&str>,
        table: Pos,
        sink: &mut Sink,
    ) -> (Limits, Option<String>) {
        let mut limits = Limits::default();
        if let (Some(text), Some(ty)) = (row.text("limits"), ty) {
            match Limits::parse(&text, ty) {
                Some(found) => limits = found,
                None => sink.add(
                    1903,
                    row.at("limits"),
                    format!("`{text}` is not right here"),
                ),
            }
        }
        let default = row.text("default");
        if let (Some(text), Some(ty)) = (&default, ty) {
            let simple = !ty.list && !ty.map && ty.name != "record";
            if !simple || presence.is_some_and(|p| !p.starts_with("optional")) {
                sink.add(1901, table, "Only an optional single value has a default");
            } else {
                let list = ty.argument.as_ref().and_then(|a| self.enums.get(a));
                let wanted = TypeName::from_name(&ty.name);
                match wanted.and_then(|t| check_value(t, text, list)) {
                    None => {
                        let values = list.map(|l| l.values.as_slice());
                        let hint = wanted.map(|t| value::hint(t, text, values));
                        let detail = format!(
                            "The default does not fit the type. {}",
                            hint.unwrap_or_default()
                        );
                        sink.add(1502, row.at("default"), detail);
                    }
                    Some(value) => match limits.check(&value, &mut self.patterns.borrow_mut()) {
                        Some(true) => {}
                        Some(false) => {
                            sink.add(1903, row.at("default"), "The default is outside the limits");
                        }
                        None => self
                            .patterns
                            .borrow_mut()
                            .over_limit(row.at("default"), sink),
                    },
                }
            }
        }
        (limits, default)
    }
}

/// The one table of a model section, with its columns.
fn table_of<'a>(
    s: &Section<'a>,
    sink: &mut Sink,
) -> Option<(&'a Table, HashMap<&'a str, usize>, Pos)> {
    let mut found = None;
    for block in s.body {
        match &block.kind {
            BlockKind::Paragraph(_) | BlockKind::List { ordered: false, .. } => {}
            BlockKind::Table(t) if found.is_none() => found = Some((t, block.span.start)),
            _ => sink.add(1901, block.span.start, "This block does not belong here"),
        }
    }
    if found.is_none() {
        sink.add(1901, s.block.span.start, "The table is missing");
    }
    let (table, at) = found?;
    let keys = table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| (c.key.as_str(), i))
        .collect();
    Some((table, keys, at))
}

/// The columns, in order. A name that ends in `?` may be left out.
fn columns<'a>(
    s: &Section<'a>,
    wanted: &[&str],
    sink: &mut Sink,
) -> Option<(&'a Table, HashMap<&'a str, usize>, Pos)> {
    let (table, keys, at) = table_of(s, sink)?;
    let mut next = table.columns.iter().peekable();
    let mut right = table.columns.iter().all(|c| c.ty.is_none());
    for name in wanted {
        let (name, optional) = match name.strip_suffix('?') {
            Some(n) => (n, true),
            None => (*name, false),
        };
        if next.peek().is_some_and(|c| c.key == name) {
            next.next();
        } else if !optional {
            right = false;
        }
    }
    if !right || next.next().is_some() {
        sink.add(1901, at, "The table has a missing or unknown column");
        return None;
    }
    Some((table, keys, at))
}

fn rows<'a>(table: &'a Table, keys: &'a HashMap<&'a str, usize>) -> impl Iterator<Item = Row<'a>> {
    table.rows.iter().map(|r| Row {
        keys,
        cells: &r.cells,
    })
}

/// A `Key` and `Value` table. Gives the value cell of each key.
fn key_values(
    s: &Section,
    wanted: &[&str],
    in_order: bool,
    sink: &mut Sink,
) -> Option<HashMap<String, (String, Pos)>> {
    let (table, keys, at) = columns(s, &["key", "value"], sink)?;
    let mut out = HashMap::new();
    let mut last = 0;
    let mut right = true;
    for row in rows(table, &keys) {
        let key = row.text("key").unwrap_or_default();
        let place = wanted.iter().position(|w| w.trim_end_matches('?') == key);
        match place {
            Some(p) if !out.contains_key(&key) && (!in_order || p >= last) => {
                last = p;
                let value = row.need("value", sink).unwrap_or_default();
                out.insert(key, (value, row.at("value")));
            }
            _ => right = false,
        }
    }
    let missing = wanted
        .iter()
        .any(|w| !w.ends_with('?') && !out.contains_key(*w));
    if !right || missing {
        sink.add(1901, at, "The table has a missing or unknown key");
        return None;
    }
    Some(out)
}

fn name_of(s: &Section, sink: &mut Sink) -> String {
    let name = plain_text(&s.heading.content);
    if !value::is_name(&name) {
        let at = s.block.span.start;
        sink.add(1502, at, format!("`{name}` is not a name"));
    }
    name
}

fn repeated(sink: &mut Sink, seen: &mut HashSet<String>, name: &str, at: Pos) {
    if !seen.insert(name.to_string()) {
        sink.add(1904, at, format!("`{name}` is there twice"));
    }
}

fn number(row: &Row, table_has: bool, low: i64, high: i64, sink: &mut Sink) -> Option<i64> {
    if !table_has {
        return None;
    }
    let text = row.need("number", sink)?;
    let at = row.at("number");
    if value::check(TypeName::Count, &text, None).is_none() {
        sink.add(1502, at, format!("`{text}` is not a whole number"));
        return None;
    }
    match text.parse::<i64>() {
        Ok(n) if n >= low && n <= high => Some(n),
        _ => {
            sink.add(1902, at, format!("The number {text} is out of range"));
            None
        }
    }
}

const FIELD_HIGH: i64 = 536_870_911;

fn in_field_range(n: i64) -> bool {
    (1..=FIELD_HIGH).contains(&n) && !(19000..=19999).contains(&n)
}

/// The `{reserved}` sections under a record or enum.
fn reserved(s: &Section, low: i64, high: i64, out: &mut Reserved, sink: &mut Sink) {
    let Some((table, keys, _)) = columns(s, &["number", "name", "note?"], sink) else {
        return;
    };
    for row in rows(table, &keys) {
        let (number, name) = (row.text("number"), row.text("name"));
        if number.is_none() && name.is_none() {
            sink.add(1901, row.at("number"), "A number or a name is needed");
        }
        if let Some(name) = name {
            if value::is_name(&name) || value::is_enum_value(&name) {
                out.names.push(name);
            } else {
                sink.add(1502, row.at("name"), "This is not a name");
            }
        }
        let Some(text) = number else {
            continue;
        };
        let at = row.at("number");
        let one = |t: &str| {
            value::check(TypeName::Count, t, None)?;
            t.parse::<i64>().ok()
        };
        let range = match text.split_once(" to ") {
            Some((a, "max")) => one(a).map(|a| (a, high)),
            Some((a, b)) => one(a).zip(one(b)).filter(|(a, b)| b > a),
            None => one(&text).map(|a| (a, a)),
        };
        match range {
            None => sink.add(1502, at, format!("`{text}` is not a number or a range")),
            Some((a, b)) if a < low || b > high => {
                sink.add(1902, at, format!("`{text}` is out of range"))
            }
            Some(range) => out.numbers.push(range),
        }
    }
}

pub(crate) struct Ranges {
    starts: Vec<(i64, i64)>,
}

impl Ranges {
    /// Sorted and joined, so that a lookup is quick.
    pub(crate) fn new(numbers: impl Iterator<Item = (i64, i64)>) -> Ranges {
        let mut all: Vec<(i64, i64)> = numbers.collect();
        all.sort_unstable();
        let mut starts: Vec<(i64, i64)> = Vec::new();
        for (a, b) in all {
            match starts.last_mut() {
                Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
                _ => starts.push((a, b)),
            }
        }
        Ranges { starts }
    }

    pub(crate) fn holds(&self, a: i64, b: i64) -> bool {
        let i = self.starts.partition_point(|r| r.0 <= a);
        i > 0 && self.starts[i - 1].1 >= b
    }
}

/// Numbers that are used twice or reserved, and names that are reserved.
fn numbers_in_use<'a>(
    items: impl Iterator<Item = (&'a str, Option<i64>, Pos, Pos)>,
    reserved: &Reserved,
    sink: &mut Sink,
) {
    let ranges = Ranges::new(reserved.numbers.iter().copied());
    let names: HashSet<&str> = reserved.names.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    for (name, number, at, number_at) in items {
        if let Some(n) = number {
            if !seen.insert(n) {
                sink.add(1902, number_at, format!("The number {n} is used twice"));
            } else if ranges.holds(n, n) {
                sink.add(1902, number_at, format!("The number {n} is reserved"));
            }
        }
        if names.contains(name) {
            sink.add(1902, at, format!("The name `{name}` is reserved"));
        }
    }
}

const WIRES: [&str; 15] = [
    "double", "float", "int32", "int64", "uint32", "uint64", "sint32", "sint64", "fixed32",
    "fixed64", "sfixed32", "sfixed64", "bool", "string", "bytes",
];

/// Which `wire` fits which type (TARGETS 10.1).
fn wire_fits(wire: &str, ty: &str) -> bool {
    let integer = WIRES[2..12].contains(&wire);
    match ty {
        "count" | "port" => integer,
        "number" => matches!(wire, "double" | "float" | "string"),
        "bool" => wire == "bool",
        "text" => matches!(wire, "string" | "bytes"),
        "enum" | "record" => false,
        _ => wire == "string",
    }
}

fn enum_def(s: &Section, sink: &mut Sink) -> EnumDef {
    let mut out = EnumDef {
        name: name_of(s, sink),
        pos: s.block.span.start,
        ..EnumDef::default()
    };
    let Some((table, keys, _)) = columns(s, &["value", "number?", "note?"], sink) else {
        return out;
    };
    let numbered = keys.contains_key("number");
    let mut seen = HashSet::new();
    for row in rows(table, &keys) {
        let value = row.word("value", value::is_enum_value, sink);
        let number = number(&row, numbered, i32::MIN.into(), i32::MAX.into(), sink);
        if out.values.is_empty() && number.is_some_and(|n| n != 0) {
            sink.add(1902, row.at("number"), "The first value has the number 0");
        }
        let Some(value) = value else {
            continue;
        };
        repeated(sink, &mut seen, &value, row.at("value"));
        out.values.push(EnumValue {
            value,
            number,
            note: row.note(),
            pos: row.at("value"),
            number_pos: row.at("number"),
        });
    }
    out
}

fn record(s: &Section, names: &Names, sink: &mut Sink) -> Record {
    let mut out = Record {
        name: name_of(s, sink),
        pos: s.block.span.start,
        ..Record::default()
    };
    let wanted = [
        "field", "type", "number?", "presence", "limits?", "default?", "oneof?", "wire?", "note?",
    ];
    let Some((table, keys, at)) = columns(s, &wanted, sink) else {
        return out;
    };
    let numbered = keys.contains_key("number");
    let mut seen = HashSet::new();
    let mut groups: HashMap<String, Vec<(bool, Pos)>> = HashMap::new();
    for row in rows(table, &keys) {
        let name = row.word("field", value::is_name, sink);
        let ty = names.type_cell(&row, "type", true, sink);
        let number = number(&row, numbered, 1, FIELD_HIGH, sink).filter(|&n| {
            let fits = in_field_range(n);
            if !fits {
                sink.add(
                    1902,
                    row.at("number"),
                    "The numbers 19000 to 19999 are taken",
                );
            }
            fits
        });
        let presences = ["required", "optional", "nullable", "optional nullable"];
        let presence = row.word("presence", |p| presences.contains(&p), sink);
        let (limits, default) = names.limits(&row, ty.as_ref(), presence.as_deref(), at, sink);
        let oneof = row.text("oneof");
        if let Some(group) = &oneof {
            let fits = presence
                .as_deref()
                .is_some_and(|p| p.starts_with("optional"))
                && ty.as_ref().is_some_and(|t| !t.list && !t.map);
            groups
                .entry(group.clone())
                .or_default()
                .push((fits, row.at("oneof")));
        }
        let wire = row.text("wire");
        if let (Some(w), Some(ty)) = (&wire, &ty) {
            if !wire_fits(w, &ty.name) {
                sink.add(
                    1502,
                    row.at("wire"),
                    format!("`{w}` does not fit `{}`", ty.name),
                );
            }
        }
        let Some(name) = name else {
            continue;
        };
        repeated(sink, &mut seen, &name, row.at("field"));
        out.fields.push(Field {
            name,
            ty: ty.unwrap_or_default(),
            number,
            presence: presence.unwrap_or_default(),
            limits,
            default,
            oneof,
            wire,
            note: row.note(),
            pos: row.at("field"),
            number_pos: row.at("number"),
        });
    }
    for members in groups.values() {
        let alone = members.len() < 2;
        for &(fits, at) in members {
            if alone || !fits {
                sink.add(1906, at, "This oneof group is not right");
            }
        }
    }
    out
}

fn parameters(s: &Section, names: &Names, sink: &mut Sink) -> Vec<Parameter> {
    let wanted = [
        "name", "in", "type", "presence", "limits?", "default?", "note?",
    ];
    let Some((table, keys, at)) = columns(s, &wanted, sink) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows(table, &keys) {
        let name = row.word(
            "name",
            |n| {
                n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            },
            sink,
        );
        let places = ["path", "query", "header", "cookie"];
        let location = row.word("in", |p| places.contains(&p), sink);
        let ty = names.type_cell(&row, "type", true, sink);
        let presence = row.word("presence", |p| p == "required" || p == "optional", sink);
        let (limits, default) = names.limits(&row, ty.as_ref(), presence.as_deref(), at, sink);
        let (Some(name), Some(location)) = (name, location) else {
            continue;
        };
        let compared = if location == "header" {
            name.to_ascii_lowercase()
        } else {
            name.clone()
        };
        if !seen.insert((location.clone(), compared)) {
            sink.add(1904, row.at("name"), format!("`{name}` is there twice"));
        }
        out.push(Parameter {
            name,
            location,
            ty: ty.unwrap_or_default(),
            presence: presence.unwrap_or_default(),
            limits,
            default,
            note: row.note(),
            pos: row.at("name"),
        });
    }
    out
}

fn media_type(text: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+-".contains(&b))
    };
    text.split_once('/')
        .is_some_and(|(a, b)| part(a) && part(b))
}

fn status(row: &Row, low: u16, sink: &mut Sink) -> Option<u16> {
    let fits = |t: &str| value::is_int(t) && t.parse::<u16>().is_ok_and(|n| n >= low && n <= 599);
    row.word("status", fits, sink)?.parse().ok()
}

fn request(s: &Section, names: &Names, sink: &mut Sink) -> Vec<Request> {
    let wanted = ["media-type", "type", "presence", "note?"];
    let Some((table, keys, _)) = columns(s, &wanted, sink) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows(table, &keys) {
        let media = row.word("media-type", media_type, sink);
        let ty = names.type_cell(&row, "type", true, sink);
        let presence = row.word("presence", |p| p == "required" || p == "optional", sink);
        let Some(media) = media else {
            continue;
        };
        repeated(sink, &mut seen, &media, row.at("media-type"));
        out.push(Request {
            media_type: media,
            ty: ty.unwrap_or_default(),
            presence: presence.unwrap_or_default(),
            note: row.note(),
            pos: row.at("media-type"),
        });
    }
    out
}

fn responses(s: &Section, names: &Names, sink: &mut Sink) -> Vec<Response> {
    let wanted = ["status", "media-type", "type", "note?"];
    let Some((table, keys, at)) = columns(s, &wanted, sink) else {
        return Vec::new();
    };
    // The media types of each status; `None` is a row without one.
    let mut seen: HashMap<u16, HashSet<Option<String>>> = HashMap::new();
    let mut out = Vec::new();
    for row in rows(table, &keys) {
        let code = status(&row, 100, sink);
        let (media, typed) = (row.text("media-type"), row.text("type"));
        if media.is_some() != typed.is_some() {
            sink.add(1901, at, "A media type and a type go together");
        }
        let media = media.map(|_| row.word("media-type", media_type, sink).unwrap_or_default());
        let ty = typed.and_then(|_| names.type_cell(&row, "type", true, sink));
        let Some(code) = code else {
            continue;
        };
        let kinds = seen.entry(code).or_default();
        let clash = kinds.contains(&media)
            || kinds.contains(&None)
            || (media.is_none() && !kinds.is_empty());
        if clash {
            sink.add(
                1904,
                row.at("status"),
                format!("The status {code} is repeated"),
            );
        }
        kinds.insert(media.clone());
        out.push(Response {
            status: code,
            media_type: media,
            ty,
            note: row.note(),
            pos: row.at("status"),
        });
    }
    out
}

fn errors(s: &Section, names: &Names, answered: &HashSet<u16>, sink: &mut Sink) -> Vec<ApiError> {
    let wanted = ["status", "code", "type", "note?"];
    let Some((table, keys, _)) = columns(s, &wanted, sink) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows(table, &keys) {
        let found = status(&row, 400, sink);
        let id = |c: &str| value::check(TypeName::Id, c, None).is_some();
        let code = row.word("code", id, sink);
        let ty = row
            .text("type")
            .and_then(|_| names.type_cell(&row, "type", true, sink));
        let (Some(found), Some(code)) = (found, code) else {
            continue;
        };
        repeated(sink, &mut seen, &code, row.at("code"));
        if answered.contains(&found) {
            sink.add(
                1904,
                row.at("status"),
                format!("The status {found} is in the responses"),
            );
        }
        out.push(ApiError {
            status: found,
            code,
            ty,
            note: row.note(),
        });
    }
    out
}

fn operation(
    sections: &[Section],
    i: usize,
    children: &[usize],
    names: &Names,
    paths: &mut HashMap<String, (String, HashSet<String>)>,
    sink: &mut Sink,
) -> Operation {
    let s = &sections[i];
    let mut out = Operation {
        name: name_of(s, sink),
        pos: s.block.span.start,
        ..Operation::default()
    };
    let wanted = ["method", "path", "summary?", "auth?", "deprecated?"];
    let mut path_at = None;
    if let Some(mut values) = key_values(s, &wanted, true, sink) {
        let mut word = |key: &str, fits: &dyn Fn(&str) -> bool, sink: &mut Sink| {
            let (text, at) = values.remove(key)?;
            if !text.is_empty() && !fits(&text) {
                sink.add(1502, at, format!("`{text}` is not a right `{key}`"));
                return None;
            }
            (!text.is_empty()).then_some((text, at))
        };
        let methods = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
        if let Some((m, _)) = word("method", &|m| methods.contains(&m), sink) {
            out.method = m;
        }
        let route = |p: &str| value::check(TypeName::Route, p, None).is_some();
        if let Some((p, at)) = word("path", &route, sink) {
            out.path = p;
            path_at = Some(at);
        }
        out.summary = word("summary", &|_| true, sink).map(|v| v.0);
        let auth = |a: &str| {
            let name = |n: &str| {
                !n.is_empty()
                    && n.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            };
            matches!(a, "none" | "bearer" | "basic")
                || a.strip_prefix("api-key header ").is_some_and(name)
                || a.strip_prefix("api-key cookie ").is_some_and(name)
        };
        out.auth = word("auth", &auth, sink).map(|v| v.0);
        out.deprecated =
            word("deprecated", &|d| d == "true" || d == "false", sink).map(|v| v.0 == "true");
    }
    if let Some(at) = path_at {
        // Names in braces do not make a path different.
        let plain: Vec<&str> = out
            .path
            .split('/')
            .map(|seg| if seg.starts_with('{') { "{}" } else { seg })
            .collect();
        let entry = paths
            .entry(plain.join("/"))
            .or_insert_with(|| (out.path.clone(), HashSet::new()));
        let new_method = entry.1.insert(out.method.clone());
        if entry.0 != out.path || !new_method {
            sink.add(1904, at, "Another operation has this path");
        }
    }
    let part = |tag: &str| {
        children
            .iter()
            .map(|&c| &sections[c])
            .find(|c| c.ok && c.tag() == Some(tag))
    };
    if let Some(p) = part("parameters") {
        out.parameters = parameters(p, names, sink);
    }
    if let Some(p) = part("request") {
        out.request = request(p, names, sink);
    }
    match part("responses") {
        Some(p) => out.responses = responses(p, names, sink),
        None if children
            .iter()
            .any(|&c| sections[c].tag() == Some("responses")) => {}
        None => sink.add(1901, s.block.span.start, "The operation has no {responses}"),
    }
    if let Some(p) = part("errors") {
        let answered = out.responses.iter().map(|r| r.status).collect();
        out.errors = errors(p, names, &answered, sink);
    }
    if let Some(at) = path_at {
        let in_route: HashSet<&str> = value::route_names(&out.path).into_iter().collect();
        let mut declared = HashSet::new();
        for p in out.parameters.iter().filter(|p| p.location == "path") {
            declared.insert(p.name.as_str());
            if !in_route.contains(p.name.as_str()) || p.presence != "required" {
                sink.add(
                    1905,
                    p.pos,
                    format!("`{}` and the path do not agree", p.name),
                );
            }
        }
        if in_route.iter().any(|n| !declared.contains(n)) {
            sink.add(1905, at, "A name in the path has no parameter");
        }
    }
    out
}

fn service(s: &Section, names: &Names, sink: &mut Sink) -> Service {
    let mut out = Service {
        name: name_of(s, sink),
        pos: s.block.span.start,
        ..Service::default()
    };
    let wanted = ["method", "request", "response", "note?"];
    let Some((table, keys, _)) = columns(s, &wanted, sink) else {
        return out;
    };
    let mut seen = HashSet::new();
    for row in rows(table, &keys) {
        let name = row.word("method", value::is_name, sink);
        let message = |key: &str, sink: &mut Sink| -> Message {
            let Some(text) = row.need(key, sink) else {
                return Message::default();
            };
            if text == "empty" {
                return Message::default();
            }
            let (stream, rest) = match text.strip_prefix("stream ") {
                Some(rest) => (true, rest),
                None => (false, text.as_str()),
            };
            match rest.strip_prefix("record:").filter(|r| value::is_name(r)) {
                Some(record) if names.records.contains(record) => Message {
                    record: Some(record.to_string()),
                    stream,
                },
                Some(record) => {
                    sink.add(1501, row.at(key), format!("There is no record `{record}`"));
                    Message::default()
                }
                None => {
                    sink.add(1502, row.at(key), format!("`{text}` is not a message"));
                    Message::default()
                }
            }
        };
        let request = message("request", sink);
        let response = message("response", sink);
        let Some(name) = name else {
            continue;
        };
        repeated(sink, &mut seen, &name, row.at("method"));
        out.methods.push(Method {
            name,
            request,
            response,
            note: row.note(),
            pos: row.at("method"),
        });
    }
    out
}

/// Reads all model sections.
pub(crate) fn read(
    sections: &[Section],
    enums: &Enums,
    patterns: &mut Matcher,
    sink: &mut Sink,
) -> Model {
    let mut children = vec![Vec::new(); sections.len()];
    for (i, s) in sections.iter().enumerate() {
        if let Some(p) = s.parent {
            children[p].push(i);
        }
    }
    let names = Names {
        records: sections
            .iter()
            .filter(|s| s.ok && s.tag() == Some("record"))
            .map(|s| plain_text(&s.heading.content))
            .collect(),
        enums: enums.all(),
        patterns: RefCell::new(patterns),
        unknown_profile: enums.unknown_profile,
    };
    let mut model = Model::default();
    let mut kinds = HashSet::new();
    let mut calls = HashSet::new();
    let mut paths = HashMap::new();
    for (i, s) in sections.iter().enumerate() {
        if !s.ok {
            continue;
        }
        let at = s.block.span.start;
        match s.tag() {
            Some("enum") => {
                let mut e = enum_def(s, sink);
                repeated(sink, &mut kinds, &e.name, at);
                for &c in &children[i] {
                    if sections[c].ok && sections[c].tag() == Some("reserved") {
                        let (low, high) = (i32::MIN.into(), i32::MAX.into());
                        reserved(&sections[c], low, high, &mut e.reserved, sink);
                    }
                }
                let items = e
                    .values
                    .iter()
                    .map(|v| (v.value.as_str(), v.number, v.pos, v.number_pos));
                numbers_in_use(items, &e.reserved, sink);
                model.enums.push(e);
            }
            Some("record") => {
                let mut r = record(s, &names, sink);
                repeated(sink, &mut kinds, &r.name, at);
                for &c in &children[i] {
                    if sections[c].ok && sections[c].tag() == Some("reserved") {
                        reserved(&sections[c], 1, FIELD_HIGH, &mut r.reserved, sink);
                    }
                }
                let items = r
                    .fields
                    .iter()
                    .map(|f| (f.name.as_str(), f.number, f.pos, f.number_pos));
                numbers_in_use(items, &r.reserved, sink);
                model.records.push(r);
            }
            Some("operation") => {
                let o = operation(sections, i, &children[i], &names, &mut paths, sink);
                repeated(sink, &mut calls, &o.name, at);
                model.operations.push(o);
            }
            Some("service") => {
                let v = service(s, &names, sink);
                repeated(sink, &mut calls, &v.name, at);
                model.services.push(v);
            }
            Some("api") => model.api = Some(api(s, sink)),
            _ => {}
        }
    }
    model
}

fn api(s: &Section, sink: &mut Sink) -> Api {
    let wanted = ["version", "server?", "package?", "summary?"];
    let Some(mut values) = key_values(s, &wanted, false, sink) else {
        return Api::default();
    };
    let mut word = |key: &str, fits: &dyn Fn(&str) -> bool| {
        let (text, at) = values.remove(key)?;
        if !text.is_empty() && !fits(&text) {
            sink.add(1502, at, format!("`{text}` is not a right `{key}`"));
            return None;
        }
        (!text.is_empty()).then_some(text)
    };
    let typed = |ty| move |t: &str| value::check(ty, t, None).is_some();
    let package = |p: &str| {
        p.split('.').all(|seg| {
            seg.starts_with(|c: char| c.is_ascii_lowercase())
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
    };
    Api {
        version: word("version", &typed(TypeName::Version)),
        server: word("server", &typed(TypeName::Url)),
        package: word("package", &package),
        summary: word("summary", &|_| true),
    }
}

impl Model {
    pub fn is_empty(&self) -> bool {
        self == &Model::default()
    }

    /// The JSON object of section 13.7. Members without content are left out.
    pub fn to_json(&self) -> Json {
        let api = self.api.as_ref().and_then(|a| {
            object(vec![
                ("version", text(&a.version)),
                ("server", text(&a.server)),
                ("package", text(&a.package)),
                ("summary", text(&a.summary)),
            ])
        });
        object(vec![
            ("api", api),
            ("enums", list(&self.enums, enum_json)),
            ("records", list(&self.records, record_json)),
            ("operations", list(&self.operations, operation_json)),
            ("services", list(&self.services, service_json)),
        ])
        .unwrap_or(Json::Object(Vec::new()))
    }
}

fn object(members: Vec<(&str, Option<Json>)>) -> Option<Json> {
    let members: Vec<(String, Json)> = members
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_string(), v?)))
        .collect();
    (!members.is_empty()).then_some(Json::Object(members))
}

fn text(value: &Option<String>) -> Option<Json> {
    value.as_ref().map(|v| Json::str(v.clone()))
}

fn word(value: &str) -> Option<Json> {
    (!value.is_empty()).then(|| Json::str(value))
}

fn list<T>(items: &[T], f: impl Fn(&T) -> Option<Json>) -> Option<Json> {
    let out: Vec<Json> = items.iter().filter_map(f).collect();
    (!out.is_empty()).then_some(Json::Array(out))
}

fn int(n: i64) -> Json {
    Json::Number(n.to_string())
}

fn reserved_json(r: &Reserved) -> Option<Json> {
    object(vec![
        (
            "numbers",
            list(&r.numbers, |&(a, b)| {
                Some(Json::Array(vec![int(a), int(b)]))
            }),
        ),
        ("names", list(&r.names, |n| Some(Json::str(n.clone())))),
    ])
}

fn type_json(t: &TypeRef) -> Option<Json> {
    object(vec![
        ("name", word(&t.name)),
        ("argument", text(&t.argument)),
        ("list", t.list.then_some(Json::Bool(true))),
        ("map", t.map.then_some(Json::Bool(true))),
    ])
}

fn limits_json(l: &Limits) -> Option<Json> {
    if l.is_empty() {
        return None;
    }
    object(vec![
        ("min", text(&l.min)),
        ("max", text(&l.max)),
        (
            "currency",
            list(&l.currency, |c| Some(Json::str(c.clone()))),
        ),
        ("min-length", text(&l.min_length)),
        ("max-length", text(&l.max_length)),
        ("min-items", text(&l.min_items)),
        ("max-items", text(&l.max_items)),
        ("pattern", text(&l.pattern)),
    ])
}

fn enum_json(e: &EnumDef) -> Option<Json> {
    object(vec![
        ("name", word(&e.name)),
        (
            "values",
            list(&e.values, |v| {
                object(vec![
                    ("value", word(&v.value)),
                    ("number", v.number.map(int)),
                    ("note", text(&v.note)),
                ])
            }),
        ),
        ("reserved", reserved_json(&e.reserved)),
    ])
}

fn record_json(r: &Record) -> Option<Json> {
    object(vec![
        ("name", word(&r.name)),
        (
            "fields",
            list(&r.fields, |f| {
                object(vec![
                    ("name", word(&f.name)),
                    ("type", type_json(&f.ty)),
                    ("number", f.number.map(int)),
                    ("presence", word(&f.presence)),
                    ("limits", limits_json(&f.limits)),
                    ("default", text(&f.default)),
                    ("oneof", text(&f.oneof)),
                    ("wire", text(&f.wire)),
                    ("note", text(&f.note)),
                ])
            }),
        ),
        ("reserved", reserved_json(&r.reserved)),
    ])
}

fn operation_json(o: &Operation) -> Option<Json> {
    let status = |s: u16| Some(int(s.into()));
    object(vec![
        ("name", word(&o.name)),
        ("method", word(&o.method)),
        ("path", word(&o.path)),
        ("summary", text(&o.summary)),
        ("auth", text(&o.auth)),
        ("deprecated", o.deprecated.map(Json::Bool)),
        (
            "parameters",
            list(&o.parameters, |p| {
                object(vec![
                    ("name", word(&p.name)),
                    ("in", word(&p.location)),
                    ("type", type_json(&p.ty)),
                    ("presence", word(&p.presence)),
                    ("limits", limits_json(&p.limits)),
                    ("default", text(&p.default)),
                    ("note", text(&p.note)),
                ])
            }),
        ),
        (
            "request",
            list(&o.request, |r| {
                object(vec![
                    ("media-type", word(&r.media_type)),
                    ("type", type_json(&r.ty)),
                    ("presence", word(&r.presence)),
                    ("note", text(&r.note)),
                ])
            }),
        ),
        (
            "responses",
            list(&o.responses, |r| {
                object(vec![
                    ("status", status(r.status)),
                    ("media-type", text(&r.media_type)),
                    ("type", r.ty.as_ref().and_then(type_json)),
                    ("note", text(&r.note)),
                ])
            }),
        ),
        (
            "errors",
            list(&o.errors, |e| {
                object(vec![
                    ("status", status(e.status)),
                    ("code", word(&e.code)),
                    ("type", e.ty.as_ref().and_then(type_json)),
                    ("note", text(&e.note)),
                ])
            }),
        ),
    ])
}

fn service_json(s: &Service) -> Option<Json> {
    let message = |m: &Message| match &m.record {
        Some(record) => object(vec![
            ("record", word(record)),
            ("stream", m.stream.then_some(Json::Bool(true))),
        ]),
        None => object(vec![("empty", Some(Json::Bool(true)))]),
    };
    object(vec![
        ("name", word(&s.name)),
        (
            "methods",
            list(&s.methods, |m| {
                object(vec![
                    ("name", word(&m.name)),
                    ("request", message(&m.request)),
                    ("response", message(&m.response)),
                    ("note", text(&m.note)),
                ])
            }),
        ),
    ])
}

/// The position used for a part of the old version that is gone altogether.
pub(crate) const WHOLE: Pos = pos(1, 1);
