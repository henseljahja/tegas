//! The operations. Each one reads what it needs, then calls the engine.

use std::collections::BTreeMap;

use tegas_core::diag::{self, Diagnostic, Severity};
use tegas_core::json::Json;
use tegas_core::value::{self, TypeName};
use tegas_core::{Options, Report};
use tegas_data::Loss;
use tegas_office::{EmbeddedSource, ImportOptions};
use tegas_seal::{KeyList, RootUse, Roots, TrustedList, VerifyOptions};
use tegas_theme::Theme;

use crate::engine::{self, Engine};
use crate::request::{decode_list, encode, member, Request};

/// The last words of a clean check (SPEC 17), as the command says them.
const NOTE: &str = "0 format errors. Facts, names and legal terms were not checked.";

/// All attached files that the document names, together, as in the command.
const MAX_ATTACHMENTS: usize = 104_857_600;

type Files = BTreeMap<String, Vec<u8>>;

pub fn run(text: &str) -> Result<Json, String> {
    let request = Request::parse(text)?;
    match request.need_text("op")? {
        "check" => check(&request),
        "fmt" => fmt(&request),
        "tree" => tree(&request),
        "export" => export(&request),
        "import" => import(&request),
        "verify" => verify(&request),
        _ => Err("`op` must be check, fmt, tree, export, import or verify".into()),
    }
}

fn answer<const N: usize>(code: usize, members: [(&str, Json); N]) -> Json {
    let mut all = vec![("exit-code".to_string(), Json::num(code))];
    all.extend(members.map(|(k, v)| (k.to_string(), v)));
    Json::Object(all)
}

fn profile(own: &Files, id: &str) -> Option<Vec<u8>> {
    own.get(id)
        .cloned()
        .or_else(|| tegas_core::builtin_profile(id))
}

fn theme(own: &Files, id: &str) -> Option<Vec<u8>> {
    own.get(id)
        .cloned()
        .or_else(|| tegas_office::builtin_themes(id))
}

/// Checks a document as the command does: only the files that it names are
/// attached, and those whose names differ from them only by case, which makes
/// both count as missing (SPEC 9). Of `files` only those are kept.
fn load(source: &[u8], mut files: Files, own: &Files, baseline: Option<&[u8]>) -> (Report, Files) {
    let profiles = |id: &str| profile(own, id);
    let mut options = Options {
        profiles: &profiles,
        attachments: &[],
        baseline,
    };
    let first = tegas_core::check(source, &options);
    let named = first
        .document
        .as_ref()
        .map(|d| d.referenced_files())
        .unwrap_or_default();
    files.retain(|name, _| named.iter().any(|n| n.eq_ignore_ascii_case(name)));
    if named.is_empty() {
        return (first, files);
    }
    let found: Vec<String> = files.keys().cloned().collect();
    options.attachments = &found;
    (tegas_core::check(source, &options), files)
}

fn count(list: &[Diagnostic], severity: Severity) -> usize {
    list.iter().filter(|d| d.severity == severity).count()
}

/// The answer of `check` with `against`. Both lists are always there.
fn against_answer(code: usize, schema: &[Diagnostic], data: &[Diagnostic]) -> Json {
    answer(
        code,
        [
            ("diagnostics", diag::to_json(data)),
            ("schema-diagnostics", diag::to_json(schema)),
        ],
    )
}

fn check(request: &Request) -> Result<Json, String> {
    let source = request.need_bytes("document")?;
    let files = request.files("attachments")?;
    let own = request.files("profiles")?;
    let baseline = request.bytes("baseline")?;
    if let Some(record) = request.text("against")? {
        let name = request.need_text("name")?;
        let data = request.need_bytes("data")?;
        request.done()?;
        let (report, _) = load(&source, files, &own, baseline.as_deref());
        if report.has_errors() {
            return Ok(against_answer(1, &report.diagnostics, &[]));
        }
        let format = tegas_data::Format::from_name(name)
            .ok_or("`name` must end in .json, .yaml, .yml or .toml")?;
        let list =
            tegas_data::check_file(&report, record, &data, format).map_err(|e| e.to_string())?;
        let code = usize::from(!list.is_empty());
        return Ok(against_answer(code, &[], &list));
    }
    request.done()?;
    let (report, _) = load(&source, files, &own, baseline.as_deref());
    let used = report.profile.as_ref().map_or(Json::Null, |p| {
        Json::Object(vec![
            (
                "name".into(),
                Json::str(format!("{}@{}", p.name, p.version)),
            ),
            ("released".into(), Json::Bool(p.released)),
        ])
    });
    let wrong = report.has_errors();
    Ok(answer(
        usize::from(wrong),
        [
            (
                "errors",
                Json::num(count(&report.diagnostics, Severity::Error)),
            ),
            (
                "warnings",
                Json::num(count(&report.diagnostics, Severity::Warning)),
            ),
            ("profile", used),
            ("diagnostics", diag::to_json(&report.diagnostics)),
            ("note", if wrong { Json::Null } else { Json::str(NOTE) }),
        ],
    ))
}

