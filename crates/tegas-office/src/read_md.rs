//! Reading what a Markdown file (GFM) shows, as the blocks of a draft. Nothing
//! is run or fetched: HTML, pictures and addresses are only text.

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use tegas_core::math;

use crate::limits::{note, too_much, MAX_GRID, MAX_TEXT_BYTES};
use crate::read_docx::{Block, Cell, Docx, Kind, Run};
use crate::OfficeError;

/// The widest table that a draft takes.
const MAX_COLUMNS: usize = 200;

#[derive(Default)]
struct Read {
    out: Docx,
    /// The runs of the block that is being read.
    runs: Vec<Run>,
    bold: usize,
    italic: usize,
    struck: usize,
    link: Option<Rc<str>>,
    /// The open link has text, or what it loses is already said.
    link_used: bool,
    /// The number of the next item of each open list, for numbered ones.
    lists: Vec<Option<u64>>,
    /// The open item has not had its first paragraph.
    marker: bool,
    heading: Option<HeadingLevel>,
    /// The language and text of an open code block.
    code: Option<(String, String)>,
    /// The path and description of an open picture.
    picture: Option<(String, String)>,
    /// A picture that may be alone in its paragraph.
    alone: Option<(String, String)>,
    rows: Vec<Vec<Cell>>,
    cells: usize,
    /// The bytes of link addresses, each use counted.
    linked: usize,
    /// The `$$` formulas of the open paragraph or cell.
    display: Vec<String>,
    /// The open pictures inside the description of a picture.
    inner_pictures: usize,
    /// The labels of the links and pictures, to find unused definitions.
    labels: Vec<String>,
}

