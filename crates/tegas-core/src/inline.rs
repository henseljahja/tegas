//! Inline content (section 6) and value texts.

use crate::ast::{Inline, InlineKind, InlineValue};
use crate::diag::{pos, Pos, Span};
use crate::value::is_slug;

/// One character of the source with its place. A line break is `\n`, placed
/// right after the last character of its line.
#[derive(Clone, Copy)]
pub(crate) struct Ch {
    pub c: char,
    pub pos: Pos,
}

pub(crate) type Error = (u16, Pos);

pub(crate) fn chars_of(line: &[char], number: usize, from: usize, to: usize) -> Vec<Ch> {
    (from..to)
        .map(|i| Ch {
            c: line[i],
            pos: pos(number, i + 1),
        })
        .collect()
}

pub(crate) fn span_of(chars: &[Ch]) -> Span {
    match (chars.first(), chars.last()) {
        (Some(a), Some(b)) => Span {
            start: a.pos,
            end: pos(b.pos.line, b.pos.column + 1),
        },
        _ => Span::default(),
    }
}

pub(crate) fn trim(chars: &[Ch]) -> &[Ch] {
    let start = chars.iter().position(|c| c.c != ' ').unwrap_or(chars.len());
    let end = chars
        .iter()
        .rposition(|c| c.c != ' ')
        .map_or(start, |i| i + 1);
    &chars[start..end]
}

fn at(chars: &[Ch], i: usize) -> Option<char> {
    chars.get(i).map(|c| c.c)
}

fn letter_or_digit(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphabetic() || c.is_numeric())
}

fn space_or_none(c: Option<char>) -> bool {
    matches!(c, None | Some(' ' | '\n'))
}

/// True if `&` starts something like an HTML entity.
pub(crate) fn entity_follows(rest: impl Iterator<Item = char>) -> bool {
    let mut rest = rest.peekable();
    if rest.peek() == Some(&'#') {
        rest.next();
    }
    let mut n = 0;
    for c in rest {
        if c.is_ascii_alphanumeric() {
            n += 1;
        } else {
            return c == ';' && n > 0;
        }
    }
    false
}

/// The error of a character with a meaning that stands alone, if it is one.
fn stray(chars: &[Ch], i: usize) -> Option<u16> {
    let next = at(chars, i + 1);
    match chars[i].c {
        '*' | '[' | ']' | '{' | '}' | '`' => Some(1401),
        '_' => {
            let before = i.checked_sub(1).and_then(|p| at(chars, p));
            let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
            (!(ascii(before) && ascii(next))).then_some(1401)
        }
        '<' => next
            .is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c))
            .then_some(1403),
        '&' => entity_follows(chars[i + 1..].iter().map(|c| c.c)).then_some(1403),
        '~' => (next == Some('~')).then_some(1401),
        '!' => (next == Some('[')).then_some(1405),
        _ => None,
    }
}

fn escape(chars: &[Ch], i: usize) -> Result<char, Error> {
    match at(chars, i + 1) {
        Some(c) if c.is_ascii_punctuation() => Ok(c),
        _ => Err((1402, chars[i].pos)),
    }
}

/// Reads the code span that starts at `i`. Gives its text and the index after it.
fn code_span(chars: &[Ch], i: usize, table: bool) -> Result<(String, usize), Error> {
    let fail = Err((1401, chars[i].pos));
    if at(chars, i + 1) == Some('`') {
        return fail;
    }
    let mut end = i + 1;
    loop {
        match at(chars, end) {
            None | Some('\n') => return fail,
            Some('`') => break,
            _ => end += 1,
        }
    }
    let mut text = String::new();
    let mut j = i + 1;
    while j < end {
        if table && chars[j].c == '\\' && at(chars, j + 1) == Some('|') {
            j += 1;
        }
        text.push(chars[j].c);
        j += 1;
    }
    if text.is_empty()
        || text.starts_with(' ')
        || text.ends_with(' ')
        || at(chars, end + 1) == Some('`')
    {
        return fail;
    }
    Ok((text, end + 1))
}

/// A value text: plain with escapes, or one code span.
pub(crate) struct ValueText {
    pub raw: String,
    pub pos: Pos,
    /// Written as inline code.
    pub code: bool,
}

