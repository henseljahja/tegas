//! The pictures of the styles that the editor and the web site show are those of
//! the PDF this code makes (`scripts/theme-pictures.sh`).

use sha2::{Digest, Sha256};
use tegas_render::{Attachments, SignaturePage, Stamp};
use tegas_theme::{BUILTIN_THEMES, DEFAULT_THEME};

#[path = "common/cases.rs"]
mod cases;
#[path = "common/outputs.rs"]
mod outputs;

#[test]
fn each_style_has_a_picture_of_its_own_pdf() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/public/styles");
    let sums = std::fs::read_to_string(format!("{folder}/SHA256SUMS")).unwrap();
    assert_eq!(sums.lines().count(), BUILTIN_THEMES.len());
    for (id, _) in BUILTIN_THEMES {
        let style = id.split('@').next().unwrap();
        let sample = cases::SAMPLES[0].0;
        let name = if *id == DEFAULT_THEME {
            format!("{sample}.pdf")
        } else {
            format!("{style}-{sample}.pdf")
        };
        let index = (0..outputs::COUNT)
            .find(|i| outputs::name(*i) == name)
            .unwrap();
        let hash: String = Sha256::digest(outputs::output(index).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(
            sums.lines().any(|line| line == format!("{hash}  {name}")),
            "{id} gives another PDF than its picture shows: run scripts/theme-pictures.sh"
        );

        // 240 by 339 pixels with a palette of at most 32 colours.
        let png = std::fs::read(format!("{folder}/{style}.png")).unwrap();
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((number(16), number(20), png[25]), (240, 339, 3), "{id}");
        let palette = png.windows(4).position(|w| w == b"PLTE").unwrap();
        assert!(number(palette - 4) <= 32 * 3, "{id}");
    }
}
