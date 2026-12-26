//! Writes the first inputs of every target from the files of the repository:
//! `cargo run --example seeds -- OUT`. Nothing of it is committed.

use std::path::Path;

use tegas_core::json::{self, Json};
use tegas_fuzz::{files, join, read, CASES};
use tegas_office::{export_docx, export_xlsx, zip, ExportOptions};

struct Seeds {
    out: String,
    count: usize,
}

impl Seeds {
    fn add(&mut self, target: &str, bytes: &[u8]) {
        let folder = Path::new(&self.out).join(target);
        std::fs::create_dir_all(&folder).expect("folder");
        self.count += 1;
        std::fs::write(folder.join(format!("{:05}", self.count)), bytes).expect("write");
    }

    /// A zip file, and its parts for the structured target.
    fn zip(&mut self, target: &str, bytes: &[u8]) {
        self.add(target, bytes);
        if let Ok(package) = zip::open(bytes) {
            self.add(&format!("{target}_entries"), &join(&package.parts));
        }
    }
}

/// Every text in a JSON value.
fn texts<'a>(json: &'a Json, out: &mut Vec<&'a str>) {
    match json {
        Json::String(text) => out.push(text),
        Json::Array(items) => items.iter().for_each(|i| texts(i, out)),
        Json::Object(members) => members.iter().for_each(|m| texts(&m.1, out)),
        _ => {}
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("the folder to write to");
    let mut seeds = Seeds { out, count: 0 };

    for path in files("conformance/cases")
        .into_iter()
        .chain(files("conformance/samples"))
    {
        if !path.ends_with(".tegas") {
            continue;
        }
        let source = read(&path);
        seeds.add("text", &source);
        if path.starts_with("conformance/samples") {
            seeds.add("office", &source);
            for embed_source in [false, true] {
                let options = ExportOptions {
                    embed_source,
                    tables_only: true,
                    ..ExportOptions::default()
                };
                for file in [
                    export_docx(&source, &options),
                    export_xlsx(&source, &options),
                ]
                .into_iter()
                .flatten()
                {
                    seeds.zip("office", &file);
                }
            }
        }
    }

    let pdf = read("conformance/seal/common/engine.pdf");
    for path in files(CASES) {
        if path.ends_with("/sealed.tegasx") {
            let bytes = read(&path);
            // The large cases would slow every run.
            if bytes.len() <= 100_000 {
                seeds.zip("sealed", &bytes);
            }
        } else if path.ends_with("/final.pdf") {
            let file = read(&path);
            seeds.add("final_pdf", &[&[0], &file[..]].concat());
            if let Some(tail) = file.strip_prefix(&pdf[..]) {
                seeds.add("final_pdf", &[&[1], tail].concat());
            }
        }
    }
    seeds.add("final_pdf", &[2]);
    for path in files("crates/tegas-seal/tests/data") {
        if path.ends_with(".der") {
            seeds.add("final_pdf", &[&[3], &read(&path)[..]].concat());
        }
    }

    for path in ["lists", "parts"] {
        let text =
            String::from_utf8(read(&format!("conformance/seal/{path}.json"))).expect("UTF-8");
        let json = json::parse(&text, 16).expect("JSON");
        let mut found = Vec::new();
        texts(&json, &mut found);
        for text in found.into_iter().filter(|t| t.len() > 40) {
            seeds.add("lists", text.as_bytes());
        }
    }
    for name in ["trusted", "keys"] {
        seeds.add(
            "lists",
            &read(&format!("conformance/seal/common/{name}.json")),
        );
    }
    // The statement and the signature files of one case, and their tokens.
    let package = zip::open(&read(&format!("{CASES}/complete/sealed.tegasx"))).expect("zip");
    for (name, bytes) in &package.parts {
        if name.ends_with(".json") {
            seeds.add("lists", bytes);
        }
        let token = std::str::from_utf8(bytes)
            .ok()
            .and_then(|t| json::parse(t, 16).ok())
            .and_then(|j| j.get("token").and_then(Json::as_str).map(String::from));
        if let Some(token) = token {
            seeds.add("lists", token.as_bytes());
        }
    }
    println!("{} seeds in {}", seeds.count, seeds.out);
}
