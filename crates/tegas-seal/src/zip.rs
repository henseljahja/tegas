//! The closed zip shape of `spec/SEAL.md` section 2.1: stored files, fixed
//! headers, nothing between them.

use crate::error::{fail, Code, Result};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const VERSION: u16 = 20;
/// 1980-01-01.
const DATE: u16 = 33;
const LOCAL_LEN: usize = 30;
const CENTRAL_LEN: usize = 46;
const END_LEN: usize = 22;

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, &b| {
        CRC_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// The fields that both headers hold: version needed to extra length.
fn shared(out: &mut Vec<u8>, name: &str, bytes: &[u8]) {
    let size = bytes.len() as u32;
    for v in [VERSION, 0, 0, 0, DATE] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [crc32(bytes), size, size] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [name.len() as u16, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Writes the files in the order given. The caller checks names and limits.
pub fn write<'a>(files: impl Iterator<Item = (&'a str, &'a [u8])>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    let mut count = 0u16;
    for (name, bytes) in files {
        let offset = out.len() as u32;
        out.extend_from_slice(&LOCAL.to_le_bytes());
        shared(&mut out, name, bytes);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(bytes);

        directory.extend_from_slice(&CENTRAL.to_le_bytes());
        directory.extend_from_slice(&VERSION.to_le_bytes());
        shared(&mut directory, name, bytes);
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name.as_bytes());
        count += 1;
    }
    let start = out.len() as u32;
    out.extend_from_slice(&directory);
    out.extend_from_slice(&END.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Reads the files in their order. `max_files` limits how many there are.
/// Names are not checked here, except that they are ASCII.
pub fn read(bytes: &[u8], max_files: usize) -> Result<Vec<(&str, &[u8])>> {
    let cut = || {
        fail(
            Code::S1002,
            "This is not a complete sealed file. Ask for a new copy",
        )
    };
    let header = |what: &str| {
        fail(
            Code::S1003,
            format!("A header of the zip file is not allowed ({what}). Zip programs change a sealed file. Use the file as it was sent"),
        )
    };
    let extra = || {
        fail(
            Code::S1004,
            "The file holds bytes that belong to none of its files",
        )
    };
    let Some(end) = bytes.len().checked_sub(END_LEN) else {
        return cut();
    };
    if u32_at(bytes, 0) != Some(LOCAL) || u32_at(bytes, end) != Some(END) {
        return cut();
    }
    let short = |at| u16_at(bytes, at).unwrap_or(u16::MAX);
    let long = |at| u32_at(bytes, at).unwrap_or(u32::MAX) as usize;
    if short(end + 4) != 0 || short(end + 6) != 0 || short(end + 20) != 0 {
        return header("end record");
    }
    let count = usize::from(short(end + 10));
    if usize::from(short(end + 8)) != count {
        return header("number of files");
    }
    if count > max_files {
        return fail(
            Code::S1001,
            format!("There are more than {max_files} files"),
        );
    }
    let directory = long(end + 16);
    if directory.checked_add(long(end + 12)) != Some(end) {
        return if directory < end { extra() } else { cut() };
    }

    let mut files = Vec::with_capacity(count);
    let mut at = directory;
    let mut next = 0usize;
    for _ in 0..count {
        if u32_at(bytes, at) != Some(CENTRAL) || at + CENTRAL_LEN > end {
            return cut();
        }
        let name_len = usize::from(short(at + 28));
        let Some(name) = bytes[..end].get(at + CENTRAL_LEN..at + CENTRAL_LEN + name_len) else {
            return cut();
        };
        if short(at + 4) != VERSION {
            return header("version");
        }
        // What stands in both headers.
        let common = &bytes[at + 6..at + 32];
        let fixed: [u16; 5] = [VERSION, 0, 0, 0, DATE];
        for (i, want) in fixed.iter().enumerate() {
            if u16_at(common, i * 2) != Some(*want) {
                return header(["version", "flags", "method", "time", "date"][i]);
            }
        }
        let size = long(at + 24);
        if long(at + 20) != size {
            return header("size");
        }
        if short(at + 30) != 0 {
            return header("extra field");
        }
        if bytes[at + 32..at + 42] != [0; 10] {
            return header("comment, disk or attributes");
        }
        let offset = long(at + 42);
        if offset != next {
            return if offset > next && offset < directory {
                extra()
            } else {
                header("offset")
            };
        }
        let start = offset + LOCAL_LEN + name_len;
        let Some(stop) = start.checked_add(size).filter(|s| *s <= directory) else {
            return cut();
        };
        if u32_at(bytes, offset) != Some(LOCAL) {
            return cut();
        }
        if bytes[offset + 4..offset + LOCAL_LEN] != *common
            || bytes[offset + LOCAL_LEN..start] != *name
        {
            return header("the two headers of one file differ");
        }
        let content = &bytes[start..stop];
        let Some(name) = std::str::from_utf8(name).ok().filter(|n| n.is_ascii()) else {
            return fail(Code::S1005, "A file name is not plain ASCII");
        };
        if crc32(content) != u32_at(bytes, at + 16).unwrap_or(0) {
            return fail(
                Code::S1008,
                "The checksum is wrong. The file was damaged. Ask for a new copy",
            )
            .map_err(|p: crate::Problem| p.at(name));
        }
        files.push((name, content));
        next = stop;
        at += CENTRAL_LEN + name_len;
    }
    if at != end || next != directory {
        return extra();
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_checksum() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_and_every_changed_byte() {
        let files = [("a", &b"one"[..]), ("b/c", b""), ("d", b"three")];
        let zip = write(files.into_iter());
        assert_eq!(read(&zip, 9).unwrap(), files);
        assert_eq!(read(&zip, 2).unwrap_err().code, Code::S1001);
        for i in 0..zip.len() {
            assert!(read(&zip[..i], 9).is_err(), "cut at {i}");
            let mut bad = zip.clone();
            bad[i] ^= 1;
            // Only the name can change without an error here, if it changes twice.
            assert!(read(&bad, 9).is_err(), "changed at {i}");
        }
        let mut longer = zip.clone();
        longer.push(0);
        assert!(read(&longer, 9).is_err());
    }
}
