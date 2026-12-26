//! Sealed files, final PDFs and the lists that a person imports.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use tegas_core::json::{self, Json};
use tegas_seal::*;

use crate::entries::{split, Entry};
use crate::{files, read};

/// The sealed cases. They all use the lists and the PDF in `common/`.
pub const CASES: &str = "conformance/seal/cases";

/// Gives the PDFs of a conformance case in place of the real engine.
struct Engine {
    pdf: Vec<u8>,
    made: Vec<u8>,
}

impl Renderer for Engine {
    fn version(&self) -> &str {
        "0.3.0"
    }

    fn released(&self) -> &[&str] {
        &["0.2.0", "0.3.0"]
    }

    fn render(&self, _: &RenderInput) -> Result<Vec<u8>, String> {
        Ok(self.pdf.clone())
    }

    fn add_signature_page(
        &self,
        _: &[u8],
        _: &SignaturePage,
        _: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        Ok(self.made.clone())
    }
}

struct World {
    trusted: TrustedList,
    keys: KeyList,
    now: i64,
    engine: Engine,
    roots: Roots,
    /// The `final` case: its sealed file and its final PDF.
    sealed: Vec<u8>,
    made: Vec<u8>,
    /// The cases that pass in full, by their `statement.json`.
    good: GoodFiles,
    /// The times of their time stamps.
    stamp_times: HashSet<i64>,
    incomplete: Vec<u8>,
}

impl World {
    fn options(&self) -> VerifyOptions<'_> {
        VerifyOptions {
            renderer: Some(&self.engine),
            roots: &self.roots,
            ..VerifyOptions::new(&self.trusted, &self.keys, self.now)
        }
    }
}

type Parts = BTreeMap<String, Vec<u8>>;
type GoodFiles = HashMap<Vec<u8>, Good>;

const STATEMENT: &str = "statement.json";
const SIGNATURES: &str = "signatures/";

/// What a file with one statement may hold and still pass in full.
#[derive(Clone, Default)]
struct Good {
    /// Every content file, and no other.
    content: Parts,
    /// The signature files of the good cases, each also without its time stamp.
    /// The stamp is not under the Ed25519 signature, so such a file may pass.
    signatures: HashSet<Vec<u8>>,
    /// Those that had a time stamp, without it. SEAL section 9 does not read
    /// all of a stamp, so another one that the crate confirms may pass too.
    stamped: HashSet<Vec<u8>>,
}

/// The name of a signature file with these bytes.
fn signature_name(bytes: &[u8]) -> String {
    signature_file_name(&FileEntry::of("", bytes).sha256)
}

fn unstamped(signature: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(signature).expect("UTF-8");
    let mut json = json::parse(text, 16).expect("a signature file");
    if let Json::Object(members) = &mut json {
        for (name, value) in members {
            if name == "timestamp" {
                *value = Json::Null;
            }
        }
    }
    json.to_compact().into_bytes()
}

fn add_good(good: &mut GoodFiles, mut parts: Parts) {
    let statement = parts.remove(STATEMENT).expect("a statement");
    let (signatures, content): (Parts, Parts) = parts
        .into_iter()
        .partition(|(name, _)| name.starts_with(SIGNATURES));
    let known = good.entry(statement).or_insert_with(|| Good {
        content: content.clone(),
        ..Good::default()
    });
    assert!(known.content == content, "one statement, two contents");
    for signature in signatures.into_values() {
        let bare = unstamped(&signature);
        if bare != signature {
            known.stamped.insert(bare.clone());
        }
        known.signatures.insert(bare);
        known.signatures.insert(signature);
    }
}

/// Panics unless a file with these parts may pass in full: it has the statement
/// of a good case, exactly its content files and only its signatures.
fn held(good: &GoodFiles, mut parts: Parts) {
    let statement = parts.remove(STATEMENT).expect("no statement passes");
    let known = good.get(&statement).expect("a changed statement passes");
    let (signatures, content): (Parts, Parts) = parts
        .into_iter()
        .partition(|(name, _)| name.starts_with(SIGNATURES));
    assert!(
        content == known.content,
        "changed content passes: {:?}",
        content.keys()
    );
    for (name, bytes) in signatures {
        assert!(
            name == signature_name(&bytes)
                && (known.signatures.contains(&bytes)
                    || known.stamped.contains(&unstamped(&bytes))),
            "a changed signature passes: {name}"
        );
    }
}

/// Nothing to report: everybody signed and all is confirmed.
fn passes(report: &Report) -> bool {
    report.exit_code() == 0 && report.complete
}

