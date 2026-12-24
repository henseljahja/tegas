"""Reads the exported files with readers that are not part of Tegas: PyYAML,
tomllib, openapi-spec-validator and the JSON Schema meta-schema.

Usage: check-outputs.py OUTDIR
"""
import json
import pathlib
import sys
import tomllib

import yaml
from jsonschema.validators import validator_for
from openapi_spec_validator import validate

root = pathlib.Path(sys.argv[1])
count = {"yaml": 0, "toml": 0, "openapi": 0, "schema": 0}
failures = []


def check(kind, path, work):
    try:
        work(path.read_text(encoding="utf-8"))
        count[kind] += 1
    except Exception as error:  # report every bad file, not only the first
        failures.append(f"{path}: {type(error).__name__}: {error}")


def schema(text):
    document = json.loads(text)
    validator_for(document).check_schema(document)


for path in sorted(root.rglob("*")):
    name = path.name
    if name.endswith(".yaml"):
        check("yaml", path, lambda t: list(yaml.safe_load_all(t)))
    if name.endswith(".toml"):
        check("toml", path, tomllib.loads)
    if name in ("out.openapi.json", "out.openapi.yaml"):
        check("openapi", path, lambda t: validate(yaml.safe_load(t)))
    if name == "out.schema.json":
        check("schema", path, schema)

print(count)
print("\n".join(failures))
if failures or not all(count.values()):
    sys.exit(1)
