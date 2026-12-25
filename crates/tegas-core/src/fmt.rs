//! The standard form (section 10), written from the document tree.

use std::collections::HashSet;

use crate::ast::*;
use crate::block::{classify, Kind};
use crate::inline::entity_follows;
use crate::source::{MAX_BYTES, MAX_LINE};
use crate::value::TypeName;

/// The standard form would be over a limit of section 16.
#[derive(Debug)]
pub(crate) struct TooBig;

#[derive(Clone, Copy, Default)]
struct Ctx {
    table: bool,
    /// The character in the source right after the text.
    next: Option<char>,
}

/// Writes text with all needed escapes and no others.
fn escape(text: &str, ctx: Ctx, out: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let next = chars.get(i + 1).copied().or(ctx.next);
        let needed = match c {
            '\\' | '`' | '*' | '[' | ']' | '{' | '}' => true,
            '_' => {
                let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
                !(ascii(out.chars().next_back()) && ascii(chars.get(i + 1).copied()))
            }
            '<' => next.is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c)),
            '&' => entity_follows(chars[i + 1..].iter().copied()),
            '~' => chars.get(i + 1) == Some(&'~'),
            // A `[` in the text is written `\[`, so only a mark after counts.
            '!' => i + 1 == chars.len() && ctx.next == Some('['),
            '|' => ctx.table,
            _ => false,
        };
        if needed {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Where a value text stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot {
    Inline,
    Cell,
    /// The whole text of a heading with a key path.
    Heading,
    /// The text of a bullet in a `{values}` list.
    Bullet,
}

/// Puts a backslash where a line would not be read as text.
fn line_start(line: &mut String) {
    let chars: Vec<char> = line.chars().collect();
    if matches!(classify(&chars), Kind::Text | Kind::Blank) {
        return;
    }
    let digits = chars.iter().take_while(|c| c.is_ascii_digit()).count();
    line.insert(digits, '\\');
}

/// Escapes a `#` that would close a heading.
fn closing_run(text: &mut String) {
    let hashes = text.len() - text.trim_end_matches('#').len();
    let at = text.len() - hashes;
    if hashes > 0 && (at == 0 || text[..at].ends_with(' ')) {
        text.insert(at, '\\');
    }
}

/// The plain spelling of a value text, or else code, or else escapes.
fn value_text(raw: &str, spot: Spot) -> String {
    let ctx = Ctx {
        table: spot == Spot::Cell,
        next: None,
    };
    let mut plain = String::new();
    escape(raw, ctx, &mut plain);
    match spot {
        Spot::Heading => closing_run(&mut plain),
        Spot::Bullet => line_start(&mut plain),
        _ => {}
    }
    let edges = raw.starts_with(' ') || raw.ends_with(' ');
    if plain == raw && !raw.contains("  ") && !edges {
        return plain;
    }
    let in_cell = spot == Spot::Cell;
    let bar = in_cell && raw.contains("\\|");
    if !(raw.is_empty() || raw.contains('`') || edges || bar) {
        return code_span(raw, in_cell);
    }
    plain
}

/// A formula keeps its code spelling (SPEC 6.5).
fn typed_text(raw: &str, ty: &str, code: bool, spot: Spot) -> String {
    let fits = !(raw.is_empty() || raw.contains('`') || raw.starts_with(' ') || raw.ends_with(' '));
    if ty == "math" && code && fits {
        code_span(raw, spot == Spot::Cell)
    } else {
        value_text(raw, spot)
    }
}

fn code_span(text: &str, table: bool) -> String {
    if table {
        format!("`{}`", text.replace('|', "\\|"))
    } else {
        format!("`{text}`")
    }
}

fn type_text(name: &str, argument: Option<&str>) -> String {
    match argument {
        Some(a) => format!("{name}:{a}"),
        None => name.to_string(),
    }
}

/// Writes inline content. A line break becomes `\n`.
fn inline(content: &[Inline], ctx: Ctx, out: &mut String) {
    for (i, node) in content.iter().enumerate() {
        let next = match content.get(i + 1).map(|n| &n.kind) {
            Some(InlineKind::Link { .. } | InlineKind::Value(_)) => Some('['),
            Some(InlineKind::Code(_)) => Some('`'),
            Some(InlineKind::Emphasis(_) | InlineKind::Strong(_)) => Some('*'),
            Some(InlineKind::SoftBreak) => Some('\n'),
            Some(InlineKind::Text(_)) => None,
            None => ctx.next,
        };
        match &node.kind {
            InlineKind::Text(text) => escape(text, Ctx { next, ..ctx }, out),
            InlineKind::SoftBreak => out.push('\n'),
            InlineKind::Code(text) => out.push_str(&code_span(text, ctx.table)),
            InlineKind::Emphasis(c) | InlineKind::Strong(c) => {
                let mark = if matches!(node.kind, InlineKind::Strong(_)) {
                    "**"
                } else {
                    "*"
                };
                out.push_str(mark);
                inline(
                    c,
                    Ctx {
                        next: Some('*'),
                        ..ctx
                    },
                    out,
                );
                out.push_str(mark);
            }
            InlineKind::Link { address, content } => {
                out.push('[');
                inline(
                    content,
                    Ctx {
                        next: Some(']'),
                        ..ctx
                    },
                    out,
                );
                out.push_str("](");
                out.push_str(address);
                out.push(')');
            }
            InlineKind::Value(v) => {
                let spot = if ctx.table { Spot::Cell } else { Spot::Inline };
                out.push('[');
                out.push_str(&typed_text(&v.raw, &v.type_name, v.code, spot));
                out.push_str("]{");
                out.push_str(&type_text(&v.type_name, v.argument.as_deref()));
                out.push('}');
            }
        }
    }
}

/// The lines of a paragraph, each safe at the start of a line.
fn paragraph(content: &[Inline]) -> Vec<String> {
    let mut text = String::new();
    inline(content, Ctx::default(), &mut text);
    text.split('\n')
        .map(|line| {
            let mut line = line.to_string();
            line_start(&mut line);
            line
        })
        .collect()
}

fn heading(h: &Heading) -> String {
    let mut text = String::new();
    if h.has_key_path() {
        text = value_text(&plain_text(&h.content), Spot::Heading);
    } else {
        inline(&h.content, Ctx::default(), &mut text);
        closing_run(&mut text);
    }
    let mut tags = Vec::new();
    if let Some(tag) = &h.tag {
        tags.push(type_text(tag, h.argument.as_deref()));
    }
    tags.extend(h.options.iter().cloned());
    if let Some(id) = &h.id {
        tags.push(format!("#{id}"));
    }
    let mut line = format!("{} {text}", "#".repeat(h.level));
    if !tags.is_empty() {
        line.push_str(&format!(" {{{}}}", tags.join(" ")));
    }
    line
}

/// Whether a header cell has a T1601 or T1503, for each column.
fn wrong_headers(columns: &[Column]) -> Vec<bool> {
    let mut names = HashSet::new();
    let mut keys = HashSet::new();
    columns
        .iter()
        .enumerate()
        .map(|(n, c)| {
            let new_name = names.insert(c.name.as_str());
            let new_key = c.key.is_empty() || keys.insert(c.key.as_str());
            let misused = c.ty.as_ref().is_some_and(|t| {
                t.known().is_some_and(|ty| {
                    (ty == TypeName::Enum) != t.argument.is_some()
                        || (ty == TypeName::Math && c.list)
                        || ty.is_data_only()
                        || (c.sum && (n == 0 || !ty.can_sum()))
                })
            });
            c.problem.is_some() || !new_name || !new_key || misused
        })
        .collect()
}

fn header_cell(c: &Column, wrong: bool) -> String {
    if wrong {
        return c.source.clone();
    }
    let mut out = String::new();
    escape(
        &c.name,
        Ctx {
            table: true,
            next: None,
        },
        &mut out,
    );
    let mut spec = Vec::new();
    if let Some(ty) = &c.ty {
        spec.push(type_text(&ty.name, ty.argument.as_deref()));
    }
    for (on, word) in [(c.list, "list"), (c.sum, "sum"), (c.optional, "optional")] {
        if on {
            spec.push(word.to_string());
        }
    }
    if c.explicit_key {
        spec.push(format!("#{}", c.key));
    }
    if !spec.is_empty() {
        out.push_str(&format!(" {{{}}}", spec.join(" ")));
    }
    out
}

fn cell(c: &Cell, row: RowKind, ty: &str) -> String {
    match &c.content {
        CellContent::Blank => String::new(),
        CellContent::Rich(content) => {
            let mut out = String::new();
            inline(
                content,
                Ctx {
                    table: true,
                    next: None,
                },
                &mut out,
            );
            out
        }
        CellContent::Value { raw, code, .. } => typed_text(raw, ty, *code, Spot::Cell),
        CellContent::List(items) => items
            .iter()
            .map(|item| {
                let raw = &item.raw;
                if raw.is_empty() {
                    String::new()
                } else if item.bad_comma {
                    // It keeps its commas without a backslash.
                    let mut out = String::new();
                    escape(
                        raw,
                        Ctx {
                            table: true,
                            next: None,
                        },
                        &mut out,
                    );
                    out
                } else if raw.contains(',') {
                    let edges = raw.starts_with(' ') || raw.ends_with(' ');
                    if !raw.contains('`') && !edges && !raw.contains("\\|") {
                        code_span(raw, true)
                    } else {
                        value_text(raw, Spot::Cell).replace(',', "\\,")
                    }
                } else {
                    value_text(raw, Spot::Cell)
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
        CellContent::Marker { label } => {
            let kind = if row == RowKind::Total {
                "total"
            } else {
                "subtotal"
            };
            format!("[{}]{{{kind}}}", value_text(label, Spot::Cell))
        }
    }
}

fn table(t: &Table) -> Result<Vec<String>, TooBig> {
    let header: Vec<String> = t
        .columns
        .iter()
        .zip(wrong_headers(&t.columns))
        .map(|(c, wrong)| header_cell(c, wrong))
        .collect();
    let rows: Vec<Vec<String>> = t
        .rows
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .zip(&t.columns)
                .map(|(c, column)| {
                    let ty = column.ty.as_ref().map_or("", |t| t.name.as_str());
                    cell(c, r.kind, ty)
                })
                .collect()
        })
        .collect();
    let mut widths: Vec<usize> = header.iter().map(|h| h.chars().count().max(1)).collect();
    for row in &rows {
        for (width, text) in widths.iter_mut().zip(row) {
            *width = (*width).max(text.chars().count());
        }
    }
    let line: usize = 1 + widths.iter().map(|w| w + 3).sum::<usize>();
    if line > 1000 {
        widths.iter_mut().for_each(|w| *w = 1);
    } else if line.saturating_mul(rows.len() + 2) > MAX_BYTES {
        return Err(TooBig);
    }
    let write = |cells: &[String]| {
        let mut out = String::from("|");
        for (text, width) in cells.iter().zip(&widths) {
            out.push(' ');
            out.push_str(text);
            out.extend(std::iter::repeat_n(
                ' ',
                width.saturating_sub(text.chars().count()),
            ));
            out.push_str(" |");
        }
        out
    };
    let mut out = vec![write(&header)];
    let mut divider = String::from("|");
    for width in &widths {
        divider.extend(std::iter::repeat_n('-', width + 2));
        divider.push('|');
    }
    out.push(divider);
    out.extend(rows.iter().map(|r| write(r)));
    Ok(out)
}

/// Whether an item holds a paragraph, code block or image after its first block.
fn loose(items: &[Item]) -> bool {
    items.iter().any(|item| {
        item.blocks
            .iter()
            .skip(1)
            .any(|b| !matches!(b.kind, BlockKind::List { .. }))
    })
}

fn block(b: &Block) -> Result<Vec<String>, TooBig> {
    Ok(match &b.kind {
        BlockKind::Heading(h) => vec![heading(h)],
        BlockKind::Paragraph(content) => paragraph(content),
        BlockKind::ValueText { raw, .. } => vec![value_text(raw, Spot::Bullet)],
        BlockKind::Image { alt, path } => {
            let mut out = String::from("![");
            escape(
                alt,
                Ctx {
                    table: false,
                    next: Some(']'),
                },
                &mut out,
            );
            out.push_str(&format!("]({path})"));
            vec![out]
        }
        BlockKind::Code { language, text } => {
            let longest = text
                .lines()
                .map(|l| {
                    l.trim_start_matches(' ')
                        .chars()
                        .take_while(|&c| c == '`')
                        .count()
                })
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(3.max(longest + 1));
            let mut out = vec![format!("{fence}{language}")];
            if let Some(body) = text.strip_suffix('\n') {
                out.extend(body.split('\n').map(String::from));
            }
            out.push(fence);
            out
        }
        BlockKind::List { ordered, items } => {
            let loose = loose(items);
            let mut out = Vec::new();
            for (n, item) in items.iter().enumerate() {
                if loose && n > 0 {
                    out.push(String::new());
                }
                let marker = if *ordered {
                    format!("{}. ", n + 1)
                } else {
                    "- ".to_string()
                };
                let indent = " ".repeat(marker.len());
                let mut first = true;
                for (i, inner) in item.blocks.iter().enumerate() {
                    if loose && i > 0 {
                        out.push(String::new());
                    }
                    for line in block(inner)? {
                        let start = if first { &marker } else { &indent };
                        first = false;
                        out.push(if line.is_empty() {
                            line
                        } else {
                            format!("{start}{line}")
                        });
                    }
                }
            }
            out
        }
        BlockKind::Table(t) => table(t)?,
        BlockKind::Broken(text) => text.split('\n').map(String::from).collect(),
    })
}

/// The standard form of a document.
pub(crate) fn write(front: &[Field], blocks: &[Block]) -> Result<String, TooBig> {
    let mut out = String::from("---\n");
    for field in front {
        out.push_str(&format!("{}: {}\n", field.key, field.raw));
    }
    out.push_str("---\n");
    for b in blocks {
        out.push('\n');
        for line in block(b)? {
            // A line of this many bytes may still have fewer characters.
            if line.len() > MAX_LINE && line.chars().count() > MAX_LINE {
                return Err(TooBig);
            }
            out.push_str(&line);
            out.push('\n');
        }
        if out.len() > MAX_BYTES {
            return Err(TooBig);
        }
    }
    Ok(out)
}
