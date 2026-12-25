//! Maths formulas (SPEC 7.9): a closed subset of LaTeX, parsed into one tree
//! that every output walks. Nothing is expanded, so the work and the depth of
//! the tree are bounded by the limits below.

/// The most characters in one formula.
pub const MAX_CHARS: usize = 4096;
/// The most groups, commands and environments inside each other.
pub const MAX_DEPTH: usize = 32;
/// The most rows, and the most columns, of an environment.
pub const MAX_SIDE: usize = 32;
const MAX_PRIMES: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// One letter or sign, as it is shown: `-` is already `−`.
    Symbol(char),
    /// Digits, with at most one point between them.
    Number(String),
    Group(Vec<Node>),
    Frac(Vec<Node>, Vec<Node>),
    Binom(Vec<Node>, Vec<Node>),
    Root {
        index: Option<Vec<Node>>,
        body: Vec<Node>,
    },
    /// A base with scripts or primes.
    Attach {
        base: Box<Node>,
        sub: Option<Vec<Node>>,
        sup: Option<Vec<Node>>,
        primes: u8,
    },
    /// A function name, such as `sin`. With `limits`, scripts go under and
    /// over it in display style.
    Operator {
        name: String,
        limits: bool,
    },
    /// `\left` and `\right`. `None` is the delimiter `.`.
    Fence {
        open: Option<char>,
        close: Option<char>,
        body: Vec<Node>,
    },
    /// Only ASCII letters and digits.
    Style(Style, String),
    Text(String),
    Accent(Accent, Vec<Node>),
    Space(Space),
    /// Every row has the same number of cells.
    Env(Env, Vec<Vec<Vec<Node>>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Blackboard,
    Script,
    Bold,
    Upright,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Hat,
    Bar,
    Vector,
    Tilde,
    Dot,
    Ddot,
    Overline,
    Underline,
}

