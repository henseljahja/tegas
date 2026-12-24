//! What all commands share: the global options and the reading of files.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use tegas_core::diag::Diagnostic;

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
}

pub enum Outcome {
    Right,
    Wrong,
}

impl Global {
    /// A profile from your folder, or else a built-in one.
    pub fn profile(&self, id: &str) -> Option<Vec<u8>> {
        // The name comes from a document, so it may not leave the folder.
        let plain = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-.@".contains(&b));
        let own = self
            .profile_dir
            .as_ref()
            .filter(|_| plain)
            .and_then(|dir| read_file(&dir.join(format!("{id}.json"))).ok());
        own.or_else(|| tegas_core::builtin_profile(id))
    }
}

/// Reads a file, or standard input for `-`. Reading stops right after the size
/// limit, which the checker then reports.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let limit = tegas_core::MAX_BYTES as u64 + 1;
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
            if tegas_core::value::is_forbidden(c) {
                out.extend(c.escape_unicode());
            } else {
                out.push(c);
            }
        }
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
