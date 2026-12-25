//! Reading and checking a theme file.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use sha2::{Digest, Sha256};
use tegas_core::decimal::Decimal;
use tegas_core::json::{self, Json};
use tegas_core::value::{self, TypeName};

use crate::display::Locale;
use crate::fonts::{font_family, FONTS};

/// The largest theme file that is read.
pub const MAX_THEME_BYTES: usize = 65536;

/// The released themes that this program knows, by file name.
const RELEASED: &str = include_str!("../../../themes/SHA256SUMS");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSize {
    A4,
    A5,
    Letter,
    Legal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Mm,
    Pt,
}

/// An exact length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Length {
    pub number: Decimal,
    pub unit: Unit,
}

/// Writes it without a space, such as `10.5pt`, as Typst and CSS read it.
impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = match self.unit {
            Unit::Mm => "mm",
            Unit::Pt => "pt",
        };
        write!(f, "{}{unit}", self.number)
    }
}

impl Length {
    /// The length times 127, in points, so that both units are exact.
    fn scaled(&self) -> Decimal {
        let by = match self.unit {
            Unit::Mm => "360",
            Unit::Pt => "127",
        };
        self.number.mul(&whole(by))
    }
}

fn whole(text: &str) -> Decimal {
    Decimal::parse(text).unwrap_or_default()
}

/// A colour as `#` and six lower-case hex digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Color(String);

impl Color {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The luma times 1000.
    fn luma(&self) -> u32 {
        let rgb = u32::from_str_radix(&self.0[1..], 16).unwrap_or(0);
        299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Margin {
    pub top: Length,
    pub right: Length,
    pub bottom: Length,
    pub left: Length,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub text: Length,
    pub code: Length,
    pub table: Length,
    pub title: Length,
    /// For heading levels 2 to 6.
    pub headings: [Length; 5],
    /// The page foot.
    pub footer: Length,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colors {
    pub text: Color,
    pub muted: Color,
    pub line: Color,
    pub fill: Color,
    pub accent: Color,
    pub background: Color,
}

/// A closed list of names for one layout choice. The first is the default.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $word:literal),+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name {
            #[default]
            $($variant),+
        }

        impl $name {
            /// Every value, the default first.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The word a theme file uses.
            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $word),+
                }
            }
        }
    };
}

choice!(
    /// The form of the title block.
    Title { Plain = "plain", Band = "band", Centered = "centered", Side = "side", Cover = "cover" }
);
choice!(
    /// The form of the front matter facts.
    Facts { List = "list", Form = "form", Columns = "columns" }
);
choice!(
    /// The form of level 2 headings.
    Headings {
        Plain = "plain",
        Ruled = "ruled",
        Marker = "marker",
        Band = "band",
        Centered = "centered",
        Hanging = "hanging"
    }
);
choice!(
    /// The lines and fills of tables.
    Tables { Rows = "rows", Grid = "grid", Open = "open", Stripes = "stripes" }
);
choice!(
    /// Page furniture on every page.
    Edge { None = "none", Top = "top", Side = "side", Frame = "frame" }
);
choice!(
    /// The form of the page foot.
    Footer { Split = "split", Ruled = "ruled", Centered = "centered" }
);
choice!(
    /// What a table that is too wide does first.
    Wide { Shrink = "shrink", Turn = "turn" }
);

/// Where things stand, and which lines and colours are behind them (SPEC 15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub title: Title,
    pub facts: Facts,
    pub headings: Headings,
    pub tables: Tables,
    pub edge: Edge,
    pub footer: Footer,
    pub wide: Wide,
}

/// A theme that passed every rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub version: String,
    pub title: String,
    pub page_size: PageSize,
    pub margin: Margin,
    /// The name of a built-in family, for [`crate::font_family`].
    pub text_font: String,
    pub code_font: String,
    /// The font of the title and the headings.
    pub heading_font: String,
    pub layout: Layout,
    pub sizes: Sizes,
    pub line_height: Decimal,
    pub colors: Colors,
    locales: BTreeMap<String, Locale>,
    default_locale: String,
    /// True if the program knows these bytes as a released theme. Show any
    /// other theme as "custom".
    pub released: bool,
}

