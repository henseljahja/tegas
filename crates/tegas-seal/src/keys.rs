//! The list of provider keys, with the times they were seen (SEAL section 8).

use crate::bytes::{b64url, from_b64url, is_issuer, is_mail_domain, is_token_text, is_web_address};
use crate::error::{fail, Code, Result};
use crate::form::{self, object, opt, Reader};
use crate::time;
use crate::token::Algorithm;
use crate::trust::{TrustedList, GOOGLE};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use rsa::BoxedUint;
use sha2::{Digest, Sha256, Sha384, Sha512};
use tegas_core::json::Json;

/// How long before or after it was seen a key is accepted, in seconds.
pub const KEY_MARGIN: i64 = 86400;
/// The largest trusted list, key list or provider document.
pub const MAX_LIST: usize = 4_194_304;

/// The hashes that certificates may use. Login tokens only use SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn of(self, bytes: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha256 => Sha256::digest(bytes).to_vec(),
            Hash::Sha384 => Sha384::digest(bytes).to_vec(),
            Hash::Sha512 => Sha512::digest(bytes).to_vec(),
        }
    }
}

/// A public key. Making one checks its rules.
#[derive(Clone, Debug, PartialEq)]
pub enum PublicKey {
    /// `n` without zero bytes at its start. `e` is always 65537.
    Rsa {
        n: Vec<u8>,
        key: Box<rsa::PublicKey>,
    },
    P256(p256::ecdsa::VerifyingKey),
}

const E: [u8; 3] = [1, 0, 1];

impl PublicKey {
    /// 2048 to 4096 bits, without a zero byte at the start.
    pub fn rsa(n: &[u8], e: &[u8]) -> Option<PublicKey> {
        let bits = n.len() * 8 - n.first()?.leading_zeros() as usize;
        if *n.first()? == 0 || !(2048..=4096).contains(&bits) || e != E {
            return None;
        }
        let number = |bytes: &[u8]| BoxedUint::from_be_slice_vartime(bytes);
        let key = rsa::PublicKey::new(number(n), number(e)).ok()?;
        Some(PublicKey::Rsa {
            n: n.to_vec(),
            key: Box::new(key),
        })
    }

    pub fn p256(x: &[u8], y: &[u8]) -> Option<PublicKey> {
        if x.len() != 32 || y.len() != 32 {
            return None;
        }
        PublicKey::p256_point(&[&[4], x, y].concat())
    }

    /// An uncompressed point.
    pub(crate) fn p256_point(point: &[u8]) -> Option<PublicKey> {
        if point.len() != 65 || point[0] != 4 {
            return None;
        }
        p256::ecdsa::VerifyingKey::from_sec1_bytes(point)
            .ok()
            .map(PublicKey::P256)
    }

    pub fn algorithm(&self) -> Algorithm {
        match self {
            PublicKey::Rsa { .. } => Algorithm::Rs256,
            PublicKey::P256(_) => Algorithm::Es256,
        }
    }

    /// Checks a token signature: RS256, or ES256 as `r` and `s`.
    pub(crate) fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        match self {
            PublicKey::Rsa { .. } => self.verify_rsa(Hash::Sha256, message, signature),
            PublicKey::P256(key) => p256::ecdsa::Signature::from_slice(signature)
                .is_ok_and(|s| key.verify_prehash(&Sha256::digest(message), &s).is_ok()),
        }
    }

    pub(crate) fn verify_rsa(&self, hash: Hash, message: &[u8], signature: &[u8]) -> bool {
        let PublicKey::Rsa { key, .. } = self else {
            return false;
        };
        let digest = hash.of(message);
        match hash {
            Hash::Sha256 => key.pkcs1v15_verify_prehash::<Sha256>(&digest, signature),
            Hash::Sha384 => key.pkcs1v15_verify_prehash::<Sha384>(&digest, signature),
            Hash::Sha512 => key.pkcs1v15_verify_prehash::<Sha512>(&digest, signature),
        }
        .is_ok()
    }

    /// The members of a JSON web key, without `kid` and `alg`.
    fn members(&self) -> Vec<(String, Json)> {
        let m = |name: &str, bytes: &[u8]| (name.to_string(), Json::str(b64url(bytes)));
        match self {
            PublicKey::Rsa { n, .. } => vec![m("n", n), m("e", &E)],
            PublicKey::P256(key) => {
                let point = key.to_sec1_point(false);
                let bytes = point.as_bytes();
                vec![
                    m("x", bytes.get(1..33).unwrap_or(&[])),
                    m("y", bytes.get(33..).unwrap_or(&[])),
                ]
            }
        }
    }
}

