//! Data (section 12): the tree of maps, lists and plain values.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::check::{check_value, resolve, type_cell, Enums, Place};
use crate::decimal::Decimal;
use crate::diag::{pos, Diagnostic, Pos, Sink};
use crate::inline::split_type;
use crate::json::{self, Json};
use crate::model::{Field, Model, Record};
use crate::names::parse_key_path;
use crate::pattern::Matcher;
use crate::section::Section;
use crate::value::{unquote, TypeName, Value};

/// A data value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    /// The keys are in the order in which they first appear.
    Map(Vec<(String, Data)>),
    List(Vec<Data>),
    /// A value with a type, as written.
    Typed {
        ty: TypeName,
        argument: Option<String>,
        text: String,
    },
    /// The text of a `{string}` section.
    Block(String),
    /// A plain value from a `{json}` block.
    Json(Json),
}

impl Data {
    /// The JSON value of section 12.4.
    pub fn to_json(&self) -> Json {
        match self {
            Data::Map(entries) => Json::Object(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_json()))
                    .collect(),
            ),
            Data::List(items) => Json::Array(items.iter().map(Data::to_json).collect()),
            Data::Typed { ty, text, .. } => match ty {
                TypeName::Count | TypeName::Number | TypeName::Port => Json::Number(text.clone()),
                TypeName::Bool => Json::Bool(text == "true"),
                TypeName::Null => Json::Null,
                TypeName::Empty if text == "map" => Json::Object(Vec::new()),
                TypeName::Empty => Json::Array(Vec::new()),
                TypeName::Quoted => Json::str(unquote(text).unwrap_or_default()),
                _ => Json::str(text.clone()),
            },
            Data::Block(text) => Json::str(text.clone()),
            Data::Json(value) => value.clone(),
        }
    }
}

/// One `{data}` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSection {
    pub title: String,
    pub key: String,
    /// The record that the tree must fit.
    pub record: Option<String>,
    pub value: Data,
}

enum Kind {
    Map {
        entries: Vec<(String, usize)>,
        index: HashMap<String, usize>,
        /// A heading opened this map.
        opened: bool,
        /// Nothing can be added.
        closed: bool,
    },
    List {
        items: Vec<usize>,
        by_item: bool,
    },
    Leaf(Data),
    /// A wrong value. It counts as set, and nothing more is said about it.
    Bad,
}

struct Node {
    kind: Kind,
    /// The place that sets the key.
    key_at: Pos,
    /// The place of the value.
    at: Pos,
}

#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
}

enum Fail {
    Repeated,
    Conflict,
    /// A path through a wrong value gives no further error.
    Quiet,
}

impl Tree {
    fn add(&mut self, kind: Kind, key_at: Pos, at: Pos) -> usize {
        self.nodes.push(Node { kind, key_at, at });
        self.nodes.len() - 1
    }

    fn map(&mut self, at: Pos, opened: bool) -> usize {
        let kind = Kind::Map {
            entries: Vec::new(),
            index: HashMap::new(),
            opened,
            closed: false,
        };
        self.add(kind, at, at)
    }

    fn child(&self, map: usize, key: &str) -> Option<usize> {
        match &self.nodes[map].kind {
            Kind::Map { entries, index, .. } => index.get(key).map(|&i| entries[i].1),
            _ => None,
        }
    }

    fn insert(&mut self, map: usize, key: &str, node: usize) {
        if let Kind::Map { entries, index, .. } = &mut self.nodes[map].kind {
            index.insert(key.to_string(), entries.len());
            entries.push((key.to_string(), node));
        }
    }

    /// The map that holds the last part of a path, made if it is needed.
    fn walk(&mut self, base: usize, parts: &[String], at: Pos) -> Result<usize, Fail> {
        let mut map = base;
        for part in parts {
            map = match self.child(map, part) {
                None => {
                    let new = self.map(at, false);
                    self.insert(map, part, new);
                    new
                }
                Some(c) => match self.nodes[c].kind {
                    Kind::Map { closed: false, .. } => c,
                    Kind::Bad => return Err(Fail::Quiet),
                    _ => return Err(Fail::Conflict),
                },
            };
        }
        Ok(map)
    }

