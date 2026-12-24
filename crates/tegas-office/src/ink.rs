//! Colours, to find text that a reader cannot see.

use std::collections::HashMap;

use crate::xml::{self, attr, child};
use crate::OfficeError;

pub(crate) type Rgb = [u8; 3];

pub(crate) const WHITE: Rgb = [255; 3];
pub(crate) const BLACK: Rgb = [0; 3];

/// `RRGGBB`, or `AARRGGBB` as Excel writes it.
pub(crate) fn rgb(text: &str) -> Option<Rgb> {
    if !matches!(text.len(), 6 | 8) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let text = &text[text.len() - 6..];
    let byte = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Text in one colour cannot be read on the other.
pub(crate) fn alike(text: Rgb, fill: Rgb) -> bool {
    text.iter().zip(fill).all(|(a, b)| a.abs_diff(b) < 24)
}

/// Moves a colour towards white (positive) or black (negative), in thousandths.
pub(crate) fn tint(colour: Rgb, by: i32) -> Rgb {
    let by = by.clamp(-1000, 1000);
    colour.map(|c| {
        let c = i32::from(c);
        let room = if by > 0 { 255 - c } else { c };
        (c + room * by / 1000).clamp(0, 255) as u8
    })
}

/// The colours of a theme part by name, such as `lt1`.
pub(crate) fn theme(bytes: Option<&[u8]>) -> Result<HashMap<String, Rgb>, OfficeError> {
    let mut out = HashMap::from([("lt1".to_string(), WHITE), ("dk1".to_string(), BLACK)]);
    let Some(bytes) = bytes else {
        return Ok(out);
    };
    let doc = xml::parse(bytes)?;
    let scheme = doc
        .descendants()
        .find(|n| n.tag_name().name() == "clrScheme");
    for colour in scheme.iter().flat_map(|s| s.children()) {
        let found = child(colour, "srgbClr")
            .and_then(|c| attr(c, "val"))
            .or_else(|| child(colour, "sysClr").and_then(|c| attr(c, "lastClr")))
            .and_then(rgb);
        if let Some(found) = found {
            out.insert(colour.tag_name().name().to_string(), found);
        }
    }
    Ok(out)
}