/// Why a theme file is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeError(String);

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ThemeError {}

type Result<T> = std::result::Result<T, ThemeError>;

fn wrong<T>(at: &str, what: &str) -> Result<T> {
    Err(ThemeError(format!("{at}: {what}")))
}

/// The members of an object, after checking that none is missing or unknown.
fn object<'a>(
    json: &'a Json,
    at: &str,
    needed: &[&str],
    optional: &[&str],
) -> Result<&'a [(String, Json)]> {
    let Json::Object(all) = json else {
        return wrong(at, "Write an object");
    };
    for (name, _) in all {
        if !needed.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
            return wrong(at, &format!("Remove the unknown member `{name}`"));
        }
    }
    for name in needed {
        if json.get(name).is_none() {
            return wrong(at, &format!("Add the member `{name}`"));
        }
    }
    Ok(all)
}

fn member<'a>(json: &'a Json, name: &str) -> Result<&'a Json> {
    match json.get(name) {
        Some(found) => Ok(found),
        None => wrong(name, "Add this member"),
    }
}

fn string<'a>(json: &'a Json, at: &str) -> Result<&'a str> {
    match json.as_str() {
        Some(text) => Ok(text),
        None => wrong(at, "Write a text in quotes"),
    }
}

fn text<'a>(json: &'a Json, name: &str) -> Result<&'a str> {
    string(member(json, name)?, name)
}

/// A length that is not negative.
fn length(json: &Json, at: &str) -> Result<Length> {
    let text = string(json, at)?;
    let parts = text.split_once(' ').and_then(|(n, unit)| {
        let unit = match unit {
            "mm" => Unit::Mm,
            "pt" => Unit::Pt,
            _ => return None,
        };
        let number = value::number(n).filter(|n| !n.is_negative())?;
        Some(Length { number, unit })
    });
    match parts {
        Some(length) => Ok(length),
        None => wrong(at, "Write a length such as \"10.5 pt\" or \"25 mm\""),
    }
}

fn margin(json: &Json, name: &str) -> Result<Length> {
    let at = format!("page.margin.{name}");
    let found = length(member(json, name)?, &at)?;
    let most = Length {
        number: whole("50"),
        unit: Unit::Mm,
    };
    if found.scaled() > most.scaled() {
        return wrong(
            &at,
            "Use a margin of at most 50 mm, so content stays on the page",
        );
    }
    Ok(found)
}

fn size(json: &Json, at: &str) -> Result<Length> {
    let found = length(json, at)?;
    let points = |n| Length {
        number: whole(n),
        unit: Unit::Pt,
    };
    if found.scaled() < points("6").scaled() || found.scaled() > points("72").scaled() {
        return wrong(at, "Use a size from 6 pt to 72 pt, so text can be read");
    }
    Ok(found)
}

fn color(json: &Json, name: &str) -> Result<Color> {
    let at = format!("colors.{name}");
    let text = string(member(json, name)?, &at)?;
    let right = text.strip_prefix('#').is_some_and(|hex| {
        hex.len() == 6
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    });
    if !right {
        return wrong(
            &at,
            "Write # and six lower-case hex digits, such as \"#1f2429\"",
        );
    }
    Ok(Color(text.to_string()))
}

fn colors(json: &Json) -> Result<Colors> {
    object(
        json,
        "colors",
        &["text", "muted", "line", "fill", "accent", "background"],
        &[],
    )?;
    let out = Colors {
        text: color(json, "text")?,
        muted: color(json, "muted")?,
        line: color(json, "line")?,
        fill: color(json, "fill")?,
        accent: color(json, "accent")?,
        background: color(json, "background")?,
    };
    for (name, front) in [
        ("text", &out.text),
        ("muted", &out.muted),
        ("accent", &out.accent),
    ] {
        for (behind_name, behind) in [("background", &out.background), ("fill", &out.fill)] {
            if front.luma().abs_diff(behind.luma()) < 100_000 {
                return wrong(
                    &format!("colors.{name}"),
                    &format!("This is too close to `{behind_name}` to be read. Use a darker or lighter colour"),
                );
            }
        }
    }
    Ok(out)
}

