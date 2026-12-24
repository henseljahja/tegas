use std::path::{Path, PathBuf};

use tegas_core::diag;
use tegas_core::json::Json;

use crate::context::{self, Format, Global, Outcome};

#[derive(clap::Args)]
pub struct Args {
    /// The documents to change in place, or `-` to print the result
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Change nothing, and fail if a file is not in the standard form
    #[arg(long)]
    check: bool,
}

/// Writes a new file and moves it over the old one, so that a failure never
/// leaves half a document.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let target = std::fs::canonicalize(path).map_err(fail)?;
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = target.with_file_name(name);
    let permissions = std::fs::metadata(&target).map_err(fail)?.permissions();
    let written = std::fs::write(&temporary, text)
        .and_then(|()| std::fs::set_permissions(&temporary, permissions))
        .and_then(|()| std::fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written.map_err(fail)
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    let mut wrong = false;
    let mut results = Vec::new();
    for path in &args.files {
        let input = context::read_file(path)?;
        let stdin = path == Path::new("-");
        let (changed, refused) = match tegas_core::format(&input) {
            Ok(text) => {
                let changed = text.as_bytes() != input;
                if args.check {
                    wrong |= changed;
                } else if stdin {
                    context::print(&text)?;
                } else if changed {
                    replace(path, &text)?;
                }
                (changed, Vec::new())
            }
            Err(list) => {
                wrong = true;
                (false, list)
            }
        };
        if global.format == Format::Json {
            results.push(Json::Object(vec![
                ("file".into(), Json::str(path.display().to_string())),
                ("changed".into(), Json::Bool(changed)),
                ("refused".into(), Json::Bool(!refused.is_empty())),
                ("diagnostics".into(), diag::to_json(&refused)),
            ]));
        } else if !refused.is_empty() {
            eprint!("{}", context::lines(path, &refused));
            eprintln!("{}: not formatted, fix the errors first", path.display());
        } else if args.check && changed {
            eprintln!("{}: not in the standard form", path.display());
        }
    }
    if global.format == Format::Json && (args.check || args.files.iter().all(|f| f != "-")) {
        let all = Json::Object(vec![("files".into(), Json::Array(results))]);
        context::print(&format!("{}\n", all.to_pretty()))?;
    }
    Ok(if wrong {
        Outcome::Wrong
    } else {
        Outcome::Right
    })
}
