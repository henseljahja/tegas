//! The whole signing round through the command, with a fake login provider:
//! seal, five people sign their own copies, merge, finalize, verify, and every
//! part is tampered with.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{command, folder, text, Provider, APP, GOOGLE};

const SOURCE: &str = "---\nformat: 1\nprofile: site-note@1.0\ntitle: Gate check\n---\n\n## Result\n\nThe gate opens in [3]{count} seconds. See [gate-01.txt]{evidence}.\n";
const PROFILE: &str = r#"{
  "profile-format": 1,
  "rule-set": 1,
  "name": "site-note",
  "version": "1.0",
  "title": "Site note",
  "untagged-total": "error",
  "rules": [
    { "kind": "required", "section": "result" }
  ]
}
"#;

const AUTHOR: &str = "hana@vendor.example";
const SIGNERS: [&str; 5] = [
    "budi@client.example",
    "citra@client.example",
    "dewi@client.example",
    "eko@client.example",
    "fajar@client.example",
];

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "{:?}\n{}\n{}",
        out.status.code(),
        text(&out.stdout),
        text(&out.stderr)
    );
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home).args(args).output().unwrap()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A home with the trusted list: the company file of client.example, fetched
/// over HTTPS, and the registration of the author's company.
fn home(dir: &Path, provider: &Provider) -> PathBuf {
    let home = dir.join("home");
    let mut add = command(&home);
    add.args(["trust", "add", "client.example"])
        .args(provider.net());
    ok(&add.output().unwrap());
    ok(&run(
        &home,
        &[
            "trust",
            "register",
            "--issuer",
            &provider.issuer,
            "--client-id",
            APP,
            "--domain",
            "vendor.example",
        ],
    ));
    home
}

struct Round {
    dir: PathBuf,
    home: PathBuf,
    sealed: PathBuf,
}

impl Round {
    fn seal(name: &str, provider_dir: &str) -> (Round, Provider) {
        Round::seal_source(name, provider_dir, SOURCE)
    }

    fn seal_source(name: &str, provider_dir: &str, source: &str) -> (Round, Provider) {
        let dir = folder(name);
        let provider = Provider::start(&folder(provider_dir));
        let home = home(&dir, &provider);
        std::fs::create_dir(dir.join("profiles")).unwrap();
        std::fs::write(dir.join("profiles/site-note@1.0.json"), PROFILE).unwrap();
        std::fs::write(dir.join("note.tegas"), source).unwrap();
        std::fs::write(dir.join("gate-01.txt"), "gate log, 3 seconds\n").unwrap();
        let sealed = dir.join("sealed.tegasx");
        let mut args: Vec<String> = [
            "seal",
            s(&dir.join("note.tegas")),
            "--profile-dir",
            s(&dir.join("profiles")),
            "--author",
            &format!("Hana <{AUTHOR}>"),
            "-o",
            s(&sealed),
        ]
        .map(String::from)
        .to_vec();
        for email in SIGNERS {
            args.push("--signer".into());
            args.push(format!("Person <{email}>"));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        ok(&provider.login(&home, &args, AUTHOR));
        (Round { dir, home, sealed }, provider)
    }

    /// Each person signs their own copy.
    fn copies(&self, provider: &Provider) -> Vec<PathBuf> {
        SIGNERS
            .iter()
            .map(|email| {
                let copy = self.dir.join(format!("{email}.tegasx"));
                let args = ["sign", s(&self.sealed), "--as", email, "-o", s(&copy)];
                let out = provider.login(&self.home, &args, email);
                ok(&out);
                let asked = text(&out.stderr);
                assert!(
                    asked.contains("Attachments, all covered by the signature: gate-01.txt."),
                    "{asked}"
                );
                copy
            })
            .collect()
    }

    /// `verify`, with its exit code and the codes of the problems.
    fn verify(&self, files: &[&Path]) -> (i32, String) {
        let mut args = vec!["verify", "--format", "json"];
        args.extend(files.iter().map(|f| s(f)));
        let out = run(&self.home, &args);
        (out.status.code().unwrap(), text(&out.stdout))
    }
}

/// The files of a zip that stores them without compression.
fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let (mut at, mut out) = (0, Vec::new());
    let number = |at: usize, len: usize| {
        bytes[at..at + len]
            .iter()
            .rev()
            .fold(0usize, |n, b| n << 8 | usize::from(*b))
    };
    while bytes[at..].starts_with(b"PK\x03\x04") {
        let (size, name) = (number(at + 18, 4), number(at + 26, 2));
        let start = at + 30 + name;
        out.push((
            text(&bytes[at + 30..start]),
            bytes[start..start + size].to_vec(),
        ));
        at = start + size;
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 * (crc & 1));
        }
    }
    !crc
}