/// Where a key came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeySource {
    /// Fetched from the provider by this program.
    Provider,
    /// From a list that the project publishes.
    Published,
    /// From the list of the company with this mail domain. Such a key counts
    /// only for addresses of that domain, and never for Google.
    Company(String),
}

impl KeySource {
    /// `provider`, `published` or `company:DOMAIN`.
    pub fn name(&self) -> String {
        match self {
            KeySource::Provider => "provider".into(),
            KeySource::Published => "published".into(),
            KeySource::Company(domain) => format!("company:{domain}"),
        }
    }

    fn from_name(name: &str) -> Option<KeySource> {
        match name {
            "provider" => Some(KeySource::Provider),
            "published" => Some(KeySource::Published),
            _ => name
                .strip_prefix("company:")
                .filter(|domain| is_mail_domain(domain))
                .map(|domain| KeySource::Company(domain.into())),
        }
    }

    pub fn shown(&self) -> String {
        match self {
            KeySource::Provider => "key fetched from the provider".into(),
            KeySource::Published => "key from the list of the Tegas project".into(),
            KeySource::Company(domain) => format!("key from the list of {domain}"),
        }
    }

    /// The company, if the key came from one.
    pub(crate) fn company(&self) -> Option<&str> {
        match self {
            KeySource::Company(domain) => Some(domain),
            _ => None,
        }
    }
}

/// Where a list comes from that is joined into the verifier's own. The caller
/// states it. What the list says about itself does not count.
#[derive(Clone, Copy, Debug)]
pub enum KeyListOrigin<'a> {
    /// Another key list of the same person.
    Own,
    /// The list that the Tegas project publishes.
    Published,
    /// A list from the company with this mail domain. It may only hold keys of
    /// providers that `trusted` has for this domain and for no other.
    Company {
        domain: &'a str,
        trusted: &'a TrustedList,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub issuer: String,
    pub kid: String,
    pub key: PublicKey,
    pub first_seen: i64,
    pub last_seen: i64,
    /// The last look before `first_seen`, when the key was not there.
    pub not_seen_at: Option<i64>,
    /// The first look after `last_seen`, when the key was not there.
    pub gone_at: Option<i64>,
    pub source: KeySource,
}

impl Key {
    /// The time in which a login may have used this key.
    pub(crate) fn period(&self) -> (Option<i64>, i64) {
        (
            self.not_seen_at.map(|t| t - KEY_MARGIN),
            self.gone_at.unwrap_or(self.last_seen) + KEY_MARGIN,
        )
    }

    fn to_json(&self) -> Json {
        let mut members = vec![
            ("issuer".to_string(), Json::str(&self.issuer)),
            ("kid".to_string(), Json::str(&self.kid)),
            ("alg".to_string(), Json::str(self.key.algorithm().name())),
        ];
        members.extend(self.key.members());
        let at = |t: Option<i64>| opt(t.map(time::to_text).as_deref());
        for (name, value) in [
            ("first-seen", at(Some(self.first_seen))),
            ("last-seen", at(Some(self.last_seen))),
            ("not-seen-at", at(self.not_seen_at)),
            ("gone-at", at(self.gone_at)),
            ("source", Json::str(self.source.name())),
        ] {
            members.push((name.to_string(), value));
        }
        Json::Object(members)
    }

