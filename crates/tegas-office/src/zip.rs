//! A small ZIP reader and writer with limits. It never touches the file
//! system: names are only used to look parts up.

use std::collections::{BTreeMap, HashSet};

use crate::OfficeError;

/// The largest file that is read.
pub const MAX_FILE: usize = 50 * 1024 * 1024;
/// The most parts in one file.
pub const MAX_ENTRIES: usize = 2000;
/// The largest part after unpacking.
pub const MAX_PART: usize = 32 * 1024 * 1024;
/// The largest total after unpacking.
pub const MAX_TOTAL: usize = 128 * 1024 * 1024;

/// The unpacked parts, by name.
#[derive(Debug, Default)]
pub struct Package {
    pub parts: BTreeMap<String, Vec<u8>>,
}

impl Package {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.parts.get(name).map(Vec::as_slice)
    }
}

fn bad<T>(why: &str) -> Result<T, OfficeError> {
    Err(OfficeError::new(format!(
        "The file cannot be read: {why}. Save it again from Word or Excel"
    )))
}

fn u16_at(b: &[u8], at: usize) -> Result<usize, OfficeError> {
    match b.get(at..).and_then(|r| r.first_chunk::<2>()) {
        Some(c) => Ok(usize::from(u16::from_le_bytes(*c))),
        None => bad("the zip is cut off"),
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<usize, OfficeError> {
    match b.get(at..).and_then(|r| r.first_chunk::<4>()) {
        Some(c) => Ok(u32::from_le_bytes(*c) as usize),
        None => bad("the zip is cut off"),
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, slot) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    !data.iter().fold(u32::MAX, |c, &b| {
        table[usize::from((c as u8) ^ b)] ^ (c >> 8)
    })
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 260
        && !name.starts_with('/')
        && !name.contains(['\\', ':'])
        && !name.chars().any(char::is_control)
        && name
            .strip_suffix('/')
            .unwrap_or(name)
            .split('/')
            .all(|s| !matches!(s, "" | "." | ".."))
}

/// Unpacks a file. Every limit is checked before memory is used for it.
pub fn open(bytes: &[u8]) -> Result<Package, OfficeError> {
    if bytes.len() > MAX_FILE {
        return bad("it is larger than 50 MB");
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return bad("it is an old or password-protected Office file");
    }
    // The end record is in the last 22 to 65557 bytes.
    let end = (0..=bytes.len().saturating_sub(22))
        .rev()
        .take(65536)
        .find(|&i| bytes.get(i..i + 4) == Some(b"PK\x05\x06"));
    let Some(end) = end else {
        return bad("it is not a zip file");
    };
    let count = u16_at(bytes, end + 10)?;
    let size = u32_at(bytes, end + 12)?;
    let start = u32_at(bytes, end + 16)?;
    if count > MAX_ENTRIES {
        return bad("it has too many parts");
    }
    if u16_at(bytes, end + 4)? != 0 || start.checked_add(size) != Some(end) {
        return bad("the zip directory does not fit");
    }
    let mut at = start;
    let mut total = 0usize;
    let mut names = HashSet::new();
    let mut ranges = Vec::new();
    let mut package = Package::default();
    for _ in 0..count {
        if bytes.get(at..at + 4) != Some(b"PK\x01\x02") {
            return bad("the zip directory is damaged");
        }
        let flags = u16_at(bytes, at + 8)?;
        let method = u16_at(bytes, at + 10)?;
        let crc = u32_at(bytes, at + 16)?;
        let packed = u32_at(bytes, at + 20)?;
        let unpacked = u32_at(bytes, at + 24)?;
        let name_len = u16_at(bytes, at + 28)?;
        let extra = u16_at(bytes, at + 30)? + u16_at(bytes, at + 32)?;
        let local = u32_at(bytes, at + 42)?;
        let Some(raw) = bytes.get(at + 46..at + 46 + name_len) else {
            return bad("the zip is cut off");
        };
        let Ok(name) = std::str::from_utf8(raw) else {
            return bad("a part name is not UTF-8");
        };
        at += 46 + name_len + extra;
        if !safe_name(name) {
            return bad("a part has an unsafe name");
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return bad("two parts have the same name");
        }
        if flags & 1 != 0 {
            return bad("a part is encrypted");
        }
        if unpacked > MAX_PART {
            return bad("a part is too large");
        }
        total = total.saturating_add(unpacked);
        if total > MAX_TOTAL {
            return bad("it is too large when unpacked");
        }
        if unpacked > 1024 * 1024 && unpacked / 200 > packed {
            return bad("a part is packed far more than a real document (zip bomb)");
        }
        if bytes.get(local..local + 4) != Some(b"PK\x03\x04") {
            return bad("a part is not where the directory says");
        }
        let data_at = local + 30 + u16_at(bytes, local + 26)? + u16_at(bytes, local + 28)?;
        if bytes.get(local + 30..local + 30 + name_len) != Some(raw) {
            return bad("a part has two different names");
        }
        let Some(data) = bytes.get(data_at..data_at.saturating_add(packed)) else {
            return bad("the zip is cut off");
        };
        ranges.push((local, data_at + packed));
        let data = match method {
            0 => data.to_vec(),
            8 => match miniz_oxide::inflate::decompress_to_vec_with_limit(data, unpacked) {
                Ok(out) => out,
                Err(_) => return bad("a part cannot be unpacked"),
            },
            _ => return bad("a part uses an unknown packing method"),
        };
        if data.len() != unpacked || crc32(&data) as usize != crc {
            return bad("a part is damaged");
        }
        if !name.ends_with('/') {
            package.parts.insert(name.to_string(), data);
        }
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|w| w[0].1 > w[1].0) {
        return bad("parts overlap (zip bomb)");
    }
    Ok(package)
}

/// Writes a zip with a fixed time, so equal input gives equal bytes.
pub fn write(parts: &[(String, Vec<u8>)]) -> Result<Vec<u8>, OfficeError> {
    let too_big = || OfficeError::new("The result is too large. Make the document smaller");
    let small = |n: usize| u32::try_from(n).map_err(|_| too_big());
    let count = u16::try_from(parts.len()).map_err(|_| too_big())?;
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in parts {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let offset = small(out.len())?;
        // Version, flags (UTF-8), method, time, date 1980-01-01, CRC, sizes.
        let mut head = Vec::new();
        for n in [20u16, 0x0800, 8, 0, 0x21] {
            head.extend(n.to_le_bytes());
        }
        for n in [crc32(data), small(packed.len())?, small(data.len())?] {
            head.extend(n.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(&packed);
        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes());
        directory.extend(&head);
        directory.extend([0u8; 12]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let start = small(out.len())?;
    let size = small(directory.len())?;
    out.extend(directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    Ok(out)
}
