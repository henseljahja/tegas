//! The check against an older version of a model (section 13.3, T1907).

use std::collections::{HashMap, HashSet};

use crate::diag::{Pos, Sink};
use crate::model::*;

struct Item<'a> {
    name: &'a str,
    number: Option<i64>,
    pos: Pos,
    number_pos: Pos,
}

struct Kind<'a> {
    heading: Pos,
    items: Vec<Item<'a>>,
    reserved: &'a Reserved,
}

fn fail(sink: &mut Sink, at: Pos, detail: String) {
    sink.add(1907, at, detail);
}

/// Numbers and names of one record or enum.
fn numbers(old: &Kind, new: &Kind, sink: &mut Sink) {
    let now: HashMap<&str, &Item> = new.items.iter().map(|i| (i.name, i)).collect();
    let mut by_number: HashMap<i64, &Item> = HashMap::new();
    for item in &new.items {
        if let Some(n) = item.number {
            by_number.insert(n, item);
        }
    }
    let kept = Ranges::new(new.reserved.numbers.iter().copied());
    let was_reserved = Ranges::new(old.reserved.numbers.iter().copied());
    // Reserved in the new version, or in use there.
    let used = new.items.iter().filter_map(|i| i.number).map(|n| (n, n));
    let covered = Ranges::new(new.reserved.numbers.iter().copied().chain(used));
    let old_names: HashSet<&str> = old.reserved.names.iter().map(String::as_str).collect();
    let new_names: HashSet<&str> = new.reserved.names.iter().map(String::as_str).collect();
    for was in &old.items {
        let found = now.get(was.name);
        if let (Some(n), Some(is)) = (was.number, found) {
            if is.number != Some(n) {
                let at = if is.number.is_some() {
                    is.number_pos
                } else {
                    new.heading
                };
                fail(sink, at, format!("`{}` had the number {n}", was.name));
            }
        }
        if let Some(other) = was.number.and_then(|n| by_number.get(&n)) {
            if other.name != was.name {
                fail(
                    sink,
                    other.number_pos,
                    format!("This number belonged to `{}`", was.name),
                );
            }
        }
        if found.is_none() {
            let gone_well = was
                .number
                .is_some_and(|n| kept.holds(n, n) || by_number.contains_key(&n));
            if !gone_well {
                fail(
                    sink,
                    new.heading,
                    format!("`{}` is gone and its number is not reserved", was.name),
                );
            }
        }
    }
    for is in &new.items {
        if let Some(n) = is.number {
            if was_reserved.holds(n, n) {
                fail(sink, is.number_pos, format!("The number {n} was reserved"));
            }
        }
        if old_names.contains(is.name) {
            fail(sink, is.pos, format!("The name `{}` was reserved", is.name));
        }
    }
    for &(a, b) in &old.reserved.numbers {
        if !covered.holds(a, b) {
            fail(
                sink,
                new.heading,
                format!("The reserved number {a} is free again"),
            );
        }
    }
    for name in &old.reserved.names {
        if !new_names.contains(name.as_str()) && !now.contains_key(name.as_str()) {
            fail(
                sink,
                new.heading,
                format!("The reserved name `{name}` is free again"),
            );
        }
    }
}

fn record_kind(r: &Record) -> Kind<'_> {
    Kind {
        heading: r.pos,
        items: r
            .fields
            .iter()
            .map(|f| Item {
                name: &f.name,
                number: f.number,
                pos: f.pos,
                number_pos: f.number_pos,
            })
            .collect(),
        reserved: &r.reserved,
    }
}

fn enum_kind(e: &EnumDef) -> Kind<'_> {
    Kind {
        heading: e.pos,
        items: e
            .values
            .iter()
            .map(|v| Item {
                name: &v.value,
                number: v.number,
                pos: v.pos,
                number_pos: v.number_pos,
            })
            .collect(),
        reserved: &e.reserved,
    }
}

/// A blank `wire` counts as the default of its type (TARGETS 10.1).
fn wire(f: &Field) -> &str {
    f.wire.as_deref().unwrap_or(match f.ty.name.as_str() {
        "count" | "number" | "enum" | "record" => "",
        "port" => "uint32",
        "bool" => "bool",
        _ => "string",
    })
}

/// The records that a request of the old version holds.
fn requested(old: &Model) -> HashSet<&str> {
    let mut queue: Vec<&str> = Vec::new();
    let operations = old.operations.iter();
    queue.extend(operations.flat_map(|o| {
        o.request
            .iter()
            .filter(|r| r.ty.name == "record")
            .filter_map(|r| r.ty.argument.as_deref())
    }));
    queue.extend(
        old.services
            .iter()
            .flat_map(|s| s.methods.iter().filter_map(|m| m.request.record.as_deref())),
    );
    let records: HashMap<&str, &Record> =
        old.records.iter().map(|r| (r.name.as_str(), r)).collect();
    let mut out = HashSet::new();
    while let Some(name) = queue.pop() {
        if !out.insert(name) {
            continue;
        }
        if let Some(r) = records.get(name) {
            queue.extend(
                r.fields
                    .iter()
                    .filter(|f| f.ty.name == "record")
                    .filter_map(|f| f.ty.argument.as_deref()),
            );
        }
    }
    out
}

