//! LaTeX output for LuaLaTeX and XeLaTeX. Every piece of document text goes
//! through `escape`, and formulas are written again from their tree.

use std::fmt::Write;

use sha2::{Digest, Sha256};
use tegas_core::ast::RowKind;
use tegas_core::math::{self, Accent, Node as Math, Space, Style};
use tegas_core::Report;
use tegas_theme::Theme;

use crate::latex_font::{ADVANCE, SAFE};
use crate::model::{self, Block, Formula, Head, Line, Node};
use crate::{Attachments, RenderError};

/// A LaTeX file and the pictures that must be beside it.
pub struct Latex {
    pub tex: String,
    /// The names that the file uses, and the bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// What the user should look at in the compiled PDF.
    pub warnings: Vec<String>,
}

const PREAMBLE: &str = r"% Made by Tegas. A PDF compiled from this file is not the signed PDF.
% Compile with lualatex or xelatex.
\documentclass{article}
\usepackage{fontspec}
\usepackage{amsmath}
\usepackage{graphicx}
\usepackage{booktabs}
\usepackage{longtable}
\usepackage{hyperref}
\setcounter{MaxMatrixCols}{32}
\setlength{\parindent}{0pt}
\setlength{\parskip}{0.5em}
\newcounter{tegas1}\newcounter{tegas2}\newcounter{tegas3}
\newcounter{tegas4}\newcounter{tegas5}\newcounter{tegas6}
";

/// For a document with formulas. The default maths fonts have no digits and no
/// small letters for `\mathbb` and `\mathcal`, and print other signs there.
const MATHS: &str = r"\usepackage{unicode-math}
\setmathfont{STIXTwoMath-Regular.otf}
";

/// The width of the text, in points, of the `article` class at 10 pt.
const TEXT_WIDTH: f64 = 345.0;

/// Whether the text font shows the character. Line feeds are of the writer.
fn safe(c: char) -> bool {
    let n = u32::from(c);
    n == 0x0A || (0x20..0x7F).contains(&n) || SAFE.iter().any(|r| (r.0..=r.1).contains(&n))
}

