//! Word maths (OMML): writing the tree of a formula, and reading what Word
//! shows back into the maths subset. A part that the subset cannot say is an
//! error, never left out in silence.

use std::fmt::Write;

use roxmltree::Node as Xml;
use tegas_core::math::{self, takes_limits, Accent, Env, Node, Space, Style};

use crate::xml::{attr, child, children, esc};

pub(crate) const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

fn run(properties: &str, text: &str, out: &mut String) {
    let _ = write!(out, "<m:r>");
    if !properties.is_empty() {
        let _ = write!(out, "<m:rPr>{properties}</m:rPr>");
    }
    let _ = write!(out, "<m:t xml:space=\"preserve\">{}</m:t></m:r>", esc(text));
}

const UPRIGHT: &str = "<m:sty m:val=\"p\"/>";

fn part(tag: &str, nodes: &[Node], block: bool, out: &mut String) {
    let _ = write!(out, "<m:{tag}>");
    sequence(nodes, block, out);
    let _ = write!(out, "</m:{tag}>");
}

fn sequence(nodes: &[Node], block: bool, out: &mut String) {
    for n in nodes {
        node(n, block, out);
    }
}

fn delimited(
    open: Option<char>,
    close: Option<char>,
    out: &mut String,
    inner: impl FnOnce(&mut String),
) {
    let side = |c: Option<char>| c.map_or(String::new(), String::from);
    let _ = write!(
        out,
        "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr><m:e>",
        esc(&side(open)),
        esc(&side(close))
    );
    inner(out);
    out.push_str("</m:e></m:d>");
}

/// Holds the left side of a cell that is empty or starts with a relation:
/// LibreOffice shows `¿` there without it.
const NOTHING: &str = "\u{200b}";

fn needs_left_side(cell: &[Node]) -> bool {
    match cell.first() {
        None => true,
        Some(Node::Symbol(c)) => "=<>≤≥≠≈≡∼≃≅≪≫∝→⇒⇔↦∈∉⊂⊆⊃⊇".contains(*c),
        _ => false,
    }
}

fn matrix(env: Env, rows: &[Vec<Vec<Node>>], block: bool, out: &mut String) {
    let columns = rows.first().map_or(0, Vec::len);
    out.push_str("<m:m><m:mPr><m:mcs>");
    for i in 0..columns {
        let side = match env {
            Env::Cases => "left",
            Env::Aligned if i % 2 == 0 => "right",
            Env::Aligned => "left",
            _ => "center",
        };
        let _ = write!(
            out,
            "<m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{side}\"/></m:mcPr></m:mc>"
        );
    }
    out.push_str("</m:mcs></m:mPr>");
    for row in rows {
        out.push_str("<m:mr>");
        for cell in row {
            out.push_str("<m:e>");
            if needs_left_side(cell) {
                run("", NOTHING, out);
            }
            sequence(cell, block, out);
            out.push_str("</m:e>");
        }
        out.push_str("</m:mr>");
    }
    out.push_str("</m:m>");
}

