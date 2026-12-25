//! LaTeX output for LuaLaTeX and XeLaTeX. Every piece of document text goes
//! through `escape`, and formulas are written again from their tree.

use std::fmt::Write;

use sha2::{Digest, Sha256};
use tegas_core::ast::RowKind;
use tegas_core::math::{self, Accent, Node as Math, Space, Style};
use tegas_core::Report;
use tegas_theme::Theme;

use crate::model::{self, Block, Formula, Head, Line, Node};
use crate::{Attachments, RenderError};

/// A LaTeX file and the pictures that must be beside it.
pub struct Latex {
    pub tex: String,
    /// The names that the file uses, and the bytes.
    pub files: Vec<(String, Vec<u8>)>,
}

const PREAMBLE: &str = r"% Made by Tegas. A PDF compiled from this file is not the signed PDF.
% Compile with lualatex or xelatex.
\documentclass{article}
\usepackage{fontspec}
\usepackage{amsmath}
\usepackage{amssymb}
\usepackage{graphicx}
\usepackage{booktabs}
\usepackage{longtable}
\usepackage{hyperref}
\setcounter{MaxMatrixCols}{32}
\setlength{\parindent}{0pt}
\setlength{\parskip}{0.5em}
\newcounter{tegas1}\newcounter{tegas2}\newcounter{tegas3}
\newcounter{tegas4}\newcounter{tegas5}\newcounter{tegas6}
\begin{document}
";

/// The most columns that share the width of the page. More keep their own width.
const MAX_SHARED: usize = 12;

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

fn table(columns: &[Head], rows: &[Line], out: &mut String) {
    let n = columns.len();
    let shared = n <= MAX_SHARED;
    out.push_str(r"\begin{longtable}{");
    for column in columns {
        if shared {
            let _ = write!(out, r"p{{\dimexpr\linewidth/{n}-2\tabcolsep\relax}}");
        } else {
            out.push(if column.right { 'r' } else { 'l' });
        }
    }
    out.push_str("}\n\\toprule\n");
    let cell = |column: &Head, body: &str, out: &mut String| {
        if shared {
            let side = if column.right { "left" } else { "right" };
            let _ = write!(out, r"{{\ragged{side} {body}\par}}");
        } else {
            out.push_str(body);
        }
    };
    for (i, column) in columns.iter().enumerate() {
        if i > 0 {
            out.push_str(" & ");
        }
        let mut name = String::from(r"\textbf{");
        escape(&column.name, &mut name);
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
            inline(body, &mut text);
            if row.kind != RowKind::Data {
                text = format!(r"\textbf{{{text}}}");
            }
            cell(column, &text, out);
        }
        out.push_str(" \\\\\n");
    }
    out.push_str("\\bottomrule\n\\end{longtable}\n\n");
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
            Block::Math(formula) => display(formula, &mut out.tex),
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
            Block::Table { columns, rows } => table(columns, rows, &mut out.tex),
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
    let mut out = Latex {
        tex: PREAMBLE.to_string(),
        files: Vec::new(),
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
