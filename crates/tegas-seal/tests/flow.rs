//! The whole round with the public functions: seal, sign, merge, finalize, verify.

mod common;

use common::certs::{roots, Authority, Use};
use common::engine::FakeEngine;
use common::*;
use tegas_seal::*;

type Result<T> = std::result::Result<T, Problem>;

fn random(seed: &str) -> Randomness {
    let part = |name: &str| sha(format!("{name} {seed}").as_bytes());
    Randomness {
        key: part("key"),
        salt: part("salt"),
        state: part("state"),
        code_verifier: part("verifier"),
    }
}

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

    fn seal(&self, signers: &[&str], previous: Option<&[u8]>) -> Result<Vec<u8>> {
        self.seal_text(SOURCE, signers, previous)
    }

    fn seal_text(
        &self,
        source: &str,
        signers: &[&str],
        previous: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        seal(
            SealInput {
                source: source.as_bytes(),
                attachments: vec![("gate-01.txt".into(), b"gate log, 3 seconds\n".to_vec())],
                author: person(HANA),
                signers: signers.iter().map(|s| person(s)).collect(),
                previous,
                profiles: &|id| (id == "site-note@1.0").then(|| PROFILE.into()),
                themes: &|id| tegas_theme::builtin_theme(id).map(Vec::from),
            },
            &self.engine,
        )
    }

    fn prepare(&self, sealed: &[u8], email: &str, decision: Decision) -> Result<Prepared> {
        let reason = match &decision {
            Decision::Sign => "",
            Decision::Reject(reason) => reason,
        };
        let seed = format!("{email} {reason}");
        prepare_signature(
            sealed,
            SignRequest {
                role: if email == HANA {
                    Role::Author
                } else {
                    Role::Signer
                },
                email,
                decision,
                client_id: None,
            },
            random(&seed),
            &self.options(),
        )
    }

    fn decide(&self, sealed: &[u8], email: &str, decision: Decision) -> Result<Completed> {
        let prepared = self.prepare(sealed, email, decision)?;
        let token =
            provider_of(email).token(&with_times(&claims(email, &prepared.login.nonce), NOW - 60));
        complete_signature(sealed, prepared.pending, &token, &self.options())
    }

    fn sign(&self, sealed: &[u8], email: &str) -> Vec<u8> {
        self.decide(sealed, email, Decision::Sign).unwrap().sealed
    }
}

fn codes(report: &Report) -> Vec<Code> {
    report.problems.iter().map(|p| p.code).collect()
}

const ALL: [&str; 3] = [BUDI, SITI, ADI];

#[test]
fn full_round() {
    let w = World::new();
    let draft = w.seal(&ALL, None).unwrap();
    assert_eq!(status(&draft).unwrap().author.1, State::Missing);
    // Nobody signs before the author.
    let early = w.prepare(&draft, BUDI, Decision::Sign).err().unwrap();
    assert_eq!(early.code, Code::S4010);

    let sealed = w.sign(&draft, HANA);
    let copies: Vec<Vec<u8>> = ALL.iter().map(|who| w.sign(&sealed, who)).collect();
    let report = verify(&copies[0], &w.options());
    assert_eq!(codes(&report), [Code::S4011, Code::S4011]);
    assert_eq!((report.exit_code(), report.signed()), (1, (1, 3)));

    let views: Vec<&[u8]> = copies.iter().map(Vec::as_slice).collect();
    let merged = merge(&views, None).unwrap();
    assert!(merged.left_out.is_empty() && merged.status.is_complete());
    let turned: Vec<&[u8]> = views.iter().rev().copied().collect();
    assert_eq!(merge(&turned, None).unwrap().sealed, merged.sealed);
    assert_eq!(
        merge(&[&merged.sealed, &sealed], None).unwrap().sealed,
        merged.sealed
    );

    let report = verify(&merged.sealed, &w.options());
    assert_eq!(report.problems, []);
    assert_eq!(report.exit_code(), 0);
    assert!(report.complete);
    assert_eq!(report.logins(), (4, 4));
    let text = report
        .to_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for line in [
        "Signed: 3 of 3",
        "Author: hana@vendor.example, login confirmed by https://accounts.google.com (Google, managed by vendor.example;",
        "key fetched from the provider), time in the login token 2026-12-24T09:59:00Z, no time stamp",
        "the admin of client.example vouches for this address",
        "by user ID",
        "preview",
        "Facts and legal terms were not checked.",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }

    // The same bytes as a file that was built by hand from the spec.
    let by_hand = Files::normal(&ALL).signed(&[HANA, BUDI, SITI, ADI]).zip();
    assert!(by_hand == merged.sealed, "the two writers differ");

    for attach in [false, true] {
        let plan = finalize_plan(&merged.sealed, attach, &w.options()).unwrap();
        assert_eq!(plan.page.signers.len(), 3);
        let file = plan.make(&w.engine).unwrap();
        let report = verify(
            &merged.sealed,
            &VerifyOptions {
                final_pdf: Some(&file),
                ..w.options()
            },
        );
        assert_eq!((report.final_pdf, report.exit_code()), ("matches", 0));
        if let Ok(folder) = std::env::var("TEGAS_KEEP_PDF") {
            std::fs::write(format!("{folder}/final-{attach}.pdf"), &file).unwrap();
        }
    }
}

