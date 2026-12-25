//! Certificates (RFC 5280), CMS signatures (RFC 5652) and time stamps
//! (RFC 3161), as far as SEAL sections 9 and 12.3 need them.
//!
//! Nothing here is trusted by itself. Every chain must end at a root that the
//! caller supplied.

use crate::der::{self, oid, Der};
use crate::keys::{Hash, PublicKey};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use sha1::Sha1;
use sha2::{Digest, Sha256};

const SIGNED_DATA: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x07 0x02);
const DATA: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x07 0x01);
const TST_INFO: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x10 0x01 0x04);
const CONTENT_TYPE: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x03);
const MESSAGE_DIGEST: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x04);
const SIGNING_TIME: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x05);
const SIGNING_CERTIFICATE: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x10 0x02 0x0C);
const SIGNING_CERTIFICATE_V2: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x09 0x10 0x02 0x2F);
pub(crate) const SHA256: &[u8] = oid!(0x60 0x86 0x48 0x01 0x65 0x03 0x04 0x02 0x01);
const SHA384: &[u8] = oid!(0x60 0x86 0x48 0x01 0x65 0x03 0x04 0x02 0x02);
const SHA512: &[u8] = oid!(0x60 0x86 0x48 0x01 0x65 0x03 0x04 0x02 0x03);
const RSA: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x01 0x01);
const RSA_SHA256: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x01 0x0B);
const RSA_SHA384: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x01 0x0C);
const RSA_SHA512: &[u8] = oid!(0x2A 0x86 0x48 0x86 0xF7 0x0D 0x01 0x01 0x0D);
const EC: &[u8] = oid!(0x2A 0x86 0x48 0xCE 0x3D 0x02 0x01);
const P256: &[u8] = oid!(0x2A 0x86 0x48 0xCE 0x3D 0x03 0x01 0x07);
const P384: &[u8] = oid!(0x2B 0x81 0x04 0x00 0x22);
const ECDSA_SHA256: &[u8] = oid!(0x2A 0x86 0x48 0xCE 0x3D 0x04 0x03 0x02);
const ECDSA_SHA384: &[u8] = oid!(0x2A 0x86 0x48 0xCE 0x3D 0x04 0x03 0x03);
const ECDSA_SHA512: &[u8] = oid!(0x2A 0x86 0x48 0xCE 0x3D 0x04 0x03 0x04);
const BASIC_CONSTRAINTS: &[u8] = oid!(0x55 0x1D 0x13);
const KEY_USAGE: &[u8] = oid!(0x55 0x1D 0x0F);
const EXTENDED_KEY_USAGE: &[u8] = oid!(0x55 0x1D 0x25);
const TIME_STAMPING: &[u8] = oid!(0x2B 0x06 0x01 0x05 0x05 0x07 0x03 0x08);
/// Policies and address names may be critical. They change nothing here.
const HARMLESS: [&[u8]; 2] = [oid!(0x55 0x1D 0x20), oid!(0x55 0x1D 0x11)];

const CONTEXT_0: u8 = 0xA0;
const CONTEXT_1: u8 = 0xA1;
const CONTEXT_3: u8 = 0xA3;
const MAX_CHAIN: usize = 6;

/// How a signature is checked. `None` for what the spec does not list.
#[derive(Clone, Copy, PartialEq)]
enum Scheme {
    Rsa(Hash),
    Ecdsa(Hash),
}

/// A key of a certificate. Time stamp authorities also use P-384, which login
/// tokens do not.
#[derive(Clone, Debug)]
enum CertificateKey {
    Listed(PublicKey),
    P384(p384::ecdsa::VerifyingKey),
}

fn scheme(algorithm: &[u8], digest: Option<Hash>) -> Option<Scheme> {
    Some(match algorithm {
        RSA_SHA256 => Scheme::Rsa(Hash::Sha256),
        RSA_SHA384 => Scheme::Rsa(Hash::Sha384),
        RSA_SHA512 => Scheme::Rsa(Hash::Sha512),
        RSA => Scheme::Rsa(digest?),
        ECDSA_SHA256 => Scheme::Ecdsa(Hash::Sha256),
        ECDSA_SHA384 => Scheme::Ecdsa(Hash::Sha384),
        ECDSA_SHA512 => Scheme::Ecdsa(Hash::Sha512),
        _ => return None,
    })
}

