//! Guessing the type of a column from the text it shows. Text is read digit by
//! digit, so no value is rounded.

use tegas_core::decimal::Decimal;
use tegas_core::value::{self, TypeName};

/// One column: the type, how sure, why, and each cell in the format's spelling.
pub(crate) struct Guessed {
    pub ty: TypeName,
    pub confidence: u8,
    pub values: Vec<String>,
    pub note: &'static str,
}

/// A guess is used in the draft from this confidence.
pub(crate) const APPLY: u8 = 80;

const MONTHS: [[&str; 12]; 2] = [
    [
        "januari",
        "februari",
        "maret",
        "april",
        "mei",
        "juni",
        "juli",
        "agustus",
        "september",
        "oktober",
        "november",
        "desember",
    ],
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ],
];

/// A number with the given group and decimal marks, without them.
fn number_with(text: &str, group: char, point: char) -> Option<String> {
    let (sign, text) = match text.strip_prefix(['-', '\u{2212}']) {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (whole, frac) = match text.split_once(point) {
        Some((w, f)) => (w, Some(f)),
        None => (text, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let groups: Vec<&str> = whole.split(group).collect();
    let grouped =
        groups.len() > 1 && groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3);
    if !groups.iter().all(|g| digits(g)) || (groups.len() > 1 && !grouped) {
        return None;
    }
    let whole = groups.concat();
    // A leading zero means a code, not a number.
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    let mut out = format!("{sign}{whole}");
    if let Some(f) = frac {
        if !digits(f) {
            return None;
        }
        out.push('.');
        out.push_str(f);
    }
    if out.chars().filter(char::is_ascii_digit).count() > 15 {
        return None;
    }
    Some(Decimal::parse(&out)?.to_string())
}

/// The number, and true if the text could also mean another number.
fn number(text: &str, lang: Option<&str>) -> Option<(String, bool)> {
    let id = number_with(text, '.', ',');
    let en = number_with(text, ',', '.');
    let english = lang.is_some_and(|l| l.starts_with("en"));
    match (id, en) {
        (Some(a), Some(b)) if a == b => Some((a, false)),
        (Some(a), Some(b)) => Some((if english { b } else { a }, lang.is_none())),
        (a, b) => a.or(b).map(|n| (n, false)),
    }
}

fn money(text: &str, lang: Option<&str>) -> Option<(String, bool)> {
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (code, amount, unsure) = if let Some(rest) = text.strip_prefix("Rp") {
        ("IDR", rest, false)
    } else if let Some(rest) = text.strip_prefix("US$") {
        ("USD", rest, false)
    } else if let Some(rest) = text.strip_prefix('$') {
        ("USD", rest, true)
    } else if let Some(rest) = text.strip_prefix('€') {
        ("EUR", rest, false)
    } else {
        let code = text.get(..3)?;
        (
            value::currency_digits(code).map(|_| code)?,
            &text[3..],
            false,
        )
    };
    let (amount, ambiguous) = number(amount.trim(), lang)?;
    let amount = Decimal::parse(&format!("{sign}{amount}"))?;
    let spelled = value::spell(TypeName::Money, code, &amount);
    value::check(TypeName::Money, &spelled, None)?;
    Some((spelled, unsure || ambiguous))
}

fn date(text: &str) -> Option<String> {
    if value::check(TypeName::Date, text, None).is_some() {
        return Some(text.to_string());
    }
    let mut parts = text.split(' ');
    let (d, month, y) = (parts.next()?, parts.next()?.to_lowercase(), parts.next()?);
    if parts.next().is_some() || d.len() > 2 || y.len() != 4 {
        return None;
    }
    let m = MONTHS
        .iter()
        .find_map(|list| list.iter().position(|n| *n == month))?;
    let out = format!("{y}-{:02}-{:0>2}", m + 1, d);
    value::check(TypeName::Date, &out, None)?;
    Some(out)
}

/// Tries one type on every cell that is not empty.
fn all(
    cells: &[String],
    read: impl Fn(&str) -> Option<(String, bool)>,
) -> Option<(Vec<String>, bool)> {
    let mut unsure = false;
    let mut out = Vec::new();
    for cell in cells {
        if cell.is_empty() {
            out.push(String::new());
        } else {
            let (value, ambiguous) = read(cell)?;
            unsure |= ambiguous;
            out.push(value);
        }
    }
    Some((out, unsure))
}

/// The type of a column of shown text, or `None` to leave it as text.
pub(crate) fn column(cells: &[String], lang: Option<&str>) -> Option<Guessed> {
    let cells: Vec<String> = cells
        .iter()
        .map(|c| c.replace('\u{A0}', " ").trim().to_string())
        .collect();
    let filled = cells.iter().filter(|c| !c.is_empty()).count();
    if filled == 0 {
        return None;
    }
    let sure = if filled > 1 { 95 } else { 85 };
    let found = |ty, (values, unsure): (Vec<String>, bool)| Guessed {
        ty,
        confidence: if unsure { 50 } else { sure },
        values,
        note: if unsure {
            "A mark or symbol has two readings. Check and add the type yourself"
        } else {
            "Every cell fits this type"
        },
    };
    let sure_read = |v: Option<String>| v.map(|v| (v, false));
    if let Some(v) = all(&cells, |c| sure_read(date(c))) {
        return Some(found(TypeName::Date, v));
    }
    if let Some(v) = all(&cells, |c| {
        sure_read(match c {
            "true" | "Yes" | "Ya" => Some("true".into()),
            "false" | "No" | "Tidak" => Some("false".into()),
            _ => None,
        })
    }) {
        return Some(found(TypeName::Bool, v));
    }
    if let Some(v) = all(&cells, |c| money(c, lang)) {
        return Some(found(TypeName::Money, v));
    }
    if let Some(v) = all(&cells, |c| {
        number(c.strip_suffix('%')?, lang).map(|(n, u)| (format!("{n}%"), u))
    }) {
        return Some(found(TypeName::Percent, v));
    }
    if let Some(v) = all(&cells, |c| number(c, lang)) {
        let ty = if v.0.iter().all(|n| !n.contains('.')) {
            TypeName::Count
        } else {
            TypeName::Number
        };
        return Some(found(ty, v));
    }
    None
}