    fn from_json(json: &Json) -> std::result::Result<Key, String> {
        let mut r = Reader::new(json)?;
        let issuer = r.text("issuer")?.to_string();
        let kid = r.text("kid")?.to_string();
        if !is_issuer(&issuer) || !is_token_text(&kid, 200) {
            return Err("an issuer or key ID is wrong".into());
        }
        let mut part =
            |name: &str| from_b64url(r.text(name)?).ok_or("a key is not base64url".to_string());
        let key = match json.get("alg").and_then(Json::as_str) {
            Some("RS256") => PublicKey::rsa(&part("n")?, &part("e")?),
            Some("ES256") => PublicKey::p256(&part("x")?, &part("y")?),
            _ => return Err(format!("the algorithm of the key `{kid}` is not allowed")),
        }
        .ok_or_else(|| format!("the key `{kid}` is not a usable key"))?;
        r.text("alg")?;
        let mut at = |name: &str| {
            r.text_or_null(name)?
                .map(|t| time::from_text(t).ok_or(format!("`{name}` is not a time")))
                .transpose()
        };
        let needed = "a key has no first or last time";
        let key = Key {
            issuer,
            kid,
            key,
            first_seen: at("first-seen")?.ok_or(needed)?,
            last_seen: at("last-seen")?.ok_or(needed)?,
            not_seen_at: at("not-seen-at")?,
            gone_at: at("gone-at")?,
            source: KeySource::from_name(r.text("source")?)
                .ok_or("the source of a key is not known")?,
        };
        r.end()?;
        if key.first_seen > key.last_seen
            || key.not_seen_at.is_some_and(|t| t >= key.first_seen)
            || key.gone_at.is_some_and(|t| t <= key.last_seen)
        {
            return Err(format!(
                "the times of the key `{}` are not in order",
                key.kid
            ));
        }
        Ok(key)
    }

    fn is(&self, issuer: &str, kid: &str) -> bool {
        self.issuer == issuer && self.kid == kid
    }

    /// Whether this record may confirm an address at `domain`.
    pub(crate) fn speaks_for(&self, domain: &str) -> bool {
        self.source
            .company()
            .is_none_or(|company| company == domain && self.issuer != GOOGLE)
    }

    fn conflict<T>(&self) -> Result<T> {
        fail(
            Code::S6007,
            format!(
                "Two different keys of {} have the ID `{}`. One of the lists is wrong or forged",
                self.issuer, self.kid
            ),
        )
    }
}

/// The source of a record once it is joined from a list of this origin.
fn source_after(origin: KeyListOrigin, source: &KeySource) -> KeySource {
    match (origin, source) {
        (KeyListOrigin::Company { domain, .. }, _) => KeySource::Company(domain.into()),
        // What a company said stays marked, whoever passes it on.
        (KeyListOrigin::Published, KeySource::Provider) => KeySource::Published,
        (_, source) => source.clone(),
    }
}

/// What a look at a provider changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observed {
    pub new: Vec<String>,
    pub gone: Vec<String>,
    /// How many keys in the answer cannot be used here.
    pub skipped: usize,
}

/// The verifier's own list of provider keys. What a company says about a key
/// is kept apart from what the provider itself showed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyList {
    keys: Vec<Key>,
}

impl KeyList {
    pub fn parse(bytes: &[u8]) -> Result<KeyList> {
        let read = || -> std::result::Result<Vec<Key>, String> {
            if bytes.len() > MAX_LIST {
                return Err("it is too large".into());
            }
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            if r.int("key-list-version")? != 1 {
                return Err("its version is not known".into());
            }
            let keys = r
                .list("keys")?
                .iter()
                .map(Key::from_json)
                .collect::<std::result::Result<_, _>>()?;
            r.end()?;
            Ok(keys)
        };
        let keys = read()
            .or_else(|why| fail(Code::S6006, format!("The key list cannot be used: {why}")))?;
        let mut seen = std::collections::HashMap::new();
        let mut records = std::collections::HashSet::new();
        for key in &keys {
            let other = seen.insert((&key.issuer, &key.kid, key.source.company()), &key.key);
            if other.is_some_and(|other| *other != key.key) {
                return key.conflict();
            }
            if !records.insert((&key.issuer, &key.kid, key.source.company())) {
                return fail(
                    Code::S6006,
                    format!("The key list holds the key `{}` twice", key.kid),
                );
            }
        }
        Ok(KeyList { keys })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = object([
            ("key-list-version", Json::num(1)),
            (
                "keys",
                Json::Array(self.keys.iter().map(Key::to_json).collect()),
            ),
        ])
        .to_pretty();
        text.push('\n');
        text.into_bytes()
    }

    pub fn keys(&self) -> &[Key] {
        &self.keys
    }