    /// Sets a path that must not have a value yet.
    fn set(&mut self, base: usize, path: &[String], node: usize, at: Pos) -> Result<(), Fail> {
        let Some((last, parts)) = path.split_last() else {
            return Ok(());
        };
        let map = self.walk(base, parts, at)?;
        if self.child(map, last).is_some() {
            return Err(Fail::Repeated);
        }
        self.insert(map, last, node);
        Ok(())
    }

    fn value(&self, node: usize) -> Data {
        match &self.nodes[node].kind {
            Kind::Map { entries, .. } => Data::Map(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), self.value(*v)))
                    .collect(),
            ),
            Kind::List { items, .. } => Data::List(items.iter().map(|&i| self.value(i)).collect()),
            Kind::Leaf(data) => data.clone(),
            Kind::Bad => Data::Json(Json::Null),
        }
    }

    /// A node made from a `{json}` value. Everything in it is closed.
    fn json(&mut self, value: Json, at: Pos) -> usize {
        match value {
            Json::Object(members) => {
                let map = self.map(at, false);
                if let Kind::Map { closed, .. } = &mut self.nodes[map].kind {
                    *closed = true;
                }
                for (key, v) in members {
                    let child = self.json(v, at);
                    self.insert(map, &key, child);
                }
                map
            }
            Json::Array(values) => {
                let items = values.into_iter().map(|v| self.json(v, at)).collect();
                let kind = Kind::List {
                    items,
                    by_item: false,
                };
                self.add(kind, at, at)
            }
            scalar => self.add(Kind::Leaf(Data::Json(scalar)), at, at),
        }
    }
}

fn report(sink: &mut Sink, fail: Fail, at: Pos) {
    match fail {
        Fail::Repeated => sink.add(1801, at, "This key is set twice"),
        Fail::Conflict => sink.add(
            1802,
            at,
            "This path goes through something that is not an open map",
        ),
        Fail::Quiet => {}
    }
}

fn leaf_of(
    cell: &Cell,
    ty: TypeName,
    argument: Option<&str>,
    tree: &mut Tree,
    key_at: Pos,
) -> usize {
    let typed = |text: &str| Data::Typed {
        ty,
        argument: argument.map(String::from),
        text: text.to_string(),
    };
    let at = cell.span.start;
    match &cell.content {
        CellContent::Value {
            raw,
            value: Some(_),
            ..
        } => match ty {
            TypeName::Empty => {
                let node = if raw == "map" {
                    let map = tree.map(at, false);
                    if let Kind::Map { closed, .. } = &mut tree.nodes[map].kind {
                        *closed = true;
                    }
                    map
                } else {
                    let kind = Kind::List {
                        items: Vec::new(),
                        by_item: false,
                    };
                    tree.add(kind, at, at)
                };
                tree.nodes[node].key_at = key_at;
                node
            }
            _ => tree.add(Kind::Leaf(typed(raw)), key_at, at),
        },
        CellContent::List(items) => {
            let items = items
                .iter()
                .map(|i| {
                    let kind = match i.value {
                        Some(_) => Kind::Leaf(typed(&i.raw)),
                        None => Kind::Bad,
                    };
                    tree.add(kind, key_at, i.pos)
                })
                .collect();
            let kind = Kind::List {
                items,
                by_item: false,
            };
            tree.add(kind, key_at, at)
        }
        _ => tree.add(Kind::Bad, key_at, at),
    }
}

struct Builder<'a, 'e> {
    tree: Tree,
    sink: &'a mut Sink,
    enums: &'a Enums<'e>,
}

impl Builder<'_, '_> {
    fn content_error(&mut self, at: Pos, detail: &str) {
        self.sink.add(1803, at, detail);
    }

