//! `stamp`: an e-Meterai through the user's own provider account. Stamping
//! spends money, so a request is sent once. A record in the home folder, one
//! for each request and PDF, stops the same PDF from being paid for twice
//! unless the user names the earlier request.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tegas_core::json::Json;
use tegas_seal::{PdfSignatureKind, Report, RootUse, Roots, VerifyOptions, MAX_FINAL};
use tegas_stamp::{CommandProvider, Failure, Provider, Request};

use super::sign::read_sealed;
use crate::context::{self, safe, safe_path, Format, Global, Outcome};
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
    /// Replace the output file if it is there. It never pays again
    #[arg(long)]
    force: bool,
    /// Send a PDF that was sent before, and pay again. Give the id of the
    /// earlier request
    #[arg(long, value_name = "REQUEST_ID")]
    pay_again: Option<String>,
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
    #[arg(long, value_name = "SECONDS", default_value_t = 300,
        value_parser = clap::value_parser!(u32).range(1..))]
    timeout: u32,
    /// A root certificate (DER) that you trust for e-Meterai stamps
    #[arg(long, value_name = "FILE")]
    root_emeterai: Vec<PathBuf>,
}

/// A folder that only this user can read.
fn private_folder(path: &Path) -> std::io::Result<()> {
    // Changed only on Unix.
    #[cfg_attr(not(unix), allow(unused_mut))]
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

/// The record of one request for one PDF: `SHA256.NUMBER.json` in the `stamps`
/// folder. A record is made with `create_new`, so of two runs only one gets a
/// number.
struct Record {
    path: PathBuf,
    id: String,
    output: String,
}

impl Record {
    fn save(&self, state: &str) {
        // If this fails, the record stays and still stops a second payment.
        let _ = state::write(&self.path, &self.bytes(state), true);
    }

    fn bytes(&self, state: &str) -> Vec<u8> {
        let json = Json::Object(vec![
            ("request-id".into(), Json::str(&self.id)),
            ("state".into(), Json::str(state)),
            ("output".into(), Json::str(&self.output)),
        ]);
        format!("{}\n", json.to_pretty()).into_bytes()
    }
}

/// Prints each line by itself, so that no path or id is cut out of a long
/// message. Text that is not ours must be passed through `safe` first.
fn report(lines: &[String]) {
    for line in lines {
        eprintln!("{line}");
    }
}

/// The number for a new record of this PDF, or a refusal if an earlier request
/// is there and the user did not name it.
fn next_number(folder: &Path, hash: &str, pay_again: Option<&str>) -> Result<u32, String> {
    let fail =
        |e: std::io::Error| format!("nothing was sent: cannot read {}: {e}", folder.display());
    let mut latest = 0;
    for entry in fs::read_dir(folder).map_err(fail)? {
        let name = entry.map_err(fail)?.file_name();
        let number = name
            .to_str()
            .and_then(|n| {
                n.strip_prefix(hash)?
                    .strip_prefix('.')?
                    .strip_suffix(".json")
            })
            .and_then(|n| n.parse::<u32>().ok());
        latest = latest.max(number.unwrap_or(0));
    }
    if latest == 0 {
        return Ok(1);
    }
    let path = folder.join(format!("{hash}.{latest}.json"));
    let bytes = context::read_limited(&path, 65536)?;
    let json = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|t| tegas_core::json::parse(t, 4).ok());
    let field = |name: &str| match &json {
        Some(Json::Object(members)) => members
            .iter()
            .find(|m| m.0 == name)
            .and_then(|m| m.1.as_str()),
        _ => None,
    };
    let id = field("request-id");
    if id.is_some() && id == pay_again {
        return latest
            .checked_add(1)
            .ok_or_else(|| "nothing was sent: too many requests for this PDF".into());
    }
    report(&[
        "This PDF was sent before, and that request may have been charged.".into(),
        format!("Request id: {}", safe(id.unwrap_or("cannot be read"))),
        format!(
            "State: {}",
            safe(field("state").unwrap_or("cannot be read"))
        ),
        format!(
            "Output: {}",
            safe(field("output").unwrap_or("cannot be read"))
        ),
        format!("Record: {}", safe_path(&path)),
        "Ask your provider about it. To pay again, add --pay-again with that request id.".into(),
    ]);
    Err("nothing was sent: there is an earlier request for this PDF".into())
}

