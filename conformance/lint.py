#!/usr/bin/env python3
"""Checks the test files themselves. It needs only the Python standard library.

    python3 conformance/lint.py

It does not run a Tegas program and does not know the format. It finds slips in
the suite: a rule without cases, an unknown code, a position outside its file,
JSON that does not parse, a missing or unused file. Exit code 1 means problems.
"""

import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CASES = HERE / "cases"
RULES = ROOT / "spec" / "RULES.md"
SPEC = ROOT / "spec" / "SPEC.md"

MEMBERS = {"code", "severity", "line", "column", "fix"}
CASE_NEEDED = {"about", "spec", "format"}
CASE_ALLOWED = CASE_NEEDED | {"attachments", "tree-positions", "targets"}
CASE_FILES = {
    "case.json", "input.tegas", "diagnostics.json", "formatted.tegas",
    "tree.json", "data.json", "model.json", "baseline.tegas",
}
OUTPUTS = {
    "json": "out.json", "yaml": "out.yaml", "toml": "out.toml", "env": "out.env",
    "kubernetes": "out.kubernetes.yaml", "compose": "out.compose.yaml",
    "openapi": "out.openapi.json", "json-schema": "out.schema.json", "proto": "out.proto",
    "csv": "out.csv",
}

problems = []


def problem(where, text):
    path = where.relative_to(ROOT) if isinstance(where, Path) else where
    problems.append(f"{path}: {text}")


def strict_object(pairs):
    names = [name for name, _ in pairs]
    if len(set(names)) != len(names):
        raise ValueError("a member is there twice")
    return dict(pairs)


def no_constant(name):
    raise ValueError(f"{name} is not JSON")


def load(path):
    """Parse a JSON file strictly. Returns None after a problem."""
    try:
        text = path.read_bytes().decode("utf-8")
        return json.loads(text, object_pairs_hook=strict_object, parse_constant=no_constant)
    except (OSError, ValueError) as error:
        problem(path, f"does not parse: {error}")
        return None


def read_rules():
    """The rules of RULES.md: code -> (allowed severities, allowed fixes)."""
    text = RULES.read_text(encoding="utf-8")
    rules = {}
    for code, name, anchor, severity, fix in re.findall(
        r"^\| \[(T\d{4})\]\(#t\d{4}-([a-z0-9-]+)\) \| ([a-z0-9-]+) \| ([^|]+) \| ([^|]+) \|$", text, re.M
    ):
        if code in rules:
            problem(RULES, f"{code} is twice in the overview")
        if name != anchor:
            problem(RULES, f"{code} has a link that does not match its name")
        severities = {word for word in ("error", "warning") if re.search(rf"\b{word}\b", severity)}
        fixes = {word for word in ("safe", "meaning") if re.search(rf"\b{word}\b", fix)}
        rules[code] = (severities, fixes)
        section = re.search(rf"^### {code} {name}\n(.*?)(?=^### T\d{{4}} |\Z)", text, re.M | re.S)
        if not section:
            problem(RULES, f"{code} has no section of its own")
            continue
        if f"Severity: {severity}. Repair: {fix}." not in section[1]:
            problem(RULES, f"{code} has another severity or repair in its section")
        for word in ("Good:", "Bad:"):
            if word not in section[1]:
                problem(RULES, f"{code} has no '{word}' example")
    for code in re.findall(r"^### (T\d{4}) ", text, re.M):
        if code not in rules:
            problem(RULES, f"{code} has a section but is not in the overview")
    if not rules:
        problem(RULES, "no rules found")
    for path in sorted((ROOT / "spec").glob("*.md")):
        for code in set(re.findall(r"\bT\d{4}\b", path.read_text(encoding="utf-8"))):
            if code not in rules and code not in ("T1000", "T1499"):
                problem(path, f"{code} is not in RULES.md")
    return rules


def clean_lines(path):
    """The lines of the clean text (SPEC section 2), or None if it is not UTF-8."""
    data = path.read_bytes()
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as error:
        text = data[: error.start].decode("utf-8")
    text = text.removeprefix("\ufeff").replace("\r\n", "\n").replace("\r", "\n")
    return [unicodedata.normalize("NFC", line) for line in text.split("\n")]


