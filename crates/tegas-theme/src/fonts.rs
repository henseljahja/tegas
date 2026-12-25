//! The built-in fonts. All families are under the SIL Open Font License 1.1.
//! The source is in `docs/decisions/0001-pdf-engine.md`.

/// One font file.
#[derive(Clone, Copy, Debug)]
pub struct FontFile {
    pub file: &'static str,
    pub italic: bool,
    pub bytes: &'static [u8],
}

/// A font family with its licence. Its files are variable in weight.
#[derive(Clone, Copy, Debug)]
pub struct FontFamily {
    /// The name a theme uses.
    pub name: &'static str,
    /// The licence text and copyright line. Ship it with the fonts.
    pub licence: &'static str,
    /// Empty for a family that this build leaves out (see the feature
    /// `more-fonts`).
    pub files: &'static [FontFile],
}

macro_rules! file {
    ($name:literal, $italic:literal) => {
        FontFile {
            file: $name,
            italic: $italic,
            bytes: include_bytes!(concat!("../../../themes/fonts/", $name)),
        }
    };
}

/// The upright and italic file of a family that the feature `more-fonts` adds.
macro_rules! more {
    ($name:literal, $italic:literal) => {{
        #[cfg(feature = "more-fonts")]
        const FILES: &[FontFile] = &[file!($name, false), file!($italic, true)];
        #[cfg(not(feature = "more-fonts"))]
        const FILES: &[FontFile] = &[];
        FILES
    }};
}

/// Every built-in family. There is no italic for the code font.
pub const FONTS: &[FontFamily] = &[
    FontFamily {
        name: "Host Grotesk",
        licence: include_str!("../../../themes/fonts/OFL-HostGrotesk.txt"),
        files: &[
            file!("HostGrotesk.ttf", false),
            file!("HostGrotesk-Italic.ttf", true),
        ],
    },
    FontFamily {
        name: "JetBrains Mono",
        licence: include_str!("../../../themes/fonts/OFL-JetBrainsMono.txt"),
        files: &[file!("JetBrainsMono.ttf", false)],
    },
    FontFamily {
        name: "STIX Two Text",
        licence: include_str!("../../../themes/fonts/OFL-STIXTwoText.txt"),
        files: more!("STIXTwoText.ttf", "STIXTwoText-Italic.ttf"),
    },
    FontFamily {
        name: "Archivo Narrow",
        licence: include_str!("../../../themes/fonts/OFL-ArchivoNarrow.txt"),
        files: more!("ArchivoNarrow.ttf", "ArchivoNarrow-Italic.ttf"),
    },
    FontFamily {
        name: "Atkinson Hyperlegible Next",
        licence: include_str!("../../../themes/fonts/OFL-AtkinsonHyperlegibleNext.txt"),
        files: more!(
            "AtkinsonHyperlegibleNext.ttf",
            "AtkinsonHyperlegibleNext-Italic.ttf"
        ),
    },
];

/// The SHA-256 of each built-in font file, for every build the same.
pub const FONT_SUMS: &str = include_str!("../../../themes/fonts/SHA256SUMS");

/// The maths font, for formulas only (SPEC 7.9). It is not a theme font: an
/// output carries it only when the document has maths. SIL Open Font License 1.1.
pub const MATHS: FontFamily = FontFamily {
    name: "Libertinus Math",
    licence: include_str!("../../../themes/fonts/OFL-LibertinusMath.txt"),
    files: &[file!("LibertinusMath-Regular.otf", false)],
};

/// The built-in family with this name.
pub fn font_family(name: &str) -> Option<&'static FontFamily> {
    FONTS.iter().find(|f| f.name == name)
}