/// Takes the record of a new request. Nothing may be sent without it.
fn claim(args: &Args, global: &Global, pdf: &[u8], id: &str) -> Result<Record, String> {
    let folder = global.home()?.join("stamps");
    fs::create_dir_all(&folder)
        .map_err(|e| format!("nothing was sent: cannot make {}: {e}", folder.display()))?;
    let hash: String = Sha256::digest(pdf)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let number = next_number(&folder, &hash, args.pay_again.as_deref())?;
    let output = std::path::absolute(&args.output).unwrap_or_else(|_| args.output.clone());
    let record = Record {
        path: folder.join(format!("{hash}.{number}.json")),
        id: id.to_string(),
        output: output.display().to_string(),
    };
    let fail = |e: std::io::Error| {
        format!(
            "nothing was sent: cannot make the record {}: {e}. Another run may be sending this PDF",
            record.path.display()
        )
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&record.path)
        .map_err(fail)?;
    if let Err(e) = file
        .write_all(&record.bytes("sent"))
        .and_then(|()| file.sync_all())
    {
        let _ = fs::remove_file(&record.path);
        return Err(fail(e));
    }
    Ok(record)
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

    let record = claim(args, global, &pdf, &id)?;
    let forget = || {
        let _ = fs::remove_file(&record.path);
    };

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
            forget();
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
        .and_then(|()| fs::write(&sent, &pdf))
        .map_err(|e| e.to_string())
        // Again, after the slow check: another run may have written it since.
        .and_then(|()| state::may_write(&args.output, args.force));
    let clean = || {
        let _ = fs::remove_dir_all(&work);
        let _ = fs::remove_file(&note);
    };
    if let Err(e) = ready {
        clean();
        forget();
        return Err(format!("nothing was sent: {e}"));
    }

    eprintln!("Sending once. Request id: {id}");
    let unknown = |why: &str| {
        record.save("unknown");
        report(&[
            format!("UNKNOWN RESULT for request id {id}"),
            format!("Reason: {}", safe(why)),
            "The PDF may be stamped and charged. Do not run this again before you have asked your provider.".into(),
            "Kept. Delete both after you have asked:".into(),
            format!("  {}", safe_path(&note)),
            format!("  {}", safe_path(&work)),
        ]);
        "the result of the request is not known".to_string()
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
            forget();
            return Err(format!("request id {id}: {why}"));
        }
        Err(Failure::Unknown(why)) => return Err(unknown(&why)),
    };
    // What the program printed is not repeated: it may hold a key or a token.
    // Only a plain file, so that no device or pipe is read.
    let named = |what: &str| unknown(&format!("{what}. See answer.txt in the folder below"));
    let stamped = fs::metadata(&made)
        .ok()
        .filter(|m| m.is_file())
        .and_then(|_| context::read_limited(&made, MAX_FINAL).ok())
        .ok_or_else(|| named("the program did not print the path of a readable file"))?;
    if stamped.len() > MAX_FINAL || !stamped.starts_with(b"%PDF-") {
        return Err(named(
            "the file that the program named is not a PDF of an allowed size",
        ));
    }
    record.save("stamped");
    // Paid for, so it is kept, whatever the check says.
    if let Err(why) = state::write(&args.output, &stamped, args.force) {
        report(&[
            safe(&why),
            format!("The stamped PDF of request id {id} is paid for. Copy it from:"),
            format!("  {}", safe_path(&made)),
        ]);
        return Err("the stamped PDF could not be written".into());
    }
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
