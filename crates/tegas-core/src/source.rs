//! Stage 1: bytes and characters (section 3). It gives the clean text.

use unicode_normalization::UnicodeNormalization;

use crate::diag::{pos, Pos, Sink};
use crate::value::is_forbidden;

pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_LINE: usize = 65536;

/// A code region: the line of the opening fence and of its end.
#[derive(Clone, Copy)]
pub(crate) struct Region {
    pub open: usize,
    /// The closing line, if there is one. Else the region goes to the end.
    pub close: Option<usize>,
    pub last: usize,
}

pub(crate) struct Line {
    /// The clean text. Outside code content a tab is a space.
    pub chars: Vec<char>,
    /// The length without trailing spaces.
    pub end: usize,
    /// Set on the opening line of a code region.
    pub region: Option<Region>,
    /// True for a line between the fences.
    pub content: bool,
}

impl Line {
    pub fn text(&self) -> &[char] {
        &self.chars[..self.end]
    }

    pub fn indent(&self) -> usize {
        self.chars.iter().take_while(|&&c| c == ' ').count()
    }

    pub fn is_blank(&self) -> bool {
        self.end == 0
    }
}

pub(crate) struct Source {
    pub lines: Vec<Line>,
    /// True if a byte order mark, a line ending or a form of a character was
    /// changed on the way to the clean text.
    pub not_nfc: Vec<usize>,
}