/// P-256 goes with SHA-256 only, P-384 with SHA-384 and SHA-512. `None` for a
/// pair of key and scheme that the spec does not list: nothing was checked.
fn verify(key: &CertificateKey, scheme: Scheme, message: &[u8], signature: &[u8]) -> Option<bool> {
    Some(match (key, scheme) {
        (CertificateKey::Listed(key @ PublicKey::Rsa { .. }), Scheme::Rsa(hash)) => {
            key.verify_rsa(hash, message, signature)
        }
        (CertificateKey::Listed(PublicKey::P256(key)), Scheme::Ecdsa(Hash::Sha256)) => {
            p256::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| key.verify_prehash(&Sha256::digest(message), &s).is_ok())
        }
        (CertificateKey::P384(key), Scheme::Ecdsa(hash @ (Hash::Sha384 | Hash::Sha512))) => {
            p384::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| key.verify_prehash(&hash.of(message), &s).is_ok())
        }
        _ => return None,
    })
}

/// The object identifier of an AlgorithmIdentifier, and whether it has no
/// parameters other than NULL.
fn any_algorithm<'a>(der: &mut Der<'a>) -> Option<(&'a [u8], bool)> {
    let mut seq = der.open(der::SEQUENCE)?;
    let id = seq.oid()?;
    let mut plain = true;
    if !seq.is_empty() {
        let parameters = seq.next()?;
        plain = parameters.tag == 0x05 && parameters.body.is_empty();
    }
    seq.end()?;
    Some((id, plain))
}

/// The object identifier of an AlgorithmIdentifier. Parameters other than
/// NULL are refused.
fn algorithm<'a>(der: &mut Der<'a>) -> Option<&'a [u8]> {
    any_algorithm(der).filter(|a| a.1).map(|a| a.0)
}

