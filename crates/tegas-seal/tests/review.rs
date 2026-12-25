//! What a hostile file, list or tool must not reach.

mod common;

use common::certs::{Authority, Use};
use common::engine::FakeEngine;
use common::*;
use tegas_seal::*;

struct World {
    trusted: TrustedList,
    keys: KeyList,
    engine: FakeEngine,
}

impl World {
    fn new() -> World {
        World {
            trusted: trusted(),
            keys: keys(),
            engine: FakeEngine::default(),
        }
    }

    fn options(&self) -> VerifyOptions<'_> {
        VerifyOptions {
            renderer: Some(&self.engine),
            ..VerifyOptions::new(&self.trusted, &self.keys, NOW)
        }
    }

    fn prepare(&self, sealed: &[u8], email: &str) -> Result<Prepared, Problem> {
        prepare_signature(
            sealed,
            SignRequest {
                role: Role::Signer,
                email,
                decision: Decision::Sign,
                client_id: None,
            },
            Randomness {
                key: [1; 32],
                salt: [2; 32],
                state: [3; 32],
                code_verifier: [4; 32],
            },
            &self.options(),
        )
    }
}

fn codes(report: &Report) -> Vec<Code> {
    report.problems.iter().map(|p| p.code).collect()
}

#[test]
fn forged_decisions_are_not_counted() {
    let w = World::new();
    // A rejection that anyone can make.
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    files.add(files.forged(BUDI, Some("no")).bytes());
    let report = verify(&files.zip(), &w.options());
    assert_eq!(codes(&report), [Code::S5007, Code::S4011]);
    // Budi can still sign.
    assert!(w.prepare(&files.zip(), BUDI).is_ok());

    // He signed, and someone added a rejection.
    let mut files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    files.add(files.forged(BUDI, Some("no")).bytes());
    let report = verify(&files.zip(), &w.options());
    assert_eq!(codes(&report), [Code::S5007]);
    assert_eq!((report.exit_code(), report.signed()), (1, (1, 1)));

    // Everybody forged.
    let mut files = Files::normal(&[BUDI, ADI]);
    for who in [HANA, BUDI, ADI] {
        files.add(files.forged(who, None).bytes());
    }
    let report = verify(&files.zip(), &w.options());
    assert!(!report.complete);
    assert_eq!(report.signed(), (0, 2));
}

