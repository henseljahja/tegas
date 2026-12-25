//! The typed values of section 7. Each type has one spelling for each value.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::decimal::Decimal;
use crate::json::{self, Json};

macro_rules! types {
    ($($variant:ident = $name:literal),+ $(,)?) => {
        /// The name of a type.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum TypeName { $($variant),+ }

        impl TypeName {
            pub const ALL: &'static [TypeName] = &[$(TypeName::$variant),+];

            pub fn name(self) -> &'static str {
                match self { $(TypeName::$variant => $name),+ }
            }

            pub fn from_name(name: &str) -> Option<TypeName> {
                match name { $($name => Some(TypeName::$variant),)+ _ => None }
            }
        }
    };
}

types! {
    Text = "text", Count = "count", Number = "number", Percent = "percent", Bool = "bool",
    Enum = "enum", Money = "money", Quantity = "quantity", Size = "size", Date = "date",
    Time = "time", Datetime = "datetime", Month = "month", Period = "period",
    Duration = "duration", Span = "span", Email = "email", Phone = "phone",
    Country = "country", Currency = "currency", Language = "language", Npwp = "npwp",
    Url = "url", Version = "version", Hash = "hash", Ip = "ip", Cidr = "cidr", Port = "port",
    Path = "path", Route = "route", Cron = "cron", Regex = "regex", Uuid = "uuid",
    SecretRef = "secret-ref", Id = "id", Term = "term", Ref = "ref", Evidence = "evidence",
    Quoted = "quoted", Null = "null", Empty = "empty", Math = "math",
}

impl TypeName {
    /// `quoted`, `null` and `empty` are only for key tables.
    pub fn is_data_only(self) -> bool {
        matches!(self, TypeName::Quoted | TypeName::Null | TypeName::Empty)
    }

    /// `term`, `ref`, `evidence` and `math` are not for data and model sections.
    pub fn is_document_only(self) -> bool {
        matches!(
            self,
            TypeName::Term | TypeName::Ref | TypeName::Evidence | TypeName::Math
        )
    }

    pub fn can_sum(self) -> bool {
        use TypeName::*;
        matches!(self, Money | Count | Number | Percent | Quantity)
    }
}

/// What a right spelling means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Types whose meaning is the text itself.
    Text(String),
    /// `count`, `number`, `percent` and `port`.
    Number(Decimal),
    Bool(bool),
    Money {
        currency: String,
        amount: Decimal,
    },
    Quantity {
        number: Decimal,
        unit: String,
    },
    Size {
        bytes: Decimal,
    },
    Duration {
        nanoseconds: Decimal,
    },
    Span {
        number: Decimal,
        unit: String,
    },
    Period {
        from: String,
        to: String,
    },
    Quoted(String),
}

impl Value {
    /// The `value` member of the tree, as in `TREE.md`.
    pub fn to_json(&self) -> Json {
        let object = |members: &[(&str, String)]| {
            Json::Object(
                members
                    .iter()
                    .map(|(k, v)| (k.to_string(), Json::str(v.clone())))
                    .collect(),
            )
        };
        match self {
            Value::Text(s) | Value::Quoted(s) => Json::str(s.clone()),
            Value::Number(d) => Json::str(d.to_string()),
            Value::Bool(b) => Json::str(b.to_string()),
            Value::Money { currency, amount } => object(&[
                ("currency", currency.clone()),
                ("amount", amount.to_string()),
            ]),
            Value::Quantity { number, unit } | Value::Span { number, unit } => {
                object(&[("number", number.to_string()), ("unit", unit.clone())])
            }
            Value::Size { bytes } => object(&[("bytes", bytes.to_string())]),
            Value::Duration { nanoseconds } => object(&[("nanoseconds", nanoseconds.to_string())]),
            Value::Period { from, to } => object(&[("from", from.clone()), ("to", to.clone())]),
        }
    }
}

