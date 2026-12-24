//! A fake OpenID provider, a fake PDF engine, and writers for sealed files,
//! certificates and stamps. They follow `spec/SEAL.md` and do not use the
//! writers of the crate, so that a wrong reading on one side shows.
#![allow(dead_code)]

pub mod certs;
pub mod engine;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::Signer as _;
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use std::sync::OnceLock;
use tegas_seal::*;

/// 2026-12-24T10:00:00Z.
pub const NOW: i64 = 1_798_106_400;
pub const DAY: i64 = 86400;

pub const HANA: &str = "hana@vendor.example";
pub const BUDI: &str = "budi@client.example";
pub const SITI: &str = "siti@bank.example";
/// Too short for a real Gmail address.
pub const ADI: &str = "adi@gmail.com";
pub const CLIENT_ISSUER: &str = "https://login.client.example/realms/staff";
pub const TENANT: &str = "11111111-2222-4333-8444-555555555555";
pub const ENTRA_ISSUER: &str =
    "https://login.microsoftonline.com/11111111-2222-4333-8444-555555555555/v2.0";
pub const SITI_ID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
pub const APP: &str = "tegas-signing";

pub fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn b64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Numbers from a seed, so that the test files are the same on every run.
pub struct Seeded(u64, [u8; 32]);

impl Seeded {
    pub fn new(seed: &str) -> Seeded {
        Seeded(0, sha(seed.as_bytes()))
    }
}

impl rand_core::TryRng for Seeded {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        self.try_next_u64().map(|n| n as u32)
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let mut bytes = [0; 8];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, out: &mut [u8]) -> Result<(), Infallible> {
        for chunk in out.chunks_mut(32) {
            self.0 += 1;
            let block = sha(&[&self.1[..], &self.0.to_le_bytes()].concat());
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        Ok(())
    }
}

impl rand_core::TryCryptoRng for Seeded {}

pub enum SecretKey {
    Rsa(Box<rsa::PrivateKey>),
    Ec(p256::ecdsa::SigningKey),
}

impl SecretKey {
    pub fn rsa(seed: &str) -> SecretKey {
        let key = rsa::PrivateKey::new(&mut Seeded::new(seed), 2048).unwrap();
        SecretKey::Rsa(Box::new(key))
    }

    pub fn ec(seed: &str) -> SecretKey {
        SecretKey::Ec(p256::ecdsa::SigningKey::from_slice(&sha(seed.as_bytes())).unwrap())
    }

    pub fn alg(&self) -> &'static str {
        match self {
            SecretKey::Rsa(_) => "RS256",
            SecretKey::Ec(_) => "ES256",
        }
    }

    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        match self {
            SecretKey::Rsa(key) => key
                .sign(rsa::Pkcs1v15Sign::new::<Sha256>(), &sha(message))
                .unwrap(),
            SecretKey::Ec(key) => {
                let signature: p256::ecdsa::Signature = key.sign(message);
                signature.to_bytes().to_vec()
            }
        }
    }

    /// The public members of a JSON web key.
    pub fn members(&self) -> String {
        match self {
            SecretKey::Rsa(key) => {
                use rsa::traits::PublicKeyParts;
                let n = key.n().to_be_bytes_trimmed_vartime();
                format!(r#""n":"{}","e":"AQAB""#, b64url(&n))
            }
            SecretKey::Ec(key) => {
                let point = key.verifying_key().to_sec1_point(false);
                let bytes = point.as_bytes();
                format!(
                    r#""x":"{}","y":"{}""#,
                    b64url(&bytes[1..33]),
                    b64url(&bytes[33..])
                )
            }
        }
    }

    pub fn jwk(&self, kid: &str) -> String {
        let kind = match self {
            SecretKey::Rsa(_) => r#""kty":"RSA""#,
            SecretKey::Ec(_) => r#""kty":"EC","crv":"P-256""#,
        };
        format!(
            r#"{{{kind},"kid":"{kid}","use":"sig","alg":"{}",{}}}"#,
            self.alg(),
            self.members()
        )
    }
}

/// A login provider with one key.
pub struct Provider {
    pub issuer: &'static str,
    pub kid: &'static str,
    pub key: SecretKey,
}