impl Accent {
    /// The combining mark of the accent. A line over or under is not one.
    pub fn mark(self) -> Option<char> {
        match self {
            Accent::Hat => Some('\u{302}'),
            Accent::Bar => Some('\u{304}'),
            Accent::Vector => Some('\u{20d7}'),
            Accent::Tilde => Some('\u{303}'),
            Accent::Dot => Some('\u{307}'),
            Accent::Ddot => Some('\u{308}'),
            Accent::Overline | Accent::Underline => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Thin,
    Thick,
    Quad,
    Qquad,
}

impl Space {
    /// The width in eighteenths of an em.
    pub fn mu(self) -> u32 {
        match self {
            Space::Thin => 3,
            Space::Thick => 5,
            Space::Quad => 18,
            Space::Qquad => 36,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Env {
    Matrix,
    Parens,
    Brackets,
    Braces,
    Bars,
    DoubleBars,
    Cases,
    Aligned,
}

impl Env {
    pub fn name(self) -> &'static str {
        match self {
            Env::Matrix => "matrix",
            Env::Parens => "pmatrix",
            Env::Brackets => "bmatrix",
            Env::Braces => "Bmatrix",
            Env::Bars => "vmatrix",
            Env::DoubleBars => "Vmatrix",
            Env::Cases => "cases",
            Env::Aligned => "aligned",
        }
    }

    /// The delimiters around the cells.
    pub fn fences(self) -> (Option<char>, Option<char>) {
        match self {
            Env::Matrix | Env::Aligned => (None, None),
            Env::Parens => (Some('('), Some(')')),
            Env::Brackets => (Some('['), Some(']')),
            Env::Braces => (Some('{'), Some('}')),
            Env::Bars => (Some('|'), Some('|')),
            Env::DoubleBars => (Some('‖'), Some('‖')),
            Env::Cases => (Some('{'), None),
        }
    }

    fn from_name(name: &str) -> Option<Env> {
        use Env::*;
        [
            Matrix, Parens, Brackets, Braces, Bars, DoubleBars, Cases, Aligned,
        ]
        .into_iter()
        .find(|e| e.name() == name)
    }
}

/// A large operator whose scripts go under and over it in display style.
pub fn takes_limits(c: char) -> bool {
    matches!(c, '∑' | '∏' | '⋃' | '⋂')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The character of the formula that is wrong, counted from 0.
    pub at: usize,
    pub message: String,
}

/// The commands that stand for one sign.
const SYMBOLS: &[(&str, char)] = &[
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("epsilon", 'ϵ'),
    ("varepsilon", 'ε'),
    ("zeta", 'ζ'),
    ("eta", 'η'),
    ("theta", 'θ'),
    ("vartheta", 'ϑ'),
    ("iota", 'ι'),
    ("kappa", 'κ'),
    ("lambda", 'λ'),
    ("mu", 'μ'),
    ("nu", 'ν'),
    ("xi", 'ξ'),
    ("pi", 'π'),
    ("rho", 'ρ'),
    ("sigma", 'σ'),
    ("tau", 'τ'),
    ("upsilon", 'υ'),
    ("phi", 'ϕ'),
    ("varphi", 'φ'),
    ("chi", 'χ'),
    ("psi", 'ψ'),
    ("omega", 'ω'),
    ("Gamma", 'Γ'),
    ("Delta", 'Δ'),
    ("Theta", 'Θ'),
    ("Lambda", 'Λ'),
    ("Xi", 'Ξ'),
    ("Pi", 'Π'),
    ("Sigma", 'Σ'),
    ("Upsilon", 'Υ'),
    ("Phi", 'Φ'),
    ("Psi", 'Ψ'),
    ("Omega", 'Ω'),
    ("cdot", '⋅'),
    ("times", '×'),
    ("div", '÷'),
    ("pm", '±'),
    ("mp", '∓'),
    ("le", '≤'),
    ("ge", '≥'),
    ("ne", '≠'),
    ("approx", '≈'),
    ("equiv", '≡'),
    ("sim", '∼'),
    ("propto", '∝'),
    ("to", '→'),
    ("leftarrow", '←'),
    ("Rightarrow", '⇒'),
    ("Leftrightarrow", '⇔'),
    ("mapsto", '↦'),
    ("infty", '∞'),
    ("partial", '∂'),
    ("nabla", '∇'),
    ("forall", '∀'),
    ("exists", '∃'),
    ("in", '∈'),
    ("notin", '∉'),
    ("subset", '⊂'),
    ("subseteq", '⊆'),
    ("supset", '⊃'),
    ("supseteq", '⊇'),
    ("cup", '∪'),
    ("cap", '∩'),
    ("emptyset", '∅'),
    ("setminus", '∖'),
    ("land", '∧'),
    ("lor", '∨'),
    ("neg", '¬'),
    ("ldots", '…'),
    ("cdots", '⋯'),
    ("circ", '∘'),
    ("angle", '∠'),
    ("perp", '⟂'),
    ("parallel", '∥'),
    ("mid", '∣'),
    ("Vert", '‖'),
    ("sum", '∑'),
    ("prod", '∏'),
    ("int", '∫'),
    ("oint", '∮'),
    ("bigcup", '⋃'),
    ("bigcap", '⋂'),
    // The literals.
    ("{", '{'),
    ("}", '}'),
    ("%", '%'),
    ("#", '#'),
    ("_", '_'),
    ("&", '&'),
    ("$", '$'),
];

/// Function names, and whether their scripts are limits.
const FUNCTIONS: &[(&str, bool)] = &[
    ("sin", false),
    ("cos", false),
    ("tan", false),
    ("log", false),
    ("ln", false),
    ("exp", false),
    ("lim", true),
    ("max", true),
    ("min", true),
    ("sup", true),
    ("inf", true),
    ("det", true),
    ("gcd", true),
    ("Pr", true),
];

/// Where a list of nodes ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    End,
    Brace,
    Bracket,
    Right,
    Cell,
}

/// Parses one formula. `display` is true for `{math:block}`, the only place
/// for `aligned`.
pub fn parse(source: &str, display: bool) -> Result<Vec<Node>, Error> {
    let chars: Vec<char> = source.chars().take(MAX_CHARS + 1).collect();
    if chars.len() > MAX_CHARS {
        return Err(Error {
            at: MAX_CHARS,
            message: format!("A formula has at most {MAX_CHARS} characters"),
        });
    }
    let mut parser = Parser {
        chars,
        next: 0,
        depth: 0,
        aligned: None,
    };
    let nodes = parser.sequence(Stop::End)?;
    if nodes.is_empty() {
        return Err(Error {
            at: 0,
            message: "The formula is empty".into(),
        });
    }
    if let Some(at) = parser.aligned {
        let alone = matches!(nodes.as_slice(), [Node::Env(Env::Aligned, _)]);
        if !(display && alone) {
            return Err(Error {
                at,
                message: "`aligned` must be the whole formula of a `{math:block}`".into(),
            });
        }
    }
    Ok(nodes)
}

fn fail<T>(at: usize, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        at,
        message: message.into(),
    })
}

/// A sign that may be typed as it is.
fn plain(c: char) -> Option<char> {
    match c {
        '-' => Some('−'),
        '*' => Some('∗'),
        c if c.is_ascii_alphabetic() || "+=/<>()[]|,.;:!?".contains(c) => Some(c),
        _ => None,
    }
}

struct Parser {
    chars: Vec<char>,
    next: usize,
    depth: usize,
    /// Where the first `aligned` starts.
    aligned: Option<usize>,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.next).copied()
    }

    fn spaces(&mut self) {
        while self.peek() == Some(' ') {
            self.next += 1;
        }
    }

    /// The name of the command whose `\` is next: letters, or one other sign.
    fn command_name(&self) -> String {
        let rest = self.chars.get(self.next + 1..).unwrap_or_default();
        let letters: String = rest
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        match rest.first() {
            Some(c) if letters.is_empty() => c.to_string(),
            _ => letters,
        }
    }

    fn take_command(&mut self) -> String {
        let name = self.command_name();
        self.next += 1 + name.chars().count();
        name
    }

    fn deeper(&mut self, at: usize) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail(
                at,
                format!("The formula is nested more than {MAX_DEPTH} deep"),
            );
        }
        Ok(())
    }

    fn sequence(&mut self, stop: Stop) -> Result<Vec<Node>, Error> {
        let mut out: Vec<Node> = Vec::new();
        loop {
            self.spaces();
            let at = self.next;
            let Some(c) = self.peek() else {
                return match stop {
                    Stop::End => Ok(out),
                    Stop::Brace => fail(at, "A `}` is missing"),
                    Stop::Bracket => fail(at, "A `]` is missing"),
                    Stop::Right => fail(at, "A `\\right` is missing"),
                    Stop::Cell => fail(at, "An `\\end` is missing"),
                };
            };
            match c {
                '}' if stop == Stop::Brace => return Ok(out),
                '}' => return fail(at, "This `}` has no `{`"),
                ']' if stop == Stop::Bracket => return Ok(out),
                '&' if stop == Stop::Cell => return Ok(out),
                '&' => return fail(at, "`&` is only for the cells of an environment"),
                '^' | '_' | '\'' => self.script(&mut out, c)?,
                '\\' => match self.command_name().as_str() {
                    "\\" | "end" if stop == Stop::Cell => return Ok(out),
                    "right" if stop == Stop::Right => return Ok(out),
                    "\\" => return fail(at, "`\\\\` is only for the rows of an environment"),
                    "end" => return fail(at, "This `\\end` has no `\\begin`"),
                    "right" => return fail(at, "This `\\right` has no `\\left`"),
                    _ => out.push(self.command()?),
                },
                _ => out.push(self.atom()?),
            }
        }
    }

    /// `^`, `_` or `'` after a base.
    fn script(&mut self, out: &mut Vec<Node>, mark: char) -> Result<(), Error> {
        let at = self.next;
        self.next += 1;
        let base = match out.pop() {
            None | Some(Node::Space(_)) => {
                return fail(
                    at,
                    format!("`{mark}` needs something before it. Write `{{}}{mark}` for nothing"),
                )
            }
            Some(node @ Node::Attach { .. }) => node,
            Some(node) => Node::Attach {
                base: Box::new(node),
                sub: None,
                sup: None,
                primes: 0,
            },
        };
        let Node::Attach {
            base,
            mut sub,
            mut sup,
            mut primes,
        } = base
        else {
            return fail(at, "A script needs a base");
        };
        match mark {
            '\'' if sup.is_none() && primes < MAX_PRIMES => primes += 1,
            '^' if sup.is_none() => sup = Some(self.argument()?),
            '_' if sub.is_none() => sub = Some(self.argument()?),
            _ => return fail(at, format!("A second `{mark}` here. Use braces")),
        }
        out.push(Node::Attach {
            base,
            sub,
            sup,
            primes,
        });
        Ok(())
    }

    /// A group in braces, a number, a letter or a sign, or a command.
    fn atom(&mut self) -> Result<Node, Error> {
        let at = self.next;
        let Some(c) = self.peek() else {
            return fail(at, "Something is missing here");
        };
        if c == '{' {
            return Ok(Node::Group(self.group()?));
        }
        if c.is_ascii_digit() {
            let digit = |i: usize| self.chars.get(i).is_some_and(char::is_ascii_digit);
            let mut end = self.next;
            let mut point = false;
            while digit(end)
                || (!point && self.chars.get(end) == Some(&'.') && end > at && digit(end + 1))
            {
                point |= self.chars[end] == '.';
                end += 1;
            }
            self.next = end;
            return Ok(Node::Number(self.chars[at..end].iter().collect()));
        }
        let Some(sign) = plain(c) else {
            let message = match c {
                '%' => {
                    "Comments are not in the maths subset. Write `\\%` for a percent sign".into()
                }
                c if !c.is_ascii() => {
                    format!("`{c}` is not ASCII. Use a command, or put words in `\\text{{}}`")
                }
                c => format!("`{c}` is not in the maths subset"),
            };
            return fail(at, message);
        };
        self.next += 1;
        Ok(Node::Symbol(sign))
    }

    /// `{…}`, with the `{` next.
    fn group(&mut self) -> Result<Vec<Node>, Error> {
        self.deeper(self.next)?;
        self.next += 1;
        let inner = self.sequence(Stop::Brace)?;
        self.next += 1;
        self.depth -= 1;
        Ok(inner)
    }

    /// The argument of a command or a script: a group, or one token.
    fn argument(&mut self) -> Result<Vec<Node>, Error> {
        self.spaces();
        let at = self.next;
        match self.peek() {
            Some('{') => self.group(),
            // As in LaTeX, `x^12` raises only the 1.
            Some(c) if c.is_ascii_digit() => {
                self.next += 1;
                Ok(vec![Node::Number(c.to_string())])
            }
            Some('\\') => {
                let name = self.command_name();
                match symbol(&name) {
                    Some(sign) => {
                        self.take_command();
                        Ok(vec![Node::Symbol(sign)])
                    }
                    None => fail(at, format!("Put braces around `\\{name}`")),
                }
            }
            Some(c) if plain(c).is_some() => Ok(vec![self.atom()?]),
            _ => fail(at, "Something is missing here"),
        }
    }

    /// An argument that shows something.
    fn filled(&mut self) -> Result<Vec<Node>, Error> {
        let at = self.next;
        let inner = self.argument()?;
        if inner.is_empty() {
            return fail(at, "These braces must not be empty");
        }
        Ok(inner)
    }

    fn command(&mut self) -> Result<Node, Error> {
        let at = self.next;
        let name = self.take_command();
        if let Some(sign) = symbol(&name) {
            return Ok(Node::Symbol(sign));
        }
        if let Some(&(name, limits)) = FUNCTIONS.iter().find(|f| f.0 == name) {
            return Ok(Node::Operator {
                name: name.into(),
                limits,
            });
        }
        let space = match name.as_str() {
            "," => Some(Space::Thin),
            ";" => Some(Space::Thick),
            "quad" => Some(Space::Quad),
            "qquad" => Some(Space::Qquad),
            _ => None,
        };
        if let Some(space) = space {
            return Ok(Node::Space(space));
        }
        let accent = match name.as_str() {
            "hat" => Some(Accent::Hat),
            "bar" => Some(Accent::Bar),
            "vec" => Some(Accent::Vector),
            "tilde" => Some(Accent::Tilde),
            "dot" => Some(Accent::Dot),
            "ddot" => Some(Accent::Ddot),
            "overline" => Some(Accent::Overline),
            "underline" => Some(Accent::Underline),
            _ => None,
        };
        let style = match name.as_str() {
            "mathbb" => Some(Style::Blackboard),
            "mathcal" => Some(Style::Script),
            "mathbf" => Some(Style::Bold),
            "mathrm" => Some(Style::Upright),
            _ => None,
        };
        if let Some(style) = style {
            return Ok(Node::Style(style, self.styled(style)?));
        }
        self.deeper(at)?;
        let node = match name.as_str() {
            _ if accent.is_some() => match accent {
                Some(accent) => Node::Accent(accent, self.filled()?),
                None => return fail(at, "Unknown accent"),
            },
            "frac" => Node::Frac(self.filled()?, self.filled()?),
            "binom" => Node::Binom(self.filled()?, self.filled()?),
            "sqrt" => {
                self.spaces();
                let index = if self.peek() == Some('[') {
                    self.next += 1;
                    let inner = self.sequence(Stop::Bracket)?;
                    if inner.is_empty() {
                        return fail(self.next, "The index of a root must not be empty");
                    }
                    self.next += 1;
                    Some(inner)
                } else {
                    None
                };
                Node::Root {
                    index,
                    body: self.filled()?,
                }
            }
            "operatorname" => Node::Operator {
                name: self.letters()?,
                limits: false,
            },
            "text" => Node::Text(self.text()?),
            "left" => {
                let open = self.delimiter()?;
                let body = self.sequence(Stop::Right)?;
                self.take_command();
                Node::Fence {
                    open,
                    close: self.delimiter()?,
                    body,
                }
            }
            "begin" => self.environment(at)?,
            _ => return fail(at, format!("`\\{name}` is not in the maths subset")),
        };
        self.depth -= 1;
        Ok(node)
    }

    fn delimiter(&mut self) -> Result<Option<char>, Error> {
        self.spaces();
        let at = self.next;
        let found = match self.peek() {
            Some(c @ ('(' | ')' | '[' | ']' | '|')) => {
                self.next += 1;
                Some(Some(c))
            }
            Some('.') => {
                self.next += 1;
                Some(None)
            }
            Some('\\') => match self.take_command().as_str() {
                "{" => Some(Some('{')),
                "}" => Some(Some('}')),
                "Vert" => Some(Some('‖')),
                "langle" => Some(Some('⟨')),
                "rangle" => Some(Some('⟩')),
                _ => None,
            },
            _ => None,
        };
        match found {
            Some(delimiter) => Ok(delimiter),
            None => fail(
                at,
                "Use one of ( ) [ ] \\{ \\} | \\Vert \\langle \\rangle or a point after `\\left` and `\\right`",
            ),
        }
    }

    /// The raw characters between braces, until the first `}`.
    fn braced(&mut self) -> Result<(usize, Vec<char>), Error> {
        self.spaces();
        if self.peek() != Some('{') {
            return fail(self.next, "A `{` is missing");
        }
        self.next += 1;
        let start = self.next;
        while self.peek().is_some_and(|c| c != '}') {
            self.next += 1;
        }
        if self.peek().is_none() {
            return fail(self.next, "A `}` is missing");
        }
        let inner = self.chars[start..self.next].to_vec();
        self.next += 1;
        Ok((start, inner))
    }

    fn letters(&mut self) -> Result<String, Error> {
        let (at, inner) = self.braced()?;
        if inner.is_empty() || inner.len() > 32 || !inner.iter().all(char::is_ascii_alphabetic) {
            return fail(at, "Write 1 to 32 ASCII letters here");
        }
        Ok(inner.into_iter().collect())
    }

    /// The letters and digits of `\mathbb` and its kind.
    fn styled(&mut self, style: Style) -> Result<String, Error> {
        self.spaces();
        let at = self.next;
        let (at, inner) = match self.peek() {
            Some(c) if c.is_ascii_alphanumeric() => {
                self.next += 1;
                (at, vec![c])
            }
            _ => self.braced()?,
        };
        let digits = style != Style::Script;
        let fits = |c: &char| c.is_ascii_alphabetic() || (digits && c.is_ascii_digit());
        if let Some(i) = inner.iter().position(|c| *c != ' ' && !fits(c)) {
            let what = if digits {
                "ASCII letters and digits"
            } else {
                "ASCII letters"
            };
            return fail(at + i, format!("Only {what} can have this style"));
        }
        let out: String = inner.into_iter().filter(|c| *c != ' ').collect();
        if out.is_empty() {
            return fail(at, "These braces must not be empty");
        }
        Ok(out)
    }

    /// The words of `\text{}`. A sign with a meaning in LaTeX is escaped.
    fn text(&mut self) -> Result<String, Error> {
        self.spaces();
        if self.peek() != Some('{') {
            return fail(self.next, "A `{` is missing");
        }
        self.next += 1;
        let mut out = String::new();
        loop {
            let at = self.next;
            let Some(c) = self.peek() else {
                return fail(at, "A `}` is missing");
            };
            self.next += 1;
            match c {
                '}' if out.is_empty() => return fail(at, "These braces must not be empty"),
                '}' => return Ok(out),
                '\\' => match self.peek() {
                    Some(c) if "{}%#_&$".contains(c) => {
                        self.next += 1;
                        out.push(c);
                    }
                    _ => return fail(at, "A command cannot stand inside `\\text{}`"),
                },
                '{' | '$' | '%' | '#' | '&' | '_' | '^' | '~' => {
                    return fail(at, format!("`{c}` cannot stand inside `\\text{{}}`"))
                }
                c => out.push(c),
            }
        }
    }

    fn environment(&mut self, at: usize) -> Result<Node, Error> {
        let name = self.letters()?;
        let Some(env) = Env::from_name(&name) else {
            return fail(at, format!("`{name}` is not in the maths subset"));
        };
        if env == Env::Aligned {
            self.aligned.get_or_insert(at);
        }
        let mut rows: Vec<Vec<Vec<Node>>> = vec![Vec::new()];
        loop {
            let cell = self.sequence(Stop::Cell)?;
            let here = self.next;
            let Some(row) = rows.last_mut() else {
                return fail(here, "A row is missing");
            };
            row.push(cell);
            if self.peek() == Some('&') {
                let most = if env == Env::Cases { 2 } else { MAX_SIDE };
                if row.len() >= most {
                    return fail(here, format!("A row of `{name}` has at most {most} cells"));
                }
                self.next += 1;
                continue;
            }
            if self.take_command() == "end" {
                if self.letters()? != name {
                    return fail(
                        here,
                        format!("`\\begin{{{name}}}` ends with `\\end{{{name}}}`"),
                    );
                }
                break;
            }
            if rows.len() > MAX_SIDE {
                return fail(here, format!("There are at most {MAX_SIDE} rows"));
            }
            rows.push(Vec::new());
        }
        // LaTeX allows `\\` after the last row.
        let empty = |row: &Vec<Vec<Node>>| row.len() == 1 && row[0].is_empty();
        if rows.len() > 1 && rows.last().is_some_and(empty) {
            rows.pop();
        }
        if rows.len() > MAX_SIDE {
            return fail(at, format!("There are at most {MAX_SIDE} rows"));
        }
        if rows.len() == 1 && empty(&rows[0]) {
            return fail(at, "An environment needs a cell");
        }
        if rows.iter().any(|r| r.len() != rows[0].len()) {
            return fail(at, "Every row needs the same number of cells");
        }
        Ok(Node::Env(env, rows))
    }
}

/// The command of one sign, without its `\`, for a writer of LaTeX.
pub fn command_of(c: char) -> Option<&'static str> {
    SYMBOLS.iter().find(|s| s.1 == c).map(|s| s.0)
}

/// Whether `name` is a function of the subset, such as `sin`.
pub fn is_function(name: &str) -> bool {
    FUNCTIONS.iter().any(|f| f.0 == name)
}

fn symbol(name: &str) -> Option<char> {
    SYMBOLS.iter().find(|s| s.0 == name).map(|s| s.1)
}
