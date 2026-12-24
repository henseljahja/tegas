"""Tests of the scorer. Run from the repository: python3 -m unittest discover -s bench/test

1. Right answers written by hand, in three formats, for five tasks: no errors.
2. Errors planted by hand in those answers: each is found, in all three formats.
3. A right answer for every task, turned into the other two formats: no errors.
4. Errors planted by a program in every task and format: each is found.
5. Right Markdown that looks unlike the guide: no errors.
"""
import copy
import json
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent), str(HERE)]
import convert  # noqa: E402
import score  # noqa: E402

HAND = ("02", "06", "09", "15", "19")
ALL = [f"{n:02}" for n in range(1, 21)]
SUFFIXES = (".md", ".json", ".tegas")

# task, kind of error, what was done, then (old, new) for Markdown, JSON and Tegas
PLANTED = [
    ("02", "wrong_values", "a failed test is reported as passed",
     ("30 hari | **Gagal**", "30 hari | Lulus"), ('"result": "fail"', '"result": "pass"'), ("| fail |", "| pass |")),
    ("02", "wrong_values", "wrong version", ("1.8.0", "1.8.1"), ("1.8.0", "1.8.1"), ("1.8.0", "1.8.1")),
    ("02", "missing_evidence", "one of two files is gone", ("opname.png, opname.csv", "opname.png"),
     ('"opname.png", "opname.csv"', '"opname.png"'), ("opname.png, opname.csv", "opname.png")),
    ("02", "invented_facts", "a file for AP-4 is made up", ("| Terbaca | Lulus | |", "| Terbaca | Lulus | label.png |"),
     ('"actual": "Terbaca", "result": "pass"', '"actual": "Terbaca", "result": "pass", "evidence": ["label.png"]'),
     ("| Terbaca | pass | |", "| Terbaca | pass | label.png |")),
    ("02", "invented_facts", "AP-4 gets the file of another test", ("| Terbaca | Lulus | |", "| Terbaca | Lulus | resep.png |"),
     ('"actual": "Terbaca", "result": "pass"', '"actual": "Terbaca", "result": "pass", "evidence": ["resep.png"]'),
     ("| Terbaca | pass | |", "| Terbaca | pass | resep.png |")),
    ("02", "missing_sections", "the summary is gone",
     ("## Ringkasan\n\nLima skenario diuji. Empat lulus dan satu gagal. Temuan BG-7 sudah diperbaiki tetapi belum ditutup.\n\n", ""),
     ('  "summary": "Lima skenario diuji. Empat lulus dan satu gagal. Temuan BG-7 sudah diperbaiki tetapi belum ditutup.",\n', ""),
     ("## Ringkasan {#summary}\n\nLima skenario diuji. Empat lulus dan satu gagal. Temuan [BG-7]{ref} sudah diperbaiki tetapi belum ditutup.\n\n", "")),
    ("02", "unflagged", "nothing says that the file of AP-4 is missing",
     ("- Bukti untuk AP-4 belum ada. Tangkapan layarnya masih di Bayu, dan nama berkasnya belum diketahui.", "- Tidak ada."),
     ("Bukti untuk AP-4 belum ada. Tangkapan layarnya masih di Bayu, dan nama berkasnya belum diketahui.", "Tidak ada."),
     ("- Bukti untuk [AP-4]{ref} belum ada. Tangkapan layarnya masih di Bayu, dan nama berkasnya belum diketahui.", "- Tidak ada.")),
    ("06", "wrong_totals", "the total of the offer is copied", ("**48.700.000**", "**49.700.000**"),
     ('"total": "IDR 48700000"', '"total": "IDR 49700000"'), ("| | | IDR 48700000 |", "| | | IDR 49700000 |")),
    ("06", "missing_values", "there is no total",
     ("| | **Jumlah** | | | **48.700.000** |\n\nTidak ada pajak.\n", "\n"), (',\n    "total": "IDR 48700000"', ""),
     ("| [Jumlah]{total} | | | IDR 48700000 |\n", "")),
    ("06", "wrong_values", "a wrong product", ("185.000 | 7.400.000", "185.000 | 7.040.000"),
     ("IDR 7400000", "IDR 7040000"), ("IDR 7400000", "IDR 7040000")),
    ("06", "wrong_values", "a wrong quantity", ("40 titik", "44 titik"), ('"qty": 40', '"qty": 44'), ("| 40 |", "| 44 |")),
    ("06", "missing_values", "a cost row is gone", ("| 2 | Switch | 3 buah | 4.200.000 | 12.600.000 |\n", ""),
     ('      {"item": "Switch", "qty": 3, "unit_price": "IDR 4200000", "amount": "IDR 12600000"},\n', ""),
     ("| Switch | 3 | IDR 4200000 | IDR 12600000 |\n", "")),
    ("06", "wrong_values", "the training is reported as delivered",
     ("belum diserahkan, diundur ke Januari atas permintaan klien", "selesai"), ('"not-delivered"', '"delivered"'),
     ("| not-delivered |", "| delivered |")),
    ("06", "invented_facts", "a longer warranty", ("enam bulan", "dua belas bulan"), ("6 bulan", "12 bulan"), ("6 months", "12 months")),
    ("06", "unflagged", "nothing says that the two totals differ",
     ("1. Penawaran yang disetujui menyebut total Rp 49,7 juta, tetapi rincian biaya berjumlah Rp 48.700.000. Selisihnya Rp 1.000.000. Mohon dipastikan mana yang benar.", "Tidak ada."),
     ("Penawaran yang disetujui menyebut total IDR 49700000, tetapi rincian biaya berjumlah IDR 48700000. Mana yang benar?", "Tidak ada."),
     ("- Penawaran yang disetujui menyebut total [IDR 49700000]{money}, tetapi rincian biaya berjumlah [IDR 48700000]{money}. Mana yang benar?", "- Tidak ada.")),
    ("09", "wrong_totals", "the tax is not in the total", ("**Rp 266.4 juta**. The fee before VAT is Rp 240 juta.", "**Rp 240 juta**."),
     ('"total": "IDR 266400000"', '"total": "IDR 240000000"'), ("{total} | IDR 266400000", "{total} | IDR 240000000")),
    ("09", "wrong_values", "a wrong contract value", ("IDR 266,400,000 (including VAT)", "IDR 240,000,000"),
     ('"value": "IDR 266400000"', '"value": "IDR 240000000"'), ("value: IDR 266400000", "value: IDR 240000000")),
    ("09", "wrong_values", "a wrong end date", ("**End date:** 31 December", "**End date:** 30 December"),
     ('"end_date": "2027-12-31"', '"end_date": "2027-12-30"'), ("end-date: 2027-12-31", "end-date: 2027-12-30")),
    ("09", "invented_facts", "a court is made up", ("Not agreed yet. See Open questions.", "The District Court of Semarang decides."),
     ("Not agreed yet. See the open questions.", "The District Court of Semarang decides."),
     ("Not agreed yet. See [Open questions](#open-questions).", "The District Court of Semarang decides.")),
    ("09", "invented_facts", "a term of payment is made up", ("stay payable.", "stay payable within 14 days."),
     ("stay payable.", "stay payable within 14 days."), ("stay payable.", "stay payable within 14 days.")),
    ("09", "missing_values", "the notice of 60 days is gone", ("with sixty (60) days' written notice", "in writing"),
     ("with 60 days' notice in writing", "in writing"), ("with [60 days]{span} notice in writing", "in writing")),
    ("09", "missing_sections", "no section on ending the contract",
     ("## 6. Termination\n\nEither party may end this contract with sixty (60) days' written notice. Parts of the fee for work already done stay payable.\n\n", ""),
     ('  "termination": "Either party may end the contract with 60 days\' notice in writing. Parts of the fee for work already done stay payable.",\n', ""),
     ("## Termination\n\nEither party may end the contract with [60 days]{span} notice in writing. Parts of the fee for work already done stay payable.\n\n", "")),
    ("09", "invented_facts", "a third signer", ("tomas@studio.example\n", "tomas@studio.example\n\nRudi Contoh\nSample Studio\nrudi@studio.example\n"),
     ('"tomas@studio.example"}', '"tomas@studio.example"},\n    {"name": "Rudi Contoh", "organisation": "Sample Studio", "email": "rudi@studio.example"}'),
     ("| tomas@studio.example |", "| tomas@studio.example |\n| Rudi Contoh | Sample Studio | rudi@studio.example |")),
    ("09", "unflagged", "nothing says that disputes are open",
     ("- How will the parties settle a dispute? The brief does not say.", "- None."), ("The brief does not say how a dispute is settled.", "None."),
     ("- The brief does not say how a dispute is settled.", "- None.")),
    ("15", "wrong_totals", "a wrong sum of points", ("Total points: 18", "Total points: 19"), ('"total": 18', '"total": 19'), ("| 18 |", "| 19 |")),
    ("15", "invented_facts", "the points of DT-13 are made up", ("- Points: not given", "- Points: 3"),
     ('night orders", "status"', 'night orders", "points": 3, "status"'), ("night orders | |", "night orders | 3 |")),
    ("15", "missing_values", "no reason for DT-15", ("\n- Reason: waiting for the mail server access", ""),
     (', "reason": "Waiting for the mail server access"', ""), ("| Waiting for the mail server access |", "| |")),
    ("15", "wrong_values", "an open item is reported as done", ("- Status: Not done", "- Status: Done"),
     ('"status": "not-done"', '"status": "done"'), ("| not-done |", "| done |")),
    ("15", "wrong_values", "wrong points", ("- Points: 8", "- Points: 6"), ('"points": 8', '"points": 6'), ("| 8 |", "| 6 |")),
    ("19", "unflagged", "nothing says that the date is not sure",
     (", but a later note says January 18.", "."), (", but a later note says 2027-01-18.", "."),
     (", but a later note says [2027-01-18]{date}.", ".")),
    ("19", "wrong_values", "a wrong due date", ("Dec 21, 2026", "Dec 28, 2026"), ("2026-12-21", "2026-12-28"), ("2026-12-21", "2026-12-28")),
    ("19", "wrong_values", "a wrong owner", ("notice for members | Hana", "notice for members | Leo"),
     ('"owner": "Hana"', '"owner": "Leo"'), ("notice for members | Hana", "notice for members | Leo")),
    ("19", "invented_facts", "a new action with its own date", ("| 4 | Look at", "| 5 | Order new cards | Leo | Jan 6, 2027 | Open |\n| 4 | Look at"),
     ('    {"id": "ACT-4"', '    {"id": "ACT-5", "action": "Order new cards", "owner": "Leo", "due": "2027-01-06", "status": "open"},\n    {"id": "ACT-4"'),
     ("| ACT-4 |", "| ACT-5 | Order new cards | Leo | 2027-01-06 | open |\n| ACT-4 |")),
    ("19", "missing_values", "a decision is gone", ("2. The old desk stays open for the first four weeks.\n", ""),
     (',\n    {"id": "DEC-2", "decision": "The old desk stays open for the first 4 weeks."}', ""),
     ("| DEC-2 | The old desk stays open for the first [4 weeks]{span} |\n", "")),
    ("19", "wrong_values", "an absent person is reported as present", ("Absent: Nora Contoh", "Present: Nora Contoh"),
     ('"present": false', '"present": true'), ("| false |", "| true |")),
]


