//! OpenAPI 3.1 and JSON Schema 2020-12 (TARGETS 9).

use std::collections::{HashMap, HashSet};

use tegas_core::json::Json;
use tegas_core::model::{Field, Limits, Model, Operation, Record, TypeRef};

use crate::values::number_fault;
use crate::{stop, stop_unless, write, ExportError, Loss, Request, Target};

/// The members of a JSON object, in the order in which they are added.
#[derive(Default)]
struct Object(Vec<(String, Json)>);

impl Object {
    fn add(&mut self, name: &str, value: Json) {
        self.0.push((name.to_string(), value));
    }

    fn text(&mut self, name: &str, value: impl Into<String>) {
        self.add(name, Json::String(value.into()));
    }

    fn some(&mut self, name: &str, value: Option<&str>) {
        if let Some(v) = value {
            self.text(name, v);
        }
    }

    fn done(self) -> Json {
        Json::Object(self.0)
    }
}

fn number(text: &str, at: &str) -> Result<Json, ExportError> {
    match number_fault(text, true) {
        Some(fault) => stop(format!("`{at}`: the number {text} {fault}.")),
        None => Ok(Json::Number(text.to_string())),
    }
}

/// A `pattern` as JSON Schema reads it: the whole text, with ASCII classes.
fn pattern(regex: &str, at: &str) -> Result<String, ExportError> {
    let mut out = String::from("^(?:");
    let mut chars = regex.chars();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(e) = chars.next() else { break };
                let set = match e.to_ascii_lowercase() {
                    'd' => "0-9",
                    'w' => "0-9A-Za-z_",
                    's' => " \\t\\n\\r",
                    _ => {
                        out.push('\\');
                        out.push(e);
                        continue;
                    }
                };
                match (in_class, e.is_ascii_uppercase()) {
                    (false, false) => out.push_str(&format!("[{set}]")),
                    (false, true) => out.push_str(&format!("[^{set}]")),
                    (true, false) => out.push_str(set),
                    (true, true) => {
                        return stop(format!(
                            "`{at}`: `\\{e}` inside `[...]` has no form in a JSON Schema pattern."
                        ))
                    }
                }
            }
            '[' => {
                in_class = true;
                out.push(c);
            }
            ']' => {
                in_class = false;
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push_str(")$");
    Ok(out)
}

/// The limits that have no keyword, as they are written in the document.
fn written_limits(limits: &Limits) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(v) = &limits.min {
        parts.push(format!("min {v}"));
    }
    if let Some(v) = &limits.max {
        parts.push(format!("max {v}"));
    }
    if !limits.currency.is_empty() {
        parts.push(format!("currency {}", limits.currency.join(" ")));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// A 64-bit count is a string, unless its limits keep it safe for every
/// JSON reader.
fn long_count(ty: &str, wire: Option<&str>, limits: &Limits) -> bool {
    let long = matches!(
        wire,
        Some("int64" | "uint64" | "sint64" | "fixed64" | "sfixed64")
    );
    let safe = |l: &Option<String>| l.as_ref().is_some_and(|v| number_fault(v, true).is_none());
    ty == "count" && long && !(safe(&limits.min) && safe(&limits.max))
}

struct Maker<'a> {
    model: &'a Model,
    /// The enum lists of the profile.
    profile_enums: HashMap<String, Vec<String>>,
    /// Where a `$ref` points.
    base: &'static str,
    /// The record that is the whole schema, for `json-schema`.
    root: Option<&'a str>,
    /// The records and enums that a `$ref` points at.
    used: Vec<(bool, String)>,
    seen: HashSet<(bool, String)>,
}

struct Typed<'v> {
    ty: &'v TypeRef,
    wire: Option<&'v str>,
    limits: &'v Limits,
    default: Option<&'v str>,
    note: Option<&'v str>,
    nullable: bool,
}