/// Splits into lines at LF, CRLF or a lone CR. Returns the lines, whether each
/// one had an ending, and the first line with an ending that is not LF.
fn split(text: &str) -> (Vec<&str>, bool, Option<usize>) {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut other = None;
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&text[start..i]);
                start = i + 1;
            }
            b'\r' => {
                other = other.or(Some(lines.len()));
                lines.push(&text[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let terminated = start == bytes.len() && !bytes.is_empty();
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    (lines, terminated, other)
}

fn nfc_line(line: &str) -> (Vec<char>, Option<usize>) {
    if line.is_ascii() {
        return (line.chars().collect(), None);
    }
    let clean: Vec<char> = line.nfc().collect();
    let mut original = line.chars();
    let mut at = None;
    for (i, &c) in clean.iter().enumerate() {
        if original.next() != Some(c) {
            at = Some(i);
            break;
        }
    }
    if at.is_none() && original.next().is_some() {
        at = Some(clean.len());
    }
    (clean, at)
}

fn fence_start(chars: &[char]) -> Option<(usize, usize)> {
    let indent = chars.iter().take_while(|&&c| c == ' ' || c == '\t').count();
    let ticks = chars[indent..].iter().take_while(|&&c| c == '`').count();
    (ticks >= 3).then_some((indent, ticks))
}

fn tildes(chars: &[char]) -> bool {
    let indent = chars.iter().take_while(|&&c| c == ' ' || c == '\t').count();
    chars[indent..].starts_with(&['~', '~', '~'])
}

fn is_marker(chars: &[char]) -> bool {
    chars.starts_with(&['-', '-', '-']) && chars[3..].iter().all(|&c| c == ' ' || c == '\t')
}

/// Where the reading of blocks starts, and where code regions are looked for.
fn region_start(lines: &[Vec<char>]) -> usize {
    if !lines.first().is_some_and(|l| is_marker(l)) {
        return 0;
    }
    lines
        .iter()
        .skip(1)
        .position(|l| is_marker(l))
        .map_or(1, |i| i + 2)
}

/// Reads the bytes. A `None` result means that checking stops.
pub(crate) fn read(input: &[u8], sink: &mut Sink) -> Option<Source> {
    if input.len() > MAX_BYTES {
        sink.add(1009, pos(1, 1), "The file is larger than 10485760 bytes");
        return None;
    }
    let (text, bad) = match std::str::from_utf8(input) {
        Ok(text) => (text, false),
        Err(e) => (
            std::str::from_utf8(&input[..e.valid_up_to()]).unwrap_or_default(),
            true,
        ),
    };
    let (text, bom) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    if bom {
        sink.add(1002, pos(1, 1), "The file starts with a byte order mark");
    }
    let (mut raw, terminated, mut other) = split(text);
    if bad && (terminated || raw.is_empty()) {
        raw.push("");
    }

    let mut lines = Vec::with_capacity(raw.len());
    let mut not_nfc = Vec::new();
    let mut nfc_at = Vec::new();
    let mut stop: Option<(u16, Pos)> = None;
    let bad_line = bad.then(|| raw.len() - 1);
    for (n, line) in raw.iter().enumerate() {
        if bad_line == Some(n) {
            stop = Some((1001, pos(n + 1, line.chars().count() + 1)));
            break;
        }
        let (chars, changed) = nfc_line(line);
        if chars.len() > MAX_LINE {
            stop = Some((1009, pos(n + 1, MAX_LINE + 1)));
            break;
        }
        if let Some(at) = changed {
            not_nfc.push(n);
            nfc_at.push(pos(n + 1, at + 1));
        }
        lines.push(chars);
    }

    // The format number can stop all work too.
    if let Some(at) = unsupported_format(&lines) {
        stop = Some((1105, at));
    }
    let limit = stop.map_or(usize::MAX, |s| s.1.line);
    if let Some(line) = other.take().filter(|l| l + 1 < limit) {
        let column = lines.get(line).map_or(1, |l| l.len() + 1);
        sink.add(
            1003,
            pos(line + 1, column),
            "A line does not end with a plain line feed",
        );
    }
    for at in nfc_at.into_iter().filter(|a| a.line < limit) {
        sink.add(1004, at, "This line is not in Unicode form NFC");
    }
    if let Some((code, at)) = stop {
        let detail = match code {
            1001 => "The file has bytes that are not UTF-8",
            1009 => "This line has more than 65536 characters",
            _ => "This format number is not known",
        };
        sink.add(code, at, detail);
        return None;
    }

    // Code regions, on a view where a tab counts as a space.
    let count = lines.len();
    let mut regions: Vec<Region> = Vec::new();
    let mut i = region_start(&lines);
    while i < count {
        let found = if let Some((indent, ticks)) = fence_start(&lines[i]) {
            let close = (i + 1..count).find(|&j| {
                let l = &lines[j];
                let lead = l.iter().take_while(|&&c| c == ' ').count();
                let n = l[lead..].iter().take_while(|&&c| c == '`').count();
                lead <= indent + 3 && n >= ticks && l[lead + n..].iter().all(|&c| c == ' ')
            });
            Some(close)
        } else if tildes(&lines[i]) {
            Some((i + 1..count).find(|&j| tildes(&lines[j])))
        } else {
            None
        };
        match found {
            Some(close) => {
                let last = close.unwrap_or(count - 1);
                regions.push(Region {
                    open: i,
                    close,
                    last,
                });
                i = last + 1;
            }
            None => i += 1,
        }
    }

    let mut content = vec![false; count];
    for r in &regions {
        let end = r.close.unwrap_or(count);
        content[r.open + 1..end].iter_mut().for_each(|c| *c = true);
    }

    let mut out = Vec::with_capacity(count);
    for (n, mut chars) in lines.into_iter().enumerate() {
        let inside = content[n];
        if let Some(at) = chars.iter().position(|&c| c != '\t' && is_forbidden(c)) {
            sink.add(1005, pos(n + 1, at + 1), "A hidden or look-alike character");
        }
        if !inside {
            if let Some(at) = chars.iter().position(|&c| c == '\t') {
                sink.add(1008, pos(n + 1, at + 1), "A tab outside a code block");
                chars
                    .iter_mut()
                    .filter(|c| **c == '\t')
                    .for_each(|c| *c = ' ');
            }
        }
        let trailing = chars.iter().rev().take_while(|&&c| c == ' ').count();
        let end = if inside {
            chars.len()
        } else {
            chars.len() - trailing
        };
        out.push(Line {
            chars,
            end,
            region: None,
            content: inside,
        });
    }
    for r in regions {
        out[r.open].region = Some(r);
    }

    // The end of the file: exactly one line feed.
    let mut extra = out.len();
    while extra > 0 && !out[extra - 1].content && out[extra - 1].chars.iter().all(|&c| c == ' ') {
        extra -= 1;
    }
    if extra < out.len() && terminated {
        sink.add(
            1007,
            pos(extra + 1, 1),
            "There are extra blank lines at the end",
        );
    }
    let checked = if terminated { extra } else { out.len() };
    for (n, line) in out.iter().enumerate().take(checked) {
        if !line.content && line.end < line.chars.len() {
            sink.add(
                1006,
                pos(n + 1, line.end + 1),
                "Spaces at the end of the line",
            );
        }
    }
    if !terminated {
        let at = out
            .last()
            .map_or(pos(1, 1), |l| pos(out.len(), l.chars.len() + 1));
        sink.add(1007, at, "The last line has no line feed");
    }
    if terminated {
        out.truncate(extra);
    }
    Some(Source {
        lines: out,
        not_nfc,
    })
}

/// The position of the value, if the front matter names another format.
fn unsupported_format(lines: &[Vec<char>]) -> Option<Pos> {
    if !lines.first().is_some_and(|l| is_marker(l)) {
        return None;
    }
    let end = lines.iter().skip(1).position(|l| is_marker(l))? + 1;
    for (n, line) in lines.iter().enumerate().take(end).skip(1) {
        // A tab counts as a space (SPEC 2).
        let line: Vec<char> = line
            .iter()
            .map(|&c| if c == '\t' { ' ' } else { c })
            .collect();
        if let Some((key, value, column)) = crate::front::split_line(&line) {
            if key == "format" {
                return (value != "1").then(|| pos(n + 1, column));
            }
        }
    }
    None
}