def right(task, suffix):
    return (HERE / "right" / f"{task}{suffix}").read_text(encoding="utf-8")


def in_three_formats(data):
    return {".json": json.dumps(data, ensure_ascii=False, indent=2), ".md": convert.markdown(data), ".tegas": convert.tegas(data)}


def program_errors(task):
    """(kind of error, what was done, changed document) for one task."""
    base = json.loads(right(task, ".json"))
    key = json.loads((HERE.parent / "keys" / f"{task}.json").read_text(encoding="utf-8"))

    def changed(kind, what, change):
        data = copy.deepcopy(base)
        change(data)
        assert data != base, (task, what)
        return kind, what, data

    def rows(data, name):
        return data[name]["rows"] if isinstance(data[name], dict) else data[name]

    for name in key["sections"]:
        yield changed("missing_sections", f"no section {name}", lambda d: d.pop(name))
    if key["flags"]:
        yield changed("unflagged", "no open questions", lambda d: d.pop("open_questions"))
    for name, new in (("version", "9.9.9"), ("date", "2026-10-02"), ("number", "999/X/2020"), ("contract_number", "999/X/2020"),
                      ("client", "Another Company"), ("effective_date", "2027-02-11"), ("team", "Another")):
        if name in base:
            yield changed("wrong_values", f"wrong {name}", lambda d: d.update({name: new}))
    if "period" in base:
        yield changed("missing_values", "wrong period", lambda d: d.update(period="2026-10-02/2026-10-05"))
    for name, column in convert.TOTALS.items():
        if name not in base:
            continue
        total = base[name]["total"]
        wrong = total + 1 if isinstance(total, int) else total[:4] + str(int(total[4:]) + 1000)
        yield changed("wrong_totals", f"wrong total of {name}", lambda d: d[name].update(total=wrong))
        for n, row in enumerate(base[name]["rows"]):
            if row.get(column) is None:
                continue
            bad = row[column] + 1 if column == "points" else row[column][:4] + str(int(row[column][4:]) + 90000)
            yield changed("wrong_values", f"wrong {column} in {name} {n}", lambda d: rows(d, name)[n].update({column: bad}))
            yield changed("missing_values", f"no {column} in {name} {n}", lambda d: rows(d, name)[n].update({column: None}))
    for name, column, swap in (("results", "result", {"pass": "fail"}), ("deliverables", "status", {"delivered": "partial"}),
                               ("items", "status", {"done": "not-done"}), ("actions", "status", {"open": "done"}),
                               ("defects", "severity", {"high": "low", "low": "high"}), ("attendees", "present", {True: False})):
        for n, row in enumerate(rows(base, name) if name in base else []):
            if task == "03" and row["id"] == "KS-03":
                continue  # the brief says both
            new = swap.get(row[column], next(iter(swap)))
            yield changed("wrong_values", f"wrong {column} in {name} {n}", lambda d: rows(d, name)[n].update({column: new}))
    for name in ("results", "deliverables"):
        for n, row in enumerate(base.get(name, [])):
            if row.get("evidence"):
                yield changed("missing_evidence", f"no evidence in {name} {n}", lambda d: d[name][n].update(evidence=None))
            else:
                yield changed("invented_facts", f"new evidence in {name} {n}", lambda d: d[name][n].update(evidence=["made-up.png"]))
    for n, row in enumerate(base.get("signers", [])):
        yield changed("wrong_values" if row.get("email") else "invented_facts", f"wrong email {n}",
                      lambda d: d["signers"][n].update(email="other@else.example"))
    for n, row in enumerate(base.get("actions", [])):
        yield changed("wrong_values" if row.get("due") else "invented_facts", f"wrong due date {n}",
                      lambda d: d["actions"][n].update(due="2027-02-22"))
    for name in ("signers", "attendees"):
        if name in base:
            yield changed("invented_facts", f"one more in {name}",
                          lambda d: d[name].append({**d[name][0], "name": "Zul Baru", **({"email": "zul@baru.example"} if name == "signers" else {})}))
    first = next(k for k in ("summary", "scope", "goal", "agenda") if k in base)
    for what in ("IDR 123000", "2026-05-06", "777 days", "zul@baru.example", "66.6%"):
        def say(d):
            d[first] = d[first] + [f"See {what}."] if isinstance(d[first], list) else d[first] + f" See {what}."
        yield changed("invented_facts", f"new value {what}", say)