/// The times of the time stamps that a report shows.
fn stamp_times(report: &Report) -> impl Iterator<Item = i64> + '_ {
    report
        .sealed
        .iter()
        .flat_map(|s| std::iter::once(&s.author).chain(&s.signers))
        .filter_map(|p| p.timestamp.map(|t| t.1))
}

fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let common = |name: &str| read(&format!("conformance/seal/common/{name}"));
        let case = |name: &str| read(&format!("{CASES}/{name}"));
        let made = case("final/final.pdf");
        let mut roots = Roots::default();
        // The second is the root of the `timestamp` case.
        let stamp_root = format!("{CASES}/timestamp/timestamp-root.der");
        for path in files("crates/tegas-seal/tests/data")
            .into_iter()
            .chain([stamp_root])
        {
            if path.ends_with("root.der") {
                for usage in [RootUse::Timestamp, RootUse::EMeterai, RootUse::Certified] {
                    roots.add(usage, &path, &read(&path)).expect("a root");
                }
            }
        }
        let mut world = World {
            trusted: TrustedList::parse(&common("trusted.json")).expect("trusted list"),
            keys: KeyList::parse(&common("keys.json")).expect("key list"),
            now: time::from_text("2026-12-24T10:00:00Z").expect("time"),
            engine: Engine {
                pdf: common("engine.pdf"),
                made: made.clone(),
            },
            roots,
            sealed: case("final/sealed.tegasx"),
            made,
            good: GoodFiles::new(),
            stamp_times: HashSet::new(),
            incomplete: case("incomplete/sealed.tegasx"),
        };
        let mut good = GoodFiles::new();
        for path in files(CASES) {
            if path.ends_with("/sealed.tegasx") {
                let bytes = read(&path);
                let report = verify(&bytes, &world.options());
                if passes(&report) {
                    world.stamp_times.extend(stamp_times(&report));
                    add_good(&mut good, parts(&bytes));
                }
            }
        }
        assert!(!good.is_empty(), "no case passes");
        world.good = good;
        let report = verify(
            &world.sealed,
            &VerifyOptions {
                final_pdf: Some(&world.made),
                ..world.options()
            },
        );
        assert!(
            report.final_pdf == "matches" && report.exit_code() == 0,
            "the unchanged final PDF does not match"
        );
        world
    })
}

fn parts(sealed: &[u8]) -> Parts {
    tegas_office::zip::open(sealed)
        .expect("a sealed file is a zip")
        .parts
}

/// A container that opens has one form of bytes. A file that passes in full
/// holds what one good case holds (see [`held`]): a changed one never passes.
pub fn sealed(data: &[u8]) {
    let world = world();
    if let Ok(container) = Container::open(data) {
        assert_eq!(
            container.to_bytes().expect("write"),
            data,
            "two forms of one file"
        );
    }
    let options = world.options();
    let report = verify(data, &options);
    report.to_json().to_compact();
    report.to_text();
    if passes(&report) {
        held(&world.good, parts(data));
        assert!(
            stamp_times(&report).all(|t| world.stamp_times.contains(&t)),
            "another time passes"
        );
    }
    let _ = status(data);
    let _ = merge(&[data, &world.sealed], Some(&options));
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut c, &b| {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
        }
        c
    })
}

/// The zip of SEAL section 2.1, with the files in its fixed order.
fn pack(mut entries: Vec<Entry>) -> Vec<u8> {
    const FIRST: [&str; 6] = [
        "statement.json",
        "document.tegas",
        "document.pdf",
        "profile/",
        "theme/",
        "attachments/",
    ];
    entries.sort_by_cached_key(|(name, _)| {
        let row = FIRST.iter().position(|start| name.starts_with(start));
        (row.unwrap_or(FIRST.len()), name.clone())
    });
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, content) in &entries {
        let name = &name.as_bytes()[..name.len().min(1000)];
        let offset = out.len() as u32;
        // Version, flags, method, time and date, then CRC, sizes and lengths.
        let mut head = [20u16, 0, 0, 0, 33].map(u16::to_le_bytes).concat();
        let size = content.len() as u32;
        head.extend([crc32(content), size, size].map(u32::to_le_bytes).concat());
        head.extend([name.len() as u16, 0].map(u16::to_le_bytes).concat());
        out.extend_from_slice(b"PK\x03\x04");
        for part in [&head[..], name, content] {
            out.extend_from_slice(part);
        }
        directory.extend_from_slice(b"PK\x01\x02\x14\0");
        directory.extend_from_slice(&head);
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name);
    }
    let start = out.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&directory);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend([count, count].map(u16::to_le_bytes).concat());
    out.extend(
        [directory.len() as u32, start]
            .map(u32::to_le_bytes)
            .concat(),
    );
    out.extend_from_slice(&[0; 2]);
    out
}

