#!/usr/bin/env python3
"""Checks the licences in the npm lock files against the list in deny.toml.

Two exceptions: the fonts (OFL-1.1), and the CSS build tool lightningcss
(MPL-2.0), which is only a development dependency and ships in nothing.
"""
import json
import pathlib
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]


def accepts(expression, allowed):
    """An SPDX expression without nested brackets."""
    choices = expression.strip("()").split(" OR ")
    return any(all(name in allowed for name in choice.strip("()").split(" AND ")) for choice in choices)


def refused(lock, allowed):
    bad = []
    for path, package in lock["packages"].items():
        if not path or package.get("link"):
            continue
        name = path.rsplit("node_modules/", 1)[-1]
        ok = set(allowed)
        if name.startswith("@fontsource"):
            ok.add("OFL-1.1")
        if (name == "lightningcss" or name.startswith("lightningcss-")) and package.get("dev"):
            ok.add("MPL-2.0")
        licence = package.get("license")
        if not isinstance(licence, str) or not accepts(licence, ok):
            bad.append(f"{name} {package.get('version', '')}: {licence}")
    return bad


def main():
    allowed = set(tomllib.loads((ROOT / "deny.toml").read_text(encoding="utf-8"))["licenses"]["allow"])
    bad = []
    for path in [ROOT / "web/package-lock.json", *ROOT.glob("bindings/*/package-lock.json")]:
        lock = json.loads(path.read_text(encoding="utf-8"))
        bad += [f"{path.relative_to(ROOT)}: {line}" for line in refused(lock, allowed)]
    if bad:
        sys.exit("licences that are not allowed:\n" + "\n".join(bad))


if __name__ == "__main__":
    main()
