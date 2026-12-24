//! The trusted list, company files and the key list.

mod common;

use common::*;
use proptest::prelude::*;
use tegas_seal::*;

const OIDC: &str = r#"{"kind": "oidc", "issuer": "https://login.client.example", "tenant": null, "client-ids": ["tegas"], "user-id-claim": "sub"}"#;

fn company(domain: &str, provider: &str) -> CompanyFile {
    let text = format!(
        r#"{{"company-file-version": 1, "domain": "{domain}", "name": "Client", "providers": [{provider}], "signing-page": "https://sign.{domain}/"}}"#
    );
    CompanyFile::parse(domain, text.as_bytes()).unwrap()
}

fn code<T>(result: Result<T, Problem>) -> Option<Code> {
    result.err().map(|p| p.code)
}

#[test]
fn company_files_and_conflicts() {
    let mut list = TrustedList::built_in();
    let file = company("client.example", OIDC);
    assert_eq!(
        company_file_address("client.example"),
        "https://client.example/.well-known/tegas-company.json"
    );
    list.add_fetched(&file, NOW).unwrap();
    // The same file again changes nothing. Another one is a conflict.
    list.add_fetched(&file, NOW + 1).unwrap();
    list.add_imported(&file, &file.fingerprint, NOW).unwrap();
    assert_eq!(list.entries().len(), 2);
    let changed = company("client.example", &OIDC.replace("\"tegas\"", "\"other\""));
    assert_eq!(code(list.add_fetched(&changed, NOW)), Some(Code::S6004));
    assert_eq!(list.remove("client.example"), 1);
    list.add_fetched(&changed, NOW).unwrap();

    // Another company may use the same provider, but not read it in another way.
    let same = company("bank.example", OIDC);
    list.add_fetched(&same, NOW).unwrap();
    let twisted = company("shop.example", &OIDC.replace("\"sub\"", "\"email\""));
    assert_eq!(code(list.add_fetched(&twisted, NOW)), Some(Code::S6004));

    let mut other = TrustedList::built_in();
    let wrong = other.add_imported(&file, &"0".repeat(64), NOW);
    assert_eq!(code(wrong), Some(Code::S6009));
    other.add_imported(&file, &file.fingerprint, NOW).unwrap();
    let shown = other.entries()[1].source.shown();
    assert!(shown.contains("imported") && shown.contains(&file.fingerprint));

    for list in [list, other] {
        assert_eq!(TrustedList::parse(&list.to_bytes()).unwrap(), list);
    }
}

#[test]
fn entries_of_the_user() {
    let entry = |kind, issuer: &str, domain: &str| Entry {
        kind,
        issuer: issuer.into(),
        tenant: None,
        client_ids: vec!["app".into()],
        domains: vec![domain.into()],
        user_id_claim: "sub".into(),
        source: Source::BuiltIn,
        added: NOW,
    };
    let mut list = TrustedList::built_in();
    list.add(entry(ProviderKind::Google, GOOGLE, "*")).unwrap();
    assert_eq!(list.entries()[1].source, Source::User);
    for (kind, issuer, domain, want) in [
        (
            ProviderKind::Oidc,
            "https://id.example",
            "gmail.com",
            Code::S6003,
        ),
        (ProviderKind::Oidc, "https://id.example", "*", Code::S6005),
        (
            ProviderKind::Oidc,
            "https://id.example",
            "Client.example",
            Code::S6005,
        ),
        (
            ProviderKind::Oidc,
            "https://id.example/?a",
            "client.example",
            Code::S6005,
        ),
        (
            ProviderKind::Oidc,
            "https://Id.example",
            "client.example",
            Code::S6005,
        ),
        (ProviderKind::Oidc, GOOGLE, "client.example", Code::S6005),
        (
            ProviderKind::Entra,
            ENTRA_ISSUER,
            "client.example",
            Code::S6005,
        ),
    ] {
        assert_eq!(
            code(list.add(entry(kind, issuer, domain))),
            Some(want),
            "{issuer} {domain}"
        );
    }
}

/// The list that ships with the project has no registration, so it confirms nobody.
#[test]
fn the_built_in_list_confirms_nobody_yet() {
    let sealed = Files::normal(&[ADI]).signed(&[HANA, ADI]).zip();
    let trusted = TrustedList::built_in();
    let keys = keys();
    let report = verify(&sealed, &VerifyOptions::new(&trusted, &keys, NOW));
    assert_eq!(report.logins(), (0, 2));
    assert!(report.problems.iter().any(|p| p.code == Code::S5006));
}

