//! Theme files and value display (SPEC section 15). `spec/SPEC.md` is the authority.
//!
//! A theme says how a document looks. It never hides, replaces or relabels
//! content. This crate reads no files, network, clock or environment.
//!
//! ```
//! use tegas_core::value::TypeName;
//! let bytes = tegas_theme::builtin_theme(tegas_theme::DEFAULT_THEME).unwrap();
//! let theme = tegas_theme::Theme::parse(tegas_theme::DEFAULT_THEME, bytes).unwrap();
//! let shown = theme.locale(Some("id")).display(TypeName::Money, "IDR 1250000");
//! assert_eq!(shown.unwrap(), "Rp 1.250.000");
//! ```

#![forbid(unsafe_code)]

mod display;
mod fonts;
mod palette;
mod theme;

pub use display::{DisplayError, Locale};
pub use fonts::{font_family, FontFamily, FontFile, FONTS, FONT_SUMS, MATHS};
pub use palette::Palette;
pub use theme::{
    newer_format, Color, Colors, Edge, Facts, Footer, Headings, Layout, Length, Margin, PageSize,
    Sizes, Tables, Theme, ThemeError, Title, Unit, Wide, MAX_THEME_BYTES,
};

/// The theme of a document that names none.
pub const DEFAULT_THEME: &str = "straventa@1.0";

macro_rules! released {
    ($id:literal) => {
        (
            $id,
            include_bytes!(concat!("../../../themes/", $id, ".json")) as &[u8],
        )
    };
}

/// The released themes: `name@version` and the bytes of the file. The default
/// one is first.
pub const BUILTIN_THEMES: &[(&str, &[u8])] = &[
    released!("straventa@1.0"),
    released!("bold@1.0"),
    released!("form@1.0"),
    released!("formal@1.0"),
    released!("grid@1.0"),
    released!("guide@1.0"),
    released!("ink-saver@1.0"),
    released!("large-print@1.0"),
    released!("paper@1.0"),
    released!("report@1.0"),
    released!("technical@1.0"),
];

/// The bytes of a released theme.
pub fn builtin_theme(id: &str) -> Option<&'static [u8]> {
    BUILTIN_THEMES.iter().find(|t| t.0 == id).map(|t| t.1)
}