    /// The one block of a `{list}`, `{values}`, `{string}` or `{json}` section.
    fn one<'b>(&mut self, s: &Section<'b>, fits: impl Fn(&BlockKind) -> bool) -> Option<&'b Block> {
        let mut found = None;
        let mut wrong = false;
        for block in s.body {
            if fits(&block.kind) && found.is_none() {
                found = Some(block);
            } else if !matches!(block.kind, BlockKind::Paragraph(_)) {
                self.content_error(block.span.start, "This block does not belong here");
                wrong = true;
            }
        }
        if found.is_none() && !wrong {
            self.content_error(s.block.span.start, "The block of this section is missing");
        }
        found
    }

    /// The key table of a `{data}`, `{map}` or `{item}` section.
    fn key_table(&mut self, s: &Section, base: usize) -> bool {
        let mut found = false;
        for block in s.body {
            match &block.kind {
                BlockKind::Paragraph(_) => {}
                BlockKind::Table(t) if !found => {
                    found = true;
                    let keys: Vec<&str> = t.columns.iter().map(|c| c.key.as_str()).collect();
                    if (keys != ["key", "type", "value"]
                        && keys != ["key", "type", "value", "note"])
                        || t.columns.iter().any(|c| c.ty.is_some())
                    {
                        self.content_error(
                            block.span.start,
                            "The columns are `key`, `type`, `value` and `note`, without types",
                        );
                        continue;
                    }
                    for row in &t.rows {
                        self.key_row(row, base);
                    }
                }
                _ => self.content_error(block.span.start, "This block does not belong here"),
            }
        }
        found
    }

    fn key_row(&mut self, row: &Row, base: usize) {
        let [key, kind, value, ..] = row.cells.as_slice() else {
            return;
        };
        let at = key.span.start;
        let CellContent::Value { raw, .. } = &key.content else {
            return;
        };
        let Some(path) = parse_key_path(raw) else {
            self.sink
                .add(1805, at, format!("`{raw}` is not a key path"));
            return;
        };
        let type_text = kind.plain_text();
        let ty = type_cell(&type_text)
            .and_then(|(name, argument, _)| Some((TypeName::from_name(name)?, argument)));
        let node = match ty {
            Some((ty, argument)) => leaf_of(value, ty, argument, &mut self.tree, at),
            None => self.tree.add(Kind::Bad, at, value.span.start),
        };
        if let Err(fail) = self.tree.set(base, &path, node, at) {
            report(self.sink, fail, at);
        }
    }

    fn list_table(&mut self, table: &Table, base: usize, path: &[String], block: &Block) {
        let typed: Vec<usize> = (0..table.columns.len())
            .filter(|&n| table.columns[n].ty.is_some())
            .collect();
        if typed.is_empty() || table.rows.is_empty() {
            self.content_error(
                block.span.start,
                "A list needs a column with a type and at least one row",
            );
        }
        // The columns are checked against each other once.
        let mut shape = Tree::default();
        let root = shape.map(Pos::default(), false);
        let mut columns = Vec::new();
        for n in typed {
            let c = &table.columns[n];
            let at = c.span.start;
            let Some(parts) = parse_key_path(&c.name) else {
                self.sink
                    .add(1805, at, format!("`{}` is not a key path", c.name));
                continue;
            };
            let node = shape.add(Kind::Bad, at, at);
            // A shorter path that comes later meets the maps of a longer one.
            match shape.set(root, &parts, node, at) {
                Ok(()) => columns.push((n, parts)),
                Err(Fail::Quiet) => self.sink.add(1802, at, "This path goes through a value"),
                Err(fail) => report(self.sink, fail, at),
            }
        }
        let start = block.span.start;
        let mut items = Vec::new();
        for row in &table.rows {
            let at = row.cells.first().map_or(start, |c| c.span.start);
            let map = self.tree.map(at, false);
            for (n, parts) in &columns {
                let cell = &row.cells[*n];
                let c = &table.columns[*n];
                if cell.is_blank() && c.optional {
                    continue;
                }
                let ty =
                    c.ty.as_ref()
                        .and_then(|t| Some((t.known()?, t.argument.as_deref())));
                let node = match ty {
                    Some((ty, argument)) => {
                        leaf_of(cell, ty, argument, &mut self.tree, c.span.start)
                    }
                    None => self.tree.add(Kind::Bad, c.span.start, cell.span.start),
                };
                let _ = self.tree.set(map, parts, node, at);
            }
            items.push(map);
        }
        let kind = Kind::List {
            items,
            by_item: false,
        };
        let node = self.tree.add(kind, start, start);
        self.finish(base, path, node);
    }

    /// Sets the node of a `{list}`, `{values}`, `{string}` or `{json}` heading.
    /// The key and the value are at the heading.
    fn finish(&mut self, base: usize, path: &[String], node: usize) {
        let at = self.tree.nodes[node].key_at;
        if let Err(fail) = self.tree.set(base, path, node, at) {
            report(self.sink, fail, at);
        }
    }

    /// The map that a `{map}` or `{item}` heading fills. A new one of its own
    /// if the path fails.
    fn open(&mut self, base: usize, path: &[String], at: Pos, item: bool) -> usize {
        let new = self.tree.map(at, true);
        let Some((last, parts)) = path.split_last() else {
            return new;
        };
        let map = match self.tree.walk(base, parts, at) {
            Ok(map) => map,
            Err(fail) => {
                report(self.sink, fail, at);
                return new;
            }
        };
        let found = self.tree.child(map, last);
        if item {
            let list = found.unwrap_or_else(|| {
                let kind = Kind::List {
                    items: Vec::new(),
                    by_item: true,
                };
                let list = self.tree.add(kind, at, at);
                self.tree.insert(map, last, list);
                list
            });
            match &mut self.tree.nodes[list].kind {
                Kind::List {
                    items,
                    by_item: true,
                } => items.push(new),
                Kind::Bad => {}
                _ => report(self.sink, Fail::Conflict, at),
            }
            return new;
        }
        let Some(found) = found else {
            self.tree.insert(map, last, new);
            return new;
        };
        match &mut self.tree.nodes[found].kind {
            Kind::Map {
                opened,
                closed: false,
                ..
            } if !*opened => {
                *opened = true;
                found
            }
            Kind::Bad => new,
            _ => {
                report(self.sink, Fail::Repeated, at);
                new
            }
        }
    }

    /// A section below a `{data}` section. Gives the map of the section.
    fn section(&mut self, s: &Section, base: usize, has_child: bool) -> Option<usize> {
        let at = pos(s.block.span.start.line, 1);
        let tag = s.tag()?;
        let path = match (&s.heading.path, tag) {
            (_, "data") => Vec::new(),
            (Some(path), _) => path.clone(),
            (None, _) => {
                self.sink.add(1805, at, "This heading is not a key path");
                Vec::new()
            }
        };
        match tag {
            "data" | "map" | "item" => {
                let map = match tag {
                    "data" => base,
                    _ => self.open(base, &path, at, tag == "item"),
                };
                if !self.key_table(s, map) && !has_child {
                    self.content_error(s.block.span.start, "The section holds nothing");
                }
                return Some(map);
            }
            "list" => {
                if let Some(block) = self.one(s, |k| matches!(k, BlockKind::Table(_))) {
                    if let BlockKind::Table(t) = &block.kind {
                        self.list_table(t, base, &path, block);
                    }
                }
            }
            "values" => self.values(s, base, &path, at),
            "string" => {
                if let Some(Block {
                    kind: BlockKind::Code { text, .. },
                    ..
                }) = self.one(s, |k| matches!(k, BlockKind::Code { .. }))
                {
                    let mut text = text.clone();
                    if s.heading.options.iter().any(|o| o == "trim") && text.ends_with('\n') {
                        text.pop();
                    }
                    let node = self.tree.add(Kind::Leaf(Data::Block(text)), at, at);
                    self.finish(base, &path, node);
                }
            }
            "json" => {
                let json = |k: &BlockKind| matches!(k, BlockKind::Code { language, .. } if language == "json");
                if let Some(Block {
                    kind: BlockKind::Code { text, .. },
                    span,
                }) = self.one(s, json)
                {
                    let fence = span.start;
                    match json::parse(text, 64) {
                        Ok(value) => {
                            let node = self.tree.json(value, fence);
                            self.tree.nodes[node].key_at = at;
                            if let Err(fail) = self.tree.set(base, &path, node, at) {
                                report(self.sink, fail, at);
                            }
                        }
                        Err(why) => {
                            self.sink
                                .add(1806, fence, format!("This is not JSON: {why}"));
                            let node = self.tree.add(Kind::Bad, at, fence);
                            self.finish(base, &path, node);
                        }
                    }
                }
            }
            _ => {}
        }
        None
    }

    fn values(&mut self, s: &Section, base: usize, path: &[String], at: Pos) {
        let argument = s.heading.argument.as_deref().unwrap_or_default();
        let Some((name, argument)) = split_type(argument, false) else {
            self.sink.add(1501, at, "`values` needs a type");
            return;
        };
        let enums = self.enums;
        let resolved = resolve(name, argument, at, Place::Data, enums, self.sink);
        let bullets = |k: &BlockKind| matches!(k, BlockKind::List { ordered: false, .. });
        let Some(Block {
            kind: BlockKind::List { items, .. },
            ..
        }) = self.one(s, bullets)
        else {
            return;
        };
        let mut nodes = Vec::new();
        for item in items {
            for (n, block) in item.blocks.iter().enumerate() {
                match &block.kind {
                    BlockKind::ValueText { raw, .. } if n == 0 => {
                        let value = resolved.as_ref().and_then(|r| r.check(raw).map(|_| r.ty));
                        let kind = match value {
                            Some(ty) => Kind::Leaf(Data::Typed {
                                ty,
                                argument: argument.map(String::from),
                                text: raw.clone(),
                            }),
                            None => Kind::Bad,
                        };
                        nodes.push(self.tree.add(kind, at, block.span.start));
                    }
                    _ => self.content_error(block.span.start, "A bullet holds one value only"),
                }
            }
        }
        let kind = Kind::List {
            items: nodes,
            by_item: false,
        };
        let node = self.tree.add(kind, at, at);
        self.finish(base, path, node);
    }
}