/// Text as LaTeX shows it, in any place that holds text.
fn escape(text: &str, out: &mut String) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '{' | '}' | '$' | '&' | '#' | '%' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str(r"\textasciicircum{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            // `[` and `*` after `\\` or `\item` would be read as arguments.
            '[' | ']' | '*' => {
                out.push('{');
                out.push(c);
                out.push('}');
            }
            '\'' => out.push_str(r"\textquotesingle{}"),
            '`' => out.push_str(r"\textasciigrave{}"),
            '"' => out.push_str(r"\textquotedbl{}"),
            '<' => out.push_str(r"\textless{}"),
            '>' => out.push_str(r"\textgreater{}"),
            // A place where a long word of a narrow column may break.
            '\u{200b}' => out.push_str(r"\allowbreak{}"),
            // Kinds of space that the font has no sign for.
            '\u{a0}' => out.push('~'),
            '\u{2009}' | '\u{202f}' => out.push_str(r"\,"),
            // A kern keeps two of these from becoming one sign.
            '-' | ',' if chars.peek() == Some(&c) => {
                out.push(c);
                out.push_str(r"\kern0pt{}");
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

/// An address for `\href`. It is already printable ASCII (`model::safe_url`).
fn address(url: &str, out: &mut String) {
    for c in url.chars() {
        match c {
            '%' | '#' | '&' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '\\' | '{' | '}' | '^' | '$' | '~' | '"' => {
                let _ = write!(out, r"\%{:02X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
}

fn inline(nodes: &[Node], out: &mut String) {
    let wrap = |open: &str, body: &[Node], out: &mut String| {
        out.push_str(open);
        inline(body, out);
        out.push('}');
    };
    for node in nodes {
        match node {
            Node::Text(t) => escape(t, out),
            Node::Code(t) => {
                out.push_str(r"\texttt{");
                escape(t, out);
                out.push('}');
            }
            Node::Emph(c) => wrap(r"\emph{", c, out),
            Node::Strong(c) => wrap(r"\textbf{", c, out),
            Node::Keep(c) => wrap(r"\mbox{", c, out),
            Node::Mono(c) => wrap(r"\texttt{", c, out),
            Node::Url(url, c) => {
                out.push_str(r"\href{");
                address(url, out);
                wrap("}{", c, out);
            }
            Node::Jump(n, c) => wrap(&format!(r"\hyperlink{{t{n}}}{{"), c, out),
            Node::Anchor(n) => anchor(*n, out),
            Node::Math(formula) => {
                out.push_str(r"\(");
                maths(&formula.tree, out);
                out.push_str(r"\)");
            }
        }
    }
}

fn anchor(n: usize, out: &mut String) {
    let _ = write!(out, r"\hypertarget{{t{n}}}{{}}");
}

fn maths(nodes: &[Math], out: &mut String) {
    for node in nodes {
        math_node(node, out);
    }
}

fn braced(nodes: &[Math], out: &mut String) {
    out.push('{');
    maths(nodes, out);
    out.push('}');
}

fn delimiter(sign: Option<char>, out: &mut String) {
    match sign {
        None => out.push('.'),
        Some('{') => out.push_str(r"\{"),
        Some('}') => out.push_str(r"\}"),
        Some('‖') => out.push_str(r"\Vert "),
        Some('⟨') => out.push_str(r"\langle "),
        Some('⟩') => out.push_str(r"\rangle "),
        Some(c) => out.push(c),
    }
}

fn math_node(node: &Math, out: &mut String) {
    match node {
        Math::Symbol('−') => out.push('-'),
        Math::Symbol('∗') => out.push('*'),
        Math::Symbol(c) => match math::command_of(*c) {
            Some(name) => {
                out.push('\\');
                out.push_str(name);
                // A name of letters ends at a space.
                if name.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    out.push(' ');
                }
            }
            None => out.push(*c),
        },
        Math::Number(digits) => out.push_str(digits),
        Math::Group(inner) => braced(inner, out),
        Math::Frac(a, b) => {
            out.push_str(r"\frac");
            braced(a, out);
            braced(b, out);
        }
        Math::Binom(a, b) => {
            out.push_str(r"\binom");
            braced(a, out);
            braced(b, out);
        }
        Math::Root { index, body } => {
            out.push_str(r"\sqrt");
            if let Some(index) = index {
                let mut written = String::new();
                maths(index, &mut written);
                // A `]` inside would end the index.
                if written.contains(']') {
                    written = format!("{{{written}}}");
                }
                let _ = write!(out, "[{written}]");
            }
            braced(body, out);
        }
        Math::Attach {
            base,
            sub,
            sup,
            primes,
        } => {
            math_node(base, out);
            // The subscript first: a prime takes the superscript after it.
            if let Some(sub) = sub {
                out.push('_');
                braced(sub, out);
            }
            for _ in 0..*primes {
                out.push('\'');
            }
            if let Some(sup) = sup {
                out.push('^');
                braced(sup, out);
            }
        }
        Math::Operator { name, .. } => {
            if math::is_function(name) {
                let _ = write!(out, r"\{name} ");
            } else {
                let _ = write!(out, r"\operatorname{{{name}}}");
            }
        }
        Math::Fence { open, close, body } => {
            out.push_str(r"\left");
            delimiter(*open, out);
            maths(body, out);
            out.push_str(r"\right");
            delimiter(*close, out);
        }
        Math::Style(style, letters) => {
            out.push_str(match style {
                Style::Blackboard => r"\mathbb{",
                Style::Script => r"\mathcal{",
                Style::Bold => r"\mathbf{",
                Style::Upright => r"\mathrm{",
            });
            out.push_str(letters);
            out.push('}');
        }
        Math::Text(words) => {
            out.push_str(r"\text{");
            escape(words, out);
            out.push('}');
        }
        Math::Accent(accent, body) => {
            out.push_str(match accent {
                Accent::Hat => r"\hat",
                Accent::Bar => r"\bar",
                Accent::Vector => r"\vec",
                Accent::Tilde => r"\tilde",
                Accent::Dot => r"\dot",
                Accent::Ddot => r"\ddot",
                Accent::Overline => r"\overline",
                Accent::Underline => r"\underline",
            });
            braced(body, out);
        }
        Math::Space(space) => out.push_str(match space {
            Space::Thin => r"\,",
            Space::Thick => r"\;",
            Space::Quad => r"\quad ",
            Space::Qquad => r"\qquad ",
        }),
        Math::Env(env, rows) => {
            // The `{}` keeps a `[` or `*` of the first cell from being an
            // argument of `\begin` or `\\`.
            let _ = write!(out, r"\begin{{{}}}{{}}", env.name());
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    out.push_str(r" \\{} ");
                }
                for (j, cell) in row.iter().enumerate() {
                    if j > 0 {
                        out.push_str(" & ");
                    }
                    maths(cell, out);
                }
            }
            let _ = write!(out, r"\end{{{}}}", env.name());
        }
    }
}

fn display(formula: &Formula, out: &mut String) {
    out.push_str("\\[\n");
    maths(&formula.tree, out);
    out.push_str("\n\\]\n");
}

/// How wide a character can be in a table, in points at 10 pt. The bold font is
/// the widest, and no other character is wider than 12 pt.
fn advance(c: char, mono: bool) -> f64 {
    let ascii = u32::from(c)
        .checked_sub(32)
        .and_then(|i| usize::try_from(i).ok());
    match ascii.and_then(|i| ADVANCE.get(i)) {
        _ if mono => 5.25,
        Some(&w) => f64::from(w) / 100.0,
        None => 12.0,
    }
}

/// The widest pieces of a cell: of any word, and of a value or a formula that
/// must stay whole. A word can be made of several nodes.
#[derive(Default)]
struct Pieces {
    piece: f64,
    word: f64,
    whole: f64,
    /// The width of each word that a space has ended.
    words: Vec<f64>,
}

impl Pieces {
    fn add(&mut self, width: f64) {
        self.piece += width;
        self.word = self.word.max(self.piece);
    }

    /// Adds a value or a formula. A line may break before and after it.
    fn stays(&mut self, width: f64) {
        self.add(width);
        self.whole = self.whole.max(width);
    }

    fn text(&mut self, text: &str, mono: bool, kept: bool) {
        for c in text.chars() {
            if c == ' ' && !kept {
                self.words.push(self.piece);
                self.piece = 0.0;
            } else {
                self.add(advance(c, mono));
            }
        }
    }

    fn nodes(&mut self, nodes: &[Node], mono: bool, kept: bool) {
        for node in nodes {
            match node {
                Node::Text(t) => self.text(t, mono, kept),
                Node::Code(t) => self.text(t, true, kept),
                Node::Mono(c) => self.nodes(c, true, kept),
                Node::Keep(c) if kept => self.nodes(c, mono, true),
                Node::Keep(c) => {
                    let mut value = Pieces::default();
                    value.nodes(c, mono, true);
                    self.stays(value.piece);
                }
                Node::Emph(c) | Node::Strong(c) | Node::Url(_, c) | Node::Jump(_, c) => {
                    self.nodes(c, mono, kept);
                }
                Node::Anchor(_) => {}
                Node::Math(formula) => self.stays(maths_width(&formula.tree)),
            }
        }
    }
}

/// The text with a place to break after each character of every word that is
/// wider than `most` points.
fn breakable(text: &str, mono: bool, most: f64) -> String {
    let words: Vec<String> = text
        .split(' ')
        .map(|word| {
            if word.chars().map(|c| advance(c, mono)).sum::<f64>() <= most {
                return word.to_string();
            }
            let letters: Vec<String> = word.chars().map(String::from).collect();
            letters.join("\u{200b}")
        })
        .collect();
    words.join(" ")
}

/// Where the writer of a narrow cell is among its words.
struct Narrow {
    /// The widest word that stays unbroken.
    most: f64,
    /// The width of each word of the cell, across its nodes.
    words: Vec<f64>,
    word: usize,
    /// The word already has something of an earlier node.
    open: bool,
}

impl Narrow {
    /// A place to break before a node that goes on with a word that is too wide.
    fn border(&self, out: &mut Vec<Node>) {
        if self.open && self.words.get(self.word).is_some_and(|&w| w > self.most) {
            out.push(Node::Text("\u{200b}".into()));
        }
    }

    fn text(&mut self, text: &str, mono: bool, out: &mut Vec<Node>) -> String {
        if !text.starts_with(' ') {
            self.border(out);
        }
        self.word += text.matches(' ').count();
        if !text.is_empty() {
            self.open = !text.ends_with(' ');
        }
        breakable(text, mono, self.most)
    }

    /// The nodes of a cell. Values that stay whole are not touched.
    fn nodes(&mut self, nodes: &[Node], mono: bool) -> Vec<Node> {
        let mut out = Vec::new();
        for node in nodes {
            let node = match node {
                Node::Text(t) => Node::Text(self.text(t, mono, &mut out)),
                Node::Code(t) => Node::Code(self.text(t, true, &mut out)),
                Node::Mono(c) => Node::Mono(self.nodes(c, true)),
                Node::Emph(c) => Node::Emph(self.nodes(c, mono)),
                Node::Strong(c) => Node::Strong(self.nodes(c, mono)),
                Node::Url(url, c) => Node::Url(url.clone(), self.nodes(c, mono)),
                Node::Jump(n, c) => Node::Jump(*n, self.nodes(c, mono)),
                Node::Keep(_) | Node::Math(_) => {
                    self.border(&mut out);
                    self.open = true;
                    node.clone()
                }
                Node::Anchor(_) => node.clone(),
            };
            out.push(node);
        }
        out
    }
}

/// The nodes of a cell of a narrow column, with places to break.
fn narrowed(nodes: &[Node], most: f64) -> Vec<Node> {
    let mut pieces = Pieces::default();
    pieces.nodes(nodes, false, false);
    pieces.words.push(pieces.piece);
    Narrow {
        most,
        words: pieces.words,
        word: 0,
        open: false,
    }
    .nodes(nodes, false)
}

/// No less than the width of a formula on one line, in points at 10 pt.
fn maths_width(nodes: &[Math]) -> f64 {
    nodes.iter().map(maths_node_width).sum()
}

fn maths_node_width(node: &Math) -> f64 {
    let letters = |text: &str| 12.0 * text.chars().count() as f64;
    match node {
        Math::Symbol(c) if c.is_alphanumeric() => 11.0,
        // With the space around a relation.
        Math::Symbol(_) => 17.0,
        Math::Number(digits) => 6.0 * digits.len() as f64,
        Math::Group(inner) => maths_width(inner),
        Math::Frac(a, b) | Math::Binom(a, b) => maths_width(a).max(maths_width(b)) + 16.0,
        Math::Root { index, body } => {
            12.0 + index.as_deref().map_or(0.0, maths_width) + maths_width(body)
        }
        Math::Attach {
            base,
            sub,
            sup,
            primes,
        } => {
            let script = |s: &Option<Vec<Math>>| s.as_deref().map_or(0.0, maths_width);
            maths_node_width(base) + script(sub).max(script(sup) + 4.0 * f64::from(*primes)) + 1.0
        }
        Math::Operator { name, .. } => letters(name),
        Math::Fence { body, .. } => maths_width(body) + 20.0,
        Math::Style(_, text) => letters(text),
        Math::Text(words) => letters(words),
        Math::Accent(_, body) => maths_width(body).max(8.0),
        Math::Space(space) => 10.0 * f64::from(space.mu()) / 18.0,
        Math::Env(_, rows) => {
            let columns = rows.first().map_or(0, Vec::len);
            (0..columns)
                .map(|i| {
                    let cells = rows.iter().filter_map(|row| row.get(i));
                    cells.map(|c| maths_width(c)).fold(0.0, f64::max) + 12.0
                })
                .sum::<f64>()
                + 20.0
        }
    }
}

/// The sizes that a table is tried in: the command, how wide its text is beside
/// the text of 10 pt, and the space at each side of a column. The factors are
/// more than 9/10, 8/10 and 7/10, as the small fonts are wider for their size.
const SIZES: [(&str, f64, f64); 4] = [
    ("", 1.0, 6.0),
    (r"\small", 0.93, 4.0),
    (r"\footnotesize", 0.86, 3.0),
    (r"\scriptsize", 0.78, 2.0),
];

/// How much of a word a column takes at the least, in points at 10 pt: first
/// room for any usual word, so that the text gets smaller before such a word
/// breaks, and then room for a few letters.
const LEAST: [f64; 2] = [60.0, 24.0];

struct Layout {
    size: &'static str,
    separation: f64,
    widths: Vec<f64>,
    /// For a column that is narrower than its longest word, the widest word
    /// that stays unbroken, in points at 10 pt.
    narrow: Vec<Option<f64>>,
}

/// Columns that no value runs out of. They are equal when that fits. Otherwise
/// each has room for its longest word. When that is too much, long words break
/// and the text gets smaller. A value that must stay whole is never broken: at
/// last the export stops.
fn layout(columns: &[Head], rows: &[Line]) -> Result<Layout, RenderError> {
    // For each column: its widest word, and its widest value that stays whole.
    let need: Vec<(f64, f64)> = columns
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let mut head = Pieces::default();
            head.text(&column.name, false, false);
            let (mut word, mut whole) = (head.word, 0.0f64);
            for cell in rows.iter().filter_map(|row| row.cells.get(i)) {
                let mut pieces = Pieces::default();
                pieces.nodes(cell, false, false);
                word = word.max(pieces.word);
                whole = whole.max(pieces.whole);
            }
            (word, whole)
        })
        .collect();
    let n = columns.len() as f64;
    let tries = LEAST
        .iter()
        .flat_map(|&l| SIZES.iter().map(move |&s| (l, s)));
    for (floor, (size, factor, separation)) in tries {
        // What each column takes at the least.
        let lows: Vec<f64> = need.iter().map(|w| w.1.max(w.0.min(floor))).collect();
        let room = TEXT_WIDTH - 2.0 * separation * n;
        let words: f64 = need.iter().map(|w| w.0 * factor).sum();
        let least: f64 = lows.iter().map(|w| w * factor).sum();
        if least > room {
            continue;
        }
        let widths: Vec<f64> = if need.iter().all(|w| w.0 * factor <= room / n) {
            vec![room / n; columns.len()]
        } else if words <= room {
            need.iter()
                .map(|w| w.0 * factor + (room - words) / n)
                .collect()
        } else {
            let share = (room - least) / (words - least);
            need.iter()
                .zip(&lows)
                .map(|(w, &low)| (low + (w.0 - low) * share) * factor)
                .collect()
        };
        let narrow = need
            .iter()
            .zip(&widths)
            .map(|(w, &width)| (width + 0.01 < w.0 * factor).then_some(width / factor))
            .collect();
        return Ok(Layout {
            size,
            separation,
            widths,
            narrow,
        });
    }
    let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).take(12).collect();
    Err(RenderError::Latex(format!(
        "The table with the columns {} is too wide for a LaTeX page. Split it into smaller tables, or export a PDF",
        names.join(", ")
    )))
}

