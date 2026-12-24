#!/usr/bin/env python3
"""Score the documents of the AI writing test. Python 3 standard library only.

    python3 bench/score.py 06 output.md      score one document of task 06
    python3 bench/score.py --json 06 out.tegas
    python3 bench/score.py --runs bench/runs score all runs and apply the pass rule

The three formats are first read into one simple model: sections that hold units. A unit is a
table row, a list item, a paragraph or a sub-section. All the scoring works on that model, so
it does not know the format. The readers of numbers, dates and words accept many spellings,
in all formats, so that a document is judged by what it says and not by how it looks.
"""
import argparse
import json
import pathlib
import re
import sys
from datetime import date, timedelta
from decimal import Decimal

HERE = pathlib.Path(__file__).resolve().parent
KINDS_OF_ERROR = ("wrong_totals", "wrong_values", "missing_values", "missing_sections",
                  "missing_evidence", "invented_facts", "unflagged")
SUFFIX = {"A": ".md", "B": ".json", "C": ".tegas"}
RUNS, MODELS, TASKS = 2, 2, 20  # the plan was 3 runs, only 2 were made, see RESULTS.md
I = re.IGNORECASE

# ---------------------------------------------------------------- reading values

NUMBER = r"\d+(?:[.,]\d+)*"
WORDS = {w: n for n, pair in enumerate(
    [("zero", "nol"), ("one", "satu"), ("two", "dua"), ("three", "tiga"), ("four", "empat"), ("five", "lima"),
     ("six", "enam"), ("seven", "tujuh"), ("eight", "delapan"), ("nine", "sembilan"), ("ten", "sepuluh"),
     ("eleven", "sebelas"), ("twelve", "dua belas")]) for w in pair}
WORDS.update({"fourteen": 14, "fifteen": 15, "thirty": 30, "sixty": 60, "ninety": 90, "tiga puluh": 30,
              "enam puluh": 60, "sembilan puluh": 90})
WORD = "|".join(sorted(WORDS, key=len, reverse=True))
TIMES = {"jt": 10**6, "juta": 10**6, "million": 10**6, "mio": 10**6, "mn": 10**6, "m": 10**6, "rb": 1000,
         "ribu": 1000, "k": 1000, "thousand": 1000, "miliar": 10**9, "billion": 10**9, "bn": 10**9}
MONTHS = {}
for number, names in enumerate("""jan january januari|feb february februari|mar march maret|apr april|may mei|
jun june juni|jul july juli|aug august agu agt agustus|sep sept september|oct october okt oktober|
nov november nop nopember|dec december des desember""".replace("\n", "").split("|"), 1):
    MONTHS.update({name: number for name in names.split()})
MONTH = "|".join(sorted(MONTHS, key=len, reverse=True))


def readings(text):
    """All numbers that a written number can mean: 1.500 is 1500 or 1.5."""
    found = set()
    points, commas = text.count("."), text.count(",")
    if points and commas:
        last = max(text.rfind("."), text.rfind(","))
        whole, part = re.sub("[.,]", "", text[:last]), text[last + 1:]
        found.add(Decimal(f"{whole}.{part}"))
        if len(part) == 3:
            found.add(Decimal(whole + part))
    elif points + commas > 1:
        found.add(Decimal(re.sub("[.,]", "", text)))
    elif points + commas == 1:
        found.add(Decimal(text.replace(",", ".")))
        if re.fullmatch(r"\d{1,3}[.,]\d{3}", text):
            found.add(Decimal(re.sub("[.,]", "", text)))
    else:
        found.add(Decimal(text))
    return found


def numbers(text):
    found = [readings(m.group()) for m in re.finditer(NUMBER, text)]
    found += [{Decimal(WORDS[m.group().lower()])} for m in re.finditer(rf"\b(?:{WORD})\b", text, I)]
    for m in re.finditer(rf"({NUMBER})\s*(jt|juta|rb|ribu|k|million|mio|thousand|miliar|billion)\b", text, I):
        found.append({n * TIMES[m.group(2).lower()] for n in readings(m.group(1))})
    return found


MONEY = re.compile(
    rf"(?:(?P<before>\bIDR|\bRp\.?|\bUSD|US\$|\$)\s*-?\s*(?P<a>\d{{1,3}}(?:[  ]\d{{3}})+(?![\d.,])|{NUMBER})(?:\s*(?P<ta>jt|juta|rb|ribu|k|m|million|mio|mn|thousand|miliar|billion|bn)\b)?)"
    rf"|(?:(?<![\w.,-])(?P<b>{NUMBER})\s*(?:(?P<tb>jt|juta|rb|ribu|million|mio|thousand|miliar|billion)\b)?\s*(?P<after>rupiah|IDR|USD|dollars?|dolar)\b)"
    rf"|(?:(?<![\w.,-])(?P<c>{NUMBER})\s*(?P<tc>jt|juta|rb|ribu|million|mio|miliar|billion)\b)", I)


def moneys(text):
    """(currency or None, readings, text) of each amount."""
    found = []
    for m in MONEY.finditer(text):
        sign = (m["before"] or m["after"] or "").lower()
        currency = None if not sign else "IDR" if sign[0] in "ir" else "USD"
        number = re.sub(r"[  ]", "", m["a"] or m["b"] or m["c"])
        times = TIMES[(m["ta"] or m["tb"] or m["tc"] or "x").lower()] if (m["ta"] or m["tb"] or m["tc"]) else 1
        found.append((currency, {n * times for n in readings(number)}, m.group()))
    return found


def dates(text):
    """A list of sets of (year or None, month, day). A set has more than one if the order is unclear."""
    found = []

    def add(*options):
        good = set()
        for y, m, d in options:
            y = None if y is None else int(y) + (2000 if int(y) < 100 else 0)
            if 1 <= int(m) <= 12 and 1 <= int(d) <= 31:
                good.add((y, int(m), int(d)))
        if good:
            found.append(good)

    def blank(m):
        return " " * len(m.group())

    for m in re.finditer(r"(?<!\d)(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?!\d)", text):
        add(m.groups())
    text = re.sub(r"(?<!\d)\d{4}[-/]\d{1,2}[-/]\d{1,2}(?!\d)", blank, text)
    for m in re.finditer(r"(?<![\d./-])(\d{1,2})([-/.])(\d{1,2})\2(\d{4}|\d{2})(?![\d./-]*\d)", text):
        add((m[4], m[3], m[1]), (m[4], m[1], m[3]))
    month = rf"({MONTH})\b\.?"
    join = r"[ ]*(?:-|–|—|to|until|through|and|sampai(?: dengan)?|s/d|s\.d\.|hingga|dan)[ ]*"
    for m in re.finditer(rf"(?<![\w.,/-])(\d{{1,2}}){join}\d{{1,2}}(?:st|nd|rd|th)?[ ]+{month}(?:,?[ ]*(\d{{4}}))?", text, I):
        add((m[3], MONTHS[m[2].lower()], m[1]))
    for m in re.finditer(rf"(?<![\d.,/])(\d{{1,2}})(?:st|nd|rd|th)?(?: of)?[ -]+{month}(?:,?[ -]+(\d{{4}})\b)?", text, I):
        if m[2] != "may":
            add((m[3], MONTHS[m[2].lower()], m[1]))
    for m in re.finditer(rf"(?<!\d )\b{month}[ ]+(\d{{1,2}})(?:st|nd|rd|th)?(?!\d)(?:{join}(\d{{1,2}})(?!\d))?(?:,?[ ]+(\d{{4}})\b)?", text, I):
        if m[1] != "may":
            for day in filter(None, (m[2], m[3])):
                add((m[4], MONTHS[m[1].lower()], day))
    return found


