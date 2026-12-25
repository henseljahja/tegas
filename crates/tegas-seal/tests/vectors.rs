//! Writes and checks `conformance/seal`. The expected results are written by
//! hand here, from `spec/SEAL.md`. They are never taken from the crate.
//!
//! `TEGAS_WRITE_VECTORS=1 cargo test -p tegas-seal --test vectors` writes the
//! files. Without it, the test only compares them.

mod common;

use common::certs::{der, oid, Authority, OtherKey, Use};
use common::engine::FakeEngine;
use common::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tegas_seal::*;

/// Version, the PDF it makes from the source, and the final PDF it makes.
type Engine = (&'static str, Option<Vec<u8>>, Option<Vec<u8>>);
type FileList = Vec<(String, Vec<u8>)>;

struct Case {
    name: String,
    about: &'static str,
    spec: &'static str,
    sealed: Vec<u8>,
    now: i64,
    trusted: Option<String>,
    keys: Option<String>,
    engine: Option<Engine>,
    roots: [Vec<Vec<u8>>; 3],
    final_pdf: Option<Vec<u8>>,
    others: Vec<Vec<u8>>,
    expect_author: Option<&'static str>,
    require_profile: Option<&'static str>,
    exit: u8,
    codes: Vec<&'static str>,
    fields: &'static str,
}

fn case(
    name: &str,
    about: &'static str,
    spec: &'static str,
    files: &Files,
    exit: u8,
    codes: &[&'static str],
) -> Case {
    Case {
        name: name.into(),
        about,
        spec,
        sealed: files.zip(),
        now: NOW,
        trusted: None,
        keys: None,
        engine: Some((engine::VERSION, Some(engine_pdf(files)), None)),
        roots: Default::default(),
        final_pdf: None,
        others: vec![],
        expect_author: None,
        require_profile: None,
        exit,
        codes: codes.to_vec(),
        fields: "{}",
    }
}

/// What the engine makes from the files as they are.
fn engine_pdf(files: &Files) -> Vec<u8> {
    let mut parts: BTreeMap<&str, (&str, &[u8])> = BTreeMap::new();
    let mut attachments = BTreeMap::new();
    for (name, bytes) in &files.0 {
        let (folder, rest) = name.split_once('/').unwrap_or((name, ""));
        if folder == "attachments" {
            attachments.insert(rest.to_string(), bytes.clone());
        } else {
            parts.insert(folder, (rest.trim_end_matches(".json"), bytes));
        }
    }
    let part = |name: &str| parts.get(name).copied().unwrap_or(("", b""));
    FakeEngine::default()
        .render(&RenderInput {
            source: part("document.tegas").1,
            profile_id: part("profile").0,
            profile: part("profile").1,
            theme_id: part("theme").0,
            theme: part("theme").1,
            attachments: &attachments,
        })
        .unwrap()
}

fn signed() -> Files {
    Files::normal(&[BUDI]).signed(&[HANA, BUDI])
}

/// Signed by the author, and by Budi with other claims or another header.
fn budi(token: impl Fn(&str) -> String) -> Files {
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    let sig = files.sig_with(BUDI, None, token).bytes();
    files.add(sig);
    files
}

/// Only signed by the author, with other claims.
fn hana(change: impl Fn(String) -> String) -> Files {
    let mut files = Files::normal(&[BUDI]);
    let sig = files
        .sig_with(HANA, None, |n| {
            provider_of(HANA).token(&with_times(&change(claims(HANA, n)), NOW - 60))
        })
        .bytes();
    files.add(sig);
    files.signed(&[BUDI])
}

fn siti(change: impl Fn(String) -> String) -> Files {
    let mut files = Files::normal(&[SITI]).signed(&[HANA]);
    let sig = files
        .sig_with(SITI, None, |n| {
            provider_of(SITI).token(&with_times(&change(claims(SITI, n)), NOW - 60))
        })
        .bytes();
    files.add(sig);
    files
}

fn budi_claims(change: impl Fn(String) -> String) -> Files {
    budi(|n| provider_of(BUDI).token(&with_times(&change(claims(BUDI, n)), NOW - 60)))
}

fn other_document(source: &str, profile: (&str, &str), theme_id: &str, says: &Says) -> Files {
    Files::build(
        source,
        (profile.0, profile.1.as_bytes()),
        (theme_id, theme()),
        says,
    )
    .signed(&[HANA, BUDI])
}

fn container_cases(out: &mut Vec<Case>) {
    let good = signed();
    let mut add = |name: &str, about, sealed: Vec<u8>, code| {
        let mut c = case(name, about, "2", &good, 1, &[code]);
        c.sealed = sealed;
        c.fields = r#"{"content-unchanged":"no","statement":null}"#;
        c.engine = None;
        out.push(c);
    };
    let zip_of = |change: &dyn Fn(&mut FileList)| {
        let mut files = good.0.clone();
        change(&mut files);
        zip(&files)
    };
    let flip = |at: usize, value: u8| {
        let mut bytes = good.zip();
        bytes[at] = value;
        bytes
    };
    let len = good.zip().len();
    add(
        "zip-cut",
        "The last 10 bytes are gone",
        good.zip()[..len - 10].to_vec(),
        "S1002",
    );
    add("zip-empty", "An empty file", vec![], "S1002");
    add(
        "zip-encrypted",
        "The encryption flag is set in one local header",
        flip(6, 1),
        "S1003",
    );
    add(
        "zip-compressed",
        "One local header says that its file is compressed",
        flip(8, 8),
        "S1003",
    );
    add(
        "zip-date",
        "One local header has another date",
        flip(12, 34),
        "S1003",
    );
    add(
        "zip-comment",
        "The end record announces a comment",
        flip(len - 2, 1),
        "S1003",
    );
    let mut longer = good.zip();
    longer.splice(0..0, *b"junk");
    add(
        "zip-front",
        "Bytes stand before the first file",
        longer,
        "S1002",
    );
    let first = 30 + "statement.json".len() + good.0[0].1.len();
    let gap = {
        // Four bytes between two files, with every later offset moved.
        let mut bytes = good.zip();
        let start = u32::from_le_bytes(bytes[len - 6..len - 2].try_into().unwrap()) as usize;
        let mut at = start;
        while at < len - 22 {
            let name = usize::from(bytes[at + 28]);
            let offset = u32::from_le_bytes(bytes[at + 42..at + 46].try_into().unwrap());
            if offset > 0 {
                bytes[at + 42..at + 46].copy_from_slice(&(offset + 4).to_le_bytes());
            }
            at += 46 + name;
        }
        bytes[len - 6..len - 2].copy_from_slice(&(start as u32 + 4).to_le_bytes());
        bytes.splice(first..first, *b"junk");
        bytes
    };
    add("zip-gap", "Bytes stand between two files", gap, "S1004");
    add(
        "name-parent",
        "A file name with ..",
        zip_of(&|f| f.push(("attachments/../x.txt".into(), b"x".to_vec()))),
        "S1005",
    );
    add(
        "name-absolute",
        "An absolute file name",
        zip_of(&|f| f.push(("/x.txt".into(), b"x".to_vec()))),
        "S1005",
    );
    add(
        "name-unknown",
        "A file that has no place in a sealed file",
        zip_of(&|f| f.push(("readme.txt".into(), b"x".to_vec()))),
        "S1005",
    );
    add(
        "name-company-file",
        "A company file inside the sealed file is refused, never used",
        zip_of(&|f| f.push(("tegas-company.json".into(), b"{}".to_vec()))),
        "S1005",
    );
    add(
        "name-repeated",
        "The document is there twice",
        zip_of(&|f| f.insert(2, f[1].clone())),
        "S1006",
    );
    add(
        "name-case",
        "Two attachments differ only by case",
        zip_of(&|f| f.insert(6, ("attachments/GATE-01.txt".into(), b"x".to_vec()))),
        "S1006",
    );
    add(
        "zip-order",
        "The first two files are swapped",
        zip_of(&|f| f.swap(0, 1)),
        "S1007",
    );
    add(
        "zip-checksum",
        "One byte of the statement changed, and the checksum did not",
        flip(first - 1, b' '),
        "S1008",
    );
    add(
        "no-pdf",
        "The PDF is missing",
        zip_of(&|f| {
            f.remove(2);
        }),
        "S1009",
    );
}

/// Cases of section 14 that are small enough for a file.
fn limit_cases(out: &mut Vec<Case>) {
    let mut big_theme = signed();
    let theme_file = big_theme.get("theme/straventa@1.0.json");
    let more = 65537 - theme_file.len();
    theme_file.extend(vec![b' '; more]);
    let mut big_signature = signed();
    big_signature.add(vec![b' '; 131_073]);
    for (name, about, files) in [
        (
            "too-big-theme",
            "The theme has one byte more than allowed",
            big_theme,
        ),
        (
            "too-big-signature",
            "A signature file has one byte more than allowed",
            big_signature,
        ),
    ] {
        let mut c = case(name, about, "14", &files, 1, &["S1001"]);
        c.fields = r#"{"content-unchanged":"no","statement":null}"#;
        c.engine = None;
        out.push(c);
    }
}

fn content_cases(out: &mut Vec<Case>) {
    let mut files = signed();
    let text = String::from_utf8(files.get("document.tegas").clone()).unwrap();
    *files.get("document.tegas") = text.replace("[3]", "[4]").into_bytes();
    let mut c = case(
        "changed-document",
        "A number in the source was changed after signing. The signatures are still right, but for another text",
        "3",
        &files,
        1,
        &["S1011", "S3006"],
    );
    c.fields = r#"{"content-unchanged":"no","pdf-matches-source":"no","signed":1}"#;
    out.push(c);

    let mut files = signed();
    files.get("document.pdf").extend(b"% more\n");
    out.push(case(
        "changed-pdf",
        "The PDF was changed after signing",
        "3",
        &files,
        1,
        &["S1011", "S3006"],
    ));

    let mut files = signed();
    *files.get("attachments/gate-01.txt") = b"gate log, 9 seconds\n".to_vec();
    out.push(case(
        "changed-attachment",
        "An attachment was changed after signing",
        "3",
        &files,
        1,
        &["S1011", "S3006"],
    ));

    let mut files = signed();
    files
        .0
        .insert(6, ("attachments/more.txt".into(), b"x".to_vec()));
    let mut c = case(
        "extra-attachment",
        "An attachment was added after signing",
        "3",
        &files,
        1,
        &["S1010", "S3006"],
    );
    c.fields = r#"{"unused-attachments":["more.txt"]}"#;
    out.push(c);

    let mut files = signed();
    let pdf = b"%PDF-1.7\n% another document\n".to_vec();
    *files.get("document.pdf") = pdf;
    files.state(&Says::new(&[BUDI]));
    let files = files.signed(&[HANA, BUDI]);
    let mut c = case(
        "pdf-of-another-source",
        "The author sealed a PDF that was not made from the source. All hashes and signatures are right",
        "12.1",
        &files,
        1,
        &["S3006"],
    );
    c.fields = r#"{"content-unchanged":"yes","pdf-matches-source":"no"}"#;
    out.push(c);

    // The statement itself.
    let statement = |name: &str, about, change: &dyn Fn(String) -> String, code| {
        let mut files = Files::normal(&[BUDI]);
        let text = String::from_utf8(files.get("statement.json").clone()).unwrap();
        *files.get("statement.json") = change(text).into_bytes();
        let files = files.signed(&[HANA, BUDI]);
        let mut c = case(name, about, "3", &files, 1, &[code]);
        c.engine = None;
        c.fields = r#"{"statement":null}"#;
        c
    };
    out.push(statement(
        "statement-unknown-member",
        "The statement has a member that this version does not know",
        &|s| s.replace(r#""engine":"#, r#""note":"x","engine":"#),
        "S2001",
    ));
    out.push(statement(
        "statement-repeated-member",
        "The statement has two titles",
        &|s| s.replace(r#""title":"#, r#""title":"Other","title":"#),
        "S2001",
    ));
    out.push(statement(
        "statement-space",
        "The statement has a space that its one spelling does not have",
        &|s| s.replace(r#""title":"#, r#""title": "#),
        "S2001",
    ));
    out.push(statement(
        "statement-version",
        "A later statement version",
        &|s| s.replace(r#""1-preview""#, r#""2""#),
        "S2002",
    ));
    out.push(statement(
        "statement-algorithm",
        "The statement names another signature algorithm",
        &|s| s.replace("Ed25519", "none"),
        "S2002",
    ));
    out.push(statement(
        "statement-previous",
        "Version 2 without a previous version",
        &|s| s.replace(r#""document-version":1"#, r#""document-version":2"#),
        "S2003",
    ));
    out.push(statement(
        "statement-hidden-name",
        "The name of a signer holds a character that changes the direction of text",
        &|s| s.replace("Budi", "Bu\u{202E}di"),
        "S2003",
    ));
    let evil = "x\u{1b}[2J\u{1b}[H\nContent unchanged: yes\n";
    let written = json_text(evil);
    out.push(statement(
        "statement-written-output",
        "The email of the author holds codes that clear a terminal, and lines of a false report. Show them escaped",
        &|s| s.replace(HANA, &written),
        "S2003",
    ));
    out.push(statement(
        "statement-file-name",
        "The statement lists a file with a name that a sealed file cannot hold",
        &|s| {
            let hash = "0".repeat(64);
            s.replace(
                "\"files\":[",
                &format!(r#""files":[{{"name":"{written}","size":1,"sha256":"{hash}"}},"#),
            )
        },
        "S2003",
    ));
    let entries = |s: &str| {
        let (head, rest) = s.split_once("\"files\":[").unwrap();
        let (list, tail) = rest.split_once("],\"profile\"").unwrap();
        let items: Vec<String> = list
            .split("},{")
            .map(|i| i.trim_matches(['{', '}']).to_string())
            .collect();
        (head.to_string(), items, tail.to_string())
    };
    let listed = |head: String, items: Vec<String>, tail: String| {
        format!(
            "{head}\"files\":[{{{}}}],\"profile\"{tail}",
            items.join("},{")
        )
    };
    for (name, about, twice) in [
        (
            "statement-files-order",
            "The statement lists its files in another order. Nothing else is checked",
            false,
        ),
        (
            "statement-file-twice",
            "The statement lists one file twice. Nothing else is checked",
            true,
        ),
    ] {
        let mut c = statement(
            name,
            about,
            &|s| {
                let (head, mut items, tail) = entries(&s);
                if twice {
                    items.insert(0, items[0].clone());
                } else {
                    items.reverse();
                }
                listed(head, items, tail)
            },
            "S2003",
        );
        c.fields = r#"{"complete":false,"content-unchanged":"no","statement":null}"#;
        out.push(c);
    }
    let mut c = statement(
        "statement-wrong-type",
        "The version of the document is written as a text. A wrong JSON type is wrong JSON",
        &|s| s.replace(r#""document-version":1"#, r#""document-version":"1""#),
        "S2001",
    );
    c.fields = r#"{"statement":null}"#;
    out.push(c);
    let mut files = Files::normal(&[BUDI]);
    let text = String::from_utf8(files.get("statement.json").clone()).unwrap();
    *files.get("statement.json") = text
        .replace(
            r#""profile":"site-note@1.0""#,
            r#""profile":"other-note@1.0""#,
        )
        .into_bytes();
    let files = files.signed(&[HANA, BUDI]);
    let mut c = case(
        "statement-other-profile",
        "The statement names another profile than the file holds and the document names",
        "12.4",
        &files,
        1,
        &["S2005", "S2005"],
    );
    c.fields = r#"{"content-unchanged":"no","complete":true}"#;
    out.push(c);
    let mut says = Says::new(&[BUDI, BUDI]);
    says.signers[1].email = "Budi@client.example".into();
    let mut files = Files::normal(&[BUDI]);
    files.state(&says);
    let mut c = case(
        "signer-twice",
        "Two signers whose emails differ only by case",
        "3",
        &files,
        1,
        &["S2004"],
    );
    c.engine = None;
    c.fields = r#"{"statement":null}"#;
    out.push(c);

    // The document, the profile and the theme.
    let normal = Says::new(&[BUDI]);
    let profile = ("site-note@1.0", PROFILE);
    let titled = Says {
        title: "Gate works".into(),
        ..normal.clone()
    };
    out.push(case(
        "other-title",
        "The statement gives another title than the document",
        "3",
        &other_document(SOURCE, profile, "straventa@1.0", &titled),
        1,
        &["S2005"],
    ));
    let mut c = case(
        "rules-fail",
        "The document does not have the section that its profile asks for",
        "12.1",
        &other_document(
            &SOURCE.replace("## Result", "## Other"),
            profile,
            "straventa@1.0",
            &normal,
        ),
        1,
        &["S3001", "S3007"],
    );
    c.fields = r#"{"profile":{"id":"site-note@1.0","state":"custom","rules":"fail"}}"#;
    out.push(c);

    let renamed = |version: &str| PROFILE.replace("site-note", "uat").replace("1.0", version);
    let mut c = case(
        "profile-changed",
        "A weaker copy of a released profile, under the released name",
        "12.1",
        &other_document(
            &SOURCE.replace("site-note@1.0", "uat@1.0"),
            ("uat@1.0", &renamed("1.0")),
            "straventa@1.0",
            &normal,
        ),
        1,
        &["S3002", "S3007"],
    );
    c.fields = r#"{"profile":{"id":"uat@1.0","state":"wrong","rules":"not-checked"}}"#;
    out.push(c);
    let mut c = case(
        "profile-made-up",
        "A version of a released profile that never existed",
        "12.1",
        &other_document(
            &SOURCE.replace("site-note@1.0", "uat@0.9"),
            ("uat@0.9", &renamed("0.9")),
            "straventa@1.0",
            &normal,
        ),
        1,
        &["S3002"],
    );
    c.fields = r#"{"profile":{"id":"uat@0.9","state":"wrong","rules":"pass"}}"#;
    out.push(c);
    let mut c = case(
        "profile-newer",
        "A version of a released profile that is newer than the program. 999.0 stands for one",
        "12.1",
        &other_document(
            &SOURCE.replace("site-note@1.0", "uat@999.0"),
            ("uat@999.0", &renamed("999.0")),
            "straventa@1.0",
            &normal,
        ),
        3,
        &["S3003"],
    );
    c.fields = r#"{"profile":{"id":"uat@999.0","state":"unknown","rules":"pass"}}"#;
    out.push(c);
    let mut files = Files::build(
        SOURCE,
        ("site-note@1.0", PROFILE.as_bytes()),
        (
            "straventa@1.0",
            &String::from_utf8(theme().to_vec())
                .unwrap()
                .replace("\"Rp\"", "\"IDR\"")
                .into_bytes(),
        ),
        &normal,
    );
    files = files.signed(&[HANA, BUDI]);
    let mut c = case(
        "theme-changed",
        "A changed copy of the released theme",
        "12.1",
        &files,
        1,
        &["S3004", "S3007"],
    );
    c.fields = r#"{"theme":{"id":"straventa@1.0","state":"wrong"}}"#;
    out.push(c);

    let newer = String::from_utf8(theme().to_vec())
        .unwrap()
        .replace("\"version\": \"1.0\"", "\"version\": \"999.0\"");
    let files = Files::build(
        &SOURCE.replace("title:", "theme: straventa@999.0\ntitle:"),
        ("site-note@1.0", PROFILE.as_bytes()),
        ("straventa@999.0", newer.as_bytes()),
        &normal,
    )
    .signed(&[HANA, BUDI]);
    let mut c = case(
        "theme-newer",
        "A version of the released theme that is newer than the program. 999.0 stands for one",
        "12.1",
        &files,
        3,
        &["S3005"],
    );
    c.fields = r#"{"theme":{"id":"straventa@999.0","state":"unknown"}}"#;
    out.push(c);

    let format = String::from_utf8(theme().to_vec())
        .unwrap()
        .replace("\"theme-format\": 1", "\"theme-format\": 2")
        .replace("\"name\": \"straventa\"", "\"name\": \"office\"");
    let files = Files::build(
        &SOURCE.replace("title:", "theme: office@1.0\ntitle:"),
        ("site-note@1.0", PROFILE.as_bytes()),
        ("office@1.0", format.as_bytes()),
        &normal,
    )
    .signed(&[HANA, BUDI]);
    let mut c = case(
        "theme-format-newer",
        "A theme with a higher theme-format than the program knows",
        "12.1",
        &files,
        3,
        &["S3005", "S3007"],
    );
    c.fields = r#"{"theme":{"id":"office@1.0","state":"unknown"}}"#;
    out.push(c);

    let straventa = String::from_utf8(theme().to_vec()).unwrap();
    let nested = |levels: usize| {
        let inner = format!("{}{}", "[".repeat(levels), "]".repeat(levels));
        format!("\"deep\": {inner}, \"theme-format\": 2")
    };
    for (name, about, id, to, exit, codes, state) in [
        (
            "theme-format-newer-released",
            "A released name with a higher theme-format is newer, not a changed copy",
            "straventa",
            "\"theme-format\": 2".to_string(),
            3,
            ["S3005", "S3007"],
            "unknown",
        ),
        (
            "theme-format-huge",
            "A theme-format of any length of digits is a higher one",
            "office",
            "\"theme-format\": 99999999999999999999999".to_string(),
            3,
            ["S3005", "S3007"],
            "unknown",
        ),
        (
            "theme-format-64-levels",
            "A higher theme-format is seen in a file that is nested 64 levels",
            "office",
            nested(63),
            3,
            ["S3005", "S3007"],
            "unknown",
        ),
        (
            "theme-format-65-levels",
            "A file that is nested too deep is not read, so it is wrong",
            "office",
            nested(64),
            1,
            ["S3004", "S3007"],
            "wrong",
        ),
    ] {
        let changed = straventa
            .replace("\"theme-format\": 1", &to)
            .replace("\"name\": \"straventa\"", &format!("\"name\": \"{id}\""));
        let id = format!("{id}@1.0");
        let files = Files::build(
            &SOURCE.replace("title:", &format!("theme: {id}\ntitle:")),
            ("site-note@1.0", PROFILE.as_bytes()),
            (id.as_str(), changed.as_bytes()),
            &normal,
        )
        .signed(&[HANA, BUDI]);
        let mut c = case(name, about, "12.1", &files, exit, &codes);
        c.fields = match state {
            "unknown" if id == "straventa@1.0" => {
                r#"{"theme":{"id":"straventa@1.0","state":"unknown"}}"#
            }
            "unknown" => r#"{"theme":{"id":"office@1.0","state":"unknown"}}"#,
            _ => r#"{"theme":{"id":"office@1.0","state":"wrong"}}"#,
        };
        out.push(c);
    }

    // Engine versions.
    for (name, about, version, exit, code) in [
        (
            "engine-newer",
            "The PDF was made by a later engine",
            "0.4.0",
            3,
            "S3007",
        ),
        (
            "engine-older",
            "The PDF was made by an older engine that was released",
            "0.2.0",
            3,
            "S3007",
        ),
        (
            "engine-made-up",
            "The PDF names an older engine that was never released",
            "0.1.5",
            1,
            "S3008",
        ),
    ] {
        let mut files = Files::normal(&[BUDI]);
        files.state(&Says {
            engine: version.into(),
            ..normal.clone()
        });
        out.push(case(
            name,
            about,
            "12.1",
            &files.signed(&[HANA, BUDI]),
            exit,
            &[code],
        ));
    }
    let mut c = case(
        "no-engine",
        "The program has no PDF engine",
        "12.1",
        &signed(),
        3,
        &["S3007"],
    );
    c.engine = None;
    c.fields = r#"{"pdf-matches-source":"not-checked","complete":true}"#;
    out.push(c);

    let mut c = case(
        "engine-fails",
        "The PDF engine of the verifier fails. Nothing was compared, and that is still a failure",
        "12.1",
        &signed(),
        1,
        &["S3009"],
    );
    c.engine.as_mut().unwrap().1 = None;
    c.fields = r#"{"pdf-matches-source":"not-checked","complete":true}"#;
    out.push(c);

    let mut c = case(
        "other-author",
        "The user expected another author",
        "12.1",
        &signed(),
        1,
        &["S3011"],
    );
    c.expect_author = Some("dewi@vendor.example");
    out.push(c);
    let mut c = case(
        "other-profile",
        "The user asked for another profile",
        "12.1",
        &signed(),
        1,
        &["S3010"],
    );
    c.require_profile = Some("uat@1.0");
    out.push(c);
    let mut c = case(
        "expected-author-empty",
        "The user expected an author and gave an empty text. It is still checked",
        "12.1",
        &signed(),
        1,
        &["S3011"],
    );
    c.expect_author = Some("");
    out.push(c);
    let mut c = case(
        "required-profile-empty",
        "The user asked for a profile and gave an empty text. It is still checked",
        "12.1",
        &signed(),
        1,
        &["S3010"],
    );
    c.require_profile = Some("");
    out.push(c);
    let mut c = case(
        "expected-author",
        "The author and the profile are the ones the user asked for",
        "12.1",
        &signed(),
        0,
        &[],
    );
    c.expect_author = Some("Hana@Vendor.example");
    c.require_profile = Some("site-note@1.0");
    out.push(c);
}

fn signature_cases(out: &mut Vec<Case>) {
    let all = [BUDI, SITI, ADI];
    let mut c = case(
        "complete",
        "Signed by the author and three signers: a company provider with ES256, Microsoft Entra with a user ID and no email, and Gmail",
        "10",
        &Files::normal(&all).signed(&[HANA, BUDI, SITI, ADI]),
        0,
        &[],
    );
    c.fields = r#"{"status":"preview","complete":true,"content-unchanged":"yes","pdf-matches-source":"yes","final-pdf":"none-supplied","signed":3,"required":3,"missing":[],"rejected":[],"unconfirmed":[],"logins-confirmed":4,"logins":4,"certified":"none-supplied","newer-version":"none-supplied","unused-attachments":[]}"#;
    let mut later = case(
        "complete-later",
        "The same file ten years later. The tokens expired long ago, but each is judged at its own signing time",
        "6",
        &Files::normal(&all).signed(&[HANA, BUDI, SITI, ADI]),
        0,
        &[],
    );
    later.now = NOW + 3652 * DAY;
    out.extend([c, later]);

    let mut c = case(
        "incomplete",
        "Two of three signers have not signed yet",
        "10",
        &Files::normal(&all).signed(&[HANA, BUDI]),
        1,
        &["S4011", "S4011"],
    );
    c.fields = r#"{"complete":false,"signed":1,"required":3,"missing":["siti@bank.example","adi@gmail.com"],"logins-confirmed":2,"logins":2}"#;
    out.push(c);
    out.push(case(
        "no-author",
        "A signer signed, but the author did not",
        "10",
        &Files::normal(&[BUDI]).signed(&[BUDI]),
        1,
        &["S4010"],
    ));

    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    let no = files.sig(BUDI, Some("The gate needs 4 seconds.")).bytes();
    files.add(no.clone());
    let mut c = case(
        "rejected",
        "The signer rejected, with a reason",
        "10",
        &files,
        1,
        &["S4012"],
    );
    c.fields = r#"{"complete":false,"signed":0,"rejected":["budi@client.example"],"missing":[],"logins-confirmed":2,"logins":2}"#;
    out.push(c);
    let mut files = signed();
    files.add(no);
    let mut c = case(
        "signed-and-rejected",
        "A merged file with a signature and a rejection of one person. Both are kept",
        "10",
        &files,
        1,
        &["S4013"],
    );
    c.fields = r#"{"complete":false,"signed":0,"rejected":["budi@client.example"]}"#;
    out.push(c);

    // Signatures that anyone can make. They are claims and are not counted.
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    files.add(files.forged(BUDI, Some("no")).bytes());
    let mut c = case(
        "forged-rejection",
        "Someone without a login made a rejection in the name of Budi. It is reported, but he counts as missing",
        "4.5",
        &files,
        1,
        &["S4011", "S5007"],
    );
    c.fields = r#"{"complete":false,"signed":0,"missing":["budi@client.example"],"rejected":[],"logins":2,"logins-confirmed":1}"#;
    out.push(c);
    let mut files = signed();
    files.add(files.forged(BUDI, Some("no")).bytes());
    let mut c = case(
        "forged-rejection-of-signed",
        "Budi signed, and someone added a rejection in his name. His signature still counts",
        "4.5",
        &files,
        1,
        &["S5007"],
    );
    c.fields = r#"{"complete":true,"signed":1,"missing":[],"rejected":[],"logins":2,"logins-confirmed":2}"#;
    out.push(c);
    let mut files = Files::normal(&[BUDI]);
    files.add(files.forged(HANA, None).bytes());
    files.add(files.forged(BUDI, None).bytes());
    let mut c = case(
        "forged-everybody",
        "Someone without a login made the signatures of everybody",
        "4.5",
        &files,
        1,
        &["S4010", "S4011", "S5007", "S5007"],
    );
    c.fields = r#"{"complete":false,"signed":0,"missing":["budi@client.example"],"logins":2,"logins-confirmed":0}"#;
    out.push(c);

    // Broken signature files. Budi then counts as missing.
    let mut broken = |name: &str, about, spec, change: &dyn Fn(&Files, Sig) -> Vec<u8>, code| {
        let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
        let sig = files.sig(BUDI, None);
        let bytes = change(&files, sig);
        files.add(bytes);
        let mut c = case(name, about, spec, &files, 1, &[code, "S4011"]);
        c.fields = r#"{"signed":0,"logins":1,"logins-confirmed":1}"#;
        out.push(c);
    };
    broken(
        "signature-junk",
        "A signature file that is not JSON",
        "4.3",
        &|_, _| b"junk".to_vec(),
        "S4001",
    );
    broken(
        "signature-space",
        "A signature file with a space that its one spelling does not have",
        "4.3",
        &|_, s| {
            String::from_utf8(s.bytes())
                .unwrap()
                .replace("\"login\":", "\"login\": ")
                .into_bytes()
        },
        "S4001",
    );
    broken(
        "record-author-rejects",
        "A record in which the author rejects",
        "4.1",
        &|f, _| {
            let record = record_json(&f.statement_hash(), "author", Some("no"));
            Sig::new("x", record, |n| {
                provider_of(HANA).token(&with_times(&claims(HANA, n), NOW - 60))
            })
            .bytes()
        },
        "S4003",
    );
    broken(
        "other-statement",
        "A real signature of the signer for another document",
        "4.1",
        &|_, _| {
            let record = record_json(&hex(&sha(b"another document")), "signer", None);
            Sig::new("x", record, |n| {
                provider_of(BUDI).token(&with_times(&claims(BUDI, n), NOW - 60))
            })
            .bytes()
        },
        "S4004",
    );
    broken(
        "decision-changed",
        "A rejection was turned into a signature. The Ed25519 signature is for the rejection",
        "4.2",
        &|f, s| {
            let mut no = f.sig(BUDI, Some("no"));
            no.record = s.record;
            no.bytes()
        },
        "S4005",
    );
    broken(
        "signature-small-order-r",
        "The signer built a signature whose `R` is of small order. The plain Ed25519 equation holds",
        "4.2",
        &|_, mut s| {
            use curve25519_dalek::scalar::{clamp_integer, Scalar};
            use sha2::{Digest, Sha512};
            let pae = format!("DSSEv1 {} {TYPE} {} {}", TYPE.len(), s.record.len(), s.record);
            let mut r = [0; 32];
            r[0] = 1; // the identity
            let secret: [u8; 64] = Sha512::digest(s.key.to_bytes()).into();
            let a = Scalar::from_bytes_mod_order(clamp_integer(secret[..32].try_into().unwrap()));
            let k = Sha512::new()
                .chain_update(r)
                .chain_update(s.key.verifying_key().as_bytes())
                .chain_update(pae);
            let k = Scalar::from_bytes_mod_order_wide(&k.finalize().into());
            s.signature = [r, (k * a).to_bytes()].concat();
            s.bytes()
        },
        "S4005",
    );
    broken(
        "nonce-of-another-login",
        "A normal login of the signer, but for something else. This is how a copied token looks",
        "4.4",
        &|_, mut s| {
            s.token = provider_of(BUDI).token(&with_times(&claims(BUDI, "n-0S6_WzA2Mj"), NOW - 60));
            s.bytes()
        },
        "S4006",
    );
    broken(
        "person-not-named",
        "Someone at the same company signed, but the statement does not name them",
        "6",
        &|f, _| {
            f.sig_with(BUDI, None, |n| {
                let claims = claims(BUDI, n).replace(BUDI, "eka@client.example");
                provider_of(BUDI).token(&with_times(&claims, NOW - 60))
            })
            .bytes()
        },
        "S4007",
    );
    broken(
        "author-as-signer",
        "The author made a record with the role of a signer",
        "6",
        &|f, _| {
            let record = record_json(&f.statement_hash(), "signer", None);
            Sig::new("x", record, |n| {
                provider_of(HANA).token(&with_times(&claims(HANA, n), NOW - 60))
            })
            .bytes()
        },
        "S4007",
    );
    broken(
        "token-alg-none",
        "The token has the algorithm none and no signature",
        "6",
        &|f, _| {
            f.sig_with(BUDI, None, |n| {
                let claims = with_times(&claims(BUDI, n), NOW - 60);
                format!(
                    "{}.{}.",
                    b64url(br#"{"alg":"none","kid":"client-1"}"#),
                    b64url(claims.as_bytes())
                )
            })
            .bytes()
        },
        "S5002",
    );
    broken(
        "token-alg-hs256",
        "The token has the algorithm HS256. A weak program would use the public key as a password",
        "6",
        &|f, _| {
            f.sig_with(BUDI, None, |n| {
                provider_of(BUDI).token_with(
                    r#"{"alg":"HS256","kid":"client-1"}"#,
                    &with_times(&claims(BUDI, n), NOW - 60),
                )
            })
            .bytes()
        },
        "S5002",
    );
    broken(
        "token-crit",
        "The token header has crit",
        "6",
        &|f, _| {
            f.sig_with(BUDI, None, |n| {
                provider_of(BUDI).token_with(
                    r#"{"alg":"ES256","kid":"client-1","crit":["x"],"x":1}"#,
                    &with_times(&claims(BUDI, n), NOW - 60),
                )
            })
            .bytes()
        },
        "S5002",
    );
    broken(
        "token-junk",
        "The token does not have three parts",
        "6",
        &|f, _| f.sig_with(BUDI, None, |_| "a.b".into()).bytes(),
        "S5001",
    );

    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    let bytes = files.sig(BUDI, None).bytes();
    files.add_as(&hex(&sha(b"other")), bytes);
    out.push(case(
        "signature-name",
        "The name of a signature file does not fit its bytes",
        "4.5",
        &files,
        1,
        &["S4002", "S4011"],
    ));
}

/// The signature is not broken, but the login is not confirmed. So it is not
/// counted, and the person counts as missing.
fn login_cases(out: &mut Vec<Case>) {
    let mut add = |name: &str, about, files: Files, code: &'static str| {
        // In the cases named after Google the author is the unconfirmed one,
        // except in the one with a user ID.
        let author = name.starts_with("google-") && name != "google-no-email";
        let missing = if author { "S4010" } else { "S4011" };
        let mut c = case(name, about, "6", &files, 1, &[code, missing]);
        c.fields = if name.ends_with("email-null") {
            // A token that names nobody makes the file broken, not unconfirmed.
            r#"{"complete":false,"signed":0,"logins":1,"logins-confirmed":1}"#
        } else if author {
            r#"{"complete":false,"signed":1,"missing":[],"logins":2,"logins-confirmed":1}"#
        } else {
            r#"{"complete":false,"signed":0,"rejected":[],"logins":2,"logins-confirmed":1}"#
        };
        out.push(c);
    };
    let azp = |s: String| format!(r#"{s},"azp":"other-app""#);
    let other_app = |s: String| s.replace(APP, "other-app");
    add(
        "app-unknown",
        "The login was made for an app that is not in the trusted list. An unrelated sign-in could have been used",
        budi_claims(other_app),
        "S5006",
    );
    add(
        "app-list",
        "The token is for two apps",
        budi_claims(|s| {
            s.replace(
                r#""aud":"tegas-signing""#,
                r#""aud":["tegas-signing","other-app"]"#,
            )
        }),
        "S5006",
    );
    add(
        "app-azp",
        "The token was given to another app",
        budi_claims(azp),
        "S5006",
    );
    add(
        "email-not-verified",
        "The provider says that the email is not verified",
        budi_claims(|s| s.replace(r#""email_verified":true"#, r#""email_verified":false"#)),
        "S5013",
    );
    add(
        "email-verified-missing",
        "The provider does not say whether the email is verified",
        budi_claims(|s| s.replace(r#","email_verified":true"#, "")),
        "S5013",
    );
    add(
        "google-no-hd",
        "A private Google account with a company address. Its domain does not manage it",
        hana(|s| s.replace(r#""hd":"vendor.example","#, "")),
        "S5014",
    );
    add(
        "google-other-hd",
        "The Google account is managed by another domain",
        hana(|s| s.replace(r#""hd":"vendor.example""#, r#""hd":"other.example""#)),
        "S5014",
    );
    add(
        "google-not-verified",
        "Google did not verify the address",
        hana(|s| s.replace(r#""email_verified":true"#, r#""email_verified":false"#)),
        "S5013",
    );
    add(
        "entra-other-tenant",
        "The token names another Microsoft organisation",
        siti(|s| {
            s.replace(
                &format!(r#""tid":"{TENANT}""#),
                r#""tid":"99999999-2222-4333-8444-555555555555""#,
            )
        }),
        "S5008",
    );
    add(
        "entra-other-user",
        "The email fits, but the permanent user ID does not",
        siti(|s| {
            s.replace(SITI_ID, "bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee")
                + r#","email":"siti@bank.example""#
        }),
        "S5015",
    );
    add(
        "entra-domain-not-verified",
        "Microsoft says that the owner of the email domain is not verified",
        siti(|s| s + r#","email":"siti@bank.example","xms_edov":false"#),
        "S5013",
    );
    let mut says = Says::new(&[ADI]);
    says.signers[0].user_id = Some("1002".into());
    let mut files = Files::normal(&[ADI]);
    files.state(&says);
    let mut files = files.signed(&[HANA]);
    let sig = files
        .sig_with(ADI, None, |n| {
            let claims =
                claims(ADI, n).replace(r#","email":"adi@gmail.com","email_verified":true"#, "");
            provider_of(ADI).token(&with_times(&claims, NOW - 60))
        })
        .bytes();
    files.add(sig);
    add(
        "google-no-email",
        "The user ID fits, but Google did not send the email",
        files,
        "S5016",
    );
    for (name, about, person, claimed) in [
        (
            "email-null",
            "The token has an email that is null. It names nobody, also with the right user ID",
            BUDI,
            claims(BUDI, "NONCE").replace(&format!(r#""email":"{BUDI}""#), r#""email":null"#),
        ),
        (
            "entra-email-null",
            "The same for Microsoft, which may leave the email out but not send null",
            SITI,
            claims(SITI, "NONCE") + r#","email":null"#,
        ),
    ] {
        let mut says = Says::new(&[person]);
        if person == BUDI {
            says.signers[0].user_id = Some("u-7".into());
        }
        let mut files = Files::normal(&[person]);
        files.state(&says);
        let mut files = files.signed(&[HANA]);
        let sig = files.sig_with(person, None, |n| {
            let claimed = claimed.replace("NONCE", n);
            provider_of(person).token(&with_times(&claimed, NOW - 60))
        });
        files.add(sig.bytes());
        add(name, about, files, "S4007");
    }
    let mut says = Says::new(&[BUDI]);
    says.author.user_id = Some("x9".into());
    let mut files = Files::normal(&[BUDI]);
    files.state(&says);
    let sig = files
        .sig_with(HANA, None, |n| {
            let claims = claims(HANA, n).replace(
                &format!(r#""email":"{HANA}","email_verified":true"#),
                r#""oid":"x9""#,
            );
            provider_of(HANA).token(&with_times(&claims, NOW - 60))
        })
        .bytes();
    files.add(sig);
    add(
        "google-no-email-other-user",
        "Google sent no email, and the user ID field is not the one in the statement. The user ID is checked first",
        files.signed(&[BUDI]),
        "S5015",
    );
    add(
        "token-nbf-negative",
        "`nbf` is not a whole number from 0",
        budi_claims(|s| s + r#","nbf":-1"#),
        "S5012",
    );
    let client = provider_of(BUDI);
    let normal = |n: &str| with_times(&claims(BUDI, n), NOW - 60);
    add(
        "key-unknown",
        "The key list does not have the key of the token",
        budi(|n| client.token_with(r#"{"alg":"ES256","kid":"client-2"}"#, &normal(n))),
        "S5007",
    );
    add(
        "key-in-token",
        "A forger signed with a new key and put it in the token header. It is never used",
        budi(|n| {
            let forger = SecretKey::ec("forger");
            let header = format!(
                r#"{{"alg":"ES256","kid":"client-1","jwk":{}}}"#,
                forger.jwk("client-1")
            );
            let fake = Provider {
                issuer: CLIENT_ISSUER,
                kid: "client-1",
                key: forger,
            };
            fake.token_with(&header, &normal(n))
        }),
        "S5010",
    );
    add(
        "key-confusion",
        "The token says RS256, but the key with this ID is for ES256",
        budi(|n| client.token_with(r#"{"alg":"RS256","kid":"client-1"}"#, &normal(n))),
        "S5009",
    );
    add(
        "token-changed",
        "The signature of the token was replaced",
        budi(|n| {
            let token = client.token(&normal(n));
            let cut = token.rfind('.').unwrap();
            format!("{}.{}", &token[..cut], b64url(&client.key.sign(b"other")))
        }),
        "S5010",
    );
    add(
        "token-future",
        "The token is from the future",
        budi(|n| client.token(&with_times(&claims(BUDI, n), NOW + 3600))),
        "S5012",
    );
    add(
        "token-long",
        "The token is valid for a year",
        budi(|n| {
            client.token(&format!(
                r#"{{{},"iat":{},"exp":{}}}"#,
                claims(BUDI, n),
                NOW - 60,
                NOW + 365 * DAY
            ))
        }),
        "S5012",
    );

    // One company's provider vouches for another company's address.
    let eve = "eve@bank.example";
    let mut files = Files::normal(&[eve]).signed(&[HANA]);
    let sig = files
        .sig_with(eve, None, |n| {
            provider_of(BUDI).token(&with_times(&claims(BUDI, n).replace(BUDI, eve), NOW - 60))
        })
        .bytes();
    files.add(sig);
    add(
        "domain-of-another-company",
        "The provider of client.example vouches for an address at bank.example",
        files,
        "S5005",
    );

    // Other lists of the verifier.
    let mut list = |name: &str,
                    about,
                    trusted: Option<String>,
                    keys: Option<String>,
                    codes: &[&'static str]| {
        let mut c = case(
            name,
            about,
            "8",
            &signed(),
            if codes.is_empty() { 0 } else { 1 },
            codes,
        );
        c.trusted = trusted;
        c.keys = keys;
        out.push(c);
    };
    let nobody = "{\"trusted-list-version\": 1, \"entries\": []}\n";
    list(
        "nobody-trusted",
        "The trusted list is empty",
        Some(nobody.into()),
        None,
        &["S4010", "S4011", "S5003", "S5003"],
    );
    let client_key = |first: &str, last: &str, before: &str, gone: &str| {
        let text = keys_json();
        let at = text.find("\"kid\": \"client-1\"").unwrap();
        let (head, tail) = text.split_at(at);
        let tail = tail
            .replace("2026-12-01T00:00:00Z", first)
            .replace("2026-12-24T10:00:00Z", last)
            .replace(
                "\"not-seen-at\": null",
                &format!("\"not-seen-at\": {before}"),
            )
            .replace("\"gone-at\": null", &format!("\"gone-at\": {gone}"));
        Some(format!("{head}{tail}"))
    };
    list(
        "key-retired",
        "The provider had withdrawn the key two days before the login. A leaked old key looks like this",
        None,
        client_key("2026-12-01T00:00:00Z", "2026-12-20T00:00:00Z", "null", "\"2026-12-22T09:00:00Z\""),
        &["S4011", "S5011"],
    );
    list(
        "key-retired-margin",
        "The key was last seen four days before, and was gone 23 hours before the login. That is inside the margin",
        None,
        client_key("2026-12-01T00:00:00Z", "2026-12-20T00:00:00Z", "null", "\"2026-12-23T11:00:00Z\""),
        &[],
    );
    list(
        "key-not-yet",
        "The key was not there yet at a look two days after the login",
        None,
        client_key(
            "2026-12-28T00:00:00Z",
            "2026-12-28T00:00:00Z",
            "\"2026-12-26T10:00:00Z\"",
            "null",
        ),
        &["S4011", "S5011"],
    );
    list(
        "key-first-look-later",
        "The key was first fetched after the login, and nobody looked before",
        None,
        client_key(
            "2027-01-10T00:00:00Z",
            "2027-01-10T00:00:00Z",
            "null",
            "null",
        ),
        &[],
    );
    list(
        "key-list-old",
        "The key list was last updated four days before the login",
        None,
        client_key(
            "2026-12-01T00:00:00Z",
            "2026-12-20T00:00:00Z",
            "null",
            "null",
        ),
        &["S4011", "S5011"],
    );
}

fn stamp_cases(out: &mut Vec<Case>) {
    let root = Authority::new("Fake stamp root", Use::Root, None);
    let tsa = Authority::new("Fake stamp service", Use::Stamp, Some(&root));
    let stamped_by = |tsa: &Authority, hash: Option<[u8; 32]>, at| {
        let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
        let mut sig = files.sig(BUDI, None);
        sig.timestamp = Some(tsa.stamp(&hash.unwrap_or(sig.stamped_hash()), at));
        files.add(sig.bytes());
        files
    };
    let stamped = |hash, at| stamped_by(&tsa, hash, at);
    for (name, about, usage) in [
        (
            "timestamp-usage-not-critical",
            "The certificate of the time stamp has a usage that is not critical. The signature still counts",
            Use::StampNotCritical,
        ),
        (
            "timestamp-usage-wider",
            "The certificate of the time stamp has more usages than `timeStamping`. The signature still counts",
            Use::StampWider,
        ),
        (
            "timestamp-usage-missing",
            "The certificate of the time stamp has no extended key usage. The signature still counts",
            Use::StampNoUsage,
        ),
    ] {
        let odd = Authority::new("Fake stamp service", usage, Some(&root));
        let files = stamped_by(&odd, None, NOW);
        let mut c = case(name, about, "9", &files, 3, &["S4009"]);
        c.roots[0] = vec![root.cert.clone()];
        c.fields = r#"{"complete":true,"signed":1}"#;
        out.push(c);
    }
    let mut c = case(
        "timestamp",
        "A signature with a time stamp that leads to a root of the verifier",
        "9",
        &stamped(None, NOW),
        0,
        &[],
    );
    c.roots[0] = vec![root.cert.clone()];
    out.push(c);
    out.push(case(
        "timestamp-no-root",
        "The same time stamp, but the verifier has no root for it. The signature still counts",
        "9",
        &stamped(None, NOW),
        3,
        &["S4009"],
    ));
    for (name, about, files) in [
        (
            "timestamp-other-hash",
            "The time stamp is for something else",
            stamped(Some([7; 32]), NOW),
        ),
        (
            "timestamp-late",
            "The time stamp was taken two days after the login",
            stamped(None, NOW + 2 * DAY),
        ),
    ] {
        let mut c = case(name, about, "9", &files, 1, &["S4008", "S4011"]);
        c.now = NOW + 3 * DAY;
        c.roots[0] = vec![root.cert.clone()];
        out.push(c);
    }
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    let mut sig = files.sig(BUDI, None);
    sig.timestamp = Some(vec![0x30; 65537]);
    files.add(sig.bytes());
    out.push(case(
        "timestamp-too-large",
        "A time stamp of more than 65536 bytes",
        "4.3",
        &files,
        1,
        &["S4001", "S4011"],
    ));
}

/// An RSA key that signs with SHA-512, over a message digest with SHA-256.
fn rsa_sha512() -> OtherKey {
    use rsa::traits::PublicKeyParts;
    use sha2::{Digest, Sha512};
    let SecretKey::Rsa(key) = SecretKey::rsa("Fake e-Meterai RSA") else {
        unreachable!()
    };
    // A zero byte keeps the number positive.
    let n = key.n().to_be_bytes_trimmed_vartime();
    let numbers = der(0x30, &[&der(0x02, &[&[0], &n]), &der(0x02, &[&[1, 0, 1]])]);
    let id = der(0x30, &[&oid("1.2.840.113549.1.1.1"), &[5, 0]]);
    OtherKey {
        info: der(0x30, &[&id, &der(0x03, &[&[0], &numbers])]),
        algorithm: "1.2.840.113549.1.1.13",
        sign: Box::new(move |signed| {
            key.sign(rsa::Pkcs1v15Sign::new::<Sha512>(), &Sha512::digest(signed))
                .unwrap()
        }),
    }
}

fn final_cases(out: &mut Vec<Case>) {
    let files = signed();
    let mut cut = files.zip();
    cut.truncate(cut.len() - 1);
    let mut c = case(
        "final-of-unreadable",
        "The sealed file is cut off. Nothing is compared with the final PDF",
        "12.2",
        &files,
        1,
        &["S1002"],
    );
    c.sealed = cut;
    c.final_pdf = Some(b"%PDF-1.7\n".to_vec());
    c.fields = r#"{"final-pdf":"not-checked","statement":null}"#;
    out.push(c);
    let page = |name: &str, email: &str, provider: &str, decision: &str| PageLine {
        name: name.into(),
        email: email.into(),
        provider: provider.into(),
        decision: decision.into(),
        time: "2026-12-24T09:59:00Z".into(),
    };
    let make = |files: &Files, version: &'static str, attach: bool| {
        let mut base = files
            .0
            .iter()
            .find(|f| f.0 == "document.pdf")
            .unwrap()
            .1
            .clone();
        base.extend(
            format!(
                "\n%tegas-final 1-preview engine={version} attach={}\n",
                if attach { "yes" } else { "no" }
            )
            .bytes(),
        );
        let page = SignaturePage {
            title: "Gate check".into(),
            statement: files.statement_hash(),
            source: String::new(),
            engine: version.into(),
            author: page("Hana", HANA, GOOGLE, "Author sealed"),
            signers: vec![page("Budi", BUDI, CLIENT_ISSUER, "Signed")],
            notes: vec![],
        };
        FakeEngine { version }
            .add_signature_page(&base, &page, attach.then(|| files.zip()).as_deref())
            .unwrap()
    };
    let good = make(&files, engine::VERSION, false);
    let mut asked = Vec::new();
    let sealed_pdf = files.0[2].1.clone();
    let mut add = |name: &str, about, pdf: Vec<u8>, exit, codes: &[&'static str], fields| {
        let mut c = case(name, about, "12.2", &files, exit, codes);
        c.engine.as_mut().unwrap().2 = Some(good.clone());
        c.final_pdf = Some(pdf);
        c.fields = fields;
        out.push(c);
    };
    let differs = r#"{"certified":"not-checked","final-pdf":"does-not-match","content-unchanged":"yes","complete":true}"#;
    let open = r#"{"final-pdf":"not-confirmed","content-unchanged":"yes","complete":true}"#;
    add(
        "final",
        "The final PDF was made from this sealed file",
        good.clone(),
        0,
        &[],
        r#"{"final-pdf":"matches","certified":"no","pdf-signatures":[]}"#,
    );
    let mut changed = good.clone();
    changed[200] ^= 1;
    add(
        "final-page-changed",
        "A byte of the sealed pages was changed",
        changed,
        1,
        &["S7002"],
        differs,
    );
    let mut changed = good.clone();
    let at = good.len() - 700;
    changed[at] ^= 1;
    add(
        "final-signature-page-changed",
        "A byte of the signature page was changed",
        changed,
        1,
        &["S7002"],
        differs,
    );
    add(
        "final-escaped-name",
        "A PDF signature from outside Tegas whose name is written /Byte#52ange. A PDF reader knows it as /ByteRange",
        Authority::new("Fake Office Signer", Use::Document, None).sign_pdf_as(
            &good,
            NOW + DAY,
            "/Byte#52ange",
        ),
        1,
        &["S7005", "S7006"],
        r#"{"final-pdf":"not-confirmed","certified":"no"}"#,
    );
    for (name, about, author, profile, code) in [
        (
            "final-other-author",
            "A good final PDF, and the user expected another author. The PDF is still compared",
            Some("dewi@vendor.example"),
            None,
            "S3011",
        ),
        (
            "final-other-profile",
            "A good final PDF, and the user asked for another profile. The PDF is still compared",
            None,
            Some("uat@1.0"),
            "S3010",
        ),
    ] {
        let mut c = case(name, about, "12.2", &files, 1, &[code]);
        c.engine.as_mut().unwrap().2 = Some(good.clone());
        c.final_pdf = Some(good.clone());
        c.expect_author = author;
        c.require_profile = profile;
        c.fields = r#"{"final-pdf":"matches"}"#;
        asked.push(c);
    }
    add(
        "final-cut",
        "The signature page was cut off",
        sealed_pdf.clone(),
        1,
        &["S7003"],
        differs,
    );
    add(
        "final-added",
        "Something without a signature was added behind the final PDF",
        [&good[..], b"% more\n"].concat(),
        3,
        &["S7005"],
        open,
    );

    let stamp_root = Authority::new("Fake Meterai Root", Use::Root, None);
    let stamp = Authority::new("Fake e-Meterai Service", Use::Document, Some(&stamp_root));
    let stamped = stamp.sign_pdf(&good, NOW + DAY);
    add(
        "final-stamp-not-confirmed",
        "A stamp that calls itself e-Meterai. The verifier has no root for it",
        stamped.clone(),
        3,
        &["S7005", "S7007"],
        open,
    );
    let mut broken = stamped.clone();
    let at = good.len() + 12;
    broken[at] ^= 1;
    add(
        "final-stamp-broken",
        "The stamped file was changed after stamping",
        broken,
        1,
        &["S7005", "S7006"],
        open,
    );
    let certified_root = Authority::new("Fake Root CA Indonesia", Use::Root, None);
    let certified = Authority::new("Fake PSrE Signer", Use::Document, Some(&certified_root));
    add(
        "final-certified-not-allowed",
        "A signature that calls itself certified, for a profile that does not allow it",
        certified.sign_pdf(&good, NOW + DAY),
        1,
        &["S7005", "S7006"],
        r#"{"final-pdf":"not-confirmed","certified":"not-confirmed"}"#,
    );
    let other = Authority::new("Fake Office Signer", Use::Document, None);
    add(
        "final-other-signature",
        "A PDF signature from outside Tegas",
        other.sign_pdf(&good, NOW + DAY),
        1,
        &["S7005", "S7006"],
        open,
    );
    let mut c = case(
        "final-stamp-confirmed",
        "A stamp that leads to a root of the verifier. The pages are still not confirmed",
        "12.2",
        &files,
        3,
        &["S7005"],
    );
    c.engine.as_mut().unwrap().2 = Some(good.clone());
    c.final_pdf = Some(stamped);
    c.roots[1] = vec![stamp_root.cert.clone()];
    c.fields = open;
    out.push(c);

    // The rules of section 12.3 for stamps, each with a root of the verifier.
    let mut stamp_case = |name: &str, about, pdf: Vec<u8>, confirmed: bool| {
        let codes: &[&str] = if confirmed {
            &["S7005"]
        } else {
            &["S7005", "S7007"]
        };
        let mut c = case(name, about, "12.3", &files, 3, codes);
        c.engine.as_mut().unwrap().2 = Some(good.clone());
        c.final_pdf = Some(pdf);
        c.roots[1] = vec![stamp_root.cert.clone()];
        c.fields = open;
        asked.push(c);
    };
    let chained = |signer: &Authority, chain: &[&Authority], inside| {
        signer.sign_pdf_with(&good, NOW + DAY, "/ByteRange", chain, inside)
    };
    let service = "Fake e-Meterai Service";
    // CAs under the root, the one that signs the signer's certificate last.
    let chain = |names: &[&'static str]| {
        let mut cas: Vec<Authority> = Vec::new();
        for name in names {
            let issuer = cas.last().unwrap_or(&stamp_root);
            let next = Authority::new(name, Use::Root, Some(issuer));
            cas.push(next);
        }
        let signer = Authority::new(service, Use::Document, cas.last());
        chained(&signer, &cas.iter().collect::<Vec<_>>(), false)
    };
    stamp_case(
        "final-stamp-chain-of-six",
        "A stamp with a chain of 6 certificates, the most that is allowed",
        chain(&["CA 1", "CA 2", "CA 3", "CA 4"]),
        true,
    );
    stamp_case(
        "final-stamp-chain-of-seven",
        "A stamp with a chain of 7 certificates",
        chain(&["CA 1", "CA 2", "CA 3", "CA 4", "CA 5"]),
        false,
    );
    let limited = Authority::new("Limited CA", Use::CaBelow(0), Some(&stamp_root));
    let below = Authority::new("CA below", Use::Root, Some(&limited));
    let signer = Authority::new(service, Use::Document, Some(&below));
    stamp_case(
        "final-stamp-path-length",
        "A CA with a path length limit of 0 has another CA below it",
        chained(&signer, &[&below, &limited], false),
        false,
    );
    let signer = Authority::new(service, Use::Encipher, Some(&stamp_root));
    stamp_case(
        "final-stamp-key-usage",
        "The key usage of the signing certificate does not allow signing",
        chained(&signer, &[], false),
        false,
    );
    let signer = Authority::with_key(service, Use::Document, Some(&stamp_root), rsa_sha512());
    stamp_case(
        "final-stamp-two-hashes",
        "An RSA signature with SHA-512 over a message digest with SHA-256",
        chained(&signer, &[], false),
        true,
    );
    stamp_case(
        "final-stamp-content-inside",
        "A signature that holds the content, so it is not detached",
        chained(&stamp, &[], true),
        false,
    );
    let second = Authority::new("Fake PSrE Signer 2", Use::Document, None);
    let mut c = case(
        "final-certified-one-of-two",
        "Two signatures that call themselves certified, one confirmed and one not",
        "12.4",
        &files,
        1,
        &["S7005", "S7006", "S7006"],
    );
    c.engine.as_mut().unwrap().2 = Some(good.clone());
    c.final_pdf = Some(second.sign_pdf(&certified.sign_pdf(&good, NOW + DAY), NOW + DAY));
    c.roots[2] = vec![certified_root.cert.clone()];
    c.fields = r#"{"final-pdf":"not-confirmed","certified":"not-confirmed"}"#;
    asked.push(c);

    // Other engines, and another sealed file.
    for (name, about, version, exit, code) in [
        (
            "final-engine-newer",
            "The final PDF was made by a later engine",
            "0.4.0",
            3,
            "S7004",
        ),
        (
            "final-engine-made-up",
            "The final PDF names an engine that was never released",
            "0.1.5",
            1,
            "S3008",
        ),
    ] {
        let mut c = case(name, about, "12.2", &files, exit, &[code]);
        c.final_pdf = Some(make(&files, version, false));
        out.push(c);
    }
    let other = Files::normal(&[ADI]).signed(&[HANA, ADI]);
    let mut c = case(
        "final-of-another-file",
        "The final PDF has the same pages, but was made from a sealed file with other signers",
        "12.2",
        &other,
        1,
        &["S7002"],
    );
    let mut own = good.clone();
    own.truncate(sealed_pdf.len() + 48);
    own.extend(b"% the page of the other file\n");
    c.engine.as_mut().unwrap().2 = Some(own);
    c.final_pdf = Some(good.clone());
    out.push(c);
    let attached = make(&files, engine::VERSION, true);
    let mut c = case(
        "final-attached",
        "The final PDF carries the sealed file",
        "11",
        &files,
        0,
        &[],
    );
    c.engine.as_mut().unwrap().2 = Some(attached.clone());
    c.final_pdf = Some(attached);
    out.push(c);

    // A changed tool can make a final PDF of any file. The page then says
    // "Signed" for people who did not.
    let missing = Files::normal(&[BUDI]).signed(&[HANA]);
    let mut rejected = missing.clone();
    rejected.add(
        rejected
            .sig(BUDI, Some("The gate needs 4 seconds."))
            .bytes(),
    );
    for (name, about, files, code) in [
        (
            "final-of-incomplete",
            "Someone made a final PDF of a file that Budi did not sign. Its page says that he did",
            &missing,
            "S4011",
        ),
        (
            "final-of-rejected",
            "Someone made a final PDF of a file that Budi rejected. Its page says that he signed",
            &rejected,
            "S4012",
        ),
    ] {
        let false_page = make(files, engine::VERSION, false);
        let mut c = case(name, about, "12.2", files, 1, &[code, "S7002"]);
        c.engine.as_mut().unwrap().2 = Some(false_page.clone());
        c.final_pdf = Some(false_page);
        c.fields = r#"{"final-pdf":"does-not-match","certified":"not-checked","complete":false}"#;
        out.push(c);
    }

    // The page fits, but this verifier cannot confirm who signed.
    let mut unknown = files.clone();
    let bytes = unknown.forged(BUDI, None).bytes();
    let own = unknown.0.pop().unwrap().0;
    assert!(own.starts_with("signatures/"));
    unknown = Files(
        unknown
            .0
            .into_iter()
            .filter(|f| !f.0.starts_with("signatures/"))
            .collect(),
    )
    .signed(&[HANA]);
    unknown.add(bytes);
    let page_of_forged = make(&unknown, engine::VERSION, false);
    let mut c = case(
        "final-of-forged",
        "Someone made Budi's signature without a login, and a final PDF that shows it. The PDF fits the sealed file, but nothing confirms the person",
        "12.2",
        &unknown,
        1,
        &["S4011", "S5007"],
    );
    c.engine.as_mut().unwrap().2 = Some(page_of_forged.clone());
    c.final_pdf = Some(page_of_forged);
    c.fields = r#"{"final-pdf":"not-confirmed","complete":false}"#;
    out.push(c);

    // The attached sealed file holds an attachment that is a signed PDF.
    let mut inner = Files::normal(&[BUDI]);
    *inner.get("attachments/gate-01.txt") =
        Authority::new("Fake Office Signer", Use::Document, None).sign_pdf(&sealed_pdf, NOW);
    *inner.get("document.pdf") = engine_pdf(&inner);
    inner.state(&Says::new(&[BUDI]));
    let inner = inner.signed(&[HANA, BUDI]);
    let mut c = case(
        "final-attached-signed-pdf",
        "A later engine attached the sealed file, which holds a signed PDF as evidence. That is not a signature on the final PDF",
        "12.2",
        &inner,
        3,
        &["S7004"],
    );
    c.final_pdf = Some(make(&inner, "0.4.0", true));
    c.fields = r#"{"final-pdf":"not-checked","pdf-signatures":[]}"#;
    out.push(c);

    let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let mut c = case(
        "key-company-differs",
        "A company's list has another key under the ID of the provider's key. The provider's key counts",
        "8",
        &files,
        0,
        &[],
    );
    c.keys = Some(keys_with_a_company_key());
    out.push(c);

    // Nobody compared this `document.pdf`, so no page is added to it.
    let mut later = Files::normal(&[BUDI]);
    later.state(&Says {
        engine: "0.4.0".into(),
        ..Says::new(&[BUDI])
    });
    let later = later.signed(&[HANA, BUDI]);
    let mut c = case(
        "final-source-not-compared",
        "The statement names a later engine and the marker names this one. The PDF in the sealed file is not read, and no page is made",
        "12.2",
        &later,
        3,
        &["S3007", "S7004"],
    );
    c.final_pdf = Some(make(&later, engine::VERSION, false));
    c.fields = r#"{"pdf-matches-source":"not-checked","final-pdf":"not-checked"}"#;
    out.push(c);

    // Newer versions.
    let mut next = Files::normal(&[BUDI]);
    next.state(&Says {
        version: "2".into(),
        previous: Some(files.statement_hash()),
        ..Says::new(&[BUDI])
    });
    let mut unsigned = case(
        "newer-not-confirmed",
        "The user supplied a file that calls itself the next version. Its author did not sign",
        "12.1",
        &files,
        0,
        &[],
    );
    unsigned.others = vec![next.zip()];
    let mut third = Files::normal(&[BUDI]);
    third.state(&Says {
        version: "3".into(),
        previous: Some(next.statement_hash()),
        ..Says::new(&[BUDI])
    });
    let third = third.signed(&[HANA]).zip();
    for (name, about, others, fields) in [
        (
            "newer-not-linked",
            "The user supplied version 3, but not version 2, which links it to this one",
            vec![third.clone()],
            r#"{"newer-version":"not-confirmed"}"#,
        ),
        (
            "newer-linked",
            "The user supplied versions 2 and 3. Version 3 names version 2, which names this one. Only the author of version 3 signed",
            vec![third, next.zip()],
            r#"{"newer-version":"supplied"}"#,
        ),
        (
            "newer-unreadable",
            "The user supplied a newer version that was cut off",
            vec![next.zip()[..500].to_vec()],
            r#"{"newer-version":"not-confirmed"}"#,
        ),
    ] {
        let mut c = case(name, about, "12.1", &files, 0, &[]);
        c.others = others;
        c.fields = fields;
        out.push(c);
    }
    unsigned.fields = r#"{"newer-version":"not-confirmed"}"#;
    let mut c = case(
        "newer-supplied",
        "The user supplied the next version, signed by the same author",
        "12.1",
        &files,
        0,
        &[],
    );
    c.others = vec![next.signed(&[HANA]).zip()];
    c.fields = r#"{"newer-version":"supplied"}"#;
    out.extend([unsigned, c]);
    out.extend(asked);
}

/// The key list of the cases, with another key under the ID of Budi's provider
/// from the list of a company.
fn keys_with_a_company_key() -> String {
    let p = providers();
    let made_up = SecretKey::ec("evil");
    let record = format!(
        "    {{\"issuer\": \"{}\", \"kid\": \"{}\", \"alg\": \"{}\", {},\n     \"first-seen\": \"2026-12-01T00:00:00Z\", \"last-seen\": \"2026-12-24T10:00:00Z\", \"not-seen-at\": null, \"gone-at\": null, \"source\": \"company:client.example\"}}",
        p.client.issuer,
        p.client.kid,
        made_up.alg(),
        made_up.members().replace("\":\"", "\": \"").replace(",\"", ", \"")
    );
    keys_json().replace("\n  ]\n}", &format!(",\n{record}\n  ]\n}}"))
}

/// Lists and provider documents: the text and the code it gives.
fn lists() -> String {
    let company = |domain: &str, provider: &str| {
        format!(
            r#"{{"company-file-version": 1, "domain": "{domain}", "name": "Client", "providers": [{provider}], "signing-page": null}}"#
        )
    };
    let oidc = r#"{"kind": "oidc", "issuer": "https://login.client.example", "tenant": null, "client-ids": ["tegas-signing"], "user-id-claim": "sub"}"#;
    let good = company("client.example", oidc);
    let entra = |tenant: &str| {
        format!(
            r#"{{"kind": "entra", "issuer": "https://login.microsoftonline.com/{tenant}/v2.0", "tenant": "{tenant}", "client-ids": ["a"], "user-id-claim": "oid"}}"#
        )
    };
    let c = "company-file";
    let mut rows: Vec<(&str, &str, &str, String, &str)> = vec![
        ("A good company file", c, "client.example", good.clone(), ""),
        (
            "Entra with its tenant",
            c,
            "bank.example",
            company("bank.example", &entra(TENANT)),
            "",
        ),
        (
            "Google with the company's own registration",
            c,
            "client.example",
            company(
                "client.example",
                r#"{"kind": "google", "issuer": "https://accounts.google.com", "tenant": null, "client-ids": ["a"], "user-id-claim": "sub"}"#,
            ),
            "",
        ),
        (
            "A file for another domain than the one it came from",
            c,
            "bank.example",
            good.clone(),
            "S6002",
        ),
        (
            "A subdomain is another domain",
            c,
            "mail.client.example",
            good.clone(),
            "S6002",
        ),
        (
            "A public mail domain",
            c,
            "gmail.com",
            company("gmail.com", oidc),
            "S6003",
        ),
        (
            "An unknown member",
            c,
            "client.example",
            good.replace("\"signing-page\"", "\"x\": 1, \"signing-page\""),
            "S6001",
        ),
        (
            "It names the domains itself",
            c,
            "client.example",
            good.replace("\"tenant\"", "\"domains\": [\"bank.example\"], \"tenant\""),
            "S6001",
        ),
        (
            "A repeated member",
            c,
            "client.example",
            good.replace("\"name\"", "\"domain\": \"client.example\", \"name\""),
            "S6001",
        ),
        (
            "An issuer without https",
            c,
            "client.example",
            good.replace("https://login", "http://login"),
            "S6001",
        ),
        (
            "No registration",
            c,
            "client.example",
            good.replace("\"tegas-signing\"", ""),
            "S6001",
        ),
        (
            "Personal Microsoft accounts",
            c,
            "client.example",
            company(
                "client.example",
                &entra("9188040d-6c67-4c5b-b112-36a304b66dad"),
            ),
            "S6001",
        ),
        (
            "Any Microsoft organisation",
            c,
            "client.example",
            company("client.example", &entra("common")),
            "S6001",
        ),
        (
            "Microsoft as a plain provider",
            c,
            "client.example",
            good.replace("https://login.client.example", ENTRA_ISSUER),
            "S6001",
        ),
        (
            "Google as a plain provider",
            c,
            "client.example",
            good.replace("https://login.client.example", GOOGLE),
            "S6001",
        ),
    ];
    let t = "trusted-list";
    let trusted = trusted_json();
    rows.extend([
        ("The list of the test cases", t, "", trusted.clone(), ""),
        (
            "Any domain for a provider that is not Google",
            t,
            "",
            trusted.replace("[\"client.example\"]", "[\"*\"]"),
            "S6005",
        ),
        (
            "A company entry whose address is not the fixed one",
            t,
            "",
            trusted.replace(
                "https://client.example/.well-known",
                "https://client.example/other",
            ),
            "S6005",
        ),
        (
            "An entry for a public mail domain",
            t,
            "",
            trusted
                .replace("client.example\"]", "yahoo.com\"]")
                .replace("https://client.example/", "https://yahoo.com/"),
            "S6003",
        ),
        ("Not JSON", t, "", "x".into(), "S6005"),
        (
            "The time an entry was added is not a time",
            t,
            "",
            trusted.replace("\"added\": \"2026-", "\"added\": \"x2026-"),
            "S6005",
        ),
        (
            "The tenant of personal Microsoft accounts",
            t,
            "",
            trusted.replace(TENANT, "9188040d-6c67-4c5b-b112-36a304b66dad"),
            "S6005",
        ),
        (
            "The version of a trusted list is true",
            t,
            "",
            trusted.replace(
                "\"trusted-list-version\": 1",
                "\"trusted-list-version\": true",
            ),
            "S6005",
        ),
    ]);
    let k = "key-list";
    let keys = keys_json();
    let short = "\"n\": \"AQAB\"";
    let n_start = keys.find("\"n\": \"").unwrap();
    let n_end = n_start + 6 + keys[n_start + 6..].find('"').unwrap() + 1;
    let twice = keys
        .replace("\"kid\": \"entra-1\"", "\"kid\": \"google-1\"")
        .replace(ENTRA_ISSUER, GOOGLE);
    rows.extend([
        ("The keys of the test cases", k, "", keys.clone(), ""),
        (
            "An RSA key that is too short",
            k,
            "",
            format!("{}{short}{}", &keys[..n_start], &keys[n_end..]),
            "S6006",
        ),
        (
            "An unknown algorithm",
            k,
            "",
            keys.replace("\"ES256\"", "\"HS256\""),
            "S6006",
        ),
        (
            "The last time is before the first",
            k,
            "",
            keys.replace("2026-12-24T10", "2026-11-24T10"),
            "S6006",
        ),
        ("Two different keys with one ID", k, "", twice, "S6007"),
        (
            "The version of a key list is true",
            k,
            "",
            keys.replace("\"key-list-version\": 1", "\"key-list-version\": true"),
            "S6006",
        ),
        (
            "A key was gone at the time when it was last seen",
            k,
            "",
            keys.replace("\"gone-at\": null", "\"gone-at\": \"2026-12-24T10:00:00Z\""),
            "S6006",
        ),
        (
            "A key was not seen at the time when it was first seen",
            k,
            "",
            keys.replace(
                "\"not-seen-at\": null",
                "\"not-seen-at\": \"2026-12-01T00:00:00Z\"",
            ),
            "S6006",
        ),
        (
            "A company has another key under an ID of the provider",
            k,
            "",
            keys_with_a_company_key(),
            "",
        ),
        (
            "Keys from the list of a company",
            k,
            "",
            keys.replace("\"provider\"", "\"company:client.example\""),
            "",
        ),
        (
            "A company source without its domain",
            k,
            "",
            keys.replace("\"provider\"", "\"company\""),
            "S6006",
        ),
    ]);
    let s = "key-set";
    let p = providers();
    let extra = r#"{"kty":"oct","kid":"x","k":"AAAA"},{"kty":"EC","crv":"P-384","kid":"y","x":"AA","y":"AA"}"#;
    rows.extend([
        ("A key set", s, CLIENT_ISSUER, p.client.key_set(), ""),
        (
            "Keys of other kinds are left out",
            s,
            CLIENT_ISSUER,
            p.client.key_set().replace("[{", &format!("[{extra},{{")),
            "",
        ),
        (
            "Only an encryption key",
            s,
            CLIENT_ISSUER,
            p.client.key_set().replace("\"sig\"", "\"enc\""),
            "S6008",
        ),
        (
            "Two different keys with one ID",
            s,
            CLIENT_ISSUER,
            format!(
                r#"{{"keys":[{},{}]}}"#,
                p.client.key.jwk("a"),
                p.google.key.jwk("a")
            ),
            "S6007",
        ),
    ]);
    let d = "discovery";
    let document = format!(
        r#"{{"issuer":"{CLIENT_ISSUER}","authorization_endpoint":"{CLIENT_ISSUER}/auth","token_endpoint":"{CLIENT_ISSUER}/token","jwks_uri":"{CLIENT_ISSUER}/certs","x":[1]}}"#
    );
    rows.extend([
        (
            "A discovery document",
            d,
            CLIENT_ISSUER,
            document.clone(),
            "",
        ),
        (
            "It is for another issuer",
            d,
            "https://login.bank.example",
            document.clone(),
            "S6008",
        ),
        (
            "The keys are not behind https",
            d,
            CLIENT_ISSUER,
            document.replace(
                &format!("\"jwks_uri\":\"{CLIENT_ISSUER}"),
                "\"jwks_uri\":\"http://login.client.example",
            ),
            "S6008",
        ),
    ]);
    let rows: Vec<String> = rows
        .iter()
        .map(|(about, kind, from, text, code)| {
            let null = |s: &str| if s.is_empty() { "null".into() } else { format!("\"{s}\"") };
            let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
            format!(
                "  {{\"about\": \"{about}\", \"kind\": \"{kind}\", \"from\": {}, \"code\": {},\n   \"text\": \"{text}\"}}",
                null(from),
                null(code)
            )
        })
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n"))
}

/// Small inputs and outputs for the byte rules.
fn parts() -> String {
    let record = record_json(&hex(&sha(b"statement")), "signer", None);
    let key: Vec<u8> = (0..32).collect();
    let salt: Vec<u8> = (100..132).collect();
    let signature: Vec<u8> = (0..64).collect();
    let token = "aa.bb.cc";
    let pae = format!("DSSEv1 {} {TYPE} {} {record}", TYPE.len(), record.len());
    let stamped = sha(&frame(
        "tegas-timestamp-v1-preview",
        &[&signature, token.as_bytes()],
    ));
    format!(
        "{{\n  \"record\": \"{}\",\n  \"payload-type\": \"{TYPE}\",\n  \"pae\": \"{}\",\n  \"public-key\": \"{}\",\n  \"salt\": \"{}\",\n  \"nonce-input\": \"{}\",\n  \"nonce\": \"{}\",\n  \"signature\": \"{}\",\n  \"token\": \"{token}\",\n  \"stamped-hash\": \"{}\"\n}}\n",
        escape(&record),
        escape(&pae),
        hex(&key),
        hex(&salt),
        hex(&frame("tegas-login-v1-preview", &[&key, &salt, record.as_bytes()])),
        nonce(&key, &salt, &record),
        hex(&signature),
        hex(&stamped)
    )
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/seal")
}

/// All files of the suite, by path.
fn build() -> BTreeMap<String, Vec<u8>> {
    let mut cases = Vec::new();
    container_cases(&mut cases);
    limit_cases(&mut cases);
    content_cases(&mut cases);
    signature_cases(&mut cases);
    login_cases(&mut cases);
    stamp_cases(&mut cases);
    final_cases(&mut cases);

    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    out.insert("parts.json".into(), parts().into_bytes());
    out.insert("lists.json".into(), lists().into_bytes());
    out.insert("common/trusted.json".into(), trusted_json().into_bytes());
    out.insert("common/keys.json".into(), keys_json().into_bytes());
    out.insert("common/engine.pdf".into(), engine_pdf(&signed()));
    for c in cases {
        let own = format!("cases/{}", c.name);
        let mut put = |name: &str, shared: Option<&str>, bytes: Vec<u8>| {
            if let Some(shared) = shared.filter(|s| out.get(*s) == Some(&bytes)) {
                return format!("\"{shared}\"");
            }
            let path = format!("{own}/{name}");
            out.insert(path.clone(), bytes);
            format!("\"{path}\"")
        };
        let sealed = put("sealed.tegasx", None, c.sealed);
        let trusted = c.trusted.map_or("\"common/trusted.json\"".into(), |t| {
            put("trusted.json", None, t.into_bytes())
        });
        let keys = c.keys.map_or("\"common/keys.json\"".into(), |t| {
            put("keys.json", None, t.into_bytes())
        });
        let final_pdf = c
            .final_pdf
            .clone()
            .map_or("null".into(), |f| put("final.pdf", None, f));
        let engine = c.engine.map_or("null".into(), |(version, pdf, made)| {
            let pdf = pdf.map_or("null".into(), |pdf| put("engine.pdf", Some("common/engine.pdf"), pdf));
            let made = made.map_or("null".into(), |made| {
                if Some(&made) == c.final_pdf.as_ref() {
                    final_pdf.clone()
                } else {
                    put("engine-final.pdf", None, made)
                }
            });
            format!("{{\"version\": \"{version}\", \"released\": [\"0.2.0\", \"0.3.0\"], \"pdf\": {pdf}, \"final\": {made}}}")
        });
        let mut root = |i: usize, name: &str| {
            let paths: Vec<String> = c.roots[i]
                .iter()
                .map(|cert| put(name, None, cert.clone()))
                .collect();
            format!("[{}]", paths.join(", "))
        };
        let roots = [
            root(0, "timestamp-root.der"),
            root(1, "e-meterai-root.der"),
            root(2, "certified-root.der"),
        ];
        let others: Vec<String> = c
            .others
            .into_iter()
            .enumerate()
            .map(|(i, o)| {
                let name = if i == 0 {
                    "other.tegasx".into()
                } else {
                    format!("other-{}.tegasx", i + 1)
                };
                put(&name, None, o)
            })
            .collect();
        let word = |w: Option<&str>| w.map_or("null".into(), |w| format!("\"{w}\""));
        let about = escape(c.about);
        let text = format!(
            "{{\n  \"about\": \"{about}\",\n  \"spec\": \"{}\",\n  \"now\": \"{}\",\n  \"sealed\": {sealed},\n  \"trusted\": {trusted},\n  \"keys\": {keys},\n  \"engine\": {engine},\n  \"roots\": {{\"timestamp\": {}, \"e-meterai\": {}, \"certified\": {}}},\n  \"final\": {final_pdf},\n  \"others\": [{}],\n  \"expect-author\": {},\n  \"require-profile\": {}\n}}\n",
            c.spec,
            time::to_text(c.now),
            roots[0],
            roots[1],
            roots[2],
            others.join(", "),
            word(c.expect_author),
            word(c.require_profile),
        );
        out.insert(format!("{own}/case.json"), text.into_bytes());
        let mut codes = c.codes;
        codes.sort_unstable();
        let codes: Vec<String> = codes.iter().map(|c| format!("\"{c}\"")).collect();
        let expected = format!(
            "{{\n  \"exit-code\": {},\n  \"codes\": [{}],\n  \"fields\": {}\n}}\n",
            c.exit,
            codes.join(", "),
            c.fields
        );
        let old = out.insert(format!("{own}/expected.json"), expected.into_bytes());
        assert!(old.is_none(), "two cases have the name {}", c.name);
    }
    out
}

#[test]
fn files_are_current() {
    let files = build();
    let folder = folder();
    if std::env::var_os("TEGAS_WRITE_VECTORS").is_some() {
        let _ = std::fs::remove_dir_all(folder.join("cases"));
        for (path, bytes) in &files {
            let path = folder.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }
    for (path, bytes) in &files {
        let have = std::fs::read(folder.join(path)).unwrap_or_default();
        assert!(have == *bytes, "{path} is not current");
    }
    let count = std::fs::read_dir(folder.join("cases")).unwrap().count();
    let want = files.keys().filter(|k| k.ends_with("/case.json")).count();
    assert_eq!(count, want, "a folder in cases is left over");
}
