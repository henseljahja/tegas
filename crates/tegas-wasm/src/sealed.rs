//! Sealed files: open, sign, merge, verify, seal and finalize (`spec/SEAL.md`).

use js_sys::{Array, Uint8Array};
use sha2::{Digest, Sha256};
use wasm_bindgen::prelude::wasm_bindgen;

use tegas_core::json::Json;
use tegas_seal::{
    Container, Decision, Entry, KeyList, PendingSignature, Person, Problem, ProviderKind,
    Randomness, Role, SignRequest, Source, TrustedList, VerifyOptions,
};

use crate::error;

fn problem(p: Problem) -> String {
    error(Some(p.code.id()), &p.to_string())
}

fn text(value: &str) -> Json {
    Json::str(value)
}

fn object(members: Vec<(&str, Json)>) -> Json {
    Json::Object(members.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn person(p: &Person) -> Vec<(&'static str, Json)> {
    vec![
        ("email", text(&p.email)),
        ("name", text(&p.name)),
        ("provider", text(&p.provider)),
    ]
}

/// What the person who verifies supplies: the trusted list and the keys, as the
/// page keeps them.
struct Lists {
    trusted: TrustedList,
    keys: KeyList,
}

impl Lists {
    fn read(trusted: &str, keys: &str) -> Result<Lists, String> {
        Ok(Lists {
            trusted: trusted_list(trusted)?,
            keys: key_list(keys)?,
        })
    }

    fn options(&self, now: f64) -> VerifyOptions<'_> {
        #[allow(unused_mut)]
        let mut options = VerifyOptions::new(&self.trusted, &self.keys, now as i64);
        #[cfg(feature = "engine")]
        {
            options.renderer = Some(&crate::engine::Engine);
        }
        options
    }
}

/// An empty text is an empty list.
fn trusted_list(text: &str) -> Result<TrustedList, String> {
    let empty = r#"{"trusted-list-version": 1, "entries": []}"#;
    let text = if text.is_empty() { empty } else { text };
    TrustedList::parse(text.as_bytes()).map_err(problem)
}

fn key_list(text: &str) -> Result<KeyList, String> {
    let empty = r#"{"key-list-version": 1, "keys": []}"#;
    let text = if text.is_empty() { empty } else { text };
    KeyList::parse(text.as_bytes()).map_err(problem)
}

fn utf8(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| error(None, "A list is not UTF-8."))
}

/// The list with a registration that the hosting settings or the user give.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn trust_register(
    list: &str,
    kind: &str,
    issuer: &str,
    tenant: Option<String>,
    client_id: &str,
    domain: &str,
    user_id_claim: &str,
) -> Result<String, String> {
    let mut list = trusted_list(list)?;
    let kind = match kind {
        "google" => ProviderKind::Google,
        "entra" => ProviderKind::Entra,
        "oidc" => ProviderKind::Oidc,
        _ => return Err(error(None, "The kind is `google`, `entra` or `oidc`.")),
    };
    list.add(Entry {
        kind,
        issuer: issuer.into(),
        tenant,
        client_ids: vec![client_id.into()],
        domains: vec![domain.into()],
        user_id_claim: user_id_claim.into(),
        source: Source::User,
        added: 0,
    })
    .map_err(problem)?;
    utf8(list.to_bytes())
}

/// The list with a company file that the page fetched from the fixed address
/// of `domain`, over HTTPS and without a redirect.
#[wasm_bindgen]
pub fn trust_company(list: &str, domain: &str, file: &[u8], now: f64) -> Result<String, String> {
    let mut list = trusted_list(list)?;
    let file = tegas_seal::CompanyFile::parse(domain, file).map_err(problem)?;
    list.add_fetched(&file, now as i64).map_err(problem)?;
    utf8(list.to_bytes())
}

#[wasm_bindgen]
pub fn company_file_address(domain: &str) -> String {
    tegas_seal::company_file_address(domain)
}

/// The entries of a trusted list, for the page to show and to choose from.
#[wasm_bindgen]
pub fn trust_entries(list: &str) -> Result<String, String> {
    let list = trusted_list(list)?;
    let entries = list
        .entries()
        .iter()
        .map(|e| {
            object(vec![
                ("issuer", text(&e.issuer)),
                (
                    "domains",
                    Json::Array(e.domains.iter().map(|d| text(d)).collect()),
                ),
            ])
        })
        .collect();
    Ok(Json::Array(entries).to_compact())
}

#[wasm_bindgen]
pub fn discovery_address(issuer: &str) -> String {
    tegas_seal::discovery_address(issuer)
}

#[wasm_bindgen]
pub fn discovery(issuer: &str, document: &[u8]) -> Result<String, String> {
    let found = tegas_seal::read_discovery(issuer, document).map_err(problem)?;
    Ok(object(vec![
        ("authorization", text(&found.authorization_endpoint)),
        (
            "token",
            found.token_endpoint.as_deref().map_or(Json::Null, text),
        ),
        ("keys", text(&found.jwks_uri)),
    ])
    .to_compact())
}