pub(crate) fn value_text(chars: &[Ch], table: bool) -> Result<ValueText, Error> {
    let chars = trim(chars);
    let start = chars.first().map_or(Pos::default(), |c| c.pos);
    if at(chars, 0) == Some('`') {
        let (raw, end) = code_span(chars, 0, table)?;
        if end != chars.len() {
            return Err((1401, chars[0].pos));
        }
        return Ok(ValueText {
            raw,
            pos: start,
            code: true,
        });
    }
    let mut raw = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i].c {
            '\\' => {
                raw.push(escape(chars, i)?);
                i += 2;
                continue;
            }
            '\n' => raw.push(' '),
            c => {
                if let Some(code) = stray(chars, i) {
                    return Err((code, chars[i].pos));
                }
                raw.push(c);
            }
        }
        i += 1;
    }
    Ok(ValueText {
        raw,
        pos: start,
        code: false,
    })
}

/// The index of the `]` that closes the `[` at `i`.
fn close_bracket(chars: &[Ch], i: usize) -> Option<usize> {
    let mut j = i + 1;
    loop {
        match at(chars, j)? {
            '\n' | '[' => return None,
            ']' => return Some(j),
            '\\' if at(chars, j + 1) != Some('\n') => j += 2,
            '`' => {
                let close = (j + 1..chars.len())
                    .take_while(|&k| chars[k].c != '\n')
                    .find(|&k| chars[k].c == '`');
                j = close.map_or(j + 1, |k| k + 1);
            }
            _ => j += 1,
        }
    }
}

fn close_on_line(chars: &[Ch], from: usize, close: char) -> Option<usize> {
    (from..chars.len())
        .take_while(|&k| chars[k].c != '\n')
        .find(|&k| chars[k].c == close)
}

/// `type [":" argument]` with no spaces.
pub(crate) fn split_type(text: &str, colons: bool) -> Option<(&str, Option<&str>)> {
    let (name, argument) = match text.split_once(':') {
        Some((n, a)) => (n, Some(a)),
        None => (text, None),
    };
    let fits = |a: &str| {
        !a.is_empty()
            && a.bytes().all(|b| {
                b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || (colons && b == b':')
            })
    };
    (is_slug(name) && argument.is_none_or(fits)).then_some((name, argument))
}

fn good_address(address: &str) -> bool {
    let uchar = |c: char| c.is_ascii_graphic() && !"()<>[]{}\\\"|`".contains(c);
    if let Some(key) = address.strip_prefix('#') {
        return !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    }
    ["https://", "http://", "mailto:"].iter().any(|p| {
        address
            .strip_prefix(p)
            .is_some_and(|r| !r.is_empty() && r.chars().all(uchar))
    })
}

#[derive(Default)]
struct Level {
    mark: usize,
    open: Pos,
    nodes: Vec<Inline>,
    text: String,
    text_span: Span,
}

impl Level {
    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.nodes.push(Inline {
                span: self.text_span,
                kind: InlineKind::Text(std::mem::take(&mut self.text)),
            });
        }
    }

    fn put(&mut self, c: char, start: Pos, end: Pos) {
        if self.text.is_empty() {
            self.text_span.start = start;
        }
        if !(c == ' ' && self.text.ends_with(' ')) {
            self.text.push(c);
        }
        self.text_span.end = end;
    }

    fn node(&mut self, span: Span, kind: InlineKind) {
        self.flush();
        self.nodes.push(Inline { span, kind });
    }
}

fn after(c: &Ch) -> Pos {
    pos(c.pos.line, c.pos.column + 1)
}

