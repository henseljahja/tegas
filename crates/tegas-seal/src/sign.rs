//! Seal, sign, reject, merge and finalize (SEAL sections 5, 10 and 11).

use crate::bytes::{b64url, email_domain, percent, same_email, sha256, sha256_hex};
use crate::cms;
use crate::container::{Attachment, Container, MAX_SIGNATURES};
use crate::engine::{PageLine, RenderInput, Renderer, SignaturePage};
use crate::error::{fail, Code, Outcome, Problem, Result};
use crate::form::{self, object, Reader};
use crate::overview::{file_name, Overview, State, Status};
use crate::pdf;
use crate::signature::{self, login_nonce, Decision, Record, Role, SignatureFile};
use crate::statement::{Person, Statement};
use crate::time;
use crate::token::Token;
use crate::trust::{Entry, ProviderKind, TrustedList};
use crate::verify::{self, VerifyOptions};
use std::collections::BTreeMap;
use tegas_core::json::Json;
use tegas_core::value::{self, TypeName};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// What goes into a sealed file.
pub struct SealInput<'a> {
    pub source: &'a [u8],
    pub attachments: Vec<Attachment>,
    pub author: Person,
    pub signers: Vec<Person>,
    /// The sealed file of the version before.
    pub previous: Option<&'a [u8]>,
    /// Gives the bytes of the profile and the theme `name@version`.
    pub profiles: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    pub themes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

/// Makes the file that the author signs first. It holds no signature yet, so
/// it is not sealed yet: go on with `prepare_signature` as the author.
pub fn seal(input: SealInput, renderer: &dyn Renderer) -> Result<Vec<u8>> {
    let mut attachments = BTreeMap::new();
    for (name, bytes) in input.attachments {
        if value::check(TypeName::Evidence, &name, None).is_none() {
            return Err(Problem::new(
                Code::S1005,
                "An attachment needs a plain name such as uat-01.png",
            )
            .at(name.escape_default().to_string()));
        }
        if attachments
            .keys()
            .any(|k: &String| k.eq_ignore_ascii_case(&name))
        {
            return Err(Problem::new(Code::S1006, "Two attachments have this name").at(name));
        }
        attachments.insert(name, bytes);
    }
    let (document_version, previous) = match input.previous {
        None => (1, None),
        Some(bytes) => {
            let old = Container::open(bytes)?;
            if let Some(problem) = old.check_hashes().into_iter().next() {
                return Err(problem);
            }
            (
                old.statement.document_version + 1,
                Some(old.statement_hash()),
            )
        }
    };
    let front = verify::front(input.source);
    let get = |what: &str, id: &str, find: &dyn Fn(&str) -> Option<Vec<u8>>| {
        find(id).ok_or_else(|| {
            Problem::new(
                Code::S3001,
                format!("The {what} `{id}` was not found. Give the file, or name another one"),
            )
        })
    };
    let profile = get("profile", &front.profile, input.profiles)?;
    let theme = get("theme", &front.theme, input.themes)?;
    let mut container = Container {
        statement_bytes: Vec::new(),
        statement: Statement {
            files: Vec::new(),
            profile: front.profile.clone(),
            theme: front.theme.clone(),
            title: front.title,
            document_version,
            previous,
            author: input.author,
            signers: input.signers,
            engine: renderer.version().into(),
        },
        source: input.source.to_vec(),
        pdf: Vec::new(),
        profile: (front.profile, profile),
        theme: (front.theme, theme),
        attachments,
        signatures: BTreeMap::new(),
    };
    // The document first: its messages say more than those of the statement.
    if let Some(problem) = verify::check_document(&container)
        .problems
        .into_iter()
        .next()
    {
        return Err(problem);
    }
    container.statement.check()?;
    container.pdf = render(&container, renderer)?;
    container.statement.files = container.entries();
    container.statement_bytes = container.statement.to_bytes();
    let bytes = container.to_bytes()?;
    // What was written must be readable again, with all limits.
    Container::open(&bytes)?;
    Ok(bytes)
}

