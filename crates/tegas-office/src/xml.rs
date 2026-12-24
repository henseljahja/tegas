//! Writing XML text, and reading it without DTDs, entities or deep nesting.

use std::collections::BTreeMap;

use roxmltree::{Document, Node, ParsingOptions};

use crate::zip::Package;
use crate::OfficeError;

pub(crate) const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAX_DEPTH: usize = 200;
const MAX_NODES: u32 = 2_000_000;
/// The parser compares each attribute of an element with all the others.
const MAX_ATTRIBUTES: usize = 1000;

/// Text for an element or a quoted attribute. Characters that XML cannot hold
/// are replaced.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\u{0}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => out.push('\u{FFFD}'),
            _ => out.push(c),
        }
    }
    out
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Document<'_>, OfficeError> {
    let fail = |why: &str| OfficeError::new(format!("A part of the file is not safe XML: {why}"));
    let text = std::str::from_utf8(bytes).map_err(|_| fail("it is not UTF-8"))?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.contains("<!DOCTYPE") || text.contains("<!ENTITY") {
        return Err(fail("it declares a document type or entities"));
    }
    // Count the depth and the attributes before parsing, so a hostile file
    // costs nothing. Each tag is scanned to the next `<` at most.
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    for (at, _) in text.match_indices('<') {
        match bytes.get(at + 1) {
            Some(b'/') => depth = depth.saturating_sub(1),
            Some(b'?' | b'!') => {}
            _ => {
                let (mut quote, mut attributes, mut end) = (None, 0usize, None);
                for (i, &b) in bytes.iter().enumerate().skip(at + 1) {
                    match (quote, b) {
                        (_, b'<') => break,
                        (Some(q), _) if b == q => quote = None,
                        (Some(_), _) => {}
                        (None, b'"' | b'\'') => quote = Some(b),
                        (None, b'=') => attributes += 1,
                        (None, b'>') => {
                            end = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                if attributes > MAX_ATTRIBUTES {
                    return Err(fail("an element has too many attributes"));
                }
                if end.is_none_or(|e| bytes[e - 1] != b'/') {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return Err(fail("it is nested too deeply"));
                    }
                }
            }
        }
    }
    let options = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(text, options).map_err(|e| fail(&e.to_string()))?;
    // `>` may stand inside an attribute, so check the tree as well.
    let mut stack = vec![(doc.root(), 0usize)];
    while let Some((node, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            return Err(fail("it is nested too deeply"));
        }
        stack.extend(node.children().map(|c| (c, depth + 1)));
    }
    Ok(doc)
}

/// An attribute by its local name, whatever the namespace.
pub(crate) fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}

pub(crate) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

pub(crate) fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

pub(crate) struct Rel {
    /// The last part of the type address, such as `image`.
    pub kind: String,
    /// The part name, or the address of an external target.
    pub target: String,
    pub external: bool,
}

/// The relationships of a part, by id.
pub(crate) fn rels(package: &Package, part: &str) -> Result<BTreeMap<String, Rel>, OfficeError> {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    let name = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let mut out = BTreeMap::new();
    let Some(bytes) = package.get(&name) else {
        return Ok(out);
    };
    let doc = parse(bytes)?;
    for node in children(doc.root_element(), "Relationship") {
        let (Some(id), Some(kind), Some(target)) =
            (attr(node, "Id"), attr(node, "Type"), attr(node, "Target"))
        else {
            continue;
        };
        let external = attr(node, "TargetMode") == Some("External");
        let target = if external {
            target.to_string()
        } else {
            resolve(dir, target)
        };
        let kind = kind.rsplit('/').next().unwrap_or("").to_string();
        out.insert(
            id.to_string(),
            Rel {
                kind,
                target,
                external,
            },
        );
    }
    Ok(out)
}

/// A target as a part name. `..` only walks up inside the package.
fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for piece in target.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(piece),
        }
    }
    parts.join("/")
}

/// Refuses macros, and returns the main part of the package.
pub(crate) fn main_part(package: &Package, expected: &str) -> Result<String, OfficeError> {
    let types = package.get("[Content_Types].xml").ok_or_else(|| {
        OfficeError::new("This is not a Word or Excel file: it has no content types")
    })?;
    let macros = parse(types)?.descendants().any(|n| {
        attr(n, "ContentType").is_some_and(|t| {
            let t = t.to_ascii_lowercase();
            t.contains("macroenabled") || t.contains("vbaproject")
        })
    });
    let vba = package
        .parts
        .keys()
        .any(|k| k.to_ascii_lowercase().ends_with("vbaproject.bin"));
    if macros || vba {
        return Err(OfficeError::new(
            "This file holds macros. Save it as .docx or .xlsx without macros and import that",
        ));
    }
    rels(package, "")?
        .into_values()
        .find(|r| r.kind == "officeDocument" && !r.external)
        .map(|r| r.target)
        .filter(|t| t.starts_with(expected) && package.get(t).is_some())
        .ok_or_else(|| {
            OfficeError::new(format!(
                "This is not the expected kind of file: there is no `{expected}` document in it"
            ))
        })
}
