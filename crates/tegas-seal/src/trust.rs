//! The trusted list and company files (SEAL section 7).

use crate::bytes::{
    is_issuer, is_mail_domain, is_safe_text, is_sha256, is_token_text, is_web_address, sha256_hex,
};
use crate::error::{fail, Code, Problem, Result};
use crate::form::{self, object, opt, texts, Reader};
use crate::keys::MAX_LIST;
use crate::time;
use tegas_core::json::Json;

pub const GOOGLE: &str = "https://accounts.google.com";
const ENTRA: &str = "https://login.microsoftonline.com/";
/// The tenant of personal Microsoft accounts.
const PERSONAL: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
const MAX_COMPANY_FILE: usize = 65536;

/// Nobody can vouch for these. The list can never be complete.
pub const PUBLIC_MAIL_DOMAINS: &[&str] = &[
    "126.com",
    "163.com",
    "aol.com",
    "fastmail.com",
    "gmail.com",
    "gmx.com",
    "gmx.de",
    "gmx.net",
    "googlemail.com",
    "hey.com",
    "hotmail.co.id",
    "hotmail.com",
    "icloud.com",
    "live.com",
    "mac.com",
    "mail.com",
    "mail.ru",
    "me.com",
    "msn.com",
    "outlook.co.id",
    "outlook.com",
    "pm.me",
    "proton.me",
    "protonmail.com",
    "qq.com",
    "rocketmail.com",
    "tutanota.com",
    "web.de",
    "yahoo.co.id",
    "yahoo.co.uk",
    "yahoo.com",
    "yandex.com",
    "yandex.ru",
    "ymail.com",
    "zoho.com",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Google,
    Entra,
    /// Okta, Keycloak and any other OpenID Connect provider.
    Oidc,
}

impl ProviderKind {
    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::Google => "google",
            ProviderKind::Entra => "entra",
            ProviderKind::Oidc => "oidc",
        }
    }
}

/// Where an entry came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    BuiltIn,
    /// Fetched from the fixed address of its domain.
    CompanyFile {
        address: String,
        sha256: String,
    },
    /// Given by hand, after its fingerprint was confirmed another way.
    Imported {
        address: String,
        sha256: String,
    },
    User,
}

impl Source {
    fn name(&self) -> &'static str {
        match self {
            Source::BuiltIn => "built-in",
            Source::CompanyFile { .. } => "company-file",
            Source::Imported { .. } => "imported",
            Source::User => "user",
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Source::BuiltIn => "built into Tegas".into(),
            Source::CompanyFile { address, .. } => format!("company file from {address}"),
            Source::Imported { address, sha256 } => {
                format!("imported company file of {address}, fingerprint {sha256}")
            }
            Source::User => "added by hand".into(),
        }
    }
}

/// Which logins count, for which email domains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: ProviderKind,
    pub issuer: String,
    /// Only for Entra.
    pub tenant: Option<String>,
    /// The accepted app registrations.
    pub client_ids: Vec<String>,
    /// `*` is only allowed for Google.
    pub domains: Vec<String>,
    /// The token field that identifies a person.
    pub user_id_claim: String,
    pub source: Source,
    /// When it was added, in Unix seconds.
    pub added: i64,
}

fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

fn is_public(domain: &str) -> bool {
    PUBLIC_MAIL_DOMAINS.contains(&domain)
}

impl Entry {
    pub(crate) fn covers(&self, domain: &str) -> bool {
        self.domains.iter().any(|d| d == "*" || d == domain)
    }

