//! `stamp`: an e-Meterai through the user's own provider account. Stamping
//! spends money, so a request is sent once and never again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tegas_core::json::Json;
use tegas_seal::{PdfSignatureKind, Report, RootUse, Roots, VerifyOptions, MAX_FINAL};
use tegas_stamp::{CommandProvider, Failure, Provider, Request};

use super::sign::read_sealed;
use crate::context::{self, safe, Format, Global, Outcome};
use crate::engine::Engine;
use crate::state::{self, now};

const NOT_TESTED: &str = "e-Meterai stamping is not tested with a real provider.";

#[derive(clap::Args)]
pub struct Args {
    /// The final PDF from `tegas finalize`
    #[arg(value_name = "FINAL_PDF")]
    pdf: PathBuf,
    /// The sealed file of that PDF
    sealed: PathBuf,
    /// The stamped PDF to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
    /// Replace the output file if it is there
    #[arg(long)]
    force: bool,
    /// Your program: it gets the PDF path and prints the path of the stamped PDF
    #[arg(long, value_name = "PROGRAM")]
    program: PathBuf,
    /// The company that the program sends the PDF to
    #[arg(long, value_name = "NAME")]
    provider_name: String,
    /// Send the PDF. The provider sees its content, and stamping costs money
    #[arg(long)]
    yes: bool,
    /// How long to wait for the program, in seconds
    #[arg(long, value_name = "SECONDS", default_value_t = 300)]
    timeout: u32,
    /// A root certificate (DER) that you trust for e-Meterai stamps
    #[arg(long, value_name = "FILE")]
    root_emeterai: Vec<PathBuf>,
}

/// A folder that only this user can read.
fn private_folder(path: &Path) -> std::io::Result<()> {
    let mut folder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(path)
}

fn check(global: &Global, sealed: &[u8], pdf: &[u8], roots: &Roots) -> Result<Report, String> {
    let (trusted, keys) = (global.trusted_list()?, global.key_list()?);
    let engine = Engine;
    Ok(tegas_seal::verify(
        sealed,
        &VerifyOptions {
            renderer: Some(&engine),
            roots,
            final_pdf: Some(pdf),
            ..VerifyOptions::new(&trusted, &keys, now())
        },
    ))
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    state::may_write(&args.output, args.force)?;
    let pdf = context::read_limited(&args.pdf, MAX_FINAL)?;
    let sealed = read_sealed(&args.sealed)?;
    let mut roots = Roots::default();
    for path in &args.root_emeterai {
        let bytes = context::read_limited(path, 65536)?;
        roots
            .add(RootUse::EMeterai, &path.display().to_string(), &bytes)
            .map_err(|p| p.to_string())?;
    }
    // No money for the wrong file.
    let before = check(global, &sealed, &pdf, &roots)?;
    if before.final_pdf != "matches" || before.exit_code() == 1 {
        context::print(&before.to_text())?;
        return Err(
            "nothing was sent: the PDF must be the final PDF of this sealed file, unchanged and passing `tegas verify`"
                .into(),
        );
    }

    let provider = CommandProvider {
        program: args.program.clone(),
        company: args.provider_name.clone(),
    };
    eprintln!(
        "To stamp {}: {}.\nThe provider sees the whole content of the PDF. Stamping costs money. {NOT_TESTED}",
        safe(&args.pdf.display().to_string()),
        safe(&provider.recipient()),
    );
    if !args.yes {
        return Err("nothing was sent. Add --yes to send the PDF".into());
    }

    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| format!("no random numbers: {e}"))?;
    let id: String = random.iter().map(|b| format!("{b:02x}")).collect();

    // A note that stays if the result is not known, so that a second run with
    // the same output does not pay twice.
    let mut note = args.output.clone().into_os_string();
    note.push(".request");
    let note = PathBuf::from(note);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&note)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "nothing was sent: {} is there, so an earlier request may have been charged. Ask your provider about the request id in it, then delete it",
                    note.display()
                )
            } else {
                format!("nothing was sent: cannot write {}: {e}", note.display())
            }
        })?;
    let work = std::env::temp_dir().join(format!("tegas-stamp-{id}"));
    let sent = work.join("to-stamp.pdf");
    let ready = writeln!(file, "{id}")
        .and_then(|()| file.sync_all())
        .and_then(|()| private_folder(&work))
        .and_then(|()| fs::write(&sent, &pdf));
    let clean = || {
        let _ = fs::remove_dir_all(&work);
        let _ = fs::remove_file(&note);
    };
    if let Err(e) = ready {
        clean();
        return Err(format!("nothing was sent: {e}"));
    }

    eprintln!("Sending once. Request id: {id}");
    let unknown = |why: &str| {
        format!(
            "UNKNOWN RESULT for request id {id}: {why}. The PDF may be stamped and charged. Do not run this again before you have asked your provider. {} and the folder {} are kept",
            note.display(),
            work.display()
        )
    };
    let answer = provider.stamp(&Request {
        pdf: &sent,
        work: &work,
        id: &id,
        timeout: Duration::from_secs(args.timeout.into()),
    });
    let made = match answer {
        Ok(path) => path,
        Err(Failure::NotSent(why)) => {
            clean();
            return Err(format!("request id {id}: {why}"));
        }
        Err(Failure::Unknown(why)) => return Err(unknown(&why)),
    };
    let stamped = context::read_limited(&made, MAX_FINAL).map_err(|why| unknown(&why))?;
    if stamped.len() > MAX_FINAL || !stamped.starts_with(b"%PDF-") {
        return Err(unknown(&format!(
            "{} is not a PDF of an allowed size",
            made.display()
        )));
    }
    // Paid for, so it is kept, whatever the check says.
    state::write(&args.output, &stamped, args.force).map_err(|why| {
        format!(
            "{why}. The stamped PDF of request id {id} is at {}. Copy it from there",
            made.display()
        )
    })?;
    clean();

    let intact = stamped.starts_with(&pdf);
    let unchanged = stamped == pdf;
    let after = check(global, &sealed, &stamped, &roots)?;
    let found = after
        .pdf_signatures
        .iter()
        .any(|s| s.kind == PdfSignatureKind::EMeterai);
    if global.format == Format::Json {
        let json = Json::Object(vec![
            ("request-id".into(), Json::str(&id)),
            ("earlier-bytes-intact".into(), Json::Bool(intact)),
            ("e-meterai-found".into(), Json::Bool(found)),
            ("tested-with-real-provider".into(), Json::Bool(false)),
            ("verify".into(), after.to_json()),
        ]);
        context::print(&format!("{}\n", json.to_pretty()))?;
    } else {
        let bytes = if intact { "intact" } else { "CHANGED" };
        let stamp = if unchanged {
            "The program gave back the PDF unchanged: there is no stamp."
        } else if found {
            "Something that looks like an e-Meterai stamp was found."
        } else {
            "No e-Meterai stamp was found in what was added."
        };
        context::print(&format!(
            "Wrote {}. Request id: {id}.\nBytes of the PDF before stamping: {bytes}.\n{stamp}\n{NOT_TESTED}\n\n{}",
            args.output.display(),
            after.to_text()
        ))?;
    }
    Ok(match after.exit_code() {
        _ if !intact || unchanged => Outcome::Wrong,
        0 if found => Outcome::Right,
        0 | 3 => Outcome::NotChecked,
        _ => Outcome::Wrong,
    })
}
