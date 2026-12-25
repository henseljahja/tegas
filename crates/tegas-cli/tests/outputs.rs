//! `export`, `import` and `check --against` through the command.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{command, folder, text};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/samples")
        .join(name)
}

fn run(dir: &Path, args: &[&str]) -> Output {
    command(dir).current_dir(dir).args(args).output().unwrap()
}

fn done(dir: &Path, args: &[&str]) {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "{args:?}: {}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

#[test]
fn every_target_is_written() {
    let dir = folder("targets");
    let config = sample("config-web-kubernetes-en.tegas");
    let api = sample("api-orders-en.tegas");
    let rpc = sample("api-stock-rpc-en.tegas");
    let plain = dir.join("plain.tegas");
    std::fs::write(
        &plain,
        "---\nformat: 1\nprofile: config@1.0\ntitle: App\n---\n\n## App {data}\n\n| Key  | Type  | Value |\n|------|-------|-------|\n| port | count | 8080  |\n",
    )
    .unwrap();
    let composed = dir.join("compose.tegas");
    std::fs::write(
        &composed,
        "---\nformat: 1\nprofile: config@1.0\ntitle: App\n---\n\n## App {data}\n\n| Key               | Type | Value |\n|-------------------|------|-------|\n| services.web.image | text | web:1 |\n",
    )
    .unwrap();
    let path = |p: &Path| p.to_str().unwrap().to_string();
    for (to, document, wanted) in [
        ("json", &plain, "8080"),
        ("yaml", &plain, "port: 8080"),
        ("toml", &plain, "port = 8080"),
        ("env", &plain, "8080"),
        ("compose", &composed, "web:1"),
        ("k8s", &config, "apiVersion"),
        ("openapi", &api, "openapi"),
        ("proto", &rpc, "syntax = \"proto3\""),
        ("html", &api, "<!doctype html>"),
    ] {
        let out = run(&dir, &["export", to, &path(document)]);
        assert!(
            text(&out.stdout).contains(wanted),
            "{to}: {}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
    }
    let report = run(
        &dir,
        &["export", "json-schema", &path(&api), "--record", "Order"],
    );
    let schema = text(&report.stdout);
    assert!(
        schema.contains("$schema"),
        "{schema}{}",
        text(&report.stderr)
    );

    let document = path(&sample("contract-software-en.tegas"));
    for (to, start) in [("pdf", "%PDF"), ("docx", "PK"), ("xlsx", "PK")] {
        let file = format!("out.{to}");
        let mut args = vec!["export", to, &document, "-o", &file];
        if to == "xlsx" {
            args.push("--tables-only");
        }
        done(&dir, &args);
        assert!(std::fs::read(dir.join(&file))
            .unwrap()
            .starts_with(start.as_bytes()));
        // Not replaced without --force.
        let out = run(&dir, &args);
        assert_eq!(out.status.code(), Some(2));
        args.push("--force");
        done(&dir, &args);
    }
    let out = run(&dir, &["export", "xlsx", &document, "-o", "all.xlsx"]);
    assert_eq!(out.status.code(), Some(2), "content would be lost");
    assert!(!dir.join("all.xlsx").exists());
    let out = run(&dir, &["export", "pdf", &document]);
    assert_eq!(out.status.code(), Some(2));

    // Word and Excel files come back as drafts.
    for (from, to) in [("out.docx", "word.tegas"), ("out.xlsx", "sheet.tegas")] {
        done(&dir, &["import", from, "-o", to]);
        assert!(text(&std::fs::read(dir.join(to)).unwrap()).starts_with("---\n"));
    }
    // Markdown goes out and comes back in.
    let calibration = path(&sample("record-sensor-calibration-en.tegas"));
    done(&dir, &["export", "md", &calibration, "-o", "out.md"]);
    done(&dir, &["import", "out.md", "-o", "markdown.tegas"]);
    let back = text(&std::fs::read(dir.join("markdown.tegas")).unwrap());
    assert!(back.contains("{math:block}"), "{back}");
    done(&dir, &["export", "latex", &calibration, "-o", "out.tex"]);
    assert!(std::fs::read(dir.join("out.tex"))
        .unwrap()
        .starts_with(b"% Made by Tegas"));
    let out = run(&dir, &["export", "csv", &path(&plain)]);
    assert_eq!(text(&out.stdout), "key,type,value\r\nport,count,8080\r\n");

    // Pictures go beside the .tex, and none is replaced without --force.
    let pictured =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tegas-render/tests/latex/hostile.tegas");
    let pictured = path(&pictured);
    let out = run(&dir, &["export", "latex", &pictured]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "there is no folder for pictures"
    );
    std::fs::create_dir(dir.join("tex")).unwrap();
    done(&dir, &["export", "latex", &pictured, "-o", "tex/a.tex"]);
    let picture = std::fs::read_dir(dir.join("tex"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "png"))
        .unwrap();
    std::fs::write(&picture, b"another picture").unwrap();
    let out = run(&dir, &["export", "latex", &pictured, "-o", "tex/b.tex"]);
    assert_eq!(out.status.code(), Some(2), "the picture is there");
    assert!(!dir.join("tex/b.tex").exists());
    done(
        &dir,
        &["export", "latex", &pictured, "-o", "tex/b.tex", "--force"],
    );
    assert_eq!(std::fs::read_dir(dir.join("tex")).unwrap().count(), 3);
    // No file is left over from writing.
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        assert!(!entry.file_name().to_string_lossy().ends_with(".tmp"));
    }
}

#[test]
fn files_are_imported_and_checked_against_a_record() {
    let dir = folder("against");
    for (name, content) in [
        ("app.json", r#"{"port": 8080}"#),
        ("app.yaml", "port: 8080\n"),
        ("app.toml", "port = 8080\n"),
    ] {
        std::fs::write(dir.join(name), content).unwrap();
        let draft = format!("{name}.tegas");
        done(&dir, &["import", name, "-o", &draft]);
        done(&dir, &["check", &draft]);
    }
    let api = sample("api-orders-en.tegas");
    let api = api.to_str().unwrap();
    std::fs::write(dir.join("bad.json"), r#"{"nothing": 1}"#).unwrap();
    let out = run(
        &dir,
        &["check", "bad.json", "--against", "Order", "--schema", api],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("T1807"));
    let out = run(
        &dir,
        &["check", "bad.json", "--against", "Absent", "--schema", api],
    );
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn broken_input_is_an_error_and_not_a_crash() {
    let dir = folder("broken");
    for name in ["a.docx", "a.xlsx", "a.json", "a.tegasx"] {
        std::fs::write(dir.join(name), b"PK\x03\x04\0\xff{").unwrap();
    }
    for args in [
        &["import", "a.docx", "-o", "x.tegas"][..],
        &["import", "a.xlsx", "-o", "x.tegas"],
        &["import", "a.json", "-o", "x.tegas"],
        &["status", "a.tegasx"],
        &["finalize", "a.tegasx", "-o", "x.pdf"],
        &["merge", "a.tegasx", "-o", "x.tegasx"],
        &["keys", "import", "a.json", "--from", "own"],
        &["verify", "a.tegasx", "--root-timestamp", "a.json"],
    ] {
        let out = run(&dir, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
    let out = run(&dir, &["verify", "a.tegasx"]);
    assert_eq!(out.status.code(), Some(1));
}