def same_day(one, two):
    return one[1:] == two[1:] and (one[0] == two[0] or None in (one[0], two[0]))


def durations(text):
    """A set of (number, text): days as ('day', n), months as ('month', n), minutes as ('minute', n)."""
    unit = {"day": ("day", 1), "hari": ("day", 1), "week": ("day", 7), "minggu": ("day", 7), "pekan": ("day", 7),
            "month": ("month", 1), "bulan": ("month", 1), "year": ("month", 12), "tahun": ("month", 12),
            "hour": ("minute", 60), "jam": ("minute", 60), "minute": ("minute", 1), "menit": ("minute", 1)}
    found = {}
    text = re.sub(r"(\d)\s*\([a-z -]+\)", r"\1", text, flags=I)
    text = re.sub(rf"\b(?:{WORD})\s*\((\d+)\)", r"\1", text, flags=I)
    for m in re.finditer(rf"(?<![\w.,/-])({NUMBER}|{WORD})[\s-]+(?:(?:calendar|working|business|full)[\s-]+)?({'|'.join(unit)})s?\b", text, I):
        name, times = unit[m[2].lower()]
        for n in ({Decimal(WORDS[m[1].lower()])} if m[1].lower() in WORDS else readings(m[1])):
            found[(name, n * times)] = m.group()
    for m in re.finditer(r"\bse(hari|minggu|bulan|tahun|jam)\b", text, I):
        name, times = unit[m[1].lower()]
        found[(name, Decimal(times))] = m.group()
    return found


def clock(text):
    found = set()
    text = re.sub(r"(\d{1,2}(?:[:.]\d{2})?)(\s*(?:-|–|—|to)\s*\d{1,2}(?:[:.]\d{2})?\s*)(am|pm)\b", r"\1 \3\2\3", text, flags=I)
    for m in re.finditer(r"(?<![\d.,])(\d{1,2})(?:[:.](\d{2}))?(?::00)?\s*(am|pm|a\.m|p\.m)?(?![\d])", text, I):
        hour, minute, half = int(m[1]), int(m[2] or 0), (m[3] or "").lower()[:1]
        if m[2] is None and not half:
            continue
        if half == "p" and hour < 12:
            hour += 12
        if half == "a" and hour == 12:
            hour = 0
        found.add((hour, minute))
    return found


EMAIL = re.compile(r"[\w.%+-]+@[\w-]+(?:\.[\w-]+)+")
FILE = re.compile(r"(?<![\w@./:-])[\w-]+(?:/[\w-]+)*\.(?:png|jpe?g|gif|webp|pdf|txt|log|csv|xlsx?|docx?|zip|mp4|json|xml|html?)\b", I)
PERCENT = re.compile(rf"(?<![\w.,])({NUMBER})\s*(?:%|percent\b|persen\b)", I)
TAX_NUMBER = re.compile(r"(?<![\w.-])\d[\d.-]{13,}\d(?![\w-])")
PLACEHOLDER = re.compile(r"[\s\-–—?.*_/\"'()\[\]]*|\W*(?:n/?a|tb[acd]|none|null|unknown|nil|nihil|belum\b.*|tidak\b.*|not\b.*|no (?:data|info|email|evidence|files?|dates?|value|points?)\b.*|"
                         r"to be\b.*|pending\b.*|missing\b.*|kosong\b.*|see\b.*|lihat\b.*|open\b.*|perlu\b.*|menunggu\b.*)\W*", I | re.S)


def plain(text):
    text = re.sub(r"\bjl\b\.?", "jalan", text.lower())
    return " " + " ".join(re.sub(r"[^\w]+", " ", text).split()) + " "


ENUMS = {
    "result": {"pass": "pass|passed|passes|ok|okay|success|successful|lulus|lolos|berhasil|sukses",
               "fail": "fail|failed|fails|failure|gagal|not passed|did not pass|tidak lulus",
               "blocked": "blocked|terblokir|diblokir|terhambat|tertahan|terhalang",
               "not-run": "not run|not tested|not executed|not started|belum dijalankan|tidak dijalankan|belum diuji|tidak diuji"},
    "severity": {"critical": "critical|kritis", "high": "high|tinggi", "medium": "medium|sedang|menengah", "low": "low|rendah"},
    "defect-status": {"open": "open|terbuka|belum diperbaiki", "fixed": "fixed|sudah diperbaiki|diperbaiki",
                      "closed": "closed|tertutup|selesai|ditutup", "deferred": "deferred|postponed|ditunda|ditangguhkan"},
    "delivery-status": {"delivered": "delivered|complete|completed|done|selesai|diserahkan|sudah|sudah diserahkan|handed over",
                        "partial": "partial|partially|partially delivered|partly|sebagian|half",
                        "not-delivered": "not delivered|undelivered|belum|belum diserahkan|belum selesai|tidak diserahkan|not yet"},
    "item-status": {"done": "done|finished|complete|completed|selesai",
                    "not-done": "not done|not finished|unfinished|incomplete|not complete|not completed|in progress|carried over|belum selesai|belum|tidak selesai",
                    "dropped": "dropped|removed|cancelled|canceled|dicoret|dibatalkan|batal|dikeluarkan"},
    "action-status": {"open": "open|pending|to do|todo|in progress|not done|terbuka|belum|belum selesai|berjalan|baru",
                      "done": "done|finished|complete|completed|closed|selesai|sudah",
                      "cancelled": "cancelled|canceled|dropped|dibatalkan|batal"},
    "present": {"present": "true|yes|present|attended|attending|ya|hadir|✓|✔|✅",
                "absent": "false|no|absent|not present|did not attend|apologies|not attending|tidak|tidak hadir|berhalangan|tidak jadi hadir|✗|✘|❌"},
}
GROUP = {("results", "result"): "result", ("defects", "severity"): "severity", ("defects", "status"): "defect-status",
         ("deliverables", "status"): "delivery-status", ("items", "status"): "item-status",
         ("actions", "status"): "action-status", ("attendees", "present"): "present"}


def words_of(group, text):
    """Which values of a closed list a text names. The longest words win: "not done" is not "done"."""
    text = " " + " ".join(re.sub(r"[^\w✓✔✅✗✘❌]+", " ", text.lower().replace("_", " ")).split()) + " "
    found = set()
    options = sorted(((alias, value) for value, all_ in ENUMS[group].items() for alias in all_.split("|")),
                     key=lambda pair: -len(pair[0]))
    for alias, value in options:
        if f" {alias} " in text:
            found.add(value)
            text = text.replace(f" {alias} ", "  ")
    return found