/// The key list after a look at the key set of a provider.
#[wasm_bindgen]
pub fn keys_observe(list: &str, issuer: &str, key_set: &[u8], now: f64) -> Result<String, String> {
    let mut list = key_list(list)?;
    list.observe(issuer, key_set, now as i64).map_err(problem)?;
    utf8(list.to_bytes())
}

/// What a sealed file holds. The states are claims: only `verify` counts.
#[wasm_bindgen]
pub fn open(sealed: &[u8]) -> Result<String, String> {
    let status = tegas_seal::status(sealed).map_err(problem)?;
    let container = Container::open(sealed).map_err(problem)?;
    let statement = container.statement();
    let row = |(p, state): &(Person, tegas_seal::State)| {
        let mut members = person(p);
        members.push(("state", text(state.name())));
        object(members)
    };
    let attachments = container
        .attachments()
        .iter()
        .map(|(name, bytes)| object(vec![("name", text(name)), ("size", Json::num(bytes.len()))]))
        .collect();
    Ok(object(vec![
        ("statement", text(&status.statement)),
        ("title", text(&status.title)),
        ("version", Json::num(statement.document_version as usize)),
        ("author", row(&status.author)),
        (
            "signers",
            Json::Array(status.signers.iter().map(row).collect()),
        ),
        ("broken", Json::num(status.broken.len())),
        ("attachments", Json::Array(attachments)),
    ])
    .to_compact())
}

/// `document.pdf`, `document.tegas` or `attachments/NAME` of a sealed file.
#[wasm_bindgen]
pub fn sealed_file(sealed: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let container = Container::open(sealed).map_err(problem)?;
    let bytes = match name.strip_prefix("attachments/") {
        Some(name) => container.attachments().get(name).map(Vec::as_slice),
        None if name == "document.pdf" => Some(container.pdf()),
        None if name == "document.tegas" => Some(container.source()),
        None => None,
    };
    bytes
        .map(<[u8]>::to_vec)
        .ok_or_else(|| error(None, "The sealed file has no such file."))
}

/// The answer of `verify`, with `exit-code`. Keys and lists are the caller's.
#[wasm_bindgen]
pub fn verify(
    sealed: &[u8],
    trusted: &str,
    keys: &str,
    now: f64,
    final_pdf: Option<Vec<u8>>,
) -> Result<String, String> {
    let lists = Lists::read(trusted, keys)?;
    let report = tegas_seal::verify(
        sealed,
        &VerifyOptions {
            final_pdf: final_pdf.as_deref(),
            ..lists.options(now)
        },
    );
    Ok(report.to_json().to_compact())
}

/// The login to start, and what to keep until it is back.
#[wasm_bindgen(getter_with_clone)]
pub struct Login {
    /// The address to open.
    pub address: String,
    /// Keep it until the login is back, then delete it. It holds no private key.
    pub pending: String,
    /// JSON list of texts to show before the login.
    pub warnings: String,
}

/// Runs every check of SEAL section 5 and gives the login request. `random` is
/// 96 new bytes: salt, `state` and code verifier. `public_key` belongs to a new
/// Ed25519 key that the platform holds. A `reason` means reject.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn prepare(
    sealed: &[u8],
    trusted: &str,
    keys: &str,
    now: f64,
    author: bool,
    email: &str,
    reason: Option<String>,
    public_key: &[u8],
    random: &[u8],
    endpoint: &str,
    redirect: &str,
) -> Result<Login, String> {
    let lists = Lists::read(trusted, keys)?;
    let (Ok(public_key), 96) = (<[u8; 32]>::try_from(public_key), random.len()) else {
        return Err(error(
            None,
            "The key or the random bytes have the wrong length.",
        ));
    };
    let part = |i: usize| <[u8; 32]>::try_from(&random[32 * i..32 * (i + 1)]).unwrap_or_default();
    let prepared = tegas_seal::prepare_held_signature(
        sealed,
        SignRequest {
            role: if author { Role::Author } else { Role::Signer },
            email,
            decision: reason.map_or(Decision::Sign, Decision::Reject),
            client_id: None,
        },
        public_key,
        Randomness {
            key: [0; 32],
            salt: part(0),
            state: part(1),
            code_verifier: part(2),
        },
        &lists.options(now),
    )
    .map_err(problem)?;
    let warnings = prepared.warnings.iter().map(|p| text(&p.to_string()));
    let pending = utf8(prepared.pending.to_secret_bytes().to_vec())?;
    Ok(Login {
        address: prepared.login.address(endpoint, redirect),
        pending,
        warnings: Json::Array(warnings.collect()).to_compact(),
    })
}

fn pending_from(pending: &str) -> Result<PendingSignature, String> {
    PendingSignature::from_secret_bytes(pending.as_bytes()).map_err(problem)
}

/// The bytes that the held key must sign.
#[wasm_bindgen]
pub fn signing_bytes(pending: &str) -> Result<Vec<u8>, String> {
    Ok(pending_from(pending)?.signing_bytes())
}