/// The entries in a good zip. A signature file is named after its bytes, as
/// its name must be, so that changed bytes are read and not only refused.
fn named(mut entries: Vec<Entry>) -> Vec<u8> {
    for (name, content) in &mut entries {
        if name.starts_with(SIGNATURES) {
            *name = signature_name(content);
        }
    }
    pack(entries)
}

/// The files of a sealed file in a good zip, held to the same as [`sealed`].
pub fn sealed_entries(data: &[u8]) {
    sealed(&named(split(data)));
}

/// The first byte says what the rest is: a whole final PDF, what follows the
/// sealed PDF, what follows the finalized file, or the DER of a PDF signature.
/// Only the final PDF that the engine makes matches, and only it passes.
pub fn final_pdf(data: &[u8]) {
    let world = world();
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let pdf = &world.engine.pdf[..];
    let file = match mode % 4 {
        0 => rest.to_vec(),
        1 => [pdf, rest].concat(),
        2 => [&world.made[..], rest].concat(),
        _ => {
            let mut roots = Roots::default();
            let _ = roots.add(RootUse::Timestamp, "root.der", rest);
            if let Ok(container) = Container::open(&world.sealed) {
                for name in container.signature_names() {
                    let _ = add_timestamp(&world.sealed, name, rest);
                }
            }
            signed(pdf, rest)
        }
    };
    for renderer in [Some(&world.engine as &dyn Renderer), None] {
        let report = verify(
            &world.sealed,
            &VerifyOptions {
                renderer,
                final_pdf: Some(&file),
                ..world.options()
            },
        );
        report.to_json().to_compact();
        report.to_text();
        if report.final_pdf == "matches" || report.exit_code() == 0 {
            assert!(
                renderer.is_some() && file == world.made,
                "a changed final PDF passes"
            );
        }
    }
}

/// A final PDF with one PDF signature that holds `der`.
fn signed(pdf: &[u8], der: &[u8]) -> Vec<u8> {
    let mut out = [pdf, b"\n%tegas-final 1-preview engine=0.3.0 attach=no\n"].concat();
    let hex: String = der.iter().map(|b| format!("{b:02x}")).collect();
    let line = |b: usize, c: usize| format!("/ByteRange [0 {b:010} {c:010} 0]");
    let start = out.len() + line(0, 0).len();
    out.extend_from_slice(line(start, start + hex.len() + 2).as_bytes());
    out.extend_from_slice(format!("<{hex}>").as_bytes());
    out
}

/// Every text that a person or a server hands over apart from a sealed file.
/// A list that is read writes the same list again.
pub fn lists(data: &[u8]) {
    let world = world();
    if let Ok(list) = TrustedList::parse(data) {
        let again = TrustedList::parse(&list.to_bytes()).expect("trusted list again");
        assert_eq!(again.to_bytes(), list.to_bytes());
    }
    if let Ok(list) = KeyList::parse(data) {
        let again = KeyList::parse(&list.to_bytes()).expect("key list again");
        assert_eq!(again, list);
        let company = KeyListOrigin::Company {
            domain: "client.example",
            trusted: &world.trusted,
        };
        for origin in [KeyListOrigin::Own, company] {
            let _ = world.keys.clone().join(&list, origin);
        }
    }
    for domain in ["client.example", "bank.example"] {
        if let Ok(file) = CompanyFile::parse(domain, data) {
            let _ = world.trusted.clone().add_fetched(&file, world.now);
        }
    }
    for issuer in ["https://login.client.example", GOOGLE] {
        let _ = read_discovery(issuer, data);
        let _ = world.keys.clone().observe(issuer, data, world.now);
    }
    let _ = Record::parse(data);
    let _ = Statement::parse(data);
    let _ = PendingSignature::from_secret_bytes(data);
    token(world, data);
}