impl<'a> Maker<'a> {
    fn new(report: &tegas_core::Report, model: &'a Model, base: &'static str) -> Maker<'a> {
        Maker {
            model,
            profile_enums: report
                .profile
                .as_ref()
                .map(|p| p.enums.clone())
                .unwrap_or_default(),
            base,
            root: None,
            used: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn reference(&mut self, is_record: bool, name: &str) -> Json {
        let target = if self.root == Some(name) && is_record {
            "#".to_string()
        } else {
            let key = (is_record, name.to_string());
            if self.seen.insert(key.clone()) {
                self.used.push(key);
            }
            format!("{}{name}", self.base)
        };
        Json::Object(vec![("$ref".into(), Json::String(target))])
    }

    /// The schema of one item, without the list or map around it.
    fn item(&mut self, v: &Typed, at: &str) -> Result<Object, ExportError> {
        let mut o = Object::default();
        let ty = v.ty.name.as_str();
        let name = v.ty.argument.as_deref().unwrap_or_default();
        if ty == "record" || ty == "enum" {
            let Json::Object(members) = self.reference(ty == "record", name) else {
                return Ok(o);
            };
            o.0 = members;
            return Ok(o);
        }
        let long = long_count(ty, v.wire, v.limits);
        let kind = match ty {
            "count" if long => "string",
            "count" | "port" => "integer",
            "number" => "number",
            "bool" => "boolean",
            _ => "string",
        };
        o.text("type", kind);
        match ty {
            "date" => o.text("format", "date"),
            "datetime" => o.text("format", "date-time"),
            "uuid" => o.text("format", "uuid"),
            "email" => o.text("format", "email"),
            "url" => o.text("format", "uri"),
            "text" | "count" | "port" | "number" | "bool" => {}
            _ => o.text("x-tegas-type", ty),
        }
        if long {
            o.text("pattern", "^(?:0|-?[1-9][0-9]*)$");
        }
        let limits = v.limits;
        if kind == "integer" || kind == "number" {
            let port = (ty == "port").then_some(("1", "65535"));
            let min = limits.min.as_deref().or(port.map(|p| p.0));
            let max = limits.max.as_deref().or(port.map(|p| p.1));
            if let Some(min) = min {
                o.add("minimum", number(min, at)?);
            }
            if let Some(max) = max {
                o.add("maximum", number(max, at)?);
            }
        } else if let Some(text) = written_limits(limits) {
            o.text("x-tegas-limits", text);
        }
        if let Some(n) = &limits.min_length {
            o.add("minLength", number(n, at)?);
        }
        if let Some(n) = &limits.max_length {
            o.add("maxLength", number(n, at)?);
        }
        if let Some(p) = &limits.pattern {
            o.text("pattern", pattern(p, at)?);
        }
        Ok(o)
    }

    fn schema(&mut self, v: &Typed, at: &str) -> Result<Json, ExportError> {
        let item = self.item(v, at)?;
        let mut o = if v.ty.list || v.ty.map {
            let (kind, inner, min, max) = if v.ty.list {
                ("array", "items", "minItems", "maxItems")
            } else {
                (
                    "object",
                    "additionalProperties",
                    "minProperties",
                    "maxProperties",
                )
            };
            let mut o = Object::default();
            o.text("type", kind);
            o.add(inner, item.done());
            if let Some(n) = &v.limits.min_items {
                o.add(min, number(n, at)?);
            }
            if let Some(n) = &v.limits.max_items {
                o.add(max, number(n, at)?);
            }
            o
        } else {
            item
        };
        if v.nullable {
            match o.0.iter_mut().find(|m| m.0 == "type") {
                Some(member) => {
                    let ty = std::mem::replace(&mut member.1, Json::Null);
                    member.1 = Json::Array(vec![ty, Json::str("null")]);
                }
                None => {
                    let null = Json::Object(vec![("type".into(), Json::str("null"))]);
                    let either = Json::Array(vec![o.done(), null]);
                    o = Object::default();
                    o.add("anyOf", either);
                }
            }
        }
        if let Some(default) = v.default {
            let long = long_count(&v.ty.name, v.wire, v.limits);
            let value = match v.ty.name.as_str() {
                "count" if long => Json::str(default),
                "count" | "port" | "number" => number(default, at)?,
                "bool" => Json::Bool(default == "true"),
                _ => Json::str(default),
            };
            o.add("default", value);
        }
        o.some("description", v.note);
        Ok(o.done())
    }

    fn plain(&mut self, ty: &TypeRef, at: &str) -> Result<Json, ExportError> {
        let limits = Limits::default();
        let value = Typed {
            ty,
            wire: None,
            limits: &limits,
            default: None,
            note: None,
            nullable: false,
        };
        self.schema(&value, at)
    }

    fn record(&mut self, record: &Record) -> Result<Object, ExportError> {
        let mut o = Object::default();
        o.text("type", "object");
        let required: Vec<Json> = record
            .fields
            .iter()
            .filter(|f| matches!(f.presence.as_str(), "required" | "nullable"))
            .map(|f| Json::str(f.name.as_str()))
            .collect();
        if !required.is_empty() {
            o.add("required", Json::Array(required));
        }
        let mut pairs = Vec::new();
        for (i, a) in record.fields.iter().enumerate() {
            for b in record.fields[i + 1..]
                .iter()
                .filter(|b| a.oneof.is_some() && b.oneof == a.oneof)
            {
                let both = Json::Array(vec![Json::str(a.name.as_str()), Json::str(&*b.name)]);
                let has = Json::Object(vec![("required".into(), both)]);
                pairs.push(Json::Object(vec![("not".into(), has)]));
            }
        }
        if !pairs.is_empty() {
            o.add("allOf", Json::Array(pairs));
        }
        let mut properties = Object::default();
        for f in &record.fields {
            properties.add(
                &f.name,
                self.field(f, &format!("{}.{}", record.name, f.name))?,
            );
        }
        o.add("properties", properties.done());
        Ok(o)
    }

    fn field(&mut self, f: &Field, at: &str) -> Result<Json, ExportError> {
        let value = Typed {
            ty: &f.ty,
            wire: f.wire.as_deref(),
            limits: &f.limits,
            default: f.default.as_deref(),
            note: f.note.as_deref(),
            nullable: f.presence.ends_with("nullable"),
        };
        self.schema(&value, at)
    }

    fn enumeration(&self, name: &str) -> Result<Json, ExportError> {
        let values: Vec<String> = match self.model.enums.iter().find(|e| e.name == name) {
            Some(e) => e.values.iter().map(|v| v.value.clone()).collect(),
            None => match self.profile_enums.get(name) {
                Some(values) => values.clone(),
                None => return stop(format!("There is no enum `{name}`.")),
            },
        };
        let mut o = Object::default();
        o.text("type", "string");
        o.add(
            "enum",
            Json::Array(values.into_iter().map(Json::String).collect()),
        );
        Ok(o.done())
    }

    fn record_named(&self, name: &str) -> Result<&'a Record, ExportError> {
        match self.model.records.iter().find(|r| r.name == name) {
            Some(r) => Ok(r),
            None => stop(format!("There is no record `{name}`.")),
        }
    }

