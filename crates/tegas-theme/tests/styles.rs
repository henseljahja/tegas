//! The layout choices and the released styles.

use sha2::{Digest, Sha256};
use tegas_theme::*;

const SUMS: &str = include_str!("../../../themes/SHA256SUMS");
const BASE: &str = include_str!("../../../themes/straventa@1.0.json");

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn released(id: &str) -> Theme {
    Theme::parse(id, builtin_theme(id).unwrap()).unwrap()
}

/// The default theme under another name, with one change.
fn own(from: &str, to: &str) -> Result<Theme, ThemeError> {
    let text = BASE.replace("\"straventa\"", "\"own\"");
    assert!(text.contains(from), "{from}");
    Theme::parse("own@1.0", text.replacen(from, to, 1).as_bytes())
}

/// With this `layout` member.
fn layout(members: &str) -> Result<Theme, ThemeError> {
    own(
        "\"locales\"",
        &format!("\"layout\": {members}, \"locales\""),
    )
}

#[test]
fn every_released_file_parses_and_is_listed() {
    assert_eq!(BUILTIN_THEMES.len(), 11);
    assert_eq!(SUMS.lines().count(), 11);
    assert_eq!(BUILTIN_THEMES[0].0, DEFAULT_THEME);
    for (id, bytes) in BUILTIN_THEMES {
        assert!(released(id).released, "{id}");
        let line = format!("{}  {id}.json", sha(bytes));
        assert!(SUMS.lines().any(|l| l == line), "{id}");
    }
    assert_eq!(
        sha(BASE.as_bytes()),
        "71956992e6288d14468a63a6cae6e381b94267ce4ba5ac308401fe141ae7e03b"
    );
}

#[test]
fn the_font_files_are_the_listed_ones() {
    let mut checked = 0;
    for file in FONTS.iter().chain([&MATHS]).flat_map(|f| f.files) {
        let line = format!("{}  {}", sha(file.bytes), file.file);
        assert!(FONT_SUMS.lines().any(|l| l == line), "{}", file.file);
        checked += 1;
    }
    // Without the feature `more-fonts`, the other files are not built in.
    assert!(checked >= 4);
}

#[test]
fn every_value_of_every_choice_is_accepted() {
    // A margin that has room for every page edge.
    let room = |theme: String| {
        let text = BASE
            .replace("\"straventa\"", "\"own\"")
            .replace("\"locales\"", &format!("\"layout\": {theme}, \"locales\""));
        let margin = text.split_once("\"margin\": ").unwrap().1;
        let margin = &margin[..=margin.find('}').unwrap()];
        let wide = r#"{ "top": "25 mm", "right": "25 mm", "bottom": "25 mm", "left": "25 mm" }"#;
        Theme::parse("own@1.0", text.replace(margin, wide).as_bytes()).unwrap()
    };
    macro_rules! every {
        ($member:ident, $type:ident) => {
            for value in $type::ALL {
                let json = format!("{{\"{}\": \"{}\"}}", stringify!($member), value.name());
                assert_eq!(room(json).layout.$member, *value);
            }
        };
    }
    every!(title, Title);
    every!(facts, Facts);
    every!(headings, Headings);
    every!(tables, Tables);
    every!(edge, Edge);
    every!(footer, Footer);
    every!(wide, Wide);
}

#[test]
fn an_unknown_member_or_value_is_refused() {
    for wrong in [
        r#"{"colour": "red"}"#,
        r#"{"title": "huge"}"#,
        r#"{"title": "Plain"}"#,
        r#"{"title": 1}"#,
        r#"{"edge": "3 mm"}"#,
        r#"{"facts": null}"#,
        r#"{"headings": ["plain"]}"#,
        r#""band""#,
    ] {
        assert!(layout(wrong).is_err(), "{wrong}");
    }
    assert!(own(
        "\"code\": \"JetBrains Mono\"",
        "\"code\": \"JetBrains Mono\", \"headings\": \"Arial\""
    )
    .is_err());
}