pub(crate) fn render(container: &Container, renderer: &dyn Renderer) -> Result<Vec<u8>> {
    renderer
        .render(&RenderInput {
            source: &container.source,
            profile_id: &container.profile.0,
            profile: &container.profile.1,
            theme_id: &container.theme.0,
            theme: &container.theme.1,
            attachments: &container.attachments,
        })
        .or_else(|why| fail(Code::S3009, format!("The PDF could not be made: {why}")))
}

/// Four times 32 random bytes from a secure source, new for each signature.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Randomness {
    pub key: [u8; 32],
    pub salt: [u8; 32],
    pub state: [u8; 32],
    pub code_verifier: [u8; 32],
}

/// Who signs what.
pub struct SignRequest<'a> {
    pub role: Role,
    /// The email in the statement.
    pub email: &'a str,
    pub decision: Decision,
    /// The app registration to use. `None` takes the first in the trusted list.
    pub client_id: Option<&'a str>,
}

/// The values of the login request (section 5.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginRequest {
    pub issuer: String,
    pub client_id: String,
    /// `id_token`, or `code` with PKCE.
    pub response_type: &'static str,
    pub scope: &'static str,
    pub nonce: String,
    /// Compare it with the `state` in the answer.
    pub state: String,
    pub login_hint: String,
    pub prompt: &'static str,
    /// Only for `code`, with the method `S256`.
    pub code_challenge: Option<String>,
}

impl LoginRequest {
    pub fn parameters(&self, redirect_uri: &str) -> Vec<(&'static str, String)> {
        let mut out = vec![
            ("response_type", self.response_type.to_string()),
            ("client_id", self.client_id.clone()),
            ("redirect_uri", redirect_uri.to_string()),
            ("scope", self.scope.to_string()),
            ("nonce", self.nonce.clone()),
            ("state", self.state.clone()),
            ("login_hint", self.login_hint.clone()),
            ("prompt", self.prompt.to_string()),
        ];
        if let Some(challenge) = &self.code_challenge {
            out.push(("code_challenge", challenge.clone()));
            out.push(("code_challenge_method", "S256".into()));
        }
        out
    }

    /// The address to open. `endpoint` comes from the discovery document.
    pub fn address(&self, endpoint: &str, redirect_uri: &str) -> String {
        let query: Vec<String> = self
            .parameters(redirect_uri)
            .iter()
            .map(|(name, value)| format!("{name}={}", percent(value)))
            .collect();
        let mark = if endpoint.contains('?') { '&' } else { '?' };
        format!("{endpoint}{mark}{}", query.join("&"))
    }
}

/// A signature that waits for the login. It holds the throwaway key. Keep it
/// only until the login is back, then delete it.
#[derive(ZeroizeOnDrop)]
pub struct PendingSignature {
    key: [u8; 32],
    salt: [u8; 32],
    code_verifier: [u8; 32],
    #[zeroize(skip)]
    state: String,
    #[zeroize(skip)]
    record: Vec<u8>,
    #[zeroize(skip)]
    email: String,
    #[zeroize(skip)]
    client_id: String,
    #[zeroize(skip)]
    asked: i64,
    /// The platform holds the private key, and `key` is the public key.
    #[zeroize(skip)]
    held: bool,
}

impl PendingSignature {
    /// The PKCE code verifier, for the request to the token endpoint.
    pub fn code_verifier(&self) -> String {
        b64url(&self.code_verifier)
    }

    /// Whether the answer belongs to this login.
    pub fn state_fits(&self, state: &str) -> bool {
        self.state == state
    }

    /// The bytes to sign with a key that the platform holds (section 4.2).
    pub fn signing_bytes(&self) -> Vec<u8> {
        signature::pae(signature::PAYLOAD_TYPE, &self.record)
    }

