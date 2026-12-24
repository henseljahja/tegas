//! Section keys, key paths and the list of tags.

use crate::value::unquote;

pub(crate) const TAGS: [&str; 17] = [
    "data",
    "map",
    "item",
    "list",
    "values",
    "string",
    "json",
    "enum",
    "record",
    "reserved",
    "api",
    "operation",
    "parameters",
    "request",
    "responses",
    "errors",
    "service",
];

/// Lower-cases ASCII letters, turns each run of other characters than `a` to
/// `z` and `0` to `9` into one `-`, and drops `-` at both ends.
pub fn key_of(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    out
}

fn bare(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// The parts of a key path, or `None` if it is not spelled right (T1805).
pub fn parse_key_path(text: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        if rest.starts_with('"') {
            let mut escaped = false;
            let end = rest.char_indices().skip(1).find(|&(_, c)| {
                let ends = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                ends
            })?;
            let (part, after) = rest.split_at(end.0 + 1);
            let part = unquote(part)?;
            // Quotes are only for a part that is not bare.
            if !part.is_empty() && part.bytes().all(bare) {
                return None;
            }
            parts.push(part);
            rest = after;
        } else {
            let end = rest
                .find(|c: char| !(c.is_ascii() && bare(c as u8)))
                .unwrap_or(rest.len());
            if end == 0 {
                return None;
            }
            let (part, after) = rest.split_at(end);
            parts.push(part.to_string());
            rest = after;
        }
        if parts.len() > 32 {
            return None;
        }
        if rest.is_empty() {
            return Some(parts);
        }
        rest = rest.strip_prefix('.')?;
    }
}