    fn definition(&mut self, is_record: bool, name: &str) -> Result<Json, ExportError> {
        if is_record {
            let record = self.record_named(name)?;
            Ok(self.record(record)?.done())
        } else {
            self.enumeration(name)
        }
    }

    fn operation(&mut self, op: &Operation) -> Result<(Json, Option<(String, Json)>), ExportError> {
        let name = &op.name;
        let mut o = Object::default();
        o.text("operationId", name.as_str());
        o.some("summary", op.summary.as_deref());
        if op.deprecated == Some(true) {
            o.add("deprecated", Json::Bool(true));
        }
        let Some(auth) = &op.auth else {
            return stop(format!(
                "`{name}` has no `auth`, so the file would look open to anyone. Write `auth: none` if it is."
            ));
        };
        let (scheme_name, scheme) = security(auth);
        let requirement = scheme
            .as_ref()
            .map(|_| Json::Object(vec![(scheme_name.clone(), Json::Array(Vec::new()))]));
        o.add("security", Json::Array(requirement.into_iter().collect()));

        let mut parameters = Vec::new();
        for p in &op.parameters {
            let ignored = ["accept", "content-type", "authorization"];
            if p.location == "header" && ignored.iter().any(|h| p.name.eq_ignore_ascii_case(h)) {
                return stop(format!(
                    "`{name}`: OpenAPI ignores a header parameter named `{}`. Say this with `auth` or a media type.",
                    p.name
                ));
            }
            let mut m = Object::default();
            m.text("name", p.name.as_str());
            m.text("in", p.location.as_str());
            m.add("required", Json::Bool(p.presence == "required"));
            m.some("description", p.note.as_deref());
            let value = Typed {
                ty: &p.ty,
                wire: None,
                limits: &p.limits,
                default: p.default.as_deref(),
                note: None,
                nullable: false,
            };
            m.add(
                "schema",
                self.schema(&value, &format!("{name}.{}", p.name))?,
            );
            parameters.push(m.done());
        }
        if !parameters.is_empty() {
            o.add("parameters", Json::Array(parameters));
        }

        if let Some(first) = op.request.first() {
            if op.request.iter().any(|r| r.presence != first.presence) {
                return stop(format!(
                    "`{name}`: OpenAPI has one `required` for all request media types. Give every request row the same presence."
                ));
            }
            let mut content = Object::default();
            for r in &op.request {
                let schema = self.plain(&r.ty, name)?;
                content.add(&r.media_type, media(schema));
            }
            let mut body = Object::default();
            body.add("required", Json::Bool(first.presence == "required"));
            body.add("content", content.done());
            o.add("requestBody", body.done());
        }

        let mut responses = Object::default();
        let mut done = HashSet::new();
        for r in &op.responses {
            if !done.insert(r.status) {
                continue;
            }
            let rows = || op.responses.iter().filter(|x| x.status == r.status);
            let notes: Vec<&str> = rows().filter_map(|x| x.note.as_deref()).collect();
            let description = if notes.is_empty() {
                format!("Status {}", r.status)
            } else {
                notes.join("; ")
            };
            let mut content = Object::default();
            for row in rows() {
                if let (Some(media_type), Some(ty)) = (&row.media_type, &row.ty) {
                    let schema = self.plain(ty, name)?;
                    content.add(media_type, media(schema));
                }
            }
            let mut m = Object::default();
            m.text("description", description);
            if !content.0.is_empty() {
                m.add("content", content.done());
            }
            responses.add(&r.status.to_string(), m.done());
        }
        for e in &op.errors {
            if !done.insert(e.status) {
                continue;
            }
            let rows = || op.errors.iter().filter(|x| x.status == e.status);
            let description: Vec<String> = rows()
                .map(|x| match &x.note {
                    Some(note) => format!("{}: {note}", x.code),
                    None => x.code.clone(),
                })
                .collect();
            let mut types: Vec<&TypeRef> = Vec::new();
            for ty in rows().filter_map(|x| x.ty.as_ref()) {
                if !types.contains(&ty) {
                    types.push(ty);
                }
            }
            let mut schemas = Vec::new();
            for ty in types {
                schemas.push(self.plain(ty, name)?);
            }
            let mut m = Object::default();
            m.text("description", description.join("; "));
            let schema = match schemas.len() {
                0 => None,
                1 => schemas.pop(),
                _ => Some(Json::Object(vec![("oneOf".into(), Json::Array(schemas))])),
            };
            if let Some(schema) = schema {
                let mut content = Object::default();
                content.add("application/json", media(schema));
                m.add("content", content.done());
            }
            responses.add(&e.status.to_string(), m.done());
        }
        o.add("responses", responses.done());
        Ok((o.done(), scheme.map(|s| (scheme_name, s))))
    }
}

