//! The input of a structured target: the files of a zip, not the zip. The
//! target builds the zip around them, so that a change reaches the content and
//! does not stop at a checksum.
//!
//! The parts are divided by [`CUT`]. Each is a name, a new line and the content.

const CUT: &[u8] = b"\0@@\0";
const MAX: usize = 64;

pub type Entry = (String, Vec<u8>);

pub fn split(data: &[u8]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut rest = Some(data);
    while let Some(data) = rest.filter(|_| out.len() < MAX) {
        let end = data.windows(CUT.len()).position(|w| w == CUT);
        let part = &data[..end.unwrap_or(data.len())];
        rest = end.map(|end| &data[end + CUT.len()..]);
        let line = part.iter().position(|&b| b == b'\n');
        let name = &part[..line.unwrap_or(part.len())];
        let content = line.map_or(&[][..], |line| &part[line + 1..]);
        out.push((String::from_utf8_lossy(name).into_owned(), content.to_vec()));
    }
    out
}

pub fn join<'a>(entries: impl IntoIterator<Item = (&'a String, &'a Vec<u8>)>) -> Vec<u8> {
    let parts: Vec<Vec<u8>> = entries
        .into_iter()
        .map(|(name, content)| [name.as_bytes(), b"\n", content].concat())
        .collect();
    parts.join(CUT)
}