    /// All records of a key. They hold the same key, from different sources.
    pub(crate) fn records<'a>(
        &'a self,
        issuer: &'a str,
        kid: &'a str,
    ) -> impl Iterator<Item = &'a Key> {
        self.keys.iter().filter(move |k| k.is(issuer, kid))
    }

    /// When this issuer was last looked at. Lists of companies do not count.
    pub fn last_look(&self, issuer: &str) -> Option<i64> {
        self.keys
            .iter()
            .filter(|k| k.issuer == issuer && k.source.company().is_none())
            .map(|k| k.gone_at.unwrap_or(k.last_seen).max(k.last_seen))
            .max()
    }

    /// Adds what the provider's key set shows at the time `now`. The caller
    /// fetched `key_set` over HTTPS from the `jwks_uri` of the issuer.
    pub fn observe(&mut self, issuer: &str, key_set: &[u8], now: i64) -> Result<Observed> {
        if !is_issuer(issuer) || !(0..=time::MAX - KEY_MARGIN).contains(&now) {
            return fail(Code::S6008, "The issuer or the time is wrong");
        }
        let last_look = self.last_look(issuer);
        if last_look.is_some_and(|t| t > now) {
            return fail(
                Code::S6008,
                "The key list was already updated later than now. Check the clock of this computer",
            );
        }
        let (found, skipped) = read_key_set(issuer, key_set)?;
        // Nothing is changed before the whole answer is known to be right.
        for (kid, key) in &found {
            if let Some(old) = self
                .records(issuer, kid)
                .find(|old| old.source.company().is_none() && old.key != *key)
            {
                return old.conflict();
            }
        }
        let mut result = Observed {
            skipped,
            ..Observed::default()
        };
        let own = |k: &&mut Key| k.issuer == issuer && k.source.company().is_none();
        for old in self.keys.iter_mut().filter(own) {
            if found.iter().any(|f| f.0 == old.kid) {
                old.last_seen = now;
                old.gone_at = None;
            } else if old.gone_at.is_none() && now > old.last_seen {
                old.gone_at = Some(now);
                result.gone.push(old.kid.clone());
            }
        }
        for (kid, key) in found {
            if !self
                .records(issuer, &kid)
                .any(|k| k.source.company().is_none())
            {
                result.new.push(kid.clone());
                self.keys.push(Key {
                    issuer: issuer.into(),
                    kid,
                    key,
                    first_seen: now,
                    last_seen: now,
                    not_seen_at: last_look.filter(|t| *t < now),
                    gone_at: None,
                    source: KeySource::Provider,
                });
            }
        }
        Ok(result)
    }

    /// Joins another list into this one (section 8). Nothing changes on an error.
    pub fn join(&mut self, other: &KeyList, origin: KeyListOrigin) -> Result<()> {
        for b in &other.keys {
            if let KeyListOrigin::Company { domain, trusted } = origin {
                if !trusted.is_only_for(&b.issuer, domain) {
                    return fail(
                        Code::S6010,
                        format!(
                            "The key list of {domain} holds a key of {}, which your trusted list does not have for {domain} alone. Fetch the keys of {} from the provider itself",
                            b.issuer, b.issuer
                        ),
                    );
                }
            }
            let source = source_after(origin, &b.source);
            if let Some(a) = self
                .records(&b.issuer, &b.kid)
                .find(|a| a.source.company() == source.company() && a.key != b.key)
            {
                return a.conflict();
            }
        }
        for b in &other.keys {
            let source = source_after(origin, &b.source);
            let Some(a) = self
                .keys
                .iter_mut()
                .find(|a| a.is(&b.issuer, &b.kid) && a.source.company() == source.company())
            else {
                self.keys.push(Key {
                    source,
                    ..b.clone()
                });
                continue;
            };
            a.first_seen = a.first_seen.min(b.first_seen);
            a.last_seen = a.last_seen.max(b.last_seen);
            a.not_seen_at = a
                .not_seen_at
                .into_iter()
                .chain(b.not_seen_at)
                .filter(|t| *t < a.first_seen)
                .max();
            a.gone_at = a
                .gone_at
                .into_iter()
                .chain(b.gone_at)
                .filter(|t| *t > a.last_seen)
                .min();
        }
        Ok(())
    }

    /// The company records whose key is not the one that the provider or the
    /// project has under the same ID: issuer, key ID and company.
    pub fn disputed(&self) -> Vec<(&str, &str, &str)> {
        self.keys
            .iter()
            .filter_map(|k| {
                let company = k.source.company()?;
                self.records(&k.issuer, &k.kid)
                    .any(|other| other.source.company().is_none() && other.key != k.key)
                    .then_some((k.issuer.as_str(), k.kid.as_str(), company))
            })
            .collect()
    }

    /// Removes everything that came from the list of a company. Says how many
    /// keys there were.
    pub fn remove_company(&mut self, domain: &str) -> usize {
        let before = self.keys.len();
        self.keys.retain(|k| k.source.company() != Some(domain));
        before - self.keys.len()
    }
}