/// `%20` and its kind, as they are in the address of a picture.
fn percent_decoded(path: &str) -> String {
    let mut out = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (first, tail) {
            (b'%', [a, b, after @ ..]) if hex(*a).is_some() && hex(*b).is_some() => {
                out.push((hex(*a).unwrap_or(0) * 16 + hex(*b).unwrap_or(0)) as u8);
                rest = after;
            }
            _ => {
                out.push(first);
                rest = tail;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.to_string())
}

impl Read {
    fn odd(&mut self, what: &str) {
        if !self.out.odd.iter().any(|o| o == what) {
            note(&mut self.out.odd, what);
        }
    }

    /// Adds text with the marks that are open, and joins it to the run before
    /// when they are the same.
    fn run(&mut self, text: &str, code: bool, math: Option<bool>) {
        if let Some((_, alt)) = &mut self.picture {
            alt.push_str(text);
            return;
        }
        self.link_used |= !text.trim().is_empty();
        self.text_beside_picture(text);
        let run = Run {
            text: String::new(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            struck: self.struck > 0,
            code,
            hidden: false,
            link: self.link.clone(),
            math,
        };
        match self.runs.last_mut() {
            Some(last)
                if !code
                    && math.is_none()
                    && !last.code
                    && last.math.is_none()
                    && (last.bold, last.italic, last.struck)
                        == (run.bold, run.italic, run.struck)
                    && last.link == run.link =>
            {
                last.text.push_str(text);
            }
            _ => self.runs.push(Run {
                text: text.to_string(),
                ..run
            }),
        }
    }

    /// A picture with text beside it cannot be a block, so only its words stay.
    fn text_beside_picture(&mut self, text: &str) {
        if !text.trim().is_empty() {
            if let Some((path, alt)) = self.alone.take() {
                self.odd(&format!("a picture inside text: {path}"));
                self.run(&alt, false, None);
            }
        }
    }

    /// A formula, if the maths subset can say it. Otherwise the draft keeps it
    /// as code and says so.
    fn formula(&mut self, latex: &str, block: bool) {
        // GitHub writes `$`x`$`.
        let latex = latex
            .strip_prefix('`')
            .and_then(|l| l.strip_suffix('`'))
            .unwrap_or(latex);
        let latex = latex.split(['\n', '\r']).collect::<Vec<_>>().join(" ");
        let latex = latex.trim();
        // A backtick would close the code span that holds a formula.
        if latex.contains('`') {
            self.odd("a formula with a backtick is kept as text");
            let mark = if block { "$$" } else { "$" };
            self.run(&format!("{mark}{latex}{mark}"), false, None);
            return;
        }
        self.run(latex, false, Some(block));
    }

    /// A tag inside a line. The text on both sides must not become one word.
    fn inline_html(&mut self, tag: &str) {
        if tag.starts_with("<!--") {
            self.html(tag);
            return;
        }
        let name: String = tag
            .trim_start_matches(['<', '/'])
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if name.eq_ignore_ascii_case("br") {
            if tag.contains('=') {
                self.html(tag);
            }
            self.run(" ", false, None);
        } else {
            self.odd("an HTML tag inside a line is kept as text");
            self.run(tag, false, None);
        }
    }

    /// HTML that is left out, quoted so that no word of it is lost.
    fn html(&mut self, html: &str) {
        let html = html.split_whitespace().collect::<Vec<_>>().join(" ");
        if !html.is_empty() {
            self.odd(&format!("HTML: {html}"));
        }
    }

    /// Asks for a check of each `$$` formula that could be money or a name.
    /// Called when the whole paragraph or cell has been read.
    fn check_display(&mut self) {
        let texts = self.runs.iter().filter(|r| !r.text.trim().is_empty());
        let alone = texts.count() <= 1;
        for latex in std::mem::take(&mut self.display) {
            let unsure = !latex.contains(char::is_alphanumeric)
                || two_letters(&latex)
                || !alone && !latex.starts_with(char::is_alphabetic);
            if unsure && !command(&latex) {
                let check = format!("Check a formula between double dollar signs: $${latex}$$");
                note(&mut self.out.checks, &check);
            }
        }
    }

    /// Ends the runs that are open as a paragraph, heading or nothing.
    fn flush(&mut self) {
        self.check_display();
        let runs = std::mem::take(&mut self.runs);
        if let Some((path, alt)) = self.alone.take() {
            self.out.blocks.push(Block::Picture { alt, path });
        }
        if runs.iter().all(|r| r.text.trim().is_empty()) {
            return;
        }
        let kind = match self.heading {
            // The first `#` is the title.
            Some(HeadingLevel::H1) => Kind::Title,
            Some(level) => Kind::Heading(level as usize - 1),
            None => match (self.lists.len().checked_sub(1), self.lists.last()) {
                (Some(level), Some(number)) if self.marker => match number {
                    Some(n) => Kind::Number(level, u32::try_from(*n).unwrap_or(u32::MAX)),
                    None => Kind::Bullet(level),
                },
                (Some(level), _) => Kind::Continue(level + 1),
                _ => Kind::Text,
            },
        };
        self.marker = false;
        self.out.blocks.push(Block::Paragraph(kind, runs));
    }

    fn code_block(&mut self, language: String, text: String) {
        if !self.lists.is_empty() {
            self.odd("the place of a code block inside a list; it follows the list");
        }
        if language == "math" {
            let latex = text.split(['\n', '\r']).collect::<Vec<_>>().join(" ");
            let latex = latex.trim();
            if !latex.contains('`') && math::parse(latex, true).is_ok() {
                self.run(latex, false, Some(true));
                self.flush();
                return;
            }
            self.odd("a `math` block that is not in the maths subset is kept as code");
        }
        // The format writes the name in lower case.
        let lower = language.to_ascii_lowercase();
        let fits = lower.len() <= 32
            && lower
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-+.#".contains(c));
        let language = if fits {
            lower
        } else {
            self.odd(&format!(
                "the name of the language of a code block: {language}"
            ));
            String::new()
        };
        self.out.blocks.push(Block::Code { language, text });
    }

    fn start(&mut self, tag: Tag) -> Result<(), OfficeError> {
        match tag {
            Tag::Paragraph => {}
            Tag::Heading { level, .. } => {
                self.flush();
                self.heading = Some(level);
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.struck += 1,
            Tag::Link {
                dest_url,
                title,
                id,
                ..
            } => {
                self.labels.push(id.to_string());
                self.linked += dest_url.len() + title.len();
                if self.linked > MAX_TEXT_BYTES {
                    return Err(too_much("much link text"));
                }
                if !title.is_empty() {
                    self.odd(&format!("the title of a link: {title}"));
                }
                self.link = Some(Rc::from(&*dest_url));
                self.link_used = false;
            }
            Tag::Image {
                dest_url,
                title,
                id,
                ..
            } => {
                self.labels.push(id.to_string());
                self.linked += dest_url.len() + title.len();
                if self.linked > MAX_TEXT_BYTES {
                    return Err(too_much("much link text"));
                }
                if !title.is_empty() {
                    self.odd(&format!("the title of a picture: {title}"));
                }
                if self.picture.is_some() {
                    self.inner_pictures += 1;
                    self.odd(&format!(
                        "a picture in the description of a picture: {dest_url}"
                    ));
                } else {
                    self.picture = Some((dest_url.to_string(), String::new()));
                }
            }
            Tag::List(number) => {
                self.flush();
                self.marker = false;
                self.lists.push(number);
            }
            Tag::Item => self.marker = true,
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        let mut words = info.split_whitespace();
                        let language = words.next().unwrap_or_default().to_string();
                        let rest = words.collect::<Vec<_>>().join(" ");
                        if !rest.is_empty() {
                            self.odd(&format!(
                                "the rest of the line that opens a code block: {rest}"
                            ));
                        }
                        language
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((language, String::new()));
            }
            Tag::Table(columns) => {
                self.flush();
                if columns.len() > MAX_COLUMNS {
                    return Err(too_much("many columns in a table"));
                }
                self.rows.clear();
            }
            Tag::TableHead | Tag::TableRow => self.rows.push(Vec::new()),
            Tag::TableCell => {
                self.cells += 1;
                if self.cells > MAX_GRID {
                    return Err(too_much("many table cells"));
                }
                self.runs.clear();
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.odd("the marks of a quote");
            }
            Tag::HtmlBlock => self.flush(),
            // Not turned on.
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.heading = None;
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.struck = self.struck.saturating_sub(1),
            TagEnd::Link => {
                if let Some(link) = self.link.take() {
                    if !self.link_used {
                        self.odd(&format!("a link with no text: {link}"));
                    }
                }
            }
            TagEnd::Image => {
                if self.inner_pictures > 0 {
                    self.inner_pictures -= 1;
                    return;
                }
                let Some((dest, alt)) = self.picture.take() else {
                    return;
                };
                let path = percent_decoded(&dest);
                let usable =
                    tegas_core::value::check(tegas_core::value::TypeName::Evidence, &path, None)
                        .is_some();
                let beside_text = self.runs.iter().any(|r| !r.text.trim().is_empty());
                if usable && !beside_text && self.alone.is_none() {
                    if let Some(link) = self.link.clone() {
                        self.odd(&format!("the link of a picture: {link}"));
                        self.link_used = true;
                    }
                    self.alone = Some((path, alt));
                } else {
                    self.odd(&format!("a picture: {dest}"));
                    self.run(&alt, false, None);
                }
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                self.marker = false;
            }
            TagEnd::Item => {
                self.flush();
                if let Some(Some(n)) = self.lists.last_mut() {
                    *n = n.saturating_add(1);
                }
                self.marker = false;
            }
            TagEnd::CodeBlock => {
                if let Some((language, mut text)) = self.code.take() {
                    if text.ends_with('\n') {
                        text.pop();
                    }
                    self.code_block(language, text);
                }
            }
            TagEnd::TableCell => {
                if let Some((path, alt)) = self.alone.take() {
                    self.odd(&format!("a picture in a table: {path}"));
                    self.run(&alt, false, None);
                }
                self.check_display();
                let runs = std::mem::take(&mut self.runs);
                if let Some(row) = self.rows.last_mut() {
                    row.push(Cell {
                        runs,
                        merged: false,
                    });
                }
            }
            TagEnd::Table => {
                let rows = std::mem::take(&mut self.rows);
                self.out.blocks.push(Block::Table {
                    rows,
                    header: true,
                    fields: false,
                });
            }
            _ => {}
        }
    }
}

/// Whether the text has a LaTeX command, such as `\sin`.
fn command(latex: &str) -> bool {
    let after = latex.split('\\').skip(1);
    after
        .into_iter()
        .any(|p| p.starts_with(char::is_alphabetic))
}

/// Whether two letters stand side by side, as in a word.
fn two_letters(latex: &str) -> bool {
    let next = latex.chars().skip(1);
    latex
        .chars()
        .zip(next)
        .any(|(a, b)| a.is_alphabetic() && b.is_alphabetic())
}

/// The note for a `$…$` that could be money or a name. It is surely a formula
/// only in the form $`x`$, with a command, or when it starts with a letter, has
/// no two letters side by side, no operator at the end and no letter right after
/// it.
fn dollar_check(latex: &str, letter_after: bool) -> Option<String> {
    let github = latex.len() > 1 && latex.starts_with('`') && latex.ends_with('`');
    let words = two_letters(latex);
    // After ^ or _ the sign is an index, as in x^+.
    let open = latex
        .strip_suffix(['/', '-', '+', '=', '*', ',', ':', '<', '>'])
        .is_some_and(|before| !before.ends_with(['^', '_']));
    let surely = latex.starts_with(char::is_alphabetic) && !words && !open && !letter_after;
    if github || command(latex) || surely {
        None
    } else if words {
        Some(format!(
            "Check a formula between dollar signs that has words: {latex} (the file has ${latex}$)"
        ))
    } else {
        Some(format!(
            "Check a formula between dollar signs, it may be money or a name: ${latex}$"
        ))
    }
}

/// Notes the link definitions that no link uses, which show nothing. `spans`
/// are those of the parser, `used` the starts of those a link took, and `shown`
/// is the text that is code, HTML or part of the draft.
fn unused_definitions(
    read: &mut Read,
    text: &str,
    mut spans: Vec<Range<usize>>,
    used: &HashSet<usize>,
    mut shown: Vec<Range<usize>>,
) {
    let quote = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let what = "a link definition that nothing uses";
    spans.sort_by_key(|s| s.start);
    for span in spans.iter().filter(|s| !used.contains(&s.start)) {
        read.odd(&format!("{what}: {}", quote(&text[span.clone()])));
    }
    // The parser keeps only the first definition of a label.
    shown.append(&mut spans);
    shown.sort_by_key(|s| s.start);
    // The furthest end of the ranges that start before the end of the line.
    let (mut next_range, mut reached) = (0, 0);
    let mut start = 0;
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let at = start..start + line.len();
        start = at.end;
        let marks = |c: char| c.is_ascii_digit() || " \t>-*+.)".contains(c);
        let line = line.trim_start_matches(marks).trim_end();
        while let Some(range) = shown.get(next_range).filter(|r| r.start < at.end) {
            reached = reached.max(range.end);
            next_range += 1;
        }
        if reached <= at.start && line.starts_with('[') && line.contains("]:") {
            // The address can be on the next line.
            let next = lines.peek().filter(|_| line.ends_with("]:"));
            let next = next.map_or("", |l| l.trim());
            read.odd(&format!("{what}: {}", quote(&format!("{line} {next}"))));
        }
    }
}

/// The text after the metadata at the very top, if it has some. The parser
/// would also take two rules in the body for metadata, and drop what is between.
fn after_metadata(text: &str) -> Option<&str> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" || lines.clone().next()?.trim().is_empty() {
        return None;
    }
    // A rule can also start a file, so the block must look like YAML: its first
    // line that is not a comment is `key:`.
    let key = lines
        .clone()
        .map(str::trim_end)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let (key, value) = key.split_once(':')?;
    if key.is_empty()
        || key.contains(char::is_whitespace)
        || !(value.is_empty() || value.starts_with(' '))
    {
        return None;
    }
    let mut length = first.len();
    for line in lines {
        length += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return Some(&text[length..]);
        }
    }
    None
}

