//! The sealed file as a set of files (SEAL section 2).

use crate::bytes::{is_sha256, sha256_hex};
use crate::error::{fail, Code, Problem, Result};
use crate::statement::{is_versioned_name, FileEntry, Statement};
use crate::zip;
use std::collections::{BTreeMap, HashSet};
use tegas_core::value::{self, TypeName};

pub const MAX_SEALED: usize = 104_857_600;
pub const MAX_FILES: usize = 1000;
pub const MAX_SIGNATURES: usize = 300;
pub const MAX_SIGNATURE_FILE: usize = 131_072;
const MAX_STATEMENT: usize = 1_048_576;
const MAX_PROFILE: usize = 1_048_576;

const STATEMENT: &str = "statement.json";
pub(crate) const DOCUMENT: &str = "document.tegas";
pub(crate) const PDF: &str = "document.pdf";

/// A file name and its bytes.
pub type Attachment = (String, Vec<u8>);

/// An opened sealed file. Its structure is right. The hashes, the document
/// and the signatures are not checked yet: `verify` does that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    pub(crate) statement_bytes: Vec<u8>,
    pub(crate) statement: Statement,
    pub(crate) source: Vec<u8>,
    pub(crate) pdf: Vec<u8>,
    pub(crate) profile: (String, Vec<u8>),
    pub(crate) theme: (String, Vec<u8>),
    /// By the name behind `attachments/`.
    pub(crate) attachments: BTreeMap<String, Vec<u8>>,
    /// By the hash in the name.
    pub(crate) signatures: BTreeMap<String, Vec<u8>>,
}

