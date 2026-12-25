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

/// The diagnostics, the blocks that can be exported, and the front matter.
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
    Json::Object(vec![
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
    export::export(source, report, block, format, &allow).map_err(|e| error(None, &e))
}