#[test]
fn login_request_values() {
    let w = World::new();
    let sealed = w.sign(&w.seal(&ALL, None).unwrap(), HANA);
    let google = w.prepare(&sealed, ADI, Decision::Sign).unwrap().login;
    assert_eq!(
        (google.response_type, google.scope),
        ("id_token", "openid email")
    );
    assert_eq!(
        (google.code_challenge.clone(), google.prompt),
        (None, "select_account")
    );
    let address = google.address(
        "https://accounts.google.com/o/oauth2/v2/auth",
        "https://sign.example/a b",
    );
    assert!(address.starts_with("https://accounts.google.com/o/oauth2/v2/auth?response_type=id_token&client_id=tegas-signing&redirect_uri=https%3A%2F%2Fsign.example%2Fa%20b&scope=openid%20email&nonce="));
    assert!(address.contains("&login_hint=adi%40gmail.com&"));

    let entra = w.prepare(&sealed, SITI, Decision::Sign).unwrap().login;
    assert_eq!(
        (entra.response_type, entra.scope),
        ("code", "openid email profile")
    );
    let prepared = w.prepare(&sealed, BUDI, Decision::Sign).unwrap();
    assert_eq!(
        (prepared.login.response_type, prepared.login.prompt),
        ("code", "login")
    );
    let verifier = prepared.pending.code_verifier();
    assert_eq!(verifier.len(), 43);
    assert_eq!(
        prepared.login.code_challenge,
        Some(b64url(&sha(verifier.as_bytes())))
    );
    assert!(prepared.pending.state_fits(&prepared.login.state));
    assert!(!prepared.pending.state_fits("other"));

    // It survives the redirect.
    let stored = prepared.pending.to_secret_bytes();
    let pending = PendingSignature::from_secret_bytes(&stored).unwrap();
    let token = provider_of(BUDI).token(&with_times(&claims(BUDI, &prepared.login.nonce), NOW));
    assert!(complete_signature(&sealed, pending, &token, &w.options()).is_ok());
    assert!(PendingSignature::from_secret_bytes(b"{}").is_err());
}

