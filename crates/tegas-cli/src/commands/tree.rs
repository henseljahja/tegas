use std::path::PathBuf;

use crate::context::{self, Global, Outcome};

#[derive(clap::Args)]
pub struct Args {
    /// The document, or `-` for standard input
    file: PathBuf,
    /// Leave out the positions
    #[arg(long)]
    no_positions: bool,
}

pub fn run(args: &Args, global: &Global) -> Result<Outcome, String> {
    let input = context::read_file(&args.file)?;
    let profiles = |id: &str| global.profile(id);
    let report = tegas_core::check(
        &input,
        &tegas_core::Options {
            profiles: &profiles,
            ..Default::default()
        },
    );
    let Some(document) = &report.document else {
        eprint!("{}", context::lines(&args.file, &report.diagnostics));
        return Ok(Outcome::Wrong);
    };
    let tree = document.to_json(!args.no_positions);
    context::print(&format!("{}\n", tree.to_pretty()))?;
    // A tree is printed also for a file with errors; the exit code says so.
    Ok(
        if tegas_core::parse(&input)
            .diagnostics
            .iter()
            .any(|d| d.severity == tegas_core::diag::Severity::Error)
        {
            Outcome::Wrong
        } else {
            Outcome::Right
        },
    )
}