fn node(n: &Node, block: bool, out: &mut String) {
    match n {
        Node::Symbol(c) => {
            let upright = (c.is_uppercase() && !c.is_ascii()) || "∞∂∇∅".contains(*c);
            let look = if upright { UPRIGHT } else { "" };
            run(look, &c.to_string(), out);
        }
        Node::Number(digits) => run("", digits, out),
        Node::Group(inner) => sequence(inner, block, out),
        Node::Frac(a, b) => {
            out.push_str("<m:f>");
            part("num", a, block, out);
            part("den", b, block, out);
            out.push_str("</m:f>");
        }
        Node::Binom(a, b) => delimited(Some('('), Some(')'), out, |out| {
            out.push_str("<m:f><m:fPr><m:type m:val=\"noBar\"/></m:fPr>");
            part("num", a, block, out);
            part("den", b, block, out);
            out.push_str("</m:f>");
        }),
        Node::Root { index, body } => {
            out.push_str("<m:rad>");
            match index {
                Some(index) => part("deg", index, block, out),
                None => out.push_str("<m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>"),
            }
            part("e", body, block, out);
            out.push_str("</m:rad>");
        }
        Node::Attach {
            base,
            sub,
            sup,
            primes,
        } => {
            let mut top = Vec::new();
            top.extend((0..*primes).map(|_| Node::Symbol('′')));
            top.extend(sup.iter().flatten().cloned());
            let has_top = sup.is_some() || *primes > 0;
            attach(
                base,
                sub.as_deref(),
                has_top.then_some(&top[..]),
                block,
                out,
            );
        }
        Node::Operator { name, .. } => run(UPRIGHT, name, out),
        Node::Fence { open, close, body } => {
            delimited(*open, *close, out, |out| sequence(body, block, out));
        }
        Node::Style(style, word) => {
            let look = match style {
                Style::Blackboard => "<m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/>",
                Style::Script => "<m:scr m:val=\"script\"/><m:sty m:val=\"p\"/>",
                Style::Bold => "<m:sty m:val=\"b\"/>",
                Style::Upright => UPRIGHT,
            };
            run(look, word, out);
        }
        Node::Text(words) => run("<m:nor/>", words, out),
        Node::Accent(accent, body) => {
            let Some(mark) = accent.mark() else {
                let side = if *accent == Accent::Overline {
                    "top"
                } else {
                    "bot"
                };
                let _ = write!(out, "<m:bar><m:barPr><m:pos m:val=\"{side}\"/></m:barPr>");
                part("e", body, block, out);
                out.push_str("</m:bar>");
                return;
            };
            let _ = write!(out, "<m:acc><m:accPr><m:chr m:val=\"{mark}\"/></m:accPr>");
            part("e", body, block, out);
            out.push_str("</m:acc>");
        }
        Node::Space(space) => {
            let text = match space {
                Space::Thin => "\u{2009}",
                Space::Thick => "\u{2004}",
                Space::Quad => "\u{2003}",
                Space::Qquad => "\u{2003}\u{2003}",
            };
            run("", text, out);
        }
        Node::Env(env, rows) => match env.fences() {
            (None, None) => matrix(*env, rows, block, out),
            (open, close) => delimited(open, close, out, |out| matrix(*env, rows, block, out)),
        },
    }
}

fn attach(base: &Node, sub: Option<&[Node]>, top: Option<&[Node]>, block: bool, out: &mut String) {
    let under_and_over = block
        && match base {
            Node::Symbol(c) => takes_limits(*c),
            Node::Operator { limits, .. } => *limits,
            _ => false,
        };
    let base = std::slice::from_ref(base);
    if under_and_over {
        if top.is_some() {
            out.push_str("<m:limUpp><m:e>");
        }
        match sub {
            Some(sub) => {
                out.push_str("<m:limLow>");
                part("e", base, block, out);
                part("lim", sub, block, out);
                out.push_str("</m:limLow>");
            }
            None => sequence(base, block, out),
        }
        if let Some(top) = top {
            out.push_str("</m:e>");
            part("lim", top, block, out);
            out.push_str("</m:limUpp>");
        }
        return;
    }
    let tag = match (sub.is_some(), top.is_some()) {
        (true, true) => "sSubSup",
        (true, false) => "sSub",
        _ => "sSup",
    };
    let _ = write!(out, "<m:{tag}>");
    part("e", base, block, out);
    if let Some(sub) = sub {
        part("sub", sub, block, out);
    }
    if let Some(top) = top {
        part("sup", top, block, out);
    }
    let _ = write!(out, "</m:{tag}>");
}

/// A formula as `m:oMath`, inside `m:oMathPara` for one on its own line.
pub(crate) fn write(tree: &[Node], block: bool, out: &mut String) {
    if block {
        out.push_str("<m:oMathPara>");
    }
    out.push_str("<m:oMath>");
    sequence(tree, block, out);
    out.push_str("</m:oMath>");
    if block {
        out.push_str("</m:oMathPara>");
    }
}

/// Why a formula of a file cannot be said in the subset.
pub(crate) type Unsaid = String;

