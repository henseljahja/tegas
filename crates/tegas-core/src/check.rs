//! Stage 3 (values and tables) and the document rules of stage 4.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::decimal::Decimal;
use crate::diag::{pos, Pos, Sink};
use crate::front::Front;
use crate::inline::split_type;
use crate::math;
use crate::profile::Profile;
use crate::section::Section;
use crate::value::{self, TypeName, Value};

/// One enum list: in order for messages, and as a set for lookup.
#[derive(Clone, Default)]
pub(crate) struct EnumList {
    pub values: Vec<String>,
    set: HashSet<String>,
}

impl EnumList {
    fn new(values: Vec<String>) -> EnumList {
        let set = values.iter().cloned().collect();
        EnumList { values, set }
    }

    pub fn contains(&self, value: &str) -> bool {
        self.set.contains(value)
    }
}

/// Checks a value text. An `enum` is looked up in its list, not searched.
pub(crate) fn check_value(ty: TypeName, raw: &str, list: Option<&EnumList>) -> Option<Value> {
    if ty == TypeName::Enum {
        return list?.contains(raw).then(|| Value::Text(raw.to_string()));
    }
    value::check(ty, raw, None)
}

/// The enum lists that a type `enum:list` can name. A list of the profile
/// cannot be replaced by the document.
pub(crate) struct Enums<'a> {
    lists: HashMap<String, EnumList>,
    pub profile: Option<&'a Profile>,
    /// The profile was named but is not known, so a list may be in it.
    pub unknown_profile: bool,
}

impl<'a> Enums<'a> {
    pub fn new(
        document: HashMap<String, Vec<String>>,
        profile: Option<&'a Profile>,
        unknown_profile: bool,
    ) -> Enums<'a> {
        let mut all = document;
        if let Some(p) = profile {
            all.extend(p.enums.clone());
        }
        Enums {
            lists: all
                .into_iter()
                .map(|(name, values)| (name, EnumList::new(values)))
                .collect(),
            profile,
            unknown_profile,
        }
    }

    /// Every list by name.
    pub fn all(&self) -> HashMap<String, EnumList> {
        self.lists.clone()
    }

    pub fn get(&self, name: &str) -> Option<&EnumList> {
        self.lists.get(name)
    }
}

/// How a type may be used where it stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Document,
    /// A key table: data types are allowed, `term`, `ref` and `evidence` not.
    Data,
    /// The notes of a data or model section: neither are allowed.
    Note,
}

/// A type that is right to use, or `None` after a diagnostic. `Some(None)`
/// means that the values cannot be checked.
pub(crate) struct Resolved<'a> {
    pub ty: TypeName,
    pub list: Option<&'a EnumList>,
}

impl<'a> Resolved<'a> {
    pub fn check(&self, raw: &str) -> Option<Value> {
        check_value(self.ty, raw, self.list)
    }

    fn bad_value(&self, sink: &mut Sink, at: Pos, raw: &str) {
        let values = self.list.map(|l| l.values.as_slice());
        let hint = value::hint(self.ty, raw, values);
        let name = self.ty.name();
        sink.add(
            1502,
            at,
            format!("`{raw}` is not a right spelling of `{name}`. {hint}"),
        );
    }
}

pub(crate) fn resolve<'a>(
    name: &str,
    argument: Option<&str>,
    at: Pos,
    place: Place,
    enums: &'a Enums,
    sink: &mut Sink,
) -> Option<Resolved<'a>> {
    let Some(ty) = TypeName::from_name(name) else {
        sink.add(1501, at, format!("`{name}` is not a type"));
        return None;
    };
    let misplaced = match place {
        Place::Document => ty.is_data_only(),
        Place::Data => ty.is_document_only(),
        Place::Note => ty.is_data_only() || ty.is_document_only(),
    };
    if misplaced {
        sink.add(1503, at, format!("`{name}` is not allowed here"));
        return None;
    }
    match (ty, argument) {
        (TypeName::Enum, Some(list)) => match enums.get(list) {
            Some(values) => Some(Resolved {
                ty,
                list: Some(values),
            }),
            None => {
                if !enums.unknown_profile {
                    sink.add(1501, at, format!("There is no enum list `{list}`"));
                }
                None
            }
        },
        (TypeName::Math, Some("block")) if place == Place::Document => {
            Some(Resolved { ty, list: None })
        }
        (TypeName::Enum, None) => {
            sink.add(1503, at, "`enum` needs a list: `enum:list`");
            None
        }
        (_, Some(_)) => {
            sink.add(1503, at, format!("`{name}` takes no argument"));
            None
        }
        (_, None) => Some(Resolved { ty, list: None }),
    }
}

