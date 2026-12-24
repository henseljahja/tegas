//! A matcher for the small regex set, used by the `pattern` limit. It runs all
//! states at once, so no input can make it backtrack.

use std::collections::HashMap;
use std::rc::Rc;

use crate::diag::{Pos, Sink};

/// The largest size of a pattern, and the most work for one document
/// (SPEC 16).
pub(crate) const MAX_SIZE: u64 = 20_000;
pub(crate) const MAX_WORK: u64 = 200_000_000;

#[derive(Clone)]
enum Set {
    Any,
    /// Ranges, and whether the set is turned round.
    /// The ranges are sorted and do not overlap.
    Ranges(Rc<[(char, char)]>, bool),
}

/// Sorts and joins ranges, so that a lookup can halve them.
fn ranges_set(mut ranges: Vec<(char, char)>, not: bool) -> Set {
    ranges.sort_unstable();
    let mut out: Vec<(char, char)> = Vec::new();
    for (a, b) in ranges {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    Set::Ranges(out.into(), not)
}

impl Set {
    fn has(&self, c: char) -> bool {
        match self {
            Set::Any => c != '\n' && c != '\r',
            Set::Ranges(r, not) => {
                let after = r.partition_point(|x| x.0 <= c);
                (after > 0 && c <= r[after - 1].1) != *not
            }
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
    ranges_set(vec![(c, c)], false)
}

fn escape(c: char) -> Set {
    match shorthand(c) {
        Some(r) => ranges_set(r, c.is_ascii_uppercase()),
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
        ranges_set(ranges, not)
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
    fn add(&mut self, state: State) -> usize {
        self.0.push(state);
        self.0.len() - 1
    }

    fn branches(&mut self, all: &Branches, next: usize) -> usize {
        let mut start = None;
        for branch in all {
            let mut at = next;
            for (node, low, high) in branch.iter().rev() {
                at = self.repeated(node, *low, *high, at);
            }
            start = Some(match start {
                None => at,
                Some(other) => self.add(State::Split(other, at)),
            });
        }
        start.unwrap_or(next)
    }

    fn repeated(&mut self, node: &Node, low: u32, high: Option<u32>, next: usize) -> usize {
        let mut at = next;
        match high {
            None => {
                let split = self.add(State::Split(next, next));
                let inner = self.node(node, split);
                self.0[split] = State::Split(inner, next);
                at = split;
            }
            Some(high) => {
                for _ in low..high {
                    let inner = self.node(node, at);
                    at = self.add(State::Split(inner, next));
                }
            }
        }
        for _ in 0..low {
            at = self.node(node, at);
        }
        at
    }

    fn node(&mut self, node: &Node, next: usize) -> usize {
        match node {
            Node::Char(set) => self.add(State::Char(set.clone(), next)),
            Node::Start => self.add(State::Start(next)),
            Node::End => self.add(State::End(next)),
            // An empty group would add no state, and could be repeated forever.
            Node::Group(all) => {
                let inner = self.branches(all, next);
                self.add(State::Split(inner, inner))
            }
        }
    }

    fn run(&self, start: usize, chars: &[char]) -> bool {
        let mut current = vec![start];
        let mut waiting = Vec::new();
        let mut seen = vec![usize::MAX; self.0.len()];
        for i in 0..=chars.len() {
            waiting.clear();
            while let Some(s) = current.pop() {
                if std::mem::replace(&mut seen[s], i) == i {
                    continue;
                }
                match &self.0[s] {
                    // Plain pushes: a debug build is slow with iterators here.
                    State::Split(a, b) => {
                        current.push(*a);
                        current.push(*b);
                    }
                    State::Start(n) if i == 0 => current.push(*n),
                    State::End(n) if i == chars.len() => current.push(*n),
                    State::Start(_) | State::End(_) => {}
                    State::Match => {
                        if i == chars.len() {
                            return true;
                        }
                    }
                    State::Char(set, n) => waiting.push((set, *n)),
                }
            }
            let Some(&c) = chars.get(i) else {
                break;
            };
            for &(set, n) in &waiting {
                if set.has(c) {
                    current.push(n);
                }
            }
            if current.is_empty() {
                break;
            }
        }
        false
    }
}

/// The size of a pattern (SPEC 16). The number of states is at most twice it.
fn size_of(all: &Branches) -> u64 {
    let mut total = (all.len() as u64).saturating_sub(1);
    for (node, low, high) in all.iter().flatten() {
        let one = match node {
            Node::Group(inner) => size_of(inner).saturating_add(1),
            _ => 1,
        };
        let times = match high {
            Some(high) => u64::from((*high).max(1)),
            None => u64::from(*low) + 1,
        };
        total = total.saturating_add(one.saturating_mul(times));
    }
    total
}

fn tree(pattern: &str) -> Branches {
    Reader(pattern.chars().peekable()).branches()
}

/// The size of a right regex.
pub(crate) fn size(pattern: &str) -> u64 {
    size_of(&tree(pattern))
}

struct Compiled {
    machine: Machine,
    start: usize,
    size: u64,
    seen: HashMap<String, bool>,
}

/// The patterns of one document. Each pattern is built once, and each
/// different pair of pattern and value is run once.
#[derive(Default)]
pub(crate) struct Matcher {
    patterns: HashMap<String, Option<Compiled>>,
    work: u64,
    /// The work limit was passed and reported.
    reported: bool,
}

impl Matcher {
    /// Says once that the values from here on have no pattern check.
    pub fn over_limit(&mut self, at: Pos, sink: &mut Sink) {
        if !std::mem::replace(&mut self.reported, true) {
            sink.add(
                1903,
                at,
                "The patterns of this document need too much work. This value and later ones were not checked",
            );
        }
    }

    /// Whether the pattern matches the whole text. `None` if it was not
    /// checked: the pattern is not right, or the work limit is passed.
    pub fn matches(&mut self, pattern: &str, text: &str) -> Option<bool> {
        if !self.patterns.contains_key(pattern) {
            let compiled = Some(pattern)
                .filter(|p| crate::value::is_regex(p))
                .and_then(|p| {
                    let tree = tree(p);
                    let size = size_of(&tree);
                    (size <= MAX_SIZE).then(|| {
                        let mut machine = Machine(vec![State::Match]);
                        let start = machine.branches(&tree, 0);
                        Compiled {
                            machine,
                            start,
                            size,
                            seen: HashMap::new(),
                        }
                    })
                });
            self.patterns.insert(pattern.to_string(), compiled);
        }
        let compiled = self.patterns.get_mut(pattern)?.as_mut()?;
        if let Some(&found) = compiled.seen.get(text) {
            return Some(found);
        }
        let chars: Vec<char> = text.chars().collect();
        let cost = compiled.size.saturating_mul(chars.len() as u64 + 1);
        self.work = self.work.saturating_add(cost);
        if self.work > MAX_WORK {
            return None;
        }
        let found = compiled.machine.run(compiled.start, &chars);
        compiled.seen.insert(text.to_string(), found);
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::{size, Matcher, MAX_SIZE};

    fn matches(pattern: &str, text: &str) -> Option<bool> {
        Matcher::default().matches(pattern, text)
    }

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
        assert_eq!(size(r"(?:\.[a-z]{1,63}){0,100}"), 6500);
        assert!(size("(a{1000}){1000}") > MAX_SIZE);
        assert_eq!(matches("[a-cb-dx]+", "abcdx"), Some(true));
        assert_eq!(matches("[^a-cb-d]", "d"), Some(false));
    }
}