fn by_name<'a, T>(items: &'a [T], name: impl Fn(&'a T) -> &'a str) -> HashMap<&'a str, &'a T> {
    items.iter().map(|i| (name(i), i)).collect()
}

fn gone(sink: &mut Sink, name: &str) {
    fail(sink, WHOLE, format!("`{name}` is gone"));
}

fn operation(old: &Operation, new: &Operation, sink: &mut Sink) {
    if old.method != new.method || old.path != new.path {
        fail(sink, new.pos, "The method or the path changed".into());
    }
    let parameters: HashMap<(&str, &str), &Parameter> = new
        .parameters
        .iter()
        .map(|p| ((p.location.as_str(), p.name.as_str()), p))
        .collect();
    for was in &old.parameters {
        match parameters.get(&(was.location.as_str(), was.name.as_str())) {
            None => fail(
                sink,
                new.pos,
                format!("The parameter `{}` is gone", was.name),
            ),
            Some(is) => {
                if is.ty != was.ty {
                    fail(sink, is.pos, format!("`{}` has another type", was.name));
                }
                if is.presence == "required" && was.presence != "required" {
                    fail(sink, is.pos, format!("`{}` became required", was.name));
                }
            }
        }
    }
    let known: HashSet<(&str, &str)> = old
        .parameters
        .iter()
        .map(|p| (p.location.as_str(), p.name.as_str()))
        .collect();
    for is in &new.parameters {
        if is.presence == "required" && !known.contains(&(is.location.as_str(), is.name.as_str())) {
            fail(sink, is.pos, format!("`{}` is new and required", is.name));
        }
    }
    let requests = by_name(&new.request, |r| r.media_type.as_str());
    for was in &old.request {
        match requests.get(was.media_type.as_str()) {
            None => fail(sink, new.pos, "A media type of the request is gone".into()),
            Some(is) => {
                if is.ty != was.ty {
                    fail(sink, is.pos, "The request has another type".into());
                }
                if is.presence == "required" && was.presence != "required" {
                    fail(sink, is.pos, "The request became required".into());
                }
            }
        }
    }
    let responses: HashMap<(u16, Option<&str>), &Response> = new
        .responses
        .iter()
        .map(|r| ((r.status, r.media_type.as_deref()), r))
        .collect();
    for was in &old.responses {
        match responses.get(&(was.status, was.media_type.as_deref())) {
            None => fail(
                sink,
                new.pos,
                format!("The response {} is gone", was.status),
            ),
            Some(is) => {
                if is.ty != was.ty {
                    fail(sink, is.pos, "The response has another type".into());
                }
            }
        }
    }
}

pub(crate) fn check(old: &Model, new: &Model, sink: &mut Sink) {
    let records = by_name(&new.records, |r| r.name.as_str());
    let requested = requested(old);
    for was in &old.records {
        let Some(is) = records.get(was.name.as_str()) else {
            gone(sink, &was.name);
            continue;
        };
        numbers(&record_kind(was), &record_kind(is), sink);
        let fields = by_name(&was.fields, |f| f.name.as_str());
        let in_request = requested.contains(was.name.as_str());
        for field in &is.fields {
            let before = fields.get(field.name.as_str());
            if let Some(before) = before {
                if before.ty != field.ty
                    || before.oneof != field.oneof
                    || wire(before) != wire(field)
                {
                    fail(
                        sink,
                        field.pos,
                        format!("`{}` changed its type", field.name),
                    );
                }
            }
            let needed = |p: &str| p == "required" || p == "nullable";
            if in_request && needed(&field.presence) && before.is_none_or(|b| !needed(&b.presence))
            {
                fail(
                    sink,
                    field.pos,
                    format!("Old requests do not send `{}`", field.name),
                );
            }
        }
    }
    let enums = by_name(&new.enums, |e| e.name.as_str());
    for was in &old.enums {
        match enums.get(was.name.as_str()) {
            None => gone(sink, &was.name),
            Some(is) => numbers(&enum_kind(was), &enum_kind(is), sink),
        }
    }
    let operations = by_name(&new.operations, |o| o.name.as_str());
    for was in &old.operations {
        match operations.get(was.name.as_str()) {
            None => gone(sink, &was.name),
            Some(is) => operation(was, is, sink),
        }
    }
    let services = by_name(&new.services, |s| s.name.as_str());
    for was in &old.services {
        let Some(is) = services.get(was.name.as_str()) else {
            gone(sink, &was.name);
            continue;
        };
        let methods = by_name(&is.methods, |m| m.name.as_str());
        for method in &was.methods {
            match methods.get(method.name.as_str()) {
                None => fail(
                    sink,
                    is.pos,
                    format!("The method `{}` is gone", method.name),
                ),
                Some(now) => {
                    if now.request != method.request || now.response != method.response {
                        fail(
                            sink,
                            now.pos,
                            format!("`{}` has another request or response", method.name),
                        );
                    }
                }
            }
        }
    }
}
