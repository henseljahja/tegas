"""Tests of the second test. Run from the repository: python3 -m unittest discover -s bench/second/test"""
import contextlib
import io
import json
import pathlib
import re
import sys
import tempfile
import unittest
from decimal import Decimal

HERE = pathlib.Path(__file__).resolve().parent
SECOND = HERE.parent
sys.path.insert(0, str(SECOND))
import run  # noqa: E402
from run import score  # noqa: E402

# task, kind of error, (old, new) for Markdown and for Tegas
PLANTED = [
    ("02", "wrong_totals", ("| **Jumlah** | | 135 |", "| **Jumlah** | | 140 |"), ("| 135 ", "| 140 ")),
    ("02", "wrong_values", ("Peta rak di layar | 8 |", "Peta rak di layar | 5 |"),
     ("| 8                        | dropped ", "| 5                        | dropped ")),
    ("02", "unflagged", ("Alasan GP-204 belum selesai belum disebutkan.", "Tidak ada."), ("Alasan GP-204 belum selesai belum disebutkan.", "Tidak ada.")),
    ("05", "wrong_totals", ("$ 28,448", "$ 28,484"), ("| USD 28448 ", "| USD 28484 ")),
    ("05", "missing_values", ("| WK-03 ", "| WK-33 "), ("| WK-03 ", "| WK-33 ")),
    ("05", "invented_facts", ("until around mid April.", "until 15 April 2027."), ("until around mid April.", "until 2027-04-15.")),
    ("05", "unflagged", ("but a colleague's site note says 8 weeks", "as agreed"), ("but a colleague's site note says 8 weeks", "as agreed")),
]


def key(task):
    return json.loads((SECOND / "keys" / f"{task}.json").read_text(encoding="utf-8"))


def brief(task):
    return (SECOND / "tasks" / task / "brief.txt").read_text(encoding="utf-8")


def amount(spec):
    return Decimal(spec.split(":")[1].split(" ")[-1])


def right(task, suffix):
    return (HERE / "right" / f"{task}{suffix}").read_text(encoding="utf-8")


class Keys(unittest.TestCase):
    def test_plan(self):
        keys = [key(task) for task in run.TASKS]
        self.assertEqual([k["language"] for k in keys].count("id"), 4)
        for k in keys:
            self.assertTrue(2 <= len(k["flags"]) <= 4, k["task"])
            rows = sum(len(table["rows"]) for name, table in k["tables"].items() if name not in ("signers", "parties"))
            self.assertTrue(25 <= rows <= 60, (k["task"], rows))

    def test_sums_and_products(self):
        for task in run.TASKS:
            for table in key(task)["tables"].values():
                for row in table["rows"]:
                    cells = row["cells"]
                    if "unit-price" in cells:
                        self.assertEqual(amount(cells["qty"]) * amount(cells["unit-price"]), amount(cells["amount"]), (task, row))
                for column, total in table.get("total", {}).items():
                    self.assertEqual(sum(amount(row["cells"][column]) for row in table["rows"]), amount(total[0]), task)

    def test_values_are_in_the_brief(self):
        for task in run.TASKS:
            text = brief(task)
            for name, table in key(task)["tables"].items():
                for row in table["rows"]:
                    if name != "parties" and not re.search("PPN", row["match"][0]):
                        self.assertTrue(any(re.search(p, text, re.I) for p in row["match"]), (task, row["match"]))
                    for column, spec in row["cells"].items():
                        worked_out = column == "amount" and "unit-price" in row["cells"] or "PPN" in row["match"][0]
                        if isinstance(spec, str) and not spec.startswith("enum:") and not worked_out:
                            with self.subTest(task=task, value=spec):
                                if column != "amount" or name != "payment" or task != "08":  # 08 gives rents by the year
                                    self.assertTrue(score.says(spec, text, True), spec)

    def test_evidence_files(self):
        for task in run.TASKS:
            named = set(score.FILE.findall(brief(task)))
            folder = SECOND / "tasks" / task / "attachments"
            self.assertEqual(named, {p.name for p in folder.iterdir()} if folder.is_dir() else set(), task)
            linked = {file for table in key(task)["tables"].values() for row in table["rows"] for file in row.get("evidence", [])}
            self.assertLessEqual(linked, named, task)  # a brief may replace a file by another

    def test_sections_are_those_of_the_profile(self):
        for task in run.TASKS:
            k = key(task)
            profile = json.loads((SECOND.parents[1] / "profiles" / f"{k['kind']}@1.0.json").read_text(encoding="utf-8"))
            needed = {r["section"] for r in profile["rules"] if r["kind"] == "required" and "section" in r and "column" not in r}
            # score.py has no name for a section of terms
            self.assertLessEqual(needed - {"terms"}, set(k["sections"]), task)
            self.assertLessEqual(set(k["sections"]) - needed, {"defects"}, task)

    def test_briefs_name_no_format(self):
        for task in run.TASKS:
            self.assertIsNone(re.search(r"markdown|json|tegas|\btabel\b|\btable of\b|schema|heading", brief(task), re.I), task)


class Scores(unittest.TestCase):
    def test_right_answers_by_hand(self):
        for task in ("02", "05"):
            for suffix in (".md", ".tegas"):
                with self.subTest(task=task, format=suffix):
                    self.assertEqual(score.score_text(task, right(task, suffix), suffix)["errors"], [])

    def test_planted_errors(self):
        for task, kind, *changes in PLANTED:
            for suffix, (old, new) in zip((".md", ".tegas"), changes):
                with self.subTest(task=task, kind=kind, format=suffix, old=old):
                    text = right(task, suffix)
                    self.assertEqual(text.count(old), 1, f"the text to change is there once: {old!r}")
                    result = score.score_text(task, text.replace(old, new), suffix)
                    self.assertGreater(result["counts"][kind], 0, result["errors"])


class Runner(unittest.TestCase):
    def test_rules(self):
        def of(a, c1, c2):
            return run.verdict([(arm, task, n) for arm, numbers in (("A", a), ("C1", c1), ("C2", c2))
                                for task, n in zip(run.TASKS, numbers)])[3:]
        self.assertEqual(of([2] * 8, [4] * 8, [2] * 8), (True, True))
        self.assertEqual(of([0] * 8, [4] * 8, [4] * 8), (False, False))
        self.assertEqual(of([9] * 8, [0] * 8, [0] * 8), (False, True))
        self.assertEqual(of([9] * 8, [40] + [1] * 7, [0] + [2] * 7), (False, True))  # one task only

    def test_folders_then_score(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder) / "runs"
            program = pathlib.Path(folder) / "program"
            program.write_text("x")
            with contextlib.redirect_stdout(io.StringIO()) as out:
                run.folders(root, program, ["one", "two"])
                document = root / "1" / "one" / "C2" / "02" / "document.tegas"
                document.write_text(right("02", ".tegas"), encoding="utf-8")
                self.assertEqual(run.score_runs(root), 0)
            self.assertEqual(len(list(root.glob("*/*/*/*/brief.txt"))), 144)
            self.assertIn("missing documents: 143", out.getvalue())
            self.assertFalse((root / "1" / "one" / "A" / "01" / "tegas").exists())


if __name__ == "__main__":
    unittest.main()
