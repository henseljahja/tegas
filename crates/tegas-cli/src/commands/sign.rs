//! `seal`, `sign` and `reject`: the commands that log in.

use std::path::PathBuf;

use tegas_seal::{
    add_timestamp, complete_signature, prepare_signature, Code, Decision, Person, Randomness, Role,
    SealInput, SignRequest, Status, TrustedList, VerifyOptions, GOOGLE, MAX_SEALED,
};

use crate::context::{self, safe, Global, Outcome};
use crate::engine::Engine;
use crate::login::{login, LoginArgs};
use crate::net::{Net, NetArgs};
use crate::state::{self, now};

#[derive(clap::Args)]
pub struct Output {
    /// The sealed file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
    /// Replace the output file if it is there
    #[arg(long)]
    force: bool,
}

#[derive(clap::Args)]
pub struct TimestampArgs {
    /// Ask this time stamp authority (RFC 3161, http or https) to stamp the
    /// signature
    #[arg(long, value_name = "URL")]
    timestamp_url: Option<String>,
}

impl TimestampArgs {
    /// Checked before the login, so that no login is wasted on a wrong
    /// address. Not a value parser of clap: its message repeats the value,
    /// which may hold a password.
    fn check(&self) -> Result<(), String> {
        let Some(url) = &self.timestamp_url else {
            return Ok(());
        };
        // A user part, as in `user:password@host`.
        let user = url
            .split_once("://")
            .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
            .is_some_and(|authority| authority.contains('@'));
        if user {
            return Err(
                "the time stamp address must not hold a user or password: it must need no login"
                    .into(),
            );
        }
        match url.parse::<ureq::http::Uri>() {
            Ok(uri)
                if matches!(uri.scheme_str(), Some("http" | "https")) && uri.host().is_some() =>
            {
                Ok(())
            }
            _ => Err("the time stamp address must be an http:// or https:// address".into()),
        }
    }
}

#[derive(clap::Args)]
pub struct SealArgs {
    /// The document
    file: PathBuf,
    /// You: `Name <email>`, with `,provider=ADDRESS` and `,user-id=ID` if needed
    #[arg(long, value_name = "PERSON")]
    author: String,
    /// A person who must sign, written like --author
    #[arg(long, value_name = "PERSON", required = true)]
    signer: Vec<String>,
    /// The folder of the attached files [default: the folder of the document]
    #[arg(long, value_name = "DIR")]
    attachments: Option<PathBuf>,
    /// The sealed file of the version before
    #[arg(long, value_name = "FILE")]
    previous: Option<PathBuf>,
    #[command(flatten)]
    out: Output,
    #[command(flatten)]
    login: LoginArgs,
    #[command(flatten)]
    net: NetArgs,
    #[command(flatten)]
    time: TimestampArgs,
}

#[derive(clap::Args)]
pub struct SignArgs {
    /// The sealed file
    file: PathBuf,
    /// Your email, as the file names it
    #[arg(long = "as", value_name = "EMAIL")]
    email: String,
    /// Sign as the author [default: as a signer, if the file names you as one]
    #[arg(long)]
    as_author: bool,
    #[command(flatten)]
    out: Output,
    #[command(flatten)]
    login: LoginArgs,
    #[command(flatten)]
    net: NetArgs,
    #[command(flatten)]
    time: TimestampArgs,
}

#[derive(clap::Args)]
pub struct RejectArgs {
    /// The sealed file
    file: PathBuf,
    /// Your email, as the file names it
    #[arg(long = "as", value_name = "EMAIL")]
    email: String,
    /// Why you reject it
    #[arg(long)]
    reason: String,
    #[command(flatten)]
    out: Output,
    #[command(flatten)]
    login: LoginArgs,
    #[command(flatten)]
    net: NetArgs,
    #[command(flatten)]
    time: TimestampArgs,
}

/// `Name <email>[,provider=ADDRESS][,user-id=ID]`.
fn person(text: &str, trusted: &TrustedList) -> Result<Person, String> {
    let wrong = || format!("write a person as `Name <email>`, not `{text}`");
    let (name, rest) = text.split_once('<').ok_or_else(wrong)?;
    let (email, options) = rest.split_once('>').ok_or_else(wrong)?;
    let (mut provider, mut user_id) = (None, None);
    for part in options.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once('=') {
            Some(("provider", value)) => provider = Some(value.to_string()),
            Some(("user-id", value)) => user_id = Some(value.to_string()),
            _ => return Err(wrong()),
        }
    }
    let email = email.trim().to_string();
    // The one company entry for the domain, or else Google.
    let provider = match provider {
        Some(provider) => provider,
        None => {
            let domain = email
                .rsplit_once('@')
                .ok_or_else(wrong)?
                .1
                .to_ascii_lowercase();
            let mut issuers: Vec<&str> = trusted
                .entries()
                .iter()
                .filter(|e| e.domains.contains(&domain))
                .map(|e| e.issuer.as_str())
                .collect();
            issuers.dedup();
            match issuers[..] {
                [] => GOOGLE.to_string(),
                [one] => one.to_string(),
                _ => {
                    return Err(format!(
                        "your trusted list has several login providers for {domain}. Add `,provider=ADDRESS` after {email}"
                    ))
                }
            }
        }
    };
    Ok(Person {
        email,
        provider,
        user_id,
        name: name.trim().to_string(),
    })
}

