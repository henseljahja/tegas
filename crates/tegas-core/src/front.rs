//! Front matter (section 4).

use std::collections::HashSet;

use crate::ast::Field;
use crate::diag::{pos, Sink, Span};
use crate::source::Source;
use crate::value::is_slug;

/// Splits `key: value`. Gives the key, the value and the column of the value.
pub(crate) fn split_line(line: &[char]) -> Option<(String, String, usize)> {
    let mut end = line.len();
    while end > 0 && line[end - 1] == ' ' {
        end -= 1;
    }
    let line = &line[..end];
    let colon = line.iter().position(|&c| c == ':')?;
    let key: String = line[..colon].iter().collect();
    if !is_slug(&key) || line.get(colon + 1) != Some(&' ') {
        return None;
    }
    let start = colon + 1 + line[colon + 1..].iter().take_while(|&&c| c == ' ').count();
    if start >= line.len() {
        return None;
    }
    Some((key, line[start..].iter().collect(), start + 1))
}

pub(crate) struct Front {
    pub fields: Vec<Field>,
    /// The index of the first line of the body.
    pub body: usize,
    /// The position of the closing `---`.
    pub close: usize,
}

impl Front {
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key == key)
    }
}

pub(crate) fn read(source: &Source, sink: &mut Sink) -> Front {
    let lines = &source.lines;
    let marker = |i: usize| lines.get(i).is_some_and(|l| l.text() == ['-', '-', '-']);
    let mut front = Front {
        fields: Vec::new(),
        body: 0,
        close: 1,
    };
    if !marker(0) {
        sink.add(1101, pos(1, 1), "The file has no front matter");
        return front;
    }
    let Some(close) = (1..lines.len()).find(|&i| marker(i)) else {
        sink.add(1102, pos(1, 1), "The closing `---` is missing");
        front.body = lines.len();
        return front;
    };
    front.body = close + 1;
    front.close = close + 1;
    let mut seen: HashSet<String> = HashSet::new();
    let mut first: Option<String> = None;
    for (n, line) in lines.iter().enumerate().take(close).skip(1) {
        let chars = line.text();
        let parsed = split_line(chars);
        let colon = chars.iter().position(|&c| c == ':');
        let key = colon
            .map(|c| chars[..c].iter().collect::<String>())
            .filter(|k| is_slug(k));
        let at = pos(n + 1, 1);
        if parsed.is_none() {
            sink.add(1102, at, "This line is not `key: value`");
        }
        let Some(key) = key else {
            continue;
        };
        first.get_or_insert_with(|| key.clone());
        if !seen.insert(key.clone()) {
            sink.add(1103, at, format!("The key `{key}` is there twice"));
        }
        if let Some((key, raw, _)) = parsed {
            front.fields.push(Field {
                key,
                raw,
                value: None,
                span: Span {
                    start: at,
                    end: pos(n + 1, chars.len() + 1),
                },
            });
        }
    }
    if let Some(first) = first {
        if first != "format" && seen.contains("format") {
            sink.add(1102, pos(2, 1), "`format` must be the first key");
        }
    }
    for key in ["format", "profile", "title"] {
        if !seen.contains(key) {
            sink.add(1104, pos(close + 1, 1), format!("`{key}` is missing"));
        }
    }
    front
}

/// The lines of a text with their endings, split where [`Source`] splits them.
fn raw_lines(text: &str) -> Vec<(&str, &str)> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        let after = &rest[end..];
        let ending = if after.starts_with("\r\n") {
            2
        } else {
            after.len().min(1)
        };
        lines.push((&rest[..end], &after[..ending]));
        rest = &after[ending..];
    }
    lines
}

/// The front matter of a text that is being written: its lines, the index of the
/// closing `---` and the index of each key. `None` if it cannot be read.
type Written<'a> = (Vec<(&'a str, &'a str)>, usize, Vec<(String, usize)>);

fn written(text: &str) -> Option<Written<'_>> {
    let lines = raw_lines(text);
    let chars = |i: usize| -> Vec<char> {
        let line = lines[i].0;
        let line = if i == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(line)
        } else {
            line
        };
        line.chars()
            .map(|c| if c == '\t' { ' ' } else { c })
            .collect()
    };
    let marker = |i: usize| chars(i).iter().collect::<String>().trim_end_matches(' ') == "---";
    if lines.is_empty() || !marker(0) {
        return None;
    }
    let close = (1..lines.len()).find(|&i| marker(i))?;
    let mut keys: Vec<(String, usize)> = Vec::new();
    for i in 1..close {
        let (key, _, _) = split_line(&chars(i))?;
        if keys.iter().any(|(k, _)| *k == key) {
            return None;
        }
        keys.push((key, i));
    }
    Some((lines, close, keys))
}

/// The value of a front matter key in a text that may still have errors.
/// `Err` if the front matter itself cannot be read.
pub fn front_value_of(text: &str, key: &str) -> Result<Option<String>, FrontError> {
    let (lines, _, keys) = written(text).ok_or(FrontError)?;
    Ok(keys.iter().find(|(k, _)| k == key).map(|&(_, i)| {
        let line = lines[i].0;
        let value = &line[line.find(':').map_or(line.len(), |at| at + 1)..];
        value.trim_matches([' ', '\t']).to_string()
    }))
}

/// The text with `key: value` in its front matter. Only that value changes, or
/// that one line is added after the first of `after` that is there, else last.
/// Every other byte stays.
pub fn set_front_value(
    text: &str,
    key: &str,
    value: &str,
    after: &[&str],
) -> Result<String, FrontError> {
    let (lines, close, keys) = written(text).ok_or(FrontError)?;
    let at = |wanted: &str| keys.iter().find(|(k, _)| k == wanted).map(|&(_, i)| i);
    let found = at(key);
    let previous = after.iter().find_map(|k| at(k)).unwrap_or(close - 1);
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 4);
    for (i, (line, ending)) in lines.iter().enumerate() {
        if found == Some(i) {
            let colon = line.find(':').map_or(line.len(), |at| at + 1);
            let start = line.len() - line[colon..].trim_start_matches([' ', '\t']).len();
            let end = line.trim_end_matches([' ', '\t']).len();
            out.extend([&line[..start], value, &line[end..]]);
        } else {
            out.push_str(line);
        }
        out.push_str(ending);
        if found.is_none() && i == previous {
            out.extend([key, ": ", value, ending]);
        }
    }
    Ok(out)
}

/// The front matter cannot be read, so nothing in it can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontError;