fn media(schema: Json) -> Json {
    Json::Object(vec![("schema".into(), schema)])
}

/// Adds a schema. A second one of the same name would replace the first.
fn define(schemas: &mut Object, name: &str, schema: Json) -> Result<(), ExportError> {
    if schemas.0.iter().any(|m| m.0 == name) {
        return stop(format!(
            "A record and an enum are both named `{name}`, and the file has room for one. Rename the record."
        ));
    }
    schemas.add(name, schema);
    Ok(())
}

/// The name of the security scheme and the scheme, `None` for `none`.
fn security(auth: &str) -> (String, Option<Json>) {
    let mut o = Object::default();
    let words: Vec<&str> = auth.split(' ').collect();
    let name = match words.as_slice() {
        [scheme @ ("bearer" | "basic")] => {
            o.text("type", "http");
            o.text("scheme", *scheme);
            scheme.to_string()
        }
        ["api-key", place, name] => {
            o.text("type", "apiKey");
            o.text("in", *place);
            o.text("name", *name);
            format!("api-key-{place}-{name}")
        }
        _ => return (String::new(), None),
    };
    (name, Some(o.done()))
}

pub(crate) fn openapi(
    report: &tegas_core::Report,
    model: &Model,
    request: &Request,
) -> Result<String, ExportError> {
    let Some(api) = &model.api else {
        return stop("OpenAPI needs an `{api}` section with at least `version`.");
    };
    if !model.services.is_empty() && !request.allows(Loss::Services) {
        return stop_unless(
            format!(
                "OpenAPI has no place for the service `{}`.",
                model.services[0].name
            ),
            Loss::Services,
        );
    }
    let mut maker = Maker::new(report, model, "#/components/schemas/");
    let mut top = Object::default();
    top.text("openapi", "3.1.0");
    let mut info = Object::default();
    let title = report
        .document
        .as_ref()
        .and_then(|d| d.front_value("title"));
    info.text("title", title.unwrap_or_default());
    info.some("version", api.version.as_deref());
    info.some("summary", api.summary.as_deref());
    top.add("info", info.done());
    if let Some(server) = &api.server {
        let mut o = Object::default();
        o.text("url", server.as_str());
        top.add("servers", Json::Array(vec![o.done()]));
    }

    let mut paths: Vec<(String, Vec<(String, Json)>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut schemes = Object::default();
    let mut known = HashSet::new();
    for op in &model.operations {
        let (value, scheme) = maker.operation(op)?;
        if let Some((name, scheme)) = scheme {
            if known.insert(name.clone()) {
                schemes.add(&name, scheme);
            }
        }
        let i = *at.entry(op.path.as_str()).or_insert_with(|| {
            paths.push((op.path.clone(), Vec::new()));
            paths.len() - 1
        });
        paths[i].1.push((op.method.to_ascii_lowercase(), value));
    }
    let paths = paths.into_iter().map(|(p, m)| (p, Json::Object(m)));
    top.add("paths", Json::Object(paths.collect()));

    // Every record and enum of the document, then those of the profile that
    // are used.
    let mut schemas = Object::default();
    for e in &model.enums {
        define(&mut schemas, &e.name, maker.enumeration(&e.name)?)?;
    }
    for r in &model.records {
        let schema = maker.record(r)?.done();
        define(&mut schemas, &r.name, schema)?;
    }
    let extra: Vec<String> = maker
        .used
        .iter()
        .filter(|(record, name)| !record && !model.enums.iter().any(|e| &e.name == name))
        .map(|(_, name)| name.clone())
        .collect();
    for name in extra {
        define(&mut schemas, &name, maker.enumeration(&name)?)?;
    }
    let mut components = Object::default();
    if !schemes.0.is_empty() {
        components.add("securitySchemes", schemes.done());
    }
    if !schemas.0.is_empty() {
        components.add("schemas", schemas.done());
    }
    if !components.0.is_empty() {
        top.add("components", components.done());
    }
    let value = top.done();
    if request.target == Target::OpenApiYaml {
        write::yaml(&value)
    } else {
        Ok(format!("{}\n", value.to_pretty()))
    }
}

pub(crate) fn json_schema(
    report: &tegas_core::Report,
    model: &Model,
    request: &Request,
) -> Result<String, ExportError> {
    let Some(name) = request.record else {
        let names: Vec<&str> = model.records.iter().map(|r| r.name.as_str()).collect();
        return stop(format!(
            "Name the record for the JSON Schema. The document has: {}.",
            names.join(", ")
        ));
    };
    let mut maker = Maker::new(report, model, "#/$defs/");
    let record = maker.record_named(name)?;
    maker.root = Some(&record.name);
    let mut top = Object::default();
    top.text("$schema", "https://json-schema.org/draft/2020-12/schema");
    top.0.extend(maker.record(record)?.0);
    let mut defs = Object::default();
    let mut next = 0;
    while let Some((is_record, name)) = maker.used.get(next).cloned() {
        let definition = maker.definition(is_record, &name)?;
        define(&mut defs, &name, definition)?;
        next += 1;
    }
    if !defs.0.is_empty() {
        top.add("$defs", defs.done());
    }
    Ok(format!("{}\n", top.done().to_pretty()))
}