impl Provider {
    pub fn header(&self) -> String {
        format!(r#"{{"alg":"{}","kid":"{}"}}"#, self.key.alg(), self.kid)
    }

    pub fn token(&self, claims: &str) -> String {
        self.token_with(&self.header(), claims)
    }

    pub fn token_with(&self, header: &str, claims: &str) -> String {
        let signed = format!(
            "{}.{}",
            b64url(header.as_bytes()),
            b64url(claims.as_bytes())
        );
        let signature = b64url(&self.key.sign(signed.as_bytes()));
        format!("{signed}.{signature}")
    }

    pub fn key_set(&self) -> String {
        format!(r#"{{"keys":[{}]}}"#, self.key.jwk(self.kid))
    }
}

pub struct Providers {
    pub google: Provider,
    pub entra: Provider,
    pub client: Provider,
}

pub fn providers() -> &'static Providers {
    static ALL: OnceLock<Providers> = OnceLock::new();
    ALL.get_or_init(|| Providers {
        google: Provider {
            issuer: GOOGLE,
            kid: "google-1",
            key: SecretKey::rsa("fake google key"),
        },
        entra: Provider {
            issuer: ENTRA_ISSUER,
            kid: "entra-1",
            key: SecretKey::rsa("fake entra key"),
        },
        client: Provider {
            issuer: CLIENT_ISSUER,
            kid: "client-1",
            key: SecretKey::ec("fake client key"),
        },
    })
}

/// The claims of a normal login, without the times.
pub fn claims(email: &str, nonce: &str) -> String {
    let who = match email {
        HANA => format!(
            r#""iss":"{GOOGLE}","azp":"{APP}","sub":"1001","hd":"vendor.example","email":"{HANA}","email_verified":true"#
        ),
        ADI => format!(r#""iss":"{GOOGLE}","sub":"1002","email":"{ADI}","email_verified":true"#),
        SITI => {
            format!(r#""iss":"{ENTRA_ISSUER}","sub":"pair-1","oid":"{SITI_ID}","tid":"{TENANT}""#)
        }
        BUDI => {
            format!(r#""iss":"{CLIENT_ISSUER}","sub":"u-7","email":"{BUDI}","email_verified":true"#)
        }
        other => panic!("no login for {other}"),
    };
    format!(r#"{who},"aud":"{APP}","nonce":"{nonce}""#)
}

pub fn with_times(claims: &str, iat: i64) -> String {
    format!(r#"{{{claims},"iat":{iat},"exp":{}}}"#, iat + 3600)
}

pub fn provider_of(email: &str) -> &'static Provider {
    let all = providers();
    match email {
        HANA | ADI => &all.google,
        SITI => &all.entra,
        _ => &all.client,
    }
}

pub fn person(email: &str) -> Person {
    let (name, user_id) = match email {
        HANA => ("Hana", None),
        BUDI => ("Budi", None),
        SITI => ("Siti", Some(SITI_ID.to_string())),
        ADI => ("Adi", None),
        _ => ("Someone", None),
    };
    Person {
        email: email.into(),
        provider: provider_of(email).issuer.into(),
        user_id,
        name: name.into(),
    }
}

pub fn person_json(p: &Person) -> String {
    let id = p
        .user_id
        .as_ref()
        .map_or("null".into(), |id| format!("\"{id}\""));
    format!(
        r#"{{"email":"{}","provider":"{}","user-id":{id},"name":"{}"}}"#,
        p.email, p.provider, p.name
    )
}

/// The trusted list of the person who verifies.
pub fn trusted_json() -> String {
    let entry = |kind: &str, issuer: &str, tenant: &str, domain: &str, claim: &str| {
        let source = if domain == "*" {
            r#"{"kind": "user", "address": null, "sha256": null, "added": "2026-12-01T00:00:00Z"}"#
                .to_string()
        } else {
            format!(
                r#"{{"kind": "company-file", "address": "https://{domain}/.well-known/tegas-company.json", "sha256": "{}", "added": "2026-12-01T00:00:00Z"}}"#,
                hex(&sha(domain.as_bytes()))
            )
        };
        format!(
            "    {{\"kind\": \"{kind}\", \"issuer\": \"{issuer}\", \"tenant\": {tenant}, \"client-ids\": [\"{APP}\"], \"domains\": [\"{domain}\"], \"user-id-claim\": \"{claim}\",\n     \"source\": {source}}}"
        )
    };
    format!(
        "{{\n  \"trusted-list-version\": 1,\n  \"entries\": [\n{},\n{},\n{}\n  ]\n}}\n",
        entry("google", GOOGLE, "null", "*", "sub"),
        entry("oidc", CLIENT_ISSUER, "null", "client.example", "sub"),
        entry(
            "entra",
            ENTRA_ISSUER,
            &format!("\"{TENANT}\""),
            "bank.example",
            "oid"
        ),
    )
}

pub fn trusted() -> TrustedList {
    TrustedList::parse(trusted_json().as_bytes()).unwrap()
}

/// The key list, with each key seen from 1 December until `NOW`.
pub fn keys_json() -> String {
    let all = providers();
    let entries: Vec<String> = [&all.google, &all.entra, &all.client]
        .iter()
        .map(|p| {
            format!(
                "    {{\"issuer\": \"{}\", \"kid\": \"{}\", \"alg\": \"{}\", {},\n     \"first-seen\": \"2026-12-01T00:00:00Z\", \"last-seen\": \"2026-12-24T10:00:00Z\", \"not-seen-at\": null, \"gone-at\": null, \"source\": \"provider\"}}",
                p.issuer,
                p.kid,
                p.key.alg(),
                p.key.members().replace("\":\"", "\": \"").replace(",\"", ", \"")
            )
        })
        .collect();
    format!(
        "{{\n  \"key-list-version\": 1,\n  \"keys\": [\n{}\n  ]\n}}\n",
        entries.join(",\n")
    )
}

pub fn keys() -> KeyList {
    KeyList::parse(keys_json().as_bytes()).unwrap()
}

/// `len8(label) label len8(a) a ...`
pub fn frame(label: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut put = |bytes: &[u8]| {
        out.extend_from_slice(&u64::try_from(bytes.len()).unwrap().to_be_bytes());
        out.extend_from_slice(bytes);
    };
    put(label.as_bytes());
    parts.iter().for_each(|p| put(p));
    out
}

pub fn nonce(public_key: &[u8], salt: &[u8], record: &str) -> String {
    b64url(&sha(&frame(
        "tegas-login-v1-preview",
        &[public_key, salt, record.as_bytes()],
    )))
}

pub fn record_json(statement: &str, role: &str, reason: Option<&str>) -> String {
    let rest = match reason {
        None => r#""decision":"sign","reason":null"#.to_string(),
        Some(reason) => format!(r#""decision":"reject","reason":"{reason}""#),
    };
    format!(r#"{{"record-version":"1-preview","statement":"{statement}","role":"{role}",{rest}}}"#)
}

pub const TYPE: &str = "application/vnd.tegas.signature.v1-preview+json";

/// A signature file built by hand. Each part can be replaced before `bytes`.
pub struct Sig {
    pub record: String,
    pub key: ed25519_dalek::SigningKey,
    pub salt: [u8; 32],
    pub signature: Vec<u8>,
    pub token: String,
    pub timestamp: Option<Vec<u8>>,
}

impl Sig {
    /// Signs `record`. `token` gets the nonce and gives the ID token.
    pub fn new(seed: &str, record: String, token: impl Fn(&str) -> String) -> Sig {
        let key = ed25519_dalek::SigningKey::from_bytes(&sha(format!("key {seed}").as_bytes()));
        let salt = sha(format!("salt {seed}").as_bytes());
        let pae = format!("DSSEv1 {} {TYPE} {} {record}", TYPE.len(), record.len());
        let nonce = nonce(key.verifying_key().as_bytes(), &salt, &record);
        Sig {
            signature: key.sign(pae.as_bytes()).to_bytes().to_vec(),
            token: token(&nonce),
            record,
            key,
            salt,
            timestamp: None,
        }
    }

    pub fn stamped_hash(&self) -> [u8; 32] {
        sha(&frame(
            "tegas-timestamp-v1-preview",
            &[&self.signature, self.token.as_bytes()],
        ))
    }

    pub fn bytes(&self) -> Vec<u8> {
        let stamp = self
            .timestamp
            .as_ref()
            .map_or("null".into(), |t| format!("\"{}\"", b64(t)));
        format!(
            r#"{{"envelope":{{"payloadType":"{TYPE}","payload":"{}","signatures":[{{"sig":"{}"}}]}},"login":{{"public-key":"{}","salt":"{}","token":"{}"}},"timestamp":{stamp}}}"#,
            b64(self.record.as_bytes()),
            b64(&self.signature),
            b64(self.key.verifying_key().as_bytes()),
            b64(&self.salt),
            self.token
        )
        .into_bytes()
    }
}

/// Text for a JSON string with every control character escaped.
pub fn json_text(text: &str) -> String {
    let mut out = String::new();
    for c in escape(text).chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The files of a sealed file, in the order they are written.
#[derive(Clone)]
pub struct Files(pub Vec<(String, Vec<u8>)>);

pub const SOURCE: &str = "---\nformat: 1\nprofile: site-note@1.0\ntitle: Gate check\n---\n\n## Result\n\nThe gate opens in [3]{count} seconds. See [gate-01.txt]{evidence}.\n";
pub const PROFILE: &str = r#"{
  "profile-format": 1,
  "rule-set": 1,
  "name": "site-note",
  "version": "1.0",
  "title": "Site note",
  "untagged-total": "error",
  "rules": [
    { "kind": "required", "section": "result" }
  ]
}
"#;

pub fn theme() -> &'static [u8] {
    tegas_theme::builtin_theme(tegas_theme::DEFAULT_THEME).unwrap()
}

pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// What a statement says besides its files.
#[derive(Clone)]
pub struct Says {
    pub title: String,
    pub version: String,
    pub previous: Option<String>,
    pub author: Person,
    pub signers: Vec<Person>,
    pub engine: String,
}

impl Says {
    pub fn new(signers: &[&str]) -> Says {
        Says {
            title: "Gate check".into(),
            version: "1".into(),
            previous: None,
            author: person(HANA),
            signers: signers.iter().map(|s| person(s)).collect(),
            engine: engine::VERSION.into(),
        }
    }
}

impl Files {
    /// A document with its PDF, and a statement that fits.
    pub fn build(source: &str, profile: (&str, &[u8]), theme: (&str, &[u8]), says: &Says) -> Files {
        let attachments = vec![("gate-01.txt".to_string(), b"gate log, 3 seconds\n".to_vec())];
        let input = RenderInput {
            source: source.as_bytes(),
            profile_id: profile.0,
            profile: profile.1,
            theme_id: theme.0,
            theme: theme.1,
            attachments: &attachments.iter().cloned().collect(),
        };
        let pdf = engine::FakeEngine::default().render(&input).unwrap();
        let mut files = Files(vec![
            ("document.tegas".into(), source.into()),
            ("document.pdf".into(), pdf),
            (format!("profile/{}.json", profile.0), profile.1.to_vec()),
            (format!("theme/{}.json", theme.0), theme.1.to_vec()),
        ]);
        for (name, bytes) in attachments {
            files.0.push((format!("attachments/{name}"), bytes));
        }
        files.state(says);
        files
    }

    pub fn normal(signers: &[&str]) -> Files {
        Files::build(
            SOURCE,
            ("site-note@1.0", PROFILE.as_bytes()),
            ("straventa@1.0", theme()),
            &Says::new(signers),
        )
    }

    /// Writes a new statement for the files as they are, and drops signatures.
    pub fn state(&mut self, says: &Says) {
        self.0
            .retain(|f| f.0 != "statement.json" && !f.0.starts_with("signatures/"));
        let list: Vec<String> = self
            .0
            .iter()
            .map(|(name, bytes)| {
                format!(
                    r#"{{"name":"{name}","size":{},"sha256":"{}"}}"#,
                    bytes.len(),
                    hex(&sha(bytes))
                )
            })
            .collect();
        let id = |folder: &str| {
            self.0
                .iter()
                .find_map(|f| f.0.strip_prefix(folder)?.strip_suffix(".json"))
                .unwrap()
        };
        let signers: Vec<String> = says.signers.iter().map(person_json).collect();
        let statement = format!(
            r#"{{"statement-version":"1-preview","algorithms":{{"hash":"SHA-256","signature":"Ed25519","envelope":"DSSEv1","tokens":["RS256","ES256"]}},"files":[{}],"profile":"{}","theme":"{}","title":"{}","document-version":{},"previous":{},"author":{},"signers":[{}],"engine":"{}"}}"#,
            list.join(","),
            id("profile/"),
            id("theme/"),
            escape(&says.title),
            says.version,
            says.previous
                .as_ref()
                .map_or("null".into(), |p| format!("\"{p}\"")),
            person_json(&says.author),
            signers.join(","),
            says.engine
        );
        self.0
            .insert(0, ("statement.json".into(), statement.into_bytes()));
    }

    pub fn get(&mut self, name: &str) -> &mut Vec<u8> {
        &mut self.0.iter_mut().find(|f| f.0 == name).unwrap().1
    }

    pub fn statement_hash(&self) -> String {
        hex(&sha(&self
            .0
            .iter()
            .find(|f| f.0 == "statement.json")
            .unwrap()
            .1))
    }

    /// Everything of a signature that needs no login: anyone can make this.
    pub fn forged(&self, email: &str, reason: Option<&str>) -> Sig {
        self.sig_with(email, reason, |nonce| {
            format!(
                "{}.{}.{}",
                b64url(br#"{"alg":"RS256","kid":"x"}"#),
                b64url(with_times(&claims(email, nonce), NOW - 60).as_bytes()),
                b64url(&[7; 256])
            )
        })
    }

    /// Adds a signature file under its right name, in the right place.
    pub fn add(&mut self, bytes: Vec<u8>) {
        self.add_as(&hex(&sha(&bytes)), bytes);
    }

    pub fn add_as(&mut self, hash: &str, bytes: Vec<u8>) {
        let first = self
            .0
            .iter()
            .position(|f| f.0.starts_with("signatures/"))
            .unwrap_or(self.0.len());
        self.0.push((format!("signatures/{hash}.json"), bytes));
        self.0[first..].sort();
    }

    pub fn role(email: &str) -> &'static str {
        if email == HANA {
            "author"
        } else {
            "signer"
        }
    }

    /// A normal signature of a person, one minute before `NOW`.
    pub fn sig(&self, email: &str, reason: Option<&str>) -> Sig {
        self.sig_with(email, reason, |nonce| {
            provider_of(email).token(&with_times(&claims(email, nonce), NOW - 60))
        })
    }

    pub fn sig_with(
        &self,
        email: &str,
        reason: Option<&str>,
        token: impl Fn(&str) -> String,
    ) -> Sig {
        let record = record_json(&self.statement_hash(), Files::role(email), reason);
        Sig::new(&format!("{email} {}", reason.unwrap_or("")), record, token)
    }

    pub fn signed(mut self, emails: &[&str]) -> Files {
        for email in emails {
            let bytes = self.sig(email, None).bytes();
            self.add(bytes);
        }
        self
    }

    pub fn zip(&self) -> Vec<u8> {
        zip(&self.0)
    }
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 * (crc & 1));
        }
    }
    !crc
}

/// The exact zip of section 2.1, for any names.
pub fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let mut shared = Vec::new();
        for n in [20u16, 0, 0, 0, 33] {
            shared.extend(n.to_le_bytes());
        }
        for n in [crc32(bytes), bytes.len() as u32, bytes.len() as u32] {
            shared.extend(n.to_le_bytes());
        }
        for n in [name.len() as u16, 0] {
            shared.extend(n.to_le_bytes());
        }
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&shared);
        directory.extend([0; 10]);
        directory.extend((out.len() as u32).to_le_bytes());
        directory.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(shared);
        out.extend(name.as_bytes());
        out.extend(bytes);
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}