/// The words of a key, for the secret rules.
fn words(key: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut previous = ' ';
    for c in key.chars() {
        let split = "-_./ ".contains(c);
        if split || (c.is_uppercase() && (previous.is_lowercase() || previous.is_numeric())) {
            words.push(String::new());
        }
        if !split {
            if let Some(word) = words.last_mut() {
                word.extend(c.to_lowercase());
            }
        }
        previous = c;
    }
    words.retain(|w| !w.is_empty());
    words
}

/// Whether a key holds a secret, and whether it may still hold a number
/// (section 12.5, point 1).
pub fn secret_key(key: &str) -> Option<bool> {
    let mut words = words(key);
    let last = words.pop()?;
    let tokens = last == "tokens";
    let last = last.strip_suffix('s').unwrap_or(&last);
    let ends = [
        "password",
        "passwd",
        "passphrase",
        "secret",
        "token",
        "apikey",
        "credential",
    ]
    .iter()
    .any(|w| last.ends_with(w));
    let pair = last == "key"
        && words.last().is_some_and(|w| {
            [
                "api",
                "private",
                "access",
                "secret",
                "signing",
                "encryption",
            ]
            .contains(&w.as_str())
        });
    (ends || pair).then_some(tokens)
}

fn is_number(data: &Data) -> bool {
    matches!(data.to_json(), Json::Number(_))
}

