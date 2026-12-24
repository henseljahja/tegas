"""Exports data and model files with the `tegas` command, for outside validators.

Usage: make-outputs.py TEGAS OUTDIR

Every target case marked `written` must export. The samples are exported to
every target that accepts them. Each kind of output must appear at least once.
"""
import json
import pathlib
import subprocess
import sys

tegas, out = sys.argv[1], pathlib.Path(sys.argv[2])
NAMES = {
    "json": "out.json", "yaml": "out.yaml", "toml": "out.toml", "env": "out.env",
    "kubernetes": "out.kubernetes.yaml", "compose": "out.compose.yaml",
    "openapi": "out.openapi.json", "openapi-yaml": "out.openapi.yaml",
    "proto": "out.proto", "json-schema": "out.schema.json",
}
made = {target: 0 for target in NAMES}


def export(source, target, folder, extra=()):
    folder.mkdir(parents=True, exist_ok=True)
    command = [tegas, "export", "k8s" if target == "kubernetes" else target,
               str(source), "-o", str(folder / NAMES[target]), "--force",
               "--profile-dir", "conformance/profiles", *extra]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode == 0:
        made[target] += 1
    return result


def schema_names(folder):
    path = folder / NAMES["openapi"]
    if not path.exists():
        return []
    return list(json.loads(path.read_bytes()).get("components", {}).get("schemas", {}))


for case in sorted(pathlib.Path("conformance/cases/targets").iterdir()):
    meta = json.loads((case / "case.json").read_bytes())
    for target, expected in meta.get("targets", {}).items():
        if expected != "written":
            continue
        extra = []
        if target == "json-schema":
            probe = out / "probe" / case.name
            record = meta.get("record")
            if not record:
                export(case / "input.tegas", "openapi", probe)
                record = (schema_names(probe) or ["Order"])[0]
            extra = ["--record", record]
        result = export(case / "input.tegas", target, out / "cases" / case.name, extra)
        if result.returncode != 0:
            sys.exit(f"{case.name} {target} should export:\n{result.stderr}")

for sample in sorted(pathlib.Path("conformance/samples").glob("*.tegas")):
    if not sample.name.startswith(("api-", "config-")):
        continue
    folder = out / "samples" / sample.stem
    for target in NAMES:
        if target != "json-schema":
            export(sample, target, folder)
    for record in schema_names(folder):
        export(sample, "json-schema", folder / record, ["--record", record])

print(made)
empty = [t for t, n in made.items() if n == 0]
if empty:
    sys.exit(f"no output was made for: {empty}")
