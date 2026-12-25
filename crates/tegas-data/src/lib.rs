//! The data and models of a Tegas document as files for other programs
//! (`spec/TARGETS.md`), checks of JSON, YAML and TOML files against a record,
//! and the import of such files.
//!
//! This crate reads no files, network, clock or environment. The caller gives
//! the bytes.
//!
//! ```
//! let text = "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## App {data}\n\n\
//!     | Key | Type | Value |\n|---|---|---|\n| on | text | no |\n";
//! let report = tegas_core::check(text.as_bytes(), &tegas_core::Options::default());
//! let yaml = tegas_data::export(&report, &tegas_data::Request::new(tegas_data::Target::Yaml));
//! assert_eq!(yaml.unwrap(), "\"on\": \"no\"\n");
//! ```

#![forbid(unsafe_code)]

mod check;
mod csv;
mod import;
mod openapi;
mod proto;
mod read;
mod values;
mod write;

use std::fmt;

pub use check::check_file;
pub use csv::table_at as csv_table;
pub use import::{import, Guess, Imported};
pub use read::{FileError, Format};

/// A file that can be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Json,
    Yaml,
    Toml,
    Env,
    Properties,
    Kubernetes,
    Compose,
    OpenApiJson,
    OpenApiYaml,
    JsonSchema,
    Proto,
    /// One table of the document.
    Csv,
}

impl Target {
    pub const ALL: &'static [Target] = &[
        Target::Json,
        Target::Yaml,
        Target::Toml,
        Target::Env,
        Target::Properties,
        Target::Kubernetes,
        Target::Compose,
        Target::OpenApiJson,
        Target::OpenApiYaml,
        Target::JsonSchema,
        Target::Proto,
        Target::Csv,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Target::Json => "json",
            Target::Yaml => "yaml",
            Target::Toml => "toml",
            Target::Env => "env",
            Target::Properties => "properties",
            Target::Kubernetes => "kubernetes",
            Target::Compose => "compose",
            Target::OpenApiJson => "openapi",
            Target::OpenApiYaml => "openapi-yaml",
            Target::JsonSchema => "json-schema",
            Target::Proto => "proto",
            Target::Csv => "csv",
        }
    }

    pub fn from_name(name: &str) -> Option<Target> {
        Target::ALL.iter().copied().find(|t| t.name() == name)
    }
}

/// A loss that stops the export unless the caller allows it by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    /// `json`: numbers that many programs cannot keep.
    BigNumbers,
    /// `openapi`: services are left out.
    Services,
    /// `proto`: operations are left out.
    Operations,
    /// `proto`: a field that may be null becomes `optional`.
    Nullable,
    /// `csv`: a text that a spreadsheet may run as a formula is written as it
    /// is.
    FormulaCells,
}

impl Loss {
    pub const ALL: &'static [Loss] = &[
        Loss::BigNumbers,
        Loss::Services,
        Loss::Operations,
        Loss::Nullable,
        Loss::FormulaCells,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Loss::BigNumbers => "big-numbers",
            Loss::Services => "services",
            Loss::Operations => "operations",
            Loss::Nullable => "nullable",
            Loss::FormulaCells => "formula-cells",
        }
    }

    pub fn from_name(name: &str) -> Option<Loss> {
        Loss::ALL.iter().copied().find(|l| l.name() == name)
    }
}

/// What to write.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub target: Target,
    /// The section keys of the `{data}` sections to take. Empty takes the
    /// only one, or all of them for `kubernetes`. For `csv`, the section
    /// that holds the table.
    pub sections: &'a [&'a str],
    /// The record for `json-schema`.
    pub record: Option<&'a str>,
    /// The losses that the user allows.
    pub allow: &'a [Loss],
}

impl Request<'_> {
    pub fn new(target: Target) -> Request<'static> {
        Request {
            target,
            sections: &[],
            record: None,
            allow: &[],
        }
    }

    fn allows(&self, loss: Loss) -> bool {
        self.allow.contains(&loss)
    }
}

/// Why an export stopped. Nothing is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportError {
    /// Names the key or field and the reason.
    pub message: String,
    /// The loss that the user can allow to get past this, if there is one.
    pub loss: Option<Loss>,
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(loss) = self.loss {
            write!(f, " To write the file anyway, allow `{}`.", loss.name())?;
        }
        Ok(())
    }
}

impl std::error::Error for ExportError {}

fn stop<T>(message: impl Into<String>) -> Result<T, ExportError> {
    Err(ExportError {
        message: message.into(),
        loss: None,
    })
}

fn stop_unless<T>(message: impl Into<String>, loss: Loss) -> Result<T, ExportError> {
    Err(ExportError {
        message: message.into(),
        loss: Some(loss),
    })
}

/// Writes one target file from a checked document. To compare with an older
/// version, give it as `baseline` to the check: a changed or reused field
/// number is then an error, and nothing is written.
pub fn export(report: &tegas_core::Report, request: &Request) -> Result<String, ExportError> {
    let (Some(data), Some(model), false) = (&report.data, &report.model, report.has_errors())
    else {
        return stop("The document has errors. Fix them first: run `tegas check`.");
    };
    match request.target {
        Target::Csv => csv::table(report, request),
        Target::OpenApiJson | Target::OpenApiYaml => openapi::openapi(report, model, request),
        Target::JsonSchema => openapi::json_schema(report, model, request),
        Target::Proto => proto::proto(model, request),
        _ => values::data(data, request),
    }
}
