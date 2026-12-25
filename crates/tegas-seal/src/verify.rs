//! `verify`: section 12 of `spec/SEAL.md`.

use crate::bytes::same_email;
use crate::cms::{self, Trust};
use crate::container::{Container, DOCUMENT, PDF};
use crate::engine::{engine_age, EngineAge, Renderer};
use crate::error::{shown, Code, Outcome, Problem};
use crate::form::{object, opt, texts};
use crate::keys::KeyList;
use crate::overview::{file_name, Counted, Overview, State};
use crate::pdf::{self, PdfSignature, PdfSignatureKind, Roots};
use crate::sign::{self, FinalizePlan};
use crate::signature::{Decision, Role};
use crate::statement::{Person, VERSION};
use crate::time;
use crate::token::Login;
use crate::trust::TrustedList;
use tegas_core::diag::Severity;
use tegas_core::json::Json;
use tegas_core::profile::Profile;
use tegas_theme::Theme;

/// The profiles that allow a certified (PSrE) signature on the final PDF.
const CERTIFIED_PROFILES: &[&str] = &["contract@1.0"];
const NOTE: &str = "Facts and legal terms were not checked.";

static NO_ROOTS: Roots = Roots::NONE;

/// What the person who verifies supplies. Nothing of it comes from the file.
#[derive(Clone, Copy)]
pub struct VerifyOptions<'a> {
    pub trusted: &'a TrustedList,
    pub keys: &'a KeyList,
    /// The present time in Unix seconds. Tokens are judged at their own time.
    pub now: i64,
    /// Without an engine the PDF is "not checked".
    pub renderer: Option<&'a dyn Renderer>,
    pub roots: &'a Roots,
    pub final_pdf: Option<&'a [u8]>,
    /// Other sealed files that may be newer versions, with a name for each.
    pub others: &'a [(&'a str, &'a [u8])],
    pub expect_author: Option<&'a str>,
    pub require_profile: Option<&'a str>,
}

impl<'a> VerifyOptions<'a> {
    pub fn new(trusted: &'a TrustedList, keys: &'a KeyList, now: i64) -> VerifyOptions<'a> {
        VerifyOptions {
            trusted,
            keys,
            now,
            renderer: None,
            roots: &NO_ROOTS,
            final_pdf: None,
            others: &[],
            expect_author: None,
            require_profile: None,
        }
    }
}

/// The answer about one person. Only signatures with a confirmed login count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonReport {
    pub person: Person,
    pub state: State,
    pub reason: Option<String>,
    /// The time in the login token.
    pub time: Option<i64>,
    /// `None` if there is no signature. An error if there are only unconfirmed
    /// ones that claim to be from this person. Then the state is `Missing`.
    pub login: Option<Result<Login, Problem>>,
    /// Whether the time stamp leads to a supplied root, and its time.
    pub timestamp: Option<(bool, i64)>,
}

/// A signature whose login is not confirmed. Anyone can make one, so it says
/// nothing about the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnconfirmedReport {
    pub file: String,
    pub role: Role,
    /// Who it claims to be from.
    pub person: Person,
    /// `sign` or `reject`.
    pub decision: &'static str,
    /// Why the login is not confirmed.
    pub code: Code,
}

/// The answers of `verify`. Each field stands for itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub problems: Vec<Problem>,
    pub complete: bool,
    pub content_unchanged: bool,
    /// `yes`, `no` or `not-checked`.
    pub pdf_matches_source: &'static str,
    /// `matches`, `does-not-match`, `not-confirmed`, `not-checked` or `none-supplied`.
    pub final_pdf: &'static str,
    /// `None` if the container is broken.
    pub sealed: Option<SealedReport>,
    pub pdf_signatures: Vec<PdfSignature>,
    /// Whether the final PDF was searched for PDF signatures.
    pub pdf_signatures_checked: bool,
    /// `none-supplied`, `supplied` or `not-confirmed`.
    pub newer_version: &'static str,
    /// Why a supplied file could not be read or linked.
    pub newer_notes: Vec<String>,
}

/// What is known when the container can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedReport {
    pub statement: String,
    pub title: String,
    pub document_version: u64,
    pub previous: Option<String>,
    pub engine: String,
    /// The name, the state and what the rules say.
    pub profile: (String, &'static str, &'static str),
    pub theme: (String, &'static str),
    pub author: PersonReport,
    pub signers: Vec<PersonReport>,
    pub unconfirmed: Vec<UnconfirmedReport>,
    pub unused_attachments: Vec<String>,
}

/// The front matter that the statement repeats.
pub(crate) struct Front {
    pub title: String,
    pub profile: String,
    pub theme: String,
}

