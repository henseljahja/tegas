//! A formula as MathML Core. The source stays beside it as an annotation.

use std::fmt::Write;

use tegas_core::math::{takes_limits, Accent, Env, Node, Style};

use crate::html::escape;
use crate::model::Formula;

/// The sign with a style, from the mathematical alphabets of Unicode. MathML
/// Core has no other way to say it.
pub(crate) fn styled(c: char, style: Style) -> char {
    let (upper, lower, digit) = match style {
        Style::Upright => return c,
        Style::Bold => (0x1D400, 0x1D41A, 0x1D7CE),
        Style::Blackboard => (0x1D538, 0x1D552, 0x1D7D8),
        Style::Script => (0x1D49C, 0x1D4B6, 0),
    };
    // These are older than the alphabets, and keep their own place.
    let older = match style {
        Style::Blackboard => "CℂHℍNℕPℙQℚRℝZℤ",
        Style::Script => "BℬEℰFℱHℋIℐLℒMℳRℛeℯgℊoℴ",
        _ => "",
    };
    let mut pairs = older.chars();
    while let (Some(plain), Some(special)) = (pairs.next(), pairs.next()) {
        if plain == c {
            return special;
        }
    }
    let at = |base: u32, first: char| char::from_u32(base + (c as u32 - first as u32));
    match c {
        'A'..='Z' => at(upper, 'A'),
        'a'..='z' => at(lower, 'a'),
        '0'..='9' => at(digit, '0'),
        _ => None,
    }
    .unwrap_or(c)
}

fn element(name: &str, text: &str, out: &mut String) {
    let _ = write!(out, "<{name}>");
    escape(text, out);
    let tag = name.split(' ').next().unwrap_or(name);
    let _ = write!(out, "</{tag}>");
}

fn symbol(c: char, out: &mut String) {
    let text = c.to_string();
    if c.is_alphabetic() || "∞∂∇∅".contains(c) {
        // Latin and small Greek letters slant; the rest stand upright.
        let slants = c.is_ascii_alphabetic() || (c.is_alphabetic() && c.is_lowercase());
        let name = if slants {
            "mi"
        } else {
            "mi mathvariant=\"normal\""
        };
        element(name, &text, out);
    } else if "()[]{}|‖∣∥⟨⟩".contains(c) {
        // Only `\left` and `\right` make a delimiter grow.
        element("mo stretchy=\"false\"", &text, out);
    } else {
        element("mo", &text, out);
    }
}

fn fence(c: Option<char>, out: &mut String) {
    if let Some(c) = c {
        element("mo fence=\"true\" stretchy=\"true\"", &c.to_string(), out);
    }
}

fn row(nodes: &[Node], out: &mut String) {
    out.push_str("<mrow>");
    sequence(nodes, out);
    out.push_str("</mrow>");
}

fn is_function(node: &Node) -> bool {
    match node {
        Node::Operator { .. } => true,
        Node::Attach { base, .. } => is_function(base),
        _ => false,
    }
}

/// Whether a function name keeps a thin space from this neighbour.
fn keeps_apart(node: &Node, after: bool) -> bool {
    match node {
        Node::Symbol(c) => c.is_alphanumeric() || (!after && ")]}".contains(*c)),
        Node::Space(_) => false,
        Node::Fence { .. } => !after,
        _ => true,
    }
}

/// Whether a sign after this one stands between two terms.
fn ends_a_term(node: &Node) -> bool {
    match node {
        Node::Symbol(c) => c.is_alphanumeric() || ")]}⟩|‖!∞∅".contains(*c),
        _ => true,
    }
}

fn sequence(nodes: &[Node], out: &mut String) {
    const THIN: &str = "<mspace width=\"0.1667em\"/>";
    for (i, part) in nodes.iter().enumerate() {
        let before = i.checked_sub(1).map(|p| &nodes[p]);
        if is_function(part) && before.is_some_and(|n| keeps_apart(n, false)) {
            out.push_str(THIN);
        }
        match part {
            // A sign with nothing to its left to join stands before its number.
            Node::Symbol(c) if "+−±∓".contains(*c) && !before.is_none_or(ends_a_term) => {
                element("mo form=\"prefix\"", &c.to_string(), out);
            }
            _ => node(part, out),
        }
        let next = nodes.get(i + 1);
        if is_function(part) && next.is_some_and(|n| !is_function(n) && keeps_apart(n, true)) {
            out.push_str(THIN);
        }
    }
}

