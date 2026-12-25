//! Tegas format 1: parse, check, format. `spec/SPEC.md` is the authority.
//!
//! This crate reads no files, network, clock or environment. The caller gives
//! the bytes, the names of the attached files and the profiles.
//!
//! ```
//! let text = b"---\nformat: 1\nprofile: record@1.0\ntitle: A\n---\n";
//! let report = tegas_core::check(text, &tegas_core::Options::default());
//! assert!(report.has_errors()); // the profile needs more
//! ```

#![forbid(unsafe_code)]

pub mod ast;
mod baseline;
mod block;
mod check;
pub mod data;
pub mod decimal;
pub mod diag;
mod fmt;
mod front;
mod inline;
pub mod json;
pub mod math;
pub mod model;
mod names;
mod pattern;
pub mod profile;
mod section;
mod source;
mod tree;
pub mod value;

use ast::{BlockKind, Document};
use data::DataSection;
use diag::{pos, Diagnostic, Fix, Severity, Sink};
use model::Model;
use profile::Profile;

pub use front::{front_value_of, set_front_value, FrontError};
pub use names::{key_of, parse_key_path};
pub use source::{MAX_BYTES, MAX_LINE};

macro_rules! builtin {
    ($($id:literal),+) => {
        /// The released profiles: `name@version` and the bytes of the file.
        pub const BUILTIN_PROFILES: &[(&str, &[u8])] = &[
            $(($id, include_bytes!(concat!("../../../profiles/", $id, ".json")))),+
        ];
    };
}

builtin!(
    "api@1.0",
    "change-request@1.0",
    "config@1.0",
    "contract@1.0",
    "deliverable@1.0",
    "expense-claim@1.0",
    "handover@1.0",
    "incident-review@1.0",
    "invoice@1.0",
    "minutes@1.0",
    "payment-receipt@1.0",
    "purchase-order@1.0",
    "quotation@1.0",
    "record@1.0",
    "sprint@1.0",
    "statement-of-work@1.0",
    "uat@1.0",
    "user-guide@1.0"
);

/// The bytes of a released profile.
pub fn builtin_profile(id: &str) -> Option<Vec<u8>> {
    BUILTIN_PROFILES
        .iter()
        .find(|p| p.0 == id)
        .map(|p| p.1.to_vec())
}

/// What the checker is given besides the document.
#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// Gives the bytes of the profile `name@version`.
    pub profiles: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// The names of the attached files.
    pub attachments: &'a [String],
    /// The older version, for the baseline check of models.
    pub baseline: Option<&'a [u8]>,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            profiles: &builtin_profile,
            attachments: &[],
            baseline: None,
        }
    }
}

/// The result of a check.
#[derive(Debug, Default)]
pub struct Report {
    /// Sorted by line, column and code.
    pub diagnostics: Vec<Diagnostic>,
    /// `None` if the bytes could not be read at all.
    pub document: Option<Document>,
    /// The data and model. Only set if there is no error.
    pub data: Option<Vec<DataSection>>,
    pub model: Option<Model>,
    /// The profile that was used.
    pub profile: Option<Profile>,
}

impl Report {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }
}

/// A document after the first two stages: bytes and syntax.
#[derive(Debug, Default)]
pub struct Parsed {
    /// Values are not checked yet.
    pub document: Option<Document>,
    pub diagnostics: Vec<Diagnostic>,
}

struct Read {
    document: Document,
    source: source::Source,
    /// The line of the closing `---`.
    close: usize,
}

/// Stages 1 and 2.
fn read(input: &[u8], sink: &mut Sink) -> Option<Read> {
    let source = source::read(input, sink)?;
    let front = front::read(&source, sink);
    let blocks = block::parse(&source.lines, front.body, sink);
    nfc_in_data(&blocks, &source.not_nfc, sink);
    let close = front.close;
    Some(Read {
        document: Document {
            front: front.fields,
            blocks,
        },
        source,
        close,
    })
}

