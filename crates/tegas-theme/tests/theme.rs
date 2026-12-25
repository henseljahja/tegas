use tegas_core::decimal::Decimal;
use tegas_core::value::TypeName::{self, *};
use tegas_theme::*;

const SPEC: &str = include_str!("../../../spec/SPEC.md");

fn straventa() -> Theme {
    Theme::parse(DEFAULT_THEME, builtin_theme(DEFAULT_THEME).unwrap()).unwrap()
}

/// The example theme of SPEC section 15.
fn example() -> String {
    let section = SPEC.split_once("## 15. Themes").unwrap().1;
    let block = section.split_once("```json\n").unwrap().1;
    block.split_once("\n```").unwrap().0.to_string()
}

fn parse_example(from: &str, to: &str) -> Result<Theme, ThemeError> {
    let text = example();
    assert!(text.contains(from), "{from}");
    Theme::parse("plain@1.0", text.replacen(from, to, 1).as_bytes())
}

fn show(lang: &str, ty: TypeName, raw: &str) -> String {
    straventa().locale(Some(lang)).display(ty, raw).unwrap()
}

#[test]
fn released_theme() {
    let theme = straventa();
    assert!(theme.released);
    assert_eq!(theme.text_font, "Host Grotesk");
    assert_eq!(theme.code_font, "JetBrains Mono");
    assert_eq!(theme.sizes.text.to_string(), "10.5pt");

    let mut changed = builtin_theme(DEFAULT_THEME).unwrap().to_vec();
    changed.push(b'\n');
    let error = Theme::parse(DEFAULT_THEME, &changed).unwrap_err();
    assert!(error.to_string().contains("changed copy"), "{error}");
}

#[test]
fn spec_example_is_a_custom_theme() {
    let theme = parse_example("A4", "A4").unwrap();
    assert!(!theme.released);
    let id = theme.locale(None);
    assert_eq!(id.display(Money, "IDR 1500000").unwrap(), "Rp 1.500.000");
    assert_eq!(
        id.display(Money, "IDR -500000.50").unwrap(),
        "-Rp 500.000,50"
    );
}

#[test]
fn values_in_two_locales() {
    for (ty, raw, id, en) in [
        (Money, "IDR 1250000", "Rp 1.250.000", "Rp 1,250,000"),
        (Money, "IDR 0", "Rp 0", "Rp 0"),
        (Money, "IDR -500000.05", "-Rp 500.000,05", "-Rp 500,000.05"),
        (Money, "USD 1234.50", "USD 1.234,50", "USD 1,234.50"),
        (Money, "JPY 900", "JPY 900", "JPY 900"),
        (Money, "KWD 1.005", "KWD 1,005", "KWD 1.005"),
        (Count, "-1234567", "-1.234.567", "-1,234,567"),
        (Count, "999", "999", "999"),
        (Number, "1234.0005", "1.234,0005", "1,234.0005"),
        (Percent, "2.5%", "2,5%", "2.5%"),
        (Quantity, "1500.25 kg", "1.500,25 kg", "1,500.25 kg"),
        (Size, "1500 MiB", "1.500 MiB", "1,500 MiB"),
        (Date, "2026-01-05", "5 Januari 2026", "5 January 2026"),
        (
            Period,
            "2026-08-01/2026-12-31",
            "1 Agustus 2026 \u{2013} 31 Desember 2026",
            "1 August 2026 \u{2013} 31 December 2026",
        ),
        (Bool, "true", "Ya", "Yes"),
        (Bool, "false", "Tidak", "No"),
        (Span, "1 day", "1 hari", "1 day"),
        (Span, "45 days", "45 hari", "45 days"),
        (Span, "10 working days", "10 hari kerja", "10 working days"),
        (Span, "2 weeks", "2 minggu", "2 weeks"),
        (Span, "3 months", "3 bulan", "3 months"),
        (Span, "2 years", "2 tahun", "2 years"),
        (Span, "1000 days", "1000 hari", "1000 days"),
    ] {
        assert_eq!(show("id", ty, raw), id, "{raw}");
        assert_eq!(show("en", ty, raw), en, "{raw}");
    }
}

#[test]
fn a_hundred_digits_are_kept() {
    let digits = "1".repeat(100);
    let shown = show("id", Number, &format!("{digits}.{digits}"));
    assert_eq!(
        shown.replace('.', "").replace(',', "."),
        format!("{digits}.{digits}")
    );
}

#[test]
fn other_types_are_as_written() {
    for (ty, raw) in [
        (Port, "8080"),
        (Id, "UAT-01"),
        (Version, "1000.2000"),
        (Datetime, "2026-12-31T09:30:00+07:00"),
        (Time, "09:30"),
        (Duration, "1h30m"),
        (Text, "1000000"),
    ] {
        assert_eq!(show("id", ty, raw), raw);
    }
}

#[test]
fn lang_picks_the_locale() {
    let theme = straventa();
    let date = |lang| theme.locale(lang).display(Date, "2026-05-01").unwrap();
    assert_eq!(date(Some("en-GB")), "1 May 2026");
    assert_eq!(date(Some("en")), "1 May 2026");
    assert_eq!(date(Some("fr")), "1 Mei 2026");
    assert_eq!(date(Some("")), "1 Mei 2026");
    assert_eq!(date(None), "1 Mei 2026");
}

