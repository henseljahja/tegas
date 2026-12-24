use std::path::PathBuf;

use clap::Subcommand;
use tegas_seal::{KeyList, KeyListOrigin};

use crate::context::{self, safe, Global, Outcome};
use crate::net::{Net, NetArgs};

#[derive(Subcommand)]
pub enum Command {
    /// Show your key list
    List,
    /// Fetch the present keys of providers
    Fetch {
        /// Issuer addresses [default: all in your trusted list with an app]
        issuer: Vec<String>,
        #[command(flatten)]
        net: NetArgs,
    },
    /// Join another key list into yours
    Import {
        file: PathBuf,
        /// Where the list comes from: `own`, `published` or `company:DOMAIN`
        #[arg(long)]
        from: String,
    },
    /// Remove all keys that came from the list of a company
    RemoveCompany { domain: String },
}

pub fn run(command: &Command, global: &Global) -> Result<Outcome, String> {
    let mut keys = global.key_list()?;
    match command {
        Command::List => {
            let day = |t: i64| t.to_string();
            let mut out = String::new();
            for k in keys.keys() {
                out.push_str(&format!(
                    "{} {} {}: seen from {} to {} (Unix seconds); {}\n",
                    safe(&k.issuer),
                    safe(&k.kid),
                    k.key.algorithm().name(),
                    day(k.first_seen),
                    day(k.last_seen),
                    k.source.shown()
                ));
            }
            context::print(&out)?;
        }
        Command::Fetch { issuer, net } => {
            let issuers = if issuer.is_empty() {
                let trusted = global.trusted_list()?;
                let mut all: Vec<String> = trusted
                    .entries()
                    .iter()
                    .filter(|e| !e.client_ids.is_empty())
                    .map(|e| e.issuer.clone())
                    .collect();
                all.sort();
                all.dedup();
                all
            } else {
                issuer.clone()
            };
            if issuers.is_empty() {
                return Err("name an issuer, or add one to your trusted list first".into());
            }
            let net = Net::new(net)?;
            let mut failed = false;
            for issuer in &issuers {
                match net.observe(&mut keys, issuer) {
                    Ok(seen) => context::print(&format!(
                        "{}: {} new, {} gone, {} that cannot be used\n",
                        safe(issuer),
                        seen.new.len(),
                        seen.gone.len(),
                        seen.skipped
                    ))?,
                    Err(why) => {
                        eprintln!("tegas: {}", safe(&why));
                        failed = true;
                    }
                }
            }
            context::warn_disputed(&keys);
            global.save_keys(&keys)?;
            if failed {
                return Ok(Outcome::Wrong);
            }
        }
        Command::Import { file, from } => {
            let bytes = context::read_limited(file, 4_194_304)?;
            let other = KeyList::parse(&bytes).map_err(|p| p.to_string())?;
            let trusted = global.trusted_list()?;
            let origin = match from.as_str() {
                "own" => KeyListOrigin::Own,
                "published" => KeyListOrigin::Published,
                _ => KeyListOrigin::Company {
                    domain: from
                        .strip_prefix("company:")
                        .ok_or("--from is `own`, `published` or `company:DOMAIN`")?,
                    trusted: &trusted,
                },
            };
            keys.join(&other, origin).map_err(|p| p.to_string())?;
            context::warn_disputed(&keys);
            global.save_keys(&keys)?;
            context::print(&format!(
                "Your key list now has {} keys.\n",
                keys.keys().len()
            ))?;
        }
        Command::RemoveCompany { domain } => {
            let count = keys.remove_company(domain);
            global.save_keys(&keys)?;
            context::print(&format!("Removed {count} keys.\n"))?;
        }
    }
    Ok(Outcome::Right)
}