#[test]
fn completing_is_strict() {
    let w = World::new();
    let sealed = w.sign(&w.seal(&ALL, None).unwrap(), HANA);
    let mut results = Vec::new();
    let mut attempt = |make: &dyn Fn(&str) -> String| {
        let p = w.prepare(&sealed, BUDI, Decision::Sign).unwrap();
        let token = make(&p.login.nonce);
        results.push(
            complete_signature(&sealed, p.pending, &token, &w.options())
                .err()
                .map(|p| p.code),
        );
    };
    let client = provider_of(BUDI);
    attempt(&|_| client.token(&with_times(&claims(BUDI, "other"), NOW)));
    attempt(&|n| provider_of(ADI).token(&with_times(&claims(ADI, n), NOW)));
    // The token must be fresh now, although an old signature stays good.
    attempt(&|n| client.token(&with_times(&claims(BUDI, n), NOW - 5000)));
    attempt(&|n| client.token(&with_times(&claims(BUDI, n), NOW - 700)));
    attempt(&|n| client.token(&with_times(&claims(BUDI, n), NOW + 700)));
    attempt(&|n| client.token(&with_times(&claims(BUDI, n), NOW)));
    assert_eq!(
        results,
        [
            Some(Code::S4006),
            Some(Code::S4007),
            Some(Code::S5012),
            Some(Code::S5012),
            Some(Code::S5012),
            None
        ]
    );

    // A login that was started for another file.
    let other = w.sign(&w.seal(&[BUDI], None).unwrap(), HANA);
    let p = w.prepare(&sealed, BUDI, Decision::Sign).unwrap();
    let token = client.token(&with_times(&claims(BUDI, &p.login.nonce), NOW));
    let error = complete_signature(&other, p.pending, &token, &w.options()).unwrap_err();
    assert_eq!(error.code, Code::S8001);
}

#[test]
fn reject_and_double_decisions() {
    let w = World::new();
    let sealed = w.sign(&w.seal(&[BUDI], None).unwrap(), HANA);
    let no = |reason: &str| Decision::Reject(reason.into());
    for bad in ["", " x", "x ", "a\u{202E}b", "a\tb", &"x".repeat(2001)] {
        let error = w.prepare(&sealed, BUDI, no(bad)).err().unwrap();
        assert_eq!(error.code, Code::S4003, "{bad:?}");
    }
    let error = w
        .prepare(&w.seal(&[BUDI], None).unwrap(), HANA, no("no"))
        .err();
    assert_eq!(error.unwrap().code, Code::S4003);

    let rejected = w
        .decide(&sealed, BUDI, no("The \"count\" is wrong.\nIt is 4."))
        .unwrap()
        .sealed;
    let report = verify(&rejected, &w.options());
    assert_eq!((codes(&report), report.exit_code()), (vec![Code::S4012], 1));
    let budi = &report.sealed.as_ref().unwrap().signers[0];
    assert_eq!(
        budi.reason.as_deref(),
        Some("The \"count\" is wrong.\nIt is 4.")
    );
    assert_eq!(budi.state, State::Rejected);
    // One decision per person and copy.
    let again = w.prepare(&rejected, BUDI, Decision::Sign).err().unwrap();
    assert_eq!(again.code, Code::S4014);

    // Two copies with different decisions: both are kept.
    let signed = w.sign(&sealed, BUDI);
    let merged = merge(&[&signed, &rejected], None).unwrap();
    assert_eq!(merged.status.signers[0].1, State::Both);
    let report = verify(&merged.sealed, &w.options());
    assert_eq!(
        (codes(&report), report.complete),
        (vec![Code::S4013], false)
    );
    let refused = finalize_plan(&merged.sealed, false, &w.options()).unwrap_err();
    assert_eq!(refused.code, Code::S7001);
}

#[test]
fn a_new_version_needs_everyone_again() {
    let w = World::new();
    let first = w.sign(&w.sign(&w.seal(&[BUDI], None).unwrap(), HANA), BUDI);
    let draft = w.seal(&[BUDI], Some(&first)).unwrap();
    let second = w.sign(&draft, HANA);
    assert_eq!(
        merge(&[&first, &second], None).unwrap_err().code,
        Code::S8001
    );
    let report = verify(&second, &w.options());
    let sealed = report.sealed.as_ref().unwrap();
    assert_eq!(sealed.document_version, 2);
    assert_eq!(sealed.previous, Some(status(&first).unwrap().statement));
    assert_eq!(report.signed(), (0, 1));

    for (others, answer) in [
        (vec![("v2", &second[..])], "supplied"),
        (vec![("v2", &draft[..])], "not-confirmed"),
        (vec![("v1", &first[..])], "none-supplied"),
        (vec![("v1", &first[..]), ("junk", b"junk")], "not-confirmed"),
    ] {
        let report = verify(
            &first,
            &VerifyOptions {
                others: &others,
                ..w.options()
            },
        );
        assert_eq!((report.newer_version, report.exit_code()), (answer, 0));
    }
}

