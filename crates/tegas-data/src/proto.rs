//! Protocol buffers (TARGETS 10).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use tegas_core::model::{Field, Message, Model, Record, Reserved};

use crate::{stop, stop_unless, ExportError, Loss, Request};

const SCALARS: [&str; 15] = [
    "double", "float", "int32", "int64", "uint32", "uint64", "sint32", "sint64", "fixed32",
    "fixed64", "sfixed32", "sfixed64", "bool", "string", "bytes",
];

/// Words that do not read as a type where a type is expected.
const KEYWORDS: [&str; 13] = [
    "enum",
    "extend",
    "extensions",
    "group",
    "map",
    "message",
    "oneof",
    "option",
    "optional",
    "repeated",
    "required",
    "reserved",
    "stream",
];

/// `letter / "_"`, then letters, digits and `_`.
fn identifier(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `OrderStatus` is `ORDER_STATUS`.
fn prefix(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()) {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
        before = c;
    }
    out.replace('-', "_")
}

fn value_name(prefix: &str, value: &str) -> String {
    let value = value.to_ascii_uppercase().replace(['-', '.'], "_");
    if value.starts_with(&format!("{prefix}_")) {
        value
    } else {
        format!("{prefix}_{value}")
    }
}

/// What a compiler compares between the values of one enum: the name without
/// the prefix, in camel case.
fn camel(prefix: &str, name: &str) -> String {
    let rest = name
        .strip_prefix(prefix)
        .map(|r| r.trim_start_matches('_'))
        .filter(|r| !r.is_empty())
        .unwrap_or(name);
    let mut out = String::new();
    let mut upper = true;
    for c in rest.chars() {
        if c == '_' {
            upper = true;
            continue;
        }
        out.push(if upper {
            c.to_ascii_uppercase()
        } else {
            c.to_ascii_lowercase()
        });
        upper = false;
    }
    out
}

/// The name of a field in the JSON form of protocol buffers.
fn json_name(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        }
    }
    out
}

fn name(name: &str) -> Result<&str, ExportError> {
    if name.contains('-') {
        return stop(format!(
            "`{name}` holds a `-`, which protocol buffers do not allow in a name. Rename it."
        ));
    }
    Ok(name)
}

/// A name at the top of the file. Enum values are there too.
fn claim(names: &mut HashSet<String>, name: &str) -> Result<(), ExportError> {
    if !names.insert(name.to_string()) {
        return stop(format!(
            "Two parts of the file would have the name `{name}`. Values of all enums share one set of names with the types. Rename one."
        ));
    }
    Ok(())
}

fn comment(out: &mut String, note: Option<&str>) {
    if let Some(note) = note {
        let _ = writeln!(out, "  // {}", note.replace(['\n', '\r'], " "));
    }
}

fn reserved(
    out: &mut String,
    reserved: &Reserved,
    max: i64,
    prefix: Option<&str>,
) -> Result<(), ExportError> {
    // Ranges that share a number are joined, at the place of the first.
    let mut ranges: Vec<(i64, i64)> = Vec::new();
    for &(mut a, mut b) in &reserved.numbers {
        let mut place = ranges.len();
        let mut i = 0;
        while i < ranges.len() {
            let (c, d) = ranges[i];
            if a <= d && c <= b {
                (a, b) = (a.min(c), b.max(d));
                place = place.min(i);
                ranges.remove(i);
            } else {
                i += 1;
            }
        }
        ranges.insert(place.min(ranges.len()), (a, b));
    }
    let numbers: Vec<String> = ranges
        .iter()
        .map(|&(a, b)| {
            if a == b {
                a.to_string()
            } else if b == max {
                format!("{a} to max")
            } else {
                format!("{a} to {b}")
            }
        })
        .collect();
    if !numbers.is_empty() {
        let _ = writeln!(out, "  reserved {};", numbers.join(", "));
    }
    let mut names: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for n in &reserved.names {
        let n = match prefix {
            Some(p) => value_name(p, n),
            None => n.clone(),
        };
        if !identifier(&n) {
            return stop(format!(
                "The reserved name `{n}` is not a name in protocol buffers. Use letters, digits and `_`."
            ));
        }
        if seen.insert(n.clone()) {
            names.push(format!("\"{n}\""));
        }
    }
    if !names.is_empty() {
        let _ = writeln!(out, "  reserved {};", names.join(", "));
    }
    Ok(())
}

