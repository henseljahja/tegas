//! The login in a browser (SEAL section 5.1). The provider sends the answer to
//! a small server on this computer only. No token is printed or written.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tegas_core::json::Json;
use tegas_seal::{Discovery, LoginRequest, PendingSignature};

use crate::net::Net;
use crate::state::Config;

/// The largest request from the browser.
const MAX_REQUEST: usize = 65536;

#[derive(clap::Args)]
pub struct LoginArgs {
    /// The app registration to log in with
    #[arg(long, value_name = "ID")]
    client_id: Option<String>,
    /// The host in the redirect address: `127.0.0.1` or `localhost`
    #[arg(long, value_name = "HOST", value_parser = ["127.0.0.1", "localhost"])]
    redirect_host: Option<String>,
    /// The port of the redirect address [default: any free port]
    #[arg(long, value_name = "PORT")]
    redirect_port: Option<u16>,
    /// How long to wait for the login, in seconds
    #[arg(long, value_name = "SECONDS", default_value_t = 300)]
    timeout: u32,
    /// Only print the address of the login, and open no browser
    #[arg(long)]
    no_browser: bool,
}

impl LoginArgs {
    /// The registration from the flag, or else from the settings file.
    pub fn client_id<'a>(&'a self, config: &'a Config, issuer: &str) -> Option<&'a str> {
        self.client_id.as_deref().or_else(|| {
            config
                .client_ids
                .iter()
                .find(|c| c.0 == issuer)
                .map(|c| c.1.as_str())
        })
    }
}

fn open(program: Option<&str>, address: &str) -> bool {
    let mut command = match program {
        Some(program) => Command::new(program),
        None if cfg!(target_os = "macos") => Command::new("open"),
        None if cfg!(windows) => {
            let mut c = Command::new("rundll32");
            c.arg("url.dll,FileProtocolHandler");
            c
        }
        None => Command::new("xdg-open"),
    };
    command
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

/// A part of a query or form.
fn decode(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let pair = [bytes.next()?, bytes.next()?];
                if !pair.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let pair = std::str::from_utf8(&pair).ok()?;
                out.push(u8::from_str_radix(pair, 16).ok()?);
            }
            b => out.push(b),
        }
    }
    String::from_utf8(out).ok()
}

fn value(form: &str, name: &str) -> Option<String> {
    form.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|pair| pair.0 == name)
        .and_then(|pair| decode(pair.1))
}

struct Request {
    method: String,
    path: String,
    query: String,
    body: String,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let deadline = Instant::now() + Duration::from_secs(5);
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut data = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = std::str::from_utf8(&data[..end]).ok()?;
            let length = head
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|l| l.0.eq_ignore_ascii_case("content-length"))
                .map_or(Some(0), |l| l.1.trim().parse::<usize>().ok())?;
            if length > MAX_REQUEST {
                return None;
            }
            if let Some(body) = data.get(end + 4..end + 4 + length) {
                let mut words = head.lines().next()?.split(' ');
                let method = words.next()?.to_string();
                let target = words.next()?;
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                return Some(Request {
                    method,
                    path: path.to_string(),
                    query: query.to_string(),
                    body: String::from_utf8(body.to_vec()).ok()?,
                });
            }
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 || data.len() + n > MAX_REQUEST || Instant::now() > deadline {
            return None;
        }
        data.extend_from_slice(&chunk[..n]);
    }
}

fn answer(stream: &mut TcpStream, status: &str, body: &str) {
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; connect-src 'self'\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(text.as_bytes());
}

const DONE: &str =
    "<!doctype html><title>Tegas</title><p>Done. Close this page and go back to the terminal.";
/// Google sends the answer behind `#`, which a browser does not send to a
/// server. This page sends it here.
const FRAGMENT: &str = "<!doctype html><title>Tegas</title><p id=m>Sending the login to Tegas.<script>\
const a=location.hash.slice(1);history.replaceState(null,'','/callback');\
fetch('/callback',{method:'POST',headers:{'Content-Type':'application/x-www-form-urlencoded'},body:a})\
.then(r=>{document.getElementById('m').textContent=r.ok?'Done. Close this page and go back to the terminal.':'The login was not accepted.'});\
</script>";