    /// The rules of section 7.1. The text says what is wrong.
    fn fault(&self) -> Option<String> {
        let issuer = &self.issuer;
        if !is_issuer(issuer) {
            return Some(format!("`{issuer}` is not an https:// issuer address"));
        }
        let google = self.kind == ProviderKind::Google;
        let entra = self.kind == ProviderKind::Entra;
        if google != (issuer == GOOGLE) || entra != issuer.starts_with(ENTRA) {
            return Some(format!(
                "the kind `{}` does not fit {issuer}",
                self.kind.name()
            ));
        }
        if entra {
            let tenant = self.tenant.as_deref().unwrap_or("");
            if !is_guid(tenant) || *issuer != format!("{ENTRA}{tenant}/v2.0") {
                return Some(format!(
                    "a Microsoft entry needs the tenant ID, and the issuer {ENTRA}TENANT/v2.0"
                ));
            }
            if tenant == PERSONAL {
                return Some("personal Microsoft accounts are not allowed".into());
            }
        } else if self.tenant.is_some() {
            return Some("only a Microsoft entry has a tenant".into());
        }
        let ids = self.client_ids.len();
        if ids > 20
            || (ids == 0 && self.source != Source::BuiltIn)
            || !self.client_ids.iter().all(|id| is_token_text(id, 200))
        {
            return Some("an entry needs 1 to 20 client IDs without spaces".into());
        }
        let claim_fits = match self.kind {
            ProviderKind::Google => self.user_id_claim == "sub",
            ProviderKind::Entra => self.user_id_claim == "oid",
            ProviderKind::Oidc => {
                (1..=64).contains(&self.user_id_claim.len())
                    && self
                        .user_id_claim
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.:/".contains(&b))
            }
        };
        if !claim_fits {
            return Some("the user ID field does not fit the kind".into());
        }
        let any = self.domains == ["*"];
        if self.domains.is_empty()
            || !(any && google || self.domains.iter().all(|d| is_mail_domain(d)))
        {
            return Some("an entry needs the email domains that it may vouch for".into());
        }
        None
    }

    /// Checks an entry that did not come from a company file.
    fn check(&self) -> Result<()> {
        if let Some(why) = self.fault() {
            return fail(
                Code::S6005,
                format!("An entry of the trusted list is wrong: {why}"),
            );
        }
        match self.domains.iter().find(|d| is_public(d)) {
            Some(d) if self.kind != ProviderKind::Google => public_domain(d),
            _ => Ok(()),
        }
    }

    fn to_json(&self) -> Json {
        let (address, sha256) = match &self.source {
            Source::CompanyFile { address, sha256 } | Source::Imported { address, sha256 } => {
                (Some(address.as_str()), Some(sha256.as_str()))
            }
            _ => (None, None),
        };
        object([
            ("kind", Json::str(self.kind.name())),
            ("issuer", Json::str(&self.issuer)),
            ("tenant", opt(self.tenant.as_deref())),
            ("client-ids", texts(&self.client_ids)),
            ("domains", texts(&self.domains)),
            ("user-id-claim", Json::str(&self.user_id_claim)),
            (
                "source",
                object([
                    ("kind", Json::str(self.source.name())),
                    ("address", opt(address)),
                    ("sha256", opt(sha256)),
                    ("added", Json::str(time::to_text(self.added))),
                ]),
            ),
        ])
    }

    fn from_json(json: &Json) -> std::result::Result<Entry, String> {
        let mut r = Reader::new(json)?;
        let mut entry = Entry::common(&mut r)?;
        entry.domains = r.texts("domains")?;
        let mut s = Reader::new(r.get("source")?)?;
        r.end()?;
        let address = s.text_or_null("address")?.map(String::from);
        let sha256 = s.text_or_null("sha256")?.map(String::from);
        entry.source = match (s.text("kind")?, address, sha256) {
            ("built-in", None, None) => Source::BuiltIn,
            ("user", None, None) => Source::User,
            (kind @ ("company-file" | "imported"), Some(address), Some(sha256))
                if is_sha256(&sha256)
                    && matches!(&entry.domains[..], [d] if address == company_file_address(d)) =>
            {
                if kind == "imported" {
                    Source::Imported { address, sha256 }
                } else {
                    Source::CompanyFile { address, sha256 }
                }
            }
            _ => return Err("the source of an entry is wrong".into()),
        };
        entry.added = time::from_text(s.text("added")?).ok_or("`added` is not a time")?;
        s.end()?;
        Ok(entry)
    }

    /// The members that a company file has too.
    fn common(r: &mut Reader) -> std::result::Result<Entry, String> {
        Ok(Entry {
            kind: match r.text("kind")? {
                "google" => ProviderKind::Google,
                "entra" => ProviderKind::Entra,
                "oidc" => ProviderKind::Oidc,
                _ => return Err("the kind of a provider is not known".into()),
            },
            issuer: r.text("issuer")?.into(),
            tenant: r.text_or_null("tenant")?.map(String::from),
            client_ids: r.texts("client-ids")?,
            user_id_claim: r.text("user-id-claim")?.into(),
            domains: Vec::new(),
            source: Source::User,
            added: 0,
        })
    }
}

