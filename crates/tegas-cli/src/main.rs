//! The `tegas` command. All file access of Tegas is in this crate.
//!
//! Each command is its own module in `commands`, with its arguments and a
//! `run` function. A new command adds one module and one line here.
//!
//! Exit codes: 0 all is right, 1 a document has errors (or `fmt --check` found
//! a file to format), 2 the command could not run.

#![forbid(unsafe_code)]

mod commands;
mod context;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "tegas", version, about = "Check and format Tegas documents")]
struct Cli {
    #[command(flatten)]
    global: context::Global,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check documents and list what is wrong
    Check(commands::check::Args),
    /// Write documents in their standard form
    Fmt(commands::fmt::Args),
    /// Print the document tree as JSON
    Tree(commands::tree::Args),
    /// List the rules and their codes
    Rules,
    /// List the profiles that can be used
    Profiles,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let global = &cli.global;
    let result = match &cli.command {
        Command::Check(args) => commands::check::run(args, global),
        Command::Fmt(args) => commands::fmt::run(args, global),
        Command::Tree(args) => commands::tree::run(args, global),
        Command::Rules => commands::rules::run(global),
        Command::Profiles => commands::profiles::run(global),
    };
    match result {
        Ok(context::Outcome::Right) => ExitCode::SUCCESS,
        Ok(context::Outcome::Wrong) => ExitCode::from(1),
        Err(message) => {
            eprintln!("tegas: {message}");
            ExitCode::from(2)
        }
    }
}