pub(crate) fn front(source: &[u8]) -> Front {
    let document = tegas_core::parse(source).document;
    let value = |key: &str| {
        document
            .as_ref()
            .and_then(|d| d.front_value(key))
            .map(String::from)
    };
    Front {
        title: value("title").unwrap_or_default(),
        profile: value("profile").unwrap_or_default(),
        theme: value("theme").unwrap_or_else(|| tegas_theme::DEFAULT_THEME.into()),
    }
}

/// How a name and version relates to the released ones.
#[derive(Clone, Copy, PartialEq)]
enum Release {
    Known,
    Newer,
    MadeUp,
    Custom,
}

fn release(id: &str, released: &[(&str, &[u8])]) -> Release {
    let split = |id: &str| -> Option<(String, [u64; 2])> {
        let (name, version) = id.split_once('@')?;
        let (a, b) = version.split_once('.')?;
        // A number too large for the machine is still a later one.
        let number = |n: &str| n.parse().unwrap_or(u64::MAX);
        Some((name.into(), [number(a), number(b)]))
    };
    let Some((name, version)) = split(id) else {
        return Release::MadeUp;
    };
    if released.iter().any(|r| r.0 == id) {
        return Release::Known;
    }
    let highest = released
        .iter()
        .filter_map(|r| split(r.0))
        .filter(|r| r.0 == name)
        .map(|r| r.1)
        .max();
    match highest {
        None => Release::Custom,
        Some(highest) if version > highest => Release::Newer,
        Some(_) => Release::MadeUp,
    }
}

/// What the document, the profile and the theme say.
pub(crate) struct DocumentReport {
    pub problems: Vec<Problem>,
    profile: &'static str,
    rules: &'static str,
    theme: &'static str,
    unused: Vec<String>,
    /// Whether the engine may be asked for a PDF.
    renderable: bool,
}

/// Steps 2 and 3 of section 12.1.
pub(crate) fn check_document(container: &Container) -> DocumentReport {
    let mut problems = Vec::new();
    let (profile_id, profile_bytes) = &container.profile;
    let (theme_id, theme_bytes) = &container.theme;

    let parsed = Profile::parse(profile_id, profile_bytes);
    let profile_file = format!("profile/{profile_id}.json");
    let made_up = "it uses the name of a released one, but this version was never released";
    let profile = match (release(profile_id, tegas_core::BUILTIN_PROFILES), &parsed) {
        (Release::Newer, _) => {
            problems.push(
                Problem::new(
                    Code::S3003,
                    format!("The profile {profile_id} is newer than this program. Update Tegas to check it"),
                )
                .at(&profile_file),
            );
            "unknown"
        }
        (Release::Known, Ok(_)) => "released",
        (Release::Custom, Ok(_)) => "custom",
        (kind, parsed) => {
            let why = match parsed {
                Err(why) if kind != Release::MadeUp => why,
                _ => made_up,
            };
            problems.push(
                Problem::new(Code::S3002, format!("The profile cannot be trusted: {why}"))
                    .at(&profile_file),
            );
            "wrong"
        }
    };

    let theme_file = format!("theme/{theme_id}.json");
    let parsed_theme = Theme::parse(theme_id, theme_bytes);
    let theme_fits = parsed_theme.is_ok();
    // A higher theme format is newer, whatever the name is.
    let age = if tegas_theme::newer_format(theme_bytes) {
        Release::Newer
    } else {
        release(theme_id, tegas_theme::BUILTIN_THEMES)
    };
    let theme = match (age, parsed_theme) {
        (Release::Newer, _) => {
            problems.push(
                Problem::new(
                    Code::S3005,
                    format!(
                        "The theme {theme_id} is newer than this program. Update Tegas to check it"
                    ),
                )
                .at(&theme_file),
            );
            "unknown"
        }
        (Release::Known, Ok(_)) => "released",
        (Release::Custom, Ok(_)) => "custom",
        (kind, parsed) => {
            let why = match parsed {
                Err(why) if kind != Release::MadeUp => why.to_string(),
                _ => made_up.to_string(),
            };
            problems.push(
                Problem::new(Code::S3004, format!("The theme cannot be trusted: {why}"))
                    .at(&theme_file),
            );
            "wrong"
        }
    };

    let names: Vec<String> = container.attachments.keys().cloned().collect();
    let mut rules = "not-checked";
    let mut unused = Vec::new();
    if parsed.is_ok() {
        let stored = |id: &str| (id == profile_id).then(|| profile_bytes.clone());
        let report = tegas_core::check(
            &container.source,
            &tegas_core::Options {
                profiles: &stored,
                attachments: &names,
                baseline: None,
            },
        );
        let faults: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error || (1002..=1201).contains(&d.code))
            .collect();
        rules = if faults.is_empty() { "pass" } else { "fail" };
        if let Some(first) = faults.first() {
            let hint = if faults.iter().all(|d| d.severity != Severity::Error) {
                ". Run `tegas fmt` first"
            } else {
                ""
            };
            problems.push(
                Problem::new(
                    Code::S3001,
                    format!(
                        "The document has {} problem(s). First, {}:{}: {} {}{hint}",
                        faults.len(),
                        first.pos.line,
                        first.pos.column,
                        first.code_name(),
                        first.message.trim_end_matches('.')
                    ),
                )
                .at(DOCUMENT),
            );
        }
        if let Some(document) = &report.document {
            let used = document.referenced_files();
            unused = names.into_iter().filter(|n| !used.contains(n)).collect();
        }
    }
    let front = front(&container.source);
    let statement = &container.statement;
    if front.title != statement.title
        || front.profile != statement.profile
        || front.theme != statement.theme
    {
        problems.push(
            Problem::new(
                Code::S2005,
                "The title, profile or theme in the statement is not the one in the document",
            )
            .at(DOCUMENT),
        );
    }
    DocumentReport {
        renderable: rules == "pass" && theme_fits,
        problems,
        profile,
        rules,
        theme,
        unused,
    }
}