/// The text of a scalar that is a string.
fn text_of(data: &Data) -> Option<String> {
    match data.to_json() {
        Json::String(s) => Some(s),
        _ => None,
    }
}

/// Whether a text holds a password or a `NAME=value` secret (section 12.5,
/// point 3).
pub fn holds_secret(text: &str) -> bool {
    holds_password(text) || holds_assignment(text)
}

fn holds_password(text: &str) -> bool {
    text.match_indices("://").any(|(i, _)| {
        let rest = &text[i + 3..];
        let rest = &rest[..rest.find(['/', ' ']).unwrap_or(rest.len())];
        let Some((login, _)) = rest.rsplit_once('@') else {
            return false;
        };
        login.split_once(':').is_some_and(|(user, password)| {
            !user.contains(['?', '#', '@']) && !password.is_empty() && !password.starts_with('$')
        })
    })
}

fn holds_assignment(text: &str) -> bool {
    let text = text
        .strip_prefix("--")
        .or_else(|| text.strip_prefix('-'))
        .unwrap_or(text);
    let Some((name, x)) = text.split_once('=') else {
        return false;
    };
    let fits = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
    fits && !x.is_empty()
        && !x.starts_with('$')
        && secret_key(name).is_some_and(|tokens| !(tokens && x.bytes().all(|b| b.is_ascii_digit())))
}

impl Tree {
    /// A value under a secret key (point 1).
    fn under_secret(&self, node: usize, tokens: bool, report_at: Option<Pos>, sink: &mut Sink) {
        let n = &self.nodes[node];
        match &n.kind {
            Kind::Map { .. } | Kind::Bad => {}
            Kind::List { items, .. } => {
                // Once, at the value cell or the heading of the list.
                let at = report_at.or(Some(n.at));
                for &i in items {
                    self.under_secret(i, tokens, at, sink);
                }
            }
            Kind::Leaf(data) => {
                let allowed = match data {
                    Data::Typed { ty, .. } => {
                        matches!(
                            ty,
                            TypeName::SecretRef | TypeName::Bool | TypeName::Null | TypeName::Empty
                        ) || text_of(data).is_some_and(|t| t.is_empty())
                    }
                    Data::Json(v) => {
                        matches!(v, Json::Null | Json::Bool(_)) || v.as_str() == Some("")
                    }
                    _ => text_of(data).is_some_and(|t| t.is_empty()),
                };
                let counted = tokens && is_number(data);
                if !(allowed || counted) {
                    sink.add(
                        1504,
                        report_at.unwrap_or(n.at),
                        "This key holds a secret, so its value must be a reference",
                    );
                }
            }
        }
    }