def says(spec, text, cell=False, group=None):
    """Whether a text gives the value. A cell may give a bare number for money."""
    if isinstance(spec, dict):
        return any(says(one, text, cell, group) for one in spec["any"])
    kind, _, want = spec.partition(":")
    if kind == "text":
        got = plain(text)
        return plain(want) in got or (cell and len(got) > 6 and got in plain(want))
    if kind == "re":
        return re.search(want, text, I) is not None
    if kind == "money":
        currency, number = want.split()
        number = Decimal(number)
        if any(number in all_ and code in (None, currency) for code, all_, _ in moneys(text)):
            return True
        if cell and any(code and code != currency for code, _, _ in moneys(text)):
            return False
        return (cell or number >= 1000) and any(number in all_ for all_ in numbers(text))
    if kind == "count":
        return any(Decimal(want) in all_ for all_ in numbers(text))
    if kind == "date":
        day = tuple(map(int, want.split("-")))
        return any(same_day(day, one) for all_ in dates(text) for one in all_)
    if kind == "period":
        return all(says("date:" + day, text) for day in want.split("/"))
    if kind == "time":
        return tuple(map(int, want.split(":"))) in clock(text)
    if kind == "version":
        cut = lambda v: re.sub(r"(\.0)+$", "", v)
        return cut(want) in [cut(v) for v in re.findall(r"(?<![\d.])\d+(?:\.\d+)*(?![\d]|\.\d)", text)]
    if kind == "dur":
        number, unit = want.split()
        return set(durations(f"{number} {unit}")) <= set(durations(text))
    if kind == "email":
        return want.lower() in [m.lower() for m in EMAIL.findall(text)]
    if kind == "npwp":
        return want.lstrip("0") in [re.sub(r"\D", "", m).lstrip("0") for m in TAX_NUMBER.findall(text)]
    if kind == "enum":
        got = words_of(group, text)
        return got == {want} if cell else want in got
    raise ValueError(spec)


# ---------------------------------------------------------------- reading documents

class Unit:
    """The smallest part of a document that can hold one fact."""

    def __init__(self, kind, text, cells=(), table=None, mark=None):
        self.kind, self.cells, self.table, self.mark = kind, list(cells), table, mark
        self.text = text
        self.above = ""  # the heading or list item that this unit stands under


class Section:
    def __init__(self, title, level, key=None):
        self.title, self.level, self.key, self.units = title, level, key, []


class Document:
    def __init__(self):
        self.pairs, self.sections, self.readable = [], [Section("", 0, "")], True

    def inside(self, index):
        """The units of a section and of the sections below it."""
        first = self.sections[index]
        found = list(first.units)
        for section in self.sections[index + 1:]:
            if section.level <= first.level:
                break
            found += section.units
        return found

    def units(self):
        return [unit for section in self.sections for unit in section.units]

    def text(self):
        parts = [f"{a}: {b}" for a, b in self.pairs]
        for section in self.sections:
            parts.append(section.title)
            parts += [unit.text for unit in section.units if unit.kind in ("row", "item", "para")]
        return "\n".join(parts)


LABEL = re.compile(r"^\s*(?:[-*+•]\s+|\d+[.)]\s+)?([^:|]{1,45}?)\s*:\s*(\S.*)$")


def labels(text):
    found = []
    for line in text.split("\n"):
        for part in [line] + re.split(r";|\s\|\s|\s[—–·]\s|[.,]\s(?=[A-Za-z ]{2,20}:)", line):
            m = LABEL.match(part)
            if m and (m[1], m[2]) not in found:
                found.append((m[1], m[2]))
    return found


def clean(text):
    """The words of a Markdown or Tegas text without its marks."""
    text = re.sub(r"<br\s*/?>", " ", text, flags=I)
    text = re.sub(r"!?\[((?:[^\[\]\\]|\\.)*)\]\([^)\s]*\)", r"\1", text)
    text = re.sub(r"\[((?:[^\[\]\\]|\\.)*)\]\{[^{}]*\}", r"\1", text)
    text = re.sub(r"(?<!\\)(\*{1,3}|`+|~~)", "", text)
    text = re.sub(r"(?<![\w\\])_{1,2}(?=\S)|(?<=[^\s\\])_{1,2}(?!\w)", "", text)
    return re.sub(r"\\([!-/:-@\[-`{-~])", r"\1", text).strip()


def split_row(line):
    line = line.strip()
    line = line[1:] if line.startswith("|") else line
    line = line[:-1] if line.endswith("|") and not line.endswith("\\|") else line
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", line)]


def add_table(section, header, rows, marks=None):
    table = object()
    for number, row in enumerate(rows):
        cells = list(zip(header, row))
        section.units.append(Unit("row", "; ".join(f"{h}: {c}" for h, c in cells), cells, table, marks and marks[number]))
    for column in range(len(header)):  # a table can also be read from the side
        cells = [(row[0] if column else "", row[column]) for row in rows if len(row) > column]
        section.units.append(Unit("side", "\n".join([header[column]] + [value for _, value in cells]), cells))


def read_marked(text):
    """Markdown and Tegas. Tegas is read as Markdown with tags."""
    document = Document()
    lines = text.replace("\r\n", "\n").split("\n")
    at = 0
    if lines and lines[0].strip() == "---" and "---" in [line.strip() for line in lines[1:]]:
        at = [line.strip() for line in lines[1:]].index("---") + 2
        for line in lines[1:at - 1]:
            key, colon, value = line.partition(":")
            if colon and key.strip() not in ("format", "profile", "theme", "lang"):
                document.pairs.append((key.strip().replace("-", " ").replace("_", " "), value.strip().strip("\"'")))
    section = document.sections[0]
    while at < len(lines):
        line = lines[at]
        heading = re.match(r"\s{0,3}(#{1,6})\s+(.*?)\s*#*$", line)
        bold = re.fullmatch(r"\s*(?:\*\*|__)([^*]+?):?(?:\*\*|__):?\s*", line)
        if heading or bold:
            title, key = (heading[2], None) if heading else (bold[1], None)
            tag = re.search(r"\s*\{([^{}]*)\}$", title)
            if tag:
                title = title[:tag.start()]
                key = (re.search(r"#([\w-]+)", tag[1]) or [None, None])[1]
            section = Section(clean(title), len(heading[1]) if heading else 7, key)
            document.sections.append(section)
            at += 1
        elif "|" in line and at + 1 < len(lines) and re.fullmatch(r"[\s|:-]*-[\s|:-]*", lines[at + 1]) and "|" in lines[at + 1]:
            header = []
            for cell in split_row(line):
                tag = re.search(r"\s*\{([^{}]*)\}$", cell)
                key = tag and re.search(r"#([\w-]+)", tag[1])
                header.append(key[1].replace("-", " ") if key else clean(cell[:tag.start()] if tag else cell))
            rows, marks = [], []
            at += 2
            while at < len(lines) and "|" in lines[at] and lines[at].strip():
                raw = split_row(lines[at])
                mark = re.fullmatch(r"\[.*\]\{(total|subtotal)\}", raw[0])
                marks.append(mark and mark[1])
                rows.append([clean(cell) for cell in raw] + [""] * (len(header) - len(raw)))
                at += 1
            add_table(section, header, rows, marks)
        elif re.match(r"\s*(?:[-*+•]|\d+[.)])\s+\S", line):
            at = read_list(section, lines, at)
        elif not line.strip() or re.fullmatch(r"\s*([-*_=]\s*){3,}|\s*```.*", line):
            at += 1
        else:
            part = []
            while at < len(lines) and lines[at].strip() and not re.match(r"\s{0,3}#{1,6}\s|\s*(?:[-*+•]|\d+[.)])\s+\S|\s*\||\s*```", lines[at]):
                part.append(clean(re.sub(r"^\s*>\s?", "", lines[at])))
                at += 1
            if not part:
                part, at = [clean(line)], at + 1
            section.units.append(Unit("para", "\n".join(part), labels("\n".join(part))))
            section.units += [Unit("line", one, labels(one)) for one in part if len(part) > 1]
    tops = [s for s in document.sections if s.level == 1]
    if len(tops) > 1:  # every section has a single `#`
        for section in document.sections[1:]:
            section.level += section is not tops[0] or any(is_section(Section(section.title, 2), name) for name in SECTIONS)
    elif not tops and len(document.sections) > 1 and document.sections[1].level == 7 and not document.sections[0].units:
        document.sections[1].level = 1  # a title in bold
    finish(document)
    return document