fn public_domain<T>(domain: &str) -> Result<T> {
    fail(
        Code::S6003,
        format!("{domain} is a public mail service, so no company can vouch for its addresses. People there sign with Google"),
    )
}

/// The fixed address of the company file of a domain.
pub fn company_file_address(domain: &str) -> String {
    format!("https://{domain}/.well-known/tegas-company.json")
}

/// What a company publishes about its logins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompanyFile {
    pub domain: String,
    pub name: String,
    pub signing_page: Option<String>,
    /// SHA-256 of the file. A person compares it before an import.
    pub fingerprint: String,
    entries: Vec<Entry>,
}

impl CompanyFile {
    /// Reads a file that was fetched from `company_file_address(domain)`,
    /// or that a person wants to import for `domain`.
    pub fn parse(domain: &str, bytes: &[u8]) -> Result<CompanyFile> {
        let read = || -> std::result::Result<CompanyFile, String> {
            if bytes.len() > MAX_COMPANY_FILE {
                return Err("it is too large".into());
            }
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            if r.int("company-file-version")? != 1 {
                return Err("its version is not known".into());
            }
            let file = CompanyFile {
                domain: r.text("domain")?.into(),
                name: r.text("name")?.into(),
                signing_page: r.text_or_null("signing-page")?.map(String::from),
                fingerprint: sha256_hex(bytes),
                entries: r
                    .list("providers")?
                    .iter()
                    .map(|json| {
                        let mut r = Reader::new(json)?;
                        let entry = Entry::common(&mut r)?;
                        r.end()?;
                        Ok(entry)
                    })
                    .collect::<std::result::Result<_, String>>()?,
            };
            r.end()?;
            Ok(file)
        };
        let wrong = |why: String| {
            Problem::new(
                Code::S6001,
                format!("The company file of {domain} cannot be used: {why}"),
            )
        };
        let mut file = read().map_err(wrong)?;
        if !is_mail_domain(&file.domain) {
            return Err(wrong(
                "its domain is not written like client.example".into(),
            ));
        }
        if file.domain != domain {
            return fail(
                Code::S6002,
                format!(
                    "This company file is for {}, but it came from {domain}. A company file counts only for its own domain",
                    file.domain
                ),
            );
        }
        if is_public(domain) {
            return public_domain(domain);
        }
        if !is_safe_text(&file.name, 200, false) {
            return Err(wrong("its name is empty or has a hidden character".into()));
        }
        if file
            .signing_page
            .as_ref()
            .is_some_and(|p| !is_web_address(p))
        {
            return Err(wrong("the signing page is not an https:// address".into()));
        }
        if !(1..=10).contains(&file.entries.len()) {
            return Err(wrong("it must have 1 to 10 providers".into()));
        }
        for i in 0..file.entries.len() {
            file.entries[i].domains = vec![domain.into()];
            if let Some(why) = file.entries[i].fault() {
                return Err(wrong(why));
            }
            if file.entries[..i]
                .iter()
                .any(|e| differs(e, &file.entries[i]))
            {
                return Err(wrong("it names one provider in two ways".into()));
            }
        }
        Ok(file)
    }

    /// The providers, for naming signers.
    pub fn providers(&self) -> impl Iterator<Item = (ProviderKind, &str)> {
        self.entries.iter().map(|e| (e.kind, e.issuer.as_str()))
    }
}

/// The same issuer, but read in another way.
fn differs(a: &Entry, b: &Entry) -> bool {
    a.issuer == b.issuer
        && (a.kind != b.kind || a.tenant != b.tenant || a.user_id_claim != b.user_id_claim)
}

/// The logins that the person who verifies accepts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedList {
    pub(crate) entries: Vec<Entry>,
}

