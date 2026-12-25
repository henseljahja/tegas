//! From the data of a document to the value of one target (TARGETS 1).

use tegas_core::data::{Data, DataSection};
use tegas_core::decimal::Decimal;
use tegas_core::json::Json;
use tegas_core::value::{self, unquote, TypeName, Value};

use crate::{stop, stop_unless, write, ExportError, Loss, Request, Target};

const LONG: &str = "9223372036854775807";
const SAFE: &str = "9007199254740991";

/// Why a number cannot be written (TARGETS 1.2). `json` has the narrow limit
/// of JSON readers.
pub(crate) fn number_fault(text: &str, json: bool) -> Option<&'static str> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(e)),
        None => (text, None),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_start_matches('0');
    if exponent.is_none() && !mantissa.contains('.') {
        let max = if json { SAFE } else { LONG };
        // `-9223372036854775808` is one further from zero.
        let max = if !json && text.starts_with('-') {
            "9223372036854775808"
        } else {
            max
        };
        let above = digits.len() > max.len() || (digits.len() == max.len() && digits > max);
        return above.then_some(if json {
            "is an integer that many JSON readers cannot keep (more than 53 bits)"
        } else {
            "is an integer that does not fit in 64 bits"
        });
    }
    if digits.trim_end_matches('0').len() > 15 {
        return Some("has more than 15 digits, so a program may change it");
    }
    let range = -300..=300;
    let exponent = match exponent.map(str::parse::<i64>) {
        None => 0,
        Some(Ok(n)) if range.contains(&n) => n,
        Some(_) => return Some("has an exponent below -300 or above 300"),
    };
    // The power of ten of the first digit that is not zero.
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let whole = whole.trim_start_matches('-').trim_start_matches('0').len() as i64;
    let first = match whole {
        0 => fraction.find(|c| c != '0').map(|zeros| -(zeros as i64) - 1),
        n => Some(n - 1),
    };
    first
        .is_some_and(|p| !range.contains(&(p + exponent)))
        .then_some("is below 1e-300 or at least 1e301 in size, which a program may not keep")
}

struct Walk<'a> {
    request: &'a Request<'a>,
}

