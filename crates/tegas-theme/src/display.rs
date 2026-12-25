//! How typed values are printed in a locale. Text is rewritten digit by digit,
//! so nothing is ever rounded.

use std::collections::BTreeMap;
use std::fmt;

use tegas_core::decimal::Decimal;
use tegas_core::value::{self, TypeName, Value};

/// The words and marks of one locale. Only a checked theme holds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    pub(crate) group: String,
    pub(crate) decimal: char,
    pub(crate) money: String,
    pub(crate) negative: String,
    pub(crate) always_decimals: bool,
    pub(crate) symbols: BTreeMap<String, String>,
    pub(crate) date: String,
    pub(crate) months: Vec<String>,
    pub(crate) yes: String,
    pub(crate) no: String,
    /// The language of the tag is `id`.
    pub(crate) indonesian: bool,
}

/// Why a value cannot be printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplayError {
    /// The text is not a right value of the type.
    NotAValue { ty: &'static str, text: String },
    /// The currency is not in the list of the spec.
    UnknownCurrency(String),
    /// Printing would hide a part that is not zero.
    WouldHide { currency: String, amount: String },
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DisplayError::NotAValue { ty, text } => {
                write!(f, "`{text}` is not a right {ty} value. Check the document first")
            }
            DisplayError::UnknownCurrency(code) => {
                write!(f, "The currency `{code}` is not known. Use an ISO 4217 code")
            }
            DisplayError::WouldHide { currency, amount } => write!(
                f,
                "{currency} {amount} has more decimals than {currency} has. It is not rounded. Change the amount"
            ),
        }
    }
}

impl std::error::Error for DisplayError {}

impl Locale {
    /// The text to print for a value written as `raw`. Types that a locale
    /// does not change come back as written and are not checked here.
    ///
    /// Do not call this for data or model sections, where every value is
    /// printed as written.
    pub fn display(&self, ty: TypeName, raw: &str) -> Result<String, DisplayError> {
        use TypeName::*;
        if !matches!(
            ty,
            Count | Number | Percent | Money | Quantity | Size | Date | Period | Span | Bool
        ) {
            return Ok(raw.to_string());
        }
        let bad = || DisplayError::NotAValue {
            ty: ty.name(),
            text: raw.to_string(),
        };
        let value = value::check(ty, raw, None).ok_or_else(bad)?;
        Ok(match ty {
            Money => match value {
                Value::Money { currency, amount } => self.money(&currency, &amount)?,
                _ => return Err(bad()),
            },
            Count | Number => self.number(raw),
            Percent => format!("{}%", self.number(raw.strip_suffix('%').ok_or_else(bad)?)),
            Quantity | Size => {
                let (number, unit) = raw.split_once(' ').ok_or_else(bad)?;
                format!("{} {unit}", self.number(number))
            }
            Date => self.date(raw).ok_or_else(bad)?,
            Period => {
                let (from, to) = raw.split_once('/').ok_or_else(bad)?;
                let from = self.date(from).ok_or_else(bad)?;
                let to = self.date(to).ok_or_else(bad)?;
                format!("{from} \u{2013} {to}")
            }
            Span if self.indonesian => match value {
                Value::Span { unit, .. } => {
                    let (number, _) = raw.split_once(' ').ok_or_else(bad)?;
                    let unit = match unit.as_str() {
                        "day" => "hari",
                        "working day" => "hari kerja",
                        "week" => "minggu",
                        "month" => "bulan",
                        "year" => "tahun",
                        _ => return Err(bad()),
                    };
                    format!("{number} {unit}")
                }
                _ => return Err(bad()),
            },
            Bool if raw == "true" => self.yes.clone(),
            Bool => self.no.clone(),
            _ => raw.to_string(),
        })
    }

    /// An amount of money. It fails, and never rounds, if the amount has more
    /// decimals than the currency.
    pub fn money(&self, currency: &str, amount: &Decimal) -> Result<String, DisplayError> {
        let digits = value::currency_digits(currency)
            .ok_or_else(|| DisplayError::UnknownCurrency(currency.to_string()))?;
        let text = amount.to_string();
        let unsigned = text.strip_prefix('-').unwrap_or(&text);
        let (whole, frac) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if frac.len() > digits {
            return Err(DisplayError::WouldHide {
                currency: currency.to_string(),
                amount: text.clone(),
            });
        }
        let mut shown = self.grouped(whole);
        if digits > 0 && (self.always_decimals || !frac.is_empty()) {
            shown.push(self.decimal);
            shown.push_str(frac);
            shown.extend(std::iter::repeat_n('0', digits - frac.len()));
        }
        let symbol = self.symbols.get(currency).map_or(currency, String::as_str);
        // The amount goes in last and holds no braces, so no text is read twice.
        let money = fill(&self.money, &[("{symbol}", symbol), ("{amount}", &shown)]);
        Ok(if amount.is_negative() {
            fill(&self.negative, &[("{money}", &money)])
        } else {
            money
        })
    }

    /// A number in its right spelling, with the marks of the locale.
    fn number(&self, text: &str) -> String {
        let (sign, unsigned) = match text.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", text),
        };
        match unsigned.split_once('.') {
            Some((whole, frac)) => {
                format!("{sign}{}{}{frac}", self.grouped(whole), self.decimal)
            }
            None => format!("{sign}{}", self.grouped(unsigned)),
        }
    }

    /// Digits in groups of three.
    fn grouped(&self, digits: &str) -> String {
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push_str(&self.group);
            }
            out.push(c);
        }
        out
    }

    /// `text` is a checked `YYYY-MM-DD`.
    fn date(&self, text: &str) -> Option<String> {
        let (year, month, day) = (text.get(..4)?, text.get(5..7)?, text.get(8..10)?);
        let name = self
            .months
            .get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
        Some(fill(
            &self.date,
            &[
                ("{dd}", day),
                ("{d}", day.strip_prefix('0').unwrap_or(day)),
                ("{month}", name),
                ("{mm}", month),
                ("{yyyy}", year),
            ],
        ))
    }
}

/// Replaces each placeholder in one pass, so a replacement is never read again.
fn fill(pattern: &str, parts: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        match parts.iter().find(|p| rest.starts_with(p.0)) {
            Some((name, text)) => {
                out.push_str(text);
                rest = &rest[name.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}