/// The type and `list` flag of a Type cell.
pub(crate) fn type_cell(raw: &str) -> Option<(&str, Option<&str>, Option<&str>)> {
    let (first, rest) = match raw.split_once(' ') {
        Some((a, b)) => (a, Some(b)),
        None => (raw, None),
    };
    let (name, argument) = split_type(first, false)?;
    Some((name, argument, rest))
}

/// What the walk collects for the document rules.
#[derive(Default)]
pub(crate) struct Facts {
    /// Every `id`, `term` and explicit heading id.
    pub names: Vec<(String, Pos)>,
    pub terms: Vec<(String, Pos)>,
    pub refs: Vec<(String, Pos)>,
    /// `#key` links.
    pub links: Vec<(String, Pos)>,
    pub files: Vec<(String, Pos)>,
    /// How many right values of each type there are.
    pub values: HashMap<TypeName, usize>,
}

impl Facts {
    fn value(&mut self, ty: TypeName, raw: &str, at: Pos) {
        *self.values.entry(ty).or_default() += 1;
        let entry = (raw.to_string(), at);
        match ty {
            TypeName::Id => self.names.push(entry),
            TypeName::Term => {
                self.names.push(entry.clone());
                self.terms.push(entry);
            }
            TypeName::Ref => self.refs.push(entry),
            TypeName::Evidence => self.files.push(entry),
            _ => {}
        }
    }
}

struct Walk<'a, 'e> {
    enums: &'a Enums<'e>,
    sink: &'a mut Sink,
    facts: Facts,
    untagged_warning: bool,
    /// The walk is in a data or model section.
    tagged: bool,
    /// The content is a heading, or a table cell.
    heading: bool,
    cell: bool,
    /// The content is one value that is a whole paragraph.
    alone: bool,
}

