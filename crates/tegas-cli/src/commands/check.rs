use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use tegas_core::diag::{self, Severity};
use tegas_core::json::Json;
use tegas_core::{Options, Report};

use crate::context::{self, Format, Global, Outcome};

/// The last words of a clean check (SPEC 17).
const NOTE: &str = "0 format errors. Facts, names and legal terms were not checked.";

#[derive(clap::Args)]
pub struct Args {
    /// The documents, or `-` for standard input
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// The folder of the attached files [default: the folder of the document]
    #[arg(long, value_name = "DIR")]
    attachments: Option<PathBuf>,
    /// An older version, to find changes that break old programs
    #[arg(long, value_name = "FILE")]
    baseline: Option<PathBuf>,
    /// Check JSON, YAML or TOML files against this record of the --schema
    #[arg(long, value_name = "RECORD", requires = "schema")]
    against: Option<String>,
    /// The Tegas document that holds the record of --against
    #[arg(long, value_name = "FILE", requires = "against")]
    schema: Option<PathBuf>,
}

/// Whether `part` is the only one of the names that equals it without regard to
/// case, and equals it exactly. Two such names count as missing (SPEC 9).
fn only_one<T: AsRef<OsStr>>(names: impl Iterator<Item = T>, part: &str) -> bool {
    let mut alike = names.filter(|n| n.as_ref().eq_ignore_ascii_case(part));
    alike.next().is_some_and(|n| n.as_ref() == part) && alike.next().is_none()
}

/// Whether a file is there under exactly this name, case included, and under no
/// other case of it.
pub fn exists(base: &Path, name: &str) -> bool {
    let mut at = base.to_path_buf();
    for part in name.split('/') {
        let found = std::fs::read_dir(&at)
            .is_ok_and(|entries| only_one(entries.flatten().map(|e| e.file_name()), part));
        if !found {
            return false;
        }
        at.push(part);
    }
    at.is_file()
}

/// Checks one document. Only the files that it names are looked for.
pub fn check_file(args: &Args, global: &Global, path: &Path) -> Result<Report, String> {
    let bytes = context::read_file(path)?;
    let baseline = args
        .baseline
        .as_deref()
        .map(context::read_file)
        .transpose()?;
    let profiles = |id: &str| global.profile(id);
    let mut options = Options {
        profiles: &profiles,
        attachments: &[],
        baseline: baseline.as_deref(),
    };
    let report = tegas_core::check(&bytes, &options);
    let named = report
        .document
        .as_ref()
        .map(|d| d.referenced_files())
        .unwrap_or_default();
    if named.is_empty() {
        return Ok(report);
    }
    let base = args.attachments.clone().unwrap_or_else(|| {
        match path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(parent) => parent.to_path_buf(),
            None => PathBuf::from("."),
        }
    });
    let found: Vec<String> = named.into_iter().filter(|n| exists(&base, n)).collect();
    options.attachments = &found;
    Ok(tegas_core::check(&bytes, &options))
}

/// `check --against`: files of other programs against a record.
fn against(args: &Args, global: &Global, record: &str, schema: &Path) -> Result<Outcome, String> {
    let report = check_file(args, global, schema)?;
    if report.has_errors() {
        context::print(&context::lines(schema, &report.diagnostics))?;
        return Ok(Outcome::Wrong);
    }
    let mut wrong = false;
    let mut results = Vec::new();
    for path in &args.files {
        let format = tegas_data::Format::from_name(&path.to_string_lossy()).ok_or_else(|| {
            format!(
                "{}: the name must end in .json, .yaml, .yml or .toml",
                path.display()
            )
        })?;
        let bytes = context::read_file(path)?;
        let list = tegas_data::check_file(&report, record, &bytes, format)
            .map_err(|e| format!("{}: {}", path.display(), context::safe(&e.to_string())))?;
        wrong |= !list.is_empty();
        match global.format {
            Format::Json => results.push(Json::Object(vec![
                ("file".into(), Json::str(path.display().to_string())),
                ("diagnostics".into(), diag::to_json(&list)),
            ])),
            Format::Text if list.is_empty() => context::print(&format!(
                "{}: fits the record {}.\n",
                path.display(),
                context::safe(record)
            ))?,
            Format::Text => context::print(&context::lines(path, &list))?,
        }
    }
    if global.format == Format::Json {
        let all = Json::Object(vec![("files".into(), Json::Array(results))]);
        context::print(&format!("{}\n", all.to_pretty()))?;
    }
    Ok(if wrong {
        Outcome::Wrong
    } else {
        Outcome::Right
    })
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    if let (Some(record), Some(schema)) = (&args.against, &args.schema) {
        return against(args, global, record, schema);
    }
    let mut wrong = false;
    let mut results = Vec::new();
    for path in &args.files {
        let report = check_file(args, global, path)?;
        wrong |= report.has_errors();
        let count = |s| {
            report
                .diagnostics
                .iter()
                .filter(|d| d.severity == s)
                .count()
        };
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        match global.format {
            Format::Json => results.push(Json::Object(vec![
                ("file".into(), Json::str(path.display().to_string())),
                ("errors".into(), Json::num(errors)),
                ("warnings".into(), Json::num(warnings)),
                (
                    "profile".into(),
                    report.profile.as_ref().map_or(Json::Null, |p| {
                        Json::Object(vec![
                            (
                                "name".into(),
                                Json::str(format!("{}@{}", p.name, p.version)),
                            ),
                            ("released".into(), Json::Bool(p.released)),
                        ])
                    }),
                ),
                ("diagnostics".into(), diag::to_json(&report.diagnostics)),
            ])),
            Format::Text => {
                let mut out = context::lines(path, &report.diagnostics);
                if report.profile.as_ref().is_some_and(|p| !p.released) {
                    out.push_str(&format!("{}: custom profile\n", path.display()));
                }
                let summary = if errors == 0 {
                    NOTE.to_string()
                } else {
                    format!("{errors} errors.")
                };
                out.push_str(&format!(
                    "{}: {summary} {warnings} warnings.\n",
                    path.display()
                ));
                context::print(&out)?;
            }
        }
    }
    if global.format == Format::Json {
        let mut members = vec![("files".to_string(), Json::Array(results))];
        if !wrong {
            members.push(("note".to_string(), Json::str(NOTE)));
        }
        context::print(&format!("{}\n", Json::Object(members).to_pretty()))?;
    }
    Ok(if wrong {
        Outcome::Wrong
    } else {
        Outcome::Right
    })
}

#[cfg(test)]
mod tests {
    use super::only_one;

    #[test]
    fn a_second_case_of_a_name_makes_it_missing() {
        let found = |names: &[&str]| only_one(names.iter(), "a.png");
        assert!(found(&["a.png", "b.png"]));
        assert!(!found(&["A.png"]));
        assert!(!found(&["a.png", "A.png"]));
        assert!(!found(&["A.png", "a.png"]));
        assert!(!found(&[]));
    }
}
