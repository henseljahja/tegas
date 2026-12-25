//! Certificates, time stamps and PDF signatures from made-up authorities.

use super::{engine, hex, sha};
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::SigningKey;

pub fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let mut out = vec![tag];
    match body.len() {
        n @ 0..=0x7F => out.push(n as u8),
        n @ 0x80..=0xFF => out.extend([0x81, n as u8]),
        n => out.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    out.extend(body);
    out
}

pub fn oid(text: &str) -> Vec<u8> {
    let mut numbers = text.split('.').map(|n| n.parse::<u32>().unwrap());
    let first = numbers.next().unwrap() * 40 + numbers.next().unwrap();
    let mut body = Vec::new();
    for n in std::iter::once(first).chain(numbers) {
        let mut part = vec![(n & 0x7F) as u8];
        let mut n = n >> 7;
        while n > 0 {
            part.insert(0, (n & 0x7F) as u8 | 0x80);
            n >>= 7;
        }
        body.extend(part);
    }
    der(0x06, &[&body])
}

fn seq(parts: &[&[u8]]) -> Vec<u8> {
    der(0x30, parts)
}

fn time(unix: i64) -> Vec<u8> {
    let text: String = tegas_seal::time::to_text(unix)
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    der(0x18, &[text.as_bytes(), b"Z"])
}

fn name(text: &str) -> Vec<u8> {
    let part = seq(&[&oid("2.5.4.3"), &der(0x0C, &[text.as_bytes()])]);
    seq(&[&der(0x31, &[&part])])
}

const SHA256: &str = "2.16.840.1.101.3.4.2.1";
const ECDSA_SHA256: &str = "1.2.840.10045.4.3.2";

/// Threads of the tests take an authority with them.
pub type Sign = Box<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync>;

/// A key of another kind. This file is shared with tests that have no crate to
/// make one, so the caller makes it.
pub struct OtherKey {
    /// The `SubjectPublicKeyInfo` of the certificate.
    pub info: Vec<u8>,
    /// The object identifier of `signatureAlgorithm` in a signature.
    pub algorithm: &'static str,
    pub sign: Sign,
}

pub struct Authority {
    pub name: &'static str,
    pub key: SigningKey,
    pub cert: Vec<u8>,
    issuer: &'static str,
    /// Takes the place of `key`.
    other: Option<OtherKey>,
}

pub enum Use {
    Root,
    Stamp,
    /// Time stamp certificates that the spec does not accept: the extended key
    /// usage is not critical, holds more than `timeStamping`, or is not there.
    StampNotCritical,
    StampWider,
    StampNoUsage,
    Document,
    /// A CA with a path length limit.
    CaBelow(u8),
    /// A certificate whose key usage does not allow signing.
    Encipher,
}

/// The verifier's roots for one use.
pub fn roots(usage: tegas_seal::RootUse, list: &[&Authority]) -> tegas_seal::Roots {
    let mut roots = tegas_seal::Roots::default();
    for root in list {
        roots.add(usage, root.name, &root.cert).unwrap();
    }
    roots
}

pub const FROM: i64 = 1_767_225_600; // 2026-01-01
pub const UNTIL: i64 = 1_861_920_000; // 2029-01-01

impl Authority {
    pub fn new(name_text: &'static str, usage: Use, issuer: Option<&Authority>) -> Authority {
        Authority::with_times(name_text, usage, issuer, FROM, UNTIL)
    }

    pub fn with_times(
        name_text: &'static str,
        usage: Use,
        issuer: Option<&Authority>,
        from: i64,
        until: i64,
    ) -> Authority {
        Authority::build(name_text, usage, issuer, from, until, None)
    }

    /// A certificate for `other`, which also makes its signatures.
    pub fn with_key(
        name_text: &'static str,
        usage: Use,
        issuer: Option<&Authority>,
        other: OtherKey,
    ) -> Authority {
        Authority::build(name_text, usage, issuer, FROM, UNTIL, Some(other))
    }

