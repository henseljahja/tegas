//! The network. Only `sign`, `reject`, `seal`, `trust` and `keys` use it, with
//! HTTPS, except that a time stamp authority may use HTTP. No redirect
//! is followed, and no message holds a query or a body, which may hold tokens.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tegas_seal::{discovery_address, read_discovery, Discovery, KeyList, Observed};
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::Agent;

use crate::context::read_limited;

/// The largest answer that is read.
const MAX_ANSWER: u64 = 4_194_304;

#[derive(clap::Args)]
pub struct NetArgs {
    /// Trust only the certificate authorities in this file (PEM or DER), for
    /// an internal login provider
    #[arg(long, value_name = "FILE")]
    ca_file: Option<std::path::PathBuf>,
    /// Connect to another address for a host, such as
    /// `client.example=10.0.0.5:443`. The certificate must still fit the host
    #[arg(long, value_name = "HOST=ADDRESS:PORT")]
    connect_to: Vec<String>,
}

#[derive(Debug)]
struct Routes(Vec<(String, SocketAddr)>);

impl Resolver for Routes {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        match self.0.iter().find(|r| uri.host() == Some(r.0.as_str())) {
            Some((_, address)) => {
                let mut out = self.empty();
                out.push(*address);
                Ok(out)
            }
            None => DefaultResolver::default().resolve(uri, config, timeout),
        }
    }
}

pub struct Net(Agent);

/// An address without its query, for a message.
fn shown(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

impl Net {
    pub fn new(args: &NetArgs) -> Result<Net, String> {
        let mut tls = TlsConfig::builder();
        if let Some(path) = &args.ca_file {
            let bytes = read_limited(path, MAX_ANSWER as usize)?;
            let certs: Vec<Certificate<'static>> = if bytes.starts_with(b"-----BEGIN") {
                ureq::tls::parse_pem(&bytes)
                    .filter_map(|item| match item {
                        Ok(PemItem::Certificate(c)) => Some(Ok(c)),
                        Ok(_) => None,
                        Err(e) => Some(Err(format!("{}: {e}", path.display()))),
                    })
                    .collect::<Result<_, _>>()?
            } else {
                vec![Certificate::from_der(&bytes).to_owned()]
            };
            if certs.is_empty() {
                return Err(format!("{} holds no certificate", path.display()));
            }
            tls = tls.root_certs(RootCerts::Specific(Arc::new(certs)));
        }
        let mut routes = Vec::new();
        for route in &args.connect_to {
            let parsed = route
                .split_once('=')
                .and_then(|(host, to)| Some((host.to_string(), to.parse().ok()?)));
            routes.push(parsed.ok_or("--connect-to needs HOST=ADDRESS:PORT")?);
        }
        let config = Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .tls_config(tls.build())
            .build();
        Ok(Net(Agent::with_parts(
            config,
            DefaultConnector::default(),
            Routes(routes),
        )))
    }

    fn read(
        url: &str,
        answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<(u16, Vec<u8>), String> {
        let url = shown(url);
        let mut answer = answer.map_err(|e| format!("cannot reach {url}: {e}"))?;
        let status = answer.status().as_u16();
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER)
            .read_to_vec()
            .map_err(|e| format!("cannot read the answer of {url}: {e}"))?;
        Ok((status, body))
    }

    pub fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let (status, body) = Net::read(url, self.0.get(url).call())?;
        if status != 200 {
            return Err(format!("{} answered with status {status}", shown(url)));
        }
        Ok(body)
    }

    /// A form post. The answer may be an error, with a body that says why.
    pub fn post(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, Vec<u8>), String> {
        Net::read(url, self.0.post(url).send_form(form.iter().copied()))
    }

    /// Asks a time stamp authority (RFC 3161 section 3.4). Plain HTTP is
    /// allowed here: only a hash is sent, and the answer is signed.
    pub fn timestamp(&self, url: &str, request: &[u8]) -> Result<Vec<u8>, String> {
        let answer = self
            .0
            .post(url)
            .config()
            .https_only(false)
            .build()
            .header("Content-Type", "application/timestamp-query")
            .send(request);
        let (status, body) = Net::read(url, answer)?;
        if status != 200 {
            return Err(format!("{} answered with status {status}", shown(url)));
        }
        Ok(body)
    }

    pub fn discovery(&self, issuer: &str) -> Result<Discovery, String> {
        let bytes = self.get(&discovery_address(issuer))?;
        read_discovery(issuer, &bytes).map_err(|p| p.to_string())
    }

    /// Looks at the keys of a provider and notes them in the list.
    pub fn observe(&self, keys: &mut KeyList, issuer: &str) -> Result<Observed, String> {
        let discovery = self.discovery(issuer)?;
        let set = self.get(&discovery.jwks_uri)?;
        keys.observe(issuer, &set, crate::state::now())
            .map_err(|p| p.to_string())
    }
}
