//! The colours used for output. A theme guarantees that text can be seen; WCAG
//! AA asks for more, so a colour that falls short is replaced by black or white.

use crate::Theme;

/// The colours of a theme as they are printed, each as `#rrggbb`.
pub struct Palette {
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub line: String,
    pub fill: String,
    pub background: String,
}

/// The relative luminance of `#rrggbb` (WCAG 2).
fn luminance(color: &str) -> f64 {
    let rgb = u32::from_str_radix(color.get(1..).unwrap_or(""), 16).unwrap_or(0);
    let part = |shift: u32| {
        let c = f64::from((rgb >> shift) & 255) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever is seen better on `behind`.
fn extreme(behind: &str) -> String {
    if contrast("#000000", behind) >= contrast("#ffffff", behind) {
        "#000000".into()
    } else {
        "#ffffff".into()
    }
}

impl Palette {
    pub fn of(theme: &Theme) -> Palette {
        let colors = &theme.colors;
        let background = colors.background.as_str().to_string();
        let strongest = extreme(&background);
        let mut fill = colors.fill.as_str().to_string();
        if contrast(&strongest, &fill) < 4.5 {
            fill = background.clone();
        }
        let seen = |color: &str| {
            if contrast(color, &background) >= 4.5 && contrast(color, &fill) >= 4.5 {
                color.to_string()
            } else {
                strongest.clone()
            }
        };
        Palette {
            text: seen(colors.text.as_str()),
            muted: seen(colors.muted.as_str()),
            accent: seen(colors.accent.as_str()),
            line: colors.line.as_str().to_string(),
            fill,
            background,
        }
    }
}
