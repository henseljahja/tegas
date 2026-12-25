//! Stage 2: blocks (section 5), headings, lists and tables, and their inline
//! content. A block with a syntax error becomes `Broken`.

use std::collections::HashMap;

use crate::ast::*;
use crate::diag::{pos, Pos, Sink, Span};
use crate::inline::{self, Ch, Error};
use crate::names::{key_of, parse_key_path};
use crate::source::{Line, Region};
use crate::value::is_slug;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Blank,
    Fence,
    Tilde,
    Heading,
    Quote,
    Table,
    Rule,
    Bullet,
    Number,
    Image,
    Text,
}

impl Kind {
    fn not_allowed(self) -> bool {
        matches!(self, Kind::Quote | Kind::Rule)
    }
}

/// The kind of a line, from its text without indentation and trailing spaces.
pub(crate) fn classify(text: &[char]) -> Kind {
    let Some(&first) = text.first() else {
        return Kind::Blank;
    };
    let starts = |p: &str| p.chars().enumerate().all(|(i, c)| text.get(i) == Some(&c));
    let space_or_end = |i: usize| matches!(text.get(i), None | Some(' '));
    if starts("```") {
        return Kind::Fence;
    }
    if starts("~~~") {
        return Kind::Tilde;
    }
    match first {
        '#' => return Kind::Heading,
        '>' => return Kind::Quote,
        '|' => return Kind::Table,
        _ => {}
    }
    let all = |c: char| text.iter().all(|&x| x == c);
    if (text.len() >= 2 && all('-')) || all('=') || (text.len() >= 3 && (all('*') || all('_'))) {
        return Kind::Rule;
    }
    if matches!(first, '-' | '*' | '+') && space_or_end(1) {
        return Kind::Bullet;
    }
    let digits = text.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && matches!(text.get(digits), Some('.' | ')'))
        && space_or_end(digits + 1)
    {
        return Kind::Number;
    }
    if starts("![") {
        return Kind::Image;
    }
    Kind::Text
}

#[derive(Clone, Copy)]
enum Levels {
    Start,
    After(usize),
    /// The heading before was broken, so the next one is not compared.
    Unknown,
}

enum Raw {
    /// Each line of the paragraph: its number and where its text starts.
    Para(Vec<(usize, usize)>),
    Code {
        language: String,
        text: String,
        span: Span,
    },
    Image(usize, usize),
    List(RawList),
}

struct RawList {
    ordered: bool,
    marker_col: usize,
    items: Vec<RawItem>,
}

struct RawItem {
    start: Pos,
    content_col: usize,
    blocks: Vec<Raw>,
}

struct Parser<'a> {
    lines: &'a [Line],
    levels: Levels,
    /// The tag of the section that the reading is in.
    tag: Option<String>,
}

fn is_known_tag(tag: &str) -> bool {
    crate::names::TAGS.contains(&tag)
}

impl<'a> Parser<'a> {
    fn kind(&self, i: usize) -> Kind {
        let line = &self.lines[i];
        classify(&line.text()[line.indent().min(line.end)..])
    }

    fn first(&self, i: usize) -> Pos {
        pos(i + 1, self.lines[i].indent() + 1)
    }

    fn after(&self, i: usize) -> Pos {
        pos(i + 1, self.lines[i].end + 1)
    }

    fn chars(&self, i: usize, from: usize) -> Vec<Ch> {
        let line = &self.lines[i];
        inline::chars_of(&line.chars, i + 1, from.min(line.end), line.end)
    }

    fn joined(&self, lines: &[(usize, usize)]) -> Vec<Ch> {
        let mut out: Vec<Ch> = Vec::new();
        for (n, &(i, from)) in lines.iter().enumerate() {
            if n > 0 {
                let previous = lines[n - 1].0;
                out.push(Ch {
                    c: '\n',
                    pos: self.after(previous),
                });
            }
            out.extend(self.chars(i, from));
        }
        out
    }