fn layout(json: Option<&Json>) -> Result<Layout> {
    let mut out = Layout::default();
    let Some(json) = json else {
        return Ok(out);
    };
    let names = [
        "title", "facts", "headings", "tables", "edge", "footer", "wide",
    ];
    object(json, "layout", &[], &names)?;
    macro_rules! read {
        ($member:ident, $type:ident) => {
            if let Some(found) = json.get(stringify!($member)) {
                let at = concat!("layout.", stringify!($member));
                let word = string(found, at)?;
                let Some(value) = $type::ALL.iter().find(|v| v.name() == word) else {
                    let all: Vec<_> = $type::ALL.iter().map(|v| v.name()).collect();
                    return wrong(at, &format!("Use one of {}", all.join(", ")));
                };
                out.$member = *value;
            }
        };
    }
    read!(title, Title);
    read!(facts, Facts);
    read!(headings, Headings);
    read!(tables, Tables);
    read!(edge, Edge);
    read!(footer, Footer);
    read!(wide, Wide);
    Ok(out)
}

/// Page furniture lies in the margins, so it needs room there.
fn room_for(edge: Edge, margin: &Margin) -> Result<()> {
    let Margin {
        top,
        right,
        bottom,
        left,
    } = margin;
    let least: &[(&str, &Length, &str)] = match edge {
        Edge::None => &[],
        Edge::Top => &[("top", top, "12")],
        Edge::Side => &[("left", left, "15")],
        Edge::Frame => &[
            ("top", top, "14"),
            ("right", right, "14"),
            ("bottom", bottom, "20"),
            ("left", left, "14"),
        ],
    };
    for (name, found, mm) in least {
        let needed = Length {
            number: whole(mm),
            unit: Unit::Mm,
        };
        if found.scaled() < needed.scaled() {
            return wrong(
                &format!("page.margin.{name}"),
                &format!(
                    "The page edge `{}` needs a margin of at least {mm} mm",
                    edge.name()
                ),
            );
        }
    }
    Ok(())
}

/// The symbols a theme may give a currency, besides its code.
fn symbols_of(code: &str) -> &'static [&'static str] {
    match code {
        "IDR" => &["Rp"],
        "USD" => &["$", "US$"],
        "EUR" => &["€"],
        "GBP" => &["£"],
        "JPY" => &["¥", "JP¥"],
        "CNY" => &["CN¥"],
        "SGD" => &["S$"],
        "MYR" => &["RM"],
        "AUD" => &["A$"],
        "NZD" => &["NZ$"],
        "HKD" => &["HK$"],
        "INR" => &["₹"],
        "KRW" => &["₩"],
        "THB" => &["฿"],
        "PHP" => &["₱"],
        "VND" => &["₫"],
        _ => &[],
    }
}

/// The only month names of the languages that the spec fixes.
fn month_names(language: &str) -> Option<[&'static str; 12]> {
    match language {
        "id" => Some([
            "Januari",
            "Februari",
            "Maret",
            "April",
            "Mei",
            "Juni",
            "Juli",
            "Agustus",
            "September",
            "Oktober",
            "November",
            "Desember",
        ]),
        "en" => Some([
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ]),
        _ => None,
    }
}

/// A word that is printed for a value: not empty, no digits, no spaces at the
/// ends and no hidden characters.
fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text.trim() == text
        && !text
            .chars()
            .any(|c| c.is_numeric() || c.is_control() || value::is_forbidden(c))
}

fn date_pattern(text: &str) -> bool {
    let separator = |c: char| matches!(c, ' ' | '-' | '/' | '.' | ',');
    let mut rest = text;
    let mut seen = [0; 3];
    let mut separated = true;
    while let Some(c) = rest.chars().next() {
        let found = [
            ("{dd}", 0),
            ("{d}", 0),
            ("{month}", 1),
            ("{mm}", 1),
            ("{yyyy}", 2),
        ]
        .into_iter()
        .find(|p| rest.starts_with(p.0));
        match found {
            Some((name, part)) => {
                if !separated && seen != [0; 3] {
                    return false;
                }
                seen[part] += 1;
                separated = false;
                rest = &rest[name.len()..];
            }
            None if separator(c) => {
                separated = true;
                rest = &rest[c.len_utf8()..];
            }
            None => return false,
        }
    }
    seen == [1; 3]
}

