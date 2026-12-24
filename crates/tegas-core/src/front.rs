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