fn engine_problem(version: &str, age: EngineAge, code: Code, own: &str) -> Problem {
    match age {
        EngineAge::NeverReleased => Problem::new(
            Code::S3008,
            format!("The engine version {version} was never released"),
        ),
        EngineAge::NoEngine => Problem::new(
            code,
            "The PDF was not made again, because there is no PDF engine here",
        ),
        EngineAge::Newer => Problem::new(
            code,
            format!("The PDF was made by engine {version} and this one is {own}. Update Tegas to check it"),
        ),
        _ => Problem::new(
            code,
            format!("The PDF was made by engine {version} and this one is {own}. Build Tegas from the git tag engine-{version} to check it"),
        ),
    }
}

/// Step 4 of section 12.1.
fn check_pdf(
    container: &Container,
    renderable: bool,
    renderer: Option<&dyn Renderer>,
) -> (&'static str, Option<Problem>) {
    let version = &container.statement.engine;
    match (engine_age(version, renderer), renderer) {
        (EngineAge::Same, Some(engine)) => {
            if !renderable {
                // The reason is already in the list of problems, except for a
                // profile or theme that this program cannot read.
                return (
                    "not-checked",
                    Some(
                        Problem::new(
                            Code::S3007,
                            "The PDF was not made again, because the document, profile or theme cannot be used",
                        )
                        .at(PDF),
                    ),
                );
            }
            match sign::render(container, engine) {
                Ok(pdf) if pdf == container.pdf => ("yes", None),
                Ok(_) => (
                    "no",
                    Some(
                        Problem::new(
                            Code::S3006,
                            "The PDF was not made from this source. Do not sign it",
                        )
                        .at(PDF),
                    ),
                ),
                // Nothing was compared.
                Err(problem) => ("not-checked", Some(problem.at(PDF))),
            }
        }
        (age, renderer) => {
            let own = renderer.map_or("", |r| r.version());
            let answer = if age == EngineAge::NeverReleased {
                "no"
            } else {
                "not-checked"
            };
            (
                answer,
                Some(engine_problem(version, age, Code::S3007, own).at(PDF)),
            )
        }
    }
}

/// Whether a failure would stop `finalize` for everybody. The others depend on
/// what this person supplied, or are counted from the claims in the file.
fn stops_finalize(code: Code) -> bool {
    code.outcome() == Outcome::Failed
        && !(Code::S5003..=Code::S5016).contains(&code)
        && !matches!(
            code,
            Code::S3009
                | Code::S3010
                | Code::S3011
                | Code::S4010
                | Code::S4011
                | Code::S4012
                | Code::S4013
        )
}

struct FinalReport {
    answer: &'static str,
    searched: bool,
    signatures: Vec<PdfSignature>,
    problems: Vec<Problem>,
}

/// What the checks of the sealed file found, as far as the final PDF needs it.
struct Found {
    profile_released: bool,
    /// Whether `document.pdf` was made again from the source and is equal.
    pdf_compared: bool,
    could_finalize: bool,
    all_confirmed: bool,
}

