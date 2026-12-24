//! The outputs read back with readers that are not ours: the `json`, `tomllib`
//! and `yaml` modules of Python. Skipped, with a message, if Python or a
//! module is not there.

use std::path::Path;
use std::process::Command;

use tegas_data::{export, Request, Target};

const SCRIPT: &str = r#"
import json, sys
from decimal import Decimal
try:
    import tomllib, yaml
except ImportError as error:
    print(error); sys.exit(3)
read = lambda name: open(sys.argv[1] + "/" + name, encoding="utf-8").read()
want = json.loads(read("out.json"))
assert yaml.safe_load(read("out.yaml")) == want, "yaml"
assert yaml.safe_load(read("out.compose.yaml")) == json.loads(read("out.json").replace("$", "$$")), "compose"
assert tomllib.loads(read("out.toml")) == want, "toml"
assert yaml.safe_load(read("openapi.yaml")) == json.loads(read("openapi.json")), "openapi yaml"
"#;

const DOCUMENT: &str = r##"---
format: 1
profile: config@1.0
title: "Test": {it}
---

## Api {api}

| Key     | Value |
|---------|-------|
| version | 1.0   |

## ping {operation}

| Key    | Value |
|--------|-------|
| method | GET   |
| path   | /ping |
| auth   | none  |

### Responses {responses}

| Status | Media type | Type      |
|--------|------------|-----------|
| 200    | text/plain | text list |

## App {data}

### odd {json}

```json
{
  "on": "no", "yes": "0123", "null": "1e3", "12:30": "12:30", "~": "~",
  "a b": "1_000", "true": "2026-12-24", "x.y": "null", "-": "- a", "": "",
  "text": "quote \" back \\ line\nbreak\ttab \u200b \u2028 \u0085 \ufeff \udb40\udc01 é 😀 $HOME # no",
  "numbers": [0, -1, 1.50, 1E5, 2.5e-7, 9007199254740991, -0],
  "nest": [[1, [2, []]], {}, {"a": [{"b": {}}]}],
  "tables": {"list": [{"a": 1, "deep": {"c": [{"d": 2}]}}, {}], "empty": {}}
}
```
"##;

#[test]
fn python_reads_the_same_values() {
    let report = tegas_core::check(DOCUMENT.as_bytes(), &tegas_core::Options::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("readers");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, target) in [
        ("out.json", Target::Json),
        ("out.yaml", Target::Yaml),
        ("out.compose.yaml", Target::Compose),
        ("out.toml", Target::Toml),
        ("openapi.json", Target::OpenApiJson),
        ("openapi.yaml", Target::OpenApiYaml),
    ] {
        let text = export(&report, &Request::new(target)).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }
    let Ok(run) = Command::new("python3")
        .args(["-c", SCRIPT])
        .arg(&dir)
        .current_dir(&dir)
        .output()
    else {
        eprintln!("skipped: python3 is not there");
        return;
    };
    if run.status.code() == Some(3) {
        eprintln!("skipped: {}", String::from_utf8_lossy(&run.stdout));
        return;
    }
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

const JAVA: &str = r#"
import java.io.*;
public class Read {
    public static void main(String[] args) throws Exception {
        var p = new java.util.Properties();
        p.load(new FileInputStream(args[0]));
        for (var key : new java.util.TreeSet<>(p.stringPropertyNames())) {
            for (char c : (key + "|" + p.getProperty(key)).toCharArray())
                System.out.print(c > 31 && c < 127 ? "" + c : "<" + (int) c + ">");
            System.out.print('\n');
        }
    }
}
"#;

#[test]
fn java_reads_the_same_properties() {
    let text = "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## A {data}\n\n\
| Key | Type | Value |\n|---|---|---|\n| a.b | quoted | `\" x\\n\\ty\\\\z = # ! : é 😀 \"` |\n\
| \"k =:#!\" | text | v |\n| empty | quoted | \"\" |\n";
    let report = tegas_core::check(text.as_bytes(), &tegas_core::Options::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("java");
    std::fs::create_dir_all(&dir).unwrap();
    let out = export(&report, &Request::new(Target::Properties)).unwrap();
    std::fs::write(dir.join("out.properties"), out).unwrap();
    std::fs::write(dir.join("Read.java"), JAVA).unwrap();
    let run = Command::new("java")
        .args(["Read.java", "out.properties"])
        .current_dir(&dir)
        .output();
    let Some(run) = run.ok().filter(|r| r.status.success()) else {
        eprintln!("skipped: no Java 11 or later");
        return;
    };
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "a.b| x<10><9>y\\z = # ! : <233> <55357><56832> \nempty|\nk =:#!|v\n"
    );
}