    /// For the storage of a browser during the redirect. **Holds the key.**
    pub fn to_secret_bytes(&self) -> Zeroizing<Vec<u8>> {
        let part = |bytes: &[u8]| Json::str(b64url(bytes));
        Zeroizing::new(
            object([
                ("key", part(&self.key)),
                ("salt", part(&self.salt)),
                ("code-verifier", part(&self.code_verifier)),
                ("state", Json::str(&self.state)),
                ("record", part(&self.record)),
                ("email", Json::str(&self.email)),
                ("client-id", Json::str(&self.client_id)),
                ("asked", Json::Number(self.asked.to_string())),
                ("held", Json::Bool(self.held)),
            ])
            .to_compact()
            .into_bytes(),
        )
    }

    pub fn from_secret_bytes(bytes: &[u8]) -> Result<PendingSignature> {
        let read = || -> std::result::Result<PendingSignature, String> {
            let json = form::parse(bytes)?;
            let mut r = Reader::new(&json)?;
            let mut part = |name: &str| {
                crate::bytes::from_b64url(r.text(name)?).ok_or_else(|| format!("`{name}` is wrong"))
            };
            let size = |_| "a key has the wrong length".to_string();
            let pending = PendingSignature {
                key: part("key")?.try_into().map_err(size)?,
                salt: part("salt")?.try_into().map_err(size)?,
                code_verifier: part("code-verifier")?.try_into().map_err(size)?,
                record: part("record")?,
                state: r.text("state")?.into(),
                email: r.text("email")?.into(),
                client_id: r.text("client-id")?.into(),
                asked: r.int("asked")? as i64,
                held: matches!(r.get("held")?, Json::Bool(true)),
            };
            r.end()?;
            Ok(pending)
        };
        read().or_else(|why| {
            fail(
                Code::S4001,
                format!("The stored login cannot be used: {why}. Start again"),
            )
        })
    }
}

pub struct Prepared {
    pub login: LoginRequest,
    pub pending: PendingSignature,
    /// Show these before the login. They do not block.
    pub warnings: Vec<Problem>,
}

/// The entry and the registration for the login of a person.
fn registration<'a>(
    trusted: &'a TrustedList,
    person: &Person,
    wanted: Option<&str>,
) -> Result<(&'a Entry, String)> {
    let domain = email_domain(&person.email);
    let mut code = Code::S5003;
    for entry in &trusted.entries {
        if entry.issuer != person.provider {
            continue;
        }
        if !entry.covers(&domain) {
            code = code.max(Code::S5005);
            continue;
        }
        let id = match wanted {
            Some(id) => entry.client_ids.iter().find(|c| *c == id),
            None => entry.client_ids.first(),
        };
        if let Some(id) = id {
            return Ok((entry, id.clone()));
        }
        code = Code::S5006;
    }
    fail(
        code,
        format!(
            "Your trusted list has no app registration at {} for addresses at {domain}. Get the company file of {domain} first",
            person.provider
        ),
    )
}

fn find_person<'a>(statement: &'a Statement, role: Role, email: &str) -> Result<&'a Person> {
    let person = match role {
        Role::Author => Some(&statement.author),
        Role::Signer => statement
            .signers
            .iter()
            .find(|p| same_email(&p.email, email)),
    };
    person
        .filter(|p| same_email(&p.email, email))
        .ok_or_else(|| {
            Problem::new(
                Code::S4007,
                format!(
                    "The statement does not name {} as {}",
                    email.escape_default(),
                    role.name()
                ),
            )
        })
}

fn check_undecided(
    container: &Container,
    overview: &Overview,
    role: Role,
    person: &Person,
) -> Result<()> {
    let signer = match role {
        Role::Author => None,
        Role::Signer => container.statement.signers.iter().position(|p| p == person),
    };
    // An unconfirmed signature in someone's name must not stop them.
    if overview.state(signer) == State::Missing {
        Ok(())
    } else {
        fail(
            Code::S4014,
            format!(
                "{} already made a decision in this copy. Another decision needs a new version",
                person.email
            ),
        )
    }
}

