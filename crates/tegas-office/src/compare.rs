//! Does the embedded source show what the file shows? The source is exported
//! again, both files are read the same way, and the results are compared.

use std::collections::HashMap;

use crate::embed::{hash, Embedded};
use crate::read_docx::{self, Block, Docx, Kind, Run};
use crate::read_xlsx::{Value, Xlsx};
use crate::render::{self, Loaded};
use crate::{docx, read_xlsx, xlsx, zip, EmbeddedSource, ImportOptions, OfficeError};

/// The most differences that are listed.
const MAX_LISTED: usize = 50;

/// The source as a document that can be exported again.
fn load<'a>(
    source: &[u8],
    options: &ImportOptions,
    files: &'a [(String, Vec<u8>)],
) -> Result<Loaded<'a>, OfficeError> {
    let parsed = tegas_core::parse(source);
    let document = parsed
        .document
        .filter(|_| {
            !parsed
                .diagnostics
                .iter()
                .any(|d| d.code < 1500 && d.severity == tegas_core::diag::Severity::Error)
        })
        .ok_or_else(|| OfficeError::new("The embedded source has errors"))?;
    let theme = render::theme_of(&document, options.themes)?;
    let profile = document.front_value("profile").and_then(|id| {
        let bytes = tegas_core::builtin_profile(id)?;
        tegas_core::profile::Profile::parse(id, &bytes).ok()
    });
    Ok(Loaded {
        document,
        profile,
        theme,
        files,
    })
}

/// `https://host` and `https://host/` ask for the same page, and some
/// programs add the `/` when they save.
fn address(link: &str) -> &str {
    let bare = |l: &str| {
        ["https://", "http://"].iter().any(|p| {
            l.strip_prefix(p)
                .is_some_and(|host| !host.contains(['/', '?', '#']))
        })
    };
    link.strip_suffix('/').filter(|l| bare(l)).unwrap_or(link)
}

fn runs(list: &[Run]) -> String {
    let mut out = String::new();
    for r in list {
        let marks: String = [
            (r.math == Some(false), "[formula]"),
            (r.math == Some(true), "[formula on its own line]"),
            (r.hidden, "[hidden]"),
            (r.struck, "[struck out]"),
            (r.bold, "[bold]"),
            (r.italic, "[italic]"),
        ]
        .iter()
        .filter(|m| m.0)
        .map(|m| m.1)
        .collect();
        out.push_str(&marks);
        out.push_str(&r.text);
        if let Some(link) = &r.link {
            out.push_str(&format!(" <{}>", address(link)));
        }
        if !marks.is_empty() || r.link.is_some() {
            out.push('\u{2039}');
        }
    }
    out
}

fn docx_lines(read: &Docx, images: &HashMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut tables = 0;
    for block in &read.blocks {
        match block {
            Block::Paragraph(kind, content) => {
                let kind = match kind {
                    Kind::Title => "title".into(),
                    Kind::Heading(n) => format!("heading {n}"),
                    Kind::Text => "paragraph".into(),
                    Kind::Bullet(l) => format!("bullet {}", l + 1),
                    Kind::Number(l, n) => format!("list item {} number {n}", l + 1),
                    Kind::Continue(l) => format!("list text {l}"),
                    Kind::Code => "code".into(),
                };
                out.push(format!("{kind}: {}", runs(content)));
            }
            Block::Table { rows, .. } => {
                tables += 1;
                for (r, row) in rows.iter().enumerate() {
                    let cells: Vec<String> = row
                        .iter()
                        .map(|c| {
                            let merged = if c.merged { "[merged]" } else { "" };
                            format!("{merged}{}", runs(&c.runs))
                        })
                        .collect();
                    out.push(format!(
                        "table {tables}, row {}: {}",
                        r + 1,
                        cells.join(" | ")
                    ));
                }
            }
            Block::Image { alt, sha, .. } => {
                let sha = images.get(sha).unwrap_or(sha);
                out.push(format!("picture: {alt} (sha256 {sha})"));
            }
            // Only from Markdown, and a Markdown file holds no source.
            Block::Code { .. } | Block::Picture { .. } => {}
        }
    }
    // Programs number their header and footer parts in different orders.
    let mut around: Vec<String> = read
        .around
        .iter()
        .map(|(what, text)| format!("{what}: {text}"))
        .collect();
    around.sort();
    out.extend(around);
    out.extend(read.odd.iter().cloned());
    out
}

/// A header or footer without its codes for font, size and colour.
fn without_looks(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => while chars.next().is_some_and(|c| c != '"') {},
            Some('K') => {
                for _ in 0..6 {
                    chars.next();
                }
            }
            Some(d) if d.is_ascii_digit() => while chars.next_if(char::is_ascii_digit).is_some() {},
            next => {
                out.push('&');
                out.extend(next);
            }
        }
    }
    out
}

