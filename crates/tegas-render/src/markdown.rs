//! GitHub Flavored Markdown output. Values are shown as a reader sees them, and
//! document text never becomes Markdown or HTML.

use std::fmt::Write;

use tegas_core::Report;
use tegas_theme::Theme;

use crate::model::{self, Block, Head, Line, Node};
use crate::RenderError;

/// Text that Markdown shows as it is.
fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '~' | '|' | '$' | '#' | '!' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

/// Stops the start of a line from being read as a list or a rule.
fn line_start(text: &str) -> String {
    let text = text.trim();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && text[digits..].starts_with(['.', ')']) {
        format!("{}\\{}", &text[..digits], &text[digits..])
    } else if text.starts_with(['-', '+', '=']) {
        format!("\\{text}")
    } else {
        text.to_string()
    }
}

/// The longest run of backticks.
fn backticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// An address in a link. Markdown reads `&amp;` and its kind there. The name of
/// a `file` is also percent decoded, but a URL already is encoded.
fn address(url: &str, file: bool, out: &mut String) {
    for c in url.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '%' if file => out.push_str("%25"),
            ' ' | '(' | ')' | '<' | '>' | '\\' | '|' | '"' => {
                let _ = write!(out, "%{:02X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
}

/// `cell` is true in a table, where a bare `|` ends the cell.
fn inline(nodes: &[Node], cell: bool, out: &mut String) {
    let code = |text: &str| {
        if cell {
            text.replace('|', "\\|")
        } else {
            text.to_string()
        }
    };
    for node in nodes {
        match node {
            Node::Text(t) => escape(t, out),
            Node::Code(t) => {
                let fence = "`".repeat(backticks(t) + 1);
                let pad = if t.starts_with(['`', ' ']) || t.ends_with(['`', ' ']) {
                    " "
                } else {
                    ""
                };
                let _ = write!(out, "{fence}{pad}{}{pad}{fence}", code(t));
            }
            Node::Emph(c) => marked("*", c, cell, out),
            Node::Strong(c) => marked("**", c, cell, out),
            Node::Keep(c) | Node::Mono(c) | Node::Jump(_, c) => inline(c, cell, out),
            Node::Url(url, c) => {
                out.push('[');
                inline(c, cell, out);
                out.push_str("](");
                address(url, false, out);
                out.push(')');
            }
            Node::Anchor(_) => {}
            // The source holds no backtick and no line break.
            Node::Math(formula) => {
                let _ = write!(out, "$`{}`$", code(&formula.source));
            }
        }
    }
}

/// Emphasis, with the spaces at its ends outside the marks.
fn marked(mark: &str, nodes: &[Node], cell: bool, out: &mut String) {
    let mut body = String::new();
    inline(nodes, cell, &mut body);
    let core = body.trim();
    if core.is_empty() {
        out.push_str(&body);
        return;
    }
    let lead = &body[..body.len() - body.trim_start().len()];
    let tail = &body[body.trim_end().len()..];
    let _ = write!(out, "{lead}{mark}{core}{mark}{tail}");
}

fn text_of(nodes: &[Node]) -> String {
    let mut out = String::new();
    inline(nodes, false, &mut out);
    out
}

fn table(columns: &[Head], rows: &[Line], out: &mut String) {
    out.push('|');
    for column in columns {
        out.push(' ');
        escape(&column.name, out);
        out.push_str(" |");
    }
    out.push_str("\n|");
    for column in columns {
        out.push_str(if column.right { " ---: |" } else { " --- |" });
    }
    for row in rows {
        out.push_str("\n|");
        for cell in &row.cells {
            out.push(' ');
            inline(cell, true, out);
            out.push_str(" |");
        }
    }
}

/// One block, without an empty line after it.
fn block(block: &Block) -> String {
    let mut out = String::new();
    match block {
        Block::Heading { level, content } => {
            let _ = write!(out, "{} {}", "#".repeat(*level), text_of(content).trim());
        }
        Block::Paragraph(content) => out = line_start(&text_of(content)),
        Block::Math(formula) => {
            let _ = write!(out, "```math\n{}\n```", formula.source);
        }
        Block::List {
            ordered,
            tight,
            items,
        } => {
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(if *tight { "\n" } else { "\n\n" });
                }
                let marker = if *ordered {
                    format!("{}. ", i + 1)
                } else {
                    "- ".to_string()
                };
                let parts: Vec<String> = item.iter().map(self::block).collect();
                let body = parts.join(if *tight { "\n" } else { "\n\n" });
                for (n, line) in body.split('\n').enumerate() {
                    if n == 0 {
                        out.push_str(&marker);
                    } else {
                        out.push('\n');
                        if !line.is_empty() {
                            out.push_str(&" ".repeat(marker.len()));
                        }
                    }
                    out.push_str(line);
                }
            }
        }
        Block::Code { language, text } => {
            let fence = "`".repeat((backticks(text) + 1).max(3));
            let language: String = language
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || "-_+.#".contains(*c))
                .collect();
            let end = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            let _ = write!(out, "{fence}{language}\n{text}{end}{fence}");
        }
        Block::Image { alt, path, .. } => {
            out.push_str("![");
            escape(alt, &mut out);
            out.push_str("](");
            address(path, true, &mut out);
            out.push(')');
        }
        Block::Table { columns, rows } => table(columns, rows, &mut out),
    }
    out
}

/// A Markdown file of a document that has no errors. Pictures are linked by the
/// names that the document uses.
pub fn render_markdown(report: &Report, theme: &Theme) -> Result<String, RenderError> {
    let model = model::build(report, theme)?;
    let mut out = String::from("# ");
    escape(&model.title, &mut out);
    out.push('\n');
    for (i, (key, value)) in model.meta.iter().enumerate() {
        // A backslash at the end of a line breaks it.
        out.push_str(if i == 0 { "\n**" } else { "\\\n**" });
        escape(key, &mut out);
        out.push_str(":** ");
        escape(value, &mut out);
    }
    if !model.meta.is_empty() {
        out.push('\n');
    }
    for one in &model.blocks {
        out.push('\n');
        out.push_str(&block(one));
        out.push('\n');
    }
    Ok(out)
}
