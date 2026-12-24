use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use tegas_seal::{company_file_address, CompanyFile, Entry, ProviderKind, Source, GOOGLE};

use crate::context::{self, safe, Global, Outcome};
use crate::net::{Net, NetArgs};
use crate::state::now;

#[derive(Clone, Copy, ValueEnum)]
pub enum Kind {
    Google,
    Entra,
    Oidc,
}

#[derive(Subcommand)]
pub enum Command {
    /// Show your trusted list
    List,
    /// Fetch the company file of a domain over HTTPS and add it
    Add {
        domain: String,
        #[command(flatten)]
        net: NetArgs,
    },
    /// Add a company file that you were given, after you compared its
    /// fingerprint with the company another way
    Import {
        file: PathBuf,
        #[arg(long)]
        domain: String,
        /// The fingerprint that the company told you
        #[arg(long)]
        fingerprint: Option<String>,
    },
    /// Add an app registration that you made yourself
    Register {
        #[arg(long)]
        issuer: String,
        #[arg(long)]
        client_id: String,
        /// An email domain that it may vouch for. `*` is only for Google
        #[arg(long, required = true)]
        domain: Vec<String>,
        /// [default: google or entra by the issuer, else oidc]
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        /// The token field with the user ID, for oidc
        #[arg(long)]
        user_id_claim: Option<String>,
    },
    /// Remove all entries of a domain
    Remove { domain: String },
}

fn added(domain: &str, file: &CompanyFile) -> Result<(), String> {
    let mut out = format!(
        "Added the company file of {domain} ({}), fingerprint {}.\n",
        safe(&file.name),
        file.fingerprint
    );
    for (kind, issuer) in file.providers() {
        out.push_str(&format!("{} {}\n", kind.name(), safe(issuer)));
    }
    if let Some(page) = &file.signing_page {
        out.push_str(&format!("signing page: {}\n", safe(page)));
    }
    context::print(&out)
}

pub fn run(command: &Command, global: &Global) -> Result<Outcome, String> {
    let mut list = global.trusted_list()?;
    match command {
        Command::List => {
            let mut out = String::new();
            for e in list.entries() {
                let ids = if e.client_ids.is_empty() {
                    "no registration yet".to_string()
                } else {
                    format!("apps {}", e.client_ids.join(", "))
                };
                out.push_str(&format!(
                    "{} {}: domains {}; {}; {}\n",
                    e.kind.name(),
                    safe(&e.issuer),
                    safe(&e.domains.join(", ")),
                    safe(&ids),
                    safe(&e.source.shown())
                ));
            }
            context::print(&out)?;
            return Ok(Outcome::Right);
        }
        Command::Add { domain, net } => {
            let domain = domain.to_ascii_lowercase();
            // The domain becomes part of an address.
            if !domain
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
            {
                return Err("write the domain like client.example".into());
            }
            let bytes = Net::new(net)?.get(&company_file_address(&domain))?;
            let file = CompanyFile::parse(&domain, &bytes).map_err(|p| p.to_string())?;
            list.add_fetched(&file, now()).map_err(|p| p.to_string())?;
            global.save_trusted(&list)?;
            added(&domain, &file)?;
        }
        Command::Import {
            file,
            domain,
            fingerprint,
        } => {
            let bytes = context::read_limited(file, 65536)?;
            let company = CompanyFile::parse(domain, &bytes).map_err(|p| p.to_string())?;
            let Some(fingerprint) = fingerprint else {
                context::print(&format!(
                    "Fingerprint of this file: {}\nNothing was added. Ask {domain} for its fingerprint by phone or in person, then run this again with --fingerprint.\n",
                    company.fingerprint
                ))?;
                return Ok(Outcome::Wrong);
            };
            list.add_imported(&company, fingerprint, now())
                .map_err(|p| p.to_string())?;
            global.save_trusted(&list)?;
            added(domain, &company)?;
        }
        Command::Register {
            issuer,
            client_id,
            domain,
            kind,
            user_id_claim,
        } => {
            let kind = match kind {
                Some(Kind::Google) => ProviderKind::Google,
                Some(Kind::Entra) => ProviderKind::Entra,
                Some(Kind::Oidc) => ProviderKind::Oidc,
                None if issuer == GOOGLE => ProviderKind::Google,
                None if issuer.starts_with("https://login.microsoftonline.com/") => {
                    ProviderKind::Entra
                }
                None => ProviderKind::Oidc,
            };
            let claim = user_id_claim.clone().unwrap_or_else(|| {
                if kind == ProviderKind::Entra {
                    "oid".into()
                } else {
                    "sub".into()
                }
            });
            let tenant = (kind == ProviderKind::Entra)
                .then(|| issuer.split('/').nth(3).unwrap_or_default().to_string());
            list.add(Entry {
                kind,
                issuer: issuer.clone(),
                tenant,
                client_ids: vec![client_id.clone()],
                domains: domain.clone(),
                user_id_claim: claim,
                source: Source::User,
                added: now(),
            })
            .map_err(|p| p.to_string())?;
            global.save_trusted(&list)?;
            context::print("Added to your trusted list.\n")?;
        }
        Command::Remove { domain } => {
            let count = list.remove(domain);
            if count == 0 {
                return Err(format!("your trusted list has no entry for {domain}"));
            }
            global.save_trusted(&list)?;
            context::print(&format!("Removed {count} entries.\n"))?;
        }
    }
    Ok(Outcome::Right)
}