fn locale(tag: &str, json: &Json) -> Result<Locale> {
    let at = |name: &str| format!("locales.{tag}.{name}");
    object(
        json,
        &format!("locales.{tag}"),
        &[
            "group",
            "decimal",
            "money",
            "negative",
            "money-decimals",
            "date",
            "months",
        ],
        &["symbols", "bool"],
    )?;
    let get = |name: &str| string(member(json, name)?, &at(name));
    let language = tag.split('-').next().unwrap_or(tag);

    let group = get("group")?;
    if !matches!(
        group,
        "" | "." | "," | "'" | " " | "\u{a0}" | "\u{2009}" | "\u{202f}"
    ) {
        return wrong(
            &at("group"),
            "Use \".\", \",\", \"'\", a space or an empty text",
        );
    }
    let decimal = match get("decimal")? {
        "." if group != "." => '.',
        "," if group != "," => ',',
        _ => {
            return wrong(
                &at("decimal"),
                "Use \".\" or \",\", and not the same as `group`",
            )
        }
    };
    let money = get("money")?;
    let spaces = |c: char| matches!(c, ' ' | '\u{a0}' | '\u{202f}');
    let between = money
        .replacen("{symbol}", "", 1)
        .replacen("{amount}", "", 1);
    if !money.contains("{symbol}") || !money.contains("{amount}") || !between.chars().all(spaces) {
        return wrong(
            &at("money"),
            "Write {symbol} and {amount} once each, with only spaces around them",
        );
    }
    let negative = get("negative")?;
    if !matches!(negative, "-{money}" | "\u{2212}{money}" | "({money})") {
        return wrong(
            &at("negative"),
            "Write \"-{money}\", \"({money})\" or a minus sign (U+2212) and {money}, so the sign is seen",
        );
    }
    let always_decimals = match get("money-decimals")? {
        "always" => true,
        "when-needed" => false,
        _ => return wrong(&at("money-decimals"), "Write \"when-needed\" or \"always\""),
    };

    let mut symbols = BTreeMap::new();
    if let Some(found) = json.get("symbols") {
        let Json::Object(all) = found else {
            return wrong(&at("symbols"), "Write an object");
        };
        for (code, symbol) in all {
            let place = at(&format!("symbols.{code}"));
            if value::currency_digits(code).is_none() {
                return wrong(&place, "This is not a currency code");
            }
            let symbol = string(symbol, &place)?;
            if symbol != code && !symbols_of(code).contains(&symbol) {
                return wrong(
                    &place,
                    "Use the currency code or a symbol that SPEC section 15 lists for it",
                );
            }
            symbols.insert(code.clone(), symbol.to_string());
        }
    }

    let date = get("date")?;
    if !date_pattern(date) {
        return wrong(
            &at("date"),
            "Write the day, month and year once each, with space - / . or , between them",
        );
    }
    let months = match member(json, "months")? {
        Json::Array(items) => items
            .iter()
            .map(|m| m.as_str().filter(|m| is_word(m)).map(String::from))
            .collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let months = months.filter(|m| {
        m.len() == 12
            && m.iter().collect::<HashSet<_>>().len() == 12
            && month_names(language).is_none_or(|names| m.iter().eq(names.iter()))
    });
    let Some(months) = months else {
        return wrong(
            &at("months"),
            "Write the twelve month names in order. For `id` and `en`, use the full names",
        );
    };

    let (mut yes, mut no) = ("true".to_string(), "false".to_string());
    if let Some(found) = json.get("bool") {
        let place = at("bool");
        object(found, &place, &["true", "false"], &[])?;
        yes = string(member(found, "true")?, &place)?.to_string();
        no = string(member(found, "false")?, &place)?.to_string();
        let pair = (yes.as_str(), no.as_str());
        let fits = match language {
            "id" => matches!(pair, ("Ya", "Tidak") | ("true", "false")),
            "en" => matches!(pair, ("Yes", "No") | ("true", "false")),
            _ => is_word(&yes) && is_word(&no) && yes != no && pair != ("false", "true"),
        };
        if !fits {
            return wrong(
                &place,
                "Write two different words that keep the meaning: Ya and Tidak, Yes and No",
            );
        }
    }

    Ok(Locale {
        group: group.to_string(),
        decimal,
        money: money.to_string(),
        negative: negative.to_string(),
        always_decimals,
        symbols,
        date: date.to_string(),
        months,
        yes,
        no,
        indonesian: language == "id",
    })
}

fn released_hash(file: &str) -> Option<&'static str> {
    RELEASED.lines().find_map(|line| {
        let (hash, name) = line.split_once("  ")?;
        (name == file).then_some(hash)
    })
}

