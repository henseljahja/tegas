//! The opt-in copy of the source, as a custom XML part. The bytes are kept in
//! base64 so that XML cannot change them.

use sha2::{Digest, Sha256};

use crate::xml::{self, esc, HEAD};
use crate::zip::Package;

const NAMESPACE: &str = "urn:tegas:source:1";
pub(crate) const ITEM: &str = "customXml/item1.xml";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut n = 0u32;
        for i in 0..3 {
            n = (n << 8) | u32::from(chunk.get(i).copied().unwrap_or(0));
        }
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut n, mut bits) = (0u32, 0);
    let clean = text.trim_end_matches(|c: char| c == '=' || c.is_ascii_whitespace());
    for c in clean.bytes().filter(|b| !b.is_ascii_whitespace()) {
        let v = ALPHABET.iter().position(|&a| a == c)?;
        n = ((n << 6) | v as u32) & 0xFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

/// The source and the SHA-256 of each attached image.
#[derive(Default)]
pub(crate) struct Embedded {
    pub source: Vec<u8>,
    pub images: Vec<(String, String)>,
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The parts to add.
pub(crate) fn parts(source: &[u8], images: &[(String, String)]) -> Vec<(String, Vec<u8>)> {
    let images: String = images
        .iter()
        .map(|(path, sha)| format!("<image path=\"{}\" sha256=\"{}\"/>", esc(path), esc(sha)))
        .collect();
    let item = format!(
        "{HEAD}<source xmlns=\"{NAMESPACE}\" encoding=\"base64\"><data>{}</data>{images}</source>",
        encode(source)
    );
    let props = format!(
        "{HEAD}<ds:datastoreItem ds:itemID=\"{{6A1F3C52-7E0B-4B57-9C2D-5F6E1A0D9B31}}\" \
         xmlns:ds=\"http://schemas.openxmlformats.org/officeDocument/2006/customXml\">\
         <ds:schemaRefs><ds:schemaRef ds:uri=\"{NAMESPACE}\"/></ds:schemaRefs></ds:datastoreItem>"
    );
    let rels = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps\" Target=\"itemProps1.xml\"/>\
         </Relationships>"
    );
    vec![
        (ITEM.to_string(), item.into_bytes()),
        ("customXml/itemProps1.xml".to_string(), props.into_bytes()),
        (
            "customXml/_rels/item1.xml.rels".to_string(),
            rels.into_bytes(),
        ),
    ]
}

/// The embedded source, wherever a program moved the part to.
pub(crate) fn find(package: &Package) -> Result<Option<Embedded>, String> {
    let mut found = None;
    for (name, bytes) in &package.parts {
        let is_item = name.starts_with("customXml/")
            && name.ends_with(".xml")
            && bytes
                .windows(NAMESPACE.len())
                .any(|w| w == NAMESPACE.as_bytes());
        if !is_item {
            continue;
        }
        let doc = xml::parse(bytes).map_err(|e| e.message)?;
        let root = doc.root_element();
        if root.tag_name().namespace() != Some(NAMESPACE) || root.tag_name().name() != "source" {
            continue;
        }
        let data = xml::child(root, "data")
            .and_then(|d| d.text())
            .unwrap_or("");
        let source = Embedded {
            source: decode(data).ok_or_else(|| "The embedded source is damaged".to_string())?,
            images: xml::children(root, "image")
                .filter_map(|i| {
                    Some((
                        xml::attr(i, "path")?.to_string(),
                        xml::attr(i, "sha256")?.to_string(),
                    ))
                })
                .collect(),
        };
        if found.replace(source).is_some() {
            return Err("The file holds more than one source".to_string());
        }
    }
    Ok(found)
}
