//! Writing what was read as a draft in Tegas text.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

use unicode_normalization::UnicodeNormalization;

use tegas_core::decimal::Decimal;
use tegas_core::value::{self, TypeName};

use crate::guess::{self, Guessed, APPLY};
use crate::read_docx::{Block, Docx, Kind, Run};
use crate::read_xlsx::{self, Cell, Sheet, Value, Xlsx};
use crate::{EmbeddedSource, Guess, Import, ImportReport};

#[derive(Default)]
struct Draft {
    body: String,
    report: ImportReport,
    /// The entries of `report.dropped`.
    noted: HashSet<String>,
    files: Vec<(String, Vec<u8>)>,
    level: usize,
    tables: usize,
}

/// The most entries in the list of what was dropped.
const MAX_NOTES: usize = 200;

/// One line of text that the format can hold, in NFC. NFC comes first: it can
/// make a character that needs an escape.
fn clean(text: &str) -> String {
    text.nfc()
        .filter_map(|c| match c {
            '\t' | '\n' | '\r' | '\u{A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' => Some(' '),
            c if value::is_forbidden(c) => None,
            c => Some(c),
        })
        // What was left out may have stood between two that now join.
        .nfc()
        .collect()
}

/// The last character before the end of a text, as the reader of the draft
/// sees it, in NFC.
fn last_char(text: &str) -> Option<char> {
    let mut tail: Vec<char> = text.chars().rev().take(32).collect();
    tail.reverse();
    tail.into_iter().nfc().last()
}

/// Escapes for plain text. `fmt` removes those that are not needed.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "\\`*[]{}_<>&~!|#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Stops the start of a line from being read as a list, rule or heading.
fn line_start(text: String) -> String {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && text[digits..].starts_with(['.', ')']) {
        format!("{}\\{}", &text[..digits], &text[digits..])
    } else if text.starts_with(['-', '+', '=']) {
        format!("\\{text}")
    } else {
        text
    }
}

/// The parts of a line of inline content between the spaces where it can
/// break. A code span, a link and a formula are on one line.
fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let (mut start, mut code, mut bracket, mut escaped) = (0, false, false, false);
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '`' => code = !code,
            _ if code => {}
            '\\' => escaped = true,
            '[' => bracket = true,
            ']' => bracket = false,
            ' ' if !bracket => {
                words.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    words.push(&text[start..]);
    words
}

/// A paragraph after `first`, the indentation and list marker. It is one line,
/// unless that is over the limit of the format: then it breaks at spaces,
/// where a line break means the same (SPEC 5.2).
fn paragraph(first: &str, text: String) -> String {
    let text = line_start(text);
    let mut out = format!("{first}{text}");
    if out.chars().count() <= tegas_core::MAX_LINE {
        return out;
    }
    let indent = " ".repeat(first.len());
    out = first.to_string();
    let mut length = first.len();
    for (i, word) in words(&text).into_iter().enumerate() {
        let size = word.chars().count();
        if i > 0 && length + 1 + size > tegas_core::MAX_LINE {
            let word = line_start(word.to_string());
            length = indent.len() + word.chars().count();
            let _ = write!(out, "\n{indent}{word}");
        } else {
            if i > 0 {
                out.push(' ');
                length += 1;
            }
            out.push_str(word);
            length += size;
        }
    }
    out
}

/// `\|` is not in the maths subset, and code in a table cell cannot hold it. It
/// is written `\Vert`, which means the same.
fn without_backslash_bar(latex: &str) -> String {
    let mut out = String::new();
    let mut chars = latex.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('|') => {
                out.push_str("\\Vert");
                if chars.peek().is_some_and(char::is_ascii_alphabetic) {
                    out.push(' ');
                }
            }
            next => {
                out.push(c);
                out.extend(next);
                // A space means nothing: it keeps the end of a row from a bar.
                if next == Some('\\') && chars.peek() == Some(&'|') {
                    out.push(' ');
                }
            }
        }
    }
    out
}

fn address(link: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|p| link.len() > p.len() && link.starts_with(p))
        && link
            .chars()
            .all(|c| c.is_ascii_graphic() && !"()<>[]{}\\\"|`".contains(c))
}

