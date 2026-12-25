//! The `tegas` command. All file access of Tegas is in this crate.
//!
//! Each command is its own module in `commands`, with its arguments and a
//! `run` function. A new command adds one module and one line here.
//!
//! Exit codes: 0 all is right, 1 a document has errors (or `fmt --check` found
//! a file to format), 2 the command could not run, 3 `verify` or `stamp` found no
//! failure but could not check something, or a signature was written without
//! the time stamp that was asked for.

#![forbid(unsafe_code)]

mod commands;
mod context;
mod engine;
mod login;
mod net;
mod state;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "tegas",
    version,
    about = "Check, export, seal, sign and verify Tegas documents. Signatures are previews"
)]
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
    /// Write a document as a file for people or programs
    Export(commands::export::Args),
    /// Make a draft document from a Word, Excel, Markdown, YAML, JSON or TOML
    /// file
    Import(commands::import::Args),
    /// Make a sealed file and sign it as its author (preview)
    Seal(commands::sign::SealArgs),
    /// Sign a sealed file (preview)
    Sign(commands::sign::SignArgs),
    /// Reject a sealed file, with a reason (preview)
    Reject(commands::sign::RejectArgs),
    /// Join copies of one sealed file
    Merge(commands::seal::MergeArgs),
    /// Who has signed, as the file claims
    Status(commands::seal::StatusArgs),
    /// Make the final PDF of a fully signed file
    Finalize(commands::seal::FinalizeArgs),
    /// Check a sealed file, and its final PDF
    Verify(commands::verify::Args),
    /// Put an e-Meterai on a final PDF with your own provider account (not
    /// tested with a real provider)
    Stamp(commands::stamp::Args),
    /// Which logins you accept
    #[command(subcommand)]
    Trust(commands::trust::Command),
    /// The keys of the login providers
    #[command(subcommand)]
    Keys(commands::keys::Command),
    /// List the rules and their codes
    Rules,
    /// List the profiles that can be used
    Profiles,
    /// List the themes, the styles that a document can name
    Themes,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let global = &cli.global;
    let result = match &cli.command {
        Command::Check(args) => commands::check::run(args, global),
        Command::Fmt(args) => commands::fmt::run(args, global),
        Command::Tree(args) => commands::tree::run(args, global),
        Command::Export(args) => commands::export::run(args, global),
        Command::Import(args) => commands::import::run(args, global),
        Command::Seal(args) => commands::sign::seal(args, global),
        Command::Sign(args) => commands::sign::sign(args, global),
        Command::Reject(args) => commands::sign::reject(args, global),
        Command::Merge(args) => commands::seal::merge(args, global),
        Command::Status(args) => commands::seal::status(args, global),
        Command::Finalize(args) => commands::seal::finalize(args, global),
        Command::Verify(args) => commands::verify::run(args, global),
        Command::Stamp(args) => commands::stamp::run(args, global),
        Command::Trust(command) => commands::trust::run(command, global),
        Command::Keys(command) => commands::keys::run(command, global),
        Command::Rules => commands::rules::run(global),
        Command::Profiles => commands::profiles::run(global),
        Command::Themes => commands::themes::run(global),
    };
    match result {
        Ok(context::Outcome::Right) => ExitCode::SUCCESS,
        Ok(context::Outcome::Wrong) => ExitCode::from(1),
        Ok(context::Outcome::NotChecked) => ExitCode::from(3),
        Err(message) => {
            eprintln!("tegas: {}", context::safe(&message));
            ExitCode::from(2)
        }
    }
}