fn fmt(request: &Request) -> Result<Json, String> {
    let source = request.need_bytes("document")?;
    request.done()?;
    let (code, text, refused) = match tegas_core::format(&source) {
        Ok(text) => (0, Some(text), Vec::new()),
        Err(list) => (1, None, list),
    };
    let changed = text.as_ref().is_some_and(|t| t.as_bytes() != source);
    Ok(answer(
        code,
        [
            ("changed", Json::Bool(changed)),
            ("refused", Json::Bool(text.is_none())),
            ("diagnostics", diag::to_json(&refused)),
            ("text", text.map_or(Json::Null, Json::String)),
        ],
    ))
}

fn tree(request: &Request) -> Result<Json, String> {
    let source = request.need_bytes("document")?;
    let positions = request.flag("positions", true)?;
    let own = request.files("profiles")?;
    request.done()?;
    let profiles = |id: &str| profile(&own, id);
    let report = tegas_core::check(
        &source,
        &Options {
            profiles: &profiles,
            ..Options::default()
        },
    );
    let broken = count(&tegas_core::parse(&source).diagnostics, Severity::Error) > 0;
    let tree = report.document.as_ref().map(|d| d.to_json(positions));
    let (code, list) = match &tree {
        Some(_) => (usize::from(broken), Vec::new()),
        None => (1, report.diagnostics),
    };
    Ok(answer(
        code,
        [
            ("tree", tree.unwrap_or(Json::Null)),
            ("diagnostics", diag::to_json(&list)),
        ],
    ))
}

fn export(request: &Request) -> Result<Json, String> {
    let source = request.need_bytes("document")?;
    let to = request.need_text("to")?;
    let files = request.files("attachments")?;
    let own_profiles = request.files("profiles")?;
    let own_themes = request.files("themes")?;
    let baseline = request.bytes("baseline")?;
    let sections = request.texts("section")?;
    let record = request.text("record")?;
    let allow = request.texts("allow")?;
    let mut tables_only = request.flag("tables-only", false)?;
    let embed_source = request.flag("embed-source", false)?;
    request.done()?;

    let mut losses = Vec::new();
    let mut long_numbers = false;
    for name in allow {
        match name {
            "long-numbers" => long_numbers = true,
            "tables-only" => tables_only = true,
            _ => losses.push(
                Loss::from_name(name).ok_or_else(|| format!("`{name}` is not a loss to allow"))?,
            ),
        }
    }
    let target = match to {
        "html" | "pdf" | "docx" | "xlsx" | "md" | "latex" => None,
        "k8s" => Some(tegas_data::Target::Kubernetes),
        _ => Some(
            tegas_data::Target::from_name(to).ok_or_else(|| format!("`{to}` is not a target"))?,
        ),
    };
    let (report, files) = load(&source, files, &own_profiles, baseline.as_deref());
    if files.values().map(Vec::len).sum::<usize>() > MAX_ATTACHMENTS {
        return Err("the attached files are too large".into());
    }
    if report.has_errors() {
        return Ok(answer(
            1,
            [
                ("output", Json::Null),
                ("diagnostics", diag::to_json(&report.diagnostics)),
            ],
        ));
    }
    let look = || {
        let id = report
            .document
            .as_ref()
            .and_then(|d| d.front_value("theme"))
            .unwrap_or(tegas_theme::DEFAULT_THEME);
        let bytes =
            theme(&own_themes, id).ok_or_else(|| format!("the theme `{id}` was not found"))?;
        Theme::parse(id, &bytes).map_err(|e| e.to_string())
    };
    // The pictures of a LaTeX file, which must be beside it.
    let mut beside = Vec::new();
    let mut warnings = Vec::new();
    let made: Vec<u8> = match (target, to) {
        (Some(target), _) => {
            let request = tegas_data::Request {
                target,
                sections: &sections,
                record,
                allow: &losses,
            };
            tegas_data::export(&report, &request)
                .map_err(|e| e.to_string())?
                .into_bytes()
        }
        (None, "md") => tegas_render::render_markdown(&report, &look()?)
            .map_err(|e| e.to_string())?
            .into_bytes(),
        (None, "latex") => {
            let latex =
                tegas_render::render_latex(&report, &look()?, &files).map_err(|e| e.to_string())?;
            beside = latex.files;
            warnings = latex.warnings;
            latex.tex.into_bytes()
        }
        (None, "html") => tegas_render::render_html(&report, &look()?, &files)
            .map_err(|e| e.to_string())?
            .into_bytes(),
        (None, "pdf") => tegas_render::render_pdf(
            &report,
            &look()?,
            &files,
            &engine::stamp(engine::hex(&source)),
        )
        .map_err(|e| e.to_string())?,
        (None, _) => {
            let profiles = |id: &str| profile(&own_profiles, id);
            let themes = |id: &str| theme(&own_themes, id);
            let files: Vec<(String, Vec<u8>)> = files.into_iter().collect();
            let options = tegas_office::ExportOptions {
                profiles: &profiles,
                themes: &themes,
                files: &files,
                embed_source,
                allow_long_numbers: long_numbers,
                tables_only,
            };
            if to == "docx" {
                tegas_office::export_docx(&source, &options)
            } else {
                tegas_office::export_xlsx(&source, &options)
            }
            .map_err(|e| e.to_string())?
        }
    };
    Ok(answer(
        0,
        [
            ("output", Json::String(encode(&made))),
            ("diagnostics", Json::Array(Vec::new())),
            ("files", named_files(beside)),
            ("warnings", strings(&warnings)),
        ],
    ))
}