fn digest_algorithm(der: &mut Der) -> Option<Hash> {
    match algorithm(der)? {
        SHA256 => Some(Hash::Sha256),
        SHA384 => Some(Hash::Sha384),
        SHA512 => Some(Hash::Sha512),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Certificate<'a> {
    whole: &'a [u8],
    signed: &'a [u8],
    /// Of the signature of the issuer. Empty if it has parameters, as
    /// RSASSA-PSS has: the certificate is read, but no link rests on it.
    algorithm: &'a [u8],
    signature: &'a [u8],
    serial: &'a [u8],
    issuer: &'a [u8],
    subject: &'a [u8],
    from: i64,
    until: i64,
    /// `None` if this program cannot use the key.
    key: Option<CertificateKey>,
    /// Object identifier, critical, value.
    extensions: Vec<(&'a [u8], bool, &'a [u8])>,
}

impl<'a> Certificate<'a> {
    /// Whether this can be a root certificate: it can be read, and its key can
    /// be used.
    pub fn is_usable(whole: &[u8]) -> bool {
        Certificate::parse(whole).is_some_and(|c| c.key.is_some())
    }

    fn parse(whole: &'a [u8]) -> Option<Certificate<'a>> {
        let mut outer = der::only(whole, der::SEQUENCE)?;
        let signed = outer.take(der::SEQUENCE)?;
        let (algorithm_outside, plain) = any_algorithm(&mut outer)?;
        let signature = outer.bits()?;
        outer.end()?;

        let mut tbs = Der::new(signed.body);
        let mut version = tbs.open(CONTEXT_0)?;
        if version.small()? != 2 {
            return None;
        }
        version.end()?;
        let serial = tbs.take(der::INTEGER)?.whole;
        if any_algorithm(&mut tbs)?.0 != algorithm_outside {
            return None;
        }
        let issuer = tbs.take(der::SEQUENCE)?.whole;
        let mut validity = tbs.open(der::SEQUENCE)?;
        let from = der::time(validity.next()?)?;
        let until = der::time(validity.next()?)?;
        validity.end()?;
        let subject = tbs.take(der::SEQUENCE)?.whole;
        let key = public_key(tbs.open(der::SEQUENCE)?);
        for unique_id in [0x81, 0x82] {
            tbs.take(unique_id);
        }
        let mut extensions = Vec::new();
        if let Some(mut wrapper) = tbs.open(CONTEXT_3) {
            let mut list = wrapper.open(der::SEQUENCE)?;
            wrapper.end()?;
            while !list.is_empty() {
                let mut one = list.open(der::SEQUENCE)?;
                let id = one.oid()?;
                let critical = one.take(der::BOOLEAN).is_some_and(|b| b.body != [0]);
                let value = one.take(der::OCTET_STRING)?.body;
                one.end()?;
                if extensions.iter().any(|(other, _, _)| *other == id) {
                    return None;
                }
                extensions.push((id, critical, value));
            }
        }
        tbs.end()?;
        Some(Certificate {
            whole,
            signed: signed.whole,
            algorithm: if plain { algorithm_outside } else { &[] },
            signature,
            serial,
            issuer,
            subject,
            from,
            until,
            key,
            extensions,
        })
    }

    fn extension(&self, id: &[u8]) -> Option<(bool, &'a [u8])> {
        self.extensions
            .iter()
            .find(|e| e.0 == id)
            .map(|e| (e.1, e.2))
    }

    fn has_unknown_critical(&self) -> bool {
        self.extensions.iter().any(|(id, critical, _)| {
            *critical
                && ![BASIC_CONSTRAINTS, KEY_USAGE, EXTENDED_KEY_USAGE].contains(id)
                && !HARMLESS.contains(id)
        })
    }

    fn valid_at(&self, time: i64) -> bool {
        (self.from..=self.until).contains(&time) && !self.has_unknown_critical()
    }

    /// Whether it may sign certificates, with `below` CAs between it and the end.
    fn is_ca(&self, below: usize) -> bool {
        let limits = self.extension(BASIC_CONSTRAINTS).and_then(|(_, value)| {
            let mut seq = der::only(value, der::SEQUENCE)?;
            let ca = seq.take(der::BOOLEAN).is_some_and(|b| b.body == [0xFF]);
            let max = if seq.is_empty() {
                None
            } else {
                Some(seq.small()?)
            };
            seq.end()?;
            Some((ca, max))
        });
        let Some((true, max)) = limits else {
            return false;
        };
        max.is_none_or(|max| below <= max as usize) && self.may(0x04)
    }

    /// Whether the key usage allows a bit of its first byte. Without the
    /// extension everything is allowed.
    fn may(&self, bit: u8) -> bool {
        self.extension(KEY_USAGE).is_none_or(|(_, value)| {
            let mut der = Der::new(value);
            der.take(der::BIT_STRING)
                .is_some_and(|b| b.body.get(1).is_some_and(|b| b & bit != 0))
        })
    }

    fn issued(&self, other: &Certificate) -> bool {
        self.subject == other.issuer
            && self
                .key
                .as_ref()
                .zip(scheme(other.algorithm, None))
                .and_then(|(key, scheme)| verify(key, scheme, other.signed, other.signature))
                == Some(true)
    }

    /// The texts in the name of the holder.
    pub fn subject(&self) -> String {
        names(self.subject)
    }

    pub fn issuer(&self) -> String {
        names(self.issuer)
    }
}

fn public_key(mut info: Der) -> Option<CertificateKey> {
    let mut id = info.open(der::SEQUENCE)?;
    let kind = id.oid()?;
    let bits = info.bits()?;
    info.end()?;
    match kind {
        RSA => {
            let mut numbers = der::only(bits, der::SEQUENCE)?;
            let key = PublicKey::rsa(numbers.unsigned()?, numbers.unsigned()?)?;
            numbers.end()?;
            Some(CertificateKey::Listed(key))
        }
        EC => match id.oid()? {
            P256 => PublicKey::p256_point(bits).map(CertificateKey::Listed),
            // An uncompressed point, as for P-256.
            P384 if bits.len() == 97 && bits[0] == 4 => {
                p384::ecdsa::VerifyingKey::from_sec1_bytes(bits)
                    .ok()
                    .map(CertificateKey::P384)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The texts of a name, joined by commas. Odd characters are escaped.
fn names(name: &[u8]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut sets = der::only(name, der::SEQUENCE).unwrap_or(Der::new(&[]));
    while let Some(set) = sets.next() {
        let mut parts = Der::new(set.body);
        while let Some(part) = parts.next() {
            let mut part = Der::new(part.body);
            let value = part.oid().and_then(|_| part.next());
            if let Some(value) = value {
                let text: String = String::from_utf8_lossy(value.body)
                    .chars()
                    .take(200)
                    .map(|c| {
                        if tegas_core::value::is_forbidden(c) {
                            '?'
                        } else {
                            c
                        }
                    })
                    .collect();
                out.push(text);
            }
        }
    }
    out.join(", ")
}

/// How far a signature could be checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Right, and it leads to a root that the caller supplied.
    Confirmed,
    /// It could not be checked, or it leads to no supplied root.
    NotConfirmed,
    /// The digest or the signature is wrong.
    Broken,
}

impl Trust {
    pub fn name(self) -> &'static str {
        match self {
            Trust::Confirmed => "confirmed",
            Trust::NotConfirmed => "not-confirmed",
            Trust::Broken => "broken",
        }
    }
}

/// A CMS SignedData with one signer.
pub(crate) struct Signed<'a> {
    content_type: &'a [u8],
    content: Option<&'a [u8]>,
    certificates: Vec<Certificate<'a>>,
    signer: Option<usize>,
    digest: Hash,
    scheme: Option<Scheme>,
    /// The signed attributes with their tag, as they are hashed.
    attributes: Vec<u8>,
    signature: &'a [u8],
}

impl<'a> Signed<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Signed<'a>> {
        let mut outer = der::only(bytes, der::SEQUENCE)?;
        if outer.oid()? != SIGNED_DATA {
            return None;
        }
        let mut wrapper = outer.open(CONTEXT_0)?;
        outer.end()?;
        let mut data = wrapper.open(der::SEQUENCE)?;
        wrapper.end()?;
        data.small()?;
        data.take(der::SET)?;
        let mut content_info = data.open(der::SEQUENCE)?;
        let content_type = content_info.oid()?;
        let content = match content_info.open(CONTEXT_0) {
            Some(mut c) => {
                let content = c.take(der::OCTET_STRING)?.body;
                c.end()?;
                Some(content)
            }
            None => None,
        };
        content_info.end()?;
        let mut certificates = Vec::new();
        if let Some(mut list) = data.open(CONTEXT_0) {
            while !list.is_empty() {
                // One that cannot be read is left out. The chain then fails.
                let item = list.next()?;
                if certificates.len() < 20 {
                    certificates.extend(Certificate::parse(item.whole));
                }
            }
        }
        data.take(CONTEXT_1);
        let mut signers = data.open(der::SET)?;
        data.end()?;
        let mut info = signers.open(der::SEQUENCE)?;
        signers.end()?;
        // Version 1 names the certificate by its issuer and serial number.
        if info.small()? != 1 {
            return None;
        }
        let mut id = info.open(der::SEQUENCE)?;
        let issuer = id.take(der::SEQUENCE)?.whole;
        let serial = id.take(der::INTEGER)?.whole;
        id.end()?;
        let digest = digest_algorithm(&mut info)?;
        let mut attributes = info.take(CONTEXT_0)?.whole.to_vec();
        attributes[0] = der::SET;
        let scheme = algorithm(&mut info).map(|a| scheme(a, Some(digest)))?;
        let signature = info.take(der::OCTET_STRING)?.body;
        info.take(CONTEXT_1);
        info.end()?;
        Some(Signed {
            content_type,
            content,
            signer: certificates
                .iter()
                .position(|c: &Certificate| c.issuer == issuer && c.serial == serial),
            certificates,
            digest,
            scheme,
            attributes,
            signature,
        })
    }

    /// The one value of a signed attribute. `None` if it is missing or repeated.
    fn attribute(&self, id: &[u8]) -> Option<der::Item<'_>> {
        let mut list = der::only(&self.attributes, der::SET)?;
        let mut found = None;
        while !list.is_empty() {
            let mut one = list.open(der::SEQUENCE)?;
            if one.oid()? != id {
                continue;
            }
            let mut values = one.open(der::SET)?;
            let value = values.next()?;
            values.end()?;
            if found.replace(value).is_some() {
                return None;
            }
        }
        found
    }

    pub fn signer(&self) -> Option<&Certificate<'a>> {
        self.signer.map(|i| &self.certificates[i])
    }

    pub fn all_names(&self) -> String {
        self.certificates
            .iter()
            .map(|c| format!("{} {}", c.subject(), c.issuer()))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }

    pub fn signing_time(&self) -> Option<i64> {
        self.attribute(SIGNING_TIME).and_then(der::time)
    }

    /// Checks the digest and the signature over `content`. The chain is not checked.
    fn check(&self, content: &[u8]) -> Trust {
        let digest_fits = self
            .attribute(MESSAGE_DIGEST)
            .is_some_and(|d| d.tag == der::OCTET_STRING && d.body == self.digest.of(content));
        let type_fits = self
            .attribute(CONTENT_TYPE)
            .is_some_and(|t| t.tag == der::OID && t.body == self.content_type);
        if !digest_fits || !type_fits {
            return Trust::Broken;
        }
        let key = self.signer().and_then(|c| c.key.as_ref());
        let right = key
            .zip(self.scheme)
            .and_then(|(key, scheme)| verify(key, scheme, &self.attributes, self.signature));
        match right {
            None => Trust::NotConfirmed,
            Some(true) => Trust::Confirmed,
            Some(false) => Trust::Broken,
        }
    }

    /// Whether the certificate of the signer leads to one of the roots.
    fn leads_to(&self, roots: &[Vec<u8>], time: i64) -> bool {
        let Some(signer) = self.signer() else {
            return false;
        };
        let roots: Vec<Certificate> = roots.iter().filter_map(|r| Certificate::parse(r)).collect();
        let mut current = signer;
        let mut used = vec![signer.whole];
        for below in 0..MAX_CHAIN {
            if !current.valid_at(time) {
                return false;
            }
            if roots.iter().any(|r| r.whole == current.whole) {
                return true;
            }
            let fits = |c: &&Certificate| c.is_ca(below) && c.issued(current);
            // A root that is not valid then is skipped, as an embedded one is.
            if roots.iter().any(|r| r.valid_at(time) && fits(&r)) {
                // The root counts too.
                return below + 1 < MAX_CHAIN;
            }
            let next = self
                .certificates
                .iter()
                .filter(|c| !used.contains(&c.whole) && c.valid_at(time))
                .find(fits);
            let Some(next) = next else {
                return false;
            };
            used.push(next.whole);
            current = next;
        }
        false
    }

    /// Checks a signature over bytes that are outside the CMS, as in a PDF.
    pub fn check_detached(&self, content: &[u8], roots: &[Vec<u8>], now: i64) -> Trust {
        if self.content_type != DATA || self.content.is_some() {
            return Trust::NotConfirmed;
        }
        match self.check(content) {
            Trust::Confirmed
                if self.signer().is_some_and(|c| c.may(0x80 | 0x40))
                    && self.leads_to(roots, self.signing_time().unwrap_or(now)) =>
            {
                Trust::Confirmed
            }
            Trust::Broken => Trust::Broken,
            _ => Trust::NotConfirmed,
        }
    }
}

