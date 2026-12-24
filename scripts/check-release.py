#!/usr/bin/env python3
"""A release needs a tag that is the version, on a commit of main.

Usage: scripts/check-release.py TAG COMMIT
"""
import pathlib
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]


def check_tag(root, tag):
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    version = manifest["workspace"]["package"]["version"]
    if tag != f"v{version}":
        sys.exit(f"the tag {tag} is not v{version}, the version in Cargo.toml")


def main(tag, commit):
    check_tag(ROOT, tag)
    on_main = subprocess.run(["git", "-C", str(ROOT), "merge-base", "--is-ancestor", commit, "origin/main"])
    if on_main.returncode:
        sys.exit(f"the commit {commit} of the tag {tag} is not on main")


if __name__ == "__main__":
    main(*sys.argv[1:])