/// Whether a failure is no reason to refuse a new signature.
fn may_go_on(code: Code, role: Role) -> bool {
    matches!(code, Code::S4011 | Code::S4012 | Code::S4013)
        || (Code::S5003..=Code::S5016).contains(&code)
        || (code == Code::S4010 && role == Role::Author)
}

/// Checks the file as section 5 says, and gives the values of the login
/// request. Let the person read the PDF before this.
pub fn prepare_signature(
    sealed: &[u8],
    request: SignRequest,
    random: Randomness,
    options: &VerifyOptions,
) -> Result<Prepared> {
    prepare(sealed, request, random, None, options)
}

/// `prepare_signature` for a throwaway Ed25519 key that the platform made and
/// holds, such as a non-extractable WebCrypto key. `random.key` is not used.
/// Finish with `complete_held_signature`.
pub fn prepare_held_signature(
    sealed: &[u8],
    request: SignRequest,
    public_key: [u8; 32],
    random: Randomness,
    options: &VerifyOptions,
) -> Result<Prepared> {
    prepare(sealed, request, random, Some(public_key), options)
}

fn prepare(
    sealed: &[u8],
    request: SignRequest,
    random: Randomness,
    held: Option<[u8; 32]>,
    options: &VerifyOptions,
) -> Result<Prepared> {
    let container = Container::open(sealed)?;
    let person = find_person(&container.statement, request.role, request.email)?;
    let options = VerifyOptions {
        final_pdf: None,
        ..*options
    };
    let report = verify::verify(sealed, &options);
    // Without the author's key a signer is warned, not refused.
    let author_claimed = Overview::of(&container).state(None) != State::Missing;
    let mut warnings = Vec::new();
    for problem in report.problems {
        if problem.code == Code::S4010 && author_claimed {
            continue;
        }
        if problem.code.outcome() == Outcome::Failed && !may_go_on(problem.code, request.role) {
            return Err(problem);
        }
        // That others still have to sign is normal.
        if !matches!(problem.code, Code::S4010 | Code::S4011) {
            warnings.push(problem);
        }
    }
    // The signature covers every attachment, also one that no reader of the PDF
    // would know of.
    if let Some(known) = &report.sealed {
        for name in &known.unused_attachments {
            warnings.push(
                Problem::new(
                    Code::S4015,
                    format!(
                        "The document does not name the attachment {name}, and your signature covers it too. Open it before you go on"
                    ),
                )
                .at(format!("attachments/{name}")),
            );
        }
    }
    let overview = Overview::confirmed(&container, &options);
    check_undecided(&container, &overview, request.role, person)?;
    let record = Record {
        statement: container.statement_hash(),
        role: request.role,
        decision: request.decision,
    };
    record.check()?;
    let record = record.to_bytes();
    let (entry, client_id) = registration(options.trusted, person, request.client_id)?;

    let public_key = held.unwrap_or_else(|| {
        ed25519_dalek::SigningKey::from_bytes(&random.key)
            .verifying_key()
            .to_bytes()
    });
    let google = entry.kind == ProviderKind::Google;
    let state = b64url(&random.state);
    let login = LoginRequest {
        issuer: entry.issuer.clone(),
        client_id: client_id.clone(),
        response_type: if google { "id_token" } else { "code" },
        scope: if entry.kind == ProviderKind::Entra {
            "openid email profile"
        } else {
            "openid email"
        },
        nonce: login_nonce(&public_key, &random.salt, &record),
        state: state.clone(),
        login_hint: person.email.clone(),
        prompt: if entry.kind == ProviderKind::Oidc {
            "login"
        } else {
            "select_account"
        },
        code_challenge: (!google)
            .then(|| b64url(&sha256(b64url(&random.code_verifier).as_bytes()))),
    };
    Ok(Prepared {
        login,
        pending: PendingSignature {
            key: held.unwrap_or(random.key),
            held: held.is_some(),
            salt: random.salt,
            code_verifier: random.code_verifier,
            state,
            record,
            email: person.email.clone(),
            client_id,
            asked: options.now.clamp(0, time::MAX),
        },
        warnings,
    })
}