    /// The rules of section 12.5, points 1 to 3.
    fn secrets(&self, sink: &mut Sink) {
        for node in &self.nodes {
            match &node.kind {
                Kind::Map { entries, .. } => {
                    for (key, child) in entries {
                        if let Some(tokens) = secret_key(key) {
                            self.under_secret(*child, tokens, None, sink);
                        }
                    }
                    let member = |name: &str| self.child_of(entries, name);
                    let (Some(name), Some(value)) = (member("name"), member("value")) else {
                        continue;
                    };
                    let Kind::Leaf(data) = &self.nodes[name].kind else {
                        continue;
                    };
                    let Some(name) = text_of(data) else {
                        continue;
                    };
                    let plain = name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b));
                    if let Some(tokens) = secret_key(&name).filter(|_| plain) {
                        self.under_secret(value, tokens, None, sink);
                    }
                }
                Kind::Leaf(data) => {
                    let secret_ref = matches!(
                        data,
                        Data::Typed {
                            ty: TypeName::SecretRef,
                            ..
                        }
                    );
                    let Some(text) = text_of(data).filter(|_| !secret_ref) else {
                        continue;
                    };
                    let block = matches!(data, Data::Block(_));
                    if holds_password(&text) || (!block && holds_assignment(&text)) {
                        sink.add(1504, node.at, "This text holds a password");
                    }
                }
                _ => {}
            }
        }
    }

    fn child_of(&self, entries: &[(String, usize)], name: &str) -> Option<usize> {
        entries.iter().find(|e| e.0 == name).map(|e| e.1)
    }
}

/// Whether a value fits a record (section 12.7).
type Records<'a> = HashMap<&'a str, (&'a Record, HashMap<&'a str, &'a Field>)>;

fn records(model: &Model) -> Records<'_> {
    model
        .records
        .iter()
        .map(|r| {
            let fields = r.fields.iter().map(|f| (f.name.as_str(), f)).collect();
            (r.name.as_str(), (r, fields))
        })
        .collect()
}

struct Fit<'a, 'e> {
    records: &'a Records<'a>,
    enums: &'a Enums<'e>,
    patterns: &'a mut Matcher,
    tree: &'a Tree,
    sink: &'a mut Sink,
}

impl Fit<'_, '_> {
    fn fail(&mut self, at: Pos, detail: String) {
        self.sink.add(1807, at, detail);
    }

    fn record(&mut self, node: usize, name: &str) {
        let tree = self.tree;
        let records = self.records;
        let Some((record, fields)) = records.get(name) else {
            return;
        };
        let Kind::Map { entries, .. } = &tree.nodes[node].kind else {
            return;
        };
        let mut present = HashSet::new();
        let mut groups = HashSet::new();
        for (key, child) in entries {
            let c = &tree.nodes[*child];
            let Some(field) = fields.get(key.as_str()) else {
                self.fail(c.key_at, format!("`{name}` has no field `{key}`"));
                continue;
            };
            present.insert(key.as_str());
            if let Some(group) = &field.oneof {
                if !groups.insert(group.as_str()) {
                    self.fail(
                        c.key_at,
                        format!("Only one field of `{group}` may be there"),
                    );
                }
            }
            self.field(*child, field);
        }
        let missing = record.fields.iter().find(|field| {
            matches!(field.presence.as_str(), "required" | "nullable")
                && !present.contains(field.name.as_str())
        });
        if let Some(field) = missing {
            self.fail(
                tree.nodes[node].at,
                format!("The field `{}` of `{name}` is missing", field.name),
            );
        }
    }

