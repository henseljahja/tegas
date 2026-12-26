"""Every example of the skill passes `tegas check`, and its table of spellings is true.

The program is $TEGAS, or else the one that `cargo test` or `cargo build` made."""
import json
import os
import pathlib
import re
import subprocess
import tempfile
import unittest

from load import ROOT

SKILL = (ROOT / "skills" / "tegas" / "SKILL.md").read_text(encoding="utf-8")
EXAMPLES = re.findall(r"^```tegas\n(.*?)^```$", SKILL, re.M | re.S)


def program():
    name = "tegas.exe" if os.name == "nt" else "tegas"
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    found = [pathlib.Path(os.environ["TEGAS"])] if "TEGAS" in os.environ else [target / kind / name for kind in ("debug", "release")]
    found = [path for path in found if path.is_file()]
    if not found:
        raise AssertionError("No tegas program. Run `cargo build -p tegas-cli`, or set TEGAS to its path.")
    return max(found, key=lambda path: path.stat().st_mtime)


def check(text):
    """The codes of the errors and warnings. The files that the text names are taken to be there."""
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        for name in re.findall(r"[\w-]+\.(?:png|pdf)", text):
            (folder / name).write_text("x", encoding="utf-8")
        (folder / "a.tegas").write_text(text, encoding="utf-8", newline="\n")
        done = subprocess.run([program(), "check", "--format", "json", folder / "a.tegas"],
                              capture_output=True, text=True, encoding="utf-8")
    return [found["code"] for found in json.loads(done.stdout)["files"][0]["diagnostics"]]


class Skill(unittest.TestCase):
    def test_front_matter(self):
        front = re.match(r"---\nname: (.+)\ndescription: (.+)\n", SKILL)
        self.assertEqual(front[1], "tegas")
        self.assertLessEqual(len(front[2]), 1024)
        self.assertNotIn(": ", front[2], "a colon and a space would break the YAML")
        self.assertLessEqual(len(SKILL.split()), 2500)

    def test_examples_pass(self):
        self.assertEqual(len(EXAMPLES), 2)
        self.assertEqual(len(EXAMPLES), len(re.findall(r"^---\nformat:", SKILL, re.M)), "each document is a tegas block")
        for example in EXAMPLES:
            with self.subTest(title=example.split("\n")[3]):
                self.assertEqual(check(example), [])

    def test_spellings(self):
        rows = re.findall(r"^\| `(\w+)` \| (.+?) \| (.+?) \|$", SKILL, re.M)
        self.assertGreaterEqual(len(rows), 10)
        for kind, right, wrong in rows:
            for values, codes in ((right, []), (wrong, ["T1502"])):
                for value in re.findall(r"`([^`]+)`", values):
                    with self.subTest(type=kind, value=value):
                        self.assertEqual(check(f"{EXAMPLES[0]}\n[{value}]{{{kind}}}\n"), codes)


if __name__ == "__main__":
    unittest.main()
