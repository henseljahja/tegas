//! A matcher for the small regex set, used by the `pattern` limit. It runs all
//! states at once, so no input can make it backtrack.

/// The most states, and the most work for one value.
const MAX_STATES: usize = 5_000;
const MAX_WORK: usize = 50_000_000;

#[derive(Clone)]
enum Set {
    Any,
    /// Ranges, and whether the set is turned round.
    Ranges(Vec<(char, char)>, bool),
}

impl Set {
    fn has(&self, c: char) -> bool {
        match self {
            Set::Any => c != '\n' && c != '\r',
            Set::Ranges(r, not) => r.iter().any(|&(a, b)| a <= c && c <= b) != *not,
        }
    }
}

#[derive(Clone)]
enum Node {
    Char(Set),
    Start,
    End,
    Group(Vec<Vec<(Node, u32, Option<u32>)>>),
}

type Branches = Vec<Vec<(Node, u32, Option<u32>)>>;

fn shorthand(c: char) -> Option<Vec<(char, char)>> {
    Some(match c.to_ascii_lowercase() {
        'd' => vec![('0', '9')],
        'w' => vec![('0', '9'), ('A', 'Z'), ('a', 'z'), ('_', '_')],
        's' => vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')],
        _ => return None,
    })
}

fn literal(c: char) -> char {
    match c {
        't' => '\t',
        'n' => '\n',
        'r' => '\r',
        c => c,
    }
}

fn set_of(c: char) -> Set {
    Set::Ranges(vec![(c, c)], false)
}

fn escape(c: char) -> Set {
    match shorthand(c) {
        Some(r) => Set::Ranges(r, c.is_ascii_uppercase()),
        None => set_of(literal(c)),
    }
}

/// The ranges of everything that is not in `ranges`.
fn inverse(mut ranges: Vec<(char, char)>) -> Vec<(char, char)> {
    ranges.sort_unstable();
    let mut out = Vec::new();
    let mut next = 0u32;
    for (a, b) in ranges {
        if u32::from(a) > next {
            if let (Some(x), Some(y)) = (char::from_u32(next), char::from_u32(u32::from(a) - 1)) {
                out.push((x, y));
            }
        }
        next = next.max(u32::from(b) + 1);
    }
    if let Some(x) = char::from_u32(next) {
        out.push((x, char::MAX));
    }
    out
}

struct Reader<I: Iterator<Item = char>>(std::iter::Peekable<I>);

impl<I: Iterator<Item = char>> Reader<I> {
    fn branches(&mut self) -> Branches {
        let mut all = vec![Vec::new()];
        while let Some(c) = self.0.next() {
            let node = match c {
                ')' => break,
                '|' => {
                    all.push(Vec::new());
                    continue;
                }
                '^' => Node::Start,
                '$' => Node::End,
                '.' => Node::Char(Set::Any),
                '\\' => Node::Char(escape(self.0.next().unwrap_or('\\'))),
                '[' => Node::Char(self.class()),
                '(' => {
                    if self.0.next_if_eq(&'?').is_some() {
                        self.0.next();
                    }
                    Node::Group(self.branches())
                }
                c => Node::Char(set_of(c)),
            };
            let (low, high) = self.repeat();
            if let Some(last) = all.last_mut() {
                last.push((node, low, high));
            }
        }
        all
    }

    fn number(&mut self) -> u32 {
        let mut n = 0u32;
        while let Some(d) = self.0.peek().and_then(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d);
            self.0.next();
        }
        n
    }

    fn repeat(&mut self) -> (u32, Option<u32>) {
        match self.0.peek() {
            Some('*') => {
                self.0.next();
                (0, None)
            }
            Some('+') => {
                self.0.next();
                (1, None)
            }
            Some('?') => {
                self.0.next();
                (0, Some(1))
            }
            Some('{') => {
                self.0.next();
                let low = self.number();
                let high = if self.0.next_if_eq(&',').is_some() {
                    (self.0.peek() != Some(&'}')).then(|| self.number())
                } else {
                    Some(low)
                };
                self.0.next();
                (low, high)
            }
            _ => (1, Some(1)),
        }
    }

    fn class(&mut self) -> Set {
        let not = self.0.next_if_eq(&'^').is_some();
        let mut ranges = Vec::new();
        while let Some(c) = self.0.next() {
            let low = match c {
                ']' => break,
                '\\' => {
                    let e = self.0.next().unwrap_or('\\');
                    if let Some(r) = shorthand(e) {
                        ranges.extend(if e.is_ascii_uppercase() {
                            inverse(r)
                        } else {
                            r
                        });
                        continue;
                    }
                    literal(e)
                }
                c => c,
            };
            let high = if self.0.next_if_eq(&'-').is_some() {
                match self.0.next() {
                    Some('\\') => literal(self.0.next().unwrap_or('\\')),
                    Some(c) => c,
                    None => low,
                }
            } else {
                low
            };
            ranges.push((low, high));
        }
        Set::Ranges(ranges, not)
    }
}