/// The protocol buffer type of one value of a field.
fn scalar<'f>(field: &'f Field, at: &str) -> Result<&'f str, ExportError> {
    if let Some(argument) = &field.ty.argument {
        return name(argument);
    }
    if let Some(wire) = &field.wire {
        return Ok(wire);
    }
    match field.ty.name.as_str() {
        "count" | "number" => stop(format!(
            "`{at}` needs a `wire` type, such as `int64` or `string`. The width is not guessed."
        )),
        "port" => Ok("uint32"),
        "bool" => Ok("bool"),
        _ => Ok("string"),
    }
}

/// The lines of one field, without the place in a `oneof`.
fn field(f: &Field, at: &str, request: &Request, oneof: bool) -> Result<String, ExportError> {
    let mut out = String::new();
    comment(&mut out, f.note.as_deref());
    let mut facts = Vec::new();
    if f.presence == "required" {
        facts.push("required".to_string());
    }
    let limits = limits_text(f);
    if !limits.is_empty() {
        facts.push(format!("limits: {limits}"));
    }
    if let Some(default) = &f.default {
        facts.push(format!("default: {default}"));
    }
    if !facts.is_empty() {
        comment(&mut out, Some(&facts.join("; ")));
    }
    let nullable = f.presence.ends_with("nullable");
    if nullable && !request.allows(Loss::Nullable) {
        return stop_unless(
            format!("`{at}` may be null, and protocol buffers cannot say this."),
            Loss::Nullable,
        );
    }
    let ty = scalar(f, at)?;
    let ty = if f.ty.map {
        format!("map<string, {ty}>")
    } else {
        ty.to_string()
    };
    let label = if f.ty.list {
        if f.ty.map {
            return stop(format!("`{at}` is a list of maps, which is not possible."));
        }
        "repeated "
    } else if !f.ty.map && !oneof && (f.presence.starts_with("optional") || nullable) {
        "optional "
    } else {
        ""
    };
    let Some(number) = f.number else {
        return stop(format!(
            "`{at}` has no number. Protocol buffers need the column `number`."
        ));
    };
    let field_name = name(&f.name)?;
    let _ = write!(out, "  {label}{ty} {field_name} = {number}");
    if json_name(field_name) != field_name {
        let _ = write!(out, " [json_name = \"{field_name}\"]");
    }
    out.push_str(";\n");
    Ok(out)
}

/// The limits as they are written in the document.
fn limits_text(f: &Field) -> String {
    let l = &f.limits;
    let currency = (!l.currency.is_empty()).then(|| l.currency.join(" "));
    [
        ("min", &l.min),
        ("max", &l.max),
        ("currency", &currency),
        ("min-length", &l.min_length),
        ("max-length", &l.max_length),
        ("min-items", &l.min_items),
        ("max-items", &l.max_items),
        ("pattern", &l.pattern),
    ]
    .iter()
    .filter_map(|(word, v)| v.as_ref().map(|v| format!("{word} {v}")))
    .collect::<Vec<_>>()
    .join("; ")
}

