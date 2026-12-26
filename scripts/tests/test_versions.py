"""One version everywhere, so that an install gives what its name says."""
import json
import re
import tomllib
import unittest

from load import ROOT


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


class Versions(unittest.TestCase):
    def test_packages_and_the_action_have_the_version_of_the_workspace(self):
        version = tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"]
        for name in ("c", "node", "python"):
            self.assertEqual(tomllib.loads(read(f"bindings/{name}/Cargo.toml"))["package"]["version"], version, name)
        self.assertEqual(json.loads(read("bindings/node/package.json"))["version"], version)
        self.assertEqual(tomllib.loads(read("bindings/python/pyproject.toml"))["project"]["version"], version)
        self.assertEqual(re.search(r"TEGAS_VERSION: v(\S+)", read("action.yml")).group(1), version)

    def test_the_documents_name_that_version(self):
        version = tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"]
        for path in [ROOT / "README.md", *sorted((ROOT / "docs/guides").rglob("*.md"))]:
            text = path.read_text(encoding="utf-8")
            for found in re.findall(r"(?:straventa/tegas@|TEGAS_VERSION=)v([\w.]+)", text):
                self.assertEqual(found.rstrip("."), version, path.name)
        self.assertIn(f"straventa/tegas@v{version}", read("README.md"))