/// Section 12.2.
fn check_final(
    container: &Container,
    sealed: &[u8],
    file: &[u8],
    found: Found,
    options: &VerifyOptions,
) -> FinalReport {
    let mut out = FinalReport {
        answer: "does-not-match",
        searched: false,
        signatures: Vec::new(),
        problems: Vec::new(),
    };
    let changed = "The final PDF was not made from this sealed file, or it was changed. Rely on the sealed file";
    if file.len() > pdf::MAX_FINAL {
        out.problems
            .push(Problem::new(Code::S1001, "The final PDF is too large"));
        return out;
    }
    let Some(added) = file.strip_prefix(&container.pdf[..]) else {
        out.problems.push(Problem::new(Code::S7002, changed));
        return out;
    };
    let Some((engine, attach, marker_len)) = pdf::read_marker(added) else {
        out.problems.push(Problem::new(
            Code::S7003,
            "This PDF has no mark of `tegas finalize` behind the sealed pages",
        ));
        return out;
    };
    if !found.could_finalize {
        out.problems.push(Problem::new(
            Code::S7002,
            "This sealed file could not have been finalized: it has a failure, or not everybody signed. Do not believe the signature page",
        ));
        return out;
    }
    let mut from = container.pdf.len() + marker_len;
    // Without the engine the end of the finalized part is not known, so the
    // attached sealed file is searched too.
    let mut attached = attach.then_some(sealed);
    match (engine_age(&engine, options.renderer), options.renderer) {
        // Making the page reads `document.pdf`. Only a PDF that was just made
        // again from the source is read: anyone can put another one in a file.
        (EngineAge::Same, Some(_)) if !found.pdf_compared => {
            out.answer = "not-checked";
            out.problems.push(Problem::new(
                Code::S7004,
                "The final PDF was not made again, because document.pdf was not compared with its source",
            ));
        }
        (EngineAge::Same, Some(renderer)) => {
            let made = FinalizePlan::of(container, sealed, &engine, attach)
                .and_then(|plan| plan.make(renderer));
            match made {
                Ok(made) if made == file => {
                    // The page names people whose logins are not confirmed.
                    out.answer = if found.all_confirmed {
                        "matches"
                    } else {
                        "not-confirmed"
                    };
                    out.searched = true;
                    return out;
                }
                Ok(made) if file.starts_with(&made) => {
                    from = made.len();
                    attached = None;
                    out.answer = "not-confirmed";
                    out.problems.push(Problem::new(
                        Code::S7005,
                        "Changed after finalizing, final PDF pages not confirmed, rely on the sealed file",
                    ));
                }
                Ok(_) => {
                    out.problems.push(Problem::new(Code::S7002, changed));
                    return out;
                }
                Err(problem) => {
                    // Nothing was compared.
                    out.answer = "not-checked";
                    out.problems.push(problem);
                    return out;
                }
            }
        }
        (age, renderer) => {
            let own = renderer.map_or("", |r| r.version());
            if age != EngineAge::NeverReleased {
                out.answer = "not-checked";
            }
            out.problems
                .push(engine_problem(&engine, age, Code::S7004, own));
        }
    }
    out.searched = true;
    out.signatures = pdf::find_signatures(file, from, attached, options.roots, options.now);
    if out.signatures.len() > pdf::MAX_PDF_SIGNATURES {
        out.signatures.truncate(pdf::MAX_PDF_SIGNATURES);
        out.problems.push(Problem::new(
            Code::S7006,
            "The final PDF holds too many PDF signatures",
        ));
    }
    let certified_allowed = found.profile_released
        && CERTIFIED_PROFILES.contains(&container.statement.profile.as_str());
    for signature in &out.signatures {
        let (what, allowed) = match signature.kind {
            PdfSignatureKind::EMeterai => ("a stamp that looks like e-Meterai", true),
            PdfSignatureKind::Certified => {
                ("a signature that looks certified (PSrE)", certified_allowed)
            }
            PdfSignatureKind::Other => ("a PDF signature from outside Tegas", false),
        };
        let by = signature.subject.as_deref().unwrap_or("unknown");
        if !allowed {
            out.problems.push(Problem::new(
                Code::S7006,
                format!("The final PDF holds {what}, by {by}. It is not allowed here"),
            ));
        } else if signature.trust == Trust::Broken {
            out.problems.push(Problem::new(
                Code::S7006,
                format!("The final PDF holds {what}, by {by}, but it is broken"),
            ));
        } else if signature.trust == Trust::NotConfirmed {
            out.problems.push(Problem::new(
                Code::S7007,
                format!("The final PDF holds {what}, by {by}. It could not be confirmed with the root certificates that you supplied"),
            ));
        }
    }
    out
}

fn stamp_confirmed(one: &Counted, roots: &Roots) -> bool {
    let file = &one.checked.file;
    file.timestamp.as_ref().is_some_and(|stamp| {
        cms::check_timestamp(stamp, &file.stamped_hash(), &roots.timestamp).is_ok_and(|r| r.1)
    })
}