#[test]
fn looking_at_keys_over_time() {
    let set = |keys: &[(&str, &str)]| {
        let all: Vec<String> = keys
            .iter()
            .map(|(kid, seed)| SecretKey::ec(seed).jwk(kid))
            .collect();
        format!(r#"{{"keys":[{}]}}"#, all.join(","))
    };
    let issuer = CLIENT_ISSUER;
    let mut list = KeyList::default();
    let look = |list: &mut KeyList, keys: &[(&str, &str)], at| {
        list.observe(issuer, set(keys).as_bytes(), at)
    };
    assert_eq!(look(&mut list, &[("a", "a")], 1000).unwrap().new, ["a"]);
    look(&mut list, &[("a", "a"), ("b", "b")], 2000).unwrap();
    assert_eq!(look(&mut list, &[("b", "b")], 3000).unwrap().gone, ["a"]);
    look(&mut list, &[("b", "b")], 4000).unwrap();
    let times = |list: &KeyList, i: usize| {
        let k = &list.keys()[i];
        (k.first_seen, k.last_seen, k.not_seen_at, k.gone_at)
    };
    assert_eq!(times(&list, 0), (1000, 2000, None, Some(3000)));
    assert_eq!(times(&list, 1), (2000, 4000, Some(1000), None));
    assert_eq!(list.last_look(issuer), Some(4000));

    // A clock that went back, and another key under a known ID, change nothing.
    let before = list.clone();
    assert_eq!(
        code(look(&mut list, &[("b", "b")], 3500)),
        Some(Code::S6008)
    );
    assert_eq!(
        code(look(&mut list, &[("c", "c"), ("b", "x")], 5000)),
        Some(Code::S6007)
    );
    assert_eq!(list, before);
    assert_eq!(KeyList::parse(&list.to_bytes()).unwrap(), list);

    // Joining, in both orders.
    let mut other = KeyList::default();
    look(&mut other, &[("b", "b")], 1500).unwrap();
    look(&mut other, &[("d", "d")], 6000).unwrap();
    let mut joined = list.clone();
    joined.join(&other, KeyListOrigin::Own).unwrap();
    assert_eq!(times(&joined, 1), (1500, 4000, Some(1000), Some(6000)));
    assert_eq!(joined.keys().len(), 3);
    let mut turned = other.clone();
    turned.join(&list, KeyListOrigin::Own).unwrap();
    assert_eq!(times(&turned, 0), times(&joined, 1));
    let mut forged = KeyList::default();
    look(&mut forged, &[("b", "forged")], 1500).unwrap();
    assert_eq!(
        code(joined.join(&forged, KeyListOrigin::Own)),
        Some(Code::S6007)
    );
}

#[test]
fn discovery_addresses() {
    for (issuer, address) in [
        (GOOGLE, "https://accounts.google.com/.well-known/openid-configuration"),
        ("https://a.example/", "https://a.example/.well-known/openid-configuration"),
        (ENTRA_ISSUER, "https://login.microsoftonline.com/11111111-2222-4333-8444-555555555555/v2.0/.well-known/openid-configuration"),
    ] {
        assert_eq!(discovery_address(issuer), address);
    }
}

fn options<'a>(
    trusted: &'a TrustedList,
    keys: &'a KeyList,
    final_pdf: &'a [u8],
) -> VerifyOptions<'a> {
    VerifyOptions {
        final_pdf: Some(final_pdf),
        ..VerifyOptions::new(trusted, keys, NOW)
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 128,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Nothing that comes from outside gives a crash.
    #[test]
    fn junk_never_crashes(junk in proptest::collection::vec(any::<u8>(), 0..400), cut in 0usize..400) {
        let (trusted, keys) = (trusted(), keys());
        let _ = TrustedList::parse(&junk);
        let _ = KeyList::parse(&junk);
        let _ = CompanyFile::parse("client.example", &junk);
        let _ = read_discovery(GOOGLE, &junk);
        let _ = KeyList::default().observe(GOOGLE, &junk, NOW);
        let _ = PendingSignature::from_secret_bytes(&junk);
        let _ = Record::parse(&junk);
        let _ = Statement::parse(&junk);
        let _ = verify(&junk, &options(&trusted, &keys, &junk));

        // Junk in the place of each file, with everything around it right.
        let mut files = Files::normal(&[BUDI]);
        *files.get("document.tegas") = junk.clone();
        *files.get("profile/site-note@1.0.json") = junk.clone();
        *files.get("theme/straventa@1.0.json") = junk.clone();
        files.state(&common::Says::new(&[BUDI]));
        files.add(junk.clone());
        let mut sig = files.sig(HANA, None);
        sig.timestamp = Some(junk.clone());
        files.add(sig.bytes());
        let pdf = files.0[2].1.clone();
        let marker = b"\n%tegas-final 1-preview engine=0.3.0 attach=no\n".to_vec();
        let last = [&pdf[..], &marker, b"/ByteRange", &junk].concat();
        prop_assert_eq!(verify(&files.zip(), &options(&trusted, &keys, &last)).exit_code(), 1);
        let mut zip = files.zip();
        let at = zip.len().saturating_sub(cut);
        zip.truncate(at);
        zip.extend(&junk);
        let _ = verify(&zip, &options(&trusted, &keys, &last));
    }

    /// A changed byte outside the CMS value is never confirmed. Inside it, a few
    /// bytes such as its version are not signed. Then the answer stays the same.
    #[test]
    fn changed_stamps(at in any::<prop::sample::Index>(), bit in 0u8..8) {
        use common::certs::{Authority, Use};
        let root = Authority::new("Fake Meterai Root", Use::Root, None);
        let signer = Authority::new("Fake e-Meterai Service", Use::Document, Some(&root));
        let files = Files::normal(&[BUDI]).signed(&[HANA, BUDI]);
        let base = [&files.0[2].1[..], b"\n%tegas-final 1-preview engine=0.3.0 attach=no\n"].concat();
        let good = signer.sign_pdf(&base, NOW);
        let find = |byte: &[u8]| (base.len()..good.len()).find(|i| good[*i..].starts_with(byte)).unwrap();
        let value = find(b"/Contents <") + 11..find(b"> >>");
        let i = base.len() + at.index(good.len() - base.len());
        let mut pdf = good.clone();
        pdf[i] ^= 1 << bit;
        let roots = common::certs::roots(RootUse::EMeterai, &[&root]);
        let (trusted, keys, zip) = (trusted(), keys(), files.zip());
        let look = |pdf: &[u8]| {
            verify(&zip, &VerifyOptions { roots: &roots, ..options(&trusted, &keys, pdf) }).pdf_signatures
        };
        let want = look(&good);
        prop_assert_eq!(want[0].trust, Trust::Confirmed);
        let have = look(&pdf);
        if have.iter().any(|s| s.trust == Trust::Confirmed) {
            prop_assert!(value.contains(&i), "byte {}", i - base.len());
            prop_assert_eq!(have, want);
        }
    }
}