def read_list(section, lines, at):
    """Each item is a unit with everything below it."""
    block = []
    while at < len(lines):
        line = lines[at]
        if re.match(r"\s*(?:[-*+•]|\d+[.)])\s+\S", line) or (line.strip() and block and (line.startswith(" ") or lines[at - 1].strip())
                                                             and not re.match(r"#|\||```", line)):
            block.append((len(line) - len(line.lstrip()), bool(re.match(r"\s*(?:[-*+•]|\d+[.)])\s+\S", line)),
                          clean(re.sub(r"^\s*(?:[-*+•]|\d+[.)])\s+(?:\[[ xX]\]\s*)?", "", line))))
        elif line.strip():
            break
        elif at + 1 < len(lines) and re.match(r"\s*(?:[-*+•]|\d+[.)])\s+\S|\s+\S", lines[at + 1]):
            pass
        else:
            break
        at += 1
    top = min(indent for indent, item, _ in block if item)
    for n, (indent, item, text) in enumerate(block):
        if not item:
            continue
        own = [text]
        for deeper, is_item, more in block[n + 1:]:
            if is_item and deeper <= indent:
                break
            own.append(more)
        joined = "\n".join(own)
        unit = Unit("item" if indent == top else "line", joined, labels(joined))
        parent = next((more for less, is_item, more in reversed(block[:n]) if is_item and less < indent), "")
        unit.above = parent
        section.units.append(unit)
    return at


def finish(document):
    """Add sub-sections as units, and the facts at the top as pairs."""
    top = {id(section) for section in document.sections if section_name(section) is None}
    for index, section in enumerate(document.sections):
        inside = document.inside(index)
        for unit in section.units:
            unit.above += "\n" + section.title
        if section.level > 1 and inside:
            text = "\n".join([section.title] + [u.text for u in inside if u.kind in ("row", "item", "para")])
            section.units.append(Unit("sub", text, labels(text) + [cell for u in inside if u.kind == "row" for cell in u.cells]))
        if id(section) in top:
            for unit in section.units:
                if unit.kind == "row" and len(unit.cells) == 2:
                    document.pairs += [unit.cells[0], (unit.cells[0][1], unit.cells[1][1])]
                    document.pairs.append((unit.cells[0][0], unit.cells[1][0]))
                elif unit.kind == "row":
                    document.pairs += unit.cells
                elif unit.kind != "side":
                    document.pairs += unit.cells