fn named_files(files: Vec<(String, Vec<u8>)>) -> Json {
    Json::Array(
        files
            .into_iter()
            .map(|(name, bytes)| {
                Json::Object(vec![
                    ("name".into(), Json::str(name)),
                    ("data".into(), Json::String(encode(&bytes))),
                ])
            })
            .collect(),
    )
}

fn strings(list: &[String]) -> Json {
    Json::Array(list.iter().map(Json::str).collect())
}

fn office_guess(guess: tegas_office::Guess) -> Json {
    Json::Object(vec![
        ("table".into(), Json::num(guess.table)),
        ("column".into(), Json::str(guess.column)),
        ("type".into(), Json::str(guess.ty)),
        ("confidence".into(), Json::num(guess.confidence.into())),
        ("applied".into(), Json::Bool(guess.applied)),
        ("note".into(), Json::str(guess.note)),
    ])
}

fn import(request: &Request) -> Result<Json, String> {
    let bytes = request.need_bytes("file")?;
    let name = request.need_text("name")?.to_ascii_lowercase();
    let title = request.text("title")?;
    let use_source = request.flag("use-source", false)?;
    let own = request.files("themes")?;
    request.done()?;
    if bytes.len() > MAX_ATTACHMENTS {
        return Err("the file is too large".into());
    }
    let mut guesses = Vec::new();
    let mut dropped = Vec::new();
    let mut notes = Vec::new();
    let mut files = Vec::new();
    let mut source = "none";
    let draft = if name.ends_with(".docx") || name.ends_with(".xlsx") {
        let themes = |id: &str| theme(&own, id);
        let options = ImportOptions { themes: &themes };
        let import = if name.ends_with(".docx") {
            tegas_office::import_docx(&bytes, &options)
        } else {
            tegas_office::import_xlsx(&bytes, &options)
        }
        .map_err(|e| e.to_string())?;
        for guess in import.report.guesses {
            guesses.push(office_guess(guess));
        }
        dropped = import.report.dropped;
        files = import.files;
        // A caller may write these, so the names are held to the same rule as
        // in the command.
        if let Some((name, _)) = files
            .iter()
            .find(|f| value::check(TypeName::Evidence, &f.0, None).is_none())
        {
            return Err(format!(
                "the file holds a picture with the name {name}, which cannot be used"
            ));
        }
        let mut embedded = None;
        match import.source {
            EmbeddedSource::None => {}
            EmbeddedSource::Match {
                source: bytes,
                not_compared,
            } => {
                source = "match";
                notes = not_compared;
                embedded = Some(bytes);
            }
            EmbeddedSource::Differs { differences } => {
                source = "differs";
                notes = differences;
            }
            EmbeddedSource::Unreadable { reason } => {
                source = "unreadable";
                notes = vec![reason];
            }
        }
        match (use_source, embedded) {
            (false, _) => import.tegas.into_bytes(),
            (true, Some(bytes)) => bytes,
            (true, None) => return Err("there is no source to use".into()),
        }
    } else if name.ends_with(".md") {
        if use_source {
            return Err("`use-source` is only for Word and Excel files".into());
        }
        let import = tegas_office::import_md(&bytes).map_err(|e| e.to_string())?;
        dropped = import.report.dropped;
        for guess in import.report.guesses {
            guesses.push(office_guess(guess));
        }
        import.tegas.into_bytes()
    } else {
        let format = tegas_data::Format::from_name(&name)
            .ok_or("`name` must end in .docx, .xlsx, .md, .yaml, .yml, .json or .toml")?;
        if use_source {
            return Err("`use-source` is only for Word and Excel files".into());
        }
        // The name of the file as given, without its folder and ending.
        let title = match title {
            Some(title) => title.to_string(),
            None => std::path::Path::new(request.need_text("name")?)
                .file_stem()
                .map_or_else(|| "Import".into(), |s| s.to_string_lossy().into_owned()),
        };
        let import = tegas_data::import(&bytes, format, &title).map_err(|e| e.to_string())?;
        for guess in import.guesses {
            guesses.push(Json::Object(vec![
                ("line".into(), Json::num(guess.line)),
                ("column".into(), Json::num(guess.column)),
                ("key".into(), Json::str(guess.key)),
                ("note".into(), Json::str(guess.message)),
            ]));
        }
        import.document.into_bytes()
    };
    Ok(answer(
        0,
        [
            ("draft", Json::String(encode(&draft))),
            ("guesses", Json::Array(guesses)),
            ("dropped", strings(&dropped)),
            ("source", Json::str(source)),
            ("notes", strings(&notes)),
            ("files", named_files(files)),
        ],
    ))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

fn verify(request: &Request) -> Result<Json, String> {
    let sealed = request.need_bytes("sealed")?;
    let final_pdf = request.bytes("final-pdf")?;
    let trusted = request.bytes("trusted")?;
    let keys = request.bytes("keys")?;
    let expect_author = request.text("expect-author")?;
    let require_profile = request.text("require-profile")?;
    let time = request.integer("now")?.unwrap_or_else(now);
    let mut others = Vec::new();
    for item in request.list("newer")? {
        if let Json::Object(members) = item {
            if let Some(other) = members.iter().find(|m| m.0 != "name" && m.0 != "data") {
                return Err(format!("`{}` is not a member of `newer`", other.0));
            }
        }
        let name = item
            .get("name")
            .and_then(Json::as_str)
            .ok_or("each of `newer` needs a `name`")?;
        others.push((name, member(item, "data")?));
    }
    let mut roots = Roots::default();
    let given = request.object("roots");
    for (usage, name) in [
        (RootUse::Timestamp, "timestamp"),
        (RootUse::EMeterai, "e-meterai"),
        (RootUse::Certified, "certified"),
    ] {
        for der in decode_list(given.and_then(|g| g.get(name)), name)? {
            roots.add(usage, name, &der).map_err(|p| p.to_string())?;
        }
    }
    request.done()?;
    if let Some(Json::Object(members)) = given {
        let known = ["timestamp", "e-meterai", "certified"];
        if let Some(other) = members.iter().find(|m| !known.contains(&m.0.as_str())) {
            return Err(format!("`{}` is not a kind of root", other.0));
        }
    } else if given.is_some() {
        return Err("`roots` must be an object".into());
    }
    let trusted = match trusted {
        Some(bytes) => TrustedList::parse(&bytes).map_err(|p| p.to_string())?,
        None => TrustedList::built_in(),
    };
    let keys = match keys {
        Some(bytes) => KeyList::parse(&bytes).map_err(|p| p.to_string())?,
        None => KeyList::default(),
    };
    let others: Vec<(&str, &[u8])> = others.iter().map(|o| (o.0, o.1.as_slice())).collect();
    let engine = Engine;
    let report = tegas_seal::verify(
        &sealed,
        &VerifyOptions {
            renderer: Some(&engine),
            roots: &roots,
            final_pdf: final_pdf.as_deref(),
            others: &others,
            expect_author,
            require_profile,
            ..VerifyOptions::new(&trusted, &keys, time)
        },
    );
    Ok(report.to_json())
}
