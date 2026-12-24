//! An engine that makes tiny but real PDFs.

use super::{hex, sha};
use tegas_seal::{RenderInput, Renderer, SignaturePage};

pub const VERSION: &str = "0.3.0";

pub struct FakeEngine {
    pub version: &'static str,
}

impl Default for FakeEngine {
    fn default() -> Self {
        FakeEngine { version: VERSION }
    }
}

fn page_text(lines: &[String]) -> String {
    let mut out = String::from("BT /F1 10 Tf 40 800 Td 14 TL\n");
    for line in lines {
        let text: String = line
            .chars()
            .filter(|c| c.is_ascii() && !c.is_ascii_control())
            .map(|c| match c {
                '(' | ')' | '\\' => format!("\\{c}"),
                c => c.to_string(),
            })
            .collect();
        out.push_str(&format!("({text}) Tj T*\n"));
    }
    out.push_str("ET");
    out
}

fn stream(dict: &str, content: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict}/Length {} >>\nstream\n", content.len()).into_bytes();
    out.extend(content);
    out.extend(b"\nendstream");
    out
}

/// Writes objects behind `base`, then a table and a trailer.
pub fn append(base: &[u8], objects: &[(usize, Vec<u8>)], trailer: &str) -> Vec<u8> {
    let mut out = base.to_vec();
    let mut table = String::from("xref\n");
    for (number, body) in objects {
        table.push_str(&format!("{number} 1\n{:010} 00000 n \n", out.len()));
        out.extend(format!("{number} 0 obj\n").as_bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(format!("{table}trailer\n<< {trailer} >>\nstartxref\n{start}\n%%EOF\n").as_bytes());
    out
}

pub fn last_table(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.rsplit("startxref\n")
        .next()
        .and_then(|t| t.lines().next()?.parse().ok())
        .unwrap()
}

const PAGE: &str =
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >>";

impl Renderer for FakeEngine {
    fn version(&self) -> &str {
        self.version
    }

    fn released(&self) -> &[&str] {
        &["0.2.0", "0.3.0"]
    }

    fn render(&self, input: &RenderInput) -> Result<Vec<u8>, String> {
        let mut all = Vec::new();
        for part in [input.source, input.profile, input.theme] {
            all.extend(sha(part));
        }
        for (name, bytes) in input.attachments {
            all.extend(sha(name.as_bytes()));
            all.extend(sha(bytes));
        }
        let mut lines = vec![format!("engine {} input {}", self.version, hex(&sha(&all)))];
        lines.extend(
            String::from_utf8_lossy(input.source)
                .lines()
                .map(String::from),
        );
        let objects = [
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
            (3, format!("{PAGE} /Contents 4 0 R >>").into_bytes()),
            (4, stream("", page_text(&lines).as_bytes())),
            (
                5,
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
            ),
        ];
        let base = b"%PDF-1.7\n";
        let mut pdf = append(base, &objects, "/Size 6 /Root 1 0 R");
        // The first table must also name object 0.
        let text = b"xref\n";
        let at = last_table(&pdf);
        pdf.splice(at..at + text.len(), *b"xref\n0 1\n0000000000 65535 f \n");
        Ok(pdf)
    }

    fn add_signature_page(
        &self,
        base: &[u8],
        page: &SignaturePage,
        attach: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let mut lines = vec![
            page.title.clone(),
            page.statement.clone(),
            page.engine.clone(),
        ];
        for line in std::iter::once(&page.author).chain(&page.signers) {
            lines.push(format!(
                "{} (name entered by the author), {}, {}, {}, {}",
                line.name, line.email, line.provider, line.decision, line.time
            ));
        }
        lines.extend(page.notes.iter().cloned());
        let mut objects = vec![
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>".to_vec(),
            ),
            (6, format!("{PAGE} /Contents 7 0 R >>").into_bytes()),
            (7, stream("", page_text(&lines).as_bytes())),
        ];
        if let Some(file) = attach {
            objects.insert(
                0,
                (1, b"<< /Type /Catalog /Pages 2 0 R /Names << /EmbeddedFiles << /Names [(report.tegasx) 9 0 R] >> >> >>".to_vec()),
            );
            objects.push((8, stream("/Type /EmbeddedFile ", file)));
            objects.push((
                9,
                b"<< /Type /Filespec /F (report.tegasx) /EF << /F 8 0 R >> >>".to_vec(),
            ));
        }
        let trailer = format!("/Size 10 /Root 1 0 R /Prev {}", last_table(base));
        Ok(append(base, &objects, &trailer))
    }
}
