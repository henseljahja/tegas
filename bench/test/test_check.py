"""Tests that the checkers of B and C ask for the same things."""
import copy
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path[:0] = [str(BENCH / "check"), str(HERE)]
import check  # noqa: E402
import convert  # noqa: E402

TEGAS = BENCH / "bin" / "tegas"
KINDS = {"uat": "01", "deliverable": "08", "contract": "11", "sprint": "13", "minutes": "17"}
# The tasks where the brief leaves out a value that the rules ask for.
GAPS = {"02", "07", "15", "18"}


def right(task):
    return json.loads((HERE / "right" / f"{task}.json").read_text(encoding="utf-8"))


def attachments(task):
    folder = BENCH / "tasks" / task / "attachments"
    return folder if folder.is_dir() else BENCH / "tasks" / task


def errors_b(data, task):
    return check.check(json.dumps(data), attachments(task))


def errors_c(data, task):
    with tempfile.TemporaryDirectory() as folder:
        path = pathlib.Path(folder) / "a.tegas"
        path.write_text(convert.tegas(data), encoding="utf-8")
        done = subprocess.run([TEGAS, "check", "--attachments", attachments(task), "--format", "json", path], capture_output=True, text=True)
        found = json.loads(done.stdout)["files"][0]["diagnostics"]
        return [(d["code"], d["message"]) for d in found if d["severity"] == "error"]


def section(data, name):
    return data[name]["rows"] if isinstance(data[name], dict) else data[name]


def changes(kind):
    """(what, change) for each rule of the profile, and for the spelling of values."""
    profile = json.loads((BENCH.parent / "profiles" / f"{kind}@1.0.json").read_text(encoding="utf-8"))
    under = lambda name: name.replace("-", "_")
    base = right(KINDS[kind])
    for rule in profile["rules"]:
        name, column, field = (under(rule.get(part, "")) for part in ("section", "column", "field"))
        what = rule["kind"], name or field, column
        if rule["kind"] == "required" and field:
            yield what, lambda d: d.pop(field)
        elif rule["kind"] == "required" and not column:
            yield what, lambda d: d.pop(name)
        elif rule["kind"] == "required":
            yield what, lambda d: section(d, name)[0].pop(column)
        elif rule["kind"] == "required-when":
            when, values = under(rule["when"]["column"]), rule["when"]["in"]
            yield what, lambda d: next(row for row in section(d, name) if row[when] in values).pop(column)
        elif rule["kind"] == "unique":
            yield what, lambda d: section(d, name)[1].update({column: section(d, name)[0][column]})
        elif rule["kind"] == "min-count" and name:
            yield what, lambda d: section(d, name).__delitem__(slice(rule["min"] - 1, None))
        elif rule["kind"] == "min-count":
            yield what, lambda d: d["definitions"].clear()
        elif rule["kind"] == "total-required":
            yield what, lambda d: d[name].pop("total")
            yield ("wrong total", name, ""), lambda d: d[name].update(total=d[name]["total"] + 1 if isinstance(d[name]["total"], int) else "IDR 1000")
        elif rule["kind"] == "product":
            yield what, lambda d: section(d, name)[0].update(qty=section(d, name)[0]["qty"] + 1)
        elif rule["kind"] == "total-equals":
            yield what, lambda d: d.update({field: "IDR 1000"})
        else:
            raise AssertionError(f"a new rule kind: {rule}")
    wrong = {"date": "13 Nov 2026", "period": "2026-12-31/2026-01-01", "version": "v2", "money": "Rp 1.500.000", "time": "9:30", "count": "24a"}
    for field, kind_of in profile["fields"].items():
        if under(field) in base and kind_of in wrong:
            yield ("spelling", field, ""), lambda d: d.update({under(field): wrong[kind_of]})
    wrong = {"date": "15 Des 2026", "email": "Lina@Harbour", "money": "Rp 5.000", "npwp": "01.122.334.4-556.000", "id": "a b"}
    for name, columns in profile["columns"].items():
        for column, kind_of in columns.items():
            if under(name) in base and under(column) in section(base, under(name))[0] and (kind_of in wrong or kind_of.startswith("enum:")):
                yield ("spelling", name, column), lambda d: section(d, under(name))[0].update({under(column): wrong.get(kind_of, "Oke")})
    if "evidence" in str(profile["columns"]):
        name = "results" if kind == "uat" else "deliverables"
        yield ("evidence is attached", name, ""), lambda d: d[name][0].update(evidence=["other.png"])
        yield ("ids are used once", name, ""), lambda d: d[name][1].update(id=d[name][0]["id"])
    if kind == "uat":
        yield ("a reference has a target", "", ""), lambda d: d["defects"][0].update(test="BK-99")


class CheckTest(unittest.TestCase):
    def test_right_documents(self):
        for n in range(1, 21):
            task = f"{n:02}"
            with self.subTest(task=task):
                found = errors_b(right(task), task)
                self.assertEqual(len(found), task in GAPS, found)
                if TEGAS.is_file():
                    found = errors_c(right(task), task)
                    self.assertEqual(len(found), task in GAPS, found)

    def test_same_rules(self):
        """Each rule of a profile, broken once, is an error for both checkers."""
        count = 0
        for kind, task in KINDS.items():
            for what, change in changes(kind):
                data = copy.deepcopy(right(task))
                change(data)
                count += 1
                with self.subTest(kind=kind, what=what):
                    self.assertNotEqual(errors_b(data, task), [])
                    if TEGAS.is_file():
                        self.assertNotEqual(errors_c(data, task), [])
        self.assertGreater(count, 100)

    def test_untagged_total_and_subtotal(self):
        data = right("08")
        data["cost"]["rows"].insert(1, {"item": "Total", "qty": 1, "unit_price": "IDR 5", "amount": "IDR 5"})
        self.assertIn("looks like a total", str(errors_b(data, "08")))
        data = right("08")
        data["cost"]["rows"][7]["subtotal"] = "IDR 1"
        self.assertIn("add up to IDR 86975000", str(errors_b(data, "08")))

    def test_shape(self):
        for text in ("", "{", "[]", '{"kind": "poem"}', '{"kind": "uat", "kind": "uat"}'):
            self.assertEqual(len(check.check(text, BENCH)), 1, text)
        for value in (None, 1, "x", [], {}, [1], [[]], True):
            for name in right("08"):
                check.check(json.dumps({**right("08"), name: value}), BENCH)  # never a crash
        self.assertIn("other_sections", str(errors_b({**right("08"), "foo": "x"}, "08")))


if __name__ == "__main__":
    unittest.main()
