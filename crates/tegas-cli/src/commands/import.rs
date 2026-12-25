use std::path::{Path, PathBuf};

use tegas_core::value::{self, TypeName};
use tegas_office::{EmbeddedSource, Import, ImportOptions};

use crate::context::{self, safe, Global, Outcome};
use crate::state;

/// The largest Word, Excel or Markdown file that is read.
const MAX_OFFICE: usize = 104_857_600;

#[derive(clap::Args)]
pub struct Args {
    /// A .docx, .xlsx, .md, .yaml, .yml, .json or .toml file
    file: PathBuf,
    /// The draft document to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
    /// Replace files that are there
    #[arg(long)]
    force: bool,
    /// The title of the draft of a YAML, JSON or TOML file [default: its name]
    #[arg(long)]
    title: Option<String>,
    /// Word and Excel: write the embedded source in place of the draft. Only
    /// works when the source shows the same content as the file
    #[arg(long)]
    use_source: bool,
}

/// The lines of the report, the draft and the files beside it.
type Draft = (String, Vec<u8>, Vec<(String, Vec<u8>)>);

fn office(args: &Args, import: Import) -> Result<Draft, String> {
    let mut report = String::new();
    for guess in &import.report.guesses {
        report.push_str(&format!(
            "guess: table {}, column {}: {} ({}% sure, {}). {}\n",
            guess.table,
            safe(&guess.column),
            guess.ty,
            guess.confidence,
            if guess.applied { "used" } else { "not used" },
            safe(&guess.note)
        ));
    }
    for dropped in &import.report.dropped {
        report.push_str(&format!("changed or dropped: {}\n", safe(dropped)));
    }
    let mut source = None;
    match import.source {
        EmbeddedSource::None => {}
        EmbeddedSource::Match {
            source: bytes,
            not_compared,
        } => {
            report.push_str(
                "The file holds a source that shows the same content. --use-source writes it.\n",
            );
            for part in not_compared {
                report.push_str(&format!("not compared: {}\n", safe(&part)));
            }
            source = Some(bytes);
        }
        EmbeddedSource::Differs { differences } => {
            report.push_str("The file was changed, so its embedded source is not used.\n");
            for difference in differences {
                report.push_str(&format!("difference: {}\n", safe(&difference)));
            }
        }
        EmbeddedSource::Unreadable { reason } => report.push_str(&format!(
            "The embedded source cannot be used: {}\n",
            safe(&reason)
        )),
    }
    let text = match source.filter(|_| args.use_source) {
        Some(bytes) => bytes,
        None if args.use_source => {
            return Err(format!("there is no source to use.\n{}", report.trim_end()))
        }
        None => import.tegas.into_bytes(),
    };
    Ok((report, text, import.files))
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    state::may_write(&args.output, args.force)?;
    let name = args.file.to_string_lossy().to_ascii_lowercase();
    let themes = |id: &str| global.theme(id);
    let options = ImportOptions { themes: &themes };
    let (report, text, files) = if name.ends_with(".docx") || name.ends_with(".xlsx") {
        let bytes = context::read_limited(&args.file, MAX_OFFICE)?;
        if bytes.len() > MAX_OFFICE {
            return Err("the file is too large".into());
        }
        let import = if name.ends_with(".docx") {
            tegas_office::import_docx(&bytes, &options)
        } else {
            tegas_office::import_xlsx(&bytes, &options)
        };
        office(args, import.map_err(|e| e.to_string())?)?
    } else if name.ends_with(".md") {
        if args.use_source {
            return Err("--use-source is only for Word and Excel files".into());
        }
        let bytes = context::read_limited(&args.file, MAX_OFFICE)?;
        let import = tegas_office::import_md(&bytes).map_err(|e| e.to_string())?;
        office(args, import)?
    } else {
        let format = tegas_data::Format::from_name(&name)
            .ok_or("the name must end in .docx, .xlsx, .md, .yaml, .yml, .json or .toml")?;
        if args.use_source {
            return Err("--use-source is only for Word and Excel files".into());
        }
        let bytes = context::read_file(&args.file)?;
        let title = args.title.clone().unwrap_or_else(|| {
            args.file
                .file_stem()
                .map_or_else(|| "Import".into(), |s| s.to_string_lossy().into_owned())
        });
        let import = tegas_data::import(&bytes, format, &title).map_err(|e| e.to_string())?;
        let mut report = String::new();
        for guess in &import.guesses {
            report.push_str(&format!(
                "guess: line {}, column {}, {}: {}\n",
                guess.line,
                guess.column,
                safe(&guess.key),
                safe(&guess.message)
            ));
        }
        (report, import.document.into_bytes(), Vec::new())
    };
    // Pictures go beside the draft, under the names that it uses.
    let folder = super::export::folder(&args.output, None);
    let mut written = Vec::new();
    for (name, bytes) in &files {
        if value::check(TypeName::Evidence, name, None).is_none() {
            return Err(format!(
                "the file holds a picture with the name {name}, which cannot be used"
            ));
        }
        let path = folder.join(name);
        state::may_write(&path, args.force)?;
        written.push((path, bytes));
    }
    for (path, bytes) in written {
        if let Some(parent) = path.parent().filter(|p| p != &Path::new("")) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
        }
        state::write(&path, bytes, args.force)?;
    }
    state::write(&args.output, &text, args.force)?;
    context::print(&format!(
        "{report}This is a draft made from another file. Check it before you use it, and run `tegas check`.\n"
    ))?;
    Ok(Outcome::Right)
}
