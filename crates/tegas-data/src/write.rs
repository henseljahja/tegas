//! The YAML, TOML, env and properties writers.

use std::fmt::Write as _;

use tegas_core::json::Json;
use tegas_core::value::is_forbidden;

use crate::{stop, ExportError};

/// A text in double quotes on one line, for YAML and TOML.
pub(crate) fn quote(text: &str) -> String {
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
                let n = u32::from(c);
                let _ = if n > 0xFFFF {
                    write!(out, "\\U{n:08x}")
                } else {
                    write!(out, "\\u{n:04x}")
                };
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number that YAML 1.1 also reads as a number.
fn yaml_number(text: &str) -> String {
    let Some((mantissa, exponent)) = text.split_once(['e', 'E']) else {
        return text.to_string();
    };
    let point = if mantissa.contains('.') { "" } else { ".0" };
    let (sign, digits) = match exponent.strip_prefix('-') {
        Some(digits) => ('-', digits),
        None => ('+', exponent.strip_prefix('+').unwrap_or(exponent)),
    };
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    format!("{mantissa}{point}e{sign}{digits}")
}

fn yaml_key(key: &str) -> Result<String, ExportError> {
    if key == "<<" {
        return stop(
            "The key `<<` cannot be written to YAML: some readers take it as a merge. Rename it.",
        );
    }
    let plain = key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
        && !["y", "n", "yes", "no", "on", "off", "true", "false", "null"]
            .iter()
            .any(|w| key.eq_ignore_ascii_case(w));
    let written = if plain { key.to_string() } else { quote(key) };
    // YAML limits a key on the line of its `:`.
    if written.chars().count() > 1024 {
        let start: String = key.chars().take(40).collect();
        return stop(format!(
            "The key that starts `{start}` is longer than 1024 characters as written, and YAML readers refuse it. Shorten it."
        ));
    }
    Ok(written)
}

/// A value that stays on the line of its key.
fn yaml_scalar(value: &Json) -> Option<String> {
    Some(match value {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => yaml_number(n),
        Json::String(s) => quote(s),
        Json::Array(items) if items.is_empty() => "[]".into(),
        Json::Object(members) if members.is_empty() => "{}".into(),
        _ => return None,
    })
}

/// A map or list. The caller has written `indent` or `- ` for the first line.
fn yaml_block(value: &Json, indent: usize, out: &mut String) -> Result<(), ExportError> {
    let pad = |out: &mut String, n: usize| out.extend(std::iter::repeat_n(' ', n));
    match value {
        Json::Object(members) => {
            for (i, (key, v)) in members.iter().enumerate() {
                if i > 0 {
                    pad(out, indent);
                }
                out.push_str(&yaml_key(key)?);
                out.push(':');
                if let Some(text) = yaml_scalar(v) {
                    out.push(' ');
                    out.push_str(&text);
                    out.push('\n');
                } else {
                    out.push('\n');
                    pad(out, indent + 2);
                    yaml_block(v, indent + 2, out)?;
                }
            }
        }
        Json::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    pad(out, indent);
                }
                out.push_str("- ");
                if let Some(text) = yaml_scalar(v) {
                    out.push_str(&text);
                    out.push('\n');
                } else {
                    yaml_block(v, indent + 2, out)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// TARGETS section 3.
pub(crate) fn yaml(value: &Json) -> Result<String, ExportError> {
    let mut out = String::new();
    match yaml_scalar(value) {
        Some(text) => {
            out.push_str(&text);
            out.push('\n');
        }
        None => yaml_block(value, 0, &mut out)?,
    }
    Ok(out)
}

fn toml_key(key: &str) -> String {
    let plain = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
    if plain {
        key.to_string()
    } else {
        quote(key)
    }
}

fn toml_inline(value: &Json, at: &str) -> Result<String, ExportError> {
    Ok(match value {
        Json::Null => return stop(format!("`{at}` is null, and TOML has no null.")),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => n.clone(),
        Json::String(s) => quote(s),
        Json::Array(items) => {
            let items: Result<Vec<_>, _> = items.iter().map(|v| toml_inline(v, at)).collect();
            format!("[{}]", items?.join(", "))
        }
        Json::Object(members) if members.is_empty() => "{}".into(),
        Json::Object(members) => {
            let members: Result<Vec<_>, _> = members
                .iter()
                .map(|(k, v)| Ok(format!("{} = {}", toml_key(k), toml_inline(v, at)?)))
                .collect();
            format!("{{ {} }}", members?.join(", "))
        }
    })
}

fn holds_maps(value: &Json) -> bool {
    matches!(value, Json::Array(items)
        if !items.is_empty() && items.iter().all(|i| matches!(i, Json::Object(_))))
}

fn toml_table(
    members: &[(String, Json)],
    path: &[String],
    out: &mut String,
) -> Result<(), ExportError> {
    let is_table = |v: &Json| matches!(v, Json::Object(_)) || holds_maps(v);
    for (key, v) in members.iter().filter(|m| !is_table(&m.1)) {
        let at = [path, std::slice::from_ref(&toml_key(key))]
            .concat()
            .join(".");
        let _ = writeln!(out, "{} = {}", toml_key(key), toml_inline(v, &at)?);
    }
    for (key, v) in members.iter().filter(|m| is_table(&m.1)) {
        let path = [path, std::slice::from_ref(&toml_key(key))].concat();
        let name = path.join(".");
        let header = |line: String, out: &mut String| {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&line);
            out.push('\n');
        };
        match v {
            Json::Object(inner) => {
                header(format!("[{name}]"), out);
                toml_table(inner, &path, out)?;
            }
            Json::Array(items) => {
                for item in items {
                    if let Json::Object(inner) = item {
                        header(format!("[[{name}]]"), out);
                        toml_table(inner, &path, out)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// TARGETS section 4.
pub(crate) fn toml(value: &Json) -> Result<String, ExportError> {
    let mut out = String::new();
    match value {
        Json::Object(members) => toml_table(members, &[], &mut out)?,
        _ => return stop("A TOML file needs a map at its root."),
    }
    Ok(out)
}

fn scalar_text<'a>(key: &str, value: &'a Json, target: &str) -> Result<&'a str, ExportError> {
    match value {
        Json::Bool(true) => Ok("true"),
        Json::Bool(false) => Ok("false"),
        Json::Number(n) => Ok(n),
        Json::String(s) => Ok(s),
        Json::Null => stop(format!("`{key}` is null, and a {target} file has no null.")),
        Json::Array(_) => stop(format!(
            "`{key}` is a list, and a {target} file has no lists."
        )),
        Json::Object(_) => stop(format!(
            "`{key}` is a map, and a {target} file has no maps."
        )),
    }
}

/// TARGETS section 5.
pub(crate) fn env(value: &Json) -> Result<String, ExportError> {
    let Json::Object(members) = value else {
        return stop("An env file needs a map at its root.");
    };
    let mut out = String::new();
    for (key, v) in members {
        let named = key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !named {
            return stop(format!(
                "`{key}` is not a variable name. Use letters, digits and `_`, not starting with a digit."
            ));
        }
        let text = scalar_text(key, v, "env")?;
        if text.contains(['\'', '\\', '\n', '\r']) || text.contains("${") {
            return stop(format!(
                "`{key}` holds a `'`, a `\\`, `${{` or a line break, which programs read in different ways."
            ));
        }
        let plain = text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:@%+,-".contains(&b));
        let _ = if plain {
            writeln!(out, "{key}={text}")
        } else {
            writeln!(out, "{key}='{text}'")
        };
    }
    Ok(out)
}

/// The escapes of `java.util.Properties`, in ASCII only, so that the file
/// reads the same in ISO 8859-1 and in UTF-8.
fn property(text: &str, key: bool, out: &mut String) {
    for (i, c) in text.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            ' ' if key || i == 0 => out.push_str("\\ "),
            '=' | ':' | '#' | '!' if key => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
}

fn properties_map(
    members: &[(String, Json)],
    prefix: &str,
    out: &mut String,
) -> Result<(), ExportError> {
    for (key, v) in members {
        if key.contains('.') {
            return stop(format!(
                "The key `{key}` holds a `.`, so it would read as a map in a properties file. Write it as nested keys."
            ));
        }
        let name = format!("{prefix}{key}");
        match v {
            Json::Object(inner) if !inner.is_empty() => {
                properties_map(inner, &format!("{name}."), out)?;
            }
            _ => {
                let text = scalar_text(&name, v, "properties")?;
                property(&name, true, out);
                out.push('=');
                property(text, false, out);
                out.push('\n');
            }
        }
    }
    Ok(())
}

/// TARGETS section 5.1.
pub(crate) fn properties(value: &Json) -> Result<String, ExportError> {
    let Json::Object(members) = value else {
        return stop("A properties file needs a map at its root.");
    };
    let mut out = String::new();
    properties_map(members, "", &mut out)?;
    Ok(out)
}