/// `data` as the login token that ends a signature.
fn token(world: &World, data: &[u8]) {
    let Ok(token) = std::str::from_utf8(data) else {
        return;
    };
    // Made once: only the token changes.
    static PENDING: OnceLock<Vec<u8>> = OnceLock::new();
    let pending = PENDING.get_or_init(|| {
        let request = SignRequest {
            role: Role::Signer,
            email: "adi@gmail.com",
            decision: Decision::Sign,
            client_id: None,
        };
        let random = Randomness {
            key: [1; 32],
            salt: [2; 32],
            state: [3; 32],
            code_verifier: [4; 32],
        };
        prepare_held_signature(
            &world.incomplete,
            request,
            [5; 32],
            random,
            &world.options(),
        )
        .expect("prepare")
        .pending
        .to_secret_bytes()
        .to_vec()
    });
    let pending = PendingSignature::from_secret_bytes(pending).expect("pending");
    let done =
        complete_held_signature(&world.incomplete, pending, token, [0; 64], &world.options());
    assert!(done.is_err(), "a signature of zeros is accepted");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without this, a structured target would only make files that are refused.
    #[test]
    fn the_entries_of_a_good_file_give_its_bytes() {
        let file = read(&format!("{CASES}/complete/sealed.tegasx"));
        let package = tegas_office::zip::open(&file).expect("zip");
        assert_eq!(pack(split(&crate::join(&package.parts))), file);
        assert!(passes(&verify(&file, &world().options())));
    }

    fn case(name: &str) -> Parts {
        parts(&read(&format!("{CASES}/{name}/sealed.tegasx")))
    }

    fn signature_of(parts: &Parts, holds: &str) -> (String, String) {
        parts
            .iter()
            .filter(|(name, _)| name.starts_with(SIGNATURES))
            .map(|(name, bytes)| (name.clone(), String::from_utf8(bytes.clone()).unwrap()))
            .find(|(_, text)| text.contains(holds))
            .expect("a signature")
    }

    /// The report on `parts` with one signature changed, as `sealed_entries`
    /// makes the file.
    fn with_signature(mut parts: Parts, old: &str, new: &str) -> (Vec<u8>, Report) {
        let bytes = parts.remove(old).expect("the signature");
        assert_ne!(bytes, new.as_bytes());
        parts.insert(old.to_string(), new.as_bytes().to_vec());
        let file = named(split(&crate::join(&parts)));
        let report = verify(&file, &world().options());
        (file, report)
    }

    #[test]
    fn a_changed_signature_is_read() {
        let good = case("final");
        let (name, text) = signature_of(&good, "salt");
        let changed = text.replace(r#""salt":""#, r#""salt":"A"#);
        let (_, report) = with_signature(good, &name, &changed);
        let codes: Vec<Code> = report.problems.iter().map(|p| p.code).collect();
        assert!(!codes.contains(&Code::S4002), "{codes:?}");
        assert!(codes.contains(&Code::S4001), "{codes:?}");
        assert!(!passes(&report));
    }

    #[test]
    fn a_signature_without_its_time_stamp_may_pass() {
        let good = case("timestamp");
        let (name, text) = signature_of(&good, r#""timestamp":""#);
        let changed = String::from_utf8(unstamped(text.as_bytes())).unwrap();
        let (file, report) = with_signature(good, &name, &changed);
        assert!(passes(&report), "{}", report.to_text());
        held(&world().good, parts(&file));
    }

    /// The byte is in the set of digest algorithms of the token, which SEAL
    /// section 9 does not read.
    #[test]
    fn a_stamp_changed_where_it_is_not_read_may_pass() {
        let good = case("timestamp");
        let (name, mut text) = signature_of(&good, r#""timestamp":""#);
        let at = text.find(r#""timestamp":""#).unwrap() + r#""timestamp":""#.len() + 41;
        assert_eq!(&text[at..=at], "g");
        text.replace_range(at..=at, "w");
        let (file, report) = with_signature(good, &name, &text);
        assert!(passes(&report), "{}", report.to_text());
        held(&world().good, parts(&file));
    }

    /// Whether [`held`] refuses these parts, if they are said to pass.
    fn caught(good: &GoodFiles, parts: Parts) -> bool {
        std::panic::catch_unwind(|| held(good, parts)).is_err()
    }

    #[test]
    fn a_pass_of_mixed_or_missing_files_is_caught() {
        let mut good = world().good.clone();
        let one = case("final");
        let other = case("complete");
        assert!(!caught(&good, one.clone()));
        assert!(!caught(&good, other.clone()));

        // All good cases hold the same attachment, so one more is made up.
        let attachment = "attachments/gate-01.txt";
        let mut third = one.clone();
        third.insert(STATEMENT.into(), b"another statement".to_vec());
        third.insert(attachment.into(), b"another attachment".to_vec());
        add_good(&mut good, third.clone());
        assert!(!caught(&good, third.clone()));
        let mut swapped = one.clone();
        swapped.insert(attachment.into(), third[attachment].clone());
        assert!(caught(&good, swapped), "an attachment of another case");

        let mut left_out = one.clone();
        assert!(left_out.remove(attachment).is_some());
        assert!(caught(&good, left_out), "an attachment left out");

        let (name, _) = signature_of(&other, "salt");
        let mut foreign = one.clone();
        foreign.insert(name.clone(), other[&name].clone());
        assert!(caught(&good, foreign), "a signature of another statement");
    }
}