fn node(n: &Node, out: &mut String) {
    match n {
        Node::Symbol(c) => symbol(*c, out),
        Node::Number(digits) => element("mn", digits, out),
        Node::Group(inner) => row(inner, out),
        Node::Frac(a, b) => {
            out.push_str("<mfrac>");
            row(a, out);
            row(b, out);
            out.push_str("</mfrac>");
        }
        Node::Binom(a, b) => {
            out.push_str("<mrow>");
            fence(Some('('), out);
            out.push_str("<mfrac linethickness=\"0\">");
            row(a, out);
            row(b, out);
            out.push_str("</mfrac>");
            fence(Some(')'), out);
            out.push_str("</mrow>");
        }
        Node::Root { index, body } => match index {
            Some(index) => {
                out.push_str("<mroot>");
                row(body, out);
                row(index, out);
                out.push_str("</mroot>");
            }
            None => {
                out.push_str("<msqrt>");
                sequence(body, out);
                out.push_str("</msqrt>");
            }
        },
        Node::Attach {
            base,
            sub,
            sup,
            primes,
        } => attach(base, sub.as_deref(), sup.as_deref(), *primes, out),
        Node::Operator { name, limits } => {
            if *limits {
                element(
                    "mo movablelimits=\"true\" lspace=\"0\" rspace=\"0\"",
                    name,
                    out,
                );
            } else if name.len() == 1 {
                element("mi mathvariant=\"normal\"", name, out);
            } else {
                element("mi", name, out);
            }
        }
        Node::Fence { open, close, body } => {
            out.push_str("<mrow>");
            fence(*open, out);
            row(body, out);
            fence(*close, out);
            out.push_str("</mrow>");
        }
        Node::Style(style, word) => {
            out.push_str("<mrow>");
            for c in word.chars() {
                let name = if c.is_ascii_digit() {
                    "mn"
                } else {
                    "mi mathvariant=\"normal\""
                };
                element(name, &styled(c, *style).to_string(), out);
            }
            out.push_str("</mrow>");
        }
        Node::Text(words) => {
            // A space at an edge would be dropped.
            let mut words = words.clone();
            if words.starts_with(' ') {
                words.replace_range(..1, "\u{a0}");
            }
            if words.ends_with(' ') {
                words.pop();
                words.push('\u{a0}');
            }
            element("mtext", &words, out);
        }
        Node::Accent(accent, body) => {
            let (mark, under, stretchy) = match accent {
                Accent::Hat => ("ˆ", false, false),
                Accent::Bar => ("¯", false, false),
                Accent::Vector => ("\u{20d7}", false, false),
                Accent::Tilde => ("˜", false, false),
                Accent::Dot => ("˙", false, false),
                Accent::Ddot => ("¨", false, false),
                Accent::Overline => ("‾", false, true),
                Accent::Underline => ("_", true, true),
            };
            let (tag, side) = if under {
                ("munder", "accentunder")
            } else {
                ("mover", "accent")
            };
            let _ = write!(out, "<{tag} {side}=\"true\">");
            row(body, out);
            let _ = write!(out, "<mo stretchy=\"{stretchy}\">{mark}</mo></{tag}>");
        }
        Node::Space(space) => {
            let _ = write!(
                out,
                "<mspace width=\"{:.4}em\"/>",
                f64::from(space.mu()) / 18.0
            );
        }
        Node::Env(env, rows) => environment(*env, rows, out),
    }
}

fn attach(base: &Node, sub: Option<&[Node]>, sup: Option<&[Node]>, primes: u8, out: &mut String) {
    let limits = match base {
        Node::Symbol(c) => takes_limits(*c),
        Node::Operator { limits, .. } => *limits,
        _ => false,
    };
    let top = sup.is_some() || primes > 0;
    let tag = match (limits, sub.is_some(), top) {
        (false, true, true) => "msubsup",
        (false, true, false) => "msub",
        (false, false, _) => "msup",
        (true, true, true) => "munderover",
        (true, true, false) => "munder",
        (true, false, _) => "mover",
    };
    let _ = write!(out, "<{tag}>");
    node(base, out);
    if let Some(sub) = sub {
        row(sub, out);
    }
    if top {
        out.push_str("<mrow>");
        if primes > 0 {
            element("mo", &"′".repeat(usize::from(primes)), out);
        }
        sequence(sup.unwrap_or_default(), out);
        out.push_str("</mrow>");
    }
    let _ = write!(out, "</{tag}>");
}

fn environment(env: Env, rows: &[Vec<Vec<Node>>], out: &mut String) {
    let (open, close) = env.fences();
    out.push_str("<mrow>");
    fence(open, out);
    out.push_str(if env == Env::Aligned {
        "<mtable class=\"aligned\">"
    } else {
        "<mtable>"
    });
    for cells in rows {
        out.push_str("<mtr>");
        for (i, cell) in cells.iter().enumerate() {
            out.push_str(match env {
                Env::Cases => "<mtd class=\"left\">",
                Env::Aligned if i % 2 == 0 => "<mtd class=\"right\">",
                Env::Aligned => "<mtd class=\"left\">",
                _ => "<mtd>",
            });
            sequence(cell, out);
            out.push_str("</mtd>");
        }
        out.push_str("</mtr>");
    }
    out.push_str("</mtable>");
    fence(close, out);
    out.push_str("</mrow>");
}

/// One `math` element.
pub(crate) fn write(formula: &Formula, block: bool, out: &mut String) {
    out.push_str(if block {
        "<math display=\"block\">"
    } else {
        "<math>"
    });
    out.push_str("<semantics>");
    row(&formula.tree, out);
    out.push_str("<annotation encoding=\"application/x-tex\">");
    escape(&formula.source, out);
    out.push_str("</annotation></semantics></math>");
}