/// The PKCE verifier, if `state` belongs to this login.
#[wasm_bindgen]
pub fn code_verifier(pending: &str, state: &str) -> Result<String, String> {
    let pending = pending_from(pending)?;
    if !pending.state_fits(state) {
        return Err(error(
            None,
            "The answer belongs to another login. Start again.",
        ));
    }
    Ok(pending.code_verifier())
}

/// Checks the ID token and adds the signature. Gives the new sealed file.
#[wasm_bindgen]
pub fn complete(
    sealed: &[u8],
    pending: &str,
    token: &str,
    signature: &[u8],
    trusted: &str,
    keys: &str,
    now: f64,
) -> Result<Vec<u8>, String> {
    let lists = Lists::read(trusted, keys)?;
    let signature = <[u8; 64]>::try_from(signature)
        .map_err(|_| error(None, "The signature has the wrong length."))?;
    tegas_seal::complete_held_signature(
        sealed,
        pending_from(pending)?,
        token,
        signature,
        &lists.options(now),
    )
    .map(|c| c.sealed)
    .map_err(problem)
}

#[wasm_bindgen(getter_with_clone)]
pub struct Merge {
    pub sealed: Vec<u8>,
    /// JSON list of texts: the signatures that were left out, and why.
    pub left_out: String,
}

/// Joins copies of one sealed file. With lists that hold entries, signatures
/// whose login is not confirmed are left out.
#[wasm_bindgen]
pub fn merge(copies: Array, trusted: &str, keys: &str, now: f64) -> Result<Merge, String> {
    let lists = Lists::read(trusted, keys)?;
    let copies: Vec<Vec<u8>> = copies
        .iter()
        .map(|c| Uint8Array::new(&c).to_vec())
        .collect();
    let copies: Vec<&[u8]> = copies.iter().map(Vec::as_slice).collect();
    let options = lists.options(now);
    let checked = !lists.trusted.entries().is_empty() && !lists.keys.keys().is_empty();
    let merged = tegas_seal::merge(&copies, checked.then_some(&options)).map_err(problem)?;
    let left_out = merged
        .left_out
        .iter()
        .map(|(copy, p)| text(&format!("{}: {p}", copy + 1)))
        .collect();
    Ok(Merge {
        sealed: merged.sealed,
        left_out: Json::Array(left_out).to_compact(),
    })
}

/// Seals a document. `people` is a JSON list, the author first, each with
/// `name`, `email` and `provider`. The author signs next.
#[wasm_bindgen]
pub fn seal(
    source: &[u8],
    names: Vec<String>,
    files: Array,
    people: &str,
) -> Result<Vec<u8>, String> {
    #[cfg(not(feature = "engine"))]
    {
        let _ = (source, names, files, people);
        Err(error(None, "Sealing needs the PDF engine."))
    }
    #[cfg(feature = "engine")]
    {
        let wrong = || {
            error(
                None,
                "Give a name, an email and a login provider for each person.",
            )
        };
        let Ok(Json::Array(list)) = tegas_core::json::parse(people, 4) else {
            return Err(wrong());
        };
        let mut people = list.iter().map(|p| {
            let get = |key: &str| p.get(key).and_then(Json::as_str).map(String::from);
            Some(Person {
                name: get("name")?,
                email: get("email")?,
                provider: get("provider")?,
                user_id: None,
            })
        });
        let author = people.next().flatten().ok_or_else(wrong)?;
        let signers = people.collect::<Option<Vec<_>>>().ok_or_else(wrong)?;
        let attachments: Vec<tegas_seal::Attachment> = names
            .into_iter()
            .zip(files.iter())
            .map(|(name, bytes)| (name, Uint8Array::new(&bytes).to_vec()))
            .collect();
        let themes = |id: &str| tegas_theme::builtin_theme(id).map(<[u8]>::to_vec);
        tegas_seal::seal(
            tegas_seal::SealInput {
                source,
                attachments,
                author,
                signers,
                previous: None,
                profiles: &tegas_core::builtin_profile,
                themes: &themes,
            },
            &crate::engine::Engine,
        )
        .map_err(problem)
    }
}

/// The final PDF of a sealed file that everybody signed.
#[wasm_bindgen]
pub fn finalize(
    sealed: &[u8],
    trusted: &str,
    keys: &str,
    now: f64,
    attach: bool,
) -> Result<Vec<u8>, String> {
    #[cfg(not(feature = "engine"))]
    {
        let _ = (sealed, trusted, keys, now, attach);
        Err(error(None, "Finalizing needs the PDF engine."))
    }
    #[cfg(feature = "engine")]
    {
        let lists = Lists::read(trusted, keys)?;
        tegas_seal::finalize_plan(sealed, attach, &lists.options(now))
            .and_then(|plan| plan.make(&crate::engine::Engine))
            .map_err(problem)
    }
}

/// SHA-256 in hex, to name a saved file.
#[wasm_bindgen]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