/// The usable keys of a JSON web key set, and how many were left out.
fn read_key_set(issuer: &str, bytes: &[u8]) -> Result<(Vec<(String, PublicKey)>, usize)> {
    let bad = |why: &str| {
        fail(
            Code::S6008,
            format!("The key set of {issuer} cannot be used: {why}"),
        )
    };
    if bytes.len() > MAX_LIST {
        return bad("it is too large");
    }
    let json = match form::parse(bytes) {
        Ok(json) => json,
        Err(why) => return bad(&why),
    };
    let Some(Json::Array(list)) = json.get("keys") else {
        return bad("it has no list of keys");
    };
    let mut found: Vec<(String, PublicKey)> = Vec::new();
    let mut skipped = 0;
    for item in list {
        let word = |name: &str| item.get(name).and_then(Json::as_str);
        let part = |name: &str| word(name).and_then(from_b64url);
        let key = match word("kty") {
            Some("RSA") => part("n")
                .zip(part("e"))
                .and_then(|(n, e)| PublicKey::rsa(&n, &e)),
            Some("EC") if word("crv") == Some("P-256") => part("x")
                .zip(part("y"))
                .and_then(|(x, y)| PublicKey::p256(&x, &y)),
            _ => None,
        }
        .filter(|key| {
            let fits =
                |name: &str, want: &str| item.get(name).is_none_or(|v| v.as_str() == Some(want));
            fits("use", "sig") && fits("alg", key.algorithm().name())
        });
        let kid = word("kid").filter(|kid| is_token_text(kid, 200));
        let (Some(key), Some(kid)) = (key, kid) else {
            skipped += 1;
            continue;
        };
        match found.iter().find(|f| f.0 == kid) {
            Some(f) if f.1 != key => {
                return fail(
                    Code::S6007,
                    format!("The key set of {issuer} has two different keys with the ID `{kid}`"),
                )
            }
            Some(_) => {}
            None => found.push((kid.into(), key)),
        }
    }
    if found.is_empty() {
        return bad("it has no RS256 or ES256 key that can be used");
    }
    Ok((found, skipped))
}

/// The addresses of a login provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub authorization_endpoint: String,
    /// Needed for the code flow.
    pub token_endpoint: Option<String>,
    pub jwks_uri: String,
}

/// Where the discovery document of an issuer is.
pub fn discovery_address(issuer: &str) -> String {
    format!(
        "{}/.well-known/openid-configuration",
        issuer.strip_suffix('/').unwrap_or(issuer)
    )
}

/// Reads the discovery document that was fetched for `issuer`.
pub fn read_discovery(issuer: &str, bytes: &[u8]) -> Result<Discovery> {
    let bad = |why: &str| {
        fail(
            Code::S6008,
            format!("The discovery document of {issuer} cannot be used: {why}"),
        )
    };
    if bytes.len() > MAX_LIST {
        return bad("it is too large");
    }
    let json = match form::parse(bytes) {
        Ok(json) => json,
        Err(why) => return bad(&why),
    };
    if json.get("issuer").and_then(Json::as_str) != Some(issuer) {
        return bad("it is for another issuer");
    }
    let address = |name: &str| {
        json.get(name)
            .and_then(Json::as_str)
            .filter(|a| is_web_address(a))
            .map(String::from)
    };
    let (Some(authorization_endpoint), Some(jwks_uri)) =
        (address("authorization_endpoint"), address("jwks_uri"))
    else {
        return bad("an address is missing or does not start with https://");
    };
    let token_endpoint = address("token_endpoint");
    if json.get("token_endpoint").is_some() && token_endpoint.is_none() {
        return bad("the token address does not start with https://");
    }
    Ok(Discovery {
        authorization_endpoint,
        token_endpoint,
        jwks_uri,
    })
}
