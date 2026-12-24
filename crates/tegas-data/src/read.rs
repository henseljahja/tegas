//! JSON, YAML and TOML files with the place of every value and the exact text
//! of every number.

use std::collections::HashSet;
use std::fmt;

use saphyr_parser::{Event, Parser, ScalarStyle};
use tegas_core::data::{Placed, PlacedValue};
use tegas_core::diag::{pos, Pos};
use tegas_core::json::{self, Json};
use toml_edit::{Document, Item, Value};

/// Maps and lists inside each other.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Json,
    Yaml,
    Toml,
}

impl Format {
    /// By the ending of a file name.
    pub fn from_name(name: &str) -> Option<Format> {
        let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ending.as_str() {
            "json" => Some(Format::Json),
            "yaml" | "yml" => Some(Format::Yaml),
            "toml" => Some(Format::Toml),
            _ => None,
        }
    }
}

/// A file that cannot be read. The line and column are 0 if the fault is not
/// at a place in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub pos: Pos,
    pub message: String,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pos.line > 0 {
            write!(f, "Line {}, column {}: ", self.pos.line, self.pos.column)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for FileError {}

pub(crate) fn fault(at: Pos, message: impl Into<String>) -> FileError {
    FileError {
        pos: at,
        message: message.into(),
    }
}

/// Something that was read one way and could be meant another way.
pub(crate) type Note = (Pos, String);

pub(crate) struct File {
    /// One for each YAML document, one for the other formats.
    pub documents: Vec<Placed>,
    pub notes: Vec<Note>,
    /// TOML dates and times, by their place.
    pub dates: Vec<Pos>,
}

pub(crate) fn read(bytes: &[u8], format: Format) -> Result<File, FileError> {
    if bytes.len() > tegas_core::MAX_BYTES {
        return Err(fault(
            Pos::default(),
            format!("The file is larger than {} bytes.", tegas_core::MAX_BYTES),
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let good = String::from_utf8_lossy(&bytes[..e.valid_up_to()]);
        fault(
            Places::new(&good).at(good.len()),
            "The file is not UTF-8. Save it as UTF-8.",
        )
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut file = File {
        documents: Vec::new(),
        notes: Vec::new(),
        dates: Vec::new(),
    };
    match format {
        Format::Json => file.documents.push(read_json(text)?),
        Format::Yaml => read_yaml(text, &mut file)?,
        Format::Toml => read_toml(text, &mut file)?,
    }
    Ok(file)
}

/// Byte offsets as lines and columns. Columns count characters.
struct Places<'a> {
    text: &'a str,
    lines: Vec<usize>,
}

impl<'a> Places<'a> {
    fn new(text: &'a str) -> Places<'a> {
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Places { text, lines }
    }

    fn at(&self, offset: usize) -> Pos {
        let line = self.lines.partition_point(|&start| start <= offset);
        let start = self.lines[line - 1];
        let column = self
            .text
            .get(start..offset)
            .map_or(0, |s| s.chars().count());
        pos(line, column + 1)
    }
}

struct JsonReader<'a> {
    text: &'a str,
    at: usize,
    line: usize,
    column: usize,
}

impl JsonReader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn here(&self) -> Pos {
        pos(self.line, self.column)
    }

    fn advance(&mut self, to: usize) {
        for c in self.text[self.at..to].chars() {
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.at = to;
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.advance(self.at + 1);
        }
    }

    fn eat(&mut self, b: u8) -> bool {
        self.space();
        let found = self.peek() == Some(b);
        if found {
            self.advance(self.at + 1);
        }
        found
    }

    /// A string, number or word.
    fn scalar(&mut self) -> Result<Json, FileError> {
        let bytes = self.text.as_bytes();
        let mut end = self.at;
        if bytes.get(end) == Some(&b'"') {
            end += 1;
            while let Some(&b) = bytes.get(end) {
                end += 1;
                match b {
                    b'"' => break,
                    b'\\' => end += 1,
                    _ => {}
                }
            }
        } else {
            while bytes
                .get(end)
                .is_some_and(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
            {
                end += 1;
            }
        }
        let token = self.text.get(self.at..end.min(bytes.len())).unwrap_or("");
        let value = json::parse(token, 1)
            .map_err(|why| fault(self.here(), format!("This is not right JSON: {why}.")))?;
        self.advance(self.at + token.len());
        Ok(value)
    }

    fn value(&mut self, depth: usize) -> Result<Placed, FileError> {
        self.space();
        let at = self.here();
        let open = self.peek();
        let value = match open {
            Some(b'{' | b'[') => {
                if depth >= MAX_DEPTH {
                    return Err(too_deep(at));
                }
                self.advance(self.at + 1);
                if open == Some(b'[') {
                    let mut items = Vec::new();
                    while !self.eat(b']') {
                        if !items.is_empty() && !self.eat(b',') {
                            return Err(fault(self.here(), "Expected `,` or `]`."));
                        }
                        items.push(self.value(depth + 1)?);
                    }
                    PlacedValue::Array(items)
                } else {
                    let mut members: Vec<(String, Placed)> = Vec::new();
                    let mut seen = HashSet::new();
                    while !self.eat(b'}') {
                        if !members.is_empty() && !self.eat(b',') {
                            return Err(fault(self.here(), "Expected `,` or `}`."));
                        }
                        self.space();
                        let key_at = self.here();
                        if self.peek() != Some(b'"') {
                            return Err(fault(key_at, "Expected a name in double quotes."));
                        }
                        let Json::String(key) = self.scalar()? else {
                            return Err(fault(key_at, "Expected a name in double quotes."));
                        };
                        if !seen.insert(key.clone()) {
                            return Err(fault(key_at, format!("The key `{key}` is there twice.")));
                        }
                        if !self.eat(b':') {
                            return Err(fault(self.here(), "Expected `:`."));
                        }
                        let mut value = self.value(depth + 1)?;
                        value.key_at = key_at;
                        members.push((key, value));
                    }
                    PlacedValue::Object(members)
                }
            }
            _ => PlacedValue::Scalar(self.scalar()?),
        };
        Ok(Placed {
            key_at: at,
            at,
            value,
        })
    }
}

fn too_deep(at: Pos) -> FileError {
    fault(
        at,
        format!("Maps and lists are nested more than {MAX_DEPTH} deep."),
    )
}

fn read_json(text: &str) -> Result<Placed, FileError> {
    let mut reader = JsonReader {
        text,
        at: 0,
        line: 1,
        column: 1,
    };
    let value = reader.value(0)?;
    reader.space();
    if reader.at < text.len() {
        return Err(fault(reader.here(), "There is text after the value."));
    }
    Ok(value)
}

/// An open YAML map or list.
struct Open {
    at: Pos,
    key_at: Pos,
    members: Vec<(String, Placed)>,
    seen: HashSet<String>,
    items: Vec<Placed>,
    map: bool,
    /// The key that waits for its value.
    key: Option<(String, Pos)>,
}

/// What a plain YAML scalar means. Only what YAML 1.2 and JSON both read the
/// same way is not text.
fn plain(text: &str, at: Pos, notes: &mut Vec<Note>) -> Json {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Json::Null,
        "true" | "True" | "TRUE" => return Json::Bool(true),
        "false" | "False" | "FALSE" => return Json::Bool(false),
        _ => {}
    }
    if let Ok(number @ Json::Number(_)) = json::parse(text, 1) {
        if text.trim() == text {
            return number;
        }
    }
    let word = ["y", "n", "yes", "no", "on", "off"]
        .iter()
        .any(|w| text.eq_ignore_ascii_case(w));
    let number = text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        && text
            .chars()
            .all(|c| c.is_ascii_hexdigit() || "+-._:oOxXinfaN".contains(c));
    if word || number {
        notes.push((
            at,
            format!("`{text}` is read as text. Some YAML readers take it for something else."),
        ));
    }
    Json::str(text)
}

fn read_yaml(text: &str, file: &mut File) -> Result<(), FileError> {
    let mut stack: Vec<Open> = Vec::new();
    for event in Parser::new_from_str(text) {
        let (event, span) = event.map_err(|e| {
            let at = pos(e.marker().line(), e.marker().col() + 1);
            fault(at, format!("This is not right YAML: {}.", e.info()))
        })?;
        let at = pos(span.start.line(), span.start.col() + 1);
        let anchored = || {
            fault(
                at,
                "Anchors and aliases are not read. Write the value in each place.",
            )
        };
        let tagged = || fault(at, "YAML tags are not read. Remove the tag.");
        let done = match event {
            Event::Alias(_) => return Err(anchored()),
            Event::Scalar(value, style, anchor, tag) => {
                if anchor != 0 {
                    return Err(anchored());
                }
                if tag.is_some() {
                    return Err(tagged());
                }
                if let Some(open) = stack.last_mut().filter(|o| o.map && o.key.is_none()) {
                    let key = value.into_owned();
                    if key == "<<" {
                        return Err(fault(at, "Merge keys (`<<`) are not read."));
                    }
                    if !open.seen.insert(key.clone()) {
                        return Err(fault(at, format!("The key `{key}` is there twice.")));
                    }
                    if style == ScalarStyle::Plain
                        && !matches!(plain(&key, at, &mut Vec::new()), Json::String(_))
                    {
                        file.notes
                            .push((at, format!("The key `{key}` is read as text.")));
                    }
                    open.key = Some((key, at));
                    continue;
                }
                let value = if style == ScalarStyle::Plain {
                    plain(&value, at, &mut file.notes)
                } else {
                    Json::String(value.into_owned())
                };
                Placed {
                    key_at: at,
                    at,
                    value: PlacedValue::Scalar(value),
                }
            }
            start @ (Event::SequenceStart(..) | Event::MappingStart(..)) => {
                let map = matches!(start, Event::MappingStart(..));
                let (Event::SequenceStart(anchor, tag) | Event::MappingStart(anchor, tag)) = start
                else {
                    continue;
                };
                if anchor != 0 {
                    return Err(anchored());
                }
                if tag.is_some() {
                    return Err(tagged());
                }
                if stack.len() >= MAX_DEPTH {
                    return Err(too_deep(at));
                }
                if stack.last().is_some_and(|o| o.map && o.key.is_none()) {
                    return Err(fault(at, "A key is a map or list. A key must be text."));
                }
                stack.push(Open {
                    at,
                    key_at: at,
                    members: Vec::new(),
                    seen: HashSet::new(),
                    items: Vec::new(),
                    map,
                    key: None,
                });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let Some(open) = stack.pop() else { continue };
                Placed {
                    key_at: open.key_at,
                    at: open.at,
                    value: if open.map {
                        PlacedValue::Object(open.members)
                    } else {
                        PlacedValue::Array(open.items)
                    },
                }
            }
            _ => continue,
        };
        match stack.last_mut() {
            None => file.documents.push(done),
            Some(open) if open.map => {
                if let Some((key, key_at)) = open.key.take() {
                    let mut done = done;
                    done.key_at = key_at;
                    open.members.push((key, done));
                }
            }
            Some(open) => open.items.push(done),
        }
    }
    if file.documents.is_empty() {
        return Err(fault(pos(1, 1), "The file has no value."));
    }
    Ok(())
}

struct Toml<'a, 'f> {
    places: Places<'a>,
    file: &'f mut File,
}

impl Toml<'_, '_> {
    fn at(&self, span: Option<std::ops::Range<usize>>, or: Pos) -> Pos {
        span.map_or(or, |s| self.places.at(s.start))
    }

    fn table(
        &mut self,
        table: &dyn toml_edit::TableLike,
        at: Pos,
        depth: usize,
    ) -> Result<Placed, FileError> {
        if depth >= MAX_DEPTH {
            return Err(too_deep(at));
        }
        let mut members = Vec::new();
        for (key, item) in table.iter() {
            let span = table.get_key_value(key).and_then(|(k, _)| k.span());
            let key_at = self.at(span, self.at(item.span(), at));
            let mut value = match item {
                Item::None => continue,
                Item::Value(v) => self.value(v, key_at, depth + 1)?,
                Item::Table(t) => {
                    let at = self.at(t.span(), key_at);
                    self.table(t, at, depth + 1)?
                }
                Item::ArrayOfTables(list) => {
                    let mut items = Vec::new();
                    for t in list.iter() {
                        let at = self.at(t.span(), key_at);
                        items.push(self.table(t, at, depth + 2)?);
                    }
                    Placed {
                        key_at,
                        at: items.first().map_or(key_at, |i| i.at),
                        value: PlacedValue::Array(items),
                    }
                }
            };
            value.key_at = key_at;
            members.push((key.to_string(), value));
        }
        Ok(Placed {
            key_at: at,
            at,
            value: PlacedValue::Object(members),
        })
    }

    fn value(&mut self, value: &Value, or: Pos, depth: usize) -> Result<Placed, FileError> {
        if depth >= MAX_DEPTH {
            return Err(too_deep(or));
        }
        let at = self.at(value.span(), or);
        let written = value
            .span()
            .and_then(|s| self.places.text.get(s))
            .unwrap_or_default()
            .trim();
        let number = || {
            let text = written.replace('_', "");
            text.strip_prefix('+').unwrap_or(&text).to_string()
        };
        let value = match value {
            Value::String(s) => PlacedValue::Scalar(Json::str(s.value().as_str())),
            Value::Boolean(b) => PlacedValue::Scalar(Json::Bool(*b.value())),
            Value::Integer(i) => {
                let mut text = number();
                if !matches!(json::parse(&text, 1), Ok(Json::Number(_))) {
                    text = i.value().to_string();
                    self.file
                        .notes
                        .push((at, format!("`{written}` is written as {text}.")));
                }
                PlacedValue::Scalar(Json::Number(text))
            }
            Value::Float(_) => {
                let text = number();
                if !matches!(json::parse(&text, 1), Ok(Json::Number(_))) {
                    return Err(fault(at, "`inf` and `nan` have no form in Tegas or JSON."));
                }
                PlacedValue::Scalar(Json::Number(text))
            }
            Value::Datetime(d) => {
                self.file.dates.push(at);
                let text = d.value().to_string();
                let text = match written.get(10..11) {
                    Some(" " | "t") => format!("{}T{}", &written[..10], &written[11..]),
                    _ if written.is_empty() => text,
                    _ => written.to_string(),
                };
                PlacedValue::Scalar(Json::String(text.replace('z', "Z")))
            }
            Value::Array(a) => {
                let mut items = Vec::new();
                for v in a.iter() {
                    items.push(self.value(v, at, depth + 1)?);
                }
                PlacedValue::Array(items)
            }
            Value::InlineTable(t) => return self.table(t, at, depth),
        };
        Ok(Placed {
            key_at: at,
            at,
            value,
        })
    }
}

fn read_toml(text: &str, file: &mut File) -> Result<(), FileError> {
    let places = Places::new(text);
    let document = Document::parse(text).map_err(|e| {
        let at = e.span().map_or(pos(1, 1), |s| places.at(s.start));
        fault(at, format!("This is not right TOML: {}.", e.message()))
    })?;
    let mut reader = Toml { places, file };
    let root = reader.table(document.as_table(), pos(1, 1), 0)?;
    reader.file.documents.push(root);
    Ok(())
}
