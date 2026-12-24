//! ID tokens: section 6 of `spec/SEAL.md`.

use crate::bytes::{email_domain, from_b64url, same_email};
use crate::error::{fail, Code, Result};
use crate::form;
use crate::keys::{Key, KeyList, KeySource, PublicKey, KEY_MARGIN};
use crate::statement::Person;
use crate::time;
use crate::trust::{Entry, ProviderKind, TrustedList, GOOGLE};
use tegas_core::json::Json;

pub const MAX_TOKEN: usize = 16384;
/// How far two clocks may differ, in seconds.
pub const CLOCK_MARGIN: i64 = 600;
/// The longest life of a token, and the longest wait for a time stamp.
pub const DAY: i64 = 86400;

/// The closed list of algorithms for login tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Rs256,
    Es256,
}

impl Algorithm {
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Rs256 => "RS256",
            Algorithm::Es256 => "ES256",
        }
    }

    pub fn from_name(name: &str) -> Option<Algorithm> {
        match name {
            "RS256" => Some(Algorithm::Rs256),
            "ES256" => Some(Algorithm::Es256),
            _ => None,
        }
    }
}

/// A token that was read, but not trusted yet.
#[derive(Clone, Debug)]
pub struct Token {
    algorithm: Algorithm,
    kid: Option<String>,
    claims: Json,
    /// The bytes that the provider signed.
    signed: Vec<u8>,
    signature: Vec<u8>,
}

/// A login that passed every step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    /// `iat`, the time in the login token.
    pub time: i64,
    pub registration: String,
    /// Who vouches for the address, in words.
    pub vouched_by: String,
    /// Where the entry came from, in words.
    pub source: String,
    /// Where the provider's key came from.
    pub key_source: KeySource,
}