    fn build(
        name_text: &'static str,
        usage: Use,
        issuer: Option<&Authority>,
        from: i64,
        until: i64,
        other: Option<OtherKey>,
    ) -> Authority {
        let key = SigningKey::from_slice(&sha(name_text.as_bytes())).unwrap();
        let algorithm = seq(&[&oid(ECDSA_SHA256)]);
        let point = key.verifying_key().to_sec1_point(false);
        let info = other.as_ref().map_or_else(
            || {
                seq(&[
                    &seq(&[&oid("1.2.840.10045.2.1"), &oid("1.2.840.10045.3.1.7")]),
                    &der(0x03, &[&[0], point.as_bytes()]),
                ])
            },
            |other| other.info.clone(),
        );
        let critical = der(0x01, &[&[0xFF]]);
        let extension = |id: &str, value: &[u8]| seq(&[&oid(id), &critical, &der(0x04, &[value])]);
        let stamping = oid("1.3.6.1.5.5.7.3.8");
        let digital = extension("2.5.29.15", &der(0x03, &[&[7, 0x80]]));
        let extensions = match usage {
            Use::Root => [
                extension("2.5.29.19", &seq(&[&der(0x01, &[&[0xFF]])])),
                extension("2.5.29.15", &der(0x03, &[&[2, 0x04]])),
            ]
            .concat(),
            Use::Stamp => [digital, extension("2.5.29.37", &seq(&[&stamping]))].concat(),
            Use::StampNotCritical => {
                let usage = der(0x04, &[&seq(&[&stamping])]);
                [digital, seq(&[&oid("2.5.29.37"), &usage])].concat()
            }
            Use::StampWider => {
                let both = seq(&[&stamping, &oid("1.3.6.1.5.5.7.3.3")]);
                [digital, extension("2.5.29.37", &both)].concat()
            }
            Use::StampNoUsage => digital,
            Use::Document => extension("2.5.29.15", &der(0x03, &[&[6, 0xC0]])),
            Use::CaBelow(limit) => [
                extension(
                    "2.5.29.19",
                    &seq(&[&der(0x01, &[&[0xFF]]), &der(0x02, &[&[limit]])]),
                ),
                extension("2.5.29.15", &der(0x03, &[&[2, 0x04]])),
            ]
            .concat(),
            Use::Encipher => extension("2.5.29.15", &der(0x03, &[&[5, 0x20]])),
        };
        let issuer_name = issuer.map_or(name_text, |i| i.name);
        let signed = seq(&[
            &der(0xA0, &[&der(0x02, &[&[2]])]),
            &der(0x02, &[&[7]]),
            &algorithm,
            &name(issuer_name),
            &seq(&[&time(from), &time(until)]),
            &name(name_text),
            &info,
            &der(0xA3, &[&seq(&[&extensions])]),
        ]);
        let signer = issuer.map_or(&key, |i| &i.key);
        let signature: p256::ecdsa::Signature = signer.sign(&signed);
        let cert = seq(&[
            &signed,
            &algorithm,
            &der(0x03, &[&[0], signature.to_der().as_bytes()]),
        ]);
        Authority {
            name: name_text,
            key,
            cert,
            issuer: issuer_name,
            other,
        }
    }

    /// A CMS SignedData. `inside` says whether the content is part of it, and
    /// `chain` holds the certificates besides the one of the signer.
    fn cms(
        &self,
        kind: &str,
        content: &[u8],
        inside: bool,
        extra: &[Vec<u8>],
        chain: &[&Authority],
    ) -> Vec<u8> {
        let attribute = |id: &str, value: &[u8]| seq(&[&oid(id), &der(0x31, &[value])]);
        let mut attributes = vec![
            attribute("1.2.840.113549.1.9.3", &oid(kind)),
            attribute("1.2.840.113549.1.9.4", &der(0x04, &[&sha(content)])),
        ];
        attributes.extend(extra.iter().cloned());
        attributes.sort();
        let attributes = attributes.concat();
        let signed = der(0x31, &[&attributes]);
        let (algorithm, signature) = match &self.other {
            Some(other) => (
                seq(&[&oid(other.algorithm), &[5, 0]]),
                (other.sign)(&signed),
            ),
            None => {
                let signature: p256::ecdsa::Signature = self.key.sign(&signed);
                let bytes = signature.to_der().as_bytes().to_vec();
                (seq(&[&oid(ECDSA_SHA256)]), bytes)
            }
        };
        let digest = seq(&[&oid(SHA256)]);
        let info = seq(&[
            &der(0x02, &[&[1]]),
            &seq(&[&name(self.issuer), &der(0x02, &[&[7]])]),
            &digest,
            &der(0xA0, &[&attributes]),
            &algorithm,
            &der(0x04, &[&signature]),
        ]);
        let body = if inside {
            der(0xA0, &[&der(0x04, &[content])])
        } else {
            Vec::new()
        };
        let data = seq(&[
            &der(0x02, &[&[if inside { 3 } else { 1 }]]),
            &der(0x31, &[&digest]),
            &seq(&[&oid(kind), &body]),
            &der(
                0xA0,
                &[
                    &self.cert,
                    &chain
                        .iter()
                        .flat_map(|a| a.cert.clone())
                        .collect::<Vec<_>>(),
                ],
            ),
            &der(0x31, &[&info]),
        ]);
        seq(&[&oid("1.2.840.113549.1.7.2"), &der(0xA0, &[&data])])
    }