fn person_report(
    overview: &Overview,
    roots: &Roots,
    signer: Option<usize>,
    person: &Person,
) -> PersonReport {
    let state = overview.state(signer);
    // If there are both, the rejection is the one to show.
    let show_sign = state == State::Signed;
    let one = overview
        .by(signer)
        .filter(|c| (c.checked.record.decision == Decision::Sign) == show_sign)
        .min_by_key(|c| (c.checked.token.time(), &c.name));
    PersonReport {
        person: person.clone(),
        state,
        reason: one.and_then(|c| match &c.checked.record.decision {
            Decision::Reject(reason) => Some(reason.clone()),
            Decision::Sign => None,
        }),
        time: one.and_then(|c| c.checked.token.time()),
        login: match one {
            Some(c) => c.login.clone().map(Ok),
            None => overview.claim(signer).map(|u| Err(u.problem.clone())),
        },
        timestamp: one.and_then(|c| c.checked.stamped.map(|t| (stamp_confirmed(c, roots), t))),
    }
}

/// Whether one of the other files is a newer version of this one, and notes
/// about files that could be one but could not be read or linked.
fn newer(container: &Container, options: &VerifyOptions) -> (&'static str, Vec<String>) {
    let own = container.statement_hash();
    let mut notes = Vec::new();
    let mut others = Vec::new();
    for (name, bytes) in options.others {
        let name = shown(name);
        match Container::open(bytes) {
            Ok(other) => others.push((name, other.statement_hash(), other)),
            Err(problem) => notes.push(format!(
                "{name} could not be read, so it may be a newer version. {problem}"
            )),
        }
    }
    // Everything that names this version, or names one that does.
    let mut linked = vec![own.clone()];
    let mut at = 0;
    while let Some(hash) = linked.get(at).cloned() {
        for (_, other_hash, other) in &others {
            if other.statement.previous.as_ref() == Some(&hash) && !linked.contains(other_hash) {
                linked.push(other_hash.clone());
            }
        }
        at += 1;
    }
    let mut supplied = false;
    let author = &container.statement.author;
    for (name, hash, other) in others.iter().filter(|o| o.1 != own) {
        let b = &other.statement.author;
        let same_author = same_email(&author.email, &b.email) && author.provider == b.provider;
        if linked.contains(hash) {
            let confirmed = same_author
                && other.check_hashes().is_empty()
                && Overview::confirmed(other, options).state(None) == State::Signed;
            supplied |= confirmed;
            if !confirmed {
                notes.push(format!(
                    "{name} names this version as an earlier one, but it is not confirmed that the same author signed it"
                ));
            }
        } else if same_author
            && other.statement.document_version > container.statement.document_version
        {
            notes.push(format!(
                "{name} is version {} of a document of the same author, but nothing links it to this one. Supply the versions between them too",
                other.statement.document_version
            ));
        }
    }
    let answer = if supplied {
        "supplied"
    } else if notes.is_empty() {
        "none-supplied"
    } else {
        "not-confirmed"
    };
    (answer, notes)
}

/// Checks a sealed file, and the final PDF if there is one.
pub fn verify(sealed: &[u8], options: &VerifyOptions) -> Report {
    let container = match Container::open(sealed) {
        Ok(container) => container,
        Err(problem) => {
            return Report {
                problems: vec![problem],
                complete: false,
                content_unchanged: false,
                pdf_matches_source: "not-checked",
                final_pdf: if options.final_pdf.is_some() {
                    "not-checked"
                } else {
                    "none-supplied"
                },
                sealed: None,
                pdf_signatures: Vec::new(),
                pdf_signatures_checked: false,
                // Nothing can be compared with a file that cannot be read.
                newer_version: if options.others.is_empty() {
                    "none-supplied"
                } else {
                    "not-confirmed"
                },
                newer_notes: Vec::new(),
            };
        }
    };
    let statement = &container.statement;
    let mut problems = container.check_hashes();
    let content_unchanged = problems.is_empty();
    let document = check_document(&container);
    problems.extend(document.problems);
    let (pdf_matches_source, pdf_problem) =
        check_pdf(&container, document.renderable, options.renderer);
    problems.extend(pdf_problem);

    let overview = Overview::of(&container);
    let all_claimed = overview.is_complete(&container);
    let overview = overview.confirm(&container, options);
    problems.extend(overview.broken.iter().cloned());
    problems.extend(overview.unconfirmed.iter().map(|u| u.problem.clone()));
    for one in &overview.good {
        if one.checked.stamped.is_some() && !stamp_confirmed(one, options.roots) {
            problems.push(
                Problem::new(
                    Code::S4009,
                    "The time stamp does not lead to a root certificate that you supplied",
                )
                .at(file_name(&one.name)),
            );
        }
    }
    let could_finalize = all_claimed && !problems.iter().any(|p| stops_finalize(p.code));
    problems.extend(overview.problems(&container));

    if let Some(email) = options.expect_author {
        if !same_email(email, &statement.author.email) {
            problems.push(Problem::new(
                Code::S3011,
                format!(
                    "The author is {}, not {}",
                    statement.author.email,
                    email.escape_default()
                ),
            ));
        }
    }
    if let Some(id) = options.require_profile {
        if id != statement.profile || !matches!(document.profile, "released" | "custom") {
            problems.push(Problem::new(
                Code::S3010,
                format!(
                    "The profile is {} ({}), not the released {}",
                    statement.profile,
                    document.profile,
                    id.escape_default()
                ),
            ));
        }
    }
    let final_report = options.final_pdf.map(|file| {
        check_final(
            &container,
            sealed,
            file,
            Found {
                profile_released: document.profile == "released",
                pdf_compared: pdf_matches_source == "yes",
                could_finalize,
                all_confirmed: overview.unconfirmed.is_empty(),
            },
            options,
        )
    });
    let (final_pdf, pdf_signatures, pdf_signatures_checked) = match final_report {
        None => ("none-supplied", Vec::new(), false),
        Some(report) => {
            problems.extend(report.problems);
            (report.answer, report.signatures, report.searched)
        }
    };
    let (newer_version, newer_notes) = newer(&container, options);
    let author = person_report(&overview, options.roots, None, &statement.author);
    let signers: Vec<PersonReport> = statement
        .signers
        .iter()
        .enumerate()
        .map(|(i, person)| person_report(&overview, options.roots, Some(i), person))
        .collect();
    Report {
        problems,
        complete: overview.is_complete(&container),
        content_unchanged,
        pdf_matches_source,
        final_pdf,
        newer_version,
        newer_notes,
        pdf_signatures,
        pdf_signatures_checked,
        sealed: Some(SealedReport {
            statement: container.statement_hash(),
            title: statement.title.clone(),
            document_version: statement.document_version,
            previous: statement.previous.clone(),
            engine: statement.engine.clone(),
            profile: (statement.profile.clone(), document.profile, document.rules),
            theme: (statement.theme.clone(), document.theme),
            author,
            signers,
            unconfirmed: overview
                .unconfirmed
                .iter()
                .map(|u| UnconfirmedReport {
                    file: file_name(&u.name),
                    role: u.checked.record.role,
                    person: u.checked.person(statement).clone(),
                    decision: u.checked.record.decision.name(),
                    code: u.problem.code,
                })
                .collect(),
            unused_attachments: document.unused,
        }),
    }
}