#[test]
fn a_page_edge_needs_room() {
    let base = BASE.replace("\"straventa\"", "\"own\"");
    let margin = base.split_once("\"margin\": ").unwrap().1;
    let margin = &margin[..=margin.find('}').unwrap()];
    let made = |edge: &str, sides: [u32; 4]| {
        let [top, right, bottom, left] = sides;
        let sides = format!(
            r#"{{ "top": "{top} mm", "right": "{right} mm", "bottom": "{bottom} mm", "left": "{left} mm" }}"#
        );
        let text = base.replace(margin, &sides).replace(
            "\"locales\"",
            &format!("\"layout\": {{\"edge\": \"{edge}\"}}, \"locales\""),
        );
        Theme::parse("own@1.0", text.as_bytes()).is_ok()
    };
    assert!(made("none", [0, 0, 0, 0]));
    assert!(made("top", [12, 0, 0, 0]));
    assert!(!made("top", [11, 50, 50, 50]));
    assert!(made("side", [0, 0, 0, 15]));
    assert!(!made("side", [50, 50, 50, 14]));
    assert!(made("frame", [14, 14, 20, 14]));
    for less in [
        [13, 14, 20, 14],
        [14, 13, 20, 14],
        [14, 14, 19, 14],
        [14, 14, 20, 13],
    ] {
        assert!(!made("frame", less), "{less:?}");
    }
}

#[test]
fn a_foot_size_is_from_6_pt() {
    let foot = |size: &str| {
        own(
            "\"code\": \"9.5 pt\"",
            &format!("\"code\": \"9.5 pt\", \"footer\": \"{size}\""),
        )
    };
    assert!(foot("5 pt").is_err());
    assert!(foot("73 pt").is_err());
    assert_eq!(foot("14 pt").unwrap().sizes.footer.to_string(), "14pt");
}

#[test]
fn defaults_written_out_give_the_same_settings() {
    let without = own("A4", "A4").unwrap();
    let text = BASE
        .replace("\"straventa\"", "\"own\"")
        .replace("\"code\": \"JetBrains Mono\"", "\"code\": \"JetBrains Mono\", \"headings\": \"Host Grotesk\"")
        .replace("\"code\": \"9.5 pt\"", "\"code\": \"9.5 pt\", \"footer\": \"8 pt\"")
        .replace(
            "\"locales\"",
            r#""layout": {"title": "plain", "facts": "list", "headings": "plain", "tables": "rows", "edge": "none", "footer": "split", "wide": "shrink"}, "locales""#,
        );
    assert_eq!(Theme::parse("own@1.0", text.as_bytes()).unwrap(), without);
}

#[test]
fn a_higher_theme_format_is_newer() {
    let with = |format: &str| {
        newer_format(
            BASE.replace(
                "\"theme-format\": 1",
                &format!("\"theme-format\": {format}"),
            )
            .as_bytes(),
        )
    };
    assert!(with("2") && with("10") && with("99999999999999999999999"));
    for not in ["1", "0", "-2", "1.5", "\"2\""] {
        assert!(!with(not), "{not}");
    }
    assert!(!newer_format(b"not JSON"));
}

#[test]
fn a_long_title_or_much_front_matter_is_shown_plainly() {
    let cover = released("report@1.0");
    let facts = |n: usize| vec![("Label".to_string(), "v".repeat(n - 5))];
    assert_eq!(cover.layout_for(&"t".repeat(120), &[]).title, Title::Cover);
    assert_eq!(cover.layout_for(&"t".repeat(121), &[]).title, Title::Plain);
    assert_eq!(cover.layout_for("t", &facts(600)).title, Title::Cover);
    assert_eq!(cover.layout_for("t", &facts(601)).title, Title::Plain);
    let columns = released("paper@1.0");
    assert_eq!(columns.layout_for("t", &facts(601)).facts, Facts::List);
    let side = released("grid@1.0");
    assert_eq!(side.layout_for("t", &facts(6)).title, Title::Side);
    assert_eq!(side.layout_for("t", &[]).title, Title::Plain);
}

#[test]
fn every_released_style_has_contrast_and_the_same_locales() {
    let luminance = |color: &str| {
        let rgb = u32::from_str_radix(&color[1..], 16).unwrap();
        let part = |shift: u32| {
            let c = f64::from((rgb >> shift) & 255) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    };
    let ratio = |a: &Color, b: &Color| {
        let (a, b) = (luminance(a.as_str()), luminance(b.as_str()));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    let locales = |bytes: &[u8]| {
        let text = std::str::from_utf8(bytes).unwrap();
        text[text.find("\"locales\"").unwrap()..].to_string()
    };
    for (id, bytes) in BUILTIN_THEMES {
        let c = released(id).colors;
        for front in [&c.text, &c.muted, &c.accent] {
            for behind in [&c.background, &c.fill] {
                assert!(ratio(front, behind) >= 4.5, "{id}: {front:?} on {behind:?}");
            }
        }
        assert_eq!(locales(bytes), locales(BASE.as_bytes()), "{id}");
    }
}