#[test]
fn merge_leaves_out_broken_signatures() {
    let w = World::new();
    let mut files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
    let good = files.zip();
    files.add(b"{}".to_vec());
    let merged = merge(&[&files.zip()], None).unwrap();
    assert_eq!(merged.sealed, good);
    assert_eq!(merged.left_out.len(), 1);
    assert_eq!(merged.left_out[0].1.code, Code::S4001);
    // Signing on top of a broken signature is refused.
    let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
    files.add(b"{}".to_vec());
    let error = w.prepare(&files.zip(), BUDI, Decision::Sign).err().unwrap();
    assert_eq!(error.code, Code::S4001);
    assert_eq!(merge(&[], None).unwrap_err().code, Code::S8001);
}

#[test]
fn sealing_is_refused() {
    let w = World::new();
    for (source, code) in [
        (SOURCE.replace("[3]{count}", "[03]{count}"), Code::S3001),
        (SOURCE.replace("## Result", "##  Result"), Code::S3001),
        (SOURCE.replace('\n', "\r\n"), Code::S3001),
        (SOURCE.replace("gate-01.txt", "gate-02.txt"), Code::S3001),
        (SOURCE.replace("## Result", "## Other"), Code::S3001),
        (SOURCE.replace("site-note@1.0", "other@1.0"), Code::S3001),
    ] {
        let error = w.seal_text(&source, &[BUDI], None).unwrap_err();
        assert_eq!(error.code, code, "{error}");
    }
    assert_eq!(w.seal(&[], None).unwrap_err().code, Code::S2003);
    assert_eq!(w.seal(&[BUDI, BUDI], None).unwrap_err().code, Code::S2004);
    assert_eq!(w.seal(&[BUDI], Some(b"x")).unwrap_err().code, Code::S1002);
}

#[test]
fn time_stamps() {
    let w = World::new();
    let root = Authority::new("Fake stamp root", Use::Root, None);
    let tsa = Authority::new("Fake stamp service", Use::Stamp, Some(&root));
    let sealed = w.sign(&w.seal(&[BUDI], None).unwrap(), HANA);
    let done = w.decide(&sealed, BUDI, Decision::Sign).unwrap();
    // The request ends with the hash and `certReq`.
    let hash: [u8; 32] = done.timestamp_request[done.timestamp_request.len() - 35..][..32]
        .try_into()
        .unwrap();
    let add = |at| add_timestamp(&done.sealed, &done.signature, &tsa.stamp_answer(&hash, at));
    assert_eq!(add(NOW - 5000).unwrap_err().code, Code::S4008);
    assert_eq!(add(NOW + 2 * DAY).unwrap_err().code, Code::S4008);
    let wrong = add_timestamp(
        &done.sealed,
        &done.signature,
        &tsa.stamp_answer(&[0; 32], NOW),
    );
    assert_eq!(wrong.unwrap_err().code, Code::S4008);

    let (stamped, name) = add(NOW).unwrap();
    assert_ne!(name, done.signature);
    let report = verify(&stamped, &w.options());
    assert_eq!((codes(&report), report.exit_code()), (vec![Code::S4009], 3));
    let roots = roots(RootUse::Timestamp, &[&root]);
    let with_roots = |now| {
        verify(
            &stamped,
            &VerifyOptions {
                roots: &roots,
                now,
                ..w.options()
            },
        )
    };
    let report = with_roots(NOW);
    assert_eq!(report.problems, []);
    assert_eq!(
        report.sealed.unwrap().signers[0].timestamp,
        Some((true, NOW))
    );
    // Judged at the time of the stamp, also long after the certificate ended.
    assert_eq!(with_roots(NOW + 9 * 365 * DAY).exit_code(), 0);
    // Both files of one person count once.
    let merged = merge(&[&stamped, &done.sealed], None).unwrap();
    assert_eq!(merged.status.signed(), 1);
    assert!(merged.status.is_complete());
}