    fn field(&mut self, node: usize, field: &Field) {
        let tree = self.tree;
        let n = &tree.nodes[node];
        let ty = &field.ty;
        let record = (ty.name == "record")
            .then_some(ty.argument.as_deref())
            .flatten();
        let wrong = format!("`{}` needs a value of type {}", field.name, ty.name);
        match &n.kind {
            Kind::Bad => {}
            Kind::Leaf(data)
                if matches!(
                    data,
                    Data::Typed {
                        ty: TypeName::Null,
                        ..
                    }
                ) || *data == Data::Json(Json::Null) =>
            {
                if !field.presence.ends_with("nullable") {
                    self.fail(n.at, format!("`{}` may not be null", field.name));
                }
            }
            Kind::List { items, .. } if ty.list => {
                self.count(n.at, items.len(), field);
                for &item in items {
                    match (&tree.nodes[item].kind, record) {
                        (Kind::Map { .. }, Some(name)) => self.record(item, name),
                        (Kind::Leaf(data), None) => self.scalar(item, data, field),
                        (Kind::Bad, _) => {}
                        _ => self.fail(tree.nodes[item].at, wrong.clone()),
                    }
                }
            }
            Kind::Map { entries, .. } if ty.map && !ty.list => {
                self.count(n.at, entries.len(), field);
                for (_, child) in entries {
                    match (&tree.nodes[*child].kind, record) {
                        (Kind::Map { .. }, Some(name)) => self.record(*child, name),
                        (Kind::Leaf(data), None) => self.scalar(*child, data, field),
                        (Kind::Bad, _) => {}
                        _ => self.fail(tree.nodes[*child].at, wrong.clone()),
                    }
                }
            }
            Kind::Map { .. } if !ty.list && !ty.map && record.is_some() => {
                if let Some(name) = record {
                    self.record(node, name);
                }
            }
            Kind::Leaf(data) if !ty.list && !ty.map && record.is_none() => {
                self.scalar(node, data, field)
            }
            _ => self.fail(n.at, wrong),
        }
    }

    fn count(&mut self, at: Pos, items: usize, field: &Field) {
        let below = field
            .limits
            .min_items
            .as_ref()
            .is_some_and(|m| items < crate::model::size_of(m));
        let above = field
            .limits
            .max_items
            .as_ref()
            .is_some_and(|m| items > crate::model::size_of(m));
        if below || above {
            self.fail(at, format!("`{}` has a wrong number of items", field.name));
        }
    }