/// Checks an RFC 3161 token for `hash`. Gives its time, and whether it leads
/// to one of the roots. The text says what is wrong.
pub(crate) fn check_timestamp(
    token: &[u8],
    hash: &[u8; 32],
    roots: &[Vec<u8>],
) -> Result<(i64, bool), &'static str> {
    let signed = Signed::parse(token).ok_or("it cannot be read")?;
    let content = signed.content.ok_or("it has no content")?;
    if signed.content_type != TST_INFO {
        return Err("it is not a time stamp");
    }
    let info = || -> Option<(i64, bool)> {
        let mut info = der::only(content, der::SEQUENCE)?;
        if info.small()? != 1 {
            return None;
        }
        info.oid()?;
        let mut imprint = info.open(der::SEQUENCE)?;
        let same_hash =
            algorithm(&mut imprint)? == SHA256 && imprint.take(der::OCTET_STRING)?.body == hash;
        info.take(der::INTEGER)?;
        let time = info.take(der::GENERALIZED_TIME)?;
        Some((der::time(time)?, same_hash))
    };
    let (time, same_hash) = info().ok_or("its content cannot be read")?;
    if !same_hash {
        return Err("it is for something else");
    }
    if signed.check(content) != Trust::Confirmed {
        return Err("its signature is wrong or uses an algorithm that is not allowed");
    }
    let signer = signed.signer().ok_or("its certificate is missing")?;
    if !names_certificate(&signed, signer) {
        return Err("it does not name its certificate");
    }
    let for_stamps = signer
        .extension(EXTENDED_KEY_USAGE)
        .is_some_and(|(critical, value)| {
            critical
                && der::only(value, der::SEQUENCE)
                    .is_some_and(|mut l| l.oid() == Some(TIME_STAMPING) && l.is_empty())
        });
    Ok((time, for_stamps && signed.leads_to(roots, time)))
}

