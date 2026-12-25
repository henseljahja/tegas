//! The statement: what everyone signs (SEAL section 3).

use crate::bytes::{is_issuer, is_safe_text, is_sha256, is_token_text, same_email, sha256_hex};
use crate::container::content_row;
use crate::error::{fail, Code, Problem, Result};
use crate::form::{self, object, opt, Reader};
use tegas_core::json::Json;
use tegas_core::value::{self, TypeName};

/// The version of the statement, the record and the output of `verify`.
pub const VERSION: &str = "1-preview";
pub const MAX_SIGNERS: usize = 100;

/// A person as the author named them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub email: String,
    /// The exact issuer address of the login provider.
    pub provider: String,
    /// The permanent user ID at that provider.
    pub user_id: Option<String>,
    /// Entered by the author. No login proves it.
    pub name: String,
}

impl Person {
    /// `None` if all four members are right.
    fn fault(&self) -> Option<String> {
        let who = &self.email;
        if who.len() > 254 || value::check(TypeName::Email, who, None).is_none() {
            return Some(format!("`{who}` is not an email address"));
        }
        if !is_issuer(&self.provider) {
            return Some(format!(
                "The login provider of {who} must be an https:// address: `{}`",
                self.provider
            ));
        }
        if self
            .user_id
            .as_ref()
            .is_some_and(|id| !is_token_text(id, 200))
        {
            return Some(format!(
                "The user ID of {who} has a character that is not allowed"
            ));
        }
        if !is_safe_text(&self.name, 200, false) {
            return Some(format!(
                "The name of {who} is empty, longer than 200 characters or has a hidden character"
            ));
        }
        None
    }

    pub(crate) fn to_json(&self) -> Json {
        object([
            ("email", Json::str(&self.email)),
            ("provider", Json::str(&self.provider)),
            ("user-id", opt(self.user_id.as_deref())),
            ("name", Json::str(&self.name)),
        ])
    }

