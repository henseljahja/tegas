//! `tegas stamp` against a fake stamping service, and `--timestamp-url` against
//! a fake time stamp authority. Both are on this computer and made here.
#![cfg(unix)]

#[path = "../../tegas-seal/tests/common/certs.rs"]
#[allow(dead_code)]
mod certs;
mod common;
#[path = "../../tegas-seal/tests/common/engine.rs"]
#[allow(dead_code)]
mod engine;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use certs::{Authority, Use};
use common::{command, folder, text, Provider, APP};
use sha2::{Digest, Sha256};

// What `certs.rs` and `engine.rs` take from their crate root.
fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

const SOURCE: &str = "---\nformat: 1\nprofile: site-note@1.0\ntitle: Gate check\n---\n\n## Result\n\nThe gate opens.\n";

const PROFILE: &str = r#"{"profile-format":1,"rule-set":1,"name":"site-note","version":"1.0",
"title":"Site note","untagged-total":"error","rules":[{"kind":"required","section":"result"}]}"#;

/// A request to a fake service: its head lines and its body.
type Seen = (String, Vec<u8>);

/// A plain HTTP server that answers every request with `answer`.
fn serve(
    answer: impl Fn(&[u8]) -> Option<(u16, Vec<u8>)> + Send + 'static,
) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(n) = lower.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if lower.starts_with("expect:") {
                    let _ = reader.get_mut().write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            if reader.read_exact(&mut body).is_err() {
                continue;
            }
            log.lock().unwrap().push((head, body.clone()));
            let Some((status, reply)) = answer(&body) else {
                // No answer: the other side gives up first.
                std::thread::sleep(Duration::from_secs(4));
                continue;
            };
            let stream = reader.get_mut();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            let _ = stream.write_all(&reply);
        }
    });
    (address, seen)
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home)
        .args(args)
        .env("FAKE_STAMP_KEY", "key-that-must-not-show")
        .output()
        .unwrap()
}

fn code(out: &Output, want: i32) -> String {
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(want), "{all}");
    assert!(!all.contains("key-that-must-not-show"), "{all}");
    all
}

/// Seals with a time stamp authority, signs, and finalizes.
struct Round {
    dir: PathBuf,
    home: PathBuf,
    provider: Provider,
}