impl PersonReport {
    fn is_confirmed(&self) -> bool {
        matches!(self.login, Some(Ok(_)))
    }

    fn to_json(&self) -> Json {
        let Json::Object(mut members) = self.person.to_json() else {
            return Json::Null;
        };
        let (login, code, details) = match &self.login {
            None => (None, None, None),
            Some(Ok(login)) => (Some("confirmed"), None, Some(login)),
            Some(Err(problem)) => (Some("not-confirmed"), Some(problem.code.id()), None),
        };
        let stamp = self.timestamp.map_or(Json::Null, |(confirmed, time)| {
            let state = if confirmed {
                "confirmed"
            } else {
                "not-confirmed"
            };
            object([
                ("state", Json::str(state)),
                ("time", Json::str(time::to_text(time))),
            ])
        });
        for (name, value) in [
            ("state", Json::str(self.state.name())),
            ("reason", opt(self.reason.as_deref())),
            ("time", opt(self.time.map(time::to_text).as_deref())),
            ("login", opt(login)),
            ("login-code", opt(code)),
            (
                "registration",
                opt(details.map(|d| d.registration.as_str())),
            ),
            ("vouched-by", opt(details.map(|d| d.vouched_by.as_str()))),
            ("source", opt(details.map(|d| d.source.as_str()))),
            (
                "key-source",
                opt(details.map(|d| d.key_source.name()).as_deref()),
            ),
            ("timestamp", stamp),
        ] {
            members.push((name.to_string(), value));
        }
        Json::Object(members)
    }
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

impl Report {
    /// Section 12.5. Exit code 2 is for the program that could not run.
    pub fn exit_code(&self) -> u8 {
        let has = |outcome| self.problems.iter().any(|p| p.code.outcome() == outcome);
        if has(Outcome::Failed) {
            1
        } else if has(Outcome::NotChecked) {
            3
        } else {
            0
        }
    }

    fn people(&self) -> impl Iterator<Item = &PersonReport> {
        self.sealed
            .iter()
            .flat_map(|s| std::iter::once(&s.author).chain(&s.signers))
    }

    fn signers(&self) -> &[PersonReport] {
        self.sealed.as_ref().map_or(&[], |s| &s.signers)
    }

    /// The two numbers of "N of M signed".
    pub fn signed(&self) -> (usize, usize) {
        let signers = self.signers();
        let signed = signers.iter().filter(|s| s.state == State::Signed).count();
        (signed, signers.len())
    }

    /// People with a confirmed login, and people with any unbroken signature
    /// that claims to be from them.
    pub fn logins(&self) -> (usize, usize) {
        (
            self.people().filter(|p| p.is_confirmed()).count(),
            self.people().filter(|p| p.login.is_some()).count(),
        )
    }

