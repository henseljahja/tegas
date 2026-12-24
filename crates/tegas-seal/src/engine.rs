//! What this crate needs from the PDF engine. The command joins them.

use crate::statement::engine_parts;
use std::collections::BTreeMap;

/// Everything that `document.pdf` may depend on.
#[derive(Clone, Copy, Debug)]
pub struct RenderInput<'a> {
    /// The `.tegas` text, in its standard form and without errors.
    pub source: &'a [u8],
    pub profile_id: &'a str,
    pub profile: &'a [u8],
    pub theme_id: &'a str,
    pub theme: &'a [u8],
    /// By the name that the document uses.
    pub attachments: &'a BTreeMap<String, Vec<u8>>,
}

/// One line of the signature page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLine {
    /// Show it as "name entered by the author".
    pub name: String,
    pub email: String,
    /// The issuer address of the login provider.
    pub provider: String,
    /// `Author sealed` or `Signed`.
    pub decision: String,
    /// The time in the login token, such as `2026-12-24T10:00:00Z`.
    pub time: String,
}

/// What the signature page shows (SEAL section 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignaturePage {
    pub title: String,
    pub statement: String,
    /// The SHA-256 of the source, in hex. An engine that needs a name for the
    /// document uses it.
    pub source: String,
    /// The version of the engine that makes the page.
    pub engine: String,
    pub author: PageLine,
    pub signers: Vec<PageLine>,
    /// Sentences that must be on the page.
    pub notes: Vec<String>,
}

/// Makes PDFs. The same input must always give the same bytes, on every
/// platform. An engine reads no clock and no files. If it needs a date, use
/// 1980-01-01T00:00:00Z. If it needs a name for the document, use the SHA-256
/// of the source in hex (SEAL section 5).
pub trait Renderer {
    /// Its version, as `1.2.3`.
    fn version(&self) -> &str;

    /// All released versions, so that a made-up one is noticed.
    fn released(&self) -> &[&str];

    /// Makes `document.pdf`.
    fn render(&self, input: &RenderInput) -> Result<Vec<u8>, String>;

    /// Adds the signature page behind `base` as a PDF incremental update.
    /// The result must start with the exact bytes of `base`. `attach` is the
    /// sealed file, if it must be attached.
    fn add_signature_page(
        &self,
        base: &[u8],
        page: &SignaturePage,
        attach: Option<&[u8]>,
    ) -> Result<Vec<u8>, String>;
}

/// How an engine version relates to the one of this program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineAge {
    Same,
    /// Another release can check it.
    Older,
    Newer,
    NeverReleased,
    /// This program has no engine.
    NoEngine,
}

pub(crate) fn engine_age(version: &str, renderer: Option<&dyn Renderer>) -> EngineAge {
    let Some(own) = renderer else {
        return EngineAge::NoEngine;
    };
    if version == own.version() {
        EngineAge::Same
    } else if engine_parts(version) > engine_parts(own.version()) {
        EngineAge::Newer
    } else if own.released().contains(&version) {
        EngineAge::Older
    } else {
        EngineAge::NeverReleased
    }
}