/// The exact zip of SEAL section 2.1, so that only the content is wrong.
fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let mut shared = Vec::new();
        for n in [20u16, 0, 0, 0, 33] {
            shared.extend(n.to_le_bytes());
        }
        for n in [crc32(bytes), bytes.len() as u32, bytes.len() as u32] {
            shared.extend(n.to_le_bytes());
        }
        shared.extend((name.len() as u16).to_le_bytes());
        shared.extend([0, 0]);
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&shared);
        directory.extend([0; 10]);
        directory.extend((out.len() as u32).to_le_bytes());
        directory.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(shared);
        out.extend(name.as_bytes());
        out.extend(bytes);
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn find(all: &[u8], part: &[u8]) -> usize {
    all.windows(part.len())
        .position(|w| w == part)
        .expect("the part is there")
}

#[test]
fn five_people_sign_and_every_change_shows() {
    let (round, provider) = Round::seal("round", "round-provider");
    let copies = round.copies(&provider);
    let merged = round.dir.join("merged.tegasx");

    // Status shows claims, and says so.
    let out = run(&round.home, &["status", s(&copies[0])]);
    ok(&out);
    assert!(text(&out.stdout).contains("1 of 5 signed. Logins were not checked"));

    let mut args = vec!["merge", "--check-logins", "-o", s(&merged)];
    args.extend(copies.iter().map(|c| s(c)));
    let out = run(&round.home, &args);
    ok(&out);
    assert!(text(&out.stdout).contains("5 of 5 signed. Only signatures"));

    let (code, report) = round.verify(&[&merged]);
    assert_eq!(code, 0, "{report}");
    for wanted in [
        r#""complete": true"#,
        r#""pdf-matches-source": "yes""#,
        r#""logins-confirmed": 6"#,
        r#""state": "custom""#,
        r#""key-source": "provider""#,
    ] {
        assert!(report.contains(wanted), "{wanted}\n{report}");
    }

    // The final PDF, plain and with the sealed file attached.
    let sealed = std::fs::read(&merged).unwrap();
    for attach in [false, true] {
        let path = round.dir.join(format!("final-{attach}.pdf"));
        let mut args = vec!["finalize", s(&merged), "-o", s(&path)];
        if attach {
            args.push("--attach");
        }
        ok(&run(&round.home, &args));
        let (code, report) = round.verify(&[&path, &merged]);
        assert_eq!(code, 0, "{report}");
        assert!(report.contains(r#""final-pdf": "matches""#), "{report}");
        let pdf = std::fs::read(&path).unwrap();
        assert_eq!(attach, pdf.windows(sealed.len()).any(|w| w == sealed));

        let tampered = round.dir.join("tampered.pdf");
        let marker = find(&pdf, b"%tegas-final");
        let mut changes = vec![100, marker, pdf.len() - 30];
        if attach {
            changes.push(find(&pdf, &sealed) + 200);
        }
        for at in changes {
            let mut bad = pdf.clone();
            bad[at] ^= 1;
            std::fs::write(&tampered, bad).unwrap();
            let (code, report) = round.verify(&[&tampered, &merged]);
            assert_eq!(code, 1, "byte {at}: {report}");
            assert!(report.contains("S700"), "byte {at}: {report}");
        }
        // Something added behind the pages.
        let mut longer = pdf.clone();
        longer.extend(b"\n% added later\n");
        std::fs::write(&tampered, longer).unwrap();
        let (code, report) = round.verify(&[&tampered, &merged]);
        assert_eq!(code, 3, "{report}");
        assert!(report.contains("S7005"), "{report}");
    }

    // Every part of the sealed file. The zip stays well formed.
    let files = unzip(&sealed);
    assert_eq!(zip(&files), sealed);
    let tampered = round.dir.join("tampered.tegasx");
    let check = |bytes: Vec<u8>, wanted: &str, what: &str| {
        std::fs::write(&tampered, bytes).unwrap();
        let (code, report) = round.verify(&[&tampered]);
        assert_eq!(code, 1, "{what}: {report}");
        assert!(report.contains(wanted), "{what}: {report}");
    };
    let change = |name: &str, edit: &dyn Fn(&mut Vec<u8>)| {
        let mut all = files.clone();
        let file = all.iter_mut().find(|f| f.0.starts_with(name)).unwrap();
        edit(&mut file.1);
        zip(&all)
    };
    let replace = |from: &'static str, to: &'static str| {
        move |bytes: &mut Vec<u8>| {
            let at = find(bytes, from.as_bytes());
            bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
    };
    check(
        change("statement.json", &replace("Gate check", "Gate chess")),
        "S2005",
        "statement",
    );
    for (name, edit) in [
        ("document.tegas", replace("[3]", "[9]")),
        ("document.pdf", replace("%PDF-1", "%PDF-2")),
        ("profile/", replace("Site note", "Site vote")),
        ("theme/", replace("#", "$")),
        ("attachments/", replace("3 seconds", "9 seconds")),
    ] {
        check(change(name, &edit), "S1011", name);
    }
    // A signature: the file no longer fits its name, or its token.
    check(
        change(
            "signatures/",
            &replace("\"timestamp\":null", "\"timestamp\":NULL"),
        ),
        "S400",
        "signature",
    );
    let mut without = files.clone();
    let last = without.pop().unwrap();
    assert!(last.0.starts_with("signatures/"));
    // Which signature is last by name is chance: the author or a signer.
    check(zip(&without), "S401", "a removed signature");
    let mut extra = files.clone();
    extra.push(("notes.txt".into(), b"x".to_vec()));
    check(zip(&extra), "S1005", "an added file");
    let mut flipped = sealed.clone();
    let at = find(&flipped, b"3 seconds");
    flipped[at] ^= 1;
    check(flipped, "S1008", "one byte");
    check(sealed[..sealed.len() - 1].to_vec(), "S1002", "cut off");

    // Expectations that are not met.
    let out = run(
        &round.home,
        &[
            "verify",
            s(&merged),
            "--expect-author",
            "other@vendor.example",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("S3011"));
    // Without lists no login is confirmed.
    let out = run(&round.dir.join("empty"), &["verify", s(&merged)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("S5003"));
}

#[test]
fn a_new_style_is_sealed_signed_finalized_and_verified() {
    let source = SOURCE.replace("title:", "theme: report@1.0\ntitle:");
    let (round, provider) = Round::seal_source("style", "style-provider", &source);
    let copies = round.copies(&provider);
    let merged = round.dir.join("merged.tegasx");
    let mut args = vec!["merge", "--check-logins", "-o", s(&merged)];
    args.extend(copies.iter().map(|c| s(c)));
    ok(&run(&round.home, &args));
    let path = round.dir.join("final.pdf");
    ok(&run(&round.home, &["finalize", s(&merged), "-o", s(&path)]));
    let (code, report) = round.verify(&[&path, &merged]);
    assert_eq!(code, 0, "{report}");
    for wanted in [
        r#""complete": true"#,
        r#""pdf-matches-source": "yes""#,
        r#""final-pdf": "matches""#,
        r#""id": "report@1.0""#,
    ] {
        assert!(report.contains(wanted), "{wanted}\n{report}");
    }
}

#[test]
fn a_rejection_stops_the_final_pdf() {
    let (round, provider) = Round::seal("reject", "reject-provider");
    let rejected = round.dir.join("rejected.tegasx");
    let email = SIGNERS[0];
    let args = [
        "reject",
        s(&round.sealed),
        "--as",
        email,
        "--reason",
        "The gate is slow",
        "-o",
        s(&rejected),
    ];
    ok(&provider.login(&round.home, &args, email));
    let (code, report) = round.verify(&[&rejected]);
    assert_eq!(code, 1);
    assert!(report.contains("The gate is slow") && report.contains("S4012"));
    let pdf = round.dir.join("final.pdf");
    let out = run(&round.home, &["finalize", s(&rejected), "-o", s(&pdf)]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("S7001"), "{}", text(&out.stderr));
    assert!(!pdf.exists());
}

#[test]
fn a_login_that_does_not_fit_writes_nothing() {
    let (round, provider) = Round::seal("wrong", "wrong-provider");
    let out_file = round.dir.join("out.tegasx");
    let args = [
        "sign",
        s(&round.sealed),
        "--as",
        SIGNERS[0],
        "-o",
        s(&out_file),
    ];
    // Another account.
    let out = provider.login(&round.home, &args, SIGNERS[1]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("S4007"), "{}", text(&out.stderr));
    // An answer with another state is not used, and the wait ends.
    let mut args = args.to_vec();
    args.extend(["--timeout", "2"]);
    let out = provider.login_with(&round.home, &args, SIGNERS[0], Some("other"));
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("no login came back"));
    assert!(!out_file.exists());

    // An output that is there is refused before the login.
    std::fs::write(&out_file, "keep").unwrap();
    let out = provider.login(&round.home, &args, SIGNERS[0]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("--force"));
    assert!(!text(&out.stderr).contains("https://"));
    assert_eq!(std::fs::read(&out_file).unwrap(), b"keep");
}

#[test]
fn google_answers_in_the_fragment() {
    let dir = folder("google");
    let provider = Provider::start(&folder("google-provider"));
    let home = dir.join("home");
    std::fs::write(dir.join("note.tegas"), SOURCE).unwrap();
    std::fs::write(dir.join("gate-01.txt"), "gate log\n").unwrap();
    std::fs::create_dir(dir.join("profiles")).unwrap();
    std::fs::write(dir.join("profiles/site-note@1.0.json"), PROFILE).unwrap();
    let sealed = dir.join("sealed.tegasx");
    let (note, profiles) = (dir.join("note.tegas"), dir.join("profiles"));
    let args = [
        "seal",
        s(&note),
        "--profile-dir",
        s(&profiles),
        "--author",
        "Hana <hana@vendor.example>",
        "--signer",
        "Budi <budi@client.example>",
        "-o",
        s(&sealed),
    ];
    // No registration is built in, and the message says how to make one.
    let out = provider.login(&home, &args, AUTHOR);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("To make a registration"),
        "{}",
        text(&out.stderr)
    );
    ok(&run(
        &home,
        &[
            "trust",
            "register",
            "--issuer",
            GOOGLE,
            "--client-id",
            APP,
            "--domain",
            "*",
        ],
    ));
    ok(&provider.login(&home, &args, AUTHOR));
    let out = run(&home, &["verify", s(&sealed)]);
    assert_eq!(out.status.code(), Some(1), "one signer is missing");
    assert!(text(&out.stdout).contains("login confirmed by https://accounts.google.com"));
}

#[test]
fn trust_and_keys() {
    let dir = folder("trust");
    let provider = Provider::start(&folder("trust-provider"));
    let home = dir.join("home");
    let file = dir.join("company.json");
    std::fs::write(&file, provider.company_file()).unwrap();
    let import = ["trust", "import", s(&file), "--domain", "client.example"];
    let out = run(&home, &import);
    assert_eq!(out.status.code(), Some(1));
    let shown = text(&out.stdout);
    let fingerprint = shown
        .split_whitespace()
        .find(|w| w.len() == 64)
        .unwrap()
        .to_string();
    let wrong = "0".repeat(64);
    let out = run(&home, &[&import[..], &["--fingerprint", &wrong]].concat());
    assert!(text(&out.stderr).contains("S6009"));
    ok(&run(
        &home,
        &[&import[..], &["--fingerprint", &fingerprint]].concat(),
    ));
    let out = run(&home, &["trust", "list"]);
    assert!(text(&out.stdout).contains("imported company file"));

    let mut fetch = command(&home);
    fetch.args(["keys", "fetch"]).args(provider.net());
    ok(&fetch.output().unwrap());
    let out = run(&home, &["keys", "list"]);
    assert!(text(&out.stdout).contains("test-1"));

    // A company may only speak for a provider that is its own.
    let other = dir.join("their-keys.json");
    std::fs::copy(home.join("keys.json"), &other).unwrap();
    let out = run(
        &home,
        &[
            "keys",
            "import",
            s(&other),
            "--from",
            "company:other.example",
        ],
    );
    assert!(text(&out.stderr).contains("S6010"), "{}", text(&out.stderr));
    ok(&run(
        &home,
        &[
            "keys",
            "import",
            s(&other),
            "--from",
            "company:client.example",
        ],
    ));
    ok(&run(&home, &["keys", "remove-company", "client.example"]));
    ok(&run(&home, &["trust", "remove", "client.example"]));
    // A certificate that is not trusted stops the fetch.
    let mut add = command(&home);
    add.args(["trust", "add", "client.example", "--connect-to"])
        .arg(format!("client.example={}", provider.address));
    let out = add.output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("cannot reach"));
}