struct Lists {
    currencies: HashMap<String, usize>,
    countries: HashSet<String>,
    languages: HashSet<String>,
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| {
        let read = |text| json::parse(text, 8).unwrap_or(Json::Null);
        let codes = |text| match read(text).get("codes") {
            Some(Json::Array(items)) => items
                .iter()
                .filter_map(|c| c.as_str().map(String::from))
                .collect(),
            _ => HashSet::new(),
        };
        let currencies =
            match read(include_str!("../../../spec/data/currencies.json")).get("digits") {
                Some(Json::Object(members)) => members
                    .iter()
                    .map(|(code, n)| {
                        let n = match n {
                            Json::Number(n) => n.parse().unwrap_or(0),
                            _ => 0,
                        };
                        (code.clone(), n)
                    })
                    .collect(),
                _ => HashMap::new(),
            };
        Lists {
            currencies,
            countries: codes(include_str!("../../../spec/data/countries.json")),
            languages: codes(include_str!("../../../spec/data/languages.json")),
        }
    })
}

/// The number of decimals a currency has, if the currency is known.
pub fn currency_digits(code: &str) -> Option<usize> {
    lists().currencies.get(code).copied()
}

/// The currency or unit of a value, or an empty text.
pub fn unit_of(value: &Value) -> &str {
    match value {
        Value::Money { currency, .. } => currency,
        Value::Quantity { unit, .. } => unit,
        _ => "",
    }
}

/// A number as the right spelling of a value of the type `ty`.
pub fn spell(ty: TypeName, unit: &str, number: &Decimal) -> String {
    let mut text = number.to_string();
    match ty {
        TypeName::Money => {
            let digits = currency_digits(unit).unwrap_or(0);
            if let Some(point) = text.find('.') {
                while text.len() - point - 1 < digits {
                    text.push('0');
                }
            }
            format!("{unit} {text}")
        }
        TypeName::Quantity => format!("{text} {unit}"),
        TypeName::Percent => format!("{text}%"),
        _ => text,
    }
}

/// What a right value of a type looks like, for the message of T1502.
pub fn hint(ty: TypeName, text: &str, list: Option<&[String]>) -> String {
    use TypeName::*;
    let example = match ty {
        Enum => {
            let values = list.unwrap_or_default();
            let shown: Vec<&str> = values.iter().take(10).map(String::as_str).collect();
            let more = if values.len() > 10 { ", ..." } else { "" };
            return format!("Use one of: {}{more}", shown.join(", "));
        }
        Money => return money_hint(text),
        Text | Term | Ref => "Remove the spaces at the start and end",
        Count => "Write a whole number such as 12 or -3",
        Number => "Write a number such as 1.5 or 7, with no zeros at the end",
        Percent => "Write it like 11% or 2.5%",
        Bool => "Write true or false",
        Quantity => "Write a number, a space and a known unit: 12.5 kg",
        Size => {
            "Write a whole number and the largest unit that keeps it whole: 1 GiB, not 1024 MiB"
        }
        Date => "Write a real day as year-month-day: 2026-12-31",
        Time => "Write it like 09:30, with seconds only when they are not zero",
        Datetime => "Write it like 2026-12-31T09:30:00+07:00",
        Month => "Write it like 2026-12",
        Period => "Write two days, first not after last: 2026-01-01/2026-03-31",
        Duration => "Write it like 1h30m or 45s, with minutes and seconds below 60",
        Span => "Write it like 30 days or 1 month",
        Email => "Write it like rina@client.example, with a lower-case host",
        Phone => "Write + and the digits only: +6281200000000",
        Country => "Write a two-letter country code such as ID",
        Currency => "Write a currency code such as IDR",
        Language => "Write a language code such as id or en-GB",
        Npwp => "Write 16 digits",
        Url => "Write it like https://client.example/a, with no user name and no usual port",
        Version => "Write it like 1.0 or 2.1.3",
        Hash => "Write sha256: and 64 lower-case hex digits",
        Ip => "Write it like 10.0.0.1 or 2001:db8::1",
        Cidr => "Write it like 10.0.0.0/8",
        Port => "Write a number from 1 to 65535",
        Path => "Write it like /var/log/app.log or config/app.toml",
        Route => "Write it like /orders/{order-id}",
        Cron => "Write five fields such as */15 * * * *",
        Regex => "Write a pattern without look-ahead, back references or lazy repeats",
        Uuid => "Write it like 123e4567-e89b-42d3-a456-426614174000",
        SecretRef => "Write a reference such as env:DB_PASSWORD",
        Id => "Start with a letter and use at most 64 letters, digits, `.`, `_` or `-`",
        Evidence => "Write a file name such as uat-01.png",
        Quoted => "Write a JSON string in double quotes",
        Null => "Write null",
        Empty => "Write map or list",
        Math => "Write a formula of the maths subset as inline code",
    };
    example.to_string()
}