enum State {
    Char(Set, usize),
    Split(usize, usize),
    Start(usize),
    End(usize),
    Match,
}

/// Builds the states backwards: each part gets the state that follows it.
struct Machine(Vec<State>);

impl Machine {
    fn add(&mut self, state: State) -> Option<usize> {
        (self.0.len() < MAX_STATES).then(|| {
            self.0.push(state);
            self.0.len() - 1
        })
    }

    fn branches(&mut self, all: &Branches, next: usize) -> Option<usize> {
        let mut start = None;
        for branch in all {
            let mut at = next;
            for (node, low, high) in branch.iter().rev() {
                at = self.repeated(node, *low, *high, at)?;
            }
            start = Some(match start {
                None => at,
                Some(other) => self.add(State::Split(other, at))?,
            });
        }
        start
    }

    fn repeated(&mut self, node: &Node, low: u32, high: Option<u32>, next: usize) -> Option<usize> {
        let mut at = next;
        match high {
            None => {
                let split = self.add(State::Split(next, next))?;
                let inner = self.node(node, split)?;
                self.0[split] = State::Split(inner, next);
                at = split;
            }
            Some(high) => {
                for _ in low..high {
                    let inner = self.node(node, at)?;
                    at = self.add(State::Split(inner, next))?;
                }
            }
        }
        for _ in 0..low {
            at = self.node(node, at)?;
        }
        Some(at)
    }

    fn node(&mut self, node: &Node, next: usize) -> Option<usize> {
        match node {
            Node::Char(set) => self.add(State::Char(set.clone(), next)),
            Node::Start => self.add(State::Start(next)),
            Node::End => self.add(State::End(next)),
            // An empty group would add no state, and could be repeated forever.
            Node::Group(all) => {
                let inner = self.branches(all, next)?;
                self.add(State::Split(inner, inner))
            }
        }
    }
}

/// Whether the pattern matches the whole text. `None` if the pattern or the
/// text is too large to check.
pub(crate) fn matches(pattern: &str, text: &str) -> Option<bool> {
    if !crate::value::is_regex(pattern) {
        return None;
    }
    let tree = Reader(pattern.chars().peekable()).branches();
    let mut machine = Machine(vec![State::Match]);
    let start = machine.branches(&tree, 0)?;
    let chars: Vec<char> = text.chars().collect();
    if chars.len().saturating_mul(machine.0.len()) > MAX_WORK {
        return None;
    }
    let mut current = vec![start];
    let mut seen = vec![usize::MAX; machine.0.len()];
    for i in 0..=chars.len() {
        let mut stack = std::mem::take(&mut current);
        let mut waiting = Vec::new();
        while let Some(s) = stack.pop() {
            if std::mem::replace(&mut seen[s], i) == i {
                continue;
            }
            match &machine.0[s] {
                State::Split(a, b) => stack.extend([*a, *b]),
                State::Start(n) if i == 0 => stack.push(*n),
                State::End(n) if i == chars.len() => stack.push(*n),
                State::Start(_) | State::End(_) => {}
                State::Match => {
                    if i == chars.len() {
                        return Some(true);
                    }
                }
                State::Char(set, n) => waiting.push((set, *n)),
            }
        }
        let Some(&c) = chars.get(i) else {
            break;
        };
        current.extend(waiting.iter().filter(|(set, _)| set.has(c)).map(|w| w.1));
        if current.is_empty() {
            break;
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn whole_value_only() {
        let yes = [
            ("^[A-Z0-9]+$", "AB1"),
            ("a{2,3}|b", "aaa"),
            ("(?:ab)*c", "ababc"),
            ("[^\\d]\\D", "xy"),
            ("()*a", "a"),
        ];
        for (p, t) in yes {
            assert_eq!(matches(p, t), Some(true), "{p} {t}");
        }
        for (p, t) in [("a", "ab"), ("[A-Z]+", "Ab"), ("a{2}", "a"), ("a$b", "ab")] {
            assert_eq!(matches(p, t), Some(false), "{p} {t}");
        }
        assert_eq!(matches("((a{1000}){1000}){1000}", "a"), None);
    }
}
