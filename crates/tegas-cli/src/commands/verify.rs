use std::path::{Path, PathBuf};

use tegas_seal::{RootUse, Roots, VerifyOptions, MAX_FINAL, MAX_SEALED};

use super::sign::read_sealed;
use crate::context::{self, Format, Global, Outcome};
use crate::engine::Engine;
use crate::state::now;

#[derive(clap::Args)]
pub struct Args {
    /// The sealed file, or the final PDF and then the sealed file
    #[arg(required = true, num_args = 1..=2, value_name = "FILE")]
    files: Vec<PathBuf>,
    /// Another sealed file that may be a newer version
    #[arg(long, value_name = "FILE")]
    newer: Vec<PathBuf>,
    /// Fail unless this is the author
    #[arg(long, value_name = "EMAIL")]
    expect_author: Option<String>,
    /// Fail unless this is the profile
    #[arg(long, value_name = "NAME@VERSION")]
    require_profile: Option<String>,
    /// A root certificate (DER) that you trust for time stamps
    #[arg(long, value_name = "FILE")]
    root_timestamp: Vec<PathBuf>,
    /// A root certificate (DER) that you trust for e-Meterai stamps
    #[arg(long, value_name = "FILE")]
    root_emeterai: Vec<PathBuf>,
    /// A root certificate (DER) that you trust for certified (PSrE) signatures
    #[arg(long, value_name = "FILE")]
    root_certified: Vec<PathBuf>,
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    let (final_pdf, sealed): (Option<&Path>, &Path) = match &args.files[..] {
        [sealed] => (None, sealed),
        [pdf, sealed] => (Some(pdf), sealed),
        _ => return Err("give the sealed file, or the final PDF and the sealed file".into()),
    };
    let sealed = read_sealed(sealed)?;
    let final_pdf = final_pdf
        .map(|p| context::read_limited(p, MAX_FINAL))
        .transpose()?;
    let mut others = Vec::new();
    let mut total = 0usize;
    for path in &args.newer {
        let bytes = read_sealed(path)?;
        total = total.saturating_add(bytes.len());
        if total > 2 * MAX_SEALED {
            return Err("the files of --newer are too large together".into());
        }
        others.push((path.display().to_string(), bytes));
    }
    let others: Vec<(&str, &[u8])> = others
        .iter()
        .map(|o| (o.0.as_str(), o.1.as_slice()))
        .collect();
    let mut roots = Roots::default();
    for (usage, paths) in [
        (RootUse::Timestamp, &args.root_timestamp),
        (RootUse::EMeterai, &args.root_emeterai),
        (RootUse::Certified, &args.root_certified),
    ] {
        for path in paths {
            let bytes = context::read_limited(path, 65536)?;
            roots
                .add(usage, &path.display().to_string(), &bytes)
                .map_err(|p| p.to_string())?;
        }
    }
    let (trusted, keys) = (global.trusted_list()?, global.key_list()?);
    let engine = Engine;
    let report = tegas_seal::verify(
        &sealed,
        &VerifyOptions {
            renderer: Some(&engine),
            roots: &roots,
            final_pdf: final_pdf.as_deref(),
            others: &others,
            expect_author: args.expect_author.as_deref(),
            require_profile: args.require_profile.as_deref(),
            ..VerifyOptions::new(&trusted, &keys, now())
        },
    );
    context::print(&match global.format {
        Format::Json => format!("{}\n", report.to_json().to_pretty()),
        Format::Text => report.to_text(),
    })?;
    Ok(match report.exit_code() {
        0 => Outcome::Right,
        3 => Outcome::NotChecked,
        _ => Outcome::Wrong,
    })
}
