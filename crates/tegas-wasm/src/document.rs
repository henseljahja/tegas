//! The editor: check, standard form, preview and export of a `.tegas` text.

use std::collections::BTreeMap;

use wasm_bindgen::prelude::wasm_bindgen;

use tegas_core::diag::Severity;
use tegas_core::json::Json;
use tegas_core::{Options, Report};
use tegas_theme::Theme;

use crate::{error, export};

/// `names` is one attached file name on each line.
fn check_with(source: &[u8], names: &str) -> Report {
    let names: Vec<String> = names.lines().map(String::from).collect();
    tegas_core::check(
        source,
        &Options {
            attachments: &names,
            ..Options::default()
        },
    )
}

/// The diagnostics, the blocks that can be exported, the number of errors and
/// the names of the files that the document points at.
#[wasm_bindgen]
pub fn check(source: &[u8], names: &str) -> String {
    let report = check_with(source, names);
    let diagnostics = report.diagnostics.iter().map(|d| d.to_json()).collect();
    let blocks = export::list(&report)
        .into_iter()
        .map(|b| {
            Json::Object(vec![
                ("id".into(), Json::str(b.id)),
                ("title".into(), Json::str(b.title)),
                ("line".into(), Json::num(b.line)),
                (
                    "formats".into(),
                    Json::Array(b.formats.iter().map(|f| Json::str(*f)).collect()),
                ),
            ])
        })
        .collect();
    let files = report.document.iter().flat_map(|d| d.referenced_files());
    Json::Object(vec![
        ("files".into(), Json::Array(files.map(Json::str).collect())),
        ("diagnostics".into(), Json::Array(diagnostics)),
        ("blocks".into(), Json::Array(blocks)),
        (
            "errors".into(),
            Json::num(
                report
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .count(),
            ),
        ),
    ])
    .to_compact()
}

/// The standard form. This makes every safe fix.
#[wasm_bindgen]
pub fn format(source: &[u8]) -> Result<String, String> {
    tegas_core::format(source).map_err(|_| {
        error(
            None,
            "The safe fixes cannot run while a line has a syntax error. Fix that line first.",
        )
    })
}

/// The released styles as a JSON list of `id` and `title`, the default first.
#[wasm_bindgen]
pub fn styles() -> String {
    let all = tegas_theme::BUILTIN_THEMES
        .iter()
        .filter_map(|(id, bytes)| {
            let theme = Theme::parse(id, bytes).ok()?;
            Some(Json::Object(vec![
                ("id".into(), Json::str(*id)),
                ("title".into(), Json::str(theme.title)),
            ]))
        });
    Json::Array(all.collect()).to_compact()
}

const BROKEN_FRONT: &str = "The front matter cannot be read. Fix the lines between the two `---`.";

/// The style a text names, or the default one. An error if the front matter
/// cannot be read.
#[wasm_bindgen]
pub fn style_of(source: &str) -> Result<String, String> {
    let named = tegas_core::front_value_of(source, "theme");
    let named = named.map_err(|_| error(None, BROKEN_FRONT))?;
    Ok(named.unwrap_or_else(|| tegas_theme::DEFAULT_THEME.to_string()))
}

/// The text with `theme: id`. Only that line changes or is added, after `lang`
/// or else `title`. The default style adds no line.
#[wasm_bindgen]
pub fn set_theme(source: &str, id: &str) -> Result<String, String> {
    if tegas_theme::builtin_theme(id).is_none() {
        return Err(error(None, "This page knows only the built-in themes."));
    }
    let broken = |_| error(None, BROKEN_FRONT);
    let named = tegas_core::front_value_of(source, "theme").map_err(broken)?;
    if named.is_none() && id == tegas_theme::DEFAULT_THEME {
        return Ok(source.to_string());
    }
    tegas_core::set_front_value(source, "theme", id, &["lang", "title"]).map_err(broken)
}

/// One HTML page of a document without errors. Images are the attached files.
#[wasm_bindgen]
pub struct Preview {
    names: BTreeMap<String, Vec<u8>>,
}

#[wasm_bindgen]
impl Preview {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Preview {
        Preview {
            names: BTreeMap::new(),
        }
    }

    pub fn attach(&mut self, name: String, bytes: Vec<u8>) {
        self.names.insert(name, bytes);
    }

    pub fn html(&self, source: &[u8]) -> Result<String, String> {
        let (report, theme) = self.open(source)?;
        tegas_render::render_html(&report, &theme, &self.names)
            .map_err(|e| error(None, &e.to_string()))
    }

    /// The fonts of the style of this text that the HTML does not carry, one on
    /// each line. The page loads them, or says that another font is shown.
    pub fn left_out(&self, source: &[u8]) -> Result<String, String> {
        let (_, theme) = self.open(source)?;
        Ok(tegas_render::fonts_left_out(&theme).join("\n"))
    }

    /// The whole document as `md` or `latex`. LaTeX with pictures is a zip of
    /// the .tex file and the pictures.
    pub fn document(&self, source: &[u8], format: &str) -> Result<Vec<u8>, String> {
        let (report, theme) = self.open(source)?;
        let fail = |e: tegas_render::RenderError| error(None, &e.to_string());
        match format {
            "md" => tegas_render::render_markdown(&report, &theme)
                .map(String::into_bytes)
                .map_err(fail),
            "latex" => {
                let made =
                    tegas_render::render_latex(&report, &theme, &self.names).map_err(fail)?;
                if made.files.is_empty() {
                    return Ok(made.tex.into_bytes());
                }
                let mut parts = vec![("document.tex".to_string(), made.tex.into_bytes())];
                parts.extend(made.files);
                tegas_office::zip::write(&parts).map_err(|e| error(None, &e.message))
            }
            _ => Err(error(None, "That format is not known.")),
        }
    }
}

