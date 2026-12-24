//! The outputs read back with readers that are not ours: the `json`, `tomllib`
//! and `yaml` modules of Python, `dotenv`, `jsonschema` and Java. A test fails
//! if its reader is not there, unless `TEGAS_SKIP_MISSING_READERS` is set.

use std::path::Path;
use std::process::Command;

use tegas_data::{export, Request, Target};

const SCRIPT: &str = r#"
import json, sys
from decimal import Decimal
try:
    import tomllib, yaml, dotenv, jsonschema
except ImportError as error:
    print(error); sys.exit(3)
read = lambda name: open(sys.argv[1] + "/" + name, encoding="utf-8").read()
want = json.loads(read("out.json"))
assert yaml.safe_load(read("out.yaml")) == want, "yaml"
# Compose fills in values, never keys.
def escaped(v):
    if isinstance(v, str): return v.replace("$", "$$")
    if isinstance(v, list): return [escaped(x) for x in v]
    if isinstance(v, dict): return {k: escaped(x) for k, x in v.items()}
    return v
assert yaml.safe_load(read("out.compose.yaml")) == escaped(want), "compose"
assert tomllib.loads(read("out.toml")) == want, "toml"
assert yaml.safe_load(read("openapi.yaml")) == json.loads(read("openapi.json")), "openapi yaml"
if hasattr(yaml, "CSafeLoader"):
    assert yaml.load(read("out.yaml"), Loader=yaml.CSafeLoader) == want, "libyaml"
values = dict(dotenv.dotenv_values(sys.argv[1] + "/out.env"))
assert values == json.loads(read("env.json")), values
jsonschema.Draft202012Validator.check_schema(json.loads(read("schema.json")))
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

## Item {record}

| Field | Type      | Presence |
|-------|-----------|----------|
| name  | text      | required |
| next  | record:Item | optional |

## Env {data}

| Key | Type   | Value                  |
|-----|--------|------------------------|
| A   | text   | plain/x:y@z%+,-\_.     |
| B   | text   | two words # no         |
| C   | text   | \$HOME and $ and é 😀     |
| D   | quoted | `" \t x = "`            |
| E   | quoted | `""`                   |

## App {data}

### services.web {map}

| Key   | Type | Value |
|-------|------|-------|
| image | text | a\$b  |

### x-odd {json}

```json
{
  "on": "no", "yes": "0123", "null": "1e3", "12:30": "12:30", "~": "~",
  "a$b": "c$d", "kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk": "x", "a b": "1_000", "true": "2026-12-24", "x.y": "null", "-": "- a", "": "",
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
        ("out.env", Target::Env),
        ("env.json", Target::Json),
        ("schema.json", Target::JsonSchema),
    ] {
        let mut request = Request::new(target);
        let env = name.starts_with("out.env") || name == "env.json";
        request.sections = if env { &["env"] } else { &["app"] };
        request.record = Some("Item");
        let text = export(&report, &request).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }
    let run = Command::new("python3")
        .args(["-c", SCRIPT])
        .arg(&dir)
        .current_dir(&dir)
        .output();
    let run = match run {
        Ok(run) if run.status.code() != Some(3) => run,
        Ok(run) => return missing(&String::from_utf8_lossy(&run.stdout)),
        Err(error) => return missing(&format!("python3: {error}")),
    };
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// A reader that is not there checks nothing, so it must be allowed by name.
fn missing(what: &str) {
    assert!(
        std::env::var_os("TEGAS_SKIP_MISSING_READERS").is_some(),
        "{what} is missing. Install it, or set TEGAS_SKIP_MISSING_READERS to skip."
    );
    eprintln!("skipped: {what}");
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
        return missing("Java 11 or later");
    };
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "a.b| x<10><9>y\\z = # ! : <233> <55357><56832> \nempty|\nk =:#!|v\n"
    );
}