#[derive(Debug)]
pub struct Completed {
    /// The sealed file with the new signature.
    pub sealed: Vec<u8>,
    /// The name of the new signature, for `add_timestamp`.
    pub signature: String,
    /// The RFC 3161 request for a time stamp. Using it is optional.
    pub timestamp_request: Vec<u8>,
}

/// Checks the ID token, signs, and deletes the throwaway key.
pub fn complete_signature(
    sealed: &[u8],
    pending: PendingSignature,
    id_token: &str,
    options: &VerifyOptions,
) -> Result<Completed> {
    if pending.held {
        return fail(
            Code::S4005,
            "This login was started with another kind of key. Start again",
        );
    }
    complete(sealed, pending, id_token, None, options)
}

/// `complete_signature` for a held key: `signature` is its Ed25519 signature
/// of `PendingSignature::signing_bytes`.
pub fn complete_held_signature(
    sealed: &[u8],
    pending: PendingSignature,
    id_token: &str,
    signature: [u8; 64],
    options: &VerifyOptions,
) -> Result<Completed> {
    if !pending.held {
        return fail(
            Code::S4005,
            "This login was started with another kind of key. Start again",
        );
    }
    complete(sealed, pending, id_token, Some(signature), options)
}

fn complete(
    sealed: &[u8],
    pending: PendingSignature,
    id_token: &str,
    held: Option<[u8; 64]>,
    options: &VerifyOptions,
) -> Result<Completed> {
    let mut container = Container::open(sealed)?;
    if let Some(problem) = container.check_hashes().into_iter().next() {
        return Err(problem);
    }
    let record = Record::parse(&pending.record)?;
    if record.statement != container.statement_hash() {
        return fail(
            Code::S8001,
            "This is not the document that the login was started for. Start again",
        );
    }
    let person = find_person(&container.statement, record.role, &pending.email)?;
    let overview = Overview::confirmed(&container, options);
    check_undecided(&container, &overview, record.role, person)?;

    let token = Token::parse(id_token)?;
    if !token.is_for(person) {
        return fail(
            Code::S4007,
            format!(
                "You logged in as {}, but this signature is for {}. Log in with the other account",
                token.shown_person(),
                person.email
            ),
        );
    }
    let login = token.confirm(person, options.trusted, options.keys, options.now)?;
    token.check_fresh(pending.asked, options.now)?;
    if login.registration != pending.client_id {
        return fail(Code::S5006, "The login was made for another app");
    }
    let file = match held {
        // `signature::check` below verifies it with the public key.
        Some(signature) => SignatureFile {
            payload: pending.record.clone(),
            signature,
            public_key: pending.key,
            salt: pending.salt,
            token: id_token.into(),
            timestamp: None,
        },
        None => SignatureFile::sign(
            &pending.key,
            pending.salt,
            pending.record.clone(),
            id_token.into(),
        ),
    };
    drop(pending);
    let signature = file.name();
    let bytes = file.to_bytes();
    // This also compares the nonce in the token with the key and the record.
    signature::check(
        &signature,
        &bytes,
        &container.statement,
        &container.statement_hash(),
    )?;
    container.signatures.insert(signature.clone(), bytes);
    Ok(Completed {
        sealed: container.to_bytes()?,
        signature,
        timestamp_request: cms::timestamp_request(&file.stamped_hash()),
    })
}