/// Whether `signingCertificateV2`, or else `signingCertificate`, holds the hash
/// of the signer's certificate (RFC 5816 section 2.2.1).
fn names_certificate(signed: &Signed, signer: &Certificate) -> bool {
    let first = |value: der::Item<'_>, v2: bool| -> Option<bool> {
        let mut first = der::only(value.whole, der::SEQUENCE)?
            .open(der::SEQUENCE)?
            .open(der::SEQUENCE)?;
        let named = if !v2 {
            // ESSCertID: always SHA-1.
            Sha1::digest(signer.whole).to_vec()
        } else if first.peek() == Some(der::SEQUENCE) {
            digest_algorithm(&mut first)?.of(signer.whole)
        } else {
            // SHA-256 is the default and is then left out.
            Hash::Sha256.of(signer.whole)
        };
        Some(first.take(der::OCTET_STRING)?.body == named)
    };
    // The older attribute counts only when there is no V2 at all.
    let found = match signed.attribute(SIGNING_CERTIFICATE_V2) {
        Some(value) => first(value, true),
        None => signed
            .attribute(SIGNING_CERTIFICATE)
            .and_then(|value| first(value, false)),
    };
    found.unwrap_or(false)
}

/// The request for a time stamp of `hash`.
pub(crate) fn timestamp_request(hash: &[u8; 32]) -> Vec<u8> {
    let algorithm = der::write(
        der::SEQUENCE,
        &[&der::write(der::OID, &[SHA256]), &[0x05, 0x00]],
    );
    let imprint = der::write(
        der::SEQUENCE,
        &[&algorithm, &der::write(der::OCTET_STRING, &[hash])],
    );
    der::write(
        der::SEQUENCE,
        &[
            &der::write(der::INTEGER, &[&[1]]),
            &imprint,
            &der::write(der::BOOLEAN, &[&[0xFF]]),
        ],
    )
}