def check_diagnostics(path, source, rules):
    found = load(path)
    if found is None:
        return []
    if not isinstance(found, list):
        problem(path, "is not a list")
        return []
    lines = clean_lines(source)
    order = []
    for number, item in enumerate(found, 1):
        where = f"diagnostic {number}"
        if not isinstance(item, dict) or set(item) != MEMBERS:
            problem(path, f"{where} does not have exactly the members {sorted(MEMBERS)}")
            continue
        code, line, column = item["code"], item["line"], item["column"]
        if code not in rules:
            problem(path, f"{where}: {code} is not in RULES.md")
        else:
            severities, fixes = rules[code]
            if item["severity"] not in severities:
                problem(path, f"{where}: {code} cannot be '{item['severity']}'")
            if item["fix"] not in fixes:
                problem(path, f"{where}: {code} cannot have the fix '{item['fix']}'")
        if type(line) is not int or type(column) is not int:
            problem(path, f"{where}: the position is not two whole numbers")
            continue
        if not 1 <= line <= len(lines):
            problem(path, f"{where}: line {line} is not in the file, which has {len(lines)}")
        elif not 1 <= column <= len(lines[line - 1]) + 1:
            problem(path, f"{where}: column {column} is not in line {line}, which has {len(lines[line - 1])} characters")
        order.append((line, column, code))
    if order != sorted(order):
        problem(path, "is not sorted by line, column and code")
    return found


def spec_sections():
    text = SPEC.read_text(encoding="utf-8")
    return set(re.findall(r"^#{2,3} (\d+(?:\.\d+)?)[. ]", text, re.M))


def target_sections():
    text = (ROOT / "spec" / "TARGETS.md").read_text(encoding="utf-8")
    return set(re.findall(r"^#{2,3} (\d+(?:\.\d+)?)[. ]", text, re.M))


def check_case(folder, rules, profiles, sections, targets_in_spec):
    names = {path.name for path in folder.iterdir()}
    for needed in ("case.json", "input.tegas", "diagnostics.json"):
        if needed not in names:
            problem(folder, f"has no {needed}")
    if not {"case.json", "input.tegas", "diagnostics.json"} <= names:
        return []
    case = load(folder / "case.json")
    found = check_diagnostics(folder / "diagnostics.json", folder / "input.tegas", rules)
    if not isinstance(case, dict):
        return found
    here = folder / "case.json"
    for name in sorted(CASE_NEEDED - set(case)):
        problem(here, f"has no '{name}'")
    for name in sorted(set(case) - CASE_ALLOWED):
        problem(here, f"has an unknown member '{name}'")

    section = str(case.get("spec", ""))
    known = section[8:] in targets_in_spec if section.startswith("TARGETS ") else section in sections
    if not known:
        problem(here, f"names section '{section}', which does not exist")

    form = case.get("format")
    if form not in ("unchanged", "changed", "refused"):
        problem(here, f"has an unknown format '{form}'")
    if (form == "changed") != ("formatted.tegas" in names):
        problem(folder, "must have formatted.tegas exactly if the format is 'changed'")
    refusing = [d for d in found if d.get("severity") == "error" and "T1001" <= str(d.get("code")) <= "T1499"]
    if (form == "refused") != bool(refusing):
        problem(folder, "must be 'refused' exactly if there is an error from T1001 to T1499")
    if form == "changed":
        if (folder / "formatted.tegas").read_bytes() == (folder / "input.tegas").read_bytes():
            problem(folder, "has a formatted.tegas that is the same as the input")
        if not any(d.get("severity") == "warning" for d in found):
            problem(folder, "is 'changed' but expects no warning")
    if form == "unchanged" and any(d.get("fix") == "safe" for d in found):
        problem(folder, "is 'unchanged' but expects a safe fix")
    if ("tree.json" in names) != ("tree-positions" in case) and "tree-positions" in case:
        problem(here, "has 'tree-positions' but there is no tree.json")

    allowed = set(CASE_FILES)
    for target, result in (case.get("targets") or {}).items():
        if target not in OUTPUTS:
            problem(here, f"names an unknown target '{target}'")
            continue
        if result not in ("written", "stops"):
            problem(here, f"has an unknown result '{result}'")
        if (result == "written") != (OUTPUTS[target] in names):
            problem(folder, f"must have {OUTPUTS[target]} exactly if '{target}' is 'written'")
        allowed.add(OUTPUTS[target])
    for name in sorted(names - allowed):
        problem(folder / name, "is not a file that a case can have")
    if any(d.get("severity") == "error" for d in found) and names & {"data.json", "model.json"}:
        problem(folder, "expects data or a model, but also an error")

    match = re.search(r"^profile: +(\S+) *\r?$", (folder / "input.tegas").read_bytes().decode("utf-8", "replace"), re.M)
    unknown = any(d.get("code") == "T2001" for d in found)
    if match and re.fullmatch(r"[a-z][a-z0-9-]*@\d+\.\d+", match[1]) and (match[1] in profiles) == unknown:
        problem(folder, f"uses the profile {match[1]}, and T2001 does not fit that")
    return found


