//! Hashes, base64, framing and checks of simple texts.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use sha2::{Digest, Sha256};
use tegas_core::value::is_forbidden;
use unicode_normalization::is_nfc;

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The SHA-256 as 64 lower-case hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&sha256(bytes))
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn b64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn from_b64(s: &str) -> Option<Vec<u8>> {
    STANDARD.decode(s).ok()
}

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn from_b64url(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s).ok()
}

/// `frame(label, a, b, ...)` of SEAL section 4.4.
pub fn frame(label: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in std::iter::once(&label.as_bytes()).chain(parts) {
        out.extend_from_slice(&(part.len() as u64).to_be_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// Safe text of at most `max` characters. `lines` allows line feeds inside.
pub fn is_safe_text(s: &str, max: usize, lines: bool) -> bool {
    let end = |c: Option<char>| c.is_some_and(|c| c != ' ' && c != '\n');
    end(s.chars().next())
        && end(s.chars().next_back())
        && s.chars().count() <= max
        && s.chars().all(|c| (lines && c == '\n') || !is_forbidden(c))
        && is_nfc(s)
}

/// 1 to `max` characters from U+0021 to U+007E.
pub fn is_token_text(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.len()) && s.bytes().all(|b| (0x21..=0x7E).contains(&b))
}

/// An `https://` address with a host in lower case.
fn is_https(s: &str, max: usize) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    s.len() <= max
        && is_token_text(s, max)
        && !s.contains(['#', '@', '\\', '"', '<', '>'])
        && host.split('.').all(is_label)
        && port.is_none_or(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

/// An issuer address, as `provider` in SEAL section 3.
pub fn is_issuer(s: &str) -> bool {
    is_https(s, 200) && !s.contains('?')
}

/// An address of a page or an endpoint.
pub fn is_web_address(s: &str) -> bool {
    is_https(s, 2000)
}

fn is_label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The host of an email: at least two labels, the last not only digits.
pub fn is_mail_domain(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(is_label)
        && s.rsplit('.')
            .next()
            .is_some_and(|l| !l.bytes().all(|b| b.is_ascii_digit()))
}

/// Emails are compared without looking at the case of ASCII letters.
pub fn same_email(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The part behind the `@`, in lower case.
pub fn email_domain(email: &str) -> String {
    email
        .rsplit_once('@')
        .map_or(String::new(), |p| p.1.to_ascii_lowercase())
}

/// Percent-encodes everything but the unreserved characters of RFC 3986.
pub fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
