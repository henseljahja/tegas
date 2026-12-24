//! A fake OpenID provider over HTTPS on this computer, and a fake browser that
//! answers the login of the command.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use p256::ecdsa::signature::Signer as _;
use sha2::{Digest, Sha256};

pub const GOOGLE: &str = "https://accounts.google.com";
pub const APP: &str = "tegas-test-app";

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let pair = [bytes.next().unwrap(), bytes.next().unwrap()];
                u8::from_str_radix(std::str::from_utf8(&pair).unwrap(), 16).unwrap()
            }
            b => b,
        });
    }
    String::from_utf8(out).unwrap()
}

pub fn pairs(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_string(), decode(v)))
        .collect()
}

/// What the token endpoint gives for a code.
struct Grant {
    token: String,
    challenge: String,
    redirect: String,
}

struct State {
    key: p256::ecdsa::SigningKey,
    issuer: String,
    company_file: Mutex<String>,
    grants: Mutex<HashMap<String, Grant>>,
}

pub struct Provider {
    state: Arc<State>,
    pub address: SocketAddr,
    pub issuer: String,
    pub ca: PathBuf,
}

/// The claims of a login besides the standard ones.
pub fn claims(issuer: &str, email: &str) -> String {
    let domain = email.split('@').nth(1).unwrap();
    let hd = if issuer == GOOGLE {
        format!(r#","hd":"{domain}""#)
    } else {
        String::new()
    };
    format!(r#""sub":"{email}","email":"{email}","email_verified":true{hd}"#)
}

impl State {
    fn token(&self, issuer: &str, email: &str, nonce: &str) -> String {
        let header = r#"{"alg":"ES256","kid":"test-1"}"#;
        let iat = now();
        let body = format!(
            r#"{{"iss":"{issuer}","aud":"{APP}","nonce":"{nonce}",{},"iat":{iat},"exp":{}}}"#,
            claims(issuer, email),
            iat + 3600
        );
        let signed = format!("{}.{}", b64(header.as_bytes()), b64(body.as_bytes()));
        let signature: p256::ecdsa::Signature = self.key.sign(signed.as_bytes());
        format!("{signed}.{}", b64(&signature.to_bytes()))
    }

    fn answer(&self, method: &str, host: &str, path: &str, body: &str) -> (u16, String) {
        let google = host == "accounts.google.com";
        let issuer = if google { GOOGLE } else { &self.issuer };
        match (method, path) {
            ("GET", "/.well-known/openid-configuration") => (
                200,
                format!(
                    r#"{{"issuer":"{issuer}","authorization_endpoint":"{issuer}/auth","token_endpoint":"{issuer}/token","jwks_uri":"{issuer}/keys"}}"#
                ),
            ),
            ("GET", "/keys") => {
                let point = self.key.verifying_key().to_sec1_point(false);
                let p = point.as_bytes();
                (
                    200,
                    format!(
                        r#"{{"keys":[{{"kty":"EC","crv":"P-256","kid":"test-1","use":"sig","alg":"ES256","x":"{}","y":"{}"}}]}}"#,
                        b64(&p[1..33]),
                        b64(&p[33..])
                    ),
                )
            }
            ("GET", "/.well-known/tegas-company.json") => {
                (200, self.company_file.lock().unwrap().clone())
            }
            ("POST", "/token") => {
                let form = pairs(body);
                let grant = self.grants.lock().unwrap().remove(&form["code"]);
                match grant {
                    Some(g)
                        if g.challenge
                            == b64(&Sha256::digest(form["code_verifier"].as_bytes()))
                            && g.redirect == form["redirect_uri"]
                            && form["client_id"] == APP =>
                    {
                        (200, format!(r#"{{"id_token":"{}"}}"#, g.token))
                    }
                    _ => (400, r#"{"error":"invalid_grant"}"#.into()),
                }
            }
            _ => (404, "{}".into()),
        }
    }
}

fn serve(state: &State, config: Arc<rustls::ServerConfig>, stream: TcpStream) {
    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = BufReader::new(rustls::StreamOwned::new(connection, stream));
    let mut first = String::new();
    if tls.read_line(&mut first).is_err() {
        return;
    }
    let mut words = first.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else {
        return;
    };
    let (mut length, mut host) = (0, String::new());
    loop {
        let mut line = String::new();
        if tls.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
            if name.eq_ignore_ascii_case("host") {
                host = value.trim().split(':').next().unwrap().to_string();
            }
        }
    }
    let mut body = vec![0; length];
    if tls.read_exact(&mut body).is_err() {
        return;
    }
    let (status, text) = state.answer(method, &host, path, &String::from_utf8(body).unwrap());
    let out = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    let tls = tls.get_mut();
    let _ = tls.write_all(out.as_bytes());
    tls.conn.send_close_notify();
    let _ = tls.flush();
}

impl Provider {
    pub fn start(folder: &Path) -> Provider {
        let names = ["localhost", "accounts.google.com", "client.example"];
        let cert = rcgen::generate_simple_self_signed(names.map(String::from)).unwrap();
        let ca = folder.join("ca.pem");
        std::fs::write(&ca, cert.cert.pem()).unwrap();
        let key =
            rustls::pki_types::PrivateKeyDer::try_from(cert.signing_key.serialize_der()).unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert.cert.der().clone()], key)
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let issuer = format!("https://localhost:{}", address.port());
        let state = Arc::new(State {
            key: p256::ecdsa::SigningKey::from_slice(&Sha256::digest(b"fake provider key"))
                .unwrap(),
            issuer: issuer.clone(),
            company_file: Mutex::new(format!(
                r#"{{"company-file-version":1,"domain":"client.example","name":"Client","providers":[{{"kind":"oidc","issuer":"{issuer}","tenant":null,"client-ids":["{APP}"],"user-id-claim":"sub"}}],"signing-page":null}}"#
            )),
            grants: Mutex::new(HashMap::new()),
        });
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (state, config) = (shared.clone(), config.clone());
                std::thread::spawn(move || serve(&state, config, stream));
            }
        });
        Provider {
            state,
            address,
            issuer,
            ca,
        }
    }

    pub fn company_file(&self) -> String {
        self.state.company_file.lock().unwrap().clone()
    }

    /// The options that send the command to this provider.
    pub fn net(&self) -> Vec<String> {
        let port = self.address.port();
        vec![
            "--ca-file".into(),
            self.ca.display().to_string(),
            "--connect-to".into(),
            format!("accounts.google.com=127.0.0.1:{port}"),
            "--connect-to".into(),
            format!("client.example=127.0.0.1:{port}"),
        ]
    }

    /// What the browser does: the person `email` logs in at the address, and
    /// the answer goes back to the command. Gives the token.
    fn browse(&self, address: &str, email: &str, state: Option<&str>) -> String {
        let (endpoint, query) = address.split_once('?').unwrap();
        let ask = pairs(query);
        let redirect = &ask["redirect_uri"];
        let state = state.unwrap_or(&ask["state"]);
        let (host, path) = redirect
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let issuer = endpoint.strip_suffix("/auth").unwrap();
        let token = self.state.token(issuer, email, &ask["nonce"]);
        if ask["response_type"] == "id_token" {
            let page = http(host, "GET", &format!("/{path}"), "");
            assert!(page.contains("location.hash"), "{page}");
            let form = format!("id_token={token}&state={state}");
            http(host, "POST", &format!("/{path}"), &form);
        } else {
            let code = b64(&Sha256::digest(token.as_bytes()));
            self.state.grants.lock().unwrap().insert(
                code.clone(),
                Grant {
                    token: token.clone(),
                    challenge: ask["code_challenge"].clone(),
                    redirect: redirect.clone(),
                },
            );
            http(
                host,
                "GET",
                &format!("/{path}?code={code}&state={state}"),
                "",
            );
        }
        token
    }

    /// Runs a command that logs in, as the person `email`. Also checks that no
    /// token is printed.
    pub fn login(&self, home: &Path, args: &[&str], email: &str) -> Output {
        self.login_with(home, args, email, None)
    }

    pub fn login_with(
        &self,
        home: &Path,
        args: &[&str],
        email: &str,
        state: Option<&str>,
    ) -> Output {
        let mut command = command(home);
        command
            .args(args)
            .args(self.net())
            .arg("--no-browser")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut errors = BufReader::new(child.stderr.take().unwrap());
        let mut seen = String::new();
        let mut token = None;
        loop {
            let mut line = String::new();
            if errors.read_line(&mut line).unwrap() == 0 {
                break;
            }
            seen.push_str(&line);
            if line.starts_with("https://") {
                token = Some(self.browse(line.trim(), email, state));
            }
        }
        let mut out = child.wait_with_output().unwrap();
        out.stderr = seen.into_bytes();
        if let Some(token) = token {
            let secret = token.rsplit('.').next().unwrap();
            for text in [&out.stdout, &out.stderr] {
                let text = String::from_utf8_lossy(text);
                assert!(!text.contains(secret), "a token was printed: {text}");
            }
        }
        out
    }
}

fn http(host: &str, method: &str, target: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

/// The command with its own home folder, so that no file of the person who
/// runs the tests is read.
pub fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tegas"));
    command.env("TEGAS_HOME", home).env_remove("HTTPS_PROXY");
    for name in [
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        command.env_remove(name);
    }
    command
}

/// An empty folder for one test.
pub fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