impl Draft {
    fn drop_note(&mut self, what: impl Into<String>) {
        let what = what.into();
        if self.noted.len() < MAX_NOTES && !self.noted.contains(&what) {
            self.noted.insert(what.clone());
            self.report.dropped.push(what);
            if self.noted.len() == MAX_NOTES {
                self.report
                    .dropped
                    .push("More things were left out than are listed".into());
            }
        }
    }

    /// A formula that the reader of the file has checked.
    fn formula(&mut self, latex: &str, block: bool, allowed: bool, cell: bool) -> String {
        let mut latex = latex.to_string();
        let mut held = !latex.contains('`');
        if held && cell && latex.contains("\\|") {
            let same = without_backslash_bar(&latex);
            held = allowed && tegas_core::math::parse(&same, block).is_ok();
            if held {
                latex = same;
            }
        }
        // Code cannot hold these.
        if !held {
            self.drop_note(format!("A formula was kept as text: {latex}"));
            return escape(&latex);
        }
        let code = if cell {
            latex.replace('|', "\\|")
        } else {
            latex.clone()
        };
        if allowed && tegas_core::math::parse(&latex, block).is_ok() {
            let block = if block { ":block" } else { "" };
            format!("[`{code}`]{{math{block}}}")
        } else {
            self.drop_note(format!("A formula was kept as code: {latex}"));
            format!("`{code}`")
        }
    }

    /// The plain text of runs. What that loses is said.
    fn flat(&mut self, runs: &[Run], place: &str, all_code: bool) -> String {
        let (text, lost) = flat(runs, place, all_code);
        for what in lost {
            self.drop_note(what);
        }
        text
    }

    /// Runs as inline content of one line.
    fn inline(&mut self, runs: &[Run], marks: bool, cell: bool) -> String {
        let mut out = String::new();
        // Where `out` ends, if the last thing written there is a code span.
        let mut code_end = None;
        // A code span right after another is one: two backticks are an error.
        // In a table, the one span may not have a backslash before a `|`, so
        // there the second stays plain text.
        let join = |draft: &mut Draft,
                    out: &mut String,
                    end: Option<usize>,
                    lead: &str,
                    next: &mut String| {
            if !lead.is_empty() || end != Some(out.len()) || !next.starts_with('`') {
                return false;
            }
            if cell && out.ends_with("\\`") && next.starts_with("`\\|") {
                draft.drop_note("A code mark was left out");
                *next = escape(&next[1..next.len() - 1].replace("\\|", "|"));
                return false;
            }
            out.pop();
            next.remove(0);
            true
        };
        for (i, run) in runs.iter().enumerate() {
            let text = clean(&run.text);
            if run.hidden {
                self.drop_note("Hidden text was left out");
                continue;
            }
            if run.struck {
                self.drop_note("Struck-out text was kept without the line through it");
            }
            let core = text.trim();
            if core.is_empty() {
                out.push_str(&text);
                continue;
            }
            if run.math.is_some() {
                // The text of a link cannot hold a formula.
                if let Some(link) = &run.link {
                    self.drop_note(format!("A link was left out: {link}"));
                }
                // On its own line only when nothing else is in the paragraph.
                let alone = !cell
                    && runs
                        .iter()
                        .enumerate()
                        .all(|(j, r)| j == i || r.text.trim().is_empty());
                let mut inner = self.formula(core, run.math == Some(true) && alone, marks, cell);
                let code = inner.starts_with('`');
                join(self, &mut out, code_end, "", &mut inner);
                out.push_str(&inner);
                if code && inner.ends_with('`') {
                    code_end = Some(out.len());
                }
                continue;
            }
            let lead = &text[..text.len() - text.trim_start().len()];
            let tail = &text[text.trim_end().len()..];
            let mut inner = escape(core);
            if run.code {
                // In a table, code cannot hold a backslash before a `|`.
                if core.contains('`') || cell && core.contains("\\|") {
                    self.drop_note("A code mark was left out");
                } else {
                    // In a table a bare `|` ends the cell.
                    let core = if cell {
                        core.replace('|', "\\|")
                    } else {
                        core.to_string()
                    };
                    inner = format!("`{core}`");
                }
            }
            // The text of a link holds no marks, so they go around the link.
            if let Some(link) = &run.link {
                if marks && address(link) {
                    inner = format!("[{inner}]({link})");
                } else {
                    self.drop_note(format!("A link was left out: {link}"));
                }
            }
            if !marks && (run.bold || run.italic) {
                self.drop_note("Bold or italic was left out");
            }
            if marks && (run.bold || run.italic) {
                // A mark may not touch a letter or digit on the outside.
                // What is left out does not stand between them.
                let after = runs[i + 1..].iter().filter(|r| !r.hidden);
                let mut after = after.map(|r| clean(&r.text));
                let after = after.find_map(|t| t.chars().next());
                let touches = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '*');
                let left = lead.is_empty() && touches(last_char(&out));
                let right = tail.is_empty() && touches(after);
                if left || right {
                    self.drop_note("Bold or italic inside a word was left out");
                } else if run.bold {
                    // Three `*` in a row are not in the format.
                    if run.italic {
                        self.drop_note("Italic was left out of bold text");
                    }
                    inner = format!("**{inner}**");
                } else {
                    inner = format!("*{inner}*");
                }
            }
            let code = inner.starts_with('`') && inner.ends_with('`');
            if join(self, &mut out, code_end, lead, &mut inner) {
                let _ = write!(out, "{inner}{tail}");
            } else {
                let _ = write!(out, "{lead}{inner}{tail}");
            }
            if code && inner.ends_with('`') && tail.is_empty() {
                code_end = Some(out.len());
            }
        }
        // NFC joins these with a slash of the next run, also after a backslash.
        let out = out
            .replace("\\<\u{338}", "\u{226E}")
            .replace("\\>\u{338}", "\u{226F}")
            .replace("=\u{338}", "\u{2260}");
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The description of a picture, which may not be empty.
    fn description(&mut self, alt: &str) -> String {
        let alt = clean(alt).trim().to_string();
        if alt.is_empty() {
            self.drop_note("A picture has no description. Write one");
            "Picture".to_string()
        } else {
            alt
        }
    }