impl Walk<'_> {
    fn number(&self, text: &str, at: &str) -> Result<Json, ExportError> {
        let target = self.request.target;
        if let Some(fault) = number_fault(text, target == Target::Json) {
            let message = format!("`{at}`: the number {text} {fault}.");
            if target != Target::Json {
                return stop(message);
            }
            if !self.request.allows(Loss::BigNumbers) {
                return stop_unless(message, Loss::BigNumbers);
            }
        }
        Ok(Json::Number(text.to_string()))
    }

    fn text(&self, text: &str) -> Json {
        // Compose reads `$` as the start of a variable (TARGETS 7).
        if self.request.target == Target::Compose {
            Json::String(text.replace('$', "$$"))
        } else {
            Json::str(text)
        }
    }

    fn members<'m, T: 'm>(
        &self,
        members: impl Iterator<Item = (&'m str, T)>,
        at: &str,
        value: impl Fn(&Self, T, &str) -> Result<Json, ExportError>,
    ) -> Result<Json, ExportError> {
        let mut out = Vec::new();
        for (key, v) in members {
            let at = join(at, key);
            // Compose fills in values, never keys.
            out.push((key.to_string(), value(self, v, &at)?));
        }
        Ok(Json::Object(out))
    }

    fn json(&self, value: &Json, at: &str) -> Result<Json, ExportError> {
        Ok(match value {
            Json::Number(n) => self.number(n, at)?,
            Json::String(s) => self.text(s),
            Json::Array(items) => Json::Array(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| self.json(v, &format!("{at}[{i}]")))
                    .collect::<Result<_, _>>()?,
            ),
            Json::Object(members) => {
                self.members(members.iter().map(|(k, v)| (k.as_str(), v)), at, Walk::json)?
            }
            other => other.clone(),
        })
    }

    fn data(&self, data: &Data, at: &str) -> Result<Json, ExportError> {
        match data {
            Data::Map(entries) => self.map(entries, at),
            Data::List(items) => Ok(Json::Array(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| self.data(v, &format!("{at}[{i}]")))
                    .collect::<Result<_, _>>()?,
            )),
            Data::Block(text) => Ok(self.text(text)),
            Data::Json(value) => self.json(value, at),
            Data::Typed { ty, text, .. } => self.typed(*ty, text, at),
        }
    }

    fn map(&self, entries: &[(String, Data)], at: &str) -> Result<Json, ExportError> {
        // An environment variable of a Kubernetes container (TARGETS 6).
        let variable = self.request.target == Target::Kubernetes
            && entries
                .iter()
                .any(|(k, v)| k == "name" && matches!(v.to_json(), Json::String(_)))
            && !entries.iter().any(|(k, _)| k == "valueFrom");
        let mut out = Vec::new();
        for (key, v) in entries {
            let at = join(at, key);
            if variable && key == "value" {
                if let Data::Typed {
                    ty: TypeName::SecretRef,
                    text,
                    ..
                } = v
                {
                    if let Some((name, secret_key)) =
                        text.strip_prefix("k8s:").and_then(|r| r.split_once('/'))
                    {
                        let selector = Json::Object(vec![
                            ("name".into(), Json::str(name)),
                            ("key".into(), Json::str(secret_key)),
                        ]);
                        let from = Json::Object(vec![("secretKeyRef".into(), selector)]);
                        out.push(("valueFrom".to_string(), from));
                        continue;
                    }
                }
            }
            out.push((key.clone(), self.data(v, &at)?));
        }
        Ok(Json::Object(out))
    }

    fn typed(&self, ty: TypeName, text: &str, at: &str) -> Result<Json, ExportError> {
        use TypeName::*;
        let target = self.request.target;
        let platform = matches!(target, Target::Kubernetes | Target::Compose);
        Ok(match ty {
            Count | Number | Port => self.number(text, at)?,
            Bool => Json::Bool(text == "true"),
            Null => Json::Null,
            Empty if text == "map" => Json::Object(Vec::new()),
            Empty => Json::Array(Vec::new()),
            Quoted => self.text(&unquote(text).unwrap_or_default()),
            SecretRef => return self.secret(text, at),
            Size if target == Target::Kubernetes => self.kubernetes_size(text, at)?,
            Size if target == Target::Compose => Json::String(compose_size(text)),
            Duration if target == Target::Compose && text.ends_with("ns") => {
                return stop(format!("`{at}`: Compose has no spelling for `ns`."))
            }
            Money | Quantity | Span | Period if platform => {
                return stop(format!(
                    "`{at}`: {} has no spelling for the type `{}`. Use `text` with the spelling that the program needs.",
                    if target == Target::Compose { "Compose" } else { "Kubernetes" },
                    ty.name()
                ))
            }
            _ => self.text(text),
        })
    }

    /// TARGETS 1.1: a reference is never written as if it were the value.
    fn secret(&self, text: &str, at: &str) -> Result<Json, ExportError> {
        match (self.request.target, text.split_once(':')) {
            (Target::Compose, Some(("env", name))) => Ok(Json::String(format!("${{{name}}}"))),
            (Target::Kubernetes, Some(("k8s", _))) => stop(format!(
                "`{at}`: Kubernetes reads a secret only as the `value` of an environment variable: a map with `name` and `value`, without `valueFrom`."
            )),
            _ => stop(format!(
                "`{at}`: the {} target has no form for the secret reference `{text}`.",
                self.request.target.name()
            )),
        }
    }

    fn kubernetes_size(&self, text: &str, at: &str) -> Result<Json, ExportError> {
        let (n, unit) = text.split_once(' ').unwrap_or((text, "B"));
        let suffix = match unit {
            "B" => return self.number(n, at),
            "kB" => "k",
            "MB" => "M",
            "GB" => "G",
            "TB" => "T",
            "PB" => "P",
            // `KiB` as `Ki`, and so on.
            _ => unit.strip_suffix('B').unwrap_or(unit),
        };
        Ok(Json::String(format!("{n}{suffix}")))
    }
}