    /// An RFC 3161 token.
    pub fn stamp(&self, hash: &[u8; 32], at: i64) -> Vec<u8> {
        let info = seq(&[
            &der(0x02, &[&[1]]),
            &oid("1.2.3.4"),
            &seq(&[&seq(&[&oid(SHA256), &[5, 0]]), &der(0x04, &[hash])]),
            &der(0x02, &[&[42]]),
            &time(at),
        ]);
        let id = seq(&[&seq(&[&seq(&[&der(0x04, &[&sha(&self.cert)])])])]);
        let names = seq(&[&oid("1.2.840.113549.1.9.16.2.47"), &der(0x31, &[&id])]);
        self.cms("1.2.840.113549.1.9.16.1.4", &info, true, &[names], &[])
    }

    /// The answer of a time stamp authority that holds the token.
    pub fn stamp_answer(&self, hash: &[u8; 32], at: i64) -> Vec<u8> {
        seq(&[&seq(&[&der(0x02, &[&[0]])]), &self.stamp(hash, at)])
    }

    /// Adds a PDF signature behind `pdf`, as a stamping service would.
    pub fn sign_pdf(&self, pdf: &[u8], at: i64) -> Vec<u8> {
        self.sign_pdf_as(pdf, at, "/ByteRange")
    }

    /// The same, with another spelling of the name `/ByteRange`.
    pub fn sign_pdf_as(&self, pdf: &[u8], at: i64, name: &str) -> Vec<u8> {
        self.sign_pdf_with(pdf, at, name, &[], false)
    }

    /// The same, with the certificates of a chain, or with the signed bytes
    /// inside the signature, which makes it not detached.
    pub fn sign_pdf_with(
        &self,
        pdf: &[u8],
        at: i64,
        name: &str,
        chain: &[&Authority],
        inside: bool,
    ) -> Vec<u8> {
        // Larger only where needed, so that the other files stay as they are.
        let hole = if chain.is_empty() && !inside {
            4096
        } else {
            16384
        };
        let numbers = "[0 0000000000 0000000000 0000000000]";
        let body = format!(
            "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached {name} {numbers} /Contents <{}> >>",
            "0".repeat(hole)
        );
        let trailer = format!("/Size 21 /Root 1 0 R /Prev {}", engine::last_table(pdf));
        let mut out = engine::append(pdf, &[(20, body.into_bytes())], &trailer);
        let find = |out: &[u8], what: &[u8]| {
            (pdf.len()..out.len())
                .find(|i| out[*i..].starts_with(what))
                .unwrap()
        };
        let b = find(&out, b"/Contents <") + 10;
        let c = b + hole + 2;
        let range = format!("[0 {b:010} {c:010} {:010}]", out.len() - c);
        let at_range = find(&out, numbers.as_bytes());
        out[at_range..at_range + range.len()].copy_from_slice(range.as_bytes());
        let signing_time = seq(&[&oid("1.2.840.113549.1.9.5"), &der(0x31, &[&time(at)])]);
        let covered = [&out[..b], &out[c..]].concat();
        let cms = hex(&self.cms(
            "1.2.840.113549.1.7.1",
            &covered,
            inside,
            &[signing_time],
            chain,
        ));
        assert!(cms.len() <= hole);
        out[b + 1..b + 1 + cms.len()].copy_from_slice(cms.as_bytes());
        out
    }
}