fn money_hint(text: &str) -> String {
    let code = text.split(' ').next().unwrap_or_default();
    let Some(digits) = currency_digits(code) else {
        return "Write a currency code, a space and the number: IDR 1500000".into();
    };
    if digits == 0 {
        return format!("{code} has no decimals: {code} 1500. No commas or plus sign");
    }
    let zeros = "0".repeat(digits - 1);
    format!(
        "{code} has {digits} decimals: {code} 1.5{zeros}, or {code} 1 when they are zero. No commas or plus sign"
    )
}

fn all(s: &str, f: impl Fn(u8) -> bool) -> bool {
    s.bytes().all(f)
}

fn some(s: &str, f: impl Fn(u8) -> bool) -> bool {
    !s.is_empty() && all(s, f)
}

fn lower_or_digit(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}

/// `lower *(lower / digit) *("-" 1*(lower / digit))`
pub fn is_slug(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.split('-').all(|part| some(part, lower_or_digit))
}

/// `(lower / upper) *(alnum / "_" / "-")`
pub fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic())
        && all(s, |b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `int = "0" / nz *digit`
pub fn is_int(s: &str) -> bool {
    some(s, |b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
}

/// An `int` that fits the limit of 100 digits.
fn int(s: &str) -> Option<Decimal> {
    (s.len() <= 100 && is_int(s))
        .then(|| Decimal::parse(s))
        .flatten()
}

fn small(s: &str, max: u32) -> Option<u32> {
    if !is_int(s) {
        return None;
    }
    s.parse().ok().filter(|&n| n <= max)
}

/// `["-"] dec`, without minus zero.
pub fn number(s: &str) -> Option<Decimal> {
    let rest = s.strip_prefix('-').unwrap_or(s);
    let (whole, frac) = match rest.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (rest, None),
    };
    if !is_int(whole) || whole.len() > 100 {
        return None;
    }
    if let Some(f) = frac {
        if f.len() > 100 || !some(f, |b| b.is_ascii_digit()) || f.ends_with('0') {
            return None;
        }
    }
    let d = Decimal::parse(s)?;
    (!(s.starts_with('-') && d.is_zero())).then_some(d)
}

fn count(s: &str) -> Option<Decimal> {
    if s.contains('.') {
        None
    } else {
        number(s)
    }
}

fn money(s: &str) -> Option<Value> {
    let (code, amount) = s.split_once(' ')?;
    let digits = currency_digits(code)?;
    let rest = amount.strip_prefix('-').unwrap_or(amount);
    let (whole, frac) = match rest.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (rest, None),
    };
    if !is_int(whole) || whole.len() > 100 {
        return None;
    }
    if let Some(f) = frac {
        if f.len() != digits || !some(f, |b| b.is_ascii_digit()) || all(f, |b| b == b'0') {
            return None;
        }
    }
    let d = Decimal::parse(amount)?;
    if amount.starts_with('-') && d.is_zero() {
        return None;
    }
    Some(Value::Money {
        currency: code.to_string(),
        amount: d,
    })
}

const UNITS: &str = "mm cm m km mm2 cm2 m2 km2 ha ml l m3 mg g kg t mA A V W kW MW Wh kWh MWh \
Hz kHz MHz GHz kbps Mbps Gbps degC pcs unit set lot page user point person-hour person-day \
person-month";

fn quantity(s: &str) -> Option<Value> {
    let (n, unit) = s.split_once(' ')?;
    UNITS.split(' ').any(|u| u == unit).then_some(())?;
    Some(Value::Quantity {
        number: number(n)?,
        unit: unit.to_string(),
    })
}

fn remainder(digits: &str, by: u32) -> u32 {
    digits
        .bytes()
        .fold(0, |r, b| (r * 10 + u32::from(b - b'0')) % by)
}

