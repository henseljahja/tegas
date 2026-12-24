//! What all commands share: the global options and the reading of files.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use tegas_core::diag::Diagnostic;
use tegas_seal::KeyList;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
}

#[derive(clap::Args)]
pub struct Global {
    /// How to print results
    #[arg(long, global = true, value_enum, default_value = "text")]
    pub format: Format,
    /// A folder with your own profile files, `name@version.json`
    #[arg(long, global = true, value_name = "DIR")]
    pub profile_dir: Option<PathBuf>,
    /// A folder with your own theme files, `name@version.json`
    #[arg(long, global = true, value_name = "DIR")]
    pub theme_dir: Option<PathBuf>,
    /// The folder of your trusted list, key list and settings
    /// [default: ~/.config/tegas]
    #[arg(long, global = true, value_name = "DIR", env = "TEGAS_HOME")]
    pub home: Option<PathBuf>,
    /// Your trusted list [default: trusted.json in the home folder]
    #[arg(long, global = true, value_name = "FILE")]
    pub trusted: Option<PathBuf>,
    /// Your key list [default: keys.json in the home folder]
    #[arg(long, global = true, value_name = "FILE")]
    pub keys: Option<PathBuf>,
    /// The login settings [default: config.json in the home folder]
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,
}

pub enum Outcome {
    Right,
    Wrong,
    /// Nothing failed, but something could not be checked (exit code 3).
    NotChecked,
}

impl Global {
    /// A file `name@version.json` from one of your folders.
    fn own_file(dir: &Option<PathBuf>, id: &str) -> Option<Vec<u8>> {
        // The name comes from a document, so it may not leave the folder.
        let plain = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-.@".contains(&b));
        dir.as_ref()
            .filter(|_| plain)
            .and_then(|dir| read_file(&dir.join(format!("{id}.json"))).ok())
    }

    /// A profile from your folder, or else a built-in one.
    pub fn profile(&self, id: &str) -> Option<Vec<u8>> {
        Global::own_file(&self.profile_dir, id).or_else(|| tegas_core::builtin_profile(id))
    }

    /// A theme from your folder, or else a built-in one.
    pub fn theme(&self, id: &str) -> Option<Vec<u8>> {
        Global::own_file(&self.theme_dir, id).or_else(|| tegas_office::builtin_themes(id))
    }
}

/// Reads a document, or standard input for `-`. Reading stops right after the
/// size limit, which the checker then reports.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    read_limited(path, tegas_core::MAX_BYTES)
}

/// Reads a file of at most `max` bytes, and one more so that the reader of the
/// bytes can report a file that is too large.
pub fn read_limited(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let limit = max as u64 + 1;
    let fail = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
    let mut bytes = Vec::new();
    if path == Path::new("-") {
        std::io::stdin()
            .lock()
            .take(limit)
            .read_to_end(&mut bytes)
            .map_err(fail)?;
    } else {
        std::fs::File::open(path)
            .map_err(fail)?
            .take(limit)
            .read_to_end(&mut bytes)
            .map_err(fail)?;
    }
    Ok(bytes)
}

/// Prints to standard output. A closed pipe is not an error.
pub fn print(text: &str) -> Result<(), String> {
    match std::io::stdout().lock().write_all(text.as_bytes()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(format!("cannot write: {e}")),
        _ => Ok(()),
    }
}

/// The longest message in text output, in characters.
const MAX_MESSAGE: usize = 400;

/// Says which company keys are not used, because the provider or the project
/// has another key under the same ID.
pub fn warn_disputed(keys: &KeyList) {
    for (issuer, kid, company) in keys.disputed() {
        eprintln!(
            "warning: the key list of {company} has another key `{}` for {} than the provider or the project. It is not used. Remove it with `tegas keys remove-company {company}`",
            safe(kid),
            safe(issuer),
        );
    }
}

/// Text from a document, made safe for a terminal. Hidden and control
/// characters are written as `\u{1b}`, and a very long text is cut in the
/// middle.
pub fn safe(text: &str) -> String {
    let count = text.chars().count();
    let (head, tail) = if count > MAX_MESSAGE {
        (MAX_MESSAGE / 2, count - MAX_MESSAGE / 2)
    } else {
        (count, count)
    };
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == head && head < tail {
            out.push_str(" ... ");
        }
        if i < head || i >= tail {
            escape(c, &mut out);
        }
    }
    out
}

fn escape(c: char, out: &mut String) {
    if tegas_core::value::is_forbidden(c) {
        out.extend(c.escape_unicode());
    } else {
        out.push(c);
    }
}

/// A path for a terminal: made safe like [`safe`], and never cut, so that the
/// user can use it.
pub fn safe_path(path: &Path) -> String {
    let mut out = String::new();
    for c in path.display().to_string().chars() {
        escape(c, &mut out);
    }
    out
}

/// One line for each diagnostic.
pub fn lines(path: &Path, list: &[Diagnostic]) -> String {
    list.iter()
        .map(|d| {
            format!(
                "{}:{}:{}: {} {}: {}\n",
                path.display(),
                d.pos.line,
                d.pos.column,
                d.severity.name(),
                d.code_name(),
                safe(&d.message)
            )
        })
        .collect()
}
