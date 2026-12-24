//! The signed record, the DSSE bytes and the signature file (SEAL section 4).

use crate::bytes::{b64, b64url, frame, from_b64, is_safe_text, is_sha256, sha256, sha256_hex};
use crate::cms;
use crate::error::{fail, Code, Problem, Result};
use crate::form::{self, object, opt, Reader};
use crate::statement::{Person, Statement, VERSION};
use crate::token::{Token, CLOCK_MARGIN, DAY};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use tegas_core::json::Json;

pub const PAYLOAD_TYPE: &str = "application/vnd.tegas.signature.v1-preview+json";
pub const MAX_REASON: usize = 2000;
pub const MAX_TIMESTAMP: usize = 65536;
const LOGIN_LABEL: &str = "tegas-login-v1-preview";
const TIMESTAMP_LABEL: &str = "tegas-timestamp-v1-preview";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Author,
    Signer,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Author => "author",
            Role::Signer => "signer",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Sign,
    /// With the full reason.
    Reject(String),
}

impl Decision {
    pub fn name(&self) -> &'static str {
        match self {
            Decision::Sign => "sign",
            Decision::Reject(_) => "reject",
        }
    }
}

/// What one signature covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// SHA-256 of `statement.json`.
    pub statement: String,
    pub role: Role,
    pub decision: Decision,
}

impl Record {
    pub fn to_bytes(&self) -> Vec<u8> {
        let (decision, reason) = match &self.decision {
            Decision::Sign => ("sign", None),
            Decision::Reject(reason) => ("reject", Some(reason.as_str())),
        };
        object([
            ("record-version", Json::str(VERSION)),
            ("statement", Json::str(&self.statement)),
            ("role", Json::str(self.role.name())),
            ("decision", Json::str(decision)),
            ("reason", opt(reason)),
        ])
        .to_compact()
        .into_bytes()
    }

    /// Checks the rules that a record built by hand could break.
    pub(crate) fn check(&self) -> Result<()> {
        match &self.decision {
            Decision::Reject(_) if self.role == Role::Author => {
                fail(Code::S4003, "An author cannot reject")
            }
            Decision::Reject(reason) if !is_safe_text(reason, MAX_REASON, true) => fail(
                Code::S4003,
                format!("A reject needs a reason of 1 to {MAX_REASON} characters, without hidden characters or spaces at its ends"),
            ),
            _ => Ok(()),
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Record> {
        let read = || -> std::result::Result<Record, String> {
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            if r.text("record-version")? != VERSION {
                return Err("its version is not known".into());
            }
            let statement = r.text("statement")?.to_string();
            let role = match r.text("role")? {
                "author" => Role::Author,
                "signer" => Role::Signer,
                _ => return Err("its role is not known".into()),
            };
            let decision = match (r.text("decision")?, r.text_or_null("reason")?) {
                ("sign", None) => Decision::Sign,
                ("reject", Some(reason)) => Decision::Reject(reason.into()),
                _ => return Err("its decision and reason do not fit".into()),
            };
            r.end()?;
            Ok(Record {
                statement,
                role,
                decision,
            })
        };
        let record = read().or_else(|why| {
            fail(
                Code::S4003,
                format!("The signed record is not allowed: {why}"),
            )
        })?;
        record.check()?;
        if !is_sha256(&record.statement) || record.to_bytes() != bytes {
            return fail(Code::S4003, "The signed record is not in its one spelling");
        }
        Ok(record)
    }
}

/// The bytes that DSSE signs.
pub fn pae(payload_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {payload_type} {} ",
        payload_type.len(),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// The nonce of the login request (section 4.4).
pub fn login_nonce(public_key: &[u8; 32], salt: &[u8; 32], record: &[u8]) -> String {
    b64url(&sha256(&frame(LOGIN_LABEL, &[public_key, salt, record])))
}

/// The hash that a time stamp authority confirms (section 9).
pub fn stamped_hash(signature: &[u8; 64], token: &str) -> [u8; 32] {
    sha256(&frame(TIMESTAMP_LABEL, &[signature, token.as_bytes()]))
}

/// One signature file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureFile {
    pub(crate) payload: Vec<u8>,
    pub(crate) signature: [u8; 64],
    pub(crate) public_key: [u8; 32],
    pub(crate) salt: [u8; 32],
    pub(crate) token: String,
    pub(crate) timestamp: Option<Vec<u8>>,
}

impl SignatureFile {
    pub(crate) fn sign(
        seed: &[u8; 32],
        salt: [u8; 32],
        payload: Vec<u8>,
        token: String,
    ) -> SignatureFile {
        // `SigningKey` clears its memory when it is dropped.
        let key = SigningKey::from_bytes(seed);
        SignatureFile {
            signature: key.sign(&pae(PAYLOAD_TYPE, &payload)).to_bytes(),
            public_key: key.verifying_key().to_bytes(),
            payload,
            salt,
            token,
            timestamp: None,
        }
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        object([
            (
                "envelope",
                object([
                    ("payloadType", Json::str(PAYLOAD_TYPE)),
                    ("payload", Json::str(b64(&self.payload))),
                    (
                        "signatures",
                        Json::Array(vec![object([("sig", Json::str(b64(&self.signature)))])]),
                    ),
                ]),
            ),
            (
                "login",
                object([
                    ("public-key", Json::str(b64(&self.public_key))),
                    ("salt", Json::str(b64(&self.salt))),
                    ("token", Json::str(&self.token)),
                ]),
            ),
            (
                "timestamp",
                opt(self.timestamp.as_ref().map(|t| b64(t)).as_deref()),
            ),
        ])
        .to_compact()
        .into_bytes()
    }

    pub(crate) fn parse(bytes: &[u8]) -> Result<SignatureFile> {
        let read = || -> std::result::Result<SignatureFile, String> {
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            let mut envelope = Reader::new(r.get("envelope")?)?;
            if envelope.text("payloadType")? != PAYLOAD_TYPE {
                return Err("its payload type is not known".into());
            }
            let binary = |text: &str| from_b64(text).ok_or("a base64 text is wrong");
            let payload = binary(envelope.text("payload")?)?;
            let [one] = envelope.list("signatures")? else {
                return Err("there must be exactly one signature".into());
            };
            envelope.end()?;
            let mut one = Reader::new(one)?;
            let signature = binary(one.text("sig")?)?;
            one.end()?;
            let mut login = Reader::new(r.get("login")?)?;
            let public_key = binary(login.text("public-key")?)?;
            let salt = binary(login.text("salt")?)?;
            let token = login.text("token")?.to_string();
            login.end()?;
            let timestamp = r.text_or_null("timestamp")?.map(binary).transpose()?;
            r.end()?;
            if timestamp.as_ref().is_some_and(|t| t.len() > MAX_TIMESTAMP) {
                return Err("its time stamp is too large".into());
            }
            let size = |_| "a key, salt or signature has the wrong length";
            Ok(SignatureFile {
                payload,
                signature: signature.try_into().map_err(size)?,
                public_key: public_key.try_into().map_err(size)?,
                salt: salt.try_into().map_err(size)?,
                token,
                timestamp,
            })
        };
        let file = read().or_else(|why| {
            fail(
                Code::S4001,
                format!("The signature file cannot be used: {why}"),
            )
        })?;
        if file.to_bytes() != bytes {
            return fail(Code::S4001, "The signature file is not in its one spelling");
        }
        Ok(file)
    }

    pub(crate) fn name(&self) -> String {
        sha256_hex(&self.to_bytes())
    }

    pub fn stamped_hash(&self) -> [u8; 32] {
        stamped_hash(&self.signature, &self.token)
    }
}

/// An unbroken signature. Whether its login can be trusted is a separate question.
#[derive(Clone, Debug)]
pub(crate) struct Checked {
    pub file: SignatureFile,
    pub record: Record,
    pub token: Token,
    /// The place in the list of signers. `None` for the author.
    pub signer: Option<usize>,
    /// The time of the time stamp. Its root is not checked yet.
    pub stamped: Option<i64>,
}

impl Checked {
    pub fn person<'a>(&self, statement: &'a Statement) -> &'a Person {
        match self.signer {
            Some(i) => &statement.signers[i],
            None => &statement.author,
        }
    }
}