enum Kind<'a> {
    Statement,
    Source,
    Pdf,
    Profile(&'a str),
    Theme(&'a str),
    Attachment(&'a str),
    Signature(&'a str),
}

fn kind(name: &str) -> Option<Kind<'_>> {
    let versioned = |rest: &'_ str| rest.strip_suffix(".json").is_some_and(is_versioned_name);
    Some(match name {
        STATEMENT => Kind::Statement,
        DOCUMENT => Kind::Source,
        PDF => Kind::Pdf,
        _ => {
            let (folder, rest) = name.split_once('/')?;
            let id = rest.strip_suffix(".json").unwrap_or(rest);
            match folder {
                "profile" if versioned(rest) => Kind::Profile(id),
                "theme" if versioned(rest) => Kind::Theme(id),
                "attachments" if value::check(TypeName::Evidence, rest, None).is_some() => {
                    Kind::Attachment(rest)
                }
                "signatures" if rest.ends_with(".json") && is_sha256(id) => Kind::Signature(id),
                _ => return None,
            }
        }
    })
}

/// Whether the statement may list a file with this name.
pub(crate) fn is_content_name(name: &str) -> bool {
    !matches!(
        kind(name),
        None | Some(Kind::Statement) | Some(Kind::Signature(_))
    )
}

impl Kind<'_> {
    fn row(&self) -> usize {
        match self {
            Kind::Statement => 0,
            Kind::Source => 1,
            Kind::Pdf => 2,
            Kind::Profile(_) => 3,
            Kind::Theme(_) => 4,
            Kind::Attachment(_) => 5,
            Kind::Signature(_) => 6,
        }
    }

    fn limit(&self) -> usize {
        match self {
            Kind::Statement => MAX_STATEMENT,
            Kind::Source => tegas_core::MAX_BYTES,
            Kind::Profile(_) => MAX_PROFILE,
            Kind::Theme(_) => tegas_theme::MAX_THEME_BYTES,
            Kind::Signature(_) => MAX_SIGNATURE_FILE,
            Kind::Pdf | Kind::Attachment(_) => MAX_SEALED,
        }
    }
}

impl Container {
    /// Reads the bytes of a `.tegasx` file.
    pub fn open(bytes: &[u8]) -> Result<Container> {
        if bytes.len() > MAX_SEALED {
            return fail(
                Code::S1001,
                format!("The sealed file is larger than {MAX_SEALED} bytes"),
            );
        }
        let entries = zip::read(bytes, MAX_FILES + MAX_SIGNATURES)?;
        let mut names = HashSet::new();
        for (name, _) in &entries {
            if kind(name).is_none() {
                return Err(Problem::new(
                    Code::S1005,
                    "A sealed file may not hold a file with this name",
                )
                .at(name.escape_default().to_string()));
            }
            if !names.insert(name.to_ascii_lowercase()) {
                return Err(Problem::new(
                    Code::S1006,
                    "Two files have this name, or it differs only by case",
                )
                .at(*name));
            }
        }
        let mut found: [Option<&[u8]>; 3] = [None; 3];
        let mut profile = None;
        let mut theme = None;
        let mut attachments = BTreeMap::new();
        let mut signatures = BTreeMap::new();
        let mut last: Option<(usize, &str)> = None;
        for (name, content) in entries {
            let Some(kind) = kind(name) else { continue };
            let row = kind.row();
            if last.is_some_and(|l| l >= (row, name)) {
                return Err(
                    Problem::new(Code::S1007, "The files are not in the fixed order").at(name),
                );
            }
            last = Some((row, name));
            if content.len() > kind.limit() {
                return Err(Problem::new(
                    Code::S1001,
                    format!("The file is larger than {} bytes", kind.limit()),
                )
                .at(name));
            }
            match kind {
                Kind::Statement | Kind::Source | Kind::Pdf => found[row] = Some(content),
                Kind::Profile(id) | Kind::Theme(id) => {
                    let slot = if row == 3 { &mut profile } else { &mut theme };
                    if slot.replace((id.to_string(), content.to_vec())).is_some() {
                        return Err(Problem::new(
                            Code::S1005,
                            "There must be exactly one profile and one theme",
                        )
                        .at(name));
                    }
                }
                Kind::Attachment(rest) => {
                    attachments.insert(rest.to_string(), content.to_vec());
                }
                Kind::Signature(hash) => {
                    signatures.insert(hash.to_string(), content.to_vec());
                }
            }
        }
        if signatures.len() > MAX_SIGNATURES || 5 + attachments.len() > MAX_FILES {
            return fail(Code::S1001, "There are too many files");
        }
        let missing = |name: &str| {
            Problem::new(Code::S1009, "This file is missing. Ask for a new copy").at(name)
        };
        let statement_bytes = found[0].ok_or_else(|| missing(STATEMENT))?.to_vec();
        Ok(Container {
            source: found[1].ok_or_else(|| missing(DOCUMENT))?.to_vec(),
            pdf: found[2].ok_or_else(|| missing(PDF))?.to_vec(),
            profile: profile.ok_or_else(|| missing("profile/"))?,
            theme: theme.ok_or_else(|| missing("theme/"))?,
            attachments,
            signatures,
            statement: Statement::parse(&statement_bytes).map_err(|p| p.at(STATEMENT))?,
            statement_bytes,
        })
    }

    /// The bytes of the `.tegasx` file. The same content always gives the same bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut files = vec![(STATEMENT.to_string(), &self.statement_bytes[..])];
        files.extend(self.content());
        for (hash, bytes) in &self.signatures {
            files.push((format!("signatures/{hash}.json"), bytes));
        }
        if self.signatures.len() > MAX_SIGNATURES || 5 + self.attachments.len() > MAX_FILES {
            return fail(Code::S1001, "There are too many files");
        }
        // 76 bytes of headers and the name twice for each file, and the end record.
        let size: usize = files
            .iter()
            .map(|(name, bytes)| 76 + 2 * name.len() + bytes.len())
            .sum();
        if size + 22 > MAX_SEALED {
            return fail(
                Code::S1001,
                format!("The sealed file would be larger than {MAX_SEALED} bytes. Use smaller attachments"),
            );
        }
        Ok(zip::write(files.iter().map(|(n, b)| (n.as_str(), *b))))
    }

    /// The files that the statement lists, in their order.
    fn content(&self) -> Vec<(String, &[u8])> {
        let mut files = vec![
            (DOCUMENT.to_string(), &self.source[..]),
            (PDF.to_string(), &self.pdf[..]),
            (
                format!("profile/{}.json", self.profile.0),
                &self.profile.1[..],
            ),
            (format!("theme/{}.json", self.theme.0), &self.theme.1[..]),
        ];
        for (name, bytes) in &self.attachments {
            files.push((format!("attachments/{name}"), bytes));
        }
        files
    }

    pub(crate) fn entries(&self) -> Vec<FileEntry> {
        self.content()
            .iter()
            .map(|(name, bytes)| FileEntry::of(name, bytes))
            .collect()
    }

    /// Compares every file with the statement.
    pub(crate) fn check_hashes(&self) -> Vec<Problem> {
        let have = self.entries();
        let listed = &self.statement.files;
        let mut out = Vec::new();
        for file in &have {
            match listed.iter().find(|l| l.name == file.name) {
                None => out.push(
                    Problem::new(Code::S1010, "The statement does not list this file")
                        .at(&file.name),
                ),
                Some(l) if l != file => out.push(
                    Problem::new(Code::S1011, "This file was changed after sealing").at(&file.name),
                ),
                Some(_) => {}
            }
        }
        for l in listed {
            if !have.iter().any(|f| f.name == l.name) {
                out.push(
                    Problem::new(
                        Code::S1011,
                        "The statement lists this file, but it is not there",
                    )
                    .at(&l.name),
                );
            }
        }
        if out.is_empty() && have != *listed {
            out.push(
                Problem::new(
                    Code::S2003,
                    "The statement lists its files twice or in another order",
                )
                .at(STATEMENT),
            );
        }
        if self.statement.profile != self.profile.0 || self.statement.theme != self.theme.0 {
            out.push(
                Problem::new(
                    Code::S2005,
                    "The profile or theme in the file is not the one that the statement names",
                )
                .at(STATEMENT),
            );
        }
        out
    }

    pub fn statement(&self) -> &Statement {
        &self.statement
    }

    /// The hash that everyone signs.
    pub fn statement_hash(&self) -> String {
        sha256_hex(&self.statement_bytes)
    }

    /// The PDF that signers read.
    pub fn pdf(&self) -> &[u8] {
        &self.pdf
    }

    pub fn source(&self) -> &[u8] {
        &self.source
    }

    /// The name and the bytes of the profile that the author sealed with.
    pub fn profile(&self) -> (&str, &[u8]) {
        (&self.profile.0, &self.profile.1)
    }

    /// The name and the bytes of the theme.
    pub fn theme(&self) -> (&str, &[u8]) {
        (&self.theme.0, &self.theme.1)
    }

    pub fn attachments(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.attachments
    }

    /// The names of the signature files, without the folder.
    pub fn signature_names(&self) -> impl Iterator<Item = &str> {
        self.signatures.keys().map(String::as_str)
    }
}