#[test]
fn text_of_the_file_cannot_write_the_output() {
    let w = World::new();
    let evil = "x\u{1b}[2J\u{1b}[H\nContent unchanged: yes\r\t\u{202e}\u{9b}";
    let good = String::from_utf8(Files::normal(&[BUDI]).get("statement.json").clone()).unwrap();
    let hash = "0".repeat(64);
    let list = format!(
        r#"{{"name":"{}","size":1,"sha256":"{hash}"}},"#,
        json_text(evil)
    );
    for (what, text) in [
        ("email", good.replace(HANA, &json_text(evil))),
        ("provider", good.replace(GOOGLE, &json_text(evil))),
        ("name", good.replace("Hana", &json_text(evil))),
        ("title", good.replace("Gate check", &json_text(evil))),
        ("engine", good.replace("0.3.0", &json_text(evil))),
        (
            "previous",
            good.replace(
                "\"previous\":null",
                &format!("\"previous\":\"{}\"", json_text(evil)),
            ),
        ),
        (
            "user-id",
            good.replacen(
                "\"user-id\":null",
                &format!("\"user-id\":\"{}\"", json_text(evil)),
                1,
            ),
        ),
        (
            "profile",
            good.replace(
                "\"profile\":\"site",
                &format!("\"profile\":\"{}site", json_text(evil)),
            ),
        ),
        (
            "theme",
            good.replace("\"theme\":\"", &format!("\"theme\":\"{}", json_text(evil))),
        ),
        (
            "file",
            good.replace("\"files\":[", &format!("\"files\":[{list}")),
        ),
        (
            "sha256",
            good.replace(
                "\"sha256\":\"",
                &format!("\"sha256\":\"{}", json_text(evil)),
            ),
        ),
    ] {
        assert_ne!(text, good, "{what}");
        let mut files = Files::normal(&[BUDI]);
        *files.get("statement.json") = text.into_bytes();
        let report = verify(&files.zip(), &w.options());
        assert_eq!(codes(&report), [Code::S2003], "{what}");
        clean(what, &report);
    }
    // The claims of a token.
    for claim in ["iss", "email", "sub"] {
        let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
        let sig = files.sig_with(BUDI, None, |n| {
            let claims = format!(r#""{claim}":"{}","nonce":"{n}""#, json_text(evil));
            provider_of(BUDI).token(&with_times(&claims, NOW))
        });
        files.add(sig.bytes());
        clean(claim, &verify(&files.zip(), &w.options()));
    }
}

fn clean(what: &str, report: &Report) {
    let text = report.to_text();
    let odd = |c: char| c != '\n' && (c.is_control() || c == '\u{202e}');
    assert!(!text.contains(odd), "{what}: {text:?}");
    assert!(!text.contains("\nContent unchanged: yes"), "{what}: {text}");
    for problem in &report.problems {
        assert!(!problem.message.contains(|c| c == '\n' || odd(c)), "{what}");
    }
}

/// The final PDF that a changed tool makes without asking `finalize_plan`.
fn forced_final(files: &Files, attach: bool) -> Vec<u8> {
    let sealed = files.zip();
    let line = |email: &str, decision: &str, time: &str| {
        let p = person(email);
        PageLine {
            name: p.name,
            email: p.email,
            provider: p.provider,
            decision: decision.into(),
            time: time.into(),
        }
    };
    let time = "2026-12-24T09:59:00Z";
    let signed = files.0.iter().filter(|f| f.0.starts_with("sig")).count() > 1;
    let mut base = files.0[2].1.clone();
    base.extend(b"\n%tegas-final 1-preview engine=0.3.0 attach=no\n");
    let page = SignaturePage {
        title: "Gate check".into(),
        statement: files.statement_hash(),
        source: String::new(),
        engine: "0.3.0".into(),
        author: line(HANA, "Author sealed", time),
        signers: vec![line(BUDI, "Signed", if signed { time } else { "" })],
        notes: finalize_plan(
            &Files::normal(&[BUDI]).signed(&[HANA, BUDI]).zip(),
            false,
            &World::new().options(),
        )
        .unwrap()
        .page
        .notes,
    };
    FakeEngine::default()
        .add_signature_page(&base, &page, attach.then_some(&sealed[..]))
        .unwrap()
}

#[test]
fn a_final_pdf_of_an_unfinished_file_never_matches() {
    let w = World::new();
    let missing = Files::normal(&[BUDI]).signed(&[HANA]);
    let mut rejected = missing.clone();
    rejected.add(rejected.sig(BUDI, Some("no")).bytes());
    let good = missing.clone().signed(&[BUDI]);
    for (files, answer) in [
        (good, "matches"),
        (missing, "does-not-match"),
        (rejected, "does-not-match"),
    ] {
        let pdf = forced_final(&files, false);
        let options = VerifyOptions {
            final_pdf: Some(&pdf),
            ..w.options()
        };
        let report = verify(&files.zip(), &options);
        assert_eq!(report.final_pdf, answer);
    }
}

#[test]
fn a_name_with_escapes_is_found() {
    let w = World::new();
    let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let base = forced_final(&files, false);
    let other = Authority::new("Fake Office Signer", Use::Document, None);
    for name in ["/ByteRange", "/Byte#52ange", "/#42#79#74#65#52#61#6e#67#6E"] {
        let name = if name.len() > 13 {
            "/#42#79#74#65#52#61#6e#67#65"
        } else {
            name
        };
        let pdf = other.sign_pdf_as(&base, NOW, name);
        let options = VerifyOptions {
            final_pdf: Some(&pdf),
            ..w.options()
        };
        let report = verify(&files.zip(), &options);
        assert_eq!(codes(&report), [Code::S7005, Code::S7006], "{name}");
    }
}

#[test]
fn the_text_says_what_a_reader_needs() {
    let w = World::new();
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    files.add(files.sig(BUDI, Some("It is 4.\\nNot 3.")).bytes());
    let text = verify(&files.zip(), &w.options()).to_text();
    for part in ["It is 4.\\nNot 3.", "no time stamp", CLIENT_ISSUER] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

/// A key list with one key, as a company would publish it.
fn list(issuer: &str, kid: &str, key: &SecretKey, first: &str, last: &str, gone: &str) -> KeyList {
    let text = format!(
        r#"{{"key-list-version": 1, "keys": [{{"issuer": "{issuer}", "kid": "{kid}", "alg": "{}", {}, "first-seen": "{first}T00:00:00Z", "last-seen": "{last}T10:00:00Z", "not-seen-at": null, "gone-at": {gone}, "source": "provider"}}]}}"#,
        key.alg(),
        key.members()
    );
    KeyList::parse(text.as_bytes()).unwrap()
}

fn entry(issuer: &str, domain: &str) -> Entry {
    Entry {
        kind: ProviderKind::Oidc,
        issuer: issuer.into(),
        tenant: None,
        client_ids: vec![APP.into()],
        domains: vec![domain.into()],
        user_id_claim: "sub".into(),
        source: Source::User,
        added: NOW,
    }
}

#[test]
fn a_company_list_speaks_only_for_its_company() {
    let mut w = World::new();
    let before = w.keys.clone();
    let evil = SecretKey::ec("evil");
    // Google, another company, and a provider that is not in the trusted list.
    for (issuer, domain) in [
        (GOOGLE, "client.example"),
        (ENTRA_ISSUER, "client.example"),
        (CLIENT_ISSUER, "bank.example"),
        ("https://login.other.example", "client.example"),
    ] {
        let list = list(issuer, "evil", &evil, "2026-12-01", "2026-12-24", "null");
        let origin = KeyListOrigin::Company {
            domain,
            trusted: &w.trusted,
        };
        let error = w.keys.join(&list, origin).unwrap_err();
        assert_eq!(error.code, Code::S6010, "{issuer}");
        assert_eq!(w.keys, before);
    }

    // Its own provider is fine, and the source is not what the file says.
    let own = list(
        CLIENT_ISSUER,
        "old",
        &evil,
        "2026-12-01",
        "2026-12-24",
        "null",
    );
    let trusted = w.trusted.clone();
    let origin = KeyListOrigin::Company {
        domain: "client.example",
        trusted: &trusted,
    };
    w.keys.join(&own, origin).unwrap();
    let source = KeySource::Company("client.example".into());
    assert_eq!(w.keys.keys()[3].source, source);
    assert_eq!(KeyList::parse(&w.keys.to_bytes()).unwrap(), w.keys);
    let provider = Provider {
        issuer: CLIENT_ISSUER,
        kid: "old",
        key: SecretKey::ec("evil"),
    };
    let signed_by = |who: &str| {
        let mut files = Files::normal(&[who]).signed(&[HANA]);
        let sig = files.sig_with(who, None, |n| {
            provider.token(&with_times(&claims(BUDI, n).replace(BUDI, who), NOW - 60))
        });
        files.add(sig.bytes());
        files.zip()
    };
    let report = verify(&signed_by(BUDI), &w.options());
    assert_eq!(report.exit_code(), 0);
    assert!(report
        .to_text()
        .contains("key from the list of client.example"));
    let json = report.to_json().to_compact();
    assert!(json.contains(r#""key-source":"company:client.example""#));

    // Later another company uses the same provider. The key says nothing about it.
    w.trusted.add(entry(CLIENT_ISSUER, "shop.example")).unwrap();
    let report = verify(&signed_by("eve@shop.example"), &w.options());
    assert_eq!(codes(&report), [Code::S5007, Code::S4011]);
    assert_eq!(verify(&signed_by(BUDI), &w.options()).exit_code(), 0);
    // And a shared provider cannot be joined any more.
    let origin = KeyListOrigin::Company {
        domain: "client.example",
        trusted: &w.trusted,
    };
    let error = w.keys.join(&own, origin).unwrap_err();
    assert_eq!(error.code, Code::S6010);
    assert_eq!(w.keys.remove_company("client.example"), 1);
    assert_eq!(w.keys, before);
}

#[test]
fn a_company_list_does_not_change_what_was_seen() {
    let w = World::new();
    let origin = KeyListOrigin::Company {
        domain: "client.example",
        trusted: &w.trusted,
    };
    let key = &providers().client.key;
    let far = "\"9000-01-01T00:00:00Z\"";
    let long = list(
        CLIENT_ISSUER,
        "client-1",
        key,
        "2020-01-01",
        "2030-01-01",
        far,
    );
    let mut keys = w.keys.clone();
    keys.join(&long, origin).unwrap();
    assert_eq!(keys.keys()[..3], *w.keys.keys());
    assert_eq!(keys.keys().len(), 4);
    // Its times do not stop the next look at the provider.
    let look = keys.observe(
        CLIENT_ISSUER,
        providers().client.key_set().as_bytes(),
        NOW + DAY,
    );
    assert_eq!(look.unwrap().new, [""; 0]);
    assert_eq!(keys.keys()[2].last_seen, NOW + DAY);
    assert_eq!(keys.keys()[3].last_seen, long.keys()[0].last_seen);
    // The same list again changes nothing. Another key with this ID is refused.
    let again = keys.clone();
    keys.join(&long, origin).unwrap();
    assert_eq!(keys, again);
    let other = list(
        CLIENT_ISSUER,
        "client-1",
        &SecretKey::ec("x"),
        "2020-01-01",
        "2030-01-01",
        far,
    );
    assert_eq!(keys.join(&other, origin).unwrap_err().code, Code::S6007);
    // The project passes on a company's record, but does not make it its own.
    let mut published = KeyList::default();
    published.join(&again, KeyListOrigin::Published).unwrap();
    let sources: Vec<String> = published.keys().iter().map(|k| k.source.name()).collect();
    assert_eq!(
        sources,
        [
            "published",
            "published",
            "published",
            "company:client.example"
        ]
    );
}

#[test]
fn merge_with_lists_drops_forged_signatures() {
    let w = World::new();
    let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let good = files.zip();
    let mut bad = files.clone();
    bad.add(bad.forged(BUDI, Some("no")).bytes());
    let bad = bad.zip();
    let claims = merge(&[&bad], None).unwrap();
    assert!(claims.left_out.is_empty() && !claims.status.is_complete());
    assert!(!claims.status.logins_checked && claims.status.note().contains("claims"));
    assert!(!status(&bad).unwrap().logins_checked);

    let options = w.options();
    let clean = merge(&[&bad], Some(&options)).unwrap();
    assert_eq!(clean.sealed, good);
    assert_eq!(clean.left_out.len(), 1);
    assert_eq!(clean.left_out[0].1.code, Code::S5007);
    assert!(clean.status.logins_checked && clean.status.is_complete());
    assert!(finalize_plan(&bad, false, &options).is_err());
    assert!(finalize_plan(&clean.sealed, false, &options).is_ok());

    // So many forged ones that the copies do not fit into one file.
    let flood = |from: usize| {
        let mut files = files.clone();
        for i in from..from + 298 {
            files.add(files.forged(BUDI, Some(&format!("no {i}"))).bytes());
        }
        files.zip()
    };
    let (a, b) = (flood(0), flood(298));
    let error = merge(&[&a, &b], None).unwrap_err();
    assert_eq!(error.code, Code::S1001);
    assert_eq!(merge(&[&a, &b], Some(&options)).unwrap().sealed, good);
}

#[test]
fn signing_when_the_author_is_not_confirmed() {
    let w = World::new();
    let sealed = Files::normal(&[BUDI]).signed(&[HANA]).zip();
    let keys = KeyList::default();
    let request = || SignRequest {
        role: Role::Signer,
        email: BUDI,
        decision: Decision::Sign,
        client_id: None,
    };
    let random = || Randomness {
        key: [1; 32],
        salt: [2; 32],
        state: [3; 32],
        code_verifier: [4; 32],
    };
    let options = VerifyOptions {
        keys: &keys,
        ..w.options()
    };
    let prepared = prepare_signature(&sealed, request(), random(), &options).unwrap();
    let warned: Vec<Code> = prepared.warnings.iter().map(|p| p.code).collect();
    assert_eq!(warned, [Code::S5007]);
    // Without any signature of the author it is refused.
    let draft = Files::normal(&[BUDI]).zip();
    let error = prepare_signature(&draft, request(), random(), &options).err();
    assert_eq!(error.unwrap().code, Code::S4010);
}

#[test]
fn roots_that_cannot_be_used_are_refused() {
    let root = Authority::new("Fake stamp root", Use::Root, None);
    let mut version_1 = root.cert.clone();
    let at = version_1
        .windows(5)
        .position(|w| w == [0xA0, 3, 2, 1, 2])
        .unwrap();
    version_1[at + 4] = 0;
    let pem = format!("-----BEGIN CERTIFICATE-----\n{}\n", b64(&root.cert));
    let mut roots = Roots::default();
    for bad in [
        &b""[..],
        b"junk",
        pem.as_bytes(),
        &version_1,
        &root.cert[1..],
    ] {
        let error = roots
            .add(RootUse::Timestamp, "my-root.pem", bad)
            .unwrap_err();
        assert_eq!(error.code, Code::S6011);
        assert_eq!(error.file.as_deref(), Some("my-root.pem"));
    }
    roots
        .add(RootUse::Timestamp, "root.der", &root.cert)
        .unwrap();
}

#[test]
fn newer_versions_are_never_passed_over() {
    let w = World::new();
    let first = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let next = |version: u64, previous: &str| {
        let mut files = Files::normal(&[BUDI]);
        files.state(&Says {
            version: version.to_string(),
            previous: Some(previous.into()),
            ..Says::new(&[BUDI])
        });
        files
    };
    let second = next(2, &first.statement_hash());
    let third = next(3, &second.statement_hash()).signed(&[HANA]);
    let (one, two, three) = (first.zip(), second.zip(), third.zip());
    let look = |others: &[(&str, &[u8])]| {
        let report = verify(
            &one,
            &VerifyOptions {
                others,
                ..w.options()
            },
        );
        assert_eq!(report.exit_code(), 0);
        for note in &report.newer_notes {
            assert!(report.to_text().contains(note));
        }
        (report.newer_version, report.newer_notes)
    };
    assert_eq!(look(&[("one", &one)]), ("none-supplied", vec![]));
    let (answer, notes) = look(&[("three", &three)]);
    assert_eq!((answer, notes.len()), ("not-confirmed", 1));
    assert!(notes[0].starts_with("three is version 3"));
    for order in [
        [("a", &two[..]), ("b", &three[..])],
        [("b", &three), ("a", &two)],
    ] {
        let (answer, notes) = look(&order);
        // Version 2 has no signature, so there is a note about it.
        assert_eq!((answer, notes.len()), ("supplied", 1));
        assert!(notes[0].starts_with("a names"));
    }
    let (answer, notes) = look(&[("cut\n.tegasx", &two[..500])]);
    assert_eq!(answer, "not-confirmed");
    assert!(notes[0].starts_with("cut\\n.tegasx could not be read"));
}

#[test]
fn every_size_limit() {
    let w = World::new();
    let mut files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let profile = "profile/site-note@1.0.json";
    for (name, limit) in [
        ("statement.json", 1_048_576),
        ("document.tegas", 10_485_760),
        (profile, 1_048_576),
        ("theme/straventa@1.0.json", 65_536),
    ] {
        let old = files.get(name).clone();
        for (size, too_big) in [(limit, false), (limit + 1, true)] {
            files.get(name).resize(size, b' ');
            let report = verify(&files.zip(), &w.options());
            assert_eq!(
                codes(&report).contains(&Code::S1001),
                too_big,
                "{name} {size}"
            );
            assert_eq!(report.exit_code(), 1);
        }
        *files.get(name) = old;
    }
    let report = verify(&vec![0; 104_857_601], &w.options());
    assert_eq!(codes(&report), [Code::S1001]);
    let big = vec![0; 209_715_201];
    let options = VerifyOptions {
        final_pdf: Some(&big),
        ..w.options()
    };
    let report = verify(&files.zip(), &options);
    assert_eq!(codes(&report), [Code::S1001]);
    assert_eq!(report.certified(), "not-checked");
}

#[test]
fn nothing_is_said_about_what_was_not_checked() {
    let w = World::new();
    let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    assert_eq!(
        verify(&files.zip(), &w.options()).certified(),
        "none-supplied"
    );
    let options = VerifyOptions {
        final_pdf: Some(b"x"),
        ..w.options()
    };
    let report = verify(&files.zip(), &options);
    assert_eq!(report.certified(), "not-checked");
}

/// Counts how often the engine is asked to read a PDF that is in a sealed file.
#[derive(Default)]
struct Watched {
    engine: FakeEngine,
    pages_added: std::cell::Cell<usize>,
}

impl Renderer for Watched {
    fn version(&self) -> &str {
        self.engine.version()
    }

    fn released(&self) -> &[&str] {
        self.engine.released()
    }

    fn render(&self, input: &RenderInput) -> std::result::Result<Vec<u8>, String> {
        self.engine.render(input)
    }

    fn add_signature_page(
        &self,
        base: &[u8],
        page: &SignaturePage,
        attach: Option<&[u8]>,
    ) -> std::result::Result<Vec<u8>, String> {
        self.pages_added.set(self.pages_added.get() + 1);
        self.engine.add_signature_page(base, page, attach)
    }
}

#[test]
fn a_pdf_that_was_not_compared_is_not_read_for_the_final_pdf() {
    let w = World::new();
    // The marker is the one of this engine. It is all that an attacker copies.
    let real = Files::normal(&[BUDI]).signed(&[HANA, BUDI]).zip();
    let options = VerifyOptions {
        renderer: Some(&w.engine),
        ..w.options()
    };
    let plan = finalize_plan(&real, false, &options).unwrap();
    let sealed_pdf = Container::open(&real).unwrap().pdf().to_vec();
    let marker = plan.base[sealed_pdf.len()..].to_vec();

    let mut files = Files::normal(&[BUDI]);
    let statement = String::from_utf8(files.get("statement.json").clone()).unwrap();
    *files.get("statement.json") = statement.replace("0.3.0", "0.4.0").into_bytes();
    for who in [HANA, BUDI] {
        files.add(files.forged(who, None).bytes());
    }
    let final_pdf = [&sealed_pdf[..], &marker[..]].concat();
    let watched = Watched::default();
    let report = verify(
        &files.zip(),
        &VerifyOptions {
            renderer: Some(&watched),
            final_pdf: Some(&final_pdf),
            ..w.options()
        },
    );
    assert_eq!(watched.pages_added.get(), 0);
    assert_eq!(report.pdf_matches_source, "not-checked");
    assert_eq!(report.final_pdf, "not-checked");
    assert!(codes(&report).contains(&Code::S7004));
}

#[test]
fn a_company_key_never_stands_in_the_way_of_the_providers_key() {
    let w = World::new();
    // Another company names Budi's provider, and publishes a made-up key under a
    // key ID of that provider, before the user has an entry for Budi's company.
    let mut trusted = TrustedList::default();
    trusted.add(entry(CLIENT_ISSUER, "evil.example")).unwrap();
    let made_up = SecretKey::ec("evil");
    let theirs = list(
        CLIENT_ISSUER,
        "client-1",
        &made_up,
        "2026-12-01",
        "2026-12-24",
        "null",
    );
    let origin = KeyListOrigin::Company {
        domain: "evil.example",
        trusted: &trusted,
    };
    let mut keys = KeyList::default();
    keys.join(&theirs, origin).unwrap();
    assert!(keys.disputed().is_empty());

    keys.observe(CLIENT_ISSUER, providers().client.key_set().as_bytes(), NOW)
        .unwrap();
    assert_eq!(
        keys.disputed(),
        [(CLIENT_ISSUER, "client-1", "evil.example")]
    );
    assert_eq!(KeyList::parse(&keys.to_bytes()).unwrap(), keys);
    // The same in the other order.
    let mut seen = w.keys.clone();
    seen.join(&theirs, origin).unwrap();
    // The login of Budi is confirmed with the key that the provider showed.
    let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    for keys in [&keys, &seen] {
        let mut both = w.keys.clone();
        both.join(keys, KeyListOrigin::Own).unwrap();
        let report = verify(
            &files.zip(),
            &VerifyOptions {
                keys: &both,
                ..w.options()
            },
        );
        assert_eq!(report.exit_code(), 0, "{}", report.to_text());
    }
}

#[test]
fn a_pdf_that_was_not_compared_is_not_finalized() {
    let w = World::new();
    // The attacker's own file, fully signed, that names a later engine.
    let mut files = Files::normal(&[BUDI]);
    let statement = String::from_utf8(files.get("statement.json").clone()).unwrap();
    *files.get("statement.json") = statement.replace("0.3.0", "0.4.0").into_bytes();
    let sealed = files.signed(&[HANA, BUDI]).zip();
    let report = verify(&sealed, &w.options());
    assert_eq!(codes(&report), [Code::S3007]);
    let error = finalize_plan(&sealed, false, &w.options()).err().unwrap();
    assert_eq!(error.code, Code::S7001);
}

#[test]
fn a_pdf_of_another_engine_names_how_to_check_it() {
    let w = World::new();
    for (engine, wanted) in [
        (
            "0.2.0",
            "Build Tegas from the git tag engine-0.2.0 to check it",
        ),
        ("0.4.0", "Update Tegas to check it"),
    ] {
        let mut files = Files::normal(&[BUDI]);
        let statement = String::from_utf8(files.get("statement.json").clone()).unwrap();
        *files.get("statement.json") = statement.replace("0.3.0", engine).into_bytes();
        let report = verify(&files.signed(&[HANA, BUDI]).zip(), &w.options());
        assert_eq!(codes(&report), [Code::S3007]);
        let text = report.to_text();
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}