fn val<'a>(properties: Option<Xml<'a, '_>>, name: &str) -> Option<&'a str> {
    attr(child(properties?, name)?, "val")
}

fn set(properties: Option<Xml>, name: &str) -> bool {
    properties
        .and_then(|p| child(p, name))
        .is_some_and(|n| !matches!(attr(n, "val"), Some("0" | "off" | "false")))
}

struct Reader {
    out: String,
    /// A plain space stood after a digit.
    space: bool,
    /// Inside `m:eqArr`, where `&` marks the place that lines align at.
    marks: bool,
}

impl Reader {
    fn push(&mut self, text: &str) -> Result<(), Unsaid> {
        // Without this, `2 3` would read as 23.
        if std::mem::take(&mut self.space) && text.starts_with(|c: char| c.is_ascii_digit()) {
            self.out.push_str("\\,");
        }
        self.out.push_str(text);
        // Far above the limit of a formula, to bound the work.
        if self.out.len() > 4 * math::MAX_CHARS {
            return Err("it is too long".into());
        }
        Ok(())
    }

    /// A command ends with a space, so that a letter may follow.
    fn command(&mut self, name: &str) -> Result<(), Unsaid> {
        self.push("\\")?;
        self.push(name)?;
        if name.ends_with(|c: char| c.is_ascii_alphabetic()) {
            self.push(" ")?;
        }
        Ok(())
    }

    fn sign(&mut self, c: char) -> Result<(), Unsaid> {
        match c {
            ' ' => {
                self.space |= self.out.ends_with(|c: char| c.is_ascii_digit());
                Ok(())
            }
            '\u{200b}' => Ok(()),
            '−' | '-' => self.push("-"),
            '∗' => self.push("*"),
            '′' => self.push("'"),
            c if c.is_ascii_alphanumeric() || "+*=/<>()[]|,.;:!?'".contains(c) => {
                self.push(c.encode_utf8(&mut [0; 4]))
            }
            '\u{2009}' => self.command(","),
            '\u{2004}' | '\u{2005}' => self.command(";"),
            '\u{2003}' => self.command("quad"),
            c => match math::command_of(c) {
                Some(name) => self.command(name),
                None => Err(format!("the sign `{c}`")),
            },
        }
    }

    /// The text of a run, by the style it has.
    fn run(&mut self, node: Xml) -> Result<(), Unsaid> {
        let properties = node
            .children()
            .find(|c| c.tag_name().name() == "rPr" && c.tag_name().namespace() == Some(NS));
        let mut text = String::new();
        for part in node.children().filter(Xml::is_element) {
            match part.tag_name().name() {
                "t" => text.push_str(part.text().unwrap_or("")),
                "rPr" | "lastRenderedPageBreak" => {}
                name => return Err(format!("`{name}` in a run")),
            }
        }
        if text.is_empty() {
            return Ok(());
        }
        if self.marks && !set(properties, "lit") {
            for (i, part) in text.split('&').enumerate() {
                if i > 0 {
                    self.push("&")?;
                }
                if !part.is_empty() {
                    self.shown(properties, part)?;
                }
            }
            return Ok(());
        }
        self.shown(properties, &text)
    }