/// How to get the registration that a login needs.
fn how_to_register(issuer: &str) -> String {
    let kind = if issuer == GOOGLE {
        "In the Google Cloud console, make an OAuth client ID of the type web application, with the redirect address http://localhost:PORT/callback, and use --redirect-host localhost --redirect-port PORT."
    } else {
        "In your login provider, register a public client (code flow with PKCE, no secret) with the redirect address http://127.0.0.1/callback."
    };
    format!(
        "To make a registration: {kind} Use it for Tegas signing only. Then add it with `tegas trust register --issuer {issuer} --domain DOMAIN --client-id ID`, or get the company file with `tegas trust add DOMAIN`. No registration is built into Tegas yet."
    )
}

/// Logs in and adds one signature. Gives the new sealed file.
#[allow(clippy::too_many_arguments)]
fn sign_bytes(
    global: &Global,
    net: &Net,
    args: &LoginArgs,
    sealed: &[u8],
    role: Role,
    email: &str,
    decision: Decision,
    time: &TimestampArgs,
) -> Result<Signed, String> {
    let trusted = global.trusted_list()?;
    let mut keys = global.key_list()?;
    let config = global.config()?;
    let claims: Status = tegas_seal::status(sealed).map_err(|p| p.to_string())?;
    let person = std::iter::once(&claims.author)
        .filter(|_| role == Role::Author)
        .chain(claims.signers.iter().filter(|_| role == Role::Signer))
        .map(|p| &p.0)
        .find(|p| p.email.eq_ignore_ascii_case(email))
        .ok_or_else(|| format!("the file does not name {email} as {}", role.name()))?;
    let known = |issuer: &str| {
        trusted
            .entries()
            .iter()
            .any(|e| e.issuer == issuer && !e.client_ids.is_empty())
    };
    if !known(&person.provider) {
        return Err(format!(
            "your trusted list has no app registration at {}. {}",
            person.provider,
            how_to_register(&person.provider)
        ));
    }
    // Only providers that you trust are asked, never an address that only the
    // file names.
    let mut issuers: Vec<&str> = std::iter::once(&claims.author)
        .chain(&claims.signers)
        .map(|p| p.0.provider.as_str())
        .filter(|i| known(i))
        .collect();
    issuers.sort_unstable();
    issuers.dedup();
    for issuer in &issuers {
        if let Err(why) = net.observe(&mut keys, issuer) {
            eprintln!("warning: {}", safe(&why));
        }
    }

    let mut random = Randomness {
        key: [0; 32],
        salt: [0; 32],
        state: [0; 32],
        code_verifier: [0; 32],
    };
    for bytes in [
        &mut random.key,
        &mut random.salt,
        &mut random.state,
        &mut random.code_verifier,
    ] {
        getrandom::fill(bytes).map_err(|e| format!("no random numbers: {e}"))?;
    }
    context::warn_disputed(&keys);
    let container = tegas_seal::Container::open(sealed).map_err(|p| p.to_string())?;
    let attachments: Vec<&str> = container.attachments().keys().map(String::as_str).collect();
    let attachments = if attachments.is_empty() {
        "none".to_string()
    } else {
        attachments
            .iter()
            .map(|name| safe(name))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let verb = match decision {
        Decision::Sign => "sign",
        Decision::Reject(_) => "REJECT",
    };
    let request = SignRequest {
        role,
        email,
        decision,
        client_id: args.client_id(&config, &person.provider),
    };
    let engine = Engine;
    let mut options = VerifyOptions::new(&trusted, &keys, now());
    options.renderer = Some(&engine);
    let prepared = prepare_signature(sealed, request, random, &options).map_err(|p| {
        if matches!(p.code, Code::S5003 | Code::S5005 | Code::S5006) {
            format!("{p} {}", how_to_register(&person.provider))
        } else {
            p.to_string()
        }
    })?;
    for warning in &prepared.warnings {
        eprintln!("warning: {}", safe(&warning.to_string()));
    }
    eprintln!(
        "You are about to {verb} \"{}\" as {} ({}).\nAuthor: {}. Signers: {}.\nAttachments, all covered by the signature: {attachments}.\nRead document.pdf inside the sealed file first (it is a zip file). Signatures are previews.",
        safe(&claims.title),
        safe(&person.email),
        role.name(),
        safe(&claims.author.0.email),
        safe(
            &claims
                .signers
                .iter()
                .map(|s| s.0.email.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    let discovery = net.discovery(&prepared.login.issuer)?;
    let token = login(
        net,
        &discovery,
        &prepared.login,
        &prepared.pending,
        args,
        &config,
    )?;
    // The provider may have changed its keys during the login.
    if let Err(why) = net.observe(&mut keys, &prepared.login.issuer) {
        eprintln!("warning: {}", safe(&why));
    }
    let options = VerifyOptions::new(&trusted, &keys, now());
    let done = complete_signature(sealed, prepared.pending, &token, &options)
        .map_err(|p| p.to_string())?;
    global.save_keys(&keys)?;
    let Some(url) = &time.timestamp_url else {
        return Ok(Signed {
            sealed: done.sealed,
            stamp_missing: false,
        });
    };
    let stamped = net
        .timestamp(url, &done.timestamp_request)
        .and_then(|answer| {
            add_timestamp(&done.sealed, &done.signature, &answer).map_err(|p| p.to_string())
        });
    Ok(match stamped {
        Ok((sealed, _)) => {
            eprintln!(
                "A time stamp was added. Its root certificate is not checked here: give it to `tegas verify --root-timestamp`."
            );
            Signed {
                sealed,
                stamp_missing: false,
            }
        }
        // The login is done, so the signature is kept.
        Err(why) => {
            eprintln!(
                "warning: NO TIME STAMP was added: {}. The signature is written without one.",
                safe(&why)
            );
            Signed {
                sealed: done.sealed,
                stamp_missing: true,
            }
        }
    })
}

/// A sealed file with a new signature.
struct Signed {
    sealed: Vec<u8>,
    /// A time stamp was asked for and could not be added.
    stamp_missing: bool,
}

fn finished(out: &Output, signed: &Signed) -> Result<Outcome, String> {
    let sealed = &signed.sealed;
    state::write(&out.output, sealed, out.force)?;
    let status = tegas_seal::status(sealed).map_err(|p| p.to_string())?;
    context::print(&format!(
        "Wrote {}. {} of {} signed. Preview signatures: not for real sign-offs.\n{}\n",
        out.output.display(),
        status.signed(),
        status.signers.len(),
        status.note()
    ))?;
    Ok(if signed.stamp_missing {
        Outcome::NotChecked
    } else {
        Outcome::Right
    })
}

pub fn read_sealed(path: &std::path::Path) -> Result<Vec<u8>, String> {
    context::read_limited(path, MAX_SEALED)
}

pub fn seal(args: &SealArgs, global: &Global) -> Result<Outcome, String> {
    args.time.check()?;
    state::may_write(&args.out.output, args.out.force)?;
    let trusted = global.trusted_list()?;
    let author = person(&args.author, &trusted)?;
    let signers = args
        .signer
        .iter()
        .map(|s| person(s, &trusted))
        .collect::<Result<Vec<_>, _>>()?;
    let (source, report, files) =
        super::export::load(global, &args.file, args.attachments.as_deref(), None)?;
    if report.has_errors() {
        eprint!("{}", context::lines(&args.file, &report.diagnostics));
        return Ok(Outcome::Wrong);
    }
    let previous = args.previous.as_deref().map(read_sealed).transpose()?;
    let email = author.email.clone();
    let profiles = |id: &str| global.profile(id);
    let themes = |id: &str| global.theme(id);
    let sealed = tegas_seal::seal(
        SealInput {
            source: &source,
            attachments: files.into_iter().collect(),
            author,
            signers,
            previous: previous.as_deref(),
            profiles: &profiles,
            themes: &themes,
        },
        &Engine,
    )
    .map_err(|p| p.to_string())?;
    let net = Net::new(&args.net)?;
    let signed = sign_bytes(
        global,
        &net,
        &args.login,
        &sealed,
        Role::Author,
        &email,
        Decision::Sign,
        &args.time,
    )?;
    finished(&args.out, &signed)
}

pub fn sign(args: &SignArgs, global: &Global) -> Result<Outcome, String> {
    args.time.check()?;
    state::may_write(&args.out.output, args.out.force)?;
    let sealed = read_sealed(&args.file)?;
    let claims = tegas_seal::status(&sealed).map_err(|p| p.to_string())?;
    let is_signer = claims
        .signers
        .iter()
        .any(|s| s.0.email.eq_ignore_ascii_case(&args.email));
    let role = if args.as_author || !is_signer {
        Role::Author
    } else {
        Role::Signer
    };
    let net = Net::new(&args.net)?;
    let signed = sign_bytes(
        global,
        &net,
        &args.login,
        &sealed,
        role,
        &args.email,
        Decision::Sign,
        &args.time,
    )?;
    finished(&args.out, &signed)
}

pub fn reject(args: &RejectArgs, global: &Global) -> Result<Outcome, String> {
    args.time.check()?;
    state::may_write(&args.out.output, args.out.force)?;
    let sealed = read_sealed(&args.file)?;
    let net = Net::new(&args.net)?;
    let signed = sign_bytes(
        global,
        &net,
        &args.login,
        &sealed,
        Role::Signer,
        &args.email,
        Decision::Reject(args.reason.clone()),
        &args.time,
    )?;
    finished(&args.out, &signed)
}