/// A line that is not NFC is an error in a `{data}` section.
fn nfc_in_data(blocks: &[ast::Block], not_nfc: &[usize], sink: &mut Sink) {
    if not_nfc.is_empty() {
        return;
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    for block in blocks {
        if block.is_broken_heading() {
            if let Some((start, _)) = open.take() {
                ranges.push((start, block.span.start.line));
            }
        }
        if let BlockKind::Heading(h) = &block.kind {
            let line = block.span.start.line;
            if let Some((start, level)) = open {
                if h.level <= level {
                    ranges.push((start, line));
                    open = None;
                }
            }
            if open.is_none() && h.tag.as_deref() == Some("data") {
                open = Some((line, h.level));
            }
        }
    }
    if let Some((start, _)) = open {
        ranges.push((start, usize::MAX));
    }
    for d in sink.list.iter_mut().filter(|d| d.code == 1004) {
        let line = d.pos.line;
        let i = ranges.partition_point(|r| r.0 <= line);
        if i > 0 && line < ranges[i - 1].1 {
            d.severity = Severity::Error;
            d.fix = Fix::Meaning;
        }
    }
}

/// Parses bytes into a document tree.
pub fn parse(input: &[u8]) -> Parsed {
    let mut sink = Sink::default();
    let read = read(input, &mut sink);
    Parsed {
        document: read.map(|r| r.document),
        diagnostics: sink.finish(),
    }
}

fn too_big() -> Diagnostic {
    let mut sink = Sink::default();
    sink.add(1009, pos(1, 1), "The standard form would be too big");
    sink.list.remove(0)
}

/// The standard form (section 10). A file with a syntax error is refused, and
/// the diagnostics say why.
pub fn format(input: &[u8]) -> Result<String, Vec<Diagnostic>> {
    let mut sink = Sink::default();
    let read = read(input, &mut sink);
    let refused = sink.has_error_below(1500);
    match read {
        Some(read) if !refused => {
            fmt::write(&read.document.front, &read.document.blocks).map_err(|_| vec![too_big()])
        }
        _ => Err(sink.finish()),
    }
}

/// The first difference between the clean text and the standard form.
fn difference(source: &source::Source, formatted: &str) -> Option<diag::Pos> {
    let mut count = source.lines.len();
    while count > 0 && source.lines[count - 1].is_blank() && !source.lines[count - 1].content {
        count -= 1;
    }
    let mut wanted = formatted.lines();
    for (n, line) in source.lines[..count].iter().enumerate() {
        let have = if line.content {
            &line.chars[..]
        } else {
            line.text()
        };
        let Some(want) = wanted.next() else {
            return Some(pos(n + 1, 1));
        };
        let mut want = want.chars();
        for (i, &c) in have.iter().enumerate() {
            if want.next() != Some(c) {
                return Some(pos(n + 1, i + 1));
            }
        }
        if want.next().is_some() {
            return Some(pos(n + 1, have.len() + 1));
        }
    }
    wanted.next().map(|_| pos(count + 1, 1))
}

/// The profile named in the front matter, or why it cannot be used.
fn load_profile(id: &str, options: &Options) -> Result<Profile, (u16, String)> {
    let bytes =
        (options.profiles)(id).ok_or_else(|| (2001, format!("The profile `{id}` is not known")))?;
    Profile::parse(id, &bytes).map_err(|why| (2002, format!("The profile `{id}` is wrong: {why}")))
}

/// Checks a document in the four stages of section 2.
pub fn check(input: &[u8], options: &Options) -> Report {
    run(input, options).0
}

/// The report, and the model also when there are errors.
fn run(input: &[u8], options: &Options) -> (Report, Model) {
    let mut sink = Sink::default();
    let Some(Read {
        mut document,
        source,
        close,
    }) = read(input, &mut sink)
    else {
        let report = Report {
            diagnostics: sink.finish(),
            ..Report::default()
        };
        return (report, Model::default());
    };
    let syntax_error = sink.has_error_below(1500);

    let named = document.front_value("profile").map(String::from);
    let well_named = named.as_deref().filter(|id| {
        id.split_once('@').is_some_and(|(name, version)| {
            value::is_slug(name)
                && version
                    .split_once('.')
                    .is_some_and(|(a, b)| value::is_int(a) && value::is_int(b))
        })
    });
    let (profile, profile_fault) = match well_named.map(|id| load_profile(id, options)) {
        Some(Ok(profile)) => (Some(profile), None),
        Some(Err(fault)) => (None, Some(fault)),
        None => (None, None),
    };

    let own_enums = check::document_enums(&document.blocks);
    let enums = check::Enums::new(
        own_enums,
        profile.as_ref(),
        named.is_some() && profile.is_none(),
    );
    let mut front = front::Front {
        fields: std::mem::take(&mut document.front),
        body: 0,
        close,
    };
    check::front(&mut front, &enums, &mut sink);
    let facts = check::values(&mut document, &enums, &mut sink);
    check::private_keys(&source.lines, &mut sink);

    // Stage 4. Some rules of values and tables are found on the way.
    let mut later = Sink::default();
    let sections = section::read(&document.blocks, &mut later);
    check::profile_enums(&sections, &enums, &mut later);
    let mut patterns = pattern::Matcher::default();
    let model = model::read(&sections, &enums, &mut patterns, &mut later);
    let data = data::read(&sections, &model, &enums, &mut patterns, &mut later);
    if syntax_error {
        later
            .list
            .retain(|d| (1500..1700).contains(&d.code) && d.code != 1504);
        sink.list.append(&mut later.list);
    } else {
        sink.list.append(&mut later.list);
        match fmt::write(&front.fields, &document.blocks) {
            Ok(formatted) => {
                if let Some(at) = difference(&source, &formatted) {
                    sink.add(1201, at, "This differs from the standard form");
                }
            }
            Err(_) => sink.list.push(too_big()),
        }
        check::names(&facts, &document.blocks, options.attachments, &mut sink);
        if let Some(profile) = &profile {
            profile::check(profile, &front, &document.blocks, &facts, &mut sink);
        }
        if let (Some((code, why)), Some(field)) = (profile_fault, front.field("profile")) {
            let column = field.span.end.column - field.raw.chars().count();
            sink.add(code, pos(field.span.start.line, column), why);
        }
        if let Some(old) = options.baseline {
            let (older, old_model) = run(
                old,
                &Options {
                    baseline: None,
                    ..*options
                },
            );
            // Only the model is compared, so a file that is gone does not matter.
            let fault = older
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error && d.code != 1704);
            match fault {
                None => baseline::check(&old_model, &model, &mut sink),
                Some(d) => sink.add(
                    1907,
                    model::WHOLE,
                    format!(
                        "The older version has errors. First, line {}: {} {}",
                        d.pos.line,
                        d.code_name(),
                        d.message.trim_end_matches('.')
                    ),
                ),
            }
        }
    }
    drop(sections);
    document.front = front.fields;

    let diagnostics = sink.finish();
    let clean = !diagnostics.iter().any(|d| d.severity == Severity::Error);
    let report = Report {
        diagnostics,
        document: Some(document),
        data: clean.then_some(data),
        model: clean.then(|| model.clone()),
        profile,
    };
    (report, model)
}
