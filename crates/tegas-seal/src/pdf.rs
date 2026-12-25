//! The marker of a final PDF, and PDF signatures that were added behind it
//! (SEAL sections 11 and 12.3). This does not read the PDF itself.

use crate::cms::{Certificate, Signed, Trust};
use crate::error::{fail, Code, Result};
use crate::statement::engine_parts;

pub const MAX_FINAL: usize = 209_715_200;
pub const MAX_PDF_SIGNATURES: usize = 50;

/// What a root certificate is trusted for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootUse {
    Timestamp,
    EMeterai,
    /// Certified (PSrE) signatures.
    Certified,
}

/// Root certificates in DER, supplied by the person who verifies.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub(crate) timestamp: Vec<Vec<u8>>,
    pub(crate) e_meterai: Vec<Vec<u8>>,
    pub(crate) certified: Vec<Vec<u8>>,
}

impl Roots {
    pub(crate) const NONE: Roots = Roots {
        timestamp: Vec::new(),
        e_meterai: Vec::new(),
        certified: Vec::new(),
    };

    /// Adds a certificate from the file `name`. One that cannot be used is an
    /// error, so that nobody believes it was looked at.
    pub fn add(&mut self, usage: RootUse, name: &str, der: &[u8]) -> Result<()> {
        if !Certificate::is_usable(der) {
            let why = if der.starts_with(b"-----BEGIN") {
                "It is PEM text. Convert it to DER first"
            } else {
                "It must be one X.509 version 3 certificate in DER, with an RSA key of 2048 to 4096 bits or a P-256 or P-384 key"
            };
            return fail(
                Code::S6011,
                format!("The root certificate cannot be used. {why}"),
            )
            .map_err(|p| p.at(name));
        }
        let list = match usage {
            RootUse::Timestamp => &mut self.timestamp,
            RootUse::EMeterai => &mut self.e_meterai,
            RootUse::Certified => &mut self.certified,
        };
        list.push(der.to_vec());
        Ok(())
    }
}

/// The line between the sealed PDF and the added part.
pub(crate) fn marker(engine: &str, attach: bool) -> String {
    format!(
        "\n%tegas-final 1-preview engine={engine} attach={}\n",
        if attach { "yes" } else { "no" }
    )
}

/// Reads the marker at the start of what follows the sealed PDF: the engine
/// version, whether the sealed file is attached, and the length of the marker.
pub(crate) fn read_marker(added: &[u8]) -> Option<(String, bool, usize)> {
    let end = 1 + added.iter().take(120).skip(1).position(|b| *b == b'\n')?;
    let line = std::str::from_utf8(added.get(1..end)?).ok()?;
    let (engine, attach) = line
        .strip_prefix("%tegas-final 1-preview engine=")?
        .split_once(" attach=")?;
    engine_parts(engine)?;
    let attach = attach == "yes";
    let same = added.starts_with(marker(engine, attach).as_bytes());
    same.then(|| (engine.to_string(), attach, end + 1))
}

/// What a PDF signature claims to be. This is a guess from the names in its
/// certificates and gives no trust.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfSignatureKind {
    EMeterai,
    /// From an Indonesian certified provider (PSrE).
    Certified,
    Other,
}