    fn broken(&self, start: usize, end: usize) -> Block {
        let text = self.lines[start..=end]
            .iter()
            .map(|l| l.chars.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        Block {
            span: Span {
                start: self.first(start),
                end: self.after(end),
            },
            kind: BlockKind::Broken(text),
        }
    }

    /// The last line of a code region that opens at `i`, without blank lines at
    /// the end.
    fn region_last(&self, i: usize, region: Region) -> usize {
        let mut last = region.last;
        while last > i && region.close.is_none() && self.lines[last].is_blank() {
            last -= 1;
        }
        last
    }

    fn language(&self, i: usize) -> Result<String, Error> {
        let line = &self.lines[i];
        let text = &line.text()[line.indent()..];
        let ticks = text.iter().take_while(|&&c| c == '`').count();
        let language: String = text[ticks..].iter().skip_while(|&&c| c == ' ').collect();
        let fits = language
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+#.-".contains(&b));
        if fits {
            Ok(language)
        } else {
            Err((1306, self.first(i)))
        }
    }

    /// The code block at `i`. `column` is the content column of its list item.
    fn code(&self, i: usize, region: Region, column: usize) -> Result<Raw, Error> {
        let language = self.language(i)?;
        let Some(close) = region.close else {
            return Err((1306, self.first(i)));
        };
        let mut text = String::new();
        for (n, line) in self.lines.iter().enumerate().take(close).skip(i + 1) {
            let chars = &line.chars;
            let lead = chars.iter().take_while(|&&c| c == ' ').count();
            if lead >= column {
                text.extend(&chars[column..]);
            } else if lead < chars.len() {
                return Err((1304, pos(n + 1, lead + 1)));
            }
            text.push('\n');
        }
        if self.lines[close].indent() < column {
            return Err((1304, self.first(close)));
        }
        Ok(Raw::Code {
            language,
            text,
            span: Span {
                start: self.first(i),
                end: self.after(close),
            },
        })
    }

    fn image(&self, i: usize, from: usize) -> Result<Block, Error> {
        let chars = self.chars(i, from);
        let at = chars.first().map_or(self.first(i), |c| c.pos);
        let bad = (1405, at);
        let text: String = chars.iter().map(|c| c.c).collect();
        // `![alt](path)`: the path holds no `]`, so the last `](` ends the alt.
        let rest = text
            .strip_prefix("![")
            .and_then(|r| r.strip_suffix(')'))
            .ok_or(bad)?;
        let (alt, path) = rest.rsplit_once("](").ok_or(bad)?;
        if crate::value::check(crate::value::TypeName::Evidence, path, None).is_none() {
            return Err(bad);
        }
        let count = alt.chars().count();
        let nodes = inline::parse(&chars[2..2 + count], false)?;
        let alt = match nodes.as_slice() {
            [Inline {
                kind: InlineKind::Text(t),
                ..
            }] if !t.trim().is_empty() => t.clone(),
            _ => return Err(bad),
        };
        Ok(Block {
            span: Span {
                start: at,
                end: self.after(i),
            },
            kind: BlockKind::Image {
                alt,
                path: path.to_string(),
            },
        })
    }

    fn finish_raw(&self, raw: Raw) -> Result<Block, Error> {
        match raw {
            Raw::Para(lines) => {
                let chars = self.joined(&lines);
                let content = inline::parse(&chars, false)?;
                Ok(Block {
                    span: inline::span_of(&chars),
                    kind: BlockKind::Paragraph(content),
                })
            }
            Raw::Code {
                language,
                text,
                span,
            } => Ok(Block {
                span,
                kind: BlockKind::Code { language, text },
            }),
            Raw::Image(i, from) => self.image(i, from),
            Raw::List(list) => self.finish_list(list),
        }
    }

    fn finish_list(&self, list: RawList) -> Result<Block, Error> {
        let values = self.tag.as_deref() == Some("values");
        let mut items = Vec::new();
        for item in list.items {
            let mut blocks = Vec::new();
            for (n, raw) in item.blocks.into_iter().enumerate() {
                match raw {
                    Raw::Para(lines) if values && n == 0 && !list.ordered => {
                        let chars = self.joined(&lines);
                        let value = inline::value_text(&chars, false)?;
                        let span = inline::span_of(&chars);
                        blocks.push(Block {
                            span,
                            kind: BlockKind::ValueText {
                                raw: value.raw,
                                span,
                            },
                        });
                    }
                    raw => blocks.push(self.finish_raw(raw)?),
                }
            }
            let end = blocks.last().map_or(item.start, |b: &Block| b.span.end);
            items.push(Item {
                span: Span {
                    start: item.start,
                    end,
                },
                blocks,
            });
        }
        let span = Span {
            start: items.first().map_or_else(Pos::default, |i| i.span.start),
            end: items.last().map_or_else(Pos::default, |i| i.span.end),
        };
        Ok(Block {
            span,
            kind: BlockKind::List {
                ordered: list.ordered,
                items,
            },
        })
    }

    /// A new item line. Adds the item to the innermost list of the stack.
    fn item(&self, stack: &mut [RawList], i: usize) -> Result<(), Error> {
        let line = &self.lines[i];
        let indent = line.indent();
        let text = &line.text()[indent..];
        let at = self.first(i);
        let digits = text.iter().take_while(|c| c.is_ascii_digit()).count();
        let marker = digits + 1;
        if digits > 0 && text[digits] == ')' {
            return Err((1304, at));
        }
        let spaces = text[marker..].iter().take_while(|&&c| c == ' ').count();
        let rest = &text[marker + spaces..];
        if rest.is_empty() || spaces > 4 || classify(rest) != Kind::Text {
            return Err((1304, at));
        }
        let Some(list) = stack.last_mut() else {
            return Ok(());
        };
        if digits > 0 {
            let written: String = text[..digits].iter().collect();
            if written != (list.items.len() + 1).to_string() {
                return Err((1305, at));
            }
        }
        let content_col = indent + marker + spaces;
        list.items.push(RawItem {
            start: at,
            content_col,
            blocks: vec![Raw::Para(vec![(i, content_col)])],
        });
        Ok(())
    }

    /// Reads a list. Gives the list and the line after it.
    fn list_shape(&self, start: usize) -> Result<(RawList, usize), Error> {
        fn pop(stack: &mut Vec<RawList>) {
            if stack.len() > 1 {
                if let Some(done) = stack.pop() {
                    if let Some(item) = stack.last_mut().and_then(|l| l.items.last_mut()) {
                        item.blocks.push(Raw::List(done));
                    }
                }
            }
        }
        let new_list = |i: usize| RawList {
            ordered: self.kind(i) == Kind::Number,
            marker_col: self.lines[i].indent(),
            items: Vec::new(),
        };
        let mut stack = vec![new_list(start)];
        self.item(&mut stack, start)?;
        let mut after_text = true;
        let mut i = start + 1;
        while i < self.lines.len() {
            let kind = self.kind(i);
            if kind == Kind::Blank {
                after_text = false;
                i += 1;
                continue;
            }
            let indent = self.lines[i].indent();
            let at = self.first(i);
            let column = |l: &RawList| l.items.last().map_or(0, |x| x.content_col);
            if matches!(kind, Kind::Bullet | Kind::Number) {
                let ordered = kind == Kind::Number;
                if let Some(k) = stack.iter().rposition(|l| l.marker_col == indent) {
                    while stack.len() > k + 1 {
                        pop(&mut stack);
                    }
                    if stack[k].ordered != ordered {
                        if k == 0 {
                            break;
                        }
                        pop(&mut stack);
                        stack.push(new_list(i));
                    }
                } else {
                    let inner = stack.last().map_or(0, column);
                    if indent < inner || indent > inner + 3 {
                        return Err((1304, at));
                    }
                    if stack.len() >= 6 {
                        return Err((1009, at));
                    }
                    stack.push(new_list(i));
                }
                self.item(&mut stack, i)?;
                after_text = true;
                i += 1;
                continue;
            }
            if after_text && kind == Kind::Text {
                let cc = stack.last().map_or(0, column);
                if indent < cc || indent > cc + 3 {
                    return Err((1304, at));
                }
                if let Some(Raw::Para(lines)) = stack
                    .last_mut()
                    .and_then(|l| l.items.last_mut())
                    .and_then(|x| x.blocks.last_mut())
                {
                    lines.push((i, indent));
                }
                i += 1;
                continue;
            }
            let owner = stack
                .iter()
                .rposition(|l| column(l) <= indent && indent <= column(l) + 3);
            let Some(k) = owner else {
                let ends = indent == 0
                    && (matches!(
                        kind,
                        Kind::Heading
                            | Kind::Table
                            | Kind::Fence
                            | Kind::Image
                            | Kind::Tilde
                            | Kind::Quote
                            | Kind::Rule
                    ) || (kind == Kind::Text && self.lines[i - 1].is_blank()));
                if ends {
                    break;
                }
                return Err((1304, at));
            };
            while stack.len() > k + 1 {
                pop(&mut stack);
            }
            let cc = stack.last().map_or(0, column);
            let (block, next) = match kind {
                Kind::Text => (Raw::Para(vec![(i, indent)]), i + 1),
                Kind::Image => (Raw::Image(i, indent), i + 1),
                Kind::Fence => match self.lines[i].region {
                    Some(region) => (self.code(i, region, cc)?, region.last + 1),
                    None => return Err((1306, at)),
                },
                _ => return Err((1304, at)),
            };
            after_text = kind == Kind::Text;
            if let Some(item) = stack.last_mut().and_then(|l| l.items.last_mut()) {
                item.blocks.push(block);
            }
            i = next;
        }
        while stack.len() > 1 {
            pop(&mut stack);
        }
        match stack.pop() {
            Some(list) => Ok((list, i)),
            None => Err((1304, self.first(start))),
        }
    }

    /// The line after a broken list.
    fn after_broken_list(&self, start: usize, error: Pos) -> usize {
        let error = error.line - 1;
        let mut i = start;
        while i < self.lines.len() {
            let line = &self.lines[i];
            if i > error && !line.is_blank() && line.indent() == 0 {
                let ends = match self.kind(i) {
                    Kind::Heading
                    | Kind::Table
                    | Kind::Fence
                    | Kind::Image
                    | Kind::Tilde
                    | Kind::Quote
                    | Kind::Rule => true,
                    Kind::Text => self.lines[i - 1].is_blank(),
                    _ => false,
                };
                if ends {
                    break;
                }
            }
            i = line.region.map_or(i + 1, |r| r.last + 1);
        }
        i.min(self.lines.len())
    }

    fn heading(&mut self, i: usize, sink: &mut Sink) -> Result<Block, Error> {
        let line = &self.lines[i];
        let indent = line.indent();
        let text = &line.text()[indent..];
        let bad = (1302, pos(i + 1, 1));
        let level = text.iter().take_while(|&&c| c == '#').count();
        if level >= 7 || text.get(level) != Some(&' ') {
            return Err(bad);
        }
        let start = level + text[level..].iter().take_while(|&&c| c == ' ').count();
        let mut end = text.len();
        let mut heading = Heading {
            level,
            ..Heading::default()
        };
        if let Some(open) = tag_brace(&text[start..]) {
            let open = start + open;
            if open == start {
                return Err(bad);
            }
            let inner: String = text[open + 1..text.len() - 1].iter().collect();
            parse_tags(&inner, &mut heading).ok_or(bad)?;
            end = open;
            while end > start && text[end - 1] == ' ' {
                end -= 1;
            }
        }
        let body = &text[start..end];
        let hashes = body.iter().rev().take_while(|&&c| c == '#').count();
        if body.is_empty()
            || (hashes > 0 && (hashes == body.len() || body[body.len() - hashes - 1] == ' '))
        {
            return Err(bad);
        }
        let wrong_level = match self.levels {
            _ if level == 1 => true,
            Levels::Start => level != 2,
            Levels::After(previous) => level > previous + 1,
            Levels::Unknown => false,
        };
        let level_at = pos(i + 1, 1);
        let chars = inline::chars_of(&line.chars, i + 1, indent + start, indent + end);
        let content = if heading.has_key_path() {
            // Both spellings of a value text give the same node.
            inline::value_text(&chars, false).map(|value| {
                vec![Inline {
                    span: inline::span_of(&chars),
                    kind: InlineKind::Text(value.raw),
                }]
            })
        } else {
            inline::parse(&chars, false).and_then(|content| {
                let marked = content.iter().any(|n| {
                    matches!(
                        n.kind,
                        InlineKind::Emphasis(_) | InlineKind::Strong(_) | InlineKind::Link { .. }
                    )
                });
                if marked {
                    Err(bad)
                } else {
                    Ok(content)
                }
            })
        };
        let content = match content {
            Ok(content) => content,
            Err(error) => {
                // Only one of these errors is reported for one block.
                return Err(if wrong_level { (1303, level_at) } else { error });
            }
        };
        if wrong_level {
            sink.add(1303, level_at, "The heading is at a wrong level");
        }
        let plain = plain_text(&content);
        if heading.has_key_path() {
            heading.path = parse_key_path(&plain);
        }
        heading.key = heading.id.clone().unwrap_or_else(|| key_of(&plain));
        heading.content = content;
        self.levels = Levels::After(level);
        self.tag = heading.tag.clone().filter(|t| is_known_tag(t));
        Ok(Block {
            span: Span {
                start: self.first(i),
                end: self.after(i),
            },
            kind: BlockKind::Heading(Box::new(heading)),
        })
    }

    /// The cells of a table line, as ranges of the characters.
    fn cells(&self, i: usize) -> Option<Vec<(usize, usize)>> {
        let line = &self.lines[i];
        let text = line.text();
        let start = line.indent();
        let mut bars = vec![start];
        let mut j = start + 1;
        while j < text.len() {
            match text[j] {
                '\\' => j += 2,
                '|' => {
                    bars.push(j);
                    j += 1;
                }
                _ => j += 1,
            }
        }
        (bars.len() >= 2 && bars.last() == Some(&(text.len() - 1)))
            .then(|| bars.windows(2).map(|w| (w[0] + 1, w[1])).collect())
    }

    /// The characters of a cell without the spaces around them, and its span.
    fn cell_chars(&self, i: usize, (from, to): (usize, usize)) -> (Vec<Ch>, Span) {
        let line = &self.lines[i];
        let all = inline::chars_of(&line.chars, i + 1, from, to);
        let trimmed = inline::trim(&all).to_vec();
        let span = if trimmed.is_empty() {
            let at = pos(i + 1, from + 1);
            Span { start: at, end: at }
        } else {
            inline::span_of(&trimmed)
        };
        (trimmed, span)
    }

    fn table(&self, start: usize, end: usize) -> Result<Block, Error> {
        let wrong = |i: usize| (1307, self.first(i));
        let header = self.cells(start).ok_or_else(|| wrong(start))?;
        let divider = (start < end)
            .then(|| self.cells(start + 1))
            .flatten()
            .filter(|cells| {
                cells.iter().all(|&range| {
                    let (chars, _) = self.cell_chars(start + 1, range);
                    let text: String = chars.iter().map(|c| c.c).collect();
                    let text = text.strip_prefix(':').unwrap_or(&text);
                    let text = text.strip_suffix(':').unwrap_or(text);
                    !text.is_empty() && text.bytes().all(|b| b == b'-')
                })
            });
        let Some(divider) = divider else {
            // Without a second line the fault is the header line.
            return Err(wrong(if start < end { start + 1 } else { start }));
        };
        if divider.len() != header.len() {
            return Err(wrong(start + 1));
        }
        let mut body = Vec::new();
        for i in start + 2..=end {
            let cells = self.cells(i).filter(|c| c.len() == header.len());
            body.push((i, cells.ok_or_else(|| wrong(i))?));
        }

        let mut columns = Vec::new();
        for &range in &header {
            let (chars, span) = self.cell_chars(start, range);
            columns.push(header_cell(&chars, span)?);
        }
        let mut rows = Vec::new();
        for (i, ranges) in body {
            let mut cells: Vec<Cell> = Vec::new();
            let mut kind = RowKind::Data;
            let mut row_type: Option<String> = None;
            for (n, &range) in ranges.iter().enumerate() {
                let (chars, span) = self.cell_chars(i, range);
                let column = &columns[n];
                let tag = self.tag.as_deref();
                let marker = if n == 0 { inline::marker(&chars) } else { None };
                let content = if let Some(marker) = marker {
                    kind = if marker.type_name == "total" {
                        RowKind::Total
                    } else {
                        RowKind::Subtotal
                    };
                    CellContent::Marker { label: marker.raw }
                } else if chars.is_empty() {
                    CellContent::Blank
                } else if let Some(value) = inline::marker(&chars) {
                    // A marker outside the first cell. The check reports T1606.
                    CellContent::Rich(vec![Inline {
                        span,
                        kind: InlineKind::Value(Box::new(value)),
                    }])
                } else {
                    let key_table = matches!(tag, Some("data" | "map" | "item"));
                    let typed_by_row = key_table && column.key == "value" && column.ty.is_none();
                    let value_text = match tag {
                        None => column.ty.is_some(),
                        Some("list") => column.ty.is_some(),
                        Some(_) => column.ty.is_some() || column.key != "note",
                    };
                    let list = column.list
                        || (typed_by_row
                            && row_type.as_deref().is_some_and(|t| t.ends_with(" list")));
                    if list {
                        CellContent::List(list_items(&chars)?)
                    } else if value_text {
                        let value = inline::value_text(&chars, true)?;
                        CellContent::Value {
                            raw: value.raw,
                            value: None,
                            code: value.code,
                        }
                    } else {
                        CellContent::Rich(inline::parse(&chars, true)?)
                    }
                };
                if column.key == "type" {
                    if let CellContent::Value { raw, .. } = &content {
                        row_type = Some(raw.clone());
                    }
                }
                cells.push(Cell { span, content });
            }
            rows.push(Row {
                kind,
                cells,
                span: Span {
                    start: self.first(i),
                    end: self.after(i),
                },
            });
        }
        Ok(Block {
            span: Span {
                start: self.first(start),
                end: self.after(end),
            },
            kind: BlockKind::Table(Table { columns, rows }),
        })
    }
}

/// Items of a `list` cell: a comma with a space or the end after it ends one.
fn list_items(chars: &[Ch]) -> Result<Vec<ListItem>, Error> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut bad = false;
    let mut i = 0;
    let after = chars
        .last()
        .map_or_else(Pos::default, |c| pos(c.pos.line, c.pos.column + 1));
    let mut push = |from: usize, to: usize, bad: bool| -> Result<(), Error> {
        let part = inline::trim(&chars[from.min(to)..to]);
        if part.is_empty() {
            items.push(ListItem {
                raw: String::new(),
                value: None,
                pos: chars.get(to).map_or(after, |c| c.pos),
                bad_comma: false,
            });
        } else {
            let value = inline::value_text(part, true)?;
            items.push(ListItem {
                raw: value.raw,
                value: None,
                pos: value.pos,
                bad_comma: bad,
            });
        }
        Ok(())
    };
    while i < chars.len() {
        match chars[i].c {
            '\\' => i += 1,
            '`' => {
                if let Some(close) = (i + 1..chars.len()).find(|&k| chars[k].c == '`') {
                    i = close;
                }
            }
            ',' => {
                if matches!(chars.get(i + 1), None | Some(Ch { c: ' ', .. })) {
                    push(start, i, bad)?;
                    start = i + 1;
                    bad = false;
                } else {
                    bad = true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    push(start, chars.len(), bad)?;
    Ok(items)
}

/// The index of the `{` of the tags at the end of a heading.
fn tag_brace(text: &[char]) -> Option<usize> {
    if text.last() != Some(&'}') {
        return None;
    }
    let mut open = None;
    let mut i = 0;
    while i < text.len() - 1 {
        match text[i] {
            '\\' => {
                i += 2;
                if i >= text.len() {
                    // The last `}` is escaped.
                    return None;
                }
                continue;
            }
            '`' => {
                if let Some(close) = text[i + 1..].iter().position(|&c| c == '`') {
                    i += close + 1;
                }
            }
            '{' => open = Some(i),
            _ => {}
        }
        i += 1;
    }
    open.filter(|&o| o == 0 || text[o - 1] == ' ')
}

/// `"#" slug / tag [":" argument] *(space option) [space "#" slug]`
fn parse_tags(inner: &str, heading: &mut Heading) -> Option<()> {
    let mut parts: Vec<&str> = inner.split(' ').collect();
    if let Some(id) = parts.last().and_then(|p| p.strip_prefix('#')) {
        if !is_slug(id) {
            return None;
        }
        heading.id = Some(id.to_string());
        parts.pop();
    }
    let mut parts = parts.into_iter();
    let Some(tag) = parts.next() else {
        return heading.id.as_ref().map(|_| ());
    };
    let (name, argument) = inline::split_type(tag, true)?;
    heading.tag = Some(name.to_string());
    heading.argument = argument.map(String::from);
    for option in parts {
        is_slug(option).then_some(())?;
        heading.options.push(option.to_string());
    }
    Some(())
}

/// `name [space "{" spec "}"]`
fn header_cell(chars: &[Ch], span: Span) -> Result<Column, Error> {
    let source: String = chars.iter().map(|c| c.c).collect();
    let text: Vec<char> = chars.iter().map(|c| c.c).collect();
    let mut column = Column {
        span,
        source,
        ..Column::default()
    };
    let mut name_end = chars.len();
    let mut spec = None;
    if let Some(open) = tag_brace(&text) {
        spec = Some(open + 1..chars.len() - 1);
        name_end = open;
    }
    let name = inline::parse(inline::trim(&chars[..name_end]), true)?;
    let plain = name.iter().all(|n| matches!(n.kind, InlineKind::Text(_)));
    column.name = plain_text(&name);
    if !plain || column.name.is_empty() {
        column.problem = Some(HeaderProblem::Shape);
    }
    if let Some(range) = spec {
        let start = range.start;
        let inner: String = text[range].iter().collect();
        if parse_spec(
            &inner,
            chars.get(start).map_or(span.start, |c| c.pos),
            &mut column,
        )
        .is_none()
        {
            column.problem = Some(HeaderProblem::Shape);
            column.ty = None;
            column.list = false;
            column.sum = false;
            column.optional = false;
            column.explicit_key = false;
            column.key.clear();
        }
    }
    if !column.explicit_key {
        column.key = key_of(&column.name);
    }
    Ok(column)
}

fn parse_spec(inner: &str, at: Pos, column: &mut Column) -> Option<()> {
    let mut parts: Vec<&str> = inner.split(' ').collect();
    if let Some(key) = parts.last().and_then(|p| p.strip_prefix('#')) {
        is_slug(key).then_some(())?;
        column.key = key.to_string();
        column.explicit_key = true;
        parts.pop();
    }
    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else {
        return column.explicit_key.then_some(());
    };
    let (name, argument) = inline::split_type(first, false)?;
    column.ty = Some(TypeSpec {
        name: name.to_string(),
        argument: argument.map(String::from),
        pos: at,
    });
    let mut seen: HashMap<&str, bool> = HashMap::new();
    for option in parts {
        is_slug(option).then_some(())?;
        let flag = match option {
            "list" => &mut column.list,
            "sum" => &mut column.sum,
            "optional" => &mut column.optional,
            _ => {
                column.problem = Some(HeaderProblem::Option);
                continue;
            }
        };
        *flag = true;
        if seen.insert(option, true).is_some() {
            column.problem = Some(HeaderProblem::Option);
        }
    }
    if column.list && column.sum {
        column.problem = Some(HeaderProblem::Option);
    }
    Some(())
}

pub(crate) fn parse(lines: &[Line], body: usize, sink: &mut Sink) -> Vec<Block> {
    let mut p = Parser {
        lines,
        levels: Levels::Start,
        tag: None,
    };
    let mut blocks = Vec::new();
    let mut i = body;
    let count = lines.len();
    while i < count {
        let kind = p.kind(i);
        if kind == Kind::Blank {
            i += 1;
            continue;
        }
        let indent = lines[i].indent();
        // The line after the block, and the block or its error.
        let (next, result): (usize, Result<Block, Error>) = if indent >= 4 || kind.not_allowed() {
            let mut j = i;
            let end = loop {
                let end = match lines[j].region {
                    Some(region) => p.region_last(j, region),
                    None => j,
                };
                j = end + 1;
                let more = j < count
                    && !lines[j].is_blank()
                    && (lines[j].indent() >= 4 || p.kind(j).not_allowed());
                if !more {
                    break end;
                }
            };
            sink.add(1301, p.first(i), "This kind of block is not in the format");
            blocks.push(p.broken(i, end));
            i = end + 1;
            continue;
        } else {
            match kind {
                Kind::Fence | Kind::Tilde => match lines[i].region {
                    Some(region) => {
                        let last = p.region_last(i, region);
                        let result = if kind == Kind::Tilde {
                            Err((1306, p.first(i)))
                        } else {
                            p.code(i, region, 0).and_then(|raw| p.finish_raw(raw))
                        };
                        // Indented code keeps its own lines.
                        (last + 1, result)
                    }
                    None => (i + 1, Err((1306, p.first(i)))),
                },
                Kind::Heading => {
                    let result = p.heading(i, sink);
                    if result.is_err() {
                        p.levels = Levels::Unknown;
                        p.tag = None;
                    }
                    (i + 1, result)
                }
                Kind::Table => {
                    let mut end = i;
                    while end + 1 < count
                        && p.kind(end + 1) == Kind::Table
                        && lines[end + 1].indent() < 4
                    {
                        end += 1;
                    }
                    (end + 1, p.table(i, end))
                }
                Kind::Bullet | Kind::Number => match p.list_shape(i) {
                    Ok((list, next)) => (next, p.finish_list(list)),
                    Err(error) => (p.after_broken_list(i, error.1), Err(error)),
                },
                Kind::Image => (i + 1, p.image(i, indent)),
                _ => {
                    let mut end = i;
                    while end + 1 < count
                        && p.kind(end + 1) == Kind::Text
                        && lines[end + 1].indent() < 4
                    {
                        end += 1;
                    }
                    let text: Vec<(usize, usize)> =
                        (i..=end).map(|n| (n, lines[n].indent())).collect();
                    (end + 1, p.finish_raw(Raw::Para(text)))
                }
            }
        };
        match result {
            Ok(block) => blocks.push(block),
            Err((code, at)) => {
                sink.add(code, at, "This block could not be read");
                let mut end = next.min(count) - 1;
                while end > i && lines[end].is_blank() {
                    end -= 1;
                }
                blocks.push(p.broken(i, end));
            }
        }
        i = next;
    }
    blocks
}