/// Adds the answer of a time stamp authority to a signature. Do this right
/// after signing, because it changes the name of the signature file. Gives
/// the sealed file and the new name.
pub fn add_timestamp(sealed: &[u8], signature: &str, answer: &[u8]) -> Result<(Vec<u8>, String)> {
    let mut container = Container::open(sealed)?;
    let Some(old) = container.signatures.get(signature) else {
        return fail(Code::S4008, "The sealed file has no such signature");
    };
    let mut file = SignatureFile::parse(old)?;
    let Some(token) = cms::timestamp_answer(answer) else {
        return fail(
            Code::S4008,
            "The time stamp authority refused, or its answer cannot be read",
        );
    };
    file.timestamp = Some(token.to_vec());
    let name = file.name();
    let bytes = file.to_bytes();
    signature::check(
        &name,
        &bytes,
        &container.statement,
        &container.statement_hash(),
    )?;
    container.signatures.remove(signature);
    container.signatures.insert(name.clone(), bytes);
    Ok((container.to_bytes()?, name))
}

/// Who signed, as the file claims. Logins are not checked: only `verify` does
/// that. Show `Status::note` with it.
pub fn status(sealed: &[u8]) -> Result<Status> {
    let container = Container::open(sealed)?;
    if let Some(problem) = container.check_hashes().into_iter().next() {
        return Err(problem);
    }
    Ok(Status::of(&container, &Overview::of(&container), false))
}

#[derive(Debug)]
pub struct Merged {
    pub sealed: Vec<u8>,
    /// Signature files that were left out: the number of the copy, and why.
    pub left_out: Vec<(usize, Problem)>,
    pub status: Status,
}

/// Joins copies of the same sealed document. With `logins`, signatures whose
/// login is not confirmed by its trusted list and keys are left out too. Use
/// that, also with one copy, to clean a file that holds forged signatures.
pub fn merge(copies: &[&[u8]], logins: Option<&VerifyOptions>) -> Result<Merged> {
    let look = |container: &Container| match logins {
        Some(options) => Overview::confirmed(container, options),
        None => Overview::of(container),
    };
    let mut result: Option<Container> = None;
    let mut signatures = BTreeMap::new();
    let mut left_out = Vec::new();
    for (i, bytes) in copies.iter().enumerate() {
        let mut copy = Container::open(bytes)?;
        if let Some(mut problem) = copy.check_hashes().into_iter().next() {
            problem.message = format!("In copy {}: {}", i + 1, problem.message);
            return Err(problem);
        }
        if result
            .as_ref()
            .is_some_and(|r| r.statement_bytes != copy.statement_bytes)
        {
            return fail(
                Code::S8001,
                format!(
                    "Copy {} is of another document or another version. Only copies of the same sealed file can be merged",
                    i + 1
                ),
            );
        }
        let overview = look(&copy);
        left_out.extend(overview.broken.into_iter().map(|p| (i, p)));
        left_out.extend(overview.unconfirmed.into_iter().map(|u| (i, u.problem)));
        for one in overview.good {
            if let Some(bytes) = copy.signatures.remove(&one.name) {
                signatures.insert(one.name, bytes);
            }
        }
        result.get_or_insert(copy);
    }
    let Some(mut container) = result else {
        return fail(Code::S8001, "There is no copy to merge");
    };
    if signatures.len() > MAX_SIGNATURES {
        return fail(
            Code::S1001,
            format!("Together the copies hold more than {MAX_SIGNATURES} signatures. Merge with your trusted list and key list, which leaves out forged ones"),
        );
    }
    container.signatures = signatures;
    let sealed = container.to_bytes()?;
    Ok(Merged {
        sealed,
        left_out,
        status: Status::of(&container, &look(&container), logins.is_some()),
    })
}

/// Everything that the engine needs to make the final PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinalizePlan {
    /// The sealed PDF and the marker. The final PDF starts with it.
    pub base: Vec<u8>,
    pub page: SignaturePage,
    /// The sealed file, if it is attached.
    pub attach: Option<Vec<u8>>,
}

/// The verifier compares these bytes. Change them only together with the engine
/// version (SEAL section 11).
const NOTES: [&str; 3] = [
    "Preview signatures. Do not use them for real sign-offs.",
    "PDF readers do not show these signatures. This PDF is a reading copy. The sealed file is the record.",
    "To check it, run: tegas verify final.pdf report.tegasx",
];