impl PdfSignatureKind {
    pub fn name(self) -> &'static str {
        match self {
            PdfSignatureKind::EMeterai => "e-meterai",
            PdfSignatureKind::Certified => "certified",
            PdfSignatureKind::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfSignature {
    pub kind: PdfSignatureKind,
    pub trust: Trust,
    /// The names in the certificate of the signer.
    pub subject: Option<String>,
    pub issuer: Option<String>,
    /// The time that the signer wrote. It is a claim.
    pub time: Option<i64>,
    pub covers_whole_file: bool,
}

const UNREADABLE: PdfSignature = PdfSignature {
    kind: PdfSignatureKind::Other,
    trust: Trust::NotConfirmed,
    subject: None,
    issuer: None,
    time: None,
    covers_whole_file: false,
};

fn space(bytes: &[u8], mut at: usize) -> usize {
    while bytes
        .get(at)
        .is_some_and(|b| matches!(b, 0 | b'\t' | b'\n' | 0x0C | b'\r' | b' '))
    {
        at += 1;
    }
    at
}

/// `[0 B C D]` behind `/ByteRange`.
fn byte_range(bytes: &[u8], at: usize) -> Option<[usize; 4]> {
    let mut at = space(bytes, at);
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    at += 1;
    let mut out = [0; 4];
    for number in &mut out {
        at = space(bytes, at);
        let len = bytes[at..]
            .iter()
            .take(12)
            .take_while(|b| b.is_ascii_digit())
            .count();
        *number = std::str::from_utf8(&bytes[at..at + len])
            .ok()?
            .parse()
            .ok()?;
        at += len;
    }
    (bytes.get(space(bytes, at)) == Some(&b']')).then_some(out)
}

/// The DER value in `<hex>`, without the zero bytes that fill it up.
fn contents(gap: &[u8]) -> Option<Vec<u8>> {
    let hex = gap.strip_prefix(b"<")?.strip_suffix(b">")?;
    let digit = |b: u8| char::from(b).to_digit(16);
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.chunks(2) {
        let [a, b] = pair else { return None };
        bytes.push((digit(*a)? * 16 + digit(*b)?) as u8);
    }
    let len = crate::der::Der::new(&bytes).next()?.whole.len();
    if bytes[len..].iter().any(|b| *b != 0) {
        return None;
    }
    bytes.truncate(len);
    Some(bytes)
}

fn read_signature(
    file: &[u8],
    from: usize,
    at: usize,
    roots: &Roots,
    now: i64,
) -> Option<PdfSignature> {
    let [start, b, c, d] = byte_range(file, at)?;
    let end = c.checked_add(d)?;
    if start != 0 || b < from || c <= b || end > file.len() {
        return None;
    }
    let cms = contents(&file[b..c])?;
    let signed = Signed::parse(&cms)?;
    let signer = signed.signer();
    let subject = signer.map(|s| s.subject());
    let issuer = signer.map(|s| s.issuer());
    let own = format!(
        "{} {}",
        subject.as_deref().unwrap_or(""),
        issuer.as_deref().unwrap_or("")
    )
    .to_lowercase();
    let all = signed.all_names();
    let holds = |text: &str, words: &[&str]| words.iter().any(|w| text.contains(w));
    let (kind, roots): (_, &[Vec<u8>]) = if holds(&own, &["meterai", "peruri"]) {
        (PdfSignatureKind::EMeterai, &roots.e_meterai)
    } else if holds(&all, &["psre", "root ca indonesia", "kominfo", "komdigi"]) {
        (PdfSignatureKind::Certified, &roots.certified)
    } else {
        (PdfSignatureKind::Other, &[])
    };
    let covered = [&file[..b], &file[c..end]].concat();
    Some(PdfSignature {
        kind,
        trust: signed.check_detached(&covered, roots, now),
        subject,
        issuer,
        time: signed.signing_time(),
        covers_whole_file: end == file.len(),
    })
}

/// The number of bytes that spell `/ByteRange` at the start of `bytes`. In a
/// PDF name every character may also be written as `#` and two hex digits.
fn byte_range_name(bytes: &[u8]) -> Option<usize> {
    let mut rest = bytes.strip_prefix(b"/")?;
    for want in b"ByteRange" {
        let digit = |i: usize| char::from(*rest.get(i)?).to_digit(16);
        let (have, len) = match rest.first()? {
            b'#' => ((digit(1)? * 16 + digit(2)?) as u8, 3),
            b => (*b, 1),
        };
        if have != *want {
            return None;
        }
        rest = &rest[len..];
    }
    Some(bytes.len() - rest.len())
}

/// Finds the PDF signatures in `file[from..]`. At most one more than the
/// limit is looked at. `attached` is the sealed file, if it may be in there:
/// what it holds is not a signature on this PDF, so it is skipped once.
pub(crate) fn find_signatures(
    file: &[u8],
    from: usize,
    mut attached: Option<&[u8]>,
    roots: &Roots,
    now: i64,
) -> Vec<PdfSignature> {
    let mut out = Vec::new();
    let mut at = from;
    while at < file.len() && out.len() <= MAX_PDF_SIGNATURES {
        let rest = &file[at..];
        if let Some(sealed) = attached.filter(|s| !s.is_empty() && rest.starts_with(s)) {
            at += sealed.len();
            attached = None;
        } else if let Some(len) = byte_range_name(rest) {
            at += len;
            out.push(read_signature(file, from, at, roots, now).unwrap_or(UNREADABLE));
        } else {
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers() {
        for attach in [false, true] {
            let mut text = marker("0.1.0", attach).into_bytes();
            let len = text.len();
            text.extend_from_slice(b"rest\n");
            assert_eq!(read_marker(&text), Some(("0.1.0".into(), attach, len)));
        }
        for bad in [
            "",
            "\n",
            "\n%tegas-final 1-preview engine=0.1 attach=no\n",
            "\n%tegas-final 1-preview engine=0.1.0 attach=maybe\n",
            "x%tegas-final 1-preview engine=0.1.0 attach=no\n",
            "\n%tegas-final 1-preview engine=0.1.0 attach=no",
        ] {
            assert_eq!(read_marker(bad.as_bytes()), None, "{bad:?}");
        }
    }

    #[test]
    fn odd_byte_ranges() {
        for bad in [
            "/ByteRange",
            "/ByteRange [",
            "/ByteRange [0 1 2",
            "/ByteRange [0 1 2 3",
            "/ByteRange [0 1 2 99999999999999]",
            "/ByteRange [0 0 0 0]",
            "/ByteRange [0 20 1 2]",
        ] {
            let found = find_signatures(bad.as_bytes(), 0, None, &Roots::default(), 0);
            assert_eq!(found, [UNREADABLE], "{bad}");
        }
    }
}