pub(crate) fn read(bytes: &[u8]) -> Result<Docx, OfficeError> {
    if bytes.len() > tegas_core::MAX_BYTES {
        return Err(OfficeError::new("The file is too large"));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| OfficeError::new("The file is not UTF-8 text"))?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    let mut read = Read::default();
    let text = match after_metadata(text) {
        Some(body) => {
            // Without the two fences.
            let lines: Vec<&str> = text[..text.len() - body.len()].lines().collect();
            let lines = &lines[1..lines.len() - 1];
            let first = lines.iter().find(|line| !line.trim().is_empty());
            let first: String = first.map_or("", |l| l.trim()).chars().take(80).collect();
            read.odd(&format!(
                "the metadata at the top ({} lines, the first is `{first}`)",
                lines.len()
            ));
            for line in lines.iter().filter(|line| !line.trim().is_empty()) {
                read.odd(&format!("a line of the metadata: {}", line.trim()));
            }
            body
        }
        None => text,
    };
    let mut events = Parser::new_ext(text, options).into_offset_iter();
    // Code, HTML and the text that is read. A definition is none of these.
    let mut shown = Vec::new();
    // Where the last cell of the open table row ends.
    let mut cell_end = 0;
    for (event, at) in events.by_ref() {
        if matches!(
            event,
            Event::Text(_)
                | Event::Code(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::InlineHtml(_)
                | Event::TaskListMarker(_)
                | Event::Start(
                    Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::Link { .. } | Tag::Image { .. }
                )
        ) {
            shown.push(at.clone());
        }
        match event {
            Event::Start(tag) => read.start(tag)?,
            Event::End(tag) => {
                match tag {
                    TagEnd::TableCell => cell_end = at.end,
                    // The parser drops the cells after the last column.
                    TagEnd::TableHead | TagEnd::TableRow => {
                        let rest = text.get(cell_end..at.end).unwrap_or("");
                        let rest = rest.trim_matches(|c: char| c == '|' || c.is_whitespace());
                        if !rest.is_empty() {
                            read.odd(&format!(
                                "text after the last column of a table row: {rest}"
                            ));
                        }
                    }
                    _ => {}
                }
                read.end(tag);
            }
            Event::Text(t) => match &mut read.code {
                Some((_, code)) => code.push_str(&t),
                None => read.run(&t, false, None),
            },
            Event::Code(t) => read.run(&t, true, None),
            // The parser takes `$5-$10` as a formula. As in Pandoc, a digit
            // may not follow the closing `$`, and here also no letter or digit
            // may be before the opening one.
            Event::InlineMath(t) => {
                if text[..at.start].ends_with(char::is_alphanumeric)
                    || text[at.end..].starts_with(|c: char| c.is_ascii_digit())
                {
                    read.run(&format!("${t}$"), false, None);
                    // Marks inside it were not read.
                    let kept = format!("Text between dollar signs was kept as text: ${t}$");
                    note(&mut read.out.checks, &kept);
                } else {
                    let after = text[at.end..].starts_with(char::is_alphabetic);
                    if let Some(check) = dollar_check(&t, after) {
                        note(&mut read.out.checks, &check);
                    }
                    read.formula(&t, false);
                }
            }
            Event::DisplayMath(t) => {
                read.formula(&t, true);
                read.display.push(t.trim().to_string());
            }
            Event::SoftBreak | Event::HardBreak => read.run(" ", false, None),
            Event::Html(html) => read.html(&html),
            Event::InlineHtml(tag) => read.inline_html(&tag),
            Event::Rule => {
                read.flush();
                read.odd("a horizontal line");
            }
            Event::TaskListMarker(done) => {
                read.odd("a task list mark is kept as text");
                read.run(if done { "[x] " } else { "[ ] " }, false, None);
            }
            // Footnotes are not turned on.
            Event::FootnoteReference(_) => {}
        }
    }
    read.flush();
    let definitions = events.reference_definitions();
    let used: HashSet<_> = read
        .labels
        .iter()
        .filter_map(|label| definitions.get(label).map(|d| d.span.start))
        .collect();
    let spans = definitions.iter().map(|d| d.1.span.clone()).collect();
    unused_definitions(&mut read, text, spans, &used, shown);
    Ok(read.out)
}