/// The token inside the answer of a time stamp authority.
pub(crate) fn timestamp_answer(bytes: &[u8]) -> Option<&[u8]> {
    let mut answer = der::only(bytes, der::SEQUENCE)?;
    // 0 is granted, 1 is granted with changes.
    if answer.open(der::SEQUENCE)?.small()? > 1 {
        return None;
    }
    let token = answer.take(der::SEQUENCE)?.whole;
    answer.end()?;
    Some(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed token from OpenSSL (`ess_cert_id_alg = sha1`), for the SHA-256
    /// of `tegas fixed token`. It has `signingCertificate` and no V2.
    #[test]
    fn a_token_may_name_its_certificate_the_older_way() {
        let token = include_bytes!("../tests/data/ess-sha1-token.der");
        let root = include_bytes!("../tests/data/ess-sha1-root.der").to_vec();
        let hash: [u8; 32] = Sha256::digest(b"tegas fixed token").into();
        let (_, confirmed) = check_timestamp(token, &hash, std::slice::from_ref(&root)).unwrap();
        assert!(confirmed);
        // The attribute names the certificate of the signer and no other.
        let signed = Signed::parse(token).unwrap();
        assert!(signed.attribute(SIGNING_CERTIFICATE_V2).is_none());
        assert!(names_certificate(&signed, signed.signer().unwrap()));
        let other = Certificate::parse(&root).unwrap();
        assert!(!names_certificate(&signed, &other));
    }

    /// Detached signatures of OpenSSL, one for each pair of curve and hash
    /// that the other rules could mix up (SEAL section 12.3).
    #[test]
    fn a_pair_that_is_not_listed_is_not_confirmed_and_not_broken() {
        let file = |name: &str| {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/pair-");
            std::fs::read(format!("{folder}{name}")).unwrap()
        };
        let content = file("content.txt");
        let roots = [file("root.der")];
        let check = |cms: &[u8]| {
            let signed = Signed::parse(cms).unwrap();
            signed.check_detached(&content, &roots, 0)
        };
        for name in ["p256-sha384.der", "p384-sha256.der"] {
            assert_eq!(check(&file(name)), Trust::NotConfirmed, "{name}");
        }
        let listed = file("p384-sha384.der");
        assert_eq!(check(&listed), Trust::Confirmed);
        let signed = Signed::parse(&listed).unwrap();
        let signer = signed.signer().unwrap();
        assert_eq!(signer.subject(), "Tegas test, p384 signer");
        // The signature is the last thing in the file.
        let mut changed = listed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(check(&changed), Trust::Broken);
    }

    fn file(name: &str) -> Vec<u8> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
        std::fs::read(format!("{folder}{name}")).unwrap()
    }

    /// Certificates that their CA signed with RSASSA-PSS (SEAL section 12.3).
    #[test]
    fn a_certificate_signed_with_rsassa_pss_is_read_and_is_no_link() {
        let (content, root) = (file("pair-content.txt"), file("pss-root.der"));
        let roots = [root.clone()];
        // The signature of a root is not checked, so PSS is as good there.
        assert!(Certificate::is_usable(&root));
        let cms = file("pss-leaf-signed.der");
        let signed = Signed::parse(&cms).unwrap();
        assert_eq!(signed.signer().unwrap().subject(), "Tegas test e-meterai");
        assert_eq!(
            signed.check_detached(&content, &roots, 1_800_000_000),
            Trust::NotConfirmed
        );
        assert_eq!(
            signed.check_detached(b"other", &roots, 1_800_000_000),
            Trust::Broken
        );
        let cms = file("pss-root-leaf-signed.der");
        let signed = Signed::parse(&cms).unwrap();
        assert_eq!(
            signed.check_detached(&content, &roots, 1_800_000_000),
            Trust::Confirmed
        );
        let hash: [u8; 32] = Sha256::digest(b"tegas fixed token").into();
        let token = file("pss-token.der");
        assert!(!check_timestamp(&token, &hash, &roots).unwrap().1);
    }

    /// Two roots with one name and key, the first of them expired.
    #[test]
    fn a_root_that_is_not_valid_then_is_skipped() {
        let content = file("pair-content.txt");
        let (old, new) = (file("renewed-old-root.der"), file("renewed-new-root.der"));
        let cms = file("renewed-signed.der");
        let signed = Signed::parse(&cms).unwrap();
        for roots in [[old.clone(), new.clone()], [new.clone(), old.clone()]] {
            assert_eq!(
                signed.check_detached(&content, &roots, 1_800_000_000),
                Trust::Confirmed
            );
        }
        assert_eq!(
            signed.check_detached(&content, &[old], 1_800_000_000),
            Trust::NotConfirmed
        );
    }

    /// Both curves take uncompressed points only.
    #[test]
    fn a_compressed_p384_point_is_refused() {
        let key = |point: &[u8]| {
            let ec = der::write(der::OID, &[EC]);
            let curve = der::write(der::OID, &[P384]);
            let info = der::write(
                der::SEQUENCE,
                &[
                    &der::write(der::SEQUENCE, &[&ec, &curve]),
                    &der::write(der::BIT_STRING, &[&[0], point]),
                ],
            );
            public_key(der::only(&info, der::SEQUENCE).unwrap())
        };
        // The base point of the curve (FIPS 186-4, D.1.2.4).
        let hex = concat!(
            "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a38",
            "5502f25dbf55296c3a545e3872760ab7",
            "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c0",
            "0a60b1ce1d7e819d7a431d7c90ea0e5f"
        );
        let both: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        assert!(key(&[&[4], &both[..]].concat()).is_some());
        // The `y` of the base point is odd.
        assert!(key(&[&[3], &both[..48]].concat()).is_none());
    }

    /// A recorded answer of freetsa.org from 2026-12-25, for the SHA-256 of
    /// `tegas fixed token`. Its signer has a P-384 key and signs with SHA-512.
    /// The root is the one that the authority publishes.
    #[test]
    fn a_real_stamp_with_a_p384_signer() {
        let answer = include_bytes!("../tests/data/freetsa-answer.der");
        let root = include_bytes!("../tests/data/freetsa-root.der").to_vec();
        let hash: [u8; 32] = Sha256::digest(b"tegas fixed token").into();
        let token = timestamp_answer(answer).unwrap();
        let roots = std::slice::from_ref(&root);
        assert!(check_timestamp(token, &hash, roots).unwrap().1);
        assert!(!check_timestamp(token, &hash, &[]).unwrap().1);
        // The signature is the last thing in the token.
        let mut changed = token.to_vec();
        *changed.last_mut().unwrap() ^= 1;
        assert!(check_timestamp(&changed, &hash, roots).is_err());
    }
}