/// What a claim that means yes or no says. Some providers send text.
fn truth(json: &Json) -> Option<bool> {
    match json {
        Json::Bool(b) => Some(*b),
        Json::String(s) => match s.as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        Json::Number(n) => match n.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

impl Token {
    pub fn parse(text: &str) -> Result<Token> {
        let bad = |why: &str| {
            fail(
                Code::S5001,
                format!("The login token cannot be read: {why}"),
            )
        };
        if text.len() > MAX_TOKEN {
            return bad("it is too long");
        }
        let parts: Vec<&str> = text.split('.').collect();
        let [header, claims, signature] = parts[..] else {
            return bad("it does not have three parts");
        };
        let object = |part: &str| {
            from_b64url(part)
                .and_then(|bytes| form::parse(&bytes).ok())
                .filter(|json| matches!(json, Json::Object(_)))
        };
        let (Some(header_json), Some(claims_json), Some(signature_bytes)) =
            (object(header), object(claims), from_b64url(signature))
        else {
            return bad("a part is not base64url, or not a JSON object");
        };
        let word = |name: &str| header_json.get(name).and_then(Json::as_str);
        let name = word("alg").unwrap_or("none");
        let Some(algorithm) = Algorithm::from_name(name) else {
            return fail(
                Code::S5002,
                format!(
                    "The login token uses the algorithm `{}`. Only RS256 and ES256 are allowed",
                    name.escape_default()
                ),
            );
        };
        let typ_fits = header_json
            .get("typ")
            .is_none_or(|t| t.as_str().is_some_and(|t| t.eq_ignore_ascii_case("JWT")));
        if header_json.get("crit").is_some() || !typ_fits {
            return fail(
                Code::S5002,
                "The header of the login token asks for something that is not allowed",
            );
        }
        Ok(Token {
            algorithm,
            kid: word("kid").map(String::from),
            claims: claims_json,
            signed: format!("{header}.{claims}").into_bytes(),
            signature: signature_bytes,
        })
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.claims.get(name).and_then(Json::as_str)
    }

    fn int(&self, name: &str) -> Option<i64> {
        self.claims
            .get(name)
            .and_then(form::int)
            .and_then(|n| i64::try_from(n).ok())
    }

    /// The issuer. Google may leave out `https://`.
    pub fn issuer(&self) -> &str {
        match self.text("iss") {
            Some("accounts.google.com") => GOOGLE,
            other => other.unwrap_or(""),
        }
    }

    pub fn email(&self) -> Option<&str> {
        self.text("email")
    }

    pub fn nonce(&self) -> Option<&String> {
        match self.claims.get("nonce") {
            Some(Json::String(nonce)) => Some(nonce),
            _ => None,
        }
    }

    /// The time in the token.
    pub fn time(&self) -> Option<i64> {
        self.int("iat")
    }

    pub(crate) fn shown_person(&self) -> String {
        self.email()
            .or(self.text("sub"))
            .unwrap_or("Someone without an email")
            .escape_default()
            .to_string()
    }

    /// Step 3: whether this token names the person. Not trusted yet.
    pub(crate) fn is_for(&self, person: &Person) -> bool {
        self.issuer() == person.provider
            && match self.claims.get("email") {
                Some(email) => email
                    .as_str()
                    .is_some_and(|email| same_email(email, &person.email)),
                None => person
                    .user_id
                    .as_deref()
                    .is_some_and(|id| self.text("sub") == Some(id) || self.text("oid") == Some(id)),
            }
    }

    /// The one app that the token was made for.
    fn audience(&self) -> Option<&str> {
        match self.claims.get("aud")? {
            Json::String(aud) => Some(aud),
            Json::Array(list) => match &list[..] {
                [one] => one.as_str(),
                _ => None,
            },
            _ => None,
        }
    }

    /// Steps 5 to 8. `now` is only used to refuse times in the future: a token
    /// is judged at its own signing time.
    pub(crate) fn confirm(
        &self,
        person: &Person,
        trusted: &TrustedList,
        keys: &KeyList,
        now: i64,
    ) -> Result<Login> {
        let entry = self.entry(person, trusted)?;
        let records = self.keys(keys, &email_domain(&person.email))?;
        let key = records[0];
        if !key.key.fits(self.algorithm) {
            return fail(
                Code::S5009,
                format!(
                    "The provider's key `{}` is not for {}",
                    key.kid,
                    self.algorithm.name()
                ),
            );
        }
        if !key.key.verify(&self.signed, &self.signature) {
            return fail(
                Code::S5010,
                format!("{} did not sign this login token", person.provider),
            );
        }
        let time = self.check_times(now)?;
        let in_use = |key: &&&Key| {
            let (start, end) = key.period();
            start.is_none_or(|s| time >= s) && time <= end
        };
        let Some(used) = records.iter().find(in_use) else {
            let end = key.period().1;
            let why = if key.gone_at.is_none() && time > end {
                "Your key list is older than this login. Update it and verify again"
            } else {
                "The provider did not publish this key at that time"
            };
            return fail(
                Code::S5011,
                format!(
                    "The key `{}` was not seen in use at {} (margin {} hours). {why}",
                    key.kid,
                    time::to_text(time),
                    KEY_MARGIN / 3600
                ),
            );
        };
        let vouched_by = self.check_person(person, entry)?;
        Ok(Login {
            time,
            registration: self.audience().unwrap_or("").into(),
            vouched_by,
            source: entry.source.shown(),
            key_source: used.source.clone(),
        })
    }

    fn entry<'a>(&self, person: &Person, trusted: &'a TrustedList) -> Result<&'a Entry> {
        let mut code = Code::S5003;
        for entry in &trusted.entries {
            if entry.issuer != self.issuer() {
                continue;
            }
            if !entry.covers(&email_domain(&person.email)) {
                code = code.max(Code::S5005);
                continue;
            }
            let known = |id: &str| entry.client_ids.iter().any(|c| c == id);
            let azp_fits = self
                .claims
                .get("azp")
                .is_none_or(|azp| azp.as_str().is_some_and(known));
            if self.audience().is_some_and(known) && azp_fits {
                return Ok(entry);
            }
            code = Code::S5006;
        }
        let message = match code {
            Code::S5003 => format!(
                "Your trusted list has no entry for {}. Get the company file of {}",
                person.provider,
                email_domain(&person.email)
            ),
            Code::S5005 => format!(
                "No entry for {} may vouch for addresses at {}",
                person.provider,
                email_domain(&person.email)
            ),
            _ => format!(
                "The login was made for the app `{}`, which is not in your trusted list. It may have been taken from an unrelated sign-in",
                self.audience().unwrap_or("").escape_default()
            ),
        };
        fail(code, message)
    }

    /// The records of the token's key that may speak for `domain`, what the
    /// provider itself showed first. There is at least one.
    fn keys<'a>(&self, keys: &'a KeyList, domain: &str) -> Result<Vec<&'a Key>> {
        let kid = self.kid.as_deref().unwrap_or("");
        let mut records: Vec<&Key> = keys
            .keys()
            .iter()
            .filter(|k| k.issuer == self.issuer() && k.kid == kid && k.speaks_for(domain))
            .collect();
        // What the provider or the project has under this ID is the key. A
        // company cannot put another one beside it.
        if records.iter().any(|k| k.source.company().is_none()) {
            let own: Vec<&Key> = records
                .iter()
                .copied()
                .filter(|k| k.source.company().is_none())
                .collect();
            let key = &own[0].key;
            records.retain(|k| k.key == *key);
        }
        records.sort_by_key(|k| matches!(k.source, KeySource::Company(_)));
        if records.is_empty() {
            return fail(
                Code::S5007,
                format!(
                    "Your key list has no key `{}` of {} that counts for {domain}. Update the list, or get one that covers that time",
                    kid.escape_default(),
                    self.issuer()
                ),
            );
        }
        Ok(records)
    }

    fn check_times(&self, now: i64) -> Result<i64> {
        let bad = |why: &str| fail(Code::S5012, format!("The login token is not usable: {why}"));
        let (Some(iat), Some(exp)) = (self.int("iat"), self.int("exp")) else {
            return bad("it has no times");
        };
        if exp <= iat || exp - iat > DAY {
            return bad("it is not valid for a sensible time");
        }
        if self.claims.get("nbf").is_some()
            && self.int("nbf").is_none_or(|nbf| nbf > iat + CLOCK_MARGIN)
        {
            return bad("it was not valid yet when it was made");
        }
        if iat > now.saturating_add(CLOCK_MARGIN) {
            return bad("its time is in the future. Check the clock of this computer");
        }
        Ok(iat)
    }

    /// When a new signature is made, the token must also be fresh.
    pub(crate) fn check_fresh(&self, asked: i64, now: i64) -> Result<()> {
        let iat = self.check_times(now)?;
        let exp = self.int("exp").unwrap_or(0);
        if iat < asked.saturating_sub(CLOCK_MARGIN) || now > exp.saturating_add(CLOCK_MARGIN) {
            return fail(
                Code::S5012,
                "This login is not from now. Log in again to sign",
            );
        }
        Ok(())
    }

    /// Step 8. Gives who vouches for the address.
    fn check_person(&self, person: &Person, entry: &Entry) -> Result<String> {
        let domain = email_domain(&person.email);
        if entry.kind == ProviderKind::Entra && self.text("tid") != entry.tenant.as_deref() {
            return fail(
                Code::S5008,
                "The login is from another Microsoft organisation than the one in the trusted list",
            );
        }
        if let Some(id) = &person.user_id {
            if self.text(&entry.user_id_claim) != Some(id) {
                return fail(
                    Code::S5015,
                    format!(
                        "The user ID in the login is not the one that the statement gives for {}",
                        person.email
                    ),
                );
            }
        }
        match self.claims.get("email") {
            Some(email) => {
                if !email.as_str().is_some_and(|e| same_email(e, &person.email)) {
                    return fail(
                        Code::S5015,
                        format!("The login is not for {}", person.email),
                    );
                }
            }
            None if entry.kind == ProviderKind::Google || person.user_id.is_none() => {
                return fail(
                    Code::S5016,
                    format!(
                        "The login holds no email. The company must send it, or the statement must give the user ID of {}",
                        person.email
                    ),
                );
            }
            None => {}
        }
        let verified = self.claims.get("email_verified");
        let refused = match entry.kind {
            ProviderKind::Entra => {
                let not_false = |claim: Option<&Json>| claim.is_none_or(|c| truth(c) == Some(true));
                !not_false(verified) || !not_false(self.claims.get("xms_edov"))
            }
            ProviderKind::Google => !is_true(verified),
            ProviderKind::Oidc => self.email().is_some() && !is_true(verified),
        };
        if refused {
            return fail(
                Code::S5013,
                format!(
                    "The provider did not mark {} as a verified address",
                    person.email
                ),
            );
        }
        if entry.kind != ProviderKind::Google {
            return Ok(if person.user_id.is_some() {
                format!("the provider of {domain}, by user ID")
            } else {
                format!("the admin of {domain} vouches for this address")
            });
        }
        if domain == "gmail.com" || domain == "googlemail.com" {
            return Ok("Google".into());
        }
        if self
            .text("hd")
            .is_some_and(|hd| hd.eq_ignore_ascii_case(&domain))
        {
            return Ok(format!("Google, managed by {domain}"));
        }
        fail(
            Code::S5014,
            format!(
                "Email not confirmed by its domain: {domain} does not manage this Google account"
            ),
        )
    }
}

/// `true` or `"true"`.
fn is_true(claim: Option<&Json>) -> bool {
    match claim {
        Some(Json::Bool(b)) => *b,
        Some(Json::String(s)) => s == "true",
        _ => false,
    }
}

impl PublicKey {
    fn fits(&self, algorithm: Algorithm) -> bool {
        self.algorithm() == algorithm
    }
}
