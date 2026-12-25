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
mod theme;

pub use display::{DisplayError, Locale};
pub use fonts::{font_family, FontFamily, FontFile, FONTS, MATHS};
pub use theme::{
    Color, Colors, Length, Margin, PageSize, Sizes, Theme, ThemeError, Unit, MAX_THEME_BYTES,
};

/// The theme of a document that names none.
pub const DEFAULT_THEME: &str = "straventa@1.0";

/// The released themes: `name@version` and the bytes of the file.
pub const BUILTIN_THEMES: &[(&str, &[u8])] = &[(
    DEFAULT_THEME,
    include_bytes!("../../../themes/straventa@1.0.json"),
)];

/// The bytes of a released theme.
pub fn builtin_theme(id: &str) -> Option<&'static [u8]> {
    BUILTIN_THEMES.iter().find(|t| t.0 == id).map(|t| t.1)
}