impl FinalizePlan {
    /// Refuses a file in which not everybody signed, because the page says so.
    pub(crate) fn of(
        container: &Container,
        sealed: &[u8],
        engine: &str,
        attach: bool,
    ) -> Result<FinalizePlan> {
        let overview = Overview::of(container);
        if !overview.is_complete(container) {
            return fail(
                Code::S7001,
                "Not everybody signed, or somebody rejected. There is no final PDF of this file",
            );
        }
        let line = |signer: Option<usize>, person: &Person, decision: &str| PageLine {
            name: person.name.clone(),
            email: person.email.clone(),
            provider: person.provider.clone(),
            decision: decision.into(),
            // The earliest, so that the page depends only on the sealed file.
            time: overview
                .by(signer)
                .filter_map(|c| c.checked.token.time())
                .min()
                .map(time::to_text)
                .unwrap_or_default(),
        };
        let statement = &container.statement;
        Ok(FinalizePlan {
            base: [&container.pdf[..], pdf::marker(engine, attach).as_bytes()].concat(),
            page: SignaturePage {
                title: statement.title.clone(),
                statement: container.statement_hash(),
                source: sha256_hex(&container.source),
                engine: engine.into(),
                author: line(None, &statement.author, "Author sealed"),
                signers: statement
                    .signers
                    .iter()
                    .enumerate()
                    .map(|(i, p)| line(Some(i), p, "Signed"))
                    .collect(),
                notes: NOTES.map(String::from).to_vec(),
            },
            attach: attach.then(|| sealed.to_vec()),
        })
    }

    /// Makes the final PDF.
    pub fn make(&self, renderer: &dyn Renderer) -> Result<Vec<u8>> {
        if renderer.version() != self.page.engine {
            return fail(Code::S3009, "The plan was made for another engine version");
        }
        let made = renderer
            .add_signature_page(&self.base, &self.page, self.attach.as_deref())
            .or_else(|why| {
                fail(
                    Code::S3009,
                    format!("The signature page could not be made: {why}"),
                )
            })?;
        if !made.starts_with(&self.base) || made.len() == self.base.len() {
            return fail(Code::S3009, "The engine changed the sealed pages");
        }
        if made.len() > pdf::MAX_FINAL {
            return fail(
                Code::S1001,
                "The final PDF is too large. Finalize without attaching the sealed file",
            );
        }
        Ok(made)
    }
}

/// Plans the final PDF of a sealed file for which `verify` finds no failure.
pub fn finalize_plan(sealed: &[u8], attach: bool, options: &VerifyOptions) -> Result<FinalizePlan> {
    let Some(renderer) = options.renderer else {
        return fail(Code::S7001, "Finalizing needs the PDF engine");
    };
    let container = Container::open(sealed)?;
    let options = VerifyOptions {
        final_pdf: None,
        ..*options
    };
    let report = verify::verify(sealed, &options);
    if let Some(problem) = report
        .problems
        .iter()
        .find(|p| p.code.outcome() == Outcome::Failed)
    {
        return fail(
            Code::S7001,
            format!("The sealed file is not ready to finalize. {problem}"),
        );
    }
    // The page is added by reading `document.pdf`, so only a PDF that this
    // engine made from the source is read.
    if report.pdf_matches_source != "yes" {
        let why = report
            .problems
            .iter()
            .find(|p| p.code.outcome() == Outcome::NotChecked)
            .map_or_else(String::new, |p| format!(" {p}"));
        return fail(
            Code::S7001,
            format!(
                "The PDF was not compared with its source, so no page can be added to it.{why}"
            ),
        );
    }
    FinalizePlan::of(&container, sealed, renderer.version(), attach)
}

/// The name of a signature file inside the container.
pub fn signature_file_name(signature: &str) -> String {
    file_name(signature)
}