    fn block(&mut self, text: &str) {
        if !text.is_empty() {
            self.body.push_str(text);
            self.body.push_str("\n\n");
        }
    }

    fn heading(&mut self, wanted: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let level = wanted.clamp(2, 6).min(self.level.max(1) + 1);
        if level != wanted {
            self.drop_note("A heading level was changed to fit the format");
        }
        self.level = level;
        self.block(&format!("{} {text}", "#".repeat(level)));
    }

    fn guess(&mut self, column: &str, ty: TypeName, confidence: u8, applied: bool, note: &str) {
        self.report.guesses.push(Guess {
            table: self.tables,
            column: column.to_string(),
            ty: ty.name(),
            confidence,
            applied,
            note: note.to_string(),
        });
    }

    /// A table from the header names and the shown text of each row. `rich`
    /// holds each cell with its marks, and what a typed value of it loses.
    /// `known` holds a type for columns whose cells carry it, and `marks` the
    /// rows that are totals, with `true` for the last total.
    fn table(
        &mut self,
        header: &[String],
        rows: &[Vec<String>],
        rich: &[Vec<(String, Vec<String>)>],
        known: &[Option<Guessed>],
        marks: &BTreeMap<usize, (bool, Vec<usize>)>,
        lang: Option<&str>,
    ) {
        let width = header.len();
        let mut used = HashSet::new();
        let mut names = Vec::new();
        for (i, name) in header.iter().enumerate() {
            let base = clean(name).split_whitespace().collect::<Vec<_>>().join(" ");
            let base = if base.is_empty() {
                format!("Column {}", i + 1)
            } else {
                base
            };
            let mut name = base.clone();
            let mut n = 1;
            // Names must differ also as keys.
            while !used.insert(match tegas_core::key_of(&name) {
                key if key.is_empty() => name.clone(),
                key => key,
            }) {
                n += 1;
                name = format!("{base} {n}");
            }
            if name != *header.get(i).map_or("", String::as_str) {
                self.drop_note(format!("A column was renamed to `{name}`"));
            }
            names.push(name);
        }
        let mut columns = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let cells: Vec<String> = rows
                .iter()
                .enumerate()
                .map(|(r, row)| {
                    let marker = marks.get(&r).is_some_and(|m| i == 0 || !m.1.contains(&i));
                    if marker {
                        String::new()
                    } else {
                        row.get(i).cloned().unwrap_or_default()
                    }
                })
                .collect();
            let found = match known.get(i).and_then(Option::as_ref) {
                Some(k) => Some(Guessed {
                    ty: k.ty,
                    confidence: k.confidence,
                    values: k
                        .values
                        .iter()
                        .enumerate()
                        .map(|(r, v)| {
                            if cells.get(r).is_some_and(String::is_empty) {
                                String::new()
                            } else {
                                v.clone()
                            }
                        })
                        .collect(),
                    note: k.note,
                }),
                None => guess::column(&cells, lang),
            };
            // A total row puts its marker in the first column.
            let found = found.filter(|_| i != 0 || marks.is_empty());
            let apply = found.as_ref().is_some_and(|f| f.confidence >= APPLY);
            if let Some(f) = &found {
                self.guess(name, f.ty, f.confidence, apply, f.note);
            }
            columns.push(found.filter(|_| apply));
        }
        let mut line = String::from("|");
        for (i, name) in names.iter().enumerate() {
            let spec = columns[i].as_ref().map_or(String::new(), |c| {
                let sum = marks.values().any(|m| m.1.contains(&i)) && c.ty.can_sum();
                let optional = c.values.iter().any(String::is_empty);
                let mut spec = format!(" {{{}", c.ty.name());
                if sum {
                    spec.push_str(" sum");
                }
                if optional {
                    spec.push_str(" optional");
                }
                spec + "}"
            });
            let _ = write!(line, " {}{spec} |", escape(name));
        }
        let mut out = format!("{line}\n|{}\n", "---|".repeat(width));
        for (r, row) in rows.iter().enumerate() {
            out.push('|');
            for (i, column) in columns.iter().enumerate() {
                let shown = row.get(i).map_or(String::new(), |s| {
                    clean(s).split_whitespace().collect::<Vec<_>>().join(" ")
                });
                let rich = rich.get(r).and_then(|row| row.get(i));
                let cell = match (marks.get(&r), column) {
                    (Some(mark), _) if i == 0 && !shown.is_empty() => {
                        let kind = if mark.0 { "total" } else { "subtotal" };
                        format!("[{}]{{{kind}}}", escape(&shown))
                    }
                    (_, Some(c)) => {
                        for what in rich.into_iter().flat_map(|cell| &cell.1) {
                            self.drop_note(what.clone());
                        }
                        escape(c.values.get(r).map_or("", String::as_str))
                    }
                    _ => rich.map_or_else(|| escape(&shown), |cell| cell.0.clone()),
                };
                let _ = write!(out, " {cell} |");
            }
            out.push('\n');
        }
        self.body.push_str(&out);
        self.body.push('\n');
    }

    fn finish(mut self, title: &str, lang: Option<&str>, source: EmbeddedSource) -> Import {
        let title = clean(title).trim().to_string();
        let title = if title.is_empty() {
            self.drop_note("There was no title. Write one");
            "Imported document".to_string()
        } else {
            title
        };
        let lang = lang
            .filter(|l| value::check(TypeName::Language, l, None).is_some())
            .map_or(String::new(), |l| format!("lang: {l}\n"));
        let mut tegas = format!(
            "---\nformat: 1\nprofile: record@1.0\ntitle: {title}\n{lang}---\n\n{}",
            self.body.trim_end()
        );
        tegas.truncate(tegas.trim_end().len());
        tegas.push('\n');
        match tegas_core::format(tegas.as_bytes()) {
            Ok(formatted) => tegas = formatted,
            Err(errors) => {
                for e in errors.iter().take(20) {
                    self.drop_note(format!(
                        "The draft has an error on line {}: {}",
                        e.pos.line, e.message
                    ));
                }
            }
        }
        Import {
            tegas,
            files: self.files,
            report: self.report,
            source,
            needs_confirmation: true,
        }
    }
}

