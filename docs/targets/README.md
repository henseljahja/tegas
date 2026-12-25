# Targets

Tegas writes these files from a document. The exact rules are in [`spec/TARGETS.md`](../../spec/TARGETS.md). These pages say what each file cannot express.

| Target | Page | Made from |
|---|---|---|
| `json` | [json.md](json.md) | one `{data}` section |
| `yaml` | [yaml.md](yaml.md) | one `{data}` section |
| `toml` | [toml.md](toml.md) | one `{data}` section |
| `env` | [env.md](env.md) | one `{data}` section |
| `properties` | [properties.md](properties.md) | one `{data}` section |
| `kubernetes` | [kubernetes.md](kubernetes.md) | `{data}` sections |
| `compose` | [compose.md](compose.md) | one `{data}` section |
| `openapi`, `openapi-yaml` | [openapi.md](openapi.md) | records, enums, operations |
| `json-schema` | [json-schema.md](json-schema.md) | one record |
| `proto` | [proto.md](proto.md) | records, enums, services |
| `csv` | [csv.md](csv.md) | one table |
| `md` | [md.md](md.md) | a whole document |
| `latex` | [latex.md](latex.md) | a whole document |

There are also [checking a file against a record](check.md) and [importing a file](import.md).

An export that would lose something stops, and writes nothing. No data or model target keeps the headings, paragraphs or notes of a data section.

There is no INI target, because programs that read INI files do not agree on quotes, comments or nesting.
