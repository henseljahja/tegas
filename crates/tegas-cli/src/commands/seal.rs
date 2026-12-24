//! `merge`, `status` and `finalize`: the commands on sealed files that need no
//! network.

use std::path::PathBuf;

use tegas_core::json::Json;
use tegas_seal::{Person, State, Status, VerifyOptions};

use super::sign::read_sealed;
use crate::context::{self, safe, Format, Global, Outcome};
use crate::engine::Engine;
use crate::state::{self, now};

#[derive(clap::Args)]
pub struct MergeArgs {
    /// Copies of one sealed file
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// The merged file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
    /// Replace the output file if it is there
    #[arg(long)]
    force: bool,
    /// Check the logins with your lists, and leave out what is not confirmed
    #[arg(long)]
    check_logins: bool,
}

#[derive(clap::Args)]
pub struct StatusArgs {
    /// The sealed file
    file: PathBuf,
}

#[derive(clap::Args)]
pub struct FinalizeArgs {
    /// The fully signed sealed file
    file: PathBuf,
    /// The final PDF to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
    /// Replace the output file if it is there
    #[arg(long)]
    force: bool,
    /// Attach the sealed file. The PDF then holds emails, attachments and
    /// login tokens
    #[arg(long)]
    attach: bool,
}

fn show(global: &Global, status: &Status) -> Result<(), String> {
    let person = |p: &(Person, State)| {
        Json::Object(vec![
            ("email".into(), Json::str(&p.0.email)),
            ("state".into(), Json::str(p.1.name())),
        ])
    };
    if global.format == Format::Json {
        let json = Json::Object(vec![
            ("statement".into(), Json::str(&status.statement)),
            ("title".into(), Json::str(&status.title)),
            ("author".into(), person(&status.author)),
            (
                "signers".into(),
                Json::Array(status.signers.iter().map(person).collect()),
            ),
            ("signed".into(), Json::num(status.signed())),
            ("required".into(), Json::num(status.signers.len())),
            ("logins-checked".into(), Json::Bool(status.logins_checked)),
            (
                "broken".into(),
                Json::Array(
                    status
                        .broken
                        .iter()
                        .map(|p| Json::str(p.to_string()))
                        .collect(),
                ),
            ),
            ("note".into(), Json::str(status.note())),
        ]);
        return context::print(&format!("{}\n", json.to_pretty()));
    }
    let mut out = format!(
        "{}\nauthor  {}: {}\n",
        safe(&status.title),
        safe(&status.author.0.email),
        status.author.1.name()
    );
    for (p, state) in &status.signers {
        out.push_str(&format!("signer  {}: {}\n", safe(&p.email), state.name()));
    }
    for problem in &status.broken {
        out.push_str(&format!("not counted: {}\n", safe(&problem.to_string())));
    }
    out.push_str(&format!(
        "{} of {} signed. {}\n",
        status.signed(),
        status.signers.len(),
        status.note()
    ));
    context::print(&out)
}

pub fn status(args: &StatusArgs, global: &Global) -> Result<Outcome, String> {
    let status = tegas_seal::status(&read_sealed(&args.file)?).map_err(|p| p.to_string())?;
    show(global, &status)?;
    Ok(if status.broken.is_empty() {
        Outcome::Right
    } else {
        Outcome::Wrong
    })
}

pub fn merge(args: &MergeArgs, global: &Global) -> Result<Outcome, String> {
    state::may_write(&args.output, args.force)?;
    let copies = args
        .files
        .iter()
        .map(|p| read_sealed(p))
        .collect::<Result<Vec<_>, _>>()?;
    let copies: Vec<&[u8]> = copies.iter().map(Vec::as_slice).collect();
    let (trusted, keys) = (global.trusted_list()?, global.key_list()?);
    let options = VerifyOptions::new(&trusted, &keys, now());
    let merged = tegas_seal::merge(&copies, args.check_logins.then_some(&options))
        .map_err(|p| p.to_string())?;
    state::write(&args.output, &merged.sealed, args.force)?;
    for (copy, problem) in &merged.left_out {
        let name = args
            .files
            .get(*copy)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        eprintln!("left out of {name}: {}", safe(&problem.to_string()));
    }
    show(global, &merged.status)?;
    Ok(if merged.left_out.is_empty() {
        Outcome::Right
    } else {
        Outcome::Wrong
    })
}

pub fn finalize(args: &FinalizeArgs, global: &Global) -> Result<Outcome, String> {
    state::may_write(&args.output, args.force)?;
    let sealed = read_sealed(&args.file)?;
    let (trusted, keys) = (global.trusted_list()?, global.key_list()?);
    let engine = Engine;
    let mut options = VerifyOptions::new(&trusted, &keys, now());
    options.renderer = Some(&engine);
    let pdf = tegas_seal::finalize_plan(&sealed, args.attach, &options)
        .and_then(|plan| plan.make(&engine))
        .map_err(|p| safe(&p.to_string()))?;
    state::write(&args.output, &pdf, args.force)?;
    context::print(&format!(
        "Wrote {}. It is a reading copy with preview signatures. The sealed file is the record.\n",
        args.output.display()
    ))?;
    Ok(Outcome::Right)
}
