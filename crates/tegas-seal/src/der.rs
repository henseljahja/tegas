//! A small strict DER reader. It only knows what certificates, CMS signatures
//! and time stamps need. Everything else is `None`.

pub const BOOLEAN: u8 = 0x01;
pub const INTEGER: u8 = 0x02;
pub const BIT_STRING: u8 = 0x03;
pub const OCTET_STRING: u8 = 0x04;
pub const OID: u8 = 0x06;
pub const UTC_TIME: u8 = 0x17;
pub const GENERALIZED_TIME: u8 = 0x18;
pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;

/// One value: its tag, its content, and all its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub tag: u8,
    pub body: &'a [u8],
    pub whole: &'a [u8],
}

/// Reads values one after the other.
#[derive(Clone, Copy, Debug)]
pub struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    pub fn new(bytes: &'a [u8]) -> Der<'a> {
        Der(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    /// The next value. Long tags and lengths that are not the shortest are refused.
    pub fn next(&mut self) -> Option<Item<'a>> {
        let all = self.0;
        let (&tag, rest) = all.split_first()?;
        let (&first, mut rest) = rest.split_first()?;
        if tag & 0x1F == 0x1F {
            return None;
        }
        let len = if first < 0x80 {
            usize::from(first)
        } else {
            let count = usize::from(first & 0x7F);
            if !(1..=4).contains(&count) || rest.len() < count {
                return None;
            }
            let (digits, after) = rest.split_at(count);
            rest = after;
            let len = digits.iter().fold(0usize, |n, d| n << 8 | usize::from(*d));
            if digits[0] == 0 || len < 0x80 {
                return None;
            }
            len
        };
        if rest.len() < len {
            return None;
        }
        let (body, after) = rest.split_at(len);
        self.0 = after;
        Some(Item {
            tag,
            body,
            whole: &all[..all.len() - after.len()],
        })
    }

    /// The next value, if it has this tag.
    pub fn take(&mut self, tag: u8) -> Option<Item<'a>> {
        let mut copy = *self;
        let item = copy.next().filter(|i| i.tag == tag)?;
        *self = copy;
        Some(item)
    }

    /// Opens the next value, if it has this tag.
    pub fn open(&mut self, tag: u8) -> Option<Der<'a>> {
        self.take(tag).map(|i| Der(i.body))
    }

    pub fn oid(&mut self) -> Option<&'a [u8]> {
        self.take(OID).map(|i| i.body)
    }

    /// A positive whole number, without the zero byte at its start.
    pub fn unsigned(&mut self) -> Option<&'a [u8]> {
        let body = self.take(INTEGER)?.body;
        match body {
            [0, rest @ ..] if rest.first().is_some_and(|b| *b >= 0x80) => Some(rest),
            [0] => Some(body),
            [first, ..] if *first != 0 && *first < 0x80 => Some(body),
            _ => None,
        }
    }

    pub fn small(&mut self) -> Option<u32> {
        let bytes = self.unsigned()?;
        (bytes.len() <= 3).then(|| bytes.iter().fold(0, |n, b| n << 8 | u32::from(*b)))
    }

    /// A bit string of whole bytes.
    pub fn bits(&mut self) -> Option<&'a [u8]> {
        match self.take(BIT_STRING)?.body {
            [0, rest @ ..] => Some(rest),
            _ => None,
        }
    }

    pub fn end(self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
}

/// Reads exactly one value of this tag and opens it.
pub fn only(bytes: &[u8], tag: u8) -> Option<Der<'_>> {
    let mut der = Der::new(bytes);
    let inner = der.open(tag)?;
    der.end()?;
    Some(inner)
}

/// Writes one value.
pub fn write(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    let mut out = vec![tag];
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = (len as u32).to_be_bytes();
        let zeros = bytes.iter().take_while(|b| **b == 0).count();
        out.push(0x80 | (4 - zeros) as u8);
        out.extend_from_slice(&bytes[zeros..]);
    }
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// A UTCTime or GeneralizedTime with seconds and `Z`, in Unix seconds.
pub fn time(item: Item) -> Option<i64> {
    let text = std::str::from_utf8(item.body).ok()?.strip_suffix('Z')?;
    // A GeneralizedTime may have a fraction. It is cut off.
    let digits = match text.split_once('.') {
        Some((whole, part))
            if item.tag == GENERALIZED_TIME
                && !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit()) =>
        {
            whole
        }
        Some(_) => return None,
        None => text,
    };
    let year_len = match item.tag {
        UTC_TIME => 2,
        GENERALIZED_TIME => 4,
        _ => return None,
    };
    if digits.len() != year_len + 10 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = |from: usize, len: usize| digits.get(from..from + len)?.parse::<i64>().ok();
    let year = match number(0, year_len)? {
        y if year_len == 4 => y,
        y if y < 50 => 2000 + y,
        y => 1900 + y,
    };
    let at = |i: usize| number(year_len + 2 * i, 2);
    // Certificates may start before 1970. Such a start is as good as 1970.
    if year < 1970 {
        return Some(0);
    }
    crate::time::from_parts(year, at(0)?, at(1)?, at(2)?, at(3)?, at(4)?)
}

/// The bytes of an object identifier.
macro_rules! oid {
    ($($b:literal)+) => { &[$($b),+] };
}
pub(crate) use oid;