fn table(columns: &[Head], rows: &[Line], out: &mut String) -> Result<(), RenderError> {
    let layout = layout(columns, rows)?;
    let _ = write!(
        out,
        "\\begingroup{}\\setlength{{\\tabcolsep}}{{{}pt}}\n\\begin{{longtable}}{{",
        layout.size, layout.separation
    );
    for width in &layout.widths {
        // Rounded down, so that the row is never wider than the text.
        let _ = write!(out, "p{{{:.2}pt}}", (width * 100.0).floor() / 100.0);
    }
    out.push_str("}\n\\toprule\n");
    let cell = |column: &Head, body: &str, out: &mut String| {
        let side = if column.right { "left" } else { "right" };
        let _ = write!(out, r"{{\ragged{side} {body}\par}}");
    };
    for (i, column) in columns.iter().enumerate() {
        if i > 0 {
            out.push_str(" & ");
        }
        let mut name = String::from(r"\textbf{");
        match layout.narrow[i] {
            Some(most) => escape(&breakable(&column.name, false, most), &mut name),
            None => escape(&column.name, &mut name),
        }
        name.push('}');
        cell(column, &name, out);
    }
    out.push_str(" \\\\\n\\midrule\n\\endhead\n");
    for row in rows {
        if row.kind != RowKind::Data {
            out.push_str("\\midrule\n");
        }
        for (i, (body, column)) in row.cells.iter().zip(columns).enumerate() {
            if i > 0 {
                out.push_str(" & ");
            }
            let mut text = String::new();
            match layout.narrow.get(i).copied().flatten() {
                Some(most) => inline(&narrowed(body, most), &mut text),
                None => inline(body, &mut text),
            }
            if row.kind != RowKind::Data {
                text = format!(r"\textbf{{{text}}}");
            }
            cell(column, &text, out);
        }
        out.push_str(" \\\\\n");
    }
    out.push_str("\\bottomrule\n\\end{longtable}\n\\endgroup\n\n");
    Ok(())
}