/// True if the file says a `theme-format` that is higher than this program
/// reads. Such a theme is not wrong, it is newer (SEAL 12.1).
pub fn newer_format(bytes: &[u8]) -> bool {
    let json = std::str::from_utf8(bytes)
        .ok()
        .filter(|_| bytes.len() <= MAX_THEME_BYTES)
        .and_then(|source| json::parse(source, 64).ok());
    matches!(
        json.as_ref().and_then(|j| j.get("theme-format")),
        Some(Json::Number(n)) if n.bytes().all(|b| b.is_ascii_digit()) && n != "0" && n != "1"
    )
}

impl Theme {
    /// Reads the bytes of the theme `name@version`.
    pub fn parse(id: &str, bytes: &[u8]) -> Result<Theme> {
        if bytes.len() > MAX_THEME_BYTES {
            return wrong(id, "The theme file is larger than 65536 bytes");
        }
        let released = match released_hash(&format!("{id}.json")) {
            Some(hash) => {
                let found: String = Sha256::digest(bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                if found != hash {
                    return wrong(
                        id,
                        "This is a changed copy of a released theme. Use the released file or another name",
                    );
                }
                true
            }
            None => false,
        };
        let Ok(source) = std::str::from_utf8(bytes) else {
            return wrong(id, "The theme file is not UTF-8");
        };
        let json = match json::parse(source, 8) {
            Ok(json) => json,
            Err(why) => return wrong(id, &format!("The theme file is not right JSON: {why}")),
        };
        let mut theme = Theme::from_json(&json)?;
        if format!("{}@{}", theme.name, theme.version) != id {
            return wrong(id, "The name or version is not that of the file");
        }
        theme.released = released;
        Ok(theme)
    }

    fn from_json(json: &Json) -> Result<Theme> {
        object(
            json,
            "theme",
            &[
                "theme-format",
                "name",
                "version",
                "title",
                "page",
                "fonts",
                "sizes",
                "line-height",
                "colors",
                "locales",
                "default-locale",
            ],
            &["layout"],
        )?;
        if !matches!(member(json, "theme-format")?, Json::Number(n) if n == "1") {
            return wrong("theme-format", "This program reads theme format 1 only");
        }
        let name = text(json, "name")?;
        if !value::is_slug(name) {
            return wrong("name", "Use lower-case letters, digits and `-`");
        }
        let version = text(json, "version")?;
        if !version
            .split_once('.')
            .is_some_and(|(a, b)| value::is_int(a) && value::is_int(b))
        {
            return wrong("version", "Write it like 1.0");
        }
        let title = text(json, "title")?;
        if title.is_empty() {
            return wrong("title", "Write a title");
        }

        let page = member(json, "page")?;
        object(page, "page", &["size", "margin"], &[])?;
        let page_size = match text(page, "size")? {
            "A4" => PageSize::A4,
            "A5" => PageSize::A5,
            "Letter" => PageSize::Letter,
            "Legal" => PageSize::Legal,
            _ => return wrong("page.size", "Use A4, A5, Letter or Legal"),
        };
        let sides = member(page, "margin")?;
        object(
            sides,
            "page.margin",
            &["top", "right", "bottom", "left"],
            &[],
        )?;

        let fonts = member(json, "fonts")?;
        object(fonts, "fonts", &["text", "code"], &["headings"])?;
        let font = |name: &str| {
            let found = text(fonts, name)?;
            match font_family(found) {
                Some(family) => Ok(family.name.to_string()),
                None => {
                    let all: Vec<_> = FONTS.iter().map(|f| f.name).collect();
                    wrong(
                        &format!("fonts.{name}"),
                        &format!(
                            "The font `{found}` is not built in. Use one of {}",
                            all.join(", ")
                        ),
                    )
                }
            }
        };

        let sizes = member(json, "sizes")?;
        object(
            sizes,
            "sizes",
            &["text", "code", "table", "title", "headings"],
            &["footer"],
        )?;
        let one = |name: &str| size(member(sizes, name)?, &format!("sizes.{name}"));
        let headings = match member(sizes, "headings")? {
            Json::Array(items) => items
                .iter()
                .map(|i| size(i, "sizes.headings"))
                .collect::<Result<Vec<_>>>()?,
            _ => Vec::new(),
        };
        let Ok(headings) = <[Length; 5]>::try_from(headings) else {
            return wrong("sizes.headings", "Write five sizes, for levels 2 to 6");
        };

        let line_height = value::number(text(json, "line-height")?)
            .filter(|n| *n >= whole("1") && *n <= whole("3"));
        let Some(line_height) = line_height else {
            return wrong(
                "line-height",
                "Write a number from 1 to 3, such as \"1.45\"",
            );
        };

        let Json::Object(all) = member(json, "locales")? else {
            return wrong("locales", "Write an object");
        };
        let mut locales = BTreeMap::new();
        for (tag, found) in all {
            if value::check(TypeName::Language, tag, None).is_none() {
                return wrong(
                    &format!("locales.{tag}"),
                    "Name a locale with a language tag such as id or en-GB",
                );
            }
            locales.insert(tag.clone(), locale(tag, found)?);
        }
        let default_locale = text(json, "default-locale")?;
        if !locales.contains_key(default_locale) {
            return wrong("default-locale", "Name one of the locales of this theme");
        }

        let margin = Margin {
            top: margin(sides, "top")?,
            right: margin(sides, "right")?,
            bottom: margin(sides, "bottom")?,
            left: margin(sides, "left")?,
        };
        let layout = layout(json.get("layout"))?;
        room_for(layout.edge, &margin)?;
        let text_font = font("text")?;
        let heading_font = match fonts.get("headings") {
            Some(_) => font("headings")?,
            None => text_font.clone(),
        };
        let footer = match sizes.get("footer") {
            Some(found) => size(found, "sizes.footer")?,
            None => Length {
                number: whole("8"),
                unit: Unit::Pt,
            },
        };

        Ok(Theme {
            name: name.to_string(),
            version: version.to_string(),
            title: title.to_string(),
            page_size,
            margin,
            text_font,
            code_font: font("code")?,
            heading_font,
            layout,
            sizes: Sizes {
                text: one("text")?,
                code: one("code")?,
                table: one("table")?,
                title: one("title")?,
                headings,
                footer,
            },
            line_height,
            colors: colors(member(json, "colors")?)?,
            locales,
            default_locale: default_locale.to_string(),
            released: false,
        })
    }

    /// The layout for a document with this title and these labels and values
    /// of its front matter. A form that may not run over a page is not used for
    /// a long title or much front matter.
    pub fn layout_for(&self, title: &str, facts: &[(String, String)]) -> Layout {
        let mut layout = self.layout;
        let much: usize = facts
            .iter()
            .map(|(label, value)| label.chars().count() + value.chars().count())
            .sum();
        if title.chars().count() > 120 || much > 600 {
            layout.title = Title::Plain;
            layout.facts = Facts::List;
        } else if facts.is_empty() && layout.title == Title::Side {
            layout.title = Title::Plain;
        }
        layout
    }

    /// The tag of the locale used for a document without a `lang`.
    pub fn default_locale(&self) -> &str {
        &self.default_locale
    }

    /// The locale for a document's `lang`: the same tag, else its language
    /// part, else the default locale.
    pub fn locale(&self, lang: Option<&str>) -> &Locale {
        lang.and_then(|tag| {
            self.locales
                .get(tag)
                .or_else(|| self.locales.get(tag.split('-').next()?))
        })
        // `parse` checked that the default locale is there.
        .unwrap_or_else(|| &self.locales[&self.default_locale])
    }
}
