//! e-Meterai stamping through the user's own provider account.
//!
//! **Not tested with a real provider.** `docs/e-meterai.md` is the guide.
//!
//! No adapter for a named provider is here: on 2026-12-24 no provider page that
//! could be read without a login gave the full request, response and error
//! details, and nothing is guessed. The one adapter runs a program of the user.
//!
//! Stamping spends money, so an implementation of [`Provider`] sends a request
//! **once**. It never tries again, and it says [`Failure::Unknown`] whenever
//! money may have been spent.

#![forbid(unsafe_code)]

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The exit code with which a program says: nothing was stamped and nothing
/// was charged. Every other failure counts as an unknown result.
pub const NOTHING_CHARGED: i32 = 10;

/// The environment variable that gives the program the request id.
pub const REQUEST_ID: &str = "TEGAS_REQUEST_ID";

/// The longest answer of a program: one path.
const MAX_ANSWER: u64 = 4096;

/// One stamping request.
pub struct Request<'a> {
    /// The PDF to stamp. The provider may change this copy.
    pub pdf: &'a Path,
    /// An empty folder of this request, for working files.
    pub work: &'a Path,
    /// Names this request, for the user and the provider.
    pub id: &'a str,
    pub timeout: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// Certainly nothing was stamped or charged.
    NotSent(String),
    /// The provider may have stamped the PDF and charged for it.
    Unknown(String),
}

/// A way to have a PDF stamped.
pub trait Provider {
    /// Who gets to see the PDF, for the question before sending.
    fn recipient(&self) -> String;

    /// Sends the PDF once and gives the path of the stamped PDF.
    fn stamp(&self, request: &Request) -> Result<PathBuf, Failure>;
}

/// Runs `PROGRAM PDF_PATH`. The program prints the path of the stamped PDF as
/// its only line and exits with 0. It reads its keys from environment
/// variables, which it inherits. Its error output goes to the terminal and is
/// not read or kept.
///
/// At the time limit, on Unix, the program and everything in its process group
/// is stopped. The program has a group of its own, so Ctrl-C at the terminal
/// does not reach it. On Windows only the program itself is stopped.
pub struct CommandProvider {
    pub program: PathBuf,
    /// The company that the program sends the PDF to, as the user names it.
    pub company: String,
}

/// Stops a program that is over its time, and on Unix what it started.
fn stop(child: &mut Child) {
    // The standard library cannot signal a group, and `unsafe` is not allowed
    // here, so the `kill` command does it. The program has not been waited for,
    // so its number still names its group.
    #[cfg(unix)]
    let _ = Command::new("/bin/kill")
        .args(["-s", "KILL", "--", &format!("-{}", child.id())])
        .stdin(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

impl Provider for CommandProvider {
    fn recipient(&self) -> String {
        format!(
            "the program {} gets the PDF and sends it to {} (your words; Tegas cannot check where it goes)",
            self.program.display(),
            self.company
        )
    }

    fn stamp(&self, request: &Request) -> Result<PathBuf, Failure> {
        let not_sent = |e: std::io::Error| Failure::NotSent(format!("cannot run the program: {e}"));
        let answer = request.work.join("answer.txt");
        // A file, not a pipe: a program that leaves a child behind cannot make
        // Tegas wait past the time limit.
        let out = File::create_new(&answer).map_err(not_sent)?;
        let mut command = Command::new(&self.program);
        command
            .arg(request.pdf)
            .env(REQUEST_ID, request.id)
            .stdin(Stdio::null())
            .stdout(out);
        // A group of its own, so that all of it can be stopped.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().map_err(not_sent)?;
        let unknown = |why: String| Failure::Unknown(why);
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if start.elapsed() < request.timeout => {
                    std::thread::sleep(Duration::from_millis(30));
                }
                Ok(None) => {
                    stop(&mut child);
                    return Err(unknown(format!(
                        "the program did not finish in {} seconds and was stopped",
                        request.timeout.as_secs()
                    )));
                }
                Err(e) => return Err(unknown(format!("cannot wait for the program: {e}"))),
            }
        };
        match status.code() {
            Some(0) => {}
            Some(NOTHING_CHARGED) => {
                return Err(Failure::NotSent(
                    "the program says that nothing was stamped or charged".into(),
                ))
            }
            _ => return Err(unknown(format!("the program failed ({status})"))),
        }
        let mut text = String::new();
        File::open(&answer)
            .and_then(|f| f.take(MAX_ANSWER + 1).read_to_string(&mut text))
            .map_err(|e| unknown(format!("cannot read the answer of the program: {e}")))?;
        let line = text.strip_suffix('\n').unwrap_or(&text);
        let line = line.strip_suffix('\r').unwrap_or(line);
        // `-` would mean standard input to the caller, not a file.
        if line.is_empty() || line == "-" || line.contains('\n') || text.len() as u64 > MAX_ANSWER {
            return Err(unknown(
                "the program did not print exactly one line with the path of the stamped PDF. See answer.txt in the folder below"
                    .into(),
            ));
        }
        Ok(PathBuf::from(line))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_timeout_stops_what_the_program_started() {
        let dir = std::env::temp_dir().join(format!("tegas-stamp-group-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("stamp.sh");
        let pid_file = dir.join("child.pid");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\nsleep 30 &\necho $! > '{}'\nwait\n",
                pid_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let provider = CommandProvider {
            program,
            company: "Example".into(),
        };
        let result = provider.stamp(&Request {
            pdf: &dir.join("in.pdf"),
            work: &dir,
            id: "test",
            timeout: Duration::from_secs(2),
        });
        assert!(matches!(result, Err(Failure::Unknown(_))), "{result:?}");
        let child = std::fs::read_to_string(&pid_file).unwrap();
        let alive = || {
            Command::new("kill")
                .args(["-0", child.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        // The system needs a moment to take a stopped process away.
        let start = Instant::now();
        while alive() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let left = alive();
        if left {
            let _ = Command::new("kill").arg(child.trim()).status();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!left, "the program that was started is still running");
    }
}