fn blocks(
    source: &[Block],
    attachments: &Attachments,
    depth: usize,
    out: &mut Latex,
) -> Result<(), RenderError> {
    for block in source {
        match block {
            Block::Heading { level, content } => {
                // A link target stays out of the title of the heading.
                for node in content {
                    if let Node::Anchor(n) = node {
                        anchor(*n, &mut out.tex);
                    }
                }
                out.tex.push_str(match level {
                    2 => r"\section*{",
                    3 => r"\subsection*{",
                    4 => r"\subsubsection*{",
                    5 => r"\paragraph*{",
                    _ => r"\subparagraph*{",
                });
                for node in content {
                    if !matches!(node, Node::Anchor(_)) {
                        inline(std::slice::from_ref(node), &mut out.tex);
                    }
                }
                out.tex.push_str("}\n\n");
            }
            Block::Paragraph(content) => {
                inline(content, &mut out.tex);
                out.tex.push_str("\n\n");
            }
            Block::Math(formula) => {
                if maths_width(&formula.tree) > TEXT_WIDTH && out.warnings.is_empty() {
                    out.warnings.push(
                        "A formula may be wider than the page and be cut off there. Check the compiled PDF"
                            .into(),
                    );
                }
                display(formula, &mut out.tex);
            }
            Block::List { ordered, items, .. } => {
                // `list` nests as deep as a document can; `itemize` does not.
                let level = depth + 1;
                if *ordered {
                    let _ = writeln!(
                        out.tex,
                        r"\begin{{list}}{{\arabic{{tegas{level}}}.}}{{\usecounter{{tegas{level}}}}}"
                    );
                } else {
                    out.tex.push_str("\\begin{list}{\\textbullet}{}\n");
                }
                for item in items {
                    out.tex.push_str(r"\item{} ");
                    self::blocks(item, attachments, level, out)?;
                }
                out.tex.push_str("\\end{list}\n\n");
            }
            Block::Code { text, .. } => {
                out.tex.push_str(
                    "\\begingroup\\ttfamily\\small\\frenchspacing\\setlength{\\parskip}{0pt}\n",
                );
                for line in text.lines() {
                    out.tex.push_str(r"\mbox{}");
                    for (i, part) in line.replace('\t', "    ").split(' ').enumerate() {
                        if i > 0 {
                            out.tex.push_str("\\ ");
                        }
                        escape(part, &mut out.tex);
                    }
                    out.tex.push_str("\\par\n");
                }
                out.tex.push_str("\\endgroup\n\n");
            }
            Block::Image {
                anchor: at,
                alt,
                path,
            } => {
                let (bytes, picture) = model::image(path, attachments)?;
                let ending = match picture.mime {
                    "image/png" => "png",
                    "image/jpeg" => "jpg",
                    _ => {
                        return Err(RenderError::BadImage {
                            name: path.clone(),
                            why: "LaTeX cannot show a GIF. Use a PNG or JPEG file",
                        })
                    }
                };
                // Named by its bytes, so the name is safe and never of another picture.
                let hash: String = Sha256::digest(bytes)
                    .iter()
                    .take(8)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let name = format!("image-{hash}.{ending}");
                if *at > 0 {
                    anchor(*at, &mut out.tex);
                }
                let _ = writeln!(
                    out.tex,
                    r"\includegraphics[width=0.8\linewidth,height=0.8\textheight,keepaspectratio]{{{name}}}"
                );
                out.tex.push_str("\n{\\small ");
                escape(alt, &mut out.tex);
                out.tex.push_str("\\par}\n\n");
                if !out.files.iter().any(|f| f.0 == name) {
                    out.files.push((name, bytes.to_vec()));
                }
            }
            Block::Table { columns, rows } => table(columns, rows, &mut out.tex)?,
        }
    }
    Ok(())
}