    fn shown(&mut self, properties: Option<Xml>, text: &str) -> Result<(), Unsaid> {
        if set(properties, "nor") {
            self.push("\\text{")?;
            for c in text.chars() {
                match c {
                    '{' | '}' | '%' | '#' | '_' | '&' | '$' => {
                        self.push("\\")?;
                        self.push(c.encode_utf8(&mut [0; 4]))?;
                    }
                    '\\' | '^' | '~' => return Err(format!("`{c}` in words")),
                    '\u{a0}' => self.push(" ")?,
                    c => self.push(c.encode_utf8(&mut [0; 4]))?,
                }
            }
            return self.push("}");
        }
        let style = val(properties, "sty");
        let script = match val(properties, "scr") {
            None | Some("roman") => None,
            Some("double-struck") => Some("mathbb"),
            Some("script") => Some("mathcal"),
            Some(other) => return Err(format!("the letter style `{other}`")),
        };
        let plain = text.chars().all(|c| c.is_ascii_alphanumeric());
        if script.is_none()
            && style == Some("p")
            && !plain
            && text.chars().any(|c| c.is_ascii_alphabetic())
        {
            return Err(format!("upright letters in `{text}`"));
        }
        let styled = match (script, style) {
            (Some(name), _) => Some(name),
            (None, Some("b" | "bi")) => Some("mathbf"),
            (None, Some("p")) if plain => Some("mathrm"),
            _ => None,
        };
        match styled {
            Some("mathrm") if math::is_function(text) => self.command(text),
            Some("mathrm") if text.len() > 1 && text.chars().all(|c| c.is_ascii_alphabetic()) => {
                self.push("\\operatorname{")?;
                self.push(text)?;
                self.push("}")
            }
            Some("mathrm") if text.chars().all(|c| c.is_ascii_digit()) => self.push(text),
            Some(name) => {
                if !plain {
                    return Err(format!("a style on `{text}`"));
                }
                self.push("\\")?;
                self.push(name)?;
                self.push("{")?;
                self.push(text)?;
                self.push("}")
            }
            None => {
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '\u{2003}' && chars.next_if_eq(&'\u{2003}').is_some() {
                        self.command("qquad")?;
                    } else {
                        self.sign(c)?;
                    }
                }
                Ok(())
            }
        }
    }

    /// The children of an element such as `m:e`.
    fn sequence(&mut self, node: Xml) -> Result<(), Unsaid> {
        for child in node.children().filter(Xml::is_element) {
            self.element(child)?;
        }
        Ok(())
    }

    fn inside(&mut self, node: Xml, name: &str) -> Result<(), Unsaid> {
        match child(node, name) {
            Some(part) => self.sequence(part),
            None => Ok(()),
        }
    }

    fn braced(&mut self, node: Xml, name: &str) -> Result<(), Unsaid> {
        self.push("{")?;
        self.inside(node, name)?;
        self.push("}")
    }

    /// The base of a limit. Only a large operator takes one; a script on
    /// anything else would sit at its corner and say something else.
    fn operator(&mut self, node: Xml) -> Result<(), Unsaid> {
        let start = self.out.len();
        self.inside(node, "e")?;
        let takes = |n: &Node| match n {
            Node::Symbol(c) => takes_limits(*c),
            Node::Operator { limits, .. } => *limits,
            _ => false,
        };
        let fits = math::parse(&self.out[start..], true).is_ok_and(|tree| match tree.as_slice() {
            // The lower limit is already written, inside the upper one.
            [Node::Attach { base, .. }] => takes(base),
            [one] => takes(one),
            _ => false,
        });
        if fits {
            Ok(())
        } else {
            Err("a limit on something that is not a large operator".into())
        }
    }

    /// The base of a script, in braces unless it is one token.
    fn base(&mut self, node: Xml) -> Result<(), Unsaid> {
        let start = self.out.len();
        self.inside(node, "e")?;
        let written = self.out[start..].trim_end();
        let command = written
            .strip_prefix('\\')
            .is_some_and(|w| w.chars().all(|c| c.is_ascii_alphabetic()));
        if written.chars().count() != 1 && !command {
            self.out.insert(start, '{');
            self.push("}")?;
        }
        Ok(())
    }

    /// `^` with the primes first, as LaTeX writes them.
    fn top(&mut self, node: Xml, name: &str) -> Result<(), Unsaid> {
        let start = self.out.len();
        self.inside(node, name)?;
        let written = self.out.split_off(start);
        let rest = written.trim_start_matches('\'');
        self.push(&written[..written.len() - rest.len()])?;
        if !rest.is_empty() || written.is_empty() {
            self.push("^{")?;
            self.push(rest)?;
            self.push("}")?;
        }
        Ok(())
    }

    /// A matrix with the name of its environment.
    fn environment(&mut self, name: &str, rows: &[Vec<Xml>]) -> Result<(), Unsaid> {
        self.push("\\begin{")?;
        self.push(name)?;
        self.push("}")?;
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                self.push("\\\\")?;
            }
            for (j, cell) in row.iter().enumerate() {
                if j > 0 {
                    self.push("&")?;
                }
                self.sequence(*cell)?;
            }
        }
        self.push("\\end{")?;
        self.push(name)?;
        self.push("}")
    }

    fn delimiter(&mut self, side: &str) -> Result<(), Unsaid> {
        match side {
            "" => self.push("."),
            "(" | ")" | "[" | "]" | "|" => self.push(side),
            "{" => self.command("{"),
            "}" => self.command("}"),
            "‖" => self.command("Vert"),
            "⟨" | "〈" => self.command("langle"),
            "⟩" | "〉" => self.command("rangle"),
            other => Err(format!("the delimiter `{other}`")),
        }
    }

    fn fenced(&mut self, node: Xml) -> Result<(), Unsaid> {
        let properties = child(node, "dPr");
        let open = val(properties, "begChr").unwrap_or("(");
        let close = val(properties, "endChr").unwrap_or(")");
        let mut inner = children(node, "e");
        let (Some(body), None) = (inner.next(), inner.next()) else {
            return Err("delimiters with a separator".into());
        };
        let mut parts = body
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() != "ctrlPr");
        if let (Some(only), None) = (parts.next(), parts.next()) {
            if only.tag_name().name() == "m" {
                let rows = rows(only);
                let env = match (open, close) {
                    ("(", ")") => Some("pmatrix"),
                    ("[", "]") => Some("bmatrix"),
                    ("{", "}") => Some("Bmatrix"),
                    ("|", "|") => Some("vmatrix"),
                    ("‖", "‖") => Some("Vmatrix"),
                    ("{", "") if rows.iter().all(|r| r.len() <= 2) => Some("cases"),
                    _ => None,
                };
                if let Some(env) = env {
                    return self.environment(env, &rows);
                }
            }
            let no_bar = val(child(only, "fPr"), "type") == Some("noBar");
            if only.tag_name().name() == "f" && no_bar && (open, close) == ("(", ")") {
                self.push("\\binom")?;
                self.braced(only, "num")?;
                return self.braced(only, "den");
            }
        }
        self.push("\\left")?;
        self.delimiter(open)?;
        self.sequence(body)?;
        self.push("\\right")?;
        self.delimiter(close)
    }

    fn element(&mut self, node: Xml) -> Result<(), Unsaid> {
        let name = node.tag_name().name();
        match name {
            "r" => self.run(node),
            "ctrlPr" | "argPr" | "bookmarkStart" | "bookmarkEnd" | "proofErr" => Ok(()),
            "f" => {
                match val(child(node, "fPr"), "type") {
                    None | Some("bar") => {}
                    Some(other) => return Err(format!("a fraction of the type `{other}`")),
                }
                self.push("\\frac")?;
                self.braced(node, "num")?;
                self.braced(node, "den")
            }
            "rad" => {
                self.push("\\sqrt")?;
                let degree = child(node, "deg")
                    .filter(|d| d.descendants().any(|n| n.tag_name().name() == "t"));
                if set(child(node, "radPr"), "degHide") {
                    if degree.is_some() {
                        return Err("a hidden index of a root".into());
                    }
                } else if let Some(degree) = degree {
                    self.push("[")?;
                    let start = self.out.len();
                    self.sequence(degree)?;
                    // A `]` inside would end the index.
                    if self.out[start..].contains(']') {
                        self.out.insert(start, '{');
                        self.push("}")?;
                    }
                    self.push("]")?;
                }
                self.braced(node, "e")
            }
            "sSub" => {
                self.base(node)?;
                self.push("_")?;
                self.braced(node, "sub")
            }
            "sSup" => {
                self.base(node)?;
                self.top(node, "sup")
            }
            "sSubSup" => {
                self.base(node)?;
                self.push("_")?;
                self.braced(node, "sub")?;
                self.top(node, "sup")
            }
            "limLow" => {
                self.operator(node)?;
                self.push("_")?;
                self.braced(node, "lim")
            }
            "limUpp" => {
                self.operator(node)?;
                self.top(node, "lim")
            }
            "nary" => {
                let properties = child(node, "naryPr");
                let sign = val(properties, "chr").unwrap_or("∫");
                let mut chars = sign.chars();
                let (Some(sign), None) = (chars.next(), chars.next()) else {
                    return Err("a large operator without a sign".into());
                };
                self.sign(sign)?;
                for (part, hide, mark) in [("sub", "subHide", "_"), ("sup", "supHide", "^")] {
                    let shown = child(node, part)
                        .is_some_and(|p| p.descendants().any(|n| n.tag_name().name() == "t"));
                    if shown && set(properties, hide) {
                        return Err("a hidden limit".into());
                    }
                    if shown {
                        self.push(mark)?;
                        self.braced(node, part)?;
                    }
                }
                self.inside(node, "e")
            }
            "func" => {
                self.inside(node, "fName")?;
                self.inside(node, "e")
            }
            "d" => self.fenced(node),
            "m" => {
                // `aligned` puts its columns right and left in turn.
                let sides: Vec<&str> = child(node, "mPr")
                    .and_then(|p| child(p, "mcs"))
                    .into_iter()
                    .flat_map(|columns| children(columns, "mc"))
                    .flat_map(|column| {
                        let properties = child(column, "mcPr");
                        let count = val(properties, "count").and_then(|c| c.parse().ok());
                        let side = val(properties, "mcJc").unwrap_or("center");
                        std::iter::repeat_n(side, count.unwrap_or(1).min(math::MAX_SIDE))
                    })
                    .take(math::MAX_SIDE)
                    .collect();
                let aligned = !sides.is_empty()
                    && sides
                        .iter()
                        .zip(["right", "left"].iter().cycle())
                        .all(|(side, wanted)| side == wanted);
                let name = if aligned { "aligned" } else { "matrix" };
                self.environment(name, &rows(node))
            }
            "eqArr" => {
                self.push("\\begin{aligned}")?;
                let outer = std::mem::replace(&mut self.marks, true);
                for (i, row) in children(node, "e").enumerate() {
                    if i > 0 {
                        self.push("\\\\")?;
                    }
                    self.sequence(row)?;
                }
                self.marks = outer;
                self.push("\\end{aligned}")
            }
            "acc" => {
                let mark = val(child(node, "accPr"), "chr").unwrap_or("\u{302}");
                let name = match mark {
                    "\u{302}" => "hat",
                    "\u{304}" | "\u{305}" => "bar",
                    "\u{20d7}" => "vec",
                    "\u{303}" => "tilde",
                    "\u{307}" => "dot",
                    "\u{308}" => "ddot",
                    other => return Err(format!("the accent `{other}`")),
                };
                self.push("\\")?;
                self.push(name)?;
                self.braced(node, "e")
            }
            "bar" => {
                let top = val(child(node, "barPr"), "pos") == Some("top");
                self.push(if top { "\\overline" } else { "\\underline" })?;
                self.braced(node, "e")
            }
            other => Err(format!("`{other}`")),
        }
    }
}

fn rows<'a, 'i>(matrix: Xml<'a, 'i>) -> Vec<Vec<Xml<'a, 'i>>> {
    children(matrix, "mr")
        .take(math::MAX_SIDE + 1)
        .map(|r| children(r, "e").take(math::MAX_SIDE + 1).collect())
        .collect()
}

/// The formula that an `m:oMath` shows, in the maths subset.
pub(crate) fn read(node: Xml, block: bool) -> Result<String, Unsaid> {
    let mut reader = Reader {
        out: String::new(),
        space: false,
        marks: false,
    };
    reader.sequence(node)?;
    let latex = reader.out.trim().to_string();
    if latex.contains(['`', '\n', '\r']) {
        return Err("a backtick or line break".into());
    }
    math::parse(&latex, block).map_err(|e| e.message)?;
    Ok(latex)
}