fn message(record: &Record, request: &Request) -> Result<String, ExportError> {
    let mut json_names: HashMap<String, &str> = HashMap::new();
    let mut groups: Vec<&str> = Vec::new();
    for f in &record.fields {
        if let Some(other) =
            json_names.insert(f.name.replace('_', "").to_ascii_lowercase(), &f.name)
        {
            return stop(format!(
                "`{}`: the fields `{other}` and `{}` are one name in JSON.",
                record.name, f.name
            ));
        }
        if let Some(group) = f.oneof.as_deref() {
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
    }
    // A field with the name of a type would hide that type.
    for f in &record.fields {
        let taken = record
            .fields
            .iter()
            .any(|x| x.ty.argument.as_deref() == Some(&f.name))
            || groups.iter().any(|g| {
                record
                    .fields
                    .iter()
                    .any(|x| x.ty.argument.as_deref() == Some(*g))
            });
        if taken {
            return stop(format!(
                "`{}`: a field or group has the name of a type that the message uses. Rename it.",
                record.name
            ));
        }
        if groups.contains(&f.name.as_str()) {
            return stop(format!(
                "`{}`: a `oneof` group has the name of the field `{}`.",
                record.name, f.name
            ));
        }
    }
    let mut out = format!("message {} {{\n", record.name);
    let mut written: HashSet<&str> = HashSet::new();
    for f in &record.fields {
        let at = format!("{}.{}", record.name, f.name);
        let Some(group) = f.oneof.as_deref() else {
            out.push_str(&field(f, &at, request, false)?);
            continue;
        };
        if !written.insert(group) {
            continue;
        }
        if !identifier(group) {
            return stop(format!(
                "`{}`: `{group}` is not a name for a `oneof` group. Use letters, digits and `_`, not starting with a digit.",
                record.name
            ));
        }
        let _ = writeln!(out, "  oneof {group} {{");
        for member in record
            .fields
            .iter()
            .filter(|m| m.oneof.as_deref() == Some(group))
        {
            let at = format!("{}.{}", record.name, member.name);
            for line in field(member, &at, request, true)?.lines() {
                let _ = writeln!(out, "  {line}");
            }
        }
        out.push_str("  }\n");
    }
    reserved(&mut out, &record.reserved, 536_870_911, None)?;
    out.push_str("}\n");
    Ok(out)
}

fn end(m: &Message, empty: &mut bool) -> Result<String, ExportError> {
    let ty = match &m.record {
        Some(record) => name(record)?,
        None => {
            *empty = true;
            "google.protobuf.Empty"
        }
    };
    let stream = if m.stream { "stream " } else { "" };
    Ok(format!("{stream}{ty}"))
}

pub(crate) fn proto(model: &Model, request: &Request) -> Result<String, ExportError> {
    let Some(package) = model.api.as_ref().and_then(|a| a.package.as_deref()) else {
        return stop("Protocol buffers need `package` in the `{api}` section.");
    };
    if !model.operations.is_empty() && !request.allows(Loss::Operations) {
        return stop_unless(
            format!(
                "A proto file has no place for the HTTP operation `{}`.",
                model.operations[0].name
            ),
            Loss::Operations,
        );
    }
    let mut names = HashSet::new();
    let mut blocks = Vec::new();
    for e in &model.enums {
        claim(&mut names, name(&e.name)?)?;
        if e.values.is_empty() {
            return stop(format!(
                "The enum `{}` has no values. Protocol buffers need at least one.",
                e.name
            ));
        }
        let prefix = prefix(&e.name);
        let mut out = format!("enum {} {{\n", e.name);
        let mut camels: HashMap<String, String> = HashMap::new();
        for v in &e.values {
            let value = value_name(&prefix, &v.value);
            claim(&mut names, &value)?;
            if let Some(other) = camels.insert(camel(&prefix, &value), value.clone()) {
                return stop(format!(
                    "`{}`: the values `{other}` and `{value}` are one name to a protocol buffer compiler. Rename one.",
                    e.name
                ));
            }
            let Some(number) = v.number else {
                return stop(format!(
                    "The enum `{}` has no numbers. Protocol buffers need the column `number`.",
                    e.name
                ));
            };
            comment(&mut out, v.note.as_deref());
            let _ = writeln!(out, "  {value} = {number};");
        }
        reserved(&mut out, &e.reserved, i64::from(i32::MAX), Some(&prefix))?;
        out.push_str("}\n");
        blocks.push(out);
    }
    for r in &model.records {
        claim(&mut names, name(&r.name)?)?;
        // An enum of the profile has no numbers.
        if let Some(f) = r.fields.iter().find(|f| {
            f.ty.name == "enum"
                && !model
                    .enums
                    .iter()
                    .any(|e| Some(&e.name) == f.ty.argument.as_ref())
        }) {
            return stop(format!(
                "`{}.{}` uses an enum of the profile, which has no numbers. Give the enum its own section.",
                r.name, f.name
            ));
        }
        blocks.push(message(r, request)?);
    }
    let mut empty = false;
    for s in &model.services {
        claim(&mut names, name(&s.name)?)?;
        let mut out = format!("service {} {{\n", s.name);
        for m in &s.methods {
            comment(&mut out, m.note.as_deref());
            let request = end(&m.request, &mut empty)?;
            let response = end(&m.response, &mut empty)?;
            let _ = writeln!(
                out,
                "  rpc {}({request}) returns ({response});",
                name(&m.name)?
            );
        }
        out.push_str("}\n");
        blocks.push(out);
    }
    if let Some(taken) = SCALARS.iter().find(|s| names.contains(**s)) {
        return stop(format!(
            "`{taken}` is a type of protocol buffers. Rename it."
        ));
    }
    let types = model.enums.iter().map(|e| &e.name);
    if let Some(taken) = types
        .chain(model.records.iter().map(|r| &r.name))
        .find(|n| KEYWORDS.contains(&n.as_str()))
    {
        return stop(format!(
            "`{taken}` is a word of protocol buffers, so it cannot name a type. Rename it."
        ));
    }
    let mut out = format!("syntax = \"proto3\";\n\npackage {package};\n");
    if empty {
        out.push_str("\nimport \"google/protobuf/empty.proto\";\n");
    }
    for block in blocks {
        out.push('\n');
        out.push_str(&block);
    }
    Ok(out)
}
