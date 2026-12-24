//! Who signed, without looking at any trusted list (SEAL section 10).

use crate::container::Container;
use crate::error::{Code, Problem};
use crate::signature::{self, Checked, Decision};
use crate::statement::Person;

/// What a person did in this copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Signed,
    Rejected,
    /// Signed and rejected.
    Both,
    Missing,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Signed => "signed",
            State::Rejected => "rejected",
            State::Both => "both",
            State::Missing => "missing",
        }
    }
}

/// The signatures of a container, checked without a trusted list.
pub(crate) struct Overview {
    /// The unbroken signatures, by name.
    pub good: Vec<(String, Checked)>,
    pub broken: Vec<Problem>,
}

pub(crate) fn file_name(hash: &str) -> String {
    format!("signatures/{hash}.json")
}

impl Overview {
    pub fn of(container: &Container) -> Overview {
        let hash = container.statement_hash();
        let mut out = Overview {
            good: Vec::new(),
            broken: Vec::new(),
        };
        for (name, bytes) in &container.signatures {
            match signature::check(name, bytes, &container.statement, &hash) {
                Ok(checked) => out.good.push((name.clone(), checked)),
                Err(problem) => out.broken.push(problem.at(file_name(name))),
            }
        }
        out
    }

    /// The signatures of the author (`None`) or of one signer.
    pub fn by(&self, signer: Option<usize>) -> impl Iterator<Item = &(String, Checked)> {
        self.good.iter().filter(move |c| c.1.signer == signer)
    }

    pub fn state(&self, signer: Option<usize>) -> State {
        let has = |sign: bool| {
            self.by(signer)
                .any(|c| (c.1.record.decision == Decision::Sign) == sign)
        };
        match (has(true), has(false)) {
            (true, true) => State::Both,
            (true, false) => State::Signed,
            (false, true) => State::Rejected,
            (false, false) => State::Missing,
        }
    }

    /// Missing, rejected and double decisions.
    pub fn problems(&self, container: &Container) -> Vec<Problem> {
        let mut out = Vec::new();
        if self.state(None) != State::Signed {
            out.push(Problem::new(
                Code::S4010,
                "The author has not signed, so this document is not sealed",
            ));
        }
        for (i, person) in container.statement.signers.iter().enumerate() {
            let email = &person.email;
            let (code, message) = match self.state(Some(i)) {
                State::Signed => continue,
                State::Missing => (Code::S4011, format!("{email} has not signed in this copy")),
                State::Rejected => (Code::S4012, format!("{email} rejected this document")),
                State::Both => (
                    Code::S4013,
                    format!(
                        "{email} both signed and rejected. Ask {email}, then make a new version"
                    ),
                ),
            };
            out.push(Problem::new(code, message));
        }
        out
    }
}

/// Who signed. Logins are not checked here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub statement: String,
    pub title: String,
    pub author: (Person, State),
    pub signers: Vec<(Person, State)>,
    /// Signature files that are not counted.
    pub broken: Vec<Problem>,
}

impl Status {
    pub(crate) fn of(container: &Container, overview: &Overview) -> Status {
        let statement = &container.statement;
        Status {
            statement: container.statement_hash(),
            title: statement.title.clone(),
            author: (statement.author.clone(), overview.state(None)),
            signers: statement
                .signers
                .iter()
                .enumerate()
                .map(|(i, p)| (p.clone(), overview.state(Some(i))))
                .collect(),
            broken: overview.broken.clone(),
        }
    }

    /// N of "N of M signed". M is the number of signers.
    pub fn signed(&self) -> usize {
        self.signers.iter().filter(|s| s.1 == State::Signed).count()
    }

    pub fn is_complete(&self) -> bool {
        self.author.1 == State::Signed && self.signed() == self.signers.len()
    }
}