#[test]
fn stamps_with_a_wrong_certificate() {
    let root = Authority::new("Fake stamp root", Use::Root, None);
    let other = Authority::new("Another root", Use::Root, None);
    let not_for_stamps = Authority::new("Fake document signer", Use::Document, Some(&root));
    let over = Authority::with_times("Old stamp service", Use::Stamp, Some(&root), 0, NOW - DAY);
    let not_a_ca = Authority::new("Fake leaf", Use::Stamp, Some(&root));
    let below_leaf = Authority::new("Below a leaf", Use::Stamp, Some(&not_a_ca));
    let good = Authority::new("Fake stamp service", Use::Stamp, Some(&root));
    let w = World::new();
    for (authority, roots, confirmed) in [
        (&good, vec![&root], true),
        (&good, vec![&other], false),
        (&good, vec![], false),
        (&not_for_stamps, vec![&root], false),
        (&over, vec![&root], false),
        (&below_leaf, vec![&not_a_ca], false),
    ] {
        let mut files = Files::normal(&[BUDI]).signed(&[HANA]);
        let mut sig = files.sig(BUDI, None);
        sig.timestamp = Some(authority.stamp(&sig.stamped_hash(), NOW));
        files.add(sig.bytes());
        let roots = common::certs::roots(RootUse::Timestamp, &roots);
        let options = VerifyOptions {
            roots: &roots,
            ..w.options()
        };
        let report = verify(&files.zip(), &options);
        let want = if confirmed { vec![] } else { vec![Code::S4009] };
        assert_eq!(codes(&report), want, "{}", authority.name);
    }
}

/// A sealed file never gives a crash, whatever is changed in it.
#[test]
fn changed_bytes_never_pass() {
    let w = World::new();
    let good = Files::normal(&[BUDI]).signed(&[HANA, BUDI]).zip();
    assert_eq!(verify(&good, &w.options()).exit_code(), 0);
    for i in (0..good.len()).step_by(7) {
        let mut bad = good.clone();
        bad[i] ^= 1 << (i % 8);
        assert_eq!(verify(&bad, &w.options()).exit_code(), 1, "byte {i}");
    }
    for len in (0..good.len()).step_by(97) {
        assert_eq!(verify(&good[..len], &w.options()).exit_code(), 1);
    }
}

/// A signer is told of an attachment that the document never names, because the
/// signature covers it too.
#[test]
fn an_attachment_the_document_does_not_name_is_warned_about() {
    let w = World::new();
    let draft = seal(
        SealInput {
            source: SOURCE.as_bytes(),
            attachments: vec![
                ("gate-01.txt".into(), b"gate log, 3 seconds\n".to_vec()),
                ("other-terms.txt".into(), b"other terms\n".to_vec()),
            ],
            author: person(HANA),
            signers: vec![person(BUDI)],
            previous: None,
            profiles: &|id| (id == "site-note@1.0").then(|| PROFILE.into()),
            themes: &|id| tegas_theme::builtin_theme(id).map(Vec::from),
        },
        &w.engine,
    )
    .unwrap();
    let sealed = w.sign(&draft, HANA);
    for decision in [Decision::Sign, Decision::Reject("no".into())] {
        let prepared = w.prepare(&sealed, BUDI, decision).unwrap();
        let warned: Vec<(Code, Option<&str>)> = prepared
            .warnings
            .iter()
            .map(|p| (p.code, p.file.as_deref()))
            .collect();
        assert_eq!(warned, [(Code::S4015, Some("attachments/other-terms.txt"))]);
    }
}