#[test]
fn nothing_is_rounded() {
    let theme = straventa();
    let locale = theme.locale(None);
    let amount = |t| Decimal::parse(t).unwrap();
    assert!(matches!(
        locale.money("IDR", &amount("1.005")),
        Err(DisplayError::WouldHide { .. })
    ));
    assert!(matches!(
        locale.money("JPY", &amount("9.5")),
        Err(DisplayError::WouldHide { .. })
    ));
    assert!(matches!(
        locale.money("XYZ", &amount("1")),
        Err(DisplayError::UnknownCurrency(_))
    ));
    assert_eq!(locale.money("IDR", &amount("1.500")).unwrap(), "Rp 1,50");
    for (ty, raw) in [
        (Money, "IDR 1.005"),
        (Money, "IDR 1.5"),
        (Count, "1.5"),
        (Number, "1,5"),
        (Percent, "5"),
        (Quantity, "5"),
        (Date, "2026-02-30"),
        (Date, "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"),
        (Period, "2026-02-01"),
        (Bool, "yes"),
    ] {
        assert!(locale.display(ty, raw).is_err(), "{raw}");
    }
}

#[test]
fn decimals_always() {
    let theme = parse_example("when-needed", "always").unwrap();
    let locale = theme.locale(None);
    assert_eq!(locale.display(Money, "IDR 5").unwrap(), "Rp 5,00");
    assert_eq!(locale.display(Money, "JPY 5").unwrap(), "JPY 5");
}

#[test]
fn a_theme_cannot_hide_or_relabel() {
    for (from, to) in [
        // Values.
        ("\"-{money}\"", "\"{money}\""),
        ("\"-{money}\"", "\" {money}\""),
        ("{symbol} {amount}", "{amount}"),
        ("{symbol} {amount}", "{symbol} 1{amount}"),
        ("{symbol} {amount}", "{symbol} {amount} juta"),
        ("\"Rp\"", "\"$\""),
        ("\"Rp\"", "\"\""),
        ("\"Rp\"", "\"USD\""),
        ("\"group\": \".\"", "\"group\": \"1\""),
        ("\"decimal\": \",\"", "\"decimal\": \".\""),
        ("{d} {month} {yyyy}", "{d} {month}"),
        ("{d} {month} {yyyy}", "{d} {month} 1{yyyy}"),
        ("{d} {month} {yyyy}", "{dd}{mm}{yyyy}"),
        ("{d} {month} {yyyy}", "{d} {month} {yyyy} {d}"),
        ("\"Januari\", \"Februari\"", "\"Februari\", \"Januari\""),
        ("\"true\": \"Ya\"", "\"true\": \"Tidak\""),
        // Looks.
        ("\"text\": \"#1f2429\"", "\"text\": \"#ffffff\""),
        ("\"muted\": \"#5b6670\"", "\"muted\": \"#eeeeee\""),
        ("\"background\": \"#ffffff\"", "\"background\": \"#1f2429\""),
        ("\"text\": \"10.5 pt\"", "\"text\": \"0 pt\""),
        ("\"text\": \"10.5 pt\"", "\"text\": \"2 mm\""),
        ("\"title\": \"22 pt\"", "\"title\": \"73 pt\""),
        ("\"left\": \"20 mm\"", "\"left\": \"51 mm\""),
        ("\"left\": \"20 mm\"", "\"left\": \"-1 mm\""),
        ("\"1.45\"", "\"0\""),
    ] {
        assert!(parse_example(from, to).is_err(), "{to}");
    }
}

#[test]
fn a_bad_file_is_an_error() {
    for (from, to) in [
        ("\"title\": \"Plain\",", ""),
        (
            "\"title\": \"Plain\",",
            "\"title\": \"Plain\", \"hide\": [],",
        ),
        (
            "\"title\": \"Plain\",",
            "\"title\": \"Plain\", \"title\": \"Plain\",",
        ),
        ("\"theme-format\": 1", "\"theme-format\": 2"),
        ("\"name\": \"plain\"", "\"name\": \"other\""),
        ("Host Grotesk", "Comic Sans"),
        ("\"A4\"", "\"A3\""),
        ("\"10.5 pt\"", "10.5"),
        ("\"10.5 pt\"", "\"10.50 pt\""),
        ("#1f2429", "#1F2429"),
        ("#1f2429", "#\u{e9}\u{e9}\u{e9}"),
        ("[\"16 pt\", ", "["),
        ("\"default-locale\": \"id\"", "\"default-locale\": \"en\""),
        ("\"id\": {", "\"Indonesia\": {"),
    ] {
        assert!(parse_example(from, to).is_err(), "{to}");
    }
    assert!(Theme::parse("plain@1.0", b"\xff").is_err());
    assert!(Theme::parse("plain@1.0", &vec![b' '; MAX_THEME_BYTES + 1]).is_err());
    assert!(Theme::parse("plain@1.0", "[".repeat(60000).as_bytes()).is_err());
    let text = example();
    for end in (0..text.len()).filter(|&i| text.is_char_boundary(i)) {
        assert!(Theme::parse("plain@1.0", &text.as_bytes()[..end]).is_err());
    }
}

#[test]
fn fonts_come_with_their_licences() {
    for family in FONTS {
        assert!(family.licence.contains("SIL OPEN FONT LICENSE"));
        for file in family.files {
            assert_eq!(
                file.bytes.get(..4),
                Some(&[0, 1, 0, 0][..]),
                "{}",
                file.file
            );
        }
    }
    assert!(font_family("Host Grotesk").is_some());
    assert!(font_family("Arial").is_none());
}