fn xlsx_lines(read: &Xlsx) -> Vec<String> {
    let mut out = Vec::new();
    for (i, sheet) in read.sheets.iter().enumerate() {
        let name = &sheet.name;
        out.push(format!("sheet {}: {name}", i + 1));
        for (&(row, column), cell) in &sheet.cells {
            let value = match &cell.value {
                Value::Empty => "empty".to_string(),
                Value::Text(t) => format!("text `{t}`"),
                Value::Number(n) => format!("number {n}"),
                Value::Bool(b) => format!("boolean {b}"),
                Value::Error(e) => format!("error {e}"),
            };
            let format = read_xlsx::canonical(&cell.format);
            let shown = match cell.value {
                Value::Number(_) => format!(", format {format}"),
                _ => String::new(),
            };
            // LibreOffice writes a true or false cell as a formula.
            let formula = cell
                .formula
                .as_ref()
                .filter(|f| match cell.value {
                    Value::Bool(b) => **f != format!("{}()", b.to_string().to_uppercase()),
                    _ => true,
                })
                .map_or(String::new(), |f| format!(", formula {f}"));
            let hidden = if cell.hidden { ", hidden" } else { "" };
            let unseen = if cell.unseen && cell.value != Value::Empty {
                ", text that cannot be seen"
            } else {
                ""
            };
            out.push(format!(
                "{name}!{}{}: {value}{shown}{formula}{hidden}{unseen}",
                xlsx::letters(column as usize),
                row + 1
            ));
        }
        out.extend(
            sheet
                .around
                .iter()
                .map(|t| format!("{name}, header or footer: {}", without_looks(t))),
        );
        out.extend(sheet.odd.iter().map(|t| format!("{name}: {t}")));
    }
    out.extend(read.odd.iter().cloned());
    out
}

/// The lines that are only on one side, in order.
fn difference(source: &[String], file: &[String]) -> Vec<String> {
    let start = source.iter().zip(file).take_while(|(a, b)| a == b).count();
    let end = source[start..]
        .iter()
        .rev()
        .zip(file[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let a = &source[start..source.len() - end];
    let b = &file[start..file.len() - end];
    let only = |mark: &str, line: &String| {
        let short: String = line.chars().take(200).collect();
        format!("{mark}: {short}")
    };
    let mut out = Vec::new();
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) <= 4_000_000 {
        // The longest common run of lines.
        let mut table = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                table[i * (m + 1) + j] = if a[i] == b[j] {
                    table[(i + 1) * (m + 1) + j + 1] + 1
                } else {
                    table[(i + 1) * (m + 1) + j].max(table[i * (m + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while (i < n || j < m) && out.len() < MAX_LISTED {
            if i < n && j < m && a[i] == b[j] {
                i += 1;
                j += 1;
            } else if i < n
                && (j == m || table[(i + 1) * (m + 1) + j] >= table[i * (m + 1) + j + 1])
            {
                out.push(only("only in the source", &a[i]));
                i += 1;
            } else {
                out.push(only("only in the file", &b[j]));
                j += 1;
            }
        }
    } else {
        out.extend(
            a.iter()
                .take(MAX_LISTED / 2)
                .map(|l| only("only in the source", l)),
        );
        out.extend(
            b.iter()
                .take(MAX_LISTED / 2)
                .map(|l| only("only in the file", l)),
        );
    }
    out
}

fn result(
    embedded: Embedded,
    differences: Result<Vec<String>, OfficeError>,
    not_compared: &[&str],
) -> EmbeddedSource {
    match differences {
        Err(e) => EmbeddedSource::Unreadable { reason: e.message },
        Ok(d) if d.is_empty() => EmbeddedSource::Match {
            source: embedded.source,
            not_compared: not_compared.iter().map(|s| s.to_string()).collect(),
        },
        Ok(differences) => EmbeddedSource::Differs { differences },
    }
}

/// A small PNG that stands for an image path. Only its header is real.
fn placeholder(path: &str) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01".to_vec();
    out.extend(path.as_bytes());
    out
}

pub(crate) fn docx(embedded: Embedded, file: &Docx, options: &ImportOptions) -> EmbeddedSource {
    let differences = (|| {
        let files: Vec<(String, Vec<u8>)> = tegas_core::parse(&embedded.source)
            .document
            .map(|d| d.referenced_files())
            .unwrap_or_default()
            .into_iter()
            .map(|path| {
                let bytes = placeholder(&path);
                (path, bytes)
            })
            .collect();
        // A placeholder stands for the hash that was recorded at export.
        let recorded: HashMap<&str, &str> = embedded
            .images
            .iter()
            .map(|i| (i.0.as_str(), i.1.as_str()))
            .collect();
        let images: HashMap<String, String> = files
            .iter()
            .filter_map(|(path, bytes)| {
                let real = recorded.get(path.as_str())?;
                Some((hash(bytes), real.to_string()))
            })
            .collect();
        let loaded = load(&embedded.source, options, &files)?;
        let again = read_docx::read(&zip::open(&docx::write(&loaded, None)?)?)?;
        Ok(difference(
            &docx_lines(&again, &images),
            &docx_lines(file, &HashMap::new()),
        ))
    })();
    let mut not_compared = vec![
        "Heading ids, tags and column types are not shown in the file",
        "Colours, sizes, fonts and number styles of lists were not compared, except text made invisible by hiding, colour or size",
    ];
    if file.blocks.iter().any(|b| matches!(b, Block::Image { .. })) {
        not_compared.push("Pictures were checked only against a record inside the file, which anyone can edit. Look at each picture");
    }
    result(embedded, differences, &not_compared)
}

pub(crate) fn xlsx(embedded: Embedded, file: &Xlsx, options: &ImportOptions) -> EmbeddedSource {
    let differences = (|| {
        let loaded = load(&embedded.source, options, &[])?;
        let again = read_xlsx::read(&zip::open(&xlsx::write(&loaded, None, true, None)?)?)?;
        Ok(difference(&xlsx_lines(&again), &xlsx_lines(file)))
    })();
    result(
        embedded,
        differences,
        &[
            "The workbook shows only tables. All other text and front matter of the source was not compared",
            "Colours, sizes, fonts and column widths were not compared, except text made invisible by colour or size",
        ],
    )
}