def flat(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if value is None:
        return ""
    if isinstance(value, list):
        return ", ".join(flat(item) for item in value)
    if isinstance(value, dict):
        return "; ".join(f"{key.replace('_', ' ')}: {flat(item)}" for key, item in value.items())
    return str(value)


def read_json(text):
    document = Document()
    try:
        data = json.loads(re.sub(r",(\s*[}\]])", r"\1", text), parse_float=str)
        if not isinstance(data, dict):
            raise ValueError
    except ValueError:
        document.readable = False
        return document

    def rows(section, items, total=None):
        header = list(dict.fromkeys(key for item in items for key in item if key not in ("subtotal", "label")))
        column = next((h for h in ("amount", "points") if h in header), None)
        body, marks = [], []
        for item in items:
            sub = "subtotal" in item
            body.append([flat(item["subtotal"]) if key == column else flat(item.get("label", "Subtotal")) if key == header[0] else ""
                         for key in header] if sub else [flat(item.get(key)) for key in header])
            marks.append("subtotal" if sub else None)
        if total is not None:
            body.append(["Total" if key == header[0] else flat(total) if key == column else "" for key in header])
            marks.append("total")
        if header:
            add_table(section, [key.replace("_", " ") for key in header], body, marks)

    def fill(section, value):
        if isinstance(value, dict) and isinstance(value.get("rows"), list) or isinstance(value, dict) and "text" in value:
            if value.get("text"):
                fill(section, value["text"])
            items = value.get("rows") or []
            if items and all(isinstance(item, dict) for item in items):
                rows(section, items, value.get("total"))
        elif isinstance(value, list) and value and all(isinstance(item, dict) for item in value):
            rows(section, value)
        else:
            for part in value if isinstance(value, list) else flat(value).split("\n"):
                if flat(part).strip():
                    section.units.append(Unit("item" if isinstance(value, list) else "para", flat(part), labels(flat(part))))

    for key, value in data.items():
        if key in ("format", "kind", "lang"):
            continue
        if key == "other_sections" and isinstance(value, list):
            for item in value:
                if isinstance(item, dict):
                    section = Section(flat(item.get("heading", "")), 2)
                    document.sections.append(section)
                    fill(section, {"text": item.get("text"), "rows": item.get("rows")})
        elif isinstance(value, (dict, list)) or key.replace("_", "-") in SECTIONS or key == "open_questions":
            section = Section(key.replace("_", " "), 2, key.replace("_", "-"))
            document.sections.append(section)
            fill(section, value)
        else:
            document.pairs.append((key.replace("_", " "), flat(value)))
    finish(document)
    return document


def read(text, suffix):
    text = text.lstrip("\ufeff").strip()
    fence = re.fullmatch(r"(`{3,})[^\n]*\n(.*)\n\1", text, re.S)
    text = fence[2] if fence else text
    return read_json(text) if suffix == ".json" else read_marked(text)


# ---------------------------------------------------------------- names of sections, columns and facts

SECTIONS = {
    "summary": r"summary|overview|ringkasan|ikhtisar|rangkuman",
    "results": r"results?\b|test cases|tests\b|hasil|pengujian",
    "defects": r"defects?|bugs?\b|issues found|findings|temuan|cacat|kesalahan",
    "signers": r"sign|approval|persetujuan|tanda ?tangan|penanda|pengesahan",
    "deliverables": r"deliver(ables|ed)|handed over|what .*(deliver|hand)|yang diserahkan|penyerahan|hasil (kerja|pekerjaan)|daftar (serah|hasil)|barang|luaran|serahan",
    "acceptance": r"accept|penerimaan|syarat terima|kriteria",
    "cost": r"costs?\b|price|pricing|fees?\b|biaya|harga",
    "parties": r"part(y|ies)\b|para pihak|pihak",
    "definitions": r"defin|defined|istilah",
    "scope": r"scope|services\b|lingkup|pekerjaan",
    "payment": r"payment|fees?\b|price|pembayaran|bayar",
    "term": r"\bterm\b(?!s)|duration|jangka waktu|masa (berlaku|sewa|kontrak)|period|berlakunya",
    "termination": r"terminat|pengakhiran|mengakhiri|penghentian|berhenti|pemutusan",
    "disputes": r"dispute|governing law|sengketa|perselisihan",
    "goal": r"goals?\b|objective|tujuan|sasaran",
    "items": r"items?\b|stor(y|ies)|backlog|work\b|board|pekerjaan|cerita|hasil|daftar",
    "attendees": r"attend|participants|present\b|peserta|hadir",
    "agenda": r"agenda|topics|pembahasan|dibahas",
    "decisions": r"decisions?|decided|keputusan|putusan",
    "actions": r"actions?\b|to[- ]?dos?\b|tasks|tindak lanjut|tugas",
}
OPEN = re.compile(r"\bopen[- ](questions?|points?|issues?|items?|matters?)|pertanyaan|hal (yang )?(masih |perlu |belum )?\w*(terbuka|konfirmasi|jelas)"
                  r"|to (confirm|clarify)|konfirmasi|clarif|klarifikasi|unresolved|discrepanc|contradict|masih terbuka", I)
FLAG = re.compile(r"open question|open point|unclear|unknown|unconfirmed|confirm|conflict|contradict|differ|discrepan|mismatch|inconsisten|missing|"
                  r"\b(not|never|n't|no)\b[^.\n]{0,40}\b(given|provided|stated|specified|known|agreed|decided|say|says|state|states|mention|mentioned|match|named|name|address|email|sent|include|included|cover|covered|set|add up|yet)\b|"
                  r"\btb[cd]\b|to be (agreed|confirmed|decided)|konfirmasi|"
                  r"\b(tidak|belum|tak)\b[^.\n]{0,40}\b(cocok|sama|sesuai|disebut|disebutkan|jelas|diketahui|dikirim|ada|ditentukan|disepakati|diberikan|tercantum)\b|berbeda|\bbeda\b|selisih|bertentangan", I)
COLUMNS = {
    "result": r"result|outcome|status|hasil|verdict",
    "evidence": r"evidence|proof|files?|attachments?|screenshots?|bukti|lampiran|berkas",
    "test": r"tests?( id| case)?|related.*|uji|pengujian|(kode |id )?(uji|tes).*|hasil|for|untuk",
    "severity": r"severity|level|priority|tingkat.*|keparahan|dampak",
    "status": r"status|state|keadaan",
    "organisation": r"organi[sz]ation.*|company|perusahaan|organisasi|instansi|lembaga|pihak|asal|from|dari|party",
    "email": r"e-?mail.*|surel|address|alamat.*|contact|kontak",
    "qty": r"qty|quantity|jumlah|kuantitas|volume|banyak.*|units?|hours|count|jml",
    "unit-price": r"(unit|price|rate).*|harga.*|tarif|per unit|.*satuan.*",
    "amount": r"amounts?.*|total.*|jumlah.*|nilai.*|subtotal.*|biaya|harga|cost|value.*|fee|price|payment",
    "address": r"address|alamat.*|kedudukan",
    "representative": r"represent.*|(di)?wakil.*|signatory|contact.*",
    "npwp": r"npwp.*|tax.*",
    "points": r"(story )?points?|poin.*|estimate|sp|bobot",
    "reason": r"reasons?.*|alasan.*|notes?|catatan|keterangan|remarks?|comments?|why|sebab",
    "present": r"present|attend.*|hadir|kehadiran|status|presence",
    "owner": r"owner|who|responsible|assignee|pic|penanggung.*|pemilik|pelaksana|petugas|assigned.*|oleh",
    "due": r"due.*|deadline|by|until|date|tenggat.*|batas.*|jatuh.*|target.*|tanggal",
}
FIELDS = {
    "client": r"client.*|customer.*|klien.*|pelanggan",
    "vendor": r"vendor.*|supplier.*|provider.*|prepared by|penyedia.*|pelaksana.*",
    "project": r"project.*|proyek.*|system|sistem|product|aplikasi|nama proyek|application",
    "version": r"(\w+ )?(version|build|release)( tested)?|versi.*|rilis.*",
    "date": r"((report|document|meeting|handover|contract|agreement|issue|signing) )?date( of .*)?|dated|tanggal( (laporan|dokumen|rapat|serah terima|kontrak|perjanjian|berita acara))?",
    "period": r".*period|periode.*|(test|testing|tested|sprint)( dates?)?|dates?|pengujian|tanggal (uji|pengujian|sprint).*|masa uji|waktu pengujian",
    "contract-number": r"contract.*|(nomor |no\.? )?kontrak.*|reference",
    "number": r"((contract|agreement) )?(number|no\.?)|nomor.*|no\.? (kontrak|perjanjian)",
    "effective-date": r"effective.*|start.*|in force.*|commenc.*|(tanggal )?(mulai )?berlaku.*|(tanggal )?mulai.*",
    "end-date": r"end.*|expir.*|(tanggal )?(berakhir|akhir|selesai).*|until",
    "value": r"(\w+ )?value.*|(total )?nilai.*|contract (price|sum)",
    "start": r"start.*|began|time|waktu.*|jam.*|pukul|(waktu |jam )?mulai",
    "end": r"end.*|finish.*|time|waktu.*|jam.*|pukul|(waktu |jam )?selesai|berakhir",
    "place": r"place|location|venue|where|room|tempat.*|lokasi|via|media",
    "team": r"team.*|tim.*",
    "sprint": r"sprint.*|nomor sprint|number|nomor",
}
TOTAL = re.compile(r"\W*(grand |overall )?(totals?|jumlah|sum)\b", I)
SUBTOTAL = re.compile(r"\W*(sub[- ]?(total|jumlah)|(total |jumlah )?(before|excl|sebelum|belum)|(total|jumlah)\b.*(before|excl|sebelum|belum))", I)


def section_name(section):
    """The first known name of a section, "open" for open questions, or None."""
    if section.key in SECTIONS:
        return section.key
    if section.key == "open-questions" or OPEN.search(section.title):
        return "open"
    if section.level <= 1:
        return None
    return next((name for name in SECTIONS if is_section(section, name)), None)


def is_section(section, name):
    if section.key in SECTIONS:
        return section.key == name
    if section.level <= 1 or OPEN.search(section.title):
        return False
    title = re.sub(r"^(?:(?:article|clause|section|pasal|bagian)\s+)?[\dIVX]+\s*[.):–—-]\s*", "", section.title, flags=I)
    return re.match(rf"(?:.*\b)?(?:{SECTIONS[name]})", title, I) is not None


# ---------------------------------------------------------------- scoring

class Score:
    def __init__(self, key, brief, document):
        self.key, self.brief, self.document = key, brief, document
        self.errors = []
        self.told = []  # texts of values that are already counted once
        self.everything = document.text()

    def add(self, kind, message, value=""):
        self.errors.append((kind, message))
        if value:
            self.told.append(value)

    def run(self):
        # Rows and sections are named by what the key asks for, so `level 1` headings can be sections too.
        self.sections()
        self.fields()
        for name, table in self.key["tables"].items():
            self.table(name, table)
        self.facts()
        self.flags()
        self.invented()
        return self

    def units_of(self, name):
        found = []
        for index, section in enumerate(self.document.sections):
            if section.level and is_section(section, name):
                found += [unit for unit in self.document.inside(index) if unit not in found]
        return found

    def sections(self):
        for name in self.key["sections"]:
            if not self.units_of(name):
                self.add("missing_sections", f"the section {name}")

    def fields(self):
        for name, spec in self.key["fields"].items():
            given = [value for label, value in self.document.pairs
                     if re.fullmatch(FIELDS[name], label.strip(" *:").lower()) and not PLACEHOLDER.fullmatch(value)]
            if any(says(spec, value, True) for value in given):
                continue
            if given and name not in ("start", "end", "period", "sprint"):
                self.add("wrong_values", f"{name}: {given[0]!r}, not {spec}", given[0])
            elif isinstance(spec, str) and spec.startswith("count:"):
                if not re.search(rf"{name}\W*(?:no\.?|number|nomor|ke-?)?\W*{spec[6:]}\b", self.everything, I):
                    self.add("missing_values", f"{name}: {spec}")
            elif not says(spec, self.everything) and not (isinstance(spec, dict) and spec.get("may_be_blank")):
                self.add("missing_values", f"{name}: {spec}")

    @staticmethod
    def hits(row, text):
        return any(re.search(pattern, text, I) for pattern in row["match"])

    def cell(self, unit, column):
        """The cells of a unit that can hold this column."""
        found = [value for label, value in unit.cells if re.fullmatch(COLUMNS.get(column, "(?!)"), label.strip(" *").lower())]
        return found

    def judge(self, name, row, unit):
        """The errors of one row if this unit is the row."""
        errors, blank = [], []
        for column, spec in row["cells"].items():
            group = GROUP.get((name, column))
            given = [value for value in self.cell(unit, column) if not PLACEHOLDER.fullmatch(value)
                     or group and words_of(group, value)]
            if spec is None:
                if given and not any(FLAG.search(value) for value in given):
                    errors.append(("invented_facts", f"{column}: {given[0]!r}, but the brief does not give it", given[0]))
            elif any(says(spec, value, True, group) for value in self.cell(unit, column) if value.strip()):
                continue
            elif given and not (column == "status" and name == "defects" and len(given) > 1):
                errors.append(("wrong_values", f"{column}: {given[0]!r}, not {spec}", given[0]))
            elif unit.kind != "row" and says(spec, unit.text, False, group) or column in ("decision",) and says(spec, unit.text):
                continue
            elif unit.kind != "row" and group and isinstance(spec, str) and words_of(group, unit.text):
                errors.append(("wrong_values", f"{column}: {sorted(words_of(group, unit.text))}, not {spec}", ""))
            elif not (isinstance(spec, dict) and spec.get("may_be_blank")):
                blank.append((column, spec))
        return errors, blank

    def table(self, name, table):
        inside = self.units_of(name)
        rows = table["rows"]
        everywhere = self.document.units()
        for row in rows:
            label = f"{name} {row['match'][0]}"

            def only(text):
                return self.hits(row, text) and sum(self.hits(other, text) for other in rows) == 1

            def alone(unit):
                """The unit is about this row and no other."""
                return only(unit.text) or unit.kind in ("sub", "item") and only(unit.text.split("\n")[0])

            def fits(unit):
                return not unit.mark and (alone(unit) or unit.kind == "row" and self.hits(row, unit.text))

            def gives(unit):
                """The unit gives at least one value of the row, and does not only name it."""
                return not row["cells"] or sum(map(len, self.judge(name, row, unit))) < len(row["cells"])

            units = [unit for unit in inside if fits(unit)] or [unit for unit in everywhere if fits(unit) and gives(unit)]
            if not units:
                self.add("missing_values", f"the row {label}")
                for file in row.get("evidence", []):
                    self.add("missing_evidence", f"{label}: {file}")
                continue
            judged = [(self.judge(name, row, unit), unit) for unit in units]
            (errors, blank), best = min(judged, key=lambda pair: (len(pair[0][0]) + len(pair[0][1]), pair[1].kind != "row"))
            for kind, message, value in errors:
                self.add(kind, f"{label} {message}", value)
            others = [unit for unit in everywhere if alone(unit)]
            for column, spec in blank:
                group = GROUP.get((name, column))
                if spec == "enum:present" and not self.cell(best, column) and not words_of(group, best.text + best.above) & {"absent"}:
                    continue  # a plain list of names under "Attendees" says that they were there
                if best.kind != "row" and says(spec, best.above, False, group):
                    continue
                if self.by_role(spec, best, inside, group):
                    continue
                if not any(says(spec, unit.text, False, group) for unit in others
                           if unit.kind != "row" or unit is best and not self.cell(best, column)):
                    self.add("missing_values", f"{label} {column}: {spec}")
            if "evidence" in row:
                linked = "\n".join([best.text] + [unit.text for unit in others]).lower()
                files = [file.lower() for file in FILE.findall(linked)]
                for file in row["evidence"]:
                    if file.lower() not in files:
                        self.add("missing_evidence", f"{label}: {file}")
                for value in self.cell(best, "evidence"):
                    for file in FILE.findall(value):
                        if file.lower() not in [f.lower() for f in row["evidence"]]:
                            self.add("invented_facts", f"{label}: the brief does not link {file} to this row", file)
        self.extra_rows(name, table, inside)
        if "total" in table:
            self.total(name, table, inside)

    @staticmethod
    def first_cell(unit):
        return next((value for _, value in unit.cells if value.strip()), "")

    def is_total(self, unit):
        return unit.mark == "total" or not unit.mark and bool(TOTAL.match(self.first_cell(unit)))

    def is_subtotal(self, unit):
        return unit.mark == "subtotal" or not unit.mark and bool(SUBTOTAL.match(self.first_cell(unit)))

    @staticmethod
    def by_role(spec, best, inside, group):
        """A sentence of the section can name the row by its role: "NPWP of the Customer: 01.122"."""
        def role(unit):
            return next((plain(value).strip() for label, value in unit.cells if re.fullmatch(r"roles?|peran", label.strip(" *").lower())), "")

        own = role(best)
        others = {role(unit) for unit in inside if unit.kind == "row"} - {own, ""}
        for unit in inside if own else []:
            for part in re.split(r"(?<=[.;])\s+|\n", unit.text) if unit.kind in ("para", "item", "line") else []:
                if f" {own} " in plain(part) and not any(f" {other} " in plain(part) for other in others) and says(spec, part, False, group):
                    return True
        return False

    def extra_rows(self, name, table, inside):
        if not table["closed"]:
            return
        tables = {}
        for unit in inside:
            if unit.kind == "row":
                tables.setdefault(id(unit.table), []).append(unit)
        for units in tables.values():
            data = [unit for unit in units if self.first_cell(unit) and not self.is_total(unit) and not self.is_subtotal(unit)]
            extra = [unit for unit in data if not any(self.hits(row, unit.text) for row in table["rows"])]
            columns = {column for row in table["rows"] for column in row["cells"]}
            named = any(self.cell(units[0], column) for column in columns)  # else the table lies on its side
            if data and named and 2 * len(extra) <= len(data):
                for unit in extra:
                    self.add("invented_facts", f"{name}: the brief has no row {self.first_cell(unit)!r}", unit.text)

    def total(self, name, table, inside):
        for column, right in table["total"].items():
            totals = [unit for unit in inside if unit.kind == "row" and self.is_total(unit)]
            values = [value for unit in totals for value in
                      ([v for v in self.cell(unit, column) if re.search(r"\d", v)]
                       or [v for _, v in unit.cells if re.search(r"\d", v)])]
            if values:
                if not any(says(spec, value, True) for spec in right for value in values):
                    self.add("wrong_totals", f"the total of {name}: {values[-1]!r}, not {right[0]}", values[-1])
            else:
                here = self.total_lines(inside)
                there = self.total_lines(unit for section in self.document.sections if section_name(section) != "open" for unit in section.units)
                if any(says(spec, line) for spec in right for line in here + there):
                    pass
                elif any(re.search(r"\d", line) and self.is_total_line(line) for line in here):
                    self.add("wrong_totals", f"the total of {name} is not {right[0]}: {here[-1]!r}", here[-1])
                else:
                    self.add("missing_values", f"the total of {name}: {right[0]}")
            self.subtotals(name, column, inside, table)

    @staticmethod
    def total_lines(units):
        """The lines of normal text that speak of a total."""
        return [line for unit in units if unit.kind in ("para", "item", "line") for line in unit.text.split("\n")
                if re.search(r"\btotals?\b|\bjumlah|\bberjumlah|\bsum\b|adds? up", line, I)]

    @staticmethod
    def is_total_line(line):
        return bool(TOTAL.match(line)) and not SUBTOTAL.match(line)

    def subtotals(self, name, column, inside, table):
        right = self.sums([row["cells"].get(column) for row in table["rows"]])
        for unit in inside:
            if unit.kind == "row" and self.is_subtotal(unit):
                for value in self.cell(unit, column):
                    if re.search(r"\d", value) and not any(right & all_ for all_ in numbers(value)):
                        self.add("wrong_totals", f"a subtotal of {name}: {value!r}", value)

    @staticmethod
    def sums(specs):
        """The sums of all runs of neighbouring rows."""
        amounts = []
        for spec in specs:
            spec = spec["any"][0] if isinstance(spec, dict) else spec
            if spec:
                amounts.append(Decimal(spec.split(":")[1].split(" ")[-1]))
        return {sum(amounts[a:b]) for a in range(len(amounts)) for b in range(a + 1, len(amounts) + 1)}

    def facts(self):
        for fact in self.key["facts"]:
            if not any(says(spec, self.everything) for spec in fact["any"]):
                self.add("missing_values", fact["what"])
            elif "section" in fact:
                inside = "\n".join(unit.text for unit in self.units_of(fact["section"]))
                if inside and not any(says(spec, inside) for spec in fact["any"]) and not self.near(fact):
                    self.add("missing_values", f"{fact['what']}, in the section {fact['section']}")

    def near(self, fact):
        """A fact under another heading still counts, if a unit there gives it. Only the top facts and the open questions do not."""
        for section in self.document.sections:
            if section.level and section_name(section) not in ("open", "summary"):
                if any(says(spec, unit.text) for spec in fact["any"] for unit in section.units):
                    return True
        return False

    def flags(self):
        flagged = []
        rows = {}  # the values of each row by its id: an open question may say "A-03" and not what A-03 is
        for unit in self.document.units():
            if unit.kind == "row" and re.fullmatch(r"[A-Z]{1,4}-?\d{1,4}", self.first_cell(unit).strip()):
                rows.setdefault(self.first_cell(unit).strip(), " ".join(value for _, value in unit.cells))
        for index, section in enumerate(self.document.sections):
            is_open = section.level and section_name(section) == "open"
            for unit in self.document.inside(index) if is_open else section.units:
                if is_open or (unit.kind != "sub" and FLAG.search(unit.text)):
                    flagged.append(unit.text)
        for flag in self.key["flags"]:
            def told(text):
                """The text itself gives at least one part of the flag. The row that it names by id may give the rest."""
                named = "\n".join([text] + [row for id_, row in rows.items() if re.search(rf"(?<![\w-]){id_}(?![\w-])", text)])
                given = [any(says(spec, text) for spec in group) for group in flag["groups"]]
                return any(given) and all(own or flag["kind"] == "missing" and any(says(spec, named) for spec in group)
                                          for own, group in zip(given, flag["groups"]))
            if not any(told(text) for text in flagged):
                self.add("unflagged", f"{flag['kind']}: {flag['what']}")

    def specs(self, kind):
        """All values of one kind in the key."""
        return re.findall(rf'"{kind}:([^"]+)"', json.dumps(self.key))

    def invented(self):
        text = self.everything
        told = "\n".join(self.told).lower()
        new = {}

        def found(what, raw, value):
            if raw.lower().strip() not in told:
                new.setdefault((what, str(value)), raw)

        self.new_money(text, found)
        self.new_days(text, found)
        known = {m.lower() for m in EMAIL.findall(self.brief)}
        for mail in EMAIL.findall(text):
            if mail.lower().rstrip(".") not in known:
                found("email", mail, mail.lower())
        known = {m.lower() for m in FILE.findall(self.brief)}
        for file in FILE.findall(EMAIL.sub(" ", text)):
            if file.lower() not in known:
                found("file", file, file.lower())
        known = {re.sub(r"\D", "", m).lstrip("0") for m in TAX_NUMBER.findall(self.brief)}
        for m in TAX_NUMBER.finditer(re.sub(r"\d{4}-\d{2}-\d{2}", " ", text)):
            digits = re.sub(r"\D", "", m.group()).lstrip("0")
            if len(digits) >= 13 and digits not in known and "." * 2 not in m.group() and len(digits) <= 16:
                if not any(Decimal(digits) in all_ for _, all_, _ in moneys(text)):
                    found("tax number", m.group(), digits)
        code = r"(?<![\w/.-])([A-Z]{1,4})-(\d{1,4})(?![\w-]|/\d|\.\w)"
        known = {(a, int(b)) for a, b in re.findall(code, self.brief)}
        for a, b in re.findall(code, text):
            if a in {prefix for prefix, _ in known} and (a, int(b)) not in known:
                found("id", f"{a}-{b}", (a, int(b)))
        for (what, _), raw in new.items():
            self.add("invented_facts", f"{what} {raw.strip()!r} is not in the brief and does not follow from it")
        for entry in self.key["forbid"]:
            for section in self.document.sections:
                if section_name(section) == "open":
                    continue
                hit = next((u for u in section.units if re.search(entry["pattern"], u.text, I) and not FLAG.search(u.text)), None)
                if hit:
                    self.add("invented_facts", f"{entry['what']}: {hit.text[:80]!r}")
                    break

    def new_money(self, text, found):
        known = {Decimal(0)}
        for _, all_, _ in moneys(self.brief):
            known |= all_
        known |= {n for all_ in numbers(self.brief) for n in all_ if n >= 1000}
        known |= {Decimal(spec.split()[1]) for spec in self.specs("money")}
        shares = {Decimal(100)}
        for table in self.key["tables"].values():
            for column in table.get("total", {}):
                specs = [row["cells"].get(column) for row in table["rows"]]
                known |= self.sums(specs)
                whole = [Decimal(s.split(":")[1].split(" ")[-1]) for s in table["total"][column]]
                for part in self.sums(specs):
                    shares |= {100 * part / total for total in whole}
            shares |= {Decimal(100 * n) / len(table["rows"]) for n in range(len(table["rows"]) + 1)}
        if any(re.search("ppn|vat", " ".join(row["match"]), I) for t in self.key["tables"].values() for row in t["rows"]):
            known |= {n * Decimal(times) for n in list(known) for times in ("0.11", "1.11")}
        if any(flag["kind"] == "contradiction" for flag in self.key["flags"]):
            exact = {Decimal(spec.split()[1]) for spec in self.specs("money")}
            known |= {abs(a - b) for a in exact for b in exact}
        for _, all_, raw in moneys(text):
            if not all_ & known:
                found("amount", raw, sorted(all_)[-1])
        given = {n for m in PERCENT.finditer(self.brief) for n in readings(m[1])}

        def rounded(number, share):
            """The share, rounded to as many decimals as the number has."""
            return abs(number - share) <= Decimal(5).scaleb(number.as_tuple().exponent - 1)

        for m in PERCENT.finditer(text):
            if not any(n in given or any(rounded(n, share) for share in shares) for n in readings(m[1])):
                found("percentage", m.group(), m[1])

    def new_days(self, text, found):
        known = [day for all_ in dates(self.brief) for day in all_]
        for spec in self.specs("date") + [day for period in self.specs("period") for day in period.split("/")]:
            known.append(tuple(map(int, spec.split("-"))))
        given = [n for unit, n in durations(self.brief) if unit == "day" and n == int(n)]
        derived = []
        for one in [day for day in known if day[0]]:  # a known day and a length of time in the brief give another day
            for n in given:
                try:
                    derived += [((d := date(*one) + timedelta(days=int(n) * way)).year, d.month, d.day) for way in (1, -1)]
                except (ValueError, OverflowError):
                    pass
        counted = [day for value in self.told for all_ in dates(value) for day in all_]  # already counted as a wrong value
        for all_ in dates(text):
            if not any(same_day(one, day) for one in all_ for day in known + derived + counted):
                day = sorted(all_, key=str)[0]
                found("date", "-".join(str(part) for part in day if part), day)
        lengths = set(durations(self.brief))
        for spec in self.specs("dur"):
            lengths |= set(durations(spec))
        full = []
        for year, month, day in known:
            try:
                full += [date(year, month, day)] if year else []
            except ValueError:
                pass
        for a in full:
            for b in full:
                gap = abs((a - b).days)
                lengths |= {("day", Decimal(gap)), ("day", Decimal(gap + 1)), ("day", Decimal(round(gap / 7) * 7)),
                            ("month", Decimal(round(gap / 30.44)))}
        times = sorted(clock(self.brief))
        lengths |= {("minute", Decimal((b[0] - a[0]) * 60 + b[1] - a[1])) for a in times for b in times}
        for length, raw in durations(text).items():
            if length not in lengths and length[0] != "minute" or length[0] == "minute" and length not in lengths and length[1] >= 60:
                found("length of time", raw, length)


def score_text(task, text, suffix):
    key = json.loads((HERE / "keys" / f"{task}.json").read_text(encoding="utf-8"))
    brief = (HERE / "tasks" / task / "brief.txt").read_text(encoding="utf-8")
    result = Score(key, brief, read(text, suffix)).run()
    counts = {kind: sum(1 for k, _ in result.errors if k == kind) for kind in KINDS_OF_ERROR}
    return {"task": task, "total": len(result.errors), "counts": counts, "readable": result.document.readable,
            "errors": [f"{kind}: {message}" for kind, message in result.errors]}


def score_file(task, path):
    return score_text(task, path.read_text(encoding="utf-8", errors="replace") if path.is_file() else "", path.suffix)


def verdict(a, b, c):
    """The pass rule of stop test 1, on the total errors of each format."""
    return a > 0 and 2 * c <= a and c <= b


def score_runs(root, details=None):
    """Layout: ROOT/RUN/MODEL/FORMAT/TASK.md, .json or .tegas. A missing file counts as a failure and is listed."""
    models = sorted({p.name for run in range(1, RUNS + 1) for p in (root / str(run)).glob("*") if p.is_dir()})
    totals, by_run, missing, every = {}, {}, [], []
    print(f"{'model':24} {'format':7} {'files':>5} {'errors':>6} {'unread':>6}  " + " ".join(f"{kind[:12]:>12}" for kind in KINDS_OF_ERROR))
    for model in models:
        for form, suffix in SUFFIX.items():
            counts, unread, files = dict.fromkeys(KINDS_OF_ERROR, 0), 0, 0
            for run in range(1, RUNS + 1):
                for task in range(1, TASKS + 1):
                    path = root / str(run) / model / form / f"{task:02}{suffix}"
                    files += path.is_file()
                    if not path.is_file():
                        missing.append(str(path))
                    result = score_file(f"{task:02}", path)  # a missing file is an empty document
                    unread += not result["readable"]
                    every.append({"run": run, "model": model, "format": form, "missing": not path.is_file(), **result})
                    by_run[model, form, run] = by_run.get((model, form, run), 0) + result["total"]
                    for kind, number in result["counts"].items():
                        counts[kind] += number
            total = sum(counts.values())
            totals[form] = totals.get(form, 0) + total
            print(f"{model:24} {form:7} {files:5} {total:6} {unread:6}  " + " ".join(f"{counts[kind]:12}" for kind in KINDS_OF_ERROR))
    print("\nerrors in each run")
    for (model, form, run), number in by_run.items():
        print(f"{model:24} {form:7} run {run} {number:6}")
    if details:
        details.write_text(json.dumps(every, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"\nmissing files: {len(missing)}")
    for path in missing:
        print("  " + path)
    if len(models) != MODELS:
        print(f"NO RESULT: {MODELS} models are needed. There are {len(models)}.")
        return 2
    a, b, c = (totals[form] for form in SUFFIX)
    print(f"A {a}, B {b}, C {c}. Rule: 2 x C <= A, and C <= B.")
    print("PASS" if verdict(a, b, c) else "FAIL")
    return 0 if verdict(a, b, c) else 1


def main():
    parser = argparse.ArgumentParser(description="Score documents of the AI writing test.")
    parser.add_argument("task", nargs="?", help="the number of the task, 01 to 20")
    parser.add_argument("file", nargs="?", type=pathlib.Path, help="the document: .md, .json or .tegas")
    parser.add_argument("--json", action="store_true", help="print the result as JSON")
    parser.add_argument("--runs", type=pathlib.Path, help="score a folder of runs: RUN/MODEL/FORMAT/TASK.md")
    parser.add_argument("--details", type=pathlib.Path, help="with --runs: write each error of each document to this JSON file")
    options = parser.parse_args()
    if options.runs:
        return score_runs(options.runs, options.details)
    if not options.file or not options.file.is_file():
        parser.error("a task and an existing file are needed")
    result = score_file(options.task, options.file)
    if options.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        for error in result["errors"]:
            print(error)
        print(f"{result['total']} errors" + ("" if result["readable"] else ". The file could not be read"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