impl Walk<'_, '_> {
    fn inline(&mut self, content: &mut [Inline]) {
        for node in content {
            match &mut node.kind {
                InlineKind::Emphasis(c) | InlineKind::Strong(c) => self.inline(c),
                InlineKind::Link { address, content } => {
                    if let Some(key) = address.strip_prefix('#') {
                        self.facts.links.push((key.to_string(), node.span.start));
                    }
                    self.inline(content);
                }
                InlineKind::Value(v) => {
                    if v.type_name == "math" {
                        self.formula(v);
                        continue;
                    }
                    if matches!(v.type_name.as_str(), "total" | "subtotal") {
                        self.sink.add(
                            1606,
                            node.span.start,
                            "A total marker stands alone in the first cell of a table row",
                        );
                        continue;
                    }
                    let resolved = resolve(
                        &v.type_name,
                        v.argument.as_deref(),
                        v.type_pos,
                        if self.tagged {
                            Place::Note
                        } else {
                            Place::Document
                        },
                        self.enums,
                        self.sink,
                    );
                    if let Some(r) = resolved {
                        v.value = r.check(&v.raw);
                        if v.value.is_some() {
                            self.facts.value(r.ty, &v.raw, v.content_pos);
                        } else {
                            r.bad_value(self.sink, v.content_pos, &v.raw);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// One `[…]{math}` or `[…]{math:block}` in text (SPEC 7.9).
    fn formula(&mut self, v: &mut InlineValue) {
        let block = v.argument.as_deref() == Some("block");
        let misplaced = if self.tagged || self.heading {
            Some("`math` is not allowed here")
        } else if v.argument.is_some() && !block {
            Some("The only argument of `math` is `block`")
        } else if block && !self.alone {
            Some("`math:block` must be the whole text of a paragraph")
        } else {
            None
        };
        if let Some(why) = misplaced {
            self.sink.add(1503, v.type_pos, why);
            return;
        }
        let at = v.content_pos;
        if self.right_formula(&v.raw, v.code, block, at) {
            v.value = Some(Value::Text(v.raw.clone()));
            self.facts.value(TypeName::Math, &v.raw, at);
        }
    }

    /// Reports a wrong formula at the wrong character. `at` is the backtick.
    fn right_formula(&mut self, raw: &str, code: bool, block: bool, at: Pos) -> bool {
        if !code {
            self.sink.add(1502, at, "Write a formula as inline code");
            return false;
        }
        let Err(error) = math::parse(raw, block) else {
            return true;
        };
        // In a table `\|` is one character of the formula.
        let bars = if self.cell {
            raw.chars().take(error.at).filter(|&c| c == '|').count()
        } else {
            0
        };
        let at = pos(at.line, at.column + 1 + error.at + bars);
        self.sink.add(1502, at, error.message);
        false
    }

    fn blocks(&mut self, blocks: &mut [Block], tag: &mut Option<Heading>) {
        for block in blocks {
            let at = block.span.start;
            if block.is_broken_heading() {
                // What follows belongs to no tagged section.
                *tag = None;
                self.tagged = false;
                continue;
            }
            match &mut block.kind {
                BlockKind::Heading(h) => {
                    if let Some(id) = &h.id {
                        self.facts.names.push((id.clone(), pos(at.line, 1)));
                    }
                    if !h.has_key_path() {
                        self.heading = true;
                        self.inline(&mut h.content);
                        self.heading = false;
                    }
                    let mut copy = (**h).clone();
                    copy.content.clear();
                    self.tagged = copy.tag.is_some();
                    *tag = Some(copy);
                }
                BlockKind::Paragraph(content) => {
                    self.alone = matches!(
                        content.as_slice(),
                        [Inline {
                            kind: InlineKind::Value(_),
                            ..
                        }]
                    );
                    self.inline(content);
                    self.alone = false;
                }
                BlockKind::Image { path, .. } => self.facts.files.push((path.clone(), at)),
                BlockKind::List { items, .. } => {
                    for item in items {
                        self.blocks(&mut item.blocks, tag);
                    }
                }
                BlockKind::ValueText { raw, span, .. } => {
                    if let Some(h) = tag.as_ref() {
                        self.list_value(h, raw, span.start);
                    }
                }
                BlockKind::Table(table) => {
                    let name = tag.as_ref().and_then(|h| h.tag.as_deref());
                    match name {
                        None => self.ordinary(table),
                        Some("data" | "map" | "item") => self.key_table(table),
                        Some("list") => self.list_table(table),
                        Some(_) => self.notes(table),
                    }
                }
                _ => {}
            }
        }
    }

    /// The inline content of a table cell.
    fn rich(&mut self, content: &mut [Inline]) {
        self.cell = true;
        self.inline(content);
        self.cell = false;
    }

    fn notes(&mut self, table: &mut Table) {
        for row in &mut table.rows {
            for cell in &mut row.cells {
                let at = cell.span.start;
                match &mut cell.content {
                    CellContent::Rich(content) => self.rich(content),
                    CellContent::Marker { .. } => {
                        self.sink.add(1606, at, "A model table has no totals");
                    }
                    _ => {}
                }
            }
        }
    }

    /// One bullet of a `{values:type}` section.
    fn list_value(&mut self, heading: &Heading, raw: &str, at: Pos) {
        let Some(argument) = heading.argument.as_deref() else {
            return;
        };
        let Some((name, argument)) = split_type(argument, false) else {
            return;
        };
        // A wrong type is reported once, at the heading.
        let mut quiet = Sink::default();
        let place = Place::Data;
        if let Some(r) = resolve(name, argument, at, place, self.enums, &mut quiet) {
            if !r.ty.is_data_only() && r.check(raw).is_none() {
                r.bad_value(self.sink, at, raw);
            }
        }
    }

    /// Checks one cell of a typed column.
    fn typed_cell(
        &mut self,
        cell: &mut Cell,
        resolved: &Option<Resolved>,
        list: bool,
        optional: bool,
        names: bool,
    ) {
        let at = cell.span.start;
        match &mut cell.content {
            CellContent::Blank => {
                if !optional {
                    self.sink.add(1607, at, "This cell needs a value");
                }
            }
            CellContent::Value { raw, value, code } => {
                if let Some(r) = resolved {
                    if r.ty == TypeName::Math {
                        self.cell = true;
                        if self.right_formula(raw, *code, false, at) {
                            *value = Some(Value::Text(raw.clone()));
                            self.facts.value(r.ty, raw, at);
                        }
                        self.cell = false;
                        return;
                    }
                    *value = r.check(raw);
                    if value.is_none() {
                        r.bad_value(self.sink, at, raw);
                    } else if names {
                        self.facts.value(r.ty, raw, at);
                    }
                }
            }
            CellContent::List(items) if list => {
                for item in items {
                    if item.bad_comma {
                        self.sink.add(
                            1502,
                            item.pos,
                            "A comma inside an item needs inline code around the item",
                        );
                    } else if let Some(r) = resolved {
                        item.value = r.check(&item.raw);
                        if item.value.is_none() {
                            r.bad_value(self.sink, item.pos, &item.raw);
                        } else if names {
                            self.facts.value(r.ty, &item.raw, item.pos);
                        }
                    }
                }
            }
            CellContent::Rich(content) => self.rich(content),
            CellContent::Marker { .. } => {
                self.sink
                    .add(1606, at, "A total marker does not belong in this table");
            }
            CellContent::List(_) => {}
        }
    }

    /// The type of each column, after the header diagnostics.
    fn column_types<'r>(
        &mut self,
        table: &Table,
        place: Place,
        enums: &'r Enums,
    ) -> Vec<Option<Resolved<'r>>> {
        table
            .columns
            .iter()
            .map(|c| {
                match c.problem {
                    Some(HeaderProblem::Shape) => {
                        self.sink
                            .add(1601, c.span.start, "This header cell has a wrong shape");
                    }
                    Some(HeaderProblem::Option) => {
                        let at = c.ty.as_ref().map_or(c.span.start, |t| t.pos);
                        self.sink.add(1503, at, "A wrong option for this column");
                    }
                    None => {}
                }
                let ty = c.ty.as_ref()?;
                if matches!(ty.name.as_str(), "total" | "subtotal") {
                    self.sink
                        .add(1501, ty.pos, "A total marks a row, not a column");
                    return None;
                }
                // A column holds inline formulas, one in each cell.
                if ty.name == "math" && (ty.argument.is_some() || c.list) {
                    self.sink
                        .add(1503, ty.pos, "Write `{math}`, with no argument or `list`");
                    return None;
                }
                resolve(
                    &ty.name,
                    ty.argument.as_deref(),
                    ty.pos,
                    place,
                    enums,
                    self.sink,
                )
            })
            .collect()
    }

    fn column_names(&mut self, table: &Table, skip_typed: bool) {
        let mut names = HashSet::new();
        let mut keys = HashSet::new();
        for c in &table.columns {
            if c.problem == Some(HeaderProblem::Shape) || (skip_typed && c.ty.is_some()) {
                continue;
            }
            let new_name = names.insert(c.name.as_str());
            let new_key = c.key.is_empty() || keys.insert(c.key.as_str());
            if !new_name || !new_key {
                self.sink.add(
                    1601,
                    c.span.start,
                    format!("Another column has the name or key of `{}`", c.name),
                );
            }
        }
    }

    fn key_table(&mut self, table: &mut Table) {
        let column = |k: &str| table.column(k);
        let (kind, value) = (column("type"), column("value"));
        let note = column("note");
        let key = column("key");
        let enums = self.enums;
        for row in &mut table.rows {
            for (n, cell) in row.cells.iter_mut().enumerate() {
                let at = cell.span.start;
                if let CellContent::Marker { .. } = cell.content {
                    self.sink.add(1606, at, "A data table has no totals");
                } else if Some(n) == note {
                    if let CellContent::Rich(content) = &mut cell.content {
                        self.rich(content);
                    }
                } else if (Some(n) == key || Some(n) == kind || Some(n) == value) && cell.is_blank()
                {
                    self.sink.add(1607, at, "This cell needs a value");
                }
            }
            let (Some(k), Some(v)) = (kind, value) else {
                continue;
            };
            let raw = match &row.cells[k].content {
                CellContent::Value { raw, .. } => raw.clone(),
                _ => continue,
            };
            let at = row.cells[k].span.start;
            let Some((name, argument, rest)) = type_cell(&raw) else {
                self.sink.add(
                    1501,
                    at,
                    format!("`{raw}` does not have the shape of a type"),
                );
                continue;
            };
            let resolved = resolve(name, argument, at, Place::Data, enums, self.sink);
            let list = rest == Some("list");
            let data_only = TypeName::from_name(name).is_some_and(TypeName::is_data_only);
            if rest.is_some() && (!list || data_only) {
                self.sink.add(
                    1503,
                    at,
                    "Only `list` may follow a type, not after data types",
                );
                continue;
            }
            if !row.cells[v].is_blank() {
                self.typed_cell(&mut row.cells[v], &resolved, list, false, false);
            }
        }
    }

    fn list_table(&mut self, table: &mut Table) {
        let enums = self.enums;
        self.column_names(table, true);
        let types = self.column_types(table, Place::Data, enums);
        for c in &table.columns {
            if c.sum {
                let at = c.ty.as_ref().map_or(c.span.start, |t| t.pos);
                self.sink
                    .add(1503, at, "`sum` is not allowed in a {list} table");
            }
        }
        for row in &mut table.rows {
            for (n, cell) in row.cells.iter_mut().enumerate() {
                let c = &table.columns[n];
                if c.ty.is_none() {
                    if let CellContent::Marker { .. } = cell.content {
                        self.sink
                            .add(1606, cell.span.start, "A data table has no totals");
                    } else if let CellContent::Rich(content) = &mut cell.content {
                        self.rich(content);
                    }
                } else {
                    self.typed_cell(cell, &types[n], c.list, c.optional, false);
                }
            }
        }
    }

    fn ordinary(&mut self, table: &mut Table) {
        let enums = self.enums;
        self.column_names(table, false);
        let types = self.column_types(table, Place::Document, enums);
        for row in &mut table.rows {
            for (n, cell) in row.cells.iter_mut().enumerate() {
                if let CellContent::Marker { .. } = cell.content {
                    continue;
                }
                let c = &table.columns[n];
                if c.ty.is_none() || c.problem == Some(HeaderProblem::Shape) {
                    if let CellContent::Rich(content) = &mut cell.content {
                        self.rich(content);
                    }
                } else if row.kind == RowKind::Data {
                    self.typed_cell(cell, &types[n], c.list, c.optional, true);
                } else if !cell.is_blank() {
                    self.typed_cell(cell, &types[n], c.list, true, true);
                }
            }
        }
        self.totals(table, &types);
        self.untagged(table, &types);
    }

    fn totals(&mut self, table: &Table, types: &[Option<Resolved>]) {
        let mut sums = Vec::new();
        for (n, c) in table.columns.iter().enumerate() {
            if !c.sum || c.list {
                continue;
            }
            let Some(r) = &types[n] else {
                continue;
            };
            if n == 0 || !r.ty.can_sum() {
                let at = c.ty.as_ref().map_or(c.span.start, |t| t.pos);
                self.sink.add(1503, at, "This column cannot be added up");
                continue;
            }
            sums.push(n);
        }

        // A column with a wrong value is not added up.
        let mut broken: HashSet<usize> = HashSet::new();
        for &n in &sums {
            let mut unit: Option<String> = None;
            for row in &table.rows {
                let cell = &row.cells[n];
                let bad = match &cell.content {
                    CellContent::Value { value: None, .. } => true,
                    CellContent::Blank => row.kind == RowKind::Data && !table.columns[n].optional,
                    _ => false,
                };
                if bad {
                    broken.insert(n);
                }
                let found = match cell.value() {
                    Some(Value::Money { currency, .. }) => currency,
                    Some(Value::Quantity { unit, .. }) => unit,
                    _ => continue,
                };
                match &unit {
                    None => unit = Some(found.clone()),
                    Some(first) if first != found => {
                        self.sink.add(
                            1604,
                            cell.span.start,
                            format!("This column has both {first} and {found}"),
                        );
                        broken.insert(n);
                        break;
                    }
                    _ => {}
                }
            }
        }

        let amount = |v: &Value| match v {
            Value::Money { amount, .. } => Some(amount.clone()),
            Value::Quantity { number, .. } => Some(number.clone()),
            Value::Number(d) => Some(d.clone()),
            _ => None,
        };
        let r_types: Vec<TypeName> = sums
            .iter()
            .map(|&n| types[n].as_ref().map_or(TypeName::Number, |r| r.ty))
            .collect();
        // Running sums: all data rows, and those since the last subtotal.
        let mut all: Vec<Option<Decimal>> = vec![None; sums.len()];
        let mut since = all.clone();
        let (mut rows, mut rows_since) = (0, 0);
        let has_sum = table.columns.iter().any(|c| c.sum);
        for (i, row) in table.rows.iter().enumerate() {
            if row.kind == RowKind::Data {
                rows += 1;
                rows_since += 1;
                for (k, &n) in sums.iter().enumerate() {
                    if let Some(v) = row.cells[n].value().and_then(amount) {
                        for total in [&mut all[k], &mut since[k]] {
                            *total = Some(match total {
                                Some(t) => t.add(&v),
                                None => v.clone(),
                            });
                        }
                    }
                }
                continue;
            }
            let at = row.cells[0].span.start;
            let total = row.kind == RowKind::Total;
            let count = if total { rows } else { rows_since };
            let wanted = if total { all.clone() } else { since.clone() };
            if !total {
                since.iter_mut().for_each(|s| *s = None);
                rows_since = 0;
            }
            if (total && i + 1 != table.rows.len()) || count == 0 || !has_sum {
                self.sink.add(
                    1606,
                    at,
                    "A total is the last row, and it needs data rows and a `sum` column",
                );
                continue;
            }
            for (n, cell) in row.cells.iter().enumerate().skip(1) {
                if !table.columns[n].sum && !cell.is_blank() {
                    self.sink
                        .add(1605, cell.span.start, "This cell must be blank");
                }
            }
            for (k, &n) in sums.iter().enumerate() {
                if broken.contains(&n) {
                    continue;
                }
                let cell = &row.cells[n];
                let found = cell.value().and_then(amount);
                match (&wanted[k], found) {
                    (None, None) => {}
                    (None, Some(_)) => self.sink.add(
                        1605,
                        cell.span.start,
                        "There is nothing to add, so this cell must be blank",
                    ),
                    (Some(_), None) => {
                        self.sink
                            .add(1605, cell.span.start, "This summed cell is blank");
                    }
                    (Some(sum), Some(found)) if *sum == found => {}
                    (Some(sum), Some(found)) => {
                        let unit = cell.value().map_or("", value::unit_of);
                        let spell = |d| value::spell(r_types[k], unit, d);
                        self.sink.add(
                            1602,
                            cell.span.start,
                            format!(
                                "The rows add up to {}, but the cell says {}",
                                spell(sum),
                                spell(&found)
                            ),
                        );
                    }
                }
            }
        }
    }

    /// A row that looks like a total but has no tag (SPEC 8.3).
    fn untagged(&mut self, table: &Table, types: &[Option<Resolved>]) {
        use TypeName::{Duration, Size};
        let money = |cell: &Cell| value::check(TypeName::Money, &cell.plain_text(), None).is_some();
        let has_money = table.rows.iter().any(|r| r.cells.iter().any(money));
        let numeric = types
            .iter()
            .flatten()
            .any(|r| r.ty.can_sum() || matches!(r.ty, Size | Duration));
        if !numeric && !has_money {
            return;
        }
        for row in table.rows.iter().filter(|r| r.kind == RowKind::Data) {
            for (n, cell) in row.cells.iter().enumerate() {
                let c = &table.columns[n];
                if n > 0 && c.ty.as_ref().is_some_and(|t| t.name != "text") {
                    continue;
                }
                if looks_like_total(&cell.plain_text(), n == 0, has_money) {
                    let at = cell.span.start;
                    let detail = "This row looks like a total but has no tag";
                    if self.untagged_warning {
                        self.sink.warn(1603, at, detail);
                    } else {
                        self.sink.add(1603, at, detail);
                    }
                }
            }
        }
    }
}

/// Whether a label reads as a total.
fn looks_like_total(text: &str, first_cell: bool, has_money: bool) -> bool {
    const WORDS: [&str; 19] = [
        "total",
        "totals",
        "grand total",
        "total amount",
        "total price",
        "total cost",
        "sum",
        "subtotal",
        "sub total",
        "sub-total",
        "jumlah",
        "jumlah total",
        "total jumlah",
        "total harga",
        "total biaya",
        "total keseluruhan",
        "subjumlah",
        "sub jumlah",
        "sub-jumlah",
    ];
    let lower = text.to_ascii_lowercase();
    let mut words = lower.split(' ').filter(|w| !w.is_empty());
    let joined = words.clone().collect::<Vec<_>>().join(" ");
    let label = joined.strip_suffix(':').unwrap_or(&joined).trim_end();
    if WORDS.contains(&label) {
        return true;
    }
    // In a table with money, the first word of a row is enough. Elsewhere
    // "Total users" is an ordinary label.
    if !first_cell || !has_money {
        return false;
    }
    let first = words.next().unwrap_or_default().trim_end_matches(':');
    matches!(first, "total" | "totals" | "subtotal" | "jumlah") || label.starts_with("grand total ")
}

/// The values of the `{enum}` sections of the document.
pub(crate) fn document_enums(blocks: &[Block]) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    let mut current: Option<String> = None;
    for block in blocks {
        if block.is_broken_heading() {
            current = None;
            continue;
        }
        match &block.kind {
            BlockKind::Heading(h) => {
                current = (h.tag.as_deref() == Some("enum")).then(|| plain_text(&h.content));
            }
            BlockKind::Table(t) => {
                let (Some(name), Some(column)) = (&current, t.column("value")) else {
                    continue;
                };
                let values = t
                    .rows
                    .iter()
                    .map(|r| r.cells[column].plain_text())
                    .collect();
                out.entry(name.clone()).or_insert(values);
            }
            _ => {}
        }
    }
    out
}

/// An `{enum}` section may not take the name of a list of the profile.
pub(crate) fn profile_enums(sections: &[Section], enums: &Enums, sink: &mut Sink) {
    let Some(profile) = enums.profile else {
        return;
    };
    for s in sections.iter().filter(|s| s.tag() == Some("enum")) {
        let name = plain_text(&s.heading.content);
        if profile.enums.contains_key(&name) {
            sink.add(
                1904,
                pos(s.block.span.start.line, 1),
                format!("The profile already has a list `{name}`. Use another name"),
            );
        }
    }
}

/// Values of the front matter.
pub(crate) fn front(front: &mut Front, enums: &Enums, sink: &mut Sink) {
    for field in &mut front.fields {
        let value_at = pos(
            field.span.start.line,
            field.span.end.column - field.raw.chars().count(),
        );
        let raw = field.raw.clone();
        let versioned = || {
            raw.split_once('@').is_some_and(|(name, version)| {
                value::is_slug(name)
                    && version
                        .split_once('.')
                        .is_some_and(|(a, b)| value::is_int(a) && value::is_int(b))
            })
        };
        let fits = |ok: bool| ok.then(|| Value::Text(raw.clone()));
        let mut list = None;
        let (value, known) = match field.key.as_str() {
            "format" => (fits(raw == "1"), Some("1")),
            "profile" | "theme" => (fits(versioned()), Some("name@version")),
            "title" => (fits(true), Some("text")),
            "lang" => (
                value::check(TypeName::Language, &raw, None),
                Some("language"),
            ),
            key => match enums.profile.and_then(|p| p.fields.get(key)) {
                Some((name, argument)) => {
                    list = argument.as_deref().and_then(|a| enums.get(a));
                    let value =
                        TypeName::from_name(name).and_then(|ty| check_value(ty, &raw, list));
                    (value, Some(name.as_str()))
                }
                None => (None, None),
            },
        };
        if let Some(kind) = known {
            if value.is_none() {
                let words = list.map(|l| l.values.as_slice());
                let hint = TypeName::from_name(kind).map(|ty| value::hint(ty, &raw, words));
                sink.add(
                    1502,
                    value_at,
                    format!(
                        "`{raw}` is not a right `{kind}`. {}",
                        hint.unwrap_or_default()
                    ),
                );
            }
        }
        field.value = value;
    }
}

/// Stage 3 on every block that is not broken.
pub(crate) fn values(document: &mut Document, enums: &Enums, sink: &mut Sink) -> Facts {
    let untagged_warning = enums.profile.is_some_and(|p| p.untagged_warning);
    let mut walk = Walk {
        enums,
        sink,
        facts: Facts::default(),
        untagged_warning,
        tagged: false,
        heading: false,
        cell: false,
        alone: false,
    };
    walk.blocks(&mut document.blocks, &mut None);
    walk.facts
}

/// Names, references and attached files (section 9).
pub(crate) fn names(facts: &Facts, blocks: &[Block], attachments: &[String], sink: &mut Sink) {
    let mut all = facts.names.clone();
    all.sort_by_key(|n| n.1);
    let mut seen = HashSet::new();
    for (name, at) in &all {
        if !seen.insert(name.as_str()) {
            sink.add(1701, *at, format!("`{name}` is used twice"));
        }
    }
    let mut used = HashSet::new();
    for (name, at) in &facts.refs {
        used.insert(name.as_str());
        if !seen.contains(name.as_str()) {
            sink.add(1702, *at, format!("Nothing is named `{name}`"));
        }
    }
    for (name, at) in &facts.terms {
        if !used.contains(name.as_str()) {
            sink.add(1703, *at, format!("The term `{name}` is never used"));
        }
    }
    let mut ids = HashSet::new();
    let mut keys: HashMap<&str, usize> = HashMap::new();
    for block in blocks {
        if let BlockKind::Heading(h) = &block.kind {
            match &h.id {
                Some(id) => {
                    ids.insert(id.as_str());
                }
                None => *keys.entry(h.key.as_str()).or_default() += 1,
            }
        }
    }
    for (key, at) in &facts.links {
        if !ids.contains(key.as_str()) && keys.get(key.as_str()) != Some(&1) {
            sink.add(1702, *at, format!("`#{key}` does not point at one section"));
        }
    }
    let mut cases: HashMap<String, HashSet<&str>> = HashMap::new();
    for file in attachments {
        cases
            .entry(file.to_ascii_lowercase())
            .or_default()
            .insert(file);
    }
    for (file, at) in &facts.files {
        let found = cases
            .get(&file.to_ascii_lowercase())
            .is_some_and(|set| set.len() == 1 && set.contains(file.as_str()));
        if !found {
            sink.add(1704, *at, format!("`{file}` is not attached"));
        }
    }
}

/// A line that starts a private key (SPEC 12.5, point 4).
pub(crate) fn private_keys(lines: &[crate::source::Line], sink: &mut Sink) {
    for (n, line) in lines.iter().enumerate() {
        let text: String = line.chars.iter().collect();
        let mut from = 0;
        while let Some(found) = text[from..].find("-----BEGIN ") {
            let start = from + found;
            let rest = &text[start + 11..];
            let words = rest
                .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' '))
                .unwrap_or(rest.len());
            if rest[..words].ends_with("PRIVATE KEY") && rest[words..].starts_with("-----") {
                let column = text[..start].chars().count() + 1;
                sink.add(1504, pos(n + 1, column), "The file holds a private key");
                break;
            }
            from = start + 1;
        }
    }
}
