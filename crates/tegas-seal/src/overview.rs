//! Who signed (SEAL section 10). Without a trusted list these are only claims.

use crate::container::Container;
use crate::error::{Code, Problem};
use crate::signature::{self, Checked, Decision};
use crate::statement::Person;
use crate::token::Login;
use crate::verify::VerifyOptions;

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

/// A signature that counts.
pub(crate) struct Counted {
    pub name: String,
    pub checked: Checked,
    /// `None` if the logins were not checked.
    pub login: Option<Login>,
}

/// An unbroken signature whose login is not confirmed. Anyone can make one.
pub(crate) struct Unconfirmed {
    pub name: String,
    pub checked: Checked,
    pub problem: Problem,
}

/// The signatures of a container.
pub(crate) struct Overview {
    /// By name.
    pub good: Vec<Counted>,
    pub broken: Vec<Problem>,
    /// Empty if the logins were not checked.
    pub unconfirmed: Vec<Unconfirmed>,
}

pub(crate) fn file_name(hash: &str) -> String {
    format!("signatures/{hash}.json")
}

impl Overview {
    /// Without looking at the logins. Every unbroken signature counts.
    pub fn of(container: &Container) -> Overview {
        let hash = container.statement_hash();
        let mut out = Overview {
            good: Vec::new(),
            broken: Vec::new(),
            unconfirmed: Vec::new(),
        };
        for (name, bytes) in &container.signatures {
            match signature::check(name, bytes, &container.statement, &hash) {
                Ok(checked) => out.good.push(Counted {
                    name: name.clone(),
                    checked,
                    login: None,
                }),
                Err(problem) => out.broken.push(problem.at(file_name(name))),
            }
        }
        out
    }

    /// Only signatures with a confirmed login count.
    pub fn confirmed(container: &Container, options: &VerifyOptions) -> Overview {
        Overview::of(container).confirm(container, options)
    }

    /// Checks the logins, and stops counting those that are not confirmed.
    pub fn confirm(mut self, container: &Container, options: &VerifyOptions) -> Overview {
        for one in std::mem::take(&mut self.good) {
            let person = one.checked.person(&container.statement);
            let login =
                one.checked
                    .token
                    .confirm(person, options.trusted, options.keys, options.now);
            match login {
                Ok(login) => self.good.push(Counted {
                    login: Some(login),
                    ..one
                }),
                Err(problem) => self.unconfirmed.push(Unconfirmed {
                    problem: Problem::new(
                        problem.code,
                        format!(
                            "An unconfirmed signature claims to be from {}. It is not counted. {}",
                            person.email, problem.message
                        ),
                    )
                    .at(file_name(&one.name)),
                    name: one.name,
                    checked: one.checked,
                }),
            }
        }
        self
    }

    /// The signatures of the author (`None`) or of one signer.
    pub fn by(&self, signer: Option<usize>) -> impl Iterator<Item = &Counted> {
        self.good.iter().filter(move |c| c.checked.signer == signer)
    }

    /// The first unconfirmed signature that claims to be from this person.
    pub fn claim(&self, signer: Option<usize>) -> Option<&Unconfirmed> {
        self.unconfirmed.iter().find(|c| c.checked.signer == signer)
    }

    pub fn state(&self, signer: Option<usize>) -> State {
        let has = |sign: bool| {
            self.by(signer)
                .any(|c| (c.checked.record.decision == Decision::Sign) == sign)
        };
        match (has(true), has(false)) {
            (true, true) => State::Both,
            (true, false) => State::Signed,
            (false, true) => State::Rejected,
            (false, false) => State::Missing,
        }
    }

    /// Whether the author and every signer signed, and nobody rejected.
    pub fn is_complete(&self, container: &Container) -> bool {
        std::iter::once(None)
            .chain((0..container.statement.signers.len()).map(Some))
            .all(|signer| self.state(signer) == State::Signed)
    }

    /// Missing, rejected and double decisions.
    pub fn problems(&self, container: &Container) -> Vec<Problem> {
        let mut out = Vec::new();
        if self.state(None) != State::Signed {
            out.push(Problem::new(
                Code::S4010,
                if self.claim(None).is_some() {
                    "There is no confirmed signature of the author, so this document is not sealed"
                } else {
                    "The author has not signed, so this document is not sealed"
                },
            ));
        }
        for (i, person) in container.statement.signers.iter().enumerate() {
            let email = &person.email;
            let (code, message) = match self.state(Some(i)) {
                State::Signed => continue,
                State::Missing if self.claim(Some(i)).is_some() => (
                    Code::S4011,
                    format!("There is no confirmed signature of {email} in this copy"),
                ),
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

/// Who signed. See `note` before showing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub statement: String,
    pub title: String,
    pub author: (Person, State),
    pub signers: Vec<(Person, State)>,
    /// Signature files that are not counted.
    pub broken: Vec<Problem>,
    /// If false, all states are only claims: anyone can make a signature file
    /// that names another person.
    pub logins_checked: bool,
}

impl Status {
    pub(crate) fn of(container: &Container, overview: &Overview, logins_checked: bool) -> Status {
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
            logins_checked,
        }
    }

    /// The sentence that must be shown with the states.
    pub fn note(&self) -> &'static str {
        if self.logins_checked {
            "Only signatures with a confirmed login are counted."
        } else {
            "Logins were not checked, so these are claims. Anyone can make such a signature. Run `tegas verify`."
        }
    }

    /// N of "N of M signed". M is the number of signers. See `note`.
    pub fn signed(&self) -> usize {
        self.signers.iter().filter(|s| s.1 == State::Signed).count()
    }

    /// Whether everybody signed. See `note`.
    pub fn is_complete(&self) -> bool {
        self.author.1 == State::Signed && self.signed() == self.signers.len()
    }
}