    pub(crate) fn from_json(json: &Json) -> std::result::Result<Person, String> {
        let mut r = Reader::new(json)?;
        let person = Person {
            email: r.text("email")?.into(),
            provider: r.text("provider")?.into(),
            user_id: r.text_or_null("user-id")?.map(String::from),
            name: r.text("name")?.into(),
        };
        r.end()?;
        Ok(person)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

impl FileEntry {
    pub fn of(name: &str, bytes: &[u8]) -> FileEntry {
        FileEntry {
            name: name.into(),
            size: bytes.len() as u64,
            sha256: sha256_hex(bytes),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Every file but the statement and the signatures, in container order.
    pub files: Vec<FileEntry>,
    pub profile: String,
    pub theme: String,
    pub title: String,
    pub document_version: u64,
    /// The SHA-256 of the statement of the version before.
    pub previous: Option<String>,
    pub author: Person,
    pub signers: Vec<Person>,
    pub engine: String,
}

/// `name@int.int`
pub(crate) fn is_versioned_name(id: &str) -> bool {
    id.len() <= 200
        && id.split_once('@').is_some_and(|(name, version)| {
            value::is_slug(name)
                && version
                    .split_once('.')
                    .is_some_and(|(a, b)| value::is_int(a) && value::is_int(b))
        })
}

/// An engine version as three numbers.
pub(crate) fn engine_parts(version: &str) -> Option<[u32; 3]> {
    let mut parts = version
        .split('.')
        .map(|p| p.parse::<u32>().ok().filter(|n| n.to_string() == p));
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

fn algorithms() -> Json {
    object([
        ("hash", Json::str("SHA-256")),
        ("signature", Json::str("Ed25519")),
        ("envelope", Json::str("DSSEv1")),
        ("tokens", form::texts(&["RS256", "ES256"])),
    ])
}

impl Statement {
    /// The one spelling, whose SHA-256 everyone signs.
    pub fn to_bytes(&self) -> Vec<u8> {
        let files = self
            .files
            .iter()
            .map(|f| {
                object([
                    ("name", Json::str(&f.name)),
                    ("size", Json::Number(f.size.to_string())),
                    ("sha256", Json::str(&f.sha256)),
                ])
            })
            .collect();
        object([
            ("statement-version", Json::str(VERSION)),
            ("algorithms", algorithms()),
            ("files", Json::Array(files)),
            ("profile", Json::str(&self.profile)),
            ("theme", Json::str(&self.theme)),
            ("title", Json::str(&self.title)),
            (
                "document-version",
                Json::Number(self.document_version.to_string()),
            ),
            ("previous", opt(self.previous.as_deref())),
            ("author", self.author.to_json()),
            (
                "signers",
                Json::Array(self.signers.iter().map(Person::to_json).collect()),
            ),
            ("engine", Json::str(&self.engine)),
        ])
        .to_compact()
        .into_bytes()
    }

    pub fn parse(bytes: &[u8]) -> Result<Statement> {
        let wrong = |why: String| {
            Problem::new(
                Code::S2001,
                format!("The statement is not in its one spelling: {why}"),
            )
        };
        let json = form::parse(bytes).map_err(wrong)?;
        let version = json.get("statement-version").and_then(Json::as_str);
        let other = json.get("algorithms").is_some_and(|a| *a != algorithms());
        if version.is_some_and(|v| v != VERSION || other) {
            return fail(
                Code::S2002,
                "This statement version or its algorithms are not known. A newer Tegas may read it",
            );
        }
        let statement = Statement::from_json(&json).map_err(wrong)?;
        if statement.to_bytes() != bytes {
            return Err(wrong("the order, the spaces or the escapes differ".into()));
        }
        statement.check()?;
        Ok(statement)
    }

    fn from_json(json: &Json) -> std::result::Result<Statement, String> {
        let mut r = Reader::new(json)?;
        r.text("statement-version")?;
        r.get("algorithms")?;
        let files = r
            .list("files")?
            .iter()
            .map(|json| {
                let mut r = Reader::new(json)?;
                let file = FileEntry {
                    name: r.text("name")?.into(),
                    size: r.int("size")?,
                    sha256: r.text("sha256")?.into(),
                };
                r.end()?;
                Ok(file)
            })
            .collect::<std::result::Result<_, String>>()?;
        let statement = Statement {
            files,
            profile: r.text("profile")?.into(),
            theme: r.text("theme")?.into(),
            title: r.text("title")?.into(),
            document_version: r.int("document-version")?,
            previous: r.text_or_null("previous")?.map(String::from),
            author: Person::from_json(r.get("author")?)?,
            signers: r
                .list("signers")?
                .iter()
                .map(Person::from_json)
                .collect::<std::result::Result<_, String>>()?,
            engine: r.text("engine")?.into(),
        };
        r.end()?;
        Ok(statement)
    }

    /// The rules of section 3 that need no other file.
    pub(crate) fn check(&self) -> Result<()> {
        let bad = |why: String| fail(Code::S2003, why);
        if let Some(f) = self.files.iter().find(|f| content_row(&f.name).is_none()) {
            return bad(format!(
                "`files` lists a name that a sealed file cannot hold: `{}`",
                f.name
            ));
        }
        // The order of the container, so also no name twice. Nothing else is
        // checked after this (SEAL section 2.2).
        let place = |f: &FileEntry| (content_row(&f.name), f.name.clone());
        if !self.files.windows(2).all(|w| place(&w[0]) < place(&w[1])) {
            return bad("The statement lists its files twice or in another order".into());
        }
        if let Some(f) = self.files.iter().find(|f| !is_sha256(&f.sha256)) {
            return bad(format!("The hash of `{}` is not a SHA-256", f.name));
        }
        if !is_versioned_name(&self.profile) || !is_versioned_name(&self.theme) {
            return bad("The profile or theme is not written as name@1.0".into());
        }
        if !is_safe_text(&self.title, 65536, false) {
            return bad("The title is empty or has a hidden character".into());
        }
        if self.previous.as_ref().is_some_and(|p| !is_sha256(p)) {
            return bad("`previous` is not a SHA-256".into());
        }
        if self.document_version == 0 || (self.document_version == 1) != self.previous.is_none() {
            return bad(
                "Version 1 has no previous version, and every later version names one".into(),
            );
        }
        if engine_parts(&self.engine).is_none() {
            return bad("The engine version is not written as 1.2.3".into());
        }
        if self.signers.is_empty() || self.signers.len() > MAX_SIGNERS {
            return bad(format!("There must be 1 to {MAX_SIGNERS} signers"));
        }
        if let Some(why) = std::iter::once(&self.author)
            .chain(&self.signers)
            .find_map(Person::fault)
        {
            return bad(why);
        }
        for (i, a) in self.signers.iter().enumerate() {
            for b in &self.signers[..i] {
                let same_id =
                    a.user_id.is_some() && a.user_id == b.user_id && a.provider == b.provider;
                if same_email(&a.email, &b.email) || same_id {
                    return fail(
                        Code::S2004,
                        format!("{} and {} are the same signer", b.email, a.email),
                    );
                }
            }
        }
        Ok(())
    }
}