impl Round {
    fn new(name: &str) -> Round {
        let dir = folder(name);
        let provider = Provider::start(&folder(&format!("{name}-provider")));
        let home = dir.join("home");
        for domain in ["vendor.example", "client.example"] {
            code(
                &run(
                    &home,
                    &[
                        "trust",
                        "register",
                        "--issuer",
                        &provider.issuer,
                        "--client-id",
                        APP,
                        "--domain",
                        domain,
                    ],
                ),
                0,
            );
        }
        std::fs::write(dir.join("note.tegas"), SOURCE).unwrap();
        std::fs::write(dir.join("site-note@1.0.json"), PROFILE).unwrap();
        Round {
            dir,
            home,
            provider,
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn seal(&self, out: &str, extra: &[&str]) -> Output {
        let (note, out) = (self.file("note.tegas"), self.file(out));
        let mut args = vec![
            "seal",
            s(&note),
            "--author",
            "Hana <hana@vendor.example>",
            "--signer",
            "Budi <budi@client.example>",
            "-o",
            s(&out),
        ];
        args.extend(["--profile-dir", s(&self.dir)]);
        args.extend(extra);
        self.provider
            .login(&self.home, &args, "hana@vendor.example")
    }

    fn sign(&self, from: &str, out: &str, extra: &[&str]) -> Output {
        let (from, out) = (self.file(from), self.file(out));
        let mut args = vec![
            "sign",
            s(&from),
            "--as",
            "budi@client.example",
            "-o",
            s(&out),
        ];
        args.extend(extra);
        self.provider
            .login(&self.home, &args, "budi@client.example")
    }
}

#[test]
fn time_stamps_from_a_fake_authority() {
    let round = Round::new("addons-time");
    let root = Arc::new(Authority::new("Fake stamp root", Use::Root, None));
    let tsa = Authority::new("Fake stamp service", Use::Stamp, Some(&root));
    let (url, seen) = serve(move |request| {
        // The request ends with the 32 bytes of the hash and `certReq`.
        let hash: [u8; 32] = request[request.len() - 35..][..32].try_into().unwrap();
        Some((200, tsa.stamp_answer(&hash, now())))
    });
    code(&round.seal("sealed.tegasx", &["--timestamp-url", &url]), 0);
    code(
        &round.sign("sealed.tegasx", "signed.tegasx", &["--timestamp-url", &url]),
        0,
    );
    let requests = seen.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert!(requests[0]
        .0
        .to_ascii_lowercase()
        .contains("content-type: application/timestamp-query"));

    let signed = round.file("signed.tegasx");
    // Without a root the stamps are not confirmed.
    let out = code(&run(&round.home, &["verify", s(&signed)]), 3);
    assert!(out.contains("S4009"), "{out}");
    let root_file = round.file("root.der");
    std::fs::write(&root_file, &root.cert).unwrap();
    let out = code(
        &run(
            &round.home,
            &["verify", s(&signed), "--root-timestamp", s(&root_file)],
        ),
        0,
    );
    assert!(!out.contains("S4009"), "{out}");

    // A refusal, a wrong hash and no service: the signature is written without
    // a stamp, and the exit code says so.
    let wrong = Authority::new("Fake stamp service", Use::Stamp, Some(&root));
    let (bad_hash, _) = serve(move |_| Some((200, wrong.stamp_answer(&[0; 32], now()))));
    let (refused, _) = serve(|_| Some((500, Vec::new())));
    for (name, url) in [
        ("a.tegasx", bad_hash.as_str()),
        ("b.tegasx", refused.as_str()),
        ("c.tegasx", "http://127.0.0.1:1/"),
    ] {
        let out = code(
            &round.sign("sealed.tegasx", name, &["--timestamp-url", url]),
            3,
        );
        assert!(out.contains("NO TIME STAMP"), "{out}");
        assert!(round.file(name).exists());
    }
    let out = code(
        &round.sign(
            "sealed.tegasx",
            "d.tegasx",
            &["--timestamp-url", "ftp://x.example/"],
        ),
        2,
    );
    assert!(out.contains("http:// or https://"), "{out}");
}

/// A stamping program that sends the PDF to the fake service with curl. 401
/// means that nothing was charged.
fn program(path: &Path, url: &str) {
    let script = format!(
        r#"#!/bin/sh
status=$(curl -sS --max-time 8 --noproxy '*' -o "$1.stamped" -w '%{{http_code}}' \
  -H "X-Request-Id: $TEGAS_REQUEST_ID" -H "X-Key: $FAKE_STAMP_KEY" \
  --data-binary @"$1" '{url}') || exit 1
case $status in
  200) echo "$1.stamped" ;;
  401) exit 10 ;;
  *) exit 1 ;;
esac
"#
    );
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn stamping_with_a_fake_service() {
    let round = Round::new("addons-stamp");
    code(&round.seal("sealed.tegasx", &[]), 0);
    code(&round.sign("sealed.tegasx", "signed.tegasx", &[]), 0);
    let (signed, pdf) = (round.file("signed.tegasx"), round.file("final.pdf"));
    code(
        &run(&round.home, &["finalize", s(&signed), "-o", s(&pdf)]),
        0,
    );
    let original = std::fs::read(&pdf).unwrap();

    let root = Authority::new("Fake meterai root", Use::Root, None);
    let signer = Authority::new("Fake meterai service", Use::Document, Some(&root));
    let root_file = round.file("meterai.der");
    std::fs::write(&root_file, &root.cert).unwrap();

    let stamp = |mode: &str, url: &str, extra: &[&str]| {
        let tool = round.file(&format!("{mode}.sh"));
        program(&tool, url);
        let out = round.file(&format!("{mode}.pdf"));
        let mut args = vec![
            "stamp",
            s(&pdf),
            s(&signed),
            "-o",
            s(&out),
            "--program",
            s(&tool),
            "--provider-name",
            "Fake Stamp Co (stamp.example)",
        ];
        args.extend(extra);
        (run(&round.home, &args), out)
    };
    let note = |mode: &str| round.file(&format!("{mode}.pdf.request"));

    let (good, seen) = serve(move |body| Some((200, signer.sign_pdf(body, now()))));
    // Without --yes nothing is sent.
    let (result, out) = stamp("ask", &good, &[]);
    let all = code(&result, 2);
    assert!(all.contains("Fake Stamp Co") && all.contains("sees the whole content"));
    assert!(all.contains("not tested with a real provider"));
    assert!(seen.lock().unwrap().is_empty() && !out.exists() && !note("ask").exists());

    let (result, out) = stamp("good", &good, &["--yes", "--root-emeterai", s(&root_file)]);
    // The pages added by the stamp are not confirmed (S7005).
    let all = code(&result, 3);
    assert!(
        all.contains("Bytes of the PDF before stamping: intact"),
        "{all}"
    );
    assert!(
        all.contains("looks like an e-Meterai stamp was found"),
        "{all}"
    );
    assert!(all.contains("not tested with a real provider"));
    assert!(std::fs::read(&out).unwrap().starts_with(&original));
    assert!(!note("good").exists());
    let requests = seen.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].1, original);
    let id = requests[0]
        .0
        .lines()
        .find_map(|l| l.strip_prefix("X-Request-Id: "))
        .unwrap();
    assert!(all.contains(id));

    let (changed, _) = serve(|_| Some((200, b"%PDF-1.7\nother\n".to_vec())));
    let (result, out) = stamp("changed", &changed, &["--yes"]);
    let all = code(&result, 1);
    assert!(all.contains("before stamping: CHANGED"), "{all}");
    assert!(out.exists());

    let (same, _) = serve(|body| Some((200, body.to_vec())));
    let (result, _) = stamp("same", &same, &["--yes"]);
    assert!(code(&result, 1).contains("unchanged: there is no stamp"));

    let (denied, seen) = serve(|_| Some((401, Vec::new())));
    let (result, out) = stamp("denied", &denied, &["--yes"]);
    let all = code(&result, 2);
    assert!(all.contains("nothing was stamped or charged"), "{all}");
    assert!(!out.exists() && !note("denied").exists());
    assert_eq!(seen.lock().unwrap().len(), 1);

    let (failed, seen_failed) = serve(|_| Some((500, Vec::new())));
    let (silent, seen_silent) = serve(|_| None);
    let (junk, _) = serve(|_| Some((200, b"not a pdf".to_vec())));
    for (mode, url, extra) in [
        ("failed", &failed, &["--yes"][..]),
        ("silent", &silent, &["--yes", "--timeout", "1"][..]),
        ("junk", &junk, &["--yes"][..]),
    ] {
        let (result, out) = stamp(mode, url, extra);
        let all = code(&result, 2);
        assert!(all.contains("UNKNOWN RESULT for request id"), "{all}");
        let id = std::fs::read_to_string(note(mode)).unwrap();
        assert!(all.contains(id.trim()) && !out.exists(), "{all}");
        let _ = std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("tegas-stamp-{}", id.trim())),
        );
        // A second run does not send again.
        let (result, _) = stamp(mode, url, extra);
        assert!(code(&result, 2).contains("nothing was sent"));
    }
    assert_eq!(seen_failed.lock().unwrap().len(), 1);
    assert_eq!(seen_silent.lock().unwrap().len(), 1);

    // A PDF that is not the final PDF of the sealed file is never sent.
    std::fs::write(&pdf, [&original[..], b"x"].concat()).unwrap();
    let (result, _) = stamp("wrong", &failed, &["--yes"]);
    assert!(code(&result, 2).contains("nothing was sent"));
    assert_eq!(seen_failed.lock().unwrap().len(), 1);
}