    fn scalar(&mut self, node: usize, data: &Data, field: &Field) {
        let at = self.tree.nodes[node].at;
        let ty = &field.ty;
        let Some(wanted) = TypeName::from_name(&ty.name) else {
            return;
        };
        let list = ty.argument.as_deref().and_then(|a| self.enums.get(a));
        let value = match data {
            Data::Typed {
                ty: found,
                argument,
                text,
            } => {
                if *found == wanted && *argument == ty.argument {
                    check_value(wanted, text, list)
                } else if wanted == TypeName::Text && *found == TypeName::Quoted {
                    unquote(text).map(Value::Text)
                } else if wanted == TypeName::Text && *found == TypeName::SecretRef {
                    // Limits are not checked on a reference.
                    return;
                } else {
                    None
                }
            }
            Data::Block(text) if wanted == TypeName::Text => Some(Value::Text(text.clone())),
            Data::Json(v) => {
                let number = matches!(wanted, TypeName::Count | TypeName::Number | TypeName::Port);
                match v {
                    // The value counts, not its spelling (SPEC 12.7).
                    Json::Number(n) if number => Decimal::parse_json(n)
                        .and_then(|d| check_value(wanted, &d.to_string(), None)),
                    Json::Bool(b) if wanted == TypeName::Bool => Some(Value::Bool(*b)),
                    Json::String(s) if !number && wanted != TypeName::Bool => {
                        if wanted == TypeName::Text {
                            Some(Value::Text(s.clone()))
                        } else {
                            check_value(wanted, s, list)
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        match value {
            None => {
                let text = match data {
                    Data::Typed { text, .. } => text.as_str(),
                    Data::Json(Json::Number(n) | Json::String(n)) => n.as_str(),
                    _ => "",
                };
                let values = list.map(|l| l.values.as_slice());
                let hint = crate::value::hint(wanted, text, values);
                self.fail(
                    at,
                    format!("`{}` needs a value of type {}. {hint}", field.name, ty.name),
                );
            }
            Some(value) => match field.limits.check(&value, self.patterns) {
                Some(true) => {}
                Some(false) => self.fail(
                    at,
                    format!("The value is outside the limits of `{}`", field.name),
                ),
                None => self.patterns.over_limit(at, self.sink),
            },
        }
    }
}

/// A value read from another file, with its places in that file.
#[derive(Clone, Debug)]
pub struct Placed {
    /// The place of the key that holds the value.
    pub key_at: Pos,
    pub at: Pos,
    pub value: PlacedValue,
}

#[derive(Clone, Debug)]
pub enum PlacedValue {
    /// `null`, `true`, `false`, a number or a string.
    Scalar(Json),
    Array(Vec<Placed>),
    Object(Vec<(String, Placed)>),
}

impl Tree {
    fn placed(&mut self, from: &Placed) -> usize {
        let node = match &from.value {
            PlacedValue::Scalar(v) => self.add(Kind::Leaf(Data::Json(v.clone())), from.at, from.at),
            PlacedValue::Array(values) => {
                let items = values.iter().map(|v| self.placed(v)).collect();
                let kind = Kind::List {
                    items,
                    by_item: false,
                };
                self.add(kind, from.at, from.at)
            }
            PlacedValue::Object(members) => {
                let map = self.map(from.at, false);
                for (key, v) in members {
                    let child = self.placed(v);
                    self.insert(map, key, child);
                }
                map
            }
        };
        self.nodes[node].key_at = from.key_at;
        node
    }
}

/// Checks a value from another file against a record of a document, as if the
/// whole file were in one `{json}` (section 12.7). The positions are the ones
/// in `value`. The secret rules of section 12.5 are about Tegas documents and
/// are not applied. `None` if the document has errors or has no such record.
/// The caller limits how deep `value` is.
pub fn fit_record(report: &crate::Report, record: &str, value: &Placed) -> Option<Vec<Diagnostic>> {
    let model = report.model.as_ref()?;
    let document = report.document.as_ref()?;
    let records = records(model);
    records.get(record)?;
    let enums = Enums::new(
        crate::check::document_enums(&document.blocks),
        report.profile.as_ref(),
        false,
    );
    let mut sink = Sink::default();
    let mut tree = Tree::default();
    let root = tree.placed(value);
    if matches!(value.value, PlacedValue::Object(_)) {
        Fit {
            records: &records,
            enums: &enums,
            patterns: &mut Matcher::default(),
            tree: &tree,
            sink: &mut sink,
        }
        .record(root, record);
    } else {
        sink.add(1807, value.at, format!("`{record}` needs a map"));
    }
    Some(sink.finish())
}

/// Builds the trees of all `{data}` sections and checks them.
pub(crate) fn read(
    sections: &[Section],
    model: &Model,
    enums: &Enums,
    patterns: &mut Matcher,
    sink: &mut Sink,
) -> Vec<DataSection> {
    let mut builder = Builder {
        tree: Tree::default(),
        sink,
        enums,
    };
    let mut has_child = vec![false; sections.len()];
    for s in sections {
        if let Some(p) = s.parent {
            has_child[p] = true;
        }
    }
    // The map of each section that has one.
    let mut maps: Vec<Option<usize>> = vec![None; sections.len()];
    let mut roots = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        if !s.ok {
            continue;
        }
        let base = match s.tag() {
            Some("data") => {
                let root = builder.tree.map(pos(s.block.span.start.line, 1), true);
                roots.push((i, root));
                root
            }
            Some("map" | "item" | "list" | "values" | "string" | "json") => {
                match s.parent.and_then(|p| maps[p]) {
                    Some(map) => map,
                    None => continue,
                }
            }
            _ => continue,
        };
        maps[i] = builder.section(s, base, has_child[i]);
    }
    let Builder { tree, sink, .. } = builder;
    tree.secrets(sink);

    let records = records(model);
    let mut out = Vec::new();
    for (i, root) in roots {
        let heading = sections[i].heading;
        let record = heading.argument.clone();
        if let Some(name) = &record {
            if records.contains_key(name.as_str()) {
                Fit {
                    records: &records,
                    enums,
                    patterns: &mut *patterns,
                    tree: &tree,
                    sink: &mut *sink,
                }
                .record(root, name);
            } else {
                let at = pos(sections[i].block.span.start.line, 1);
                sink.add(1501, at, format!("There is no record `{name}`"));
            }
        }
        out.push(DataSection {
            title: plain_text(&heading.content),
            key: heading.key.clone(),
            record,
            value: tree.value(root),
        });
    }
    out
}