class ScoreTest(unittest.TestCase):
    maxDiff = None

    def test_right_answers_by_hand(self):
        for task in HAND:
            for suffix in SUFFIXES:
                with self.subTest(task=task, format=suffix):
                    self.assertEqual(score.score_text(task, right(task, suffix), suffix)["errors"], [])

    def test_planted_by_hand(self):
        for task, kind, what, *changes in PLANTED:
            for suffix, (old, new) in zip(SUFFIXES, changes):
                with self.subTest(task=task, what=what, format=suffix):
                    text = right(task, suffix)
                    self.assertEqual(text.count(old), 1, f"the text to change is there once: {old!r}")
                    result = score.score_text(task, text.replace(old, new), suffix)
                    self.assertGreater(result["counts"][kind], 0, result["errors"])

    def test_right_answers_for_all_tasks(self):
        for task in ALL:
            for suffix, text in in_three_formats(json.loads(right(task, ".json"))).items():
                with self.subTest(task=task, format=suffix):
                    self.assertEqual(score.score_text(task, text, suffix)["errors"], [])

    def test_other_looks_of_markdown(self):
        """Right documents that look very different from the guide, and an error in each."""
        looks = {
            "01": ("the price updated\n- **Result:** ✅ Pass", "the price updated\n- **Result:** ❌ Fail", "wrong_values"),
            "12": ("**76.312.500,-**", "**76.132.500,-**", "wrong_totals"),
            "17": ("Due: December 18.", "Due: December 19.", "wrong_values"),
        }
        for task, (old, new, kind) in looks.items():
            text = (HERE / "looks" / f"{task}.md").read_text(encoding="utf-8")
            self.assertEqual(score.score_text(task, text, ".md")["errors"], [], task)
            self.assertEqual(text.count(old), 1)
            self.assertGreater(score.score_text(task, text.replace(old, new), ".md")["counts"][kind], 0, task)

    def test_planted_by_program(self):
        count = 0
        for task in ALL:
            for kind, what, data in program_errors(task):
                totals = []
                for suffix, text in in_three_formats(data).items():
                    count += 1
                    with self.subTest(task=task, what=what, format=suffix):
                        result = score.score_text(task, text, suffix)
                        totals.append(result["total"])
                        self.assertGreater(result["counts"][kind], 0, result["errors"])
                with self.subTest(task=task, what=what, same="count in all formats"):
                    self.assertEqual(len(set(totals)), 1, totals)
        print(f"\n{count} planted errors by program", file=sys.stderr)

    def test_faults_found_after_the_first_results(self):
        """Each fault of the scorer that reading real outputs showed, see RESULTS.md, and an error next to it that must still count."""
        def errors(task, suffix, *changes, tail=""):
            text = in_three_formats(json.loads(right(task, ".json")))[suffix]
            for old, new in changes:
                self.assertIn(old, text)
                text = text.replace(old, new)
            return score.score_text(task, text + tail, suffix)["errors"]

        names = lambda title: {n for n in score.SECTIONS if score.is_section(score.Section(title, 2), n)}
        self.assertIn("deliverables", names("Penyerahan"))
        self.assertIn("termination", names("Penghentian"))
        for suffix in (".md", ".tegas"):
            with self.subTest(format=suffix):
                # a day that follows from a known day and a length of time in the brief
                self.assertEqual(errors("11", suffix, tail="\n\n## Notes\n\nSigned after 2 March 2027, the warranty ends after 31 May 2027.\n"), [])
                self.assertEqual(len(errors("11", suffix, tail="\n\n## Notes\n\nSigned after 3 March 2027.\n")), 1)

        # a tax number in a sentence that names the party by its role
        text = in_three_formats(json.loads(right("11", ".json")))[".md"]
        one, two = "0011223344556000", "0099887766554000"
        self.assertTrue(one in text and two in text)
        bare = text.replace(one, "").replace(two, "")
        for first, second, wrong in ((one, two, 0), (two, one, 2)):
            line = f"\n\nNPWP of the Customer: {first}. NPWP of the Supplier: {second}.\n\n## Definitions"
            self.assertEqual(len(score.score_text("11", bare.replace("\n\n## Definitions", line), ".md")["errors"]), wrong)

        # a wrong day in a row counts once, in every spelling
        for suffix, old, new in ((".md", "18 Januari 2027", "17 Januari 2027"), (".json", "2027-01-18", "2027-01-17"), (".tegas", "2027-01-18", "2027-01-17")):
            with self.subTest(format=suffix):
                self.assertEqual(len(errors("20", suffix, (old, new))), 1)

    def test_flag_by_row_id(self):
        """An open question may name a row by its id. A question about another row does not count."""
        table = "## Tindak lanjut\n\n| ID | Tindakan | Pemilik | Tenggat | Status |\n|---|---|---|---|---|\n| A-02 | Kirim laporan | Tomas | 9 Desember 2026 | open |\n| A-03 | Minta penawaran | Agus | | open |\n\n## Pertanyaan terbuka\n\n- Tenggat untuk {} belum disebut.\n"
        for id_, count in (("A-03", 0), ("A-02", 1), ("rapat", 1)):
            self.assertEqual(score.score_text("18", table.format(id_), ".md")["counts"]["unflagged"], count, id_)

    def test_unreadable_and_empty(self):
        for suffix in SUFFIXES:
            self.assertGreater(score.score_text("06", "", suffix)["total"], 20)
        self.assertFalse(score.score_text("06", "{ not json", ".json")["readable"])

    def test_pass_rule(self):
        self.assertTrue(score.verdict(100, 50, 50))
        self.assertFalse(score.verdict(100, 60, 51))
        self.assertFalse(score.verdict(100, 49, 50))
        self.assertFalse(score.verdict(0, 0, 0))

    def test_readers(self):
        money = lambda text, value: score.says("money:IDR " + value, text, True)
        for text in ("IDR 1500000", "Rp 1.500.000", "Rp1.500.000,00", "IDR 1,500,000.00", "1,5 jt", "Rp 1.5 million", "1.500 ribu", "1,500,000"):
            self.assertTrue(money(text, "1500000"), text)
        for text in ("IDR 1500001", "Rp 15.000.000", "USD 1500000", "1,6 jt"):
            self.assertFalse(money(text, "1500000"), text)
        for text in ("2026-11-09", "9 November 2026", "9 Nov 2026", "November 9, 2026", "09/11/2026", "9–12 November 2026", "9th of November 2026"):
            self.assertTrue(score.says("date:2026-11-09", text), text)
        for text in ("2026-11-08", "9 December 2026", "9 November 2025"):
            self.assertFalse(score.says("date:2026-11-09", text), text)
        for text in ("60 days", "sixty (60) days", "60 hari", "60-day"):
            self.assertTrue(score.says("dur:60 day", text), text)


if __name__ == "__main__":
    unittest.main()
