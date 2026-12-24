"""Tests of the briefs, the keys and the guides."""
import json
import pathlib
import re
import sys
import unittest
from decimal import Decimal

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH))
import score  # noqa: E402

ALL = [f"{n:02}" for n in range(1, 21)]
# Values that do not stand in the brief because they follow from it.
WORKED_OUT = re.compile(r"money:|period:|count:(31|40|18|45)$|count:1$")


def key(task):
    return json.loads((BENCH / "keys" / f"{task}.json").read_text(encoding="utf-8"))


def brief(task):
    return (BENCH / "tasks" / task / "brief.txt").read_text(encoding="utf-8")


def amount(spec):
    return Decimal(spec.split(":")[1].split(" ")[-1])


class KeyTest(unittest.TestCase):
    def test_plan(self):
        keys = [key(task) for task in ALL]
        kinds = [k["kind"] for k in keys]
        self.assertEqual({kind: kinds.count(kind) for kind in kinds}, dict.fromkeys(("uat", "deliverable", "contract", "sprint", "minutes"), 4))
        self.assertEqual([k["language"] for k in keys].count("id"), 10)
        self.assertGreaterEqual(sum(bool(k["flags"]) for k in keys), 6)

    def test_sums_and_products(self):
        for task in ALL:
            for name, table in key(task)["tables"].items():
                for row in table["rows"]:
                    cells = row["cells"]
                    if "unit-price" in cells:
                        self.assertEqual(amount(cells["qty"]) * amount(cells["unit-price"]), amount(cells["amount"]), (task, row))
                for column, total in table.get("total", {}).items():
                    rows = [amount(row["cells"][column]) for row in table["rows"] if row["cells"][column]]
                    self.assertEqual(sum(rows), amount(total[0]), (task, name))
            value = key(task)["fields"].get("value")
            if value:
                total = key(task)["tables"]["payment"]["total"]["amount"][0]
                self.assertIn(total, value["any"] if isinstance(value, dict) else [value])

    def test_values_are_in_the_brief(self):
        for task in ALL:
            text = brief(task)
            k = key(task)
            specs = [spec for spec in k["fields"].values() if isinstance(spec, str)]
            specs += [spec for table in k["tables"].values() for row in table["rows"] for column, spec in row["cells"].items()
                      if isinstance(spec, str) and not spec.startswith("enum:")]
            for spec in specs:
                with self.subTest(task=task, value=spec):
                    if spec.startswith("period:"):
                        self.assertTrue(score.says(spec, text))
                    elif not WORKED_OUT.match(spec):
                        self.assertTrue(score.says(spec, text, True), spec)

    def test_every_row_is_in_the_brief(self):
        for task in ALL:
            for name, table in key(task)["tables"].items():
                for row in table["rows"]:
                    if name != "payment":  # payments may get words of their own
                        self.assertTrue(any(re.search(p, brief(task), re.I) for p in row["match"]), (task, name, row["match"]))

    def test_evidence_files(self):
        for task in ALL:
            named = set(score.FILE.findall(brief(task)))
            folder = BENCH / "tasks" / task / "attachments"
            self.assertEqual(named, {p.name for p in folder.iterdir()} if folder.is_dir() else set(), task)
            linked = {file for table in key(task)["tables"].values() for row in table["rows"] for file in row.get("evidence", [])}
            self.assertEqual(named, linked, task)

    def test_sections_are_those_of_the_profile(self):
        for task in ALL:
            k = key(task)
            profile = json.loads((BENCH.parent / "profiles" / f"{k['kind']}@1.0.json").read_text(encoding="utf-8"))
            needed = {r["section"] for r in profile["rules"] if r["kind"] == "required" and "section" in r and "column" not in r}
            self.assertLessEqual(needed, set(k["sections"]), task)
            self.assertLessEqual(set(k["sections"]) - needed, {"defects", "cost"}, task)

    def test_briefs_name_no_format(self):
        for task in ALL:
            self.assertIsNone(re.search(r"markdown|json|tegas|\btabel\b|\btable of\b|schema|heading", brief(task), re.I), task)


class GuideTest(unittest.TestCase):
    def test_same_rules_and_length(self):
        texts = {name: (BENCH / "guides" / f"{name}.md").read_text(encoding="utf-8") for name in "ABC"}
        shared = {text[text.index("## What to write"):text.index("## How to write it")] for text in texts.values()}
        self.assertEqual(len(shared), 1)
        words = [len(text.split()) for text in texts.values()]
        self.assertLess(max(words) / min(words), 1.15, words)

    def test_examples_are_right(self):
        sys.path.insert(0, str(BENCH / "check"))
        import check
        import subprocess
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            for name in ("speed.png", "handover.pdf"):
                (folder / name).write_text("x")
            example = re.search(r"```json\n(.*?)```", (BENCH / "guides/B.md").read_text(encoding="utf-8"), re.S)[1]
            self.assertEqual(check.check(example, folder), [])
            program = BENCH / "bin" / "tegas"
            if not program.is_file():
                self.skipTest("bench/bin/tegas is not there")
            example = re.search(r"```text\n(---\n.*?)```", (BENCH / "guides/C.md").read_text(encoding="utf-8"), re.S)[1]
            (folder / "a.tegas").write_text(example, encoding="utf-8")
            result = subprocess.run([program, "check", folder / "a.tegas"], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout)


if __name__ == "__main__":
    unittest.main()