/// Waits for the answer of the provider. Gives the form with the right `state`.
fn wait(
    listener: &TcpListener,
    pending: &PendingSignature,
    fragment: bool,
    timeout: Duration,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot wait for the login: {e}"))?;
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(30));
            continue;
        };
        let Some(request) = read_request(&mut stream) else {
            continue;
        };
        if request.path != "/callback" {
            answer(&mut stream, "404 Not Found", "");
            continue;
        }
        let form = match (request.method.as_str(), fragment) {
            ("GET", true) if request.query.is_empty() => {
                answer(&mut stream, "200 OK", FRAGMENT);
                continue;
            }
            ("POST", true) => request.body,
            ("GET", false) => request.query,
            _ => {
                answer(&mut stream, "405 Method Not Allowed", "");
                continue;
            }
        };
        // Another page or program may call this address. It does not know the
        // state, and does not end the login.
        if !value(&form, "state").is_some_and(|s| pending.state_fits(&s)) {
            answer(&mut stream, "400 Bad Request", "Not this login.");
            continue;
        }
        answer(&mut stream, "200 OK", DONE);
        return Ok(form);
    }
    Err("no login came back in time. Start again".to_string())
}

/// An error code of a provider, made safe to print.
fn code(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(60)
        .collect()
}

/// Sends the person to the provider and gives the ID token.
pub fn login(
    net: &Net,
    discovery: &Discovery,
    request: &LoginRequest,
    pending: &PendingSignature,
    args: &LoginArgs,
    config: &Config,
) -> Result<String, String> {
    let port = args.redirect_port.or(config.redirect_port).unwrap_or(0);
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("cannot listen: {e}"))?
        .port();
    let host = args
        .redirect_host
        .as_deref()
        .or(config.redirect_host.as_deref())
        .unwrap_or("127.0.0.1");
    let redirect = format!("http://{host}:{port}/callback");
    let address = request.address(&discovery.authorization_endpoint, &redirect);
    let opened = !args.no_browser && open(config.browser.as_deref(), &address);
    let note = if opened {
        "A browser was opened. If it was not, open this address:"
    } else {
        "Open this address in a browser on this computer:"
    };
    eprintln!("{note}\n{address}");

    let fragment = request.response_type == "id_token";
    let form = wait(
        &listener,
        pending,
        fragment,
        Duration::from_secs(args.timeout.into()),
    )?;
    if let Some(error) = value(&form, "error") {
        return Err(format!("the login was not completed: {}", code(&error)));
    }
    if fragment {
        return value(&form, "id_token").ok_or_else(|| "the provider sent no ID token".into());
    }
    let grant = value(&form, "code").ok_or("the provider sent no code")?;
    let endpoint = discovery
        .token_endpoint
        .as_deref()
        .ok_or("the provider names no token address")?;
    let verifier = pending.code_verifier();
    let (status, body) = net.post(
        endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("code", &grant),
            ("redirect_uri", &redirect),
            ("client_id", &request.client_id),
            ("code_verifier", &verifier),
        ],
    )?;
    let json = std::str::from_utf8(&body)
        .ok()
        .and_then(|t| tegas_core::json::parse(t, 16).ok());
    let member = |name: &str| {
        json.as_ref()
            .and_then(|j| j.get(name))
            .and_then(Json::as_str)
    };
    match member("id_token") {
        Some(token) if status == 200 => Ok(token.to_string()),
        _ => Err(format!(
            "the provider gave no ID token (status {status}{})",
            member("error").map_or(String::new(), |e| format!(", {}", code(e)))
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_are_decoded() {
        assert_eq!(value("a=1&b=x%2F+y", "b").as_deref(), Some("x/ y"));
        assert_eq!(value("b=%zz", "b"), None);
        assert_eq!(value("b=%+1", "b"), None);
        assert_eq!(value("b=%f", "b"), None);
    }
}