/// The checks that need no trusted list: S4001 to S4008, S5001 and S5002.
pub(crate) fn check(
    name: &str,
    bytes: &[u8],
    statement: &Statement,
    statement_hash: &str,
) -> Result<Checked> {
    if sha256_hex(bytes) != name {
        return fail(
            Code::S4002,
            "The name of the signature file does not fit its bytes. It was changed",
        );
    }
    let file = SignatureFile::parse(bytes)?;
    let record = Record::parse(&file.payload)?;
    if record.statement != statement_hash {
        return fail(
            Code::S4004,
            "This signature is for another statement, so it says nothing about this document",
        );
    }
    let wrong = || Problem::new(Code::S4005, "The Ed25519 signature is wrong");
    VerifyingKey::from_bytes(&file.public_key)
        .and_then(|key| {
            key.verify_strict(
                &pae(PAYLOAD_TYPE, &file.payload),
                &Signature::from_bytes(&file.signature),
            )
        })
        .map_err(|_| wrong())?;
    let token = Token::parse(&file.token)?;
    let signer = match record.role {
        Role::Author => token.is_for(&statement.author).then_some(None),
        Role::Signer => statement
            .signers
            .iter()
            .position(|p| token.is_for(p))
            .map(Some),
    };
    let Some(signer) = signer else {
        return fail(
            Code::S4007,
            format!(
                "{} logged in at {}, but the statement does not name this person as {}",
                token.shown_person(),
                token.issuer(),
                record.role.name()
            ),
        );
    };
    if token.nonce() != Some(&login_nonce(&file.public_key, &file.salt, &file.payload)) {
        return fail(
            Code::S4006,
            "The login was not made for this signature. It may have been copied from somewhere else",
        );
    }
    let stamped = check_stamp(&file, &token)?;
    Ok(Checked {
        file,
        record,
        token,
        signer,
        stamped,
    })
}

/// Everything about a time stamp but its root.
fn check_stamp(file: &SignatureFile, token: &Token) -> Result<Option<i64>> {
    let Some(stamp) = &file.timestamp else {
        return Ok(None);
    };
    let bad = |why: &str| fail(Code::S4008, format!("The time stamp cannot be used: {why}"));
    match cms::check_timestamp(stamp, &file.stamped_hash(), &[]) {
        Err(why) => bad(why),
        Ok((time, _)) => {
            let fits = token
                .time()
                .is_some_and(|iat| (-CLOCK_MARGIN..=DAY).contains(&(time - iat)));
            if fits {
                Ok(Some(time))
            } else {
                bad("it was not taken right after the login")
            }
        }
    }
}