fn compose_size(text: &str) -> String {
    let (n, unit) = text.split_once(' ').unwrap_or((text, "B"));
    let times = |factor: &str| match (Decimal::parse(n), Decimal::parse(factor)) {
        (Some(a), Some(b)) => a.mul(&b).to_string(),
        _ => n.to_string(),
    };
    match unit {
        "KiB" => format!("{n}k"),
        "MiB" => format!("{n}m"),
        "GiB" => format!("{n}g"),
        "TiB" => format!("{}g", times("1024")),
        "PiB" => format!("{}g", times("1048576")),
        _ => match value::check(TypeName::Size, text, None) {
            Some(Value::Size { bytes }) => format!("{bytes}b"),
            _ => format!("{n}b"),
        },
    }
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() {
        key.to_string()
    } else {
        format!("{at}.{key}")
    }
}

/// The `{data}` sections that the request means.
fn choose<'d>(
    sections: &'d [DataSection],
    request: &Request,
) -> Result<Vec<&'d DataSection>, ExportError> {
    if let Some(missing) = request
        .sections
        .iter()
        .find(|n| !sections.iter().any(|s| s.key == **n))
    {
        return stop(format!(
            "There is no data section with the key `{missing}`."
        ));
    }
    let chosen: Vec<_> = sections
        .iter()
        .filter(|s| request.sections.is_empty() || request.sections.contains(&s.key.as_str()))
        .collect();
    if chosen.is_empty() {
        return stop("The document has no `{data}` section.");
    }
    if chosen.len() > 1 && request.target != Target::Kubernetes {
        let keys: Vec<&str> = chosen.iter().map(|s| s.key.as_str()).collect();
        return stop(format!(
            "This target takes one data section. Name one of: {}.",
            keys.join(", ")
        ));
    }
    Ok(chosen)
}

/// The names that Compose takes at the root of a file, besides `x-` names.
const COMPOSE_ROOT: [&str; 10] = [
    "version", "name", "include", "services", "models", "networks", "volumes", "secrets",
    "configs", "jobs",
];

fn compose_root(value: &Json, section: &str) -> Result<(), ExportError> {
    if !matches!(value.get("services"), Some(Json::Object(_))) {
        return stop(format!(
            "`{section}`: a Compose file needs the map `services` at its root. Start each key of a service with `services.NAME.`."
        ));
    }
    let Json::Object(members) = value else {
        return Ok(());
    };
    match members
        .iter()
        .find(|(k, _)| !k.starts_with("x-") && !COMPOSE_ROOT.contains(&k.as_str()))
    {
        Some((key, _)) => stop(format!(
            "`{section}`: Compose refuses `{key}` at the root. Move it under `services`, or start the name with `x-`."
        )),
        None => Ok(()),
    }
}

fn kubernetes_root(value: &Json, section: &str) -> Result<(), ExportError> {
    for key in ["apiVersion", "kind"] {
        if value.get(key).and_then(Json::as_str).is_none() {
            return stop(format!(
                "`{section}`: a Kubernetes object needs the text `{key}` at its root."
            ));
        }
    }
    let filled = |key| match value.get(key) {
        None | Some(Json::Null) => false,
        Some(Json::Object(m)) => !m.is_empty(),
        Some(_) => true,
    };
    if value.get("kind").and_then(Json::as_str) == Some("Secret")
        && (filled("data") || filled("stringData"))
    {
        return stop(format!(
            "`{section}`: a `Secret` with `data` or `stringData` is not written. Make such objects with a tool for secrets."
        ));
    }
    Ok(())
}

pub(crate) fn data(sections: &[DataSection], request: &Request) -> Result<String, ExportError> {
    let walk = Walk { request };
    let mut documents = Vec::new();
    for section in choose(sections, request)? {
        let value = walk.data(&section.value, "")?;
        documents.push(match request.target {
            Target::Json => format!("{}\n", value.to_pretty()),
            Target::Yaml => write::yaml(&value)?,
            Target::Compose => {
                compose_root(&value, &section.key)?;
                write::yaml(&value)?
            }
            Target::Kubernetes => {
                kubernetes_root(&value, &section.key)?;
                write::yaml(&value)?
            }
            Target::Toml => write::toml(&value)?,
            Target::Env => write::env(&value)?,
            Target::Properties => write::properties(&value)?,
            Target::OpenApiJson
            | Target::OpenApiYaml
            | Target::JsonSchema
            | Target::Proto
            | Target::Csv => return stop("This target is not made from data sections."),
        });
    }
    Ok(documents.join("---\n"))
}