fn size(s: &str) -> Option<Value> {
    let (n, unit) = s.split_once(' ')?;
    let value = int(n)?;
    const DECIMAL: [&str; 5] = ["kB", "MB", "GB", "TB", "PB"];
    const BINARY: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];
    let (step, power) = if unit == "B" {
        (1u64, 0)
    } else if let Some(i) = DECIMAL.iter().position(|u| *u == unit) {
        (1000, i + 1)
    } else {
        (1024, BINARY.iter().position(|u| *u == unit)? + 1)
    };
    let ok = if value.is_zero() {
        unit == "B"
    } else if unit == "B" {
        remainder(n, 1000) != 0 && remainder(n, 1024) != 0
    } else {
        power == 5 || remainder(n, step as u32) != 0
    };
    ok.then_some(())?;
    let factor = Decimal::parse(&step.pow(power as u32).to_string())?;
    Some(Value::Size {
        bytes: value.mul(&factor),
    })
}

fn leap(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// Exactly `width` digits.
fn fixed(s: &str, width: usize) -> Option<u32> {
    (s.len() == width && all(s, |b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn month(s: &str) -> Option<(u32, u32)> {
    let (y, m) = s.split_once('-')?;
    let (y, m) = (fixed(y, 4)?, fixed(m, 2)?);
    (y >= 1 && (1..=12).contains(&m)).then_some((y, m))
}

fn date(s: &str) -> Option<()> {
    let (ym, d) = s.rsplit_once('-')?;
    let (y, m) = month(ym)?;
    let days = match m {
        2 => 28 + u32::from(leap(y)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=days).contains(&fixed(d, 2)?).then_some(())
}

fn clock(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (fixed(h, 2)?, fixed(m, 2)?);
    (h < 24 && m < 60).then_some((h, m))
}

fn time(s: &str) -> Option<()> {
    match s.len() {
        5 => clock(s).map(|_| ()),
        8 => {
            clock(s.get(..5)?)?;
            let sec = fixed(s.get(5..)?.strip_prefix(':')?, 2)?;
            (1..60).contains(&sec).then_some(())
        }
        _ => None,
    }
}

fn datetime(s: &str) -> Option<()> {
    if !s.is_ascii() {
        return None;
    }
    let (d, rest) = s.split_once('T')?;
    date(d)?;
    let body = match rest.strip_suffix('Z') {
        Some(body) => body,
        None => {
            let cut = rest.len().checked_sub(6)?;
            let zone = &rest[cut..];
            let (h, m) = zone
                .strip_prefix('+')
                .or_else(|| zone.strip_prefix('-'))?
                .split_once(':')?;
            let (h, m) = (fixed(h, 2)?, fixed(m, 2)?);
            (m < 60 && h * 60 + m <= 14 * 60 && h * 60 + m > 0).then_some(())?;
            &rest[..cut]
        }
    };
    let (hms, frac) = match body.split_once('.') {
        Some((a, f)) => (a, Some(f)),
        None => (body, None),
    };
    if let Some(f) = frac {
        (f.len() <= 9 && some(f, |b| b.is_ascii_digit()) && !f.ends_with('0')).then_some(())?;
    }
    (hms.len() == 8).then_some(())?;
    clock(hms.get(..5)?)?;
    (fixed(hms.get(5..)?.strip_prefix(':')?, 2)? < 60).then_some(())
}

fn duration(s: &str) -> Option<Value> {
    if s == "0s" {
        return Some(Value::Duration {
            nanoseconds: Decimal::default(),
        });
    }
    const UNITS: [(&str, u64, u32); 6] = [
        ("h", 3_600_000_000_000, 0),
        ("m", 60_000_000_000, 60),
        ("s", 1_000_000_000, 60),
        ("ms", 1_000_000, 1000),
        ("us", 1000, 1000),
        ("ns", 1, 1000),
    ];
    let mut rest = s;
    let mut next = 0;
    let mut total = Decimal::default();
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let (n, after) = rest.split_at(digits);
        let end = after
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(after.len());
        let (unit, after) = after.split_at(end);
        let found = next + UNITS.get(next..)?.iter().position(|u| u.0 == unit)?;
        let (_, factor, below) = UNITS[found];
        let value = int(n)?;
        (!value.is_zero()).then_some(())?;
        if below > 0 {
            small(n, below - 1)?;
        }
        total = total.add(&value.mul(&Decimal::parse(&factor.to_string())?));
        next = found + 1;
        rest = after;
    }
    (next > 0).then_some(Value::Duration { nanoseconds: total })
}

fn span(s: &str) -> Option<Value> {
    let (n, unit) = s.split_once(' ')?;
    let number = int(n)?;
    (!number.is_zero()).then_some(())?;
    let unit = if n == "1" {
        unit
    } else {
        unit.strip_suffix('s')?
    };
    ["day", "working day", "week", "month", "year"]
        .contains(&unit)
        .then(|| Value::Span {
            number,
            unit: unit.to_string(),
        })
}

fn label(s: &str) -> bool {
    s.len() <= 63
        && some(s, |b| lower_or_digit(b) || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn email(s: &str) -> Option<()> {
    let (local, host) = s.split_once('@')?;
    let part = |p: &str| some(p, |b| b.is_ascii_alphanumeric() || b"_%+-".contains(&b));
    (local.len() <= 64 && local.split('.').all(part)).then_some(())?;
    let labels: Vec<&str> = host.split('.').collect();
    (host.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| label(l))
        && !labels.last()?.bytes().all(|b| b.is_ascii_digit()))
    .then_some(())
}

fn ipv4(s: &str) -> Option<u32> {
    let mut out = 0;
    let mut n = 0;
    for part in s.split('.') {
        n += 1;
        if n > 4 {
            return None;
        }
        out = (out << 8) | small(part, 255)?;
    }
    (n == 4).then_some(out)
}

/// The spelling of RFC 5952, without an IPv4 part.
fn ipv6_text(groups: [u16; 8]) -> String {
    let (mut best, mut len) = (0, 0);
    let mut i = 0;
    while i < 8 {
        let run = groups[i..].iter().take_while(|&&g| g == 0).count();
        if run > len {
            best = i;
            len = run;
        }
        i += run.max(1);
    }
    let hex = |part: &[u16]| {
        part.iter()
            .map(|g| format!("{g:x}"))
            .collect::<Vec<_>>()
            .join(":")
    };
    if len >= 2 {
        format!("{}::{}", hex(&groups[..best]), hex(&groups[best + len..]))
    } else {
        hex(&groups)
    }
}

fn ipv6(s: &str) -> Option<u128> {
    let addr: std::net::Ipv6Addr = s.parse().ok()?;
    (ipv6_text(addr.segments()) == s).then(|| u128::from(addr))
}

fn cidr(s: &str) -> Option<()> {
    let (addr, prefix) = s.split_once('/')?;
    let (bits, width) = match ipv4(addr) {
        Some(v) => (u128::from(v), 32),
        None => (ipv6(addr)?, 128),
    };
    let prefix = small(prefix, width)?;
    let host = width - prefix;
    let mask = if host >= 128 {
        u128::MAX
    } else {
        (1u128 << host) - 1
    };
    (bits & mask == 0).then_some(())
}

fn url(s: &str) -> Option<()> {
    let (scheme, rest) = s.split_once("://")?;
    (scheme.starts_with(|c: char| c.is_ascii_lowercase())
        && all(scheme, |b| lower_or_digit(b) || b"+.-".contains(&b)))
    .then_some(())?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (h, after) = inner.split_once(']')?;
        ipv6(h)?;
        let port = if after.is_empty() {
            None
        } else {
            Some(after.strip_prefix(':')?)
        };
        ("", port)
    } else {
        let (h, port) = match authority.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        (h, port)
    };
    if !authority.starts_with('[') {
        let labels: Vec<&str> = host.split('.').collect();
        labels.iter().all(|l| label(l)).then_some(())?;
        if labels.last()?.bytes().all(|b| b.is_ascii_digit()) {
            ipv4(host)?;
        }
    }
    if let Some(p) = port {
        let n = small(p, 65535).filter(|&n| n >= 1)?;
        let usual = match scheme {
            "http" | "ws" => Some(80),
            "https" | "wss" => Some(443),
            _ => None,
        };
        (usual != Some(n)).then_some(())?;
    }
    let bytes = tail.as_bytes();
    let mut i = 0;
    let (mut query, mut fragment) = (false, false);
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'?' if !query && !fragment => query = true,
            b'?' => {}
            b'#' if !fragment => fragment = true,
            b'%' => {
                let upper_hex = |h: &u8| h.is_ascii_digit() || (b'A'..=b'F').contains(h);
                (bytes.get(i + 1..i + 3)?.iter().all(upper_hex)).then_some(())?;
                i += 2;
            }
            _ => (b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&b)).then_some(())?,
        }
        i += 1;
    }
    Some(())
}

fn version(s: &str) -> Option<()> {
    let ident = |i: &str| some(i, |b| b.is_ascii_alphanumeric() || b == b'-');
    let (rest, build) = match s.split_once('+') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let (core, pre) = match rest.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    (matches!(parts.len(), 2 | 3) && parts.iter().all(|p| is_int(p))).then_some(())?;
    if parts.len() == 2 {
        (pre.is_none() && build.is_none()).then_some(())?;
    }
    if let Some(pre) = pre {
        pre.split('.')
            .all(|i| ident(i) && (!all(i, |b| b.is_ascii_digit()) || is_int(i)))
            .then_some(())?;
    }
    if let Some(build) = build {
        build.split('.').all(ident).then_some(())?;
    }
    Some(())
}

fn hash(s: &str) -> Option<()> {
    let (kind, hex) = s.split_once(':')?;
    let len = match kind {
        "sha256" => 64,
        "sha384" => 96,
        "sha512" => 128,
        _ => return None,
    };
    (hex.len() == len && all(hex, |b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then_some(())
}

fn path(s: &str) -> Option<()> {
    if s == "/" {
        return Some(());
    }
    s.strip_prefix('/')
        .unwrap_or(s)
        .split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != ".." && !seg.contains('\\'))
        .then_some(())
}

fn route(s: &str) -> Option<()> {
    if s == "/" {
        return Some(());
    }
    let mut names = HashSet::new();
    for seg in s.strip_prefix('/')?.split('/') {
        if let Some(name) = seg.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
            (is_name(name) && names.insert(name)).then_some(())?;
        } else {
            some(seg, |b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b)).then_some(())?;
        }
    }
    Some(())
}