def check_rule_cases(rules, results):
    for code in sorted(rules):
        good = [name for name in results if re.fullmatch(rf"{code}-good(-[a-z0-9-]+)?", name)]
        bad = [name for name in results if re.fullmatch(rf"{code}-bad(-[a-z0-9-]+)?", name)]
        if not good:
            problem(CASES / "rules", f"{code} has no good case")
        if not bad:
            problem(CASES / "rules", f"{code} has no bad case")
        for name in good:
            if results[name]:
                problem(CASES / "rules" / name, "is a good case but expects a diagnostic")
        for name in bad:
            if code not in {d.get("code") for d in results[name]}:
                problem(CASES / "rules" / name, f"does not expect {code}")
    for name in results:
        if not re.fullmatch(r"T\d{4}-(good|bad)(-[a-z0-9-]+)?", name):
            problem(CASES / "rules" / name, "has a name that is not CODE-good or CODE-bad")
        elif name[:5] not in rules:
            problem(CASES / "rules" / name, "is for a rule that is not in RULES.md")


def check_samples():
    folder = HERE / "samples"
    listed = load(folder / "samples.json") or []
    used = {"samples.json"}
    for item in listed:
        for name in [item.get("file")] + ([item["data"]] if "data" in item else []):
            used.add(name)
            if not (folder / str(name)).is_file():
                problem(folder / "samples.json", f"names {name}, which is not there")
    for path in sorted(folder.iterdir()):
        if path.name not in used:
            problem(path, "is not in samples.json")


def check_profiles():
    names = set()
    for folder in (HERE / "profiles", ROOT / "profiles"):
        for path in sorted(folder.glob("*.json")):
            names.add(path.stem)
            profile = load(path)
            if isinstance(profile, dict) and f"{profile.get('name')}@{profile.get('version')}" != path.stem:
                problem(path, "has another name or version inside")
    sums = ROOT / "profiles" / "SHA256SUMS"
    listed = dict(reversed(line.split()) for line in sums.read_text(encoding="utf-8").splitlines() if line.strip())
    for path in sorted((ROOT / "profiles").glob("*.json")):
        if listed.pop(path.name, None) != hashlib.sha256(path.read_bytes()).hexdigest():
            problem(path, "does not have the hash in SHA256SUMS")
    for name in sorted(listed):
        problem(sums, f"names {name}, which is not there")
    return names


def main():
    rules = read_rules()
    profiles = check_profiles()
    check_samples()
    for folder in (HERE, ROOT / "spec", ROOT / "profiles"):
        for path in sorted(folder.rglob("*.json")):
            load(path)
    sections, targets_in_spec = spec_sections(), target_sections()
    count, rule_results = 0, {}
    for group in sorted(path for path in CASES.iterdir() if path.is_dir()):
        for folder in sorted(path for path in group.iterdir() if path.is_dir()):
            count += 1
            found = check_case(folder, rules, profiles, sections, targets_in_spec)
            if group.name == "rules":
                rule_results[folder.name] = found
    check_rule_cases(rules, rule_results)
    unique = list(dict.fromkeys(problems))
    for line in unique:
        print(line)
    print(f"{len(rules)} rules, {count} cases, {len(unique)} problems")
    return 1 if unique else 0


if __name__ == "__main__":
    sys.exit(main())