    fn emails(&self, states: &[State]) -> Vec<&str> {
        self.signers()
            .iter()
            .filter(|s| states.contains(&s.state))
            .map(|s| s.person.email.as_str())
            .collect()
    }

    /// Whether the final PDF holds a certified (PSrE) signature: `no`,
    /// `confirmed`, `not-confirmed`, `not-checked` or `none-supplied`.
    pub fn certified(&self) -> &'static str {
        if self.final_pdf == "none-supplied" {
            return "none-supplied";
        }
        if !self.pdf_signatures_checked {
            return "not-checked";
        }
        let mut found = self
            .pdf_signatures
            .iter()
            .filter(|s| s.kind == PdfSignatureKind::Certified)
            .peekable();
        if found.peek().is_none() {
            "no"
        } else if found.all(|s| s.trust == Trust::Confirmed) {
            "confirmed"
        } else {
            "not-confirmed"
        }
    }

    /// The JSON of section 12.4.
    pub fn to_json(&self) -> Json {
        let s = self.sealed.as_ref();
        let text = |get: fn(&SealedReport) -> &str| s.map_or(Json::Null, |s| Json::str(get(s)));
        let (signed, required) = self.signed();
        let (confirmed, logins) = self.logins();
        let pdf_signatures = self
            .pdf_signatures
            .iter()
            .map(|p| {
                object([
                    ("kind", Json::str(p.kind.name())),
                    ("state", Json::str(p.trust.name())),
                    ("subject", opt(p.subject.as_deref())),
                    ("issuer", opt(p.issuer.as_deref())),
                    ("time", opt(p.time.map(time::to_text).as_deref())),
                    ("covers-whole-file", Json::Bool(p.covers_whole_file)),
                ])
            })
            .collect();
        let unconfirmed = s
            .iter()
            .flat_map(|s| &s.unconfirmed)
            .map(|u| {
                object([
                    ("file", Json::str(&u.file)),
                    ("role", Json::str(u.role.name())),
                    ("email", Json::str(&u.person.email)),
                    ("provider", Json::str(&u.person.provider)),
                    ("decision", Json::str(u.decision)),
                    ("login-code", Json::str(u.code.id())),
                ])
            })
            .collect();
        let problems = self
            .problems
            .iter()
            .map(|p| {
                object([
                    ("code", Json::str(p.code.id())),
                    ("name", Json::str(p.code.name())),
                    ("result", Json::str(p.code.outcome().name())),
                    ("file", opt(p.file.as_deref())),
                    ("message", Json::str(&p.message)),
                ])
            })
            .collect();
        object([
            ("verify-version", Json::str(VERSION)),
            ("status", Json::str("preview")),
            ("exit-code", Json::num(self.exit_code().into())),
            ("complete", Json::Bool(self.complete)),
            (
                "content-unchanged",
                Json::str(yes_no(self.content_unchanged)),
            ),
            ("pdf-matches-source", Json::str(self.pdf_matches_source)),
            ("final-pdf", Json::str(self.final_pdf)),
            ("statement", text(|s| &s.statement)),
            ("title", text(|s| &s.title)),
            (
                "document-version",
                s.map_or(Json::Null, |s| Json::Number(s.document_version.to_string())),
            ),
            ("previous", opt(s.and_then(|s| s.previous.as_deref()))),
            ("engine", text(|s| &s.engine)),
            (
                "profile",
                s.map_or(Json::Null, |s| {
                    object([
                        ("id", Json::str(&s.profile.0)),
                        ("state", Json::str(s.profile.1)),
                        ("rules", Json::str(s.profile.2)),
                    ])
                }),
            ),
            (
                "theme",
                s.map_or(Json::Null, |s| {
                    object([
                        ("id", Json::str(&s.theme.0)),
                        ("state", Json::str(s.theme.1)),
                    ])
                }),
            ),
            ("author", s.map_or(Json::Null, |s| s.author.to_json())),
            (
                "signers",
                Json::Array(self.signers().iter().map(PersonReport::to_json).collect()),
            ),
            ("signed", Json::num(signed)),
            ("required", Json::num(required)),
            ("missing", texts(&self.emails(&[State::Missing]))),
            (
                "rejected",
                texts(&self.emails(&[State::Rejected, State::Both])),
            ),
            ("unconfirmed", Json::Array(unconfirmed)),
            ("logins-confirmed", Json::num(confirmed)),
            ("logins", Json::num(logins)),
            ("certified", Json::str(self.certified())),
            ("pdf-signatures", Json::Array(pdf_signatures)),
            ("newer-version", Json::str(self.newer_version)),
            ("newer-version-notes", texts(&self.newer_notes)),
            (
                "unused-attachments",
                texts(s.map_or(&[][..], |s| &s.unused_attachments)),
            ),
            ("problems", Json::Array(problems)),
            ("note", Json::str(NOTE)),
        ])
    }