/// The names in braces of a route.
pub fn route_names(s: &str) -> Vec<&str> {
    s.split('/')
        .filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}'))
        .collect()
}

fn cron(s: &str) -> Option<()> {
    let fields: Vec<&str> = s.split(' ').collect();
    (fields.len() == 5).then_some(())?;
    let limits = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 6)];
    for (field, (low, high)) in fields.iter().zip(limits) {
        let value = |v: &str| small(v, high).filter(|&n| n >= low);
        let step = |v: &str| small(v, u32::MAX).filter(|&n| n >= 1);
        if let Some(rest) = field.strip_prefix('*') {
            if !rest.is_empty() {
                step(rest.strip_prefix('/')?)?;
            }
            continue;
        }
        for item in field.split(',') {
            match item.split_once('-') {
                None => {
                    value(item)?;
                }
                Some((a, b)) => {
                    let (b, s) = match b.split_once('/') {
                        Some((b, s)) => (b, Some(s)),
                        None => (b, None),
                    };
                    (value(a)? < value(b)?).then_some(())?;
                    if let Some(s) = s {
                        step(s)?;
                    }
                }
            }
        }
    }
    Some(())
}

struct Regex<'a> {
    chars: &'a [char],
    at: usize,
}

impl Regex<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += 1;
        }
        found
    }

    fn alternatives(&mut self, depth: usize) -> Option<()> {
        loop {
            while !matches!(self.peek(), None | Some('|' | ')')) {
                self.atom(depth)?;
            }
            if !self.eat('|') {
                return Some(());
            }
        }
    }

    fn atom(&mut self, depth: usize) -> Option<()> {
        match self.take()? {
            '^' | '$' => return Some(()),
            '.' => {}
            '(' => {
                (depth < 16).then_some(())?;
                if self.eat('?') {
                    self.eat(':').then_some(())?;
                }
                self.alternatives(depth + 1)?;
                self.eat(')').then_some(())?;
            }
            '[' => self.class()?,
            '\\' => {
                let c = self.take()?;
                "dwsDWStnr\\.+*?()[]{}^$|/".contains(c).then_some(())?;
            }
            '*' | '+' | '?' | '{' | '}' | ']' | ')' => return None,
            _ => {}
        }
        self.repeat()
    }

    fn bound(&mut self) -> Option<u32> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at].iter().collect();
        small(&text, 1000)
    }

    fn repeat(&mut self) -> Option<()> {
        if self.eat('*') || self.eat('+') || self.eat('?') {
        } else if self.eat('{') {
            let low = self.bound()?;
            if self.eat(',') && self.peek() != Some('}') {
                (self.bound()? >= low).then_some(())?;
            }
            self.eat('}').then_some(())?;
        }
        (!matches!(self.peek(), Some('*' | '+' | '?' | '{'))).then_some(())
    }

    /// One item of a class: `None` in the result means a set such as `\d`.
    fn class_item(&mut self) -> Option<Option<char>> {
        match self.take()? {
            '\\' => {
                let c = self.take()?;
                match c {
                    'd' | 'w' | 's' | 'D' | 'W' | 'S' => Some(None),
                    't' => Some(Some('\t')),
                    'n' => Some(Some('\n')),
                    'r' => Some(Some('\r')),
                    c if "-\\.+*?()[]{}^$|/".contains(c) => Some(Some(c)),
                    _ => None,
                }
            }
            '[' | ']' | '^' | '-' => None,
            c => Some(Some(c)),
        }
    }

    fn class(&mut self) -> Option<()> {
        self.eat('^');
        let start = self.at;
        loop {
            let low = self.class_item()?;
            if self.eat('-') {
                let high = self.class_item()?;
                (low? <= high?).then_some(())?;
            }
            if self.eat(']') {
                break;
            }
        }
        let inner = &self.chars[start..self.at - 1];
        (!inner.windows(2).any(|w| w == ['&', '&'] || w == ['~', '~'])).then_some(())
    }
}