impl Preview {
    fn open(&self, source: &[u8]) -> Result<(Report, Theme), String> {
        let names: Vec<&str> = self.names.keys().map(String::as_str).collect();
        let report = check_with(source, &names.join("\n"));
        let id = report
            .document
            .as_ref()
            .and_then(|d| d.front_value("theme"))
            .unwrap_or(tegas_theme::DEFAULT_THEME);
        let bytes = tegas_theme::builtin_theme(id)
            .ok_or_else(|| error(None, "This page knows only the built-in themes."))?;
        let theme = Theme::parse(id, bytes).map_err(|e| error(None, &e.to_string()))?;
        Ok((report, theme))
    }
}

/// One block as a file. `allow` names accepted losses, one on each line.
#[wasm_bindgen]
pub fn export_block(
    source: &[u8],
    names: &str,
    block: &str,
    format: &str,
    allow: &str,
) -> Result<Vec<u8>, String> {
    let allow: Vec<_> = allow
        .lines()
        .filter_map(tegas_data::Loss::from_name)
        .collect();
    let report = check_with(source, names);
    export::export(source, names, report, block, format, &allow).map_err(|e| error(None, &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "---\nformat: 1\nprofile: blank@1.0\ntitle: T\nlang: en\nextra: kept\n---\n\ntheme: in the body\n";

    fn set(text: &str, id: &str) -> String {
        set_theme(text, id).unwrap()
    }

    #[test]
    fn only_the_theme_line_changes_or_is_added() {
        let formal = set(TEXT, "formal@1.0");
        assert_eq!(
            formal,
            TEXT.replace("lang: en\n", "lang: en\ntheme: formal@1.0\n")
        );
        assert_eq!(style_of(&formal).unwrap(), "formal@1.0");
        // Twice in a row, and back to the default, which then stays written.
        assert_eq!(set(&formal, "formal@1.0"), formal);
        let paper = set(&formal, "paper@1.0");
        assert_eq!(paper, formal.replace("formal@1.0", "paper@1.0"));
        assert_eq!(
            set(&paper, "straventa@1.0"),
            formal.replace("formal@1.0", "straventa@1.0")
        );
    }

    #[test]
    fn the_default_style_adds_no_line() {
        assert_eq!(set(TEXT, "straventa@1.0"), TEXT);
        assert_eq!(style_of(TEXT).unwrap(), "straventa@1.0");
    }

    #[test]
    fn without_lang_the_line_follows_the_title() {
        let text = TEXT.replace("lang: en\n", "");
        assert_eq!(
            set(&text, "bold@1.0"),
            text.replace("title: T\n", "title: T\ntheme: bold@1.0\n")
        );
    }

    #[test]
    fn line_endings_a_byte_order_mark_and_spaces_stay() {
        let text = format!("\u{feff}{}", TEXT.replace('\n', "\r\n"));
        let formal = set(&text, "formal@1.0");
        assert_eq!(
            formal,
            text.replace("lang: en\r\n", "lang: en\r\ntheme: formal@1.0\r\n")
        );
        let spaced = TEXT.replace("lang: en\n", "theme:   office@1.0  \nlang: en\n");
        assert_eq!(style_of(&spaced).unwrap(), "office@1.0");
        assert_eq!(
            set(&spaced, "form@1.0"),
            spaced.replace("office@1.0", "form@1.0")
        );
    }

    #[test]
    fn a_front_matter_that_cannot_be_read_is_not_changed() {
        for text in [
            "",
            "Text\n",
            "---\ntitle: T\n",
            "---\ntitle T\n---\n",
            "---\ntitle: T\ntitle: U\n---\n",
        ] {
            assert!(set_theme(text, "formal@1.0").is_err(), "{text:?}");
            assert!(style_of(text).is_err(), "{text:?}");
        }
        assert!(set_theme(TEXT, "office@1.0").is_err());
    }

    /// The HTML carries each font of the style, or the page is told its name.
    #[test]
    fn every_font_is_carried_or_named() {
        for (id, bytes) in tegas_theme::BUILTIN_THEMES {
            let text = set(
                include_str!("../../../conformance/samples/contract-software-en.tegas"),
                id,
            );
            let preview = Preview::new();
            let html = preview.html(text.as_bytes()).unwrap();
            let left = preview.left_out(text.as_bytes()).unwrap();
            let theme = Theme::parse(id, bytes).unwrap();
            for font in [&theme.text_font, &theme.code_font, &theme.heading_font] {
                let carried = html.contains(&format!("@font-face{{font-family:\"{font}\""));
                let named = left.lines().any(|name| name == font);
                assert!(carried != named, "{id}: {font}");
            }
        }
    }

    #[test]
    fn the_styles_are_the_released_themes() {
        let Ok(Json::Array(all)) = tegas_core::json::parse(&styles(), 4) else {
            panic!("not a list");
        };
        assert_eq!(all.len(), tegas_theme::BUILTIN_THEMES.len());
        assert_eq!(
            all[0].get("id").and_then(Json::as_str),
            Some("straventa@1.0")
        );
    }
}