/// Reads inline content. `link_text` allows only plain text and code.
fn parse_in(chars: &[Ch], table: bool, link_text: bool) -> Result<Vec<Inline>, Error> {
    let mut top = Level::default();
    let mut stack: Vec<Level> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let Ch { c, pos: here } = chars[i];
        // Whether `*` and `**` are open, at any depth.
        let open = [1, 2].map(|n| stack.iter().any(|l| l.mark == n));
        let level = stack.last_mut().unwrap_or(&mut top);
        match c {
            '\\' => {
                let e = escape(chars, i)?;
                level.put(e, here, after(&chars[i + 1]));
                i += 2;
                continue;
            }
            '\n' => {
                let end = chars.get(i + 1).map_or(here, |n| n.pos);
                level.node(Span { start: here, end }, InlineKind::SoftBreak);
            }
            '`' => {
                let (text, end) = code_span(chars, i, table)?;
                let span = Span {
                    start: here,
                    end: after(&chars[end - 1]),
                };
                level.node(span, InlineKind::Code(text));
                i = end;
                continue;
            }
            '*' if !link_text => {
                let n = chars[i..].iter().take_while(|c| c.c == '*').count();
                if n >= 3 {
                    return Err((1406, here));
                }
                let before = i.checked_sub(1).and_then(|p| at(chars, p));
                let next = at(chars, i + n);
                if level.mark == n && !space_or_none(before) {
                    if letter_or_digit(next) {
                        return Err((1406, here));
                    }
                    if let Some(mut done) = stack.pop() {
                        done.flush();
                        let span = Span {
                            start: done.open,
                            end: after(&chars[i + n - 1]),
                        };
                        let kind = if n == 1 {
                            InlineKind::Emphasis(done.nodes)
                        } else {
                            InlineKind::Strong(done.nodes)
                        };
                        stack.last_mut().unwrap_or(&mut top).node(span, kind);
                    }
                } else {
                    if space_or_none(next) {
                        return Err((1401, here));
                    }
                    if letter_or_digit(before) || open[n - 1] {
                        return Err((1406, here));
                    }
                    level.flush();
                    stack.push(Level {
                        mark: n,
                        open: here,
                        ..Level::default()
                    });
                }
                i += n;
                continue;
            }
            '[' if !link_text => {
                let (node, end) = bracket(chars, i, table)?;
                level.node(node.span, node.kind);
                i = end;
                continue;
            }
            _ => {
                if let Some(code) = stray(chars, i) {
                    return Err((code, here));
                }
                level.put(c, here, after(&chars[i]));
            }
        }
        i += 1;
    }
    if let Some(open) = stack.first() {
        return Err((1401, open.open));
    }
    top.flush();
    Ok(top.nodes)
}

/// A link or a typed value, starting at the `[` at `i`.
fn bracket(chars: &[Ch], i: usize, table: bool) -> Result<(Inline, usize), Error> {
    let here = chars[i].pos;
    let fail = (1401, here);
    let close = close_bracket(chars, i).ok_or(fail)?;
    let inner = &chars[i + 1..close];
    let text = |from: usize, to: usize| chars[from..to].iter().map(|c| c.c).collect::<String>();
    match at(chars, close + 1) {
        Some('(') => {
            let end = close_on_line(chars, close + 2, ')').ok_or(fail)?;
            if inner.iter().all(|c| c.c == ' ') {
                return Err(fail);
            }
            let address = text(close + 2, end);
            if !good_address(&address) {
                return Err((1404, here));
            }
            let content = parse_in(inner, table, true)?;
            let span = Span {
                start: here,
                end: after(&chars[end]),
            };
            Ok((
                Inline {
                    span,
                    kind: InlineKind::Link { address, content },
                },
                end + 1,
            ))
        }
        Some('{') => {
            let end = close_on_line(chars, close + 2, '}').ok_or(fail)?;
            let braces = text(close + 2, end);
            let (name, argument) = split_type(&braces, false).ok_or(fail)?;
            let value = value_text(inner, table)?;
            let span = Span {
                start: here,
                end: after(&chars[end]),
            };
            let content_pos = if value.pos == Pos::default() {
                chars[close].pos
            } else {
                value.pos
            };
            Ok((
                Inline {
                    span,
                    kind: InlineKind::Value(Box::new(InlineValue {
                        type_name: name.to_string(),
                        argument: argument.map(String::from),
                        raw: value.raw,
                        value: None,
                        content_pos,
                        type_pos: chars[close + 2].pos,
                        code: value.code,
                    })),
                },
                end + 1,
            ))
        }
        _ => Err(fail),
    }
}

/// Reads the inline content of a paragraph, heading or cell.
pub(crate) fn parse(chars: &[Ch], table: bool) -> Result<Vec<Inline>, Error> {
    parse_in(chars, table, false)
}

/// The whole text is one `[label]{total}` or `[label]{subtotal}`.
pub(crate) fn marker(chars: &[Ch]) -> Option<InlineValue> {
    if at(chars, 0) != Some('[') {
        return None;
    }
    let (node, end) = bracket(chars, 0, true).ok()?;
    match node.kind {
        InlineKind::Value(v)
            if end == chars.len()
                && v.argument.is_none()
                && matches!(v.type_name.as_str(), "total" | "subtotal") =>
        {
            Some(*v)
        }
        _ => None,
    }
}