    /// The same answers for a person to read.
    pub fn to_text(&self) -> String {
        let mut lines: Vec<(String, String)> = Vec::new();
        let mut add = |label: &str, value: String| lines.push((format!("{label}:"), value));
        let words = |answer: &str| answer.replace('-', " ");
        let list = |emails: Vec<&str>, none: &str| {
            if emails.is_empty() {
                none.to_string()
            } else {
                emails.join(", ")
            }
        };
        add(
            "Status",
            "preview. Do not use these signatures for real sign-offs".into(),
        );
        add("Content unchanged", yes_no(self.content_unchanged).into());
        add("PDF matches source", words(self.pdf_matches_source));
        add(
            "Final PDF pages",
            match self.final_pdf {
                "matches" => "match the sealed file".into(),
                other => words(other),
            },
        );
        if let Some(s) = &self.sealed {
            let rules = match s.profile.2 {
                "not-checked" => "not checked",
                "pass" => "pass",
                _ => "fail",
            };
            add(
                "Profile",
                format!("{} ({}), rules {rules}", s.profile.0, s.profile.1),
            );
            add("Theme", format!("{} ({})", s.theme.0, s.theme.1));
            add(
                "Author",
                format!("{}, {}", s.author.person.email, s.author.line()),
            );
            let (signed, required) = self.signed();
            let missing = self.emails(&[State::Missing]);
            add(
                "Signed",
                if missing.is_empty() {
                    format!("{signed} of {required}")
                } else {
                    format!("{signed} of {required} (missing: {})", missing.join(", "))
                },
            );
            for signer in s.signers.iter().filter(|s| s.login.is_some()) {
                lines.push((format!("  {}", signer.person.email), signer.line()));
            }
            let mut add = |label: &str, value: String| lines.push((format!("{label}:"), value));
            add(
                "Rejected",
                list(
                    self.emails(&[State::Rejected, State::Both]),
                    "none in this copy",
                ),
            );
            if !s.unconfirmed.is_empty() {
                let claims = s
                    .unconfirmed
                    .iter()
                    .map(|u| format!("{} ({})", u.person.email, u.decision))
                    .collect::<Vec<_>>()
                    .join(", ");
                add(
                    "Not counted",
                    format!("unconfirmed signatures claiming to be from {claims}"),
                );
            }
            let (confirmed, logins) = self.logins();
            add("Logins confirmed", format!("{confirmed} of {logins}"));
            add(
                "Certified (PSrE)",
                match self.certified() {
                    "none-supplied" => "no final PDF supplied".into(),
                    other => words(other),
                },
            );
            add("Newer version", words(self.newer_version));
            if !s.unused_attachments.is_empty() {
                add("Not named in text", s.unused_attachments.join(", "));
            }
        }
        let width = lines.iter().map(|l| l.0.chars().count()).max().unwrap_or(0) + 1;
        let mut out = String::new();
        for (label, value) in lines {
            out.push_str(&format!("{:width$}{}\n", shown(&label), shown(&value)));
        }
        for note in &self.newer_notes {
            out.push_str(&format!("note: {}\n", shown(note)));
        }
        for problem in &self.problems {
            out.push_str(&format!("{}: {problem}\n", problem.code.outcome().name()));
        }
        out.push_str(NOTE);
        out.push('\n');
        out
    }
}

impl PersonReport {
    fn line(&self) -> String {
        let provider = &self.person.provider;
        let login = match &self.login {
            None => return "has not signed".into(),
            Some(Err(problem)) => {
                return format!(
                    "no confirmed signature. One claims to be from this person, login not confirmed ({}) at {provider}",
                    problem.code.id()
                )
            }
            Some(Ok(login)) => format!(
                "login confirmed by {provider} ({}; app {}, {}; {})",
                login.vouched_by,
                login.registration,
                login.source,
                login.key_source.shown()
            ),
        };
        let decision = match self.state {
            State::Signed | State::Missing => "",
            State::Rejected => "rejected, ",
            State::Both => "signed and rejected, ",
        };
        let time = self.time.map_or(String::new(), |t| {
            format!(", time in the login token {}", time::to_text(t))
        });
        let stamp = match self.timestamp {
            None => ", no time stamp".into(),
            Some((true, t)) => format!(", time stamp confirmed {}", time::to_text(t)),
            Some((false, _)) => ", time stamp not confirmed".into(),
        };
        let reason = self
            .reason
            .as_ref()
            .map_or(String::new(), |r| format!(", reason: {r}"));
        format!("{decision}{login}{time}{stamp}{reason}")
    }
}