fn plain(runs: &[Run]) -> String {
    runs.iter()
        .filter(|r| !r.hidden)
        .map(|r| r.text.as_str())
        .collect()
}

/// The text of runs that become plain text, and what that loses. `place` says
/// where the text goes, and `all_code` that code marks mean nothing there.
fn flat(runs: &[Run], place: &str, all_code: bool) -> (String, Vec<String>) {
    let mut lost = Vec::new();
    for run in runs {
        if run.hidden {
            lost.push("Hidden text was left out".to_string());
            continue;
        }
        if run.math.is_some() {
            lost.push(format!(
                "A formula in {place} was kept as LaTeX source: {}",
                run.text
            ));
        }
        if run.struck {
            lost.push("Struck-out text was kept without the line through it".to_string());
        }
        if (run.bold || run.italic) && !run.text.trim().is_empty() {
            lost.push("Bold or italic was left out".to_string());
        }
        if run.code && !all_code {
            lost.push("A code mark was left out".to_string());
        }
        if let Some(link) = &run.link {
            lost.push(format!("A link was left out: {link}"));
        }
    }
    (plain(runs), lost)
}

/// A fence that no line of the text closes.
fn fence(text: &str) -> String {
    let longest = text
        .lines()
        .map(|l| l.trim_start().bytes().take_while(|&b| b == b'`').count())
        .max()
        .unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

pub(crate) fn from_docx(read: Docx, source: EmbeddedSource) -> Import {
    let mut draft = Draft::default();
    let lang = read.lang;
    let mut title = String::new();
    let mut code: Vec<String> = Vec::new();
    // Open list markers: their width, for the indentation of what follows.
    let mut list: Vec<usize> = Vec::new();
    let mut in_list = false;
    // The last number at each level of the list that is open.
    let mut numbers: Vec<u32> = Vec::new();
    let flush = |draft: &mut Draft, code: &mut Vec<String>| {
        if code.is_empty() {
            return;
        }
        let text = code.join("\n");
        let fence = fence(&text);
        draft.block(&format!("{fence}\n{text}\n{fence}"));
        code.clear();
    };
    for block in read.blocks {
        if !matches!(&block, Block::Paragraph(Kind::Code, _)) {
            flush(&mut draft, &mut code);
        }
        match block {
            Block::Code { language, text } => {
                in_list = false;
                let text: String = text
                    .nfc()
                    .filter(|&c| c == '\t' || c == '\n' || !value::is_forbidden(c))
                    .collect();
                let fence = fence(&text);
                let end = if text.is_empty() { "" } else { "\n" };
                draft.block(&format!("{fence}{language}\n{text}{end}{fence}"));
            }
            Block::Picture { alt, path } => {
                in_list = false;
                let alt = draft.description(&alt);
                draft.drop_note(format!("A picture is not copied. Attach its file: {path}"));
                draft.block(&format!("![{}]({path})", escape(&alt)));
            }
            Block::Paragraph(Kind::Code, runs) => {
                in_list = false;
                // A line break inside the paragraph starts a new line.
                let text = draft.flat(&runs, "a code block", true);
                code.extend(text.split(['\n', '\r']).map(|line| {
                    line.nfc()
                        .filter(|&c| c == '\t' || !value::is_forbidden(c))
                        .collect::<String>()
                }));
            }
            Block::Paragraph(Kind::Title, runs) if title.is_empty() => {
                // A title is plain text: it holds no formula and no line.
                title = draft.flat(&runs, "the title", false);
            }
            Block::Paragraph(Kind::Title, runs) => {
                let text = draft.inline(&runs, false, false);
                // What writes nothing does not end a list.
                in_list &= text.is_empty();
                draft.heading(2, &text);
            }
            Block::Paragraph(Kind::Heading(n), runs) => {
                let text = draft.inline(&runs, false, false);
                in_list &= text.is_empty();
                draft.heading(n + 1, &text);
            }
            Block::Paragraph(kind @ (Kind::Bullet(_) | Kind::Number(..)), runs) => {
                let (level, number) = match kind {
                    Kind::Number(l, n) => (l, Some(n)),
                    Kind::Bullet(l) => (l, None),
                    _ => (0, None),
                };
                let text = draft.inline(&runs, true, false);
                if text.is_empty() {
                    continue;
                }
                if !in_list {
                    list.clear();
                    numbers.clear();
                }
                let level = level.min(list.len()).min(5);
                list.truncate(level);
                let indent: usize = list.iter().sum();
                numbers.resize(level + 1, 0);
                let marker = match number {
                    // A numbered list starts at 1 and counts up (T1305).
                    Some(wanted) => {
                        numbers[level] = numbers[level].saturating_add(1);
                        if numbers[level] != wanted {
                            draft.drop_note(format!(
                                "A numbered list was numbered again from 1: {wanted} became {}",
                                numbers[level]
                            ));
                        }
                        format!("{}. ", numbers[level])
                    }
                    None => {
                        numbers[level] = 0;
                        "- ".to_string()
                    }
                };
                list.push(marker.len());
                in_list = true;
                let first = format!("{}{marker}", " ".repeat(indent));
                draft.block(&paragraph(&first, text));
            }
            Block::Paragraph(kind, runs) => {
                let text = draft.inline(&runs, true, false);
                if text.is_empty() {
                    continue;
                }
                match kind {
                    Kind::Continue(level) if in_list && level > 0 => {
                        // The lists inside this item end here.
                        list.truncate(level);
                        numbers.truncate(level);
                        let indent: usize = list.iter().sum();
                        draft.block(&paragraph(&" ".repeat(indent), text));
                    }
                    _ => {
                        in_list = false;
                        draft.block(&paragraph("", text));
                    }
                }
            }
            Block::Image {
                alt, kind, bytes, ..
            } => {
                in_list = false;
                let path = format!("image-{}.{kind}", draft.files.len() + 1);
                let alt = draft.description(&alt);
                draft.block(&format!("![{}]({path})", escape(&alt)));
                draft.files.push((path, bytes));
            }
            Block::Table {
                rows,
                header,
                fields,
            } => {
                if rows.is_empty() || rows[0].is_empty() {
                    continue;
                }
                in_list = false;
                draft.tables += 1;
                if rows.iter().flatten().any(|c| c.merged) {
                    draft.drop_note("Merged cells were split");
                }
                let width = rows.iter().map(Vec::len).max().unwrap_or(0).min(200);
                if !header && !fields {
                    draft.drop_note(
                        "A table has no marked header row. Its first row was used as the header",
                    );
                }
                let (mut names, body): (Vec<String>, _) = if fields {
                    draft.drop_note(
                        "The fields under the title became a table. Move them to the front matter",
                    );
                    (vec!["Field".into(), "Value".into()], &rows[..])
                } else {
                    let names = rows[0]
                        .iter()
                        .map(|c| draft.flat(&c.runs, "a header cell", false));
                    (names.collect(), &rows[1..])
                };
                names.resize(width, String::new());
                let mut shown = Vec::new();
                let mut rich = Vec::new();
                for row in body {
                    shown.push(
                        row.iter()
                            .map(|c| {
                                if c.runs.iter().any(|r| r.math.is_some()) {
                                    draft.inline(&c.runs, true, true)
                                } else {
                                    plain(&c.runs)
                                }
                            })
                            .collect::<Vec<_>>(),
                    );
                    rich.push(
                        row.iter()
                            .map(|c| {
                                let lost = flat(&c.runs, "a typed column", false).1;
                                (draft.inline(&c.runs, true, true), lost)
                            })
                            .collect::<Vec<_>>(),
                    );
                }
                draft.table(
                    &names,
                    &shown,
                    &rich,
                    &[],
                    &BTreeMap::new(),
                    lang.as_deref(),
                );
            }
        }
    }
    flush(&mut draft, &mut code);
    for (what, text) in &read.around {
        draft.drop_note(format!("Text of a {what} was left out: {text}"));
    }
    // First, so that a long list of what was left out does not hide them.
    for check in read.checks {
        draft.drop_note(check);
    }
    for odd in &read.odd {
        draft.drop_note(format!("Left out: {odd}"));
    }
    draft.finish(&title, lang.as_deref(), source)
}

/// The text of a date for the number Excel keeps.
fn date_of(serial: i64) -> Option<String> {
    if !(61..=2_958_465).contains(&serial) {
        return None;
    }
    // Days from 1970-01-01, then the civil calendar.
    let z = serial - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// The type a number cell carries, and its spelling in the format.
fn typed(cell: &Cell) -> Option<(TypeName, String)> {
    let number = match &cell.value {
        Value::Bool(b) => return Some((TypeName::Bool, b.to_string())),
        Value::Number(n) => n,
        _ => return None,
    };
    let decimal = Decimal::parse(number)?;
    // The literal words of the first section of the format, and its codes.
    let mut words: Vec<String> = Vec::new();
    let mut code = String::new();
    let (mut word, mut bracket) = (String::new(), false);
    let tokens = read_xlsx::tokens(&cell.format);
    let section = tokens.split(|t| *t == (false, ';')).next().unwrap_or(&[]);
    for &(literal, c) in section.iter().chain([&(false, ' ')]) {
        if literal {
            word.push(c);
            continue;
        }
        if !word.trim().is_empty() {
            words.push(word.trim().to_string());
        }
        word.clear();
        // Colours such as `[red]` are not codes of a date.
        bracket |= c == '[';
        if !bracket {
            code.push(c);
        }
        bracket &= c != ']';
    }
    let currency = words.iter().find_map(|w| match w.as_str() {
        "Rp" => Some("IDR"),
        "$" | "US$" => Some("USD"),
        "€" => Some("EUR"),
        w => value::currency_digits(w).map(|_| w),
    });
    if let Some(currency) = currency {
        let text = value::spell(TypeName::Money, currency, &decimal);
        return value::check(TypeName::Money, &text, None).map(|_| (TypeName::Money, text));
    }
    if code.contains('%') {
        let percent = decimal.mul(&Decimal::parse("100")?);
        return Some((TypeName::Percent, format!("{percent}%")));
    }
    if code.contains('y') || code.contains('d') {
        let text = date_of(number.parse().ok()?)?;
        return Some((TypeName::Date, text));
    }
    if code.contains('h') {
        let fraction = number.strip_prefix("0.")?;
        let digits: u128 = fraction.get(..fraction.len().min(15))?.parse().ok()?;
        let scale = 10u128.pow(fraction.len().min(15) as u32);
        let s = (digits * 86_400 + scale / 2) / scale;
        let mut text = format!("{:02}:{:02}", s / 3600, s / 60 % 60);
        if !s.is_multiple_of(60) {
            let _ = write!(text, ":{:02}", s % 60);
        }
        return value::check(TypeName::Time, &text, None).map(|_| (TypeName::Time, text));
    }
    if let Some(unit) = words.first() {
        let text = format!("{number} {unit}");
        if value::check(TypeName::Quantity, &text, None).is_some() {
            return Some((TypeName::Quantity, text));
        }
    }
    let ty = if number.contains('.') {
        TypeName::Number
    } else {
        TypeName::Count
    };
    Some((ty, number.clone()))
}

fn sheet_table(draft: &mut Draft, sheet: &Sheet) {
    let Some(&(top, _)) = sheet.cells.keys().next() else {
        return;
    };
    let left = sheet.cells.keys().map(|k| k.1).min().unwrap_or(0);
    let right = sheet.cells.keys().map(|k| k.1).max().unwrap_or(0);
    let width = (right - left + 1).min(200);
    if right - left >= 200 {
        draft.drop_note(format!(
            "Columns after the first 200 of `{}` were left out",
            sheet.name
        ));
    }
    let lines: std::collections::BTreeSet<u32> = sheet.cells.keys().map(|k| k.0).collect();
    let get = |r: u32, c: u32| sheet.cells.get(&(r, left + c));
    let text = |cell: Option<&Cell>| match cell {
        None => String::new(),
        Some(cell) => match (&cell.value, typed(cell)) {
            (Value::Text(t), _) => t.clone(),
            (_, Some((_, t))) => t,
            (Value::Number(n), None) => n.clone(),
            (Value::Error(e), None) => e.clone(),
            _ => String::new(),
        },
    };
    let body: Vec<u32> = lines.iter().copied().filter(|&r| r != top).collect();
    let header: Vec<String> = (0..width).map(|c| text(get(top, c))).collect();
    let rows: Vec<Vec<String>> = body
        .iter()
        .map(|&r| (0..width).map(|c| text(get(r, c))).collect())
        .collect();
    let mut marks = BTreeMap::new();
    for (i, &r) in body.iter().enumerate() {
        let sums: Vec<usize> = (0..width)
            .filter(|&c| {
                get(r, c)
                    .and_then(|cell| cell.formula.as_deref())
                    .is_some_and(|f| f.starts_with("SUBTOTAL(9,") || f.starts_with("SUM("))
            })
            .map(|c| c as usize)
            .collect();
        if !sums.is_empty() {
            marks.insert(i, (i + 1 == body.len(), sums));
        }
    }
    let formulas = sheet.cells.values().any(|c| c.formula.is_some());
    if formulas {
        draft.drop_note("Formulas were not kept. Their stored results were used");
    }
    if sheet.cells.values().any(|c| c.unseen) {
        draft.drop_note("Some cells have text that cannot be seen. It was imported too");
    }
    if sheet.cells.values().any(|c| c.hidden) {
        draft.drop_note("Hidden rows or columns were imported too");
    }
    let known: Vec<Option<Guessed>> = (0..width)
        .map(|c| {
            let mut ty = None;
            let mut values = Vec::new();
            for (i, &r) in body.iter().enumerate() {
                let cell = get(r, c);
                let skip = marks
                    .get(&i)
                    .is_some_and(|m: &(bool, Vec<usize>)| !m.1.contains(&(c as usize)));
                match cell {
                    None => values.push(String::new()),
                    Some(_) if skip => values.push(String::new()),
                    Some(cell) => {
                        let (found, value) = typed(cell)?;
                        // Whole and decimal numbers make one column.
                        ty = match (ty, found) {
                            (None, f) => Some(f),
                            (Some(a), b) if a == b => Some(a),
                            (Some(TypeName::Count), TypeName::Number)
                            | (Some(TypeName::Number), TypeName::Count) => Some(TypeName::Number),
                            _ => return None,
                        };
                        values.push(value);
                    }
                }
            }
            Some(Guessed {
                ty: ty?,
                confidence: 95,
                values,
                note: "From the cell type and number format",
            })
        })
        .collect();
    // A column with a text cell stays text: guessing would lose zeros.
    let known: Vec<Option<Guessed>> = known
        .into_iter()
        .enumerate()
        .map(|(c, k)| {
            k.or_else(|| {
                Some(Guessed {
                    ty: TypeName::Text,
                    confidence: 90,
                    values: rows.iter().map(|r| r[c].clone()).collect(),
                    note: "Excel holds text here",
                })
                .filter(|g| g.values.iter().any(|v| !v.is_empty()))
                .map(|mut g| {
                    g.values = g
                        .values
                        .iter()
                        .map(|v| clean(v).split_whitespace().collect::<Vec<_>>().join(" "))
                        .collect();
                    g
                })
            })
        })
        .collect();
    draft.tables += 1;
    draft.table(&header, &rows, &[], &known, &marks, None);
}

pub(crate) fn from_xlsx(read: Xlsx, source: EmbeddedSource) -> Import {
    let mut draft = Draft::default();
    let title = read
        .sheets
        .first()
        .map_or("", |s| s.name.as_str())
        .to_string();
    for sheet in &read.sheets {
        let name = escape(clean(&sheet.name).trim());
        draft.heading(2, &name);
        sheet_table(&mut draft, sheet);
        for odd in &sheet.odd {
            draft.drop_note(format!("Left out of `{}`: {odd}", sheet.name));
        }
        for text in &sheet.around {
            draft.drop_note(format!("A header or footer was left out: {text}"));
        }
    }
    for odd in &read.odd {
        draft.drop_note(format!("Left out: {odd}"));
    }
    draft.finish(&title, None, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_docx::Cell as TextCell;

    #[test]
    fn a_hidden_paragraph_does_not_end_a_numbered_list() {
        let run = |hidden| Run {
            text: "a".into(),
            hidden,
            ..Run::default()
        };
        let item = |n| Block::Paragraph(Kind::Number(0, n), vec![run(false)]);
        let hidden = Block::Paragraph(Kind::Text, vec![run(true)]);
        let read = Docx {
            blocks: vec![item(1), hidden, item(2)],
            ..Docx::default()
        };
        let import = from_docx(read, EmbeddedSource::None);
        assert!(import.tegas.contains("2. a"), "{}", import.tegas);
    }

    #[test]
    fn hidden_text_of_a_title_or_header_is_said() {
        let run = |text: &str, hidden| Run {
            text: text.into(),
            hidden,
            ..Run::default()
        };
        let cell = |runs| TextCell {
            runs,
            merged: false,
        };
        let title = Block::Paragraph(Kind::Title, vec![run("Offer", false), run("secret", true)]);
        let table = Block::Table {
            rows: vec![
                vec![cell(vec![run("Name", false), run("secret", true)])],
                vec![cell(vec![run("Ink", false)])],
            ],
            header: true,
            fields: false,
        };
        for block in [title, table] {
            let read = Docx {
                blocks: vec![block],
                ..Docx::default()
            };
            let import = from_docx(read, EmbeddedSource::None);
            assert!(!import.tegas.contains("secret"), "{}", import.tegas);
            let dropped = import.report.dropped.join("\n");
            assert!(dropped.contains("Hidden text"), "{dropped}");
        }
    }
}