/// A LaTeX file of a document that has no errors. The bytes are not fixed, and
/// a PDF compiled from the file is not the sealed or signed PDF.
pub fn render_latex(
    report: &Report,
    theme: &Theme,
    attachments: &Attachments,
) -> Result<Latex, RenderError> {
    let model = model::build(report, theme)?;
    let maths = if model.maths { MATHS } else { "" };
    let mut out = Latex {
        tex: format!("{PREAMBLE}{maths}\\begin{{document}}\n"),
        files: Vec::new(),
        warnings: Vec::new(),
    };
    out.tex.push_str("{\\LARGE\\bfseries ");
    escape(&model.title, &mut out.tex);
    out.tex.push_str("\\par}\n\n");
    for (key, value) in &model.meta {
        out.tex.push_str("\\textbf{");
        escape(key, &mut out.tex);
        out.tex.push_str(":} ");
        escape(value, &mut out.tex);
        out.tex.push_str("\\par\n");
    }
    out.tex.push('\n');
    blocks(&model.blocks, attachments, 0, &mut out)?;
    out.tex.push_str("\\end{document}\n");
    // A character that the font lacks would vanish from the compiled PDF.
    if let Some(c) = out.tex.chars().find(|&c| !safe(c)) {
        return Err(RenderError::Latex(format!(
            "The LaTeX export cannot show `{c}` (U+{:04X}): its font does not have it. Change the text, or export a PDF",
            u32::from(c)
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped(text: &str) -> String {
        let mut out = String::new();
        escape(text, &mut out);
        out
    }

    #[test]
    fn every_special_character_is_escaped() {
        assert_eq!(
            escaped(r"\{}$&#^_%~"),
            r"\textbackslash{}\{\}\$\&\#\textasciicircum{}\_\%\textasciitilde{}"
        );
        assert_eq!(escaped("[a]*"), "{[}a{]}{*}");
        assert_eq!(
            escaped("a---b,,c"),
            r"a-\kern0pt{}-\kern0pt{}-b,\kern0pt{},c"
        );
        assert_eq!(
            escaped("`'\"<>"),
            r"\textasciigrave{}\textquotesingle{}\textquotedbl{}\textless{}\textgreater{}"
        );
        assert_eq!(escaped("a\r\n\0b"), "a   b");
    }

    #[test]
    fn an_address_cannot_leave_its_braces() {
        let mut out = String::new();
        address(r"https://a.example/}{\input~^$#%&_", &mut out);
        assert_eq!(
            out,
            r"https://a.example/\%7D\%7B\%5Cinput\%7E\%5E\%24\#\%\&\_"
        );
    }

    #[test]
    fn formulas_are_written_from_their_tree() {
        for (source, want) in [
            (r"x_a'^2", r"x_{a}'^{2}"),
            (r"\sqrt[3]{x}-\alpha b", r"\sqrt[3]{x}-\alpha b"),
            (r"\left\{ x \right.", r"\left\{x\right."),
            (r"\% \# \$ \& \_", r"\%\#\$\&\_"),
            (r"\text{a \{b\} \%}", r"\text{a \{b\} \%}"),
            (
                r"\begin{pmatrix}[1] & 2 \\ [3] & *\end{pmatrix}",
                r"\begin{pmatrix}{}[1] & 2 \\{} [3] & *\end{pmatrix}",
            ),
        ] {
            let tree = math::parse(source, true).unwrap();
            let mut out = String::new();
            maths(&tree, &mut out);
            assert_eq!(out, want, "{source}");
            // What is written is in the subset, and says the same again.
            let again = math::parse(&out.replace("{}", ""), true);
            if !source.starts_with(r"\begin") {
                assert_eq!(again.unwrap(), tree, "{source}");
            }
        }
    }
}