/// True if the text is in the small regex set of section 7.5.
pub fn is_regex(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let mut r = Regex {
        chars: &chars,
        at: 0,
    };
    !s.is_empty() && r.alternatives(0).is_some() && r.at == chars.len()
}

fn secret_ref(s: &str) -> Option<()> {
    let (kind, rest) = s.split_once(':')?;
    let ok = match kind {
        "env" => {
            !rest.starts_with(|c: char| c.is_ascii_digit())
                && some(rest, |b| {
                    b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'
                })
        }
        "file" => rest.starts_with('/') && path(rest).is_some(),
        "vault" => {
            let (p, name) = rest.rsplit_once('#')?;
            is_name(name) && !p.starts_with('/') && !p.contains('#') && path(p).is_some()
        }
        "k8s" => {
            let (object, key) = rest.split_once('/')?;
            object.split('.').all(label)
                && some(key, |b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }
        _ => false,
    };
    ok.then_some(())
}

fn id(s: &str) -> Option<()> {
    let mut separated = false;
    (s.len() <= 64 && s.starts_with(|c: char| c.is_ascii_alphabetic())).then_some(())?;
    for b in s.bytes() {
        if b"._-".contains(&b) {
            (!separated).then_some(())?;
            separated = true;
        } else {
            b.is_ascii_alphanumeric().then_some(())?;
            separated = false;
        }
    }
    (!separated).then_some(())
}

fn evidence(s: &str) -> Option<()> {
    (s.chars().count() <= 200).then_some(())?;
    s.split('/')
        .all(|seg| {
            seg.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                && all(seg, |b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                && !seg.ends_with('.')
        })
        .then_some(())
}

fn language(s: &str) -> Option<()> {
    let mut parts = s.split('-');
    lists().languages.contains(parts.next()?).then_some(())?;
    let mut next = parts.next();
    if let Some(script) = next {
        if script.len() == 4 {
            (script.starts_with(|c: char| c.is_ascii_uppercase())
                && script[1..].bytes().all(|b| b.is_ascii_lowercase()))
            .then_some(())?;
            next = parts.next();
        }
    }
    if let Some(region) = next {
        lists().countries.contains(region).then_some(())?;
    }
    parts.next().is_none().then_some(())
}

/// The text that a `quoted` value means, or `None` if it is not spelled right.
pub fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    let mut units: Vec<u16> = Vec::new();
    let flush = |units: &mut Vec<u16>, out: &mut String| -> Option<()> {
        for c in char::decode_utf16(units.drain(..)) {
            let c = c.ok()?;
            // Only the characters that section 3 forbids may be written as \u.
            (is_forbidden(c) && !"\u{8}\u{c}\n\r\t".contains(c)).then_some(())?;
            out.push(c);
        }
        Some(())
    };
    while let Some(c) = chars.next() {
        if c != '\\' {
            flush(&mut units, &mut out)?;
            (c != '"' && !is_forbidden(c)).then_some(())?;
            out.push(c);
            continue;
        }
        let e = chars.next()?;
        if e == 'u' {
            let hex: String = chars.by_ref().take(4).collect();
            (hex.len() == 4 && all(&hex, |b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
                .then_some(())?;
            units.push(u16::from_str_radix(&hex, 16).ok()?);
            continue;
        }
        flush(&mut units, &mut out)?;
        out.push(match e {
            '"' => '"',
            '\\' => '\\',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            _ => return None,
        });
    }
    flush(&mut units, &mut out)?;
    Some(out)
}

/// The hidden and look-alike characters of section 3, with tab and line feed.
pub fn is_forbidden(c: char) -> bool {
    matches!(u32::from(c),
        0x00..=0x1F | 0x7F..=0x9F | 0xA0 | 0xAD | 0x34F | 0x61C | 0x115F | 0x1160 | 0x1680
        | 0x17B4 | 0x17B5 | 0x180B..=0x180F | 0x2000..=0x200F | 0x2028..=0x202F
        | 0x205F..=0x206F | 0x3000 | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0
        | 0xFFF0..=0xFFFB | 0xE0000..=0xE0FFF | 0xE000..=0xF8FF | 0xF0000..=0x10FFFF
        | 0xFDD0..=0xFDEF)
        || (u32::from(c) & 0xFFFF) >= 0xFFFE
}

/// Checks a value text. `enum_values` is the list of an `enum:list` type.
/// `None` means that the text does not fit the type.
pub fn check(ty: TypeName, text: &str, enum_values: Option<&[String]>) -> Option<Value> {
    use TypeName::*;
    if text.is_empty() {
        return None;
    }
    let same = |ok: Option<()>| ok.map(|()| Value::Text(text.to_string()));
    let yes = |ok: bool| same(ok.then_some(()));
    match ty {
        Text | Term | Ref => yes(!text.starts_with(' ') && !text.ends_with(' ')),
        Count => count(text).map(Value::Number),
        Number => number(text).map(Value::Number),
        Percent => number(text.strip_suffix('%')?).map(Value::Number),
        Bool => match text {
            "true" => Some(Value::Bool(true)),
            "false" => Some(Value::Bool(false)),
            _ => None,
        },
        Enum => yes(enum_values?.iter().any(|v| v == text)),
        Math => yes(crate::math::parse(text, false).is_ok()),
        Money => money(text),
        Quantity => quantity(text),
        Size => size(text),
        Date => same(date(text)),
        Time => same(time(text)),
        Datetime => same(datetime(text)),
        Month => same(month(text).map(|_| ())),
        Period => {
            let (from, to) = text.split_once('/')?;
            date(from)?;
            date(to)?;
            (from <= to).then(|| Value::Period {
                from: from.into(),
                to: to.into(),
            })
        }
        Duration => duration(text),
        Span => span(text),
        Email => same(email(text)),
        Phone => yes(text.strip_prefix('+').is_some_and(|d| {
            (7..=15).contains(&d.len()) && !d.starts_with('0') && all(d, |b| b.is_ascii_digit())
        })),
        Country => yes(lists().countries.contains(text)),
        Currency => yes(currency_digits(text).is_some()),
        Language => same(language(text)),
        Npwp => yes(fixed_digits(text, 16)),
        Url => same(url(text)),
        Version => same(version(text)),
        Hash => same(hash(text)),
        Ip => yes(ipv4(text).is_some() || ipv6(text).is_some()),
        Cidr => same(cidr(text)),
        Port => small(text, 65535)
            .filter(|&n| n >= 1)
            .and_then(|_| Decimal::parse(text))
            .map(Value::Number),
        Path => same(path(text)),
        Route => same(route(text)),
        Cron => same(cron(text)),
        Regex => yes(is_regex(text)),
        Uuid => yes(text.len() == 36
            && text.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
                }
            })),
        SecretRef => same(secret_ref(text)),
        Id => same(id(text)),
        Evidence => same(evidence(text)),
        Quoted => unquote(text).map(Value::Quoted),
        Null => yes(text == "null"),
        Empty => yes(text == "map" || text == "list"),
    }
}

fn fixed_digits(s: &str, n: usize) -> bool {
    s.len() == n && all(s, |b| b.is_ascii_digit())
}

/// A value of an `enum` list: `1*(alnum / "_" / "-" / ".")`.
pub fn is_enum_value(s: &str) -> bool {
    some(s, |b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}