impl TrustedList {
    /// The project's own list. It has no Google registration yet, so it
    /// confirms no login until the user adds one.
    pub fn built_in() -> TrustedList {
        TrustedList {
            entries: vec![Entry {
                kind: ProviderKind::Google,
                issuer: GOOGLE.into(),
                tenant: None,
                client_ids: Vec::new(),
                domains: vec!["*".into()],
                user_id_claim: "sub".into(),
                source: Source::BuiltIn,
                added: 0,
            }],
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<TrustedList> {
        let read = || -> std::result::Result<Vec<Entry>, String> {
            if bytes.len() > MAX_LIST {
                return Err("it is too large".into());
            }
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            if r.int("trusted-list-version")? != 1 {
                return Err("its version is not known".into());
            }
            let entries = r
                .list("entries")?
                .iter()
                .map(Entry::from_json)
                .collect::<std::result::Result<_, _>>()?;
            r.end()?;
            Ok(entries)
        };
        let entries = read().or_else(|why| {
            fail(
                Code::S6005,
                format!("The trusted list cannot be used: {why}"),
            )
        })?;
        for (i, entry) in entries.iter().enumerate() {
            entry.check()?;
            if entries[..i].iter().any(|e| differs(e, entry)) {
                return fail(
                    Code::S6005,
                    format!("The trusted list names {} in two ways", entry.issuer),
                );
            }
        }
        Ok(TrustedList { entries })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = object([
            ("trusted-list-version", Json::num(1)),
            (
                "entries",
                Json::Array(self.entries.iter().map(Entry::to_json).collect()),
            ),
        ])
        .to_pretty();
        text.push('\n');
        text.into_bytes()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether every entry of this issuer is for `domain` alone. Google never
    /// is, because it speaks for every domain.
    pub(crate) fn is_only_for(&self, issuer: &str, domain: &str) -> bool {
        let mut entries = self
            .entries
            .iter()
            .filter(|e| e.issuer == issuer)
            .peekable();
        entries.peek().is_some()
            && entries.all(|e| e.kind != ProviderKind::Google && e.domains == [domain])
    }

    /// Adds an entry that the user typed in.
    pub fn add(&mut self, entry: Entry) -> Result<()> {
        let entry = Entry {
            source: Source::User,
            ..entry
        };
        entry.check()?;
        if self.entries.iter().any(|e| differs(e, &entry)) {
            return conflict(&entry.issuer);
        }
        self.entries.push(entry);
        Ok(())
    }

    /// Adds a company file that this program fetched over HTTPS from
    /// `company_file_address`, without a redirect.
    pub fn add_fetched(&mut self, file: &CompanyFile, now: i64) -> Result<()> {
        self.add_company(
            file,
            Source::CompanyFile {
                address: company_file_address(&file.domain),
                sha256: file.fingerprint.clone(),
            },
            now,
        )
    }

    /// Adds a company file that a person was given another way. `fingerprint`
    /// is what the company said, not what the program computed.
    pub fn add_imported(&mut self, file: &CompanyFile, fingerprint: &str, now: i64) -> Result<()> {
        if fingerprint != file.fingerprint {
            return fail(
                Code::S6009,
                format!(
                    "The fingerprint of this file is {}, not the one that the company gave. Do not use it",
                    file.fingerprint
                ),
            );
        }
        self.add_company(
            file,
            Source::Imported {
                address: company_file_address(&file.domain),
                sha256: file.fingerprint.clone(),
            },
            now,
        )
    }

    fn add_company(&mut self, file: &CompanyFile, source: Source, now: i64) -> Result<()> {
        let of_domain = |e: &&Entry| e.domains.contains(&file.domain);
        if let Some(old) = self.entries.iter().find(of_domain) {
            return match &old.source {
                Source::CompanyFile { sha256, .. } | Source::Imported { sha256, .. }
                    if *sha256 == file.fingerprint =>
                {
                    Ok(())
                }
                _ => conflict(&file.domain),
            };
        }
        for entry in &file.entries {
            if self.entries.iter().any(|e| differs(e, entry)) {
                return conflict(&entry.issuer);
            }
        }
        self.entries
            .extend(file.entries.iter().cloned().map(|entry| Entry {
                source: source.clone(),
                added: now.clamp(0, time::MAX),
                ..entry
            }));
        Ok(())
    }

    /// Removes all entries of a domain. Says how many there were.
    pub fn remove(&mut self, domain: &str) -> usize {
        let before = self.entries.len();
        self.entries
            .retain(|e| !e.domains.iter().any(|d| d == domain));
        before - self.entries.len()
    }
}

fn conflict<T>(what: &str) -> Result<T> {
    fail(
        Code::S6004,
        format!("Your trusted list already has another entry for {what}. Ask the company if it changed, then remove the old entry first"),
    )
}
