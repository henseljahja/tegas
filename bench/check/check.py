#!/usr/bin/env python3
"""Check a JSON business document. This is the checker for format B of the AI writing test.

    python3 check.py [--attachments DIR] FILE

The schemas in schemas/ give the shape. The list "x-rules" in each schema holds what JSON
Schema cannot say: totals, products, evidence and repeated values. The rules and the words
of the messages follow the Tegas checker and its profiles, so that both formats get the
same help. Exit code 0 means no errors, 1 means errors, 2 means the file cannot be read.
"""
import argparse
import datetime
import json
import pathlib
import re
import sys
from decimal import Decimal

HERE = pathlib.Path(__file__).resolve().parent
KINDS = ("uat", "deliverable", "contract", "sprint", "minutes")
HINTS = {
    "text": "Write a text that is not empty",
    "id": "Start with a letter and use letters, digits, `.`, `_` and `-`: UAT-01",
    "ref": "Write an id or a term of this document",
    "count": "Write a whole number such as 12 or -3, without quotes",
    "bool": "Write true or false, without quotes",
    "money": "Write a currency code, a space and the number: IDR 1500000",
    "percent": "Write it like 11% or 2.5%",
    "date": "Write a real day as year-month-day: 2026-12-31",
    "time": "Write it like 09:30, with seconds only when they are not zero",
    "period": "Write two days, first not after last: 2026-01-01/2026-03-31",
    "version": "Write it like 1.0 or 2.1.3",
    "email": "Write it like rina@client.example, with a lower-case host",
    "npwp": "Write 16 digits",
    "country": "Write a two-letter country code such as ID",
    "evidence": "Write a file name such as uat-01.png",
    "prose": "Write a text, or a list of texts",
}
TOTAL_WORDS = set("""total|totals|grand total|total amount|total price|total cost|sum|subtotal|sub total
sub-total|jumlah|jumlah total|total jumlah|total harga|total biaya|total keseluruhan|subjumlah
sub jumlah|sub-jumlah""".replace("\n", "|").split("|"))


def load_list(name, member):
    path = HERE.parent.parent / "spec" / "data" / name
    return json.loads(path.read_text(encoding="utf-8"))[member]


def is_blank(value):
    return value is None or value == "" or value == []


def real_day(text):
    try:
        datetime.date.fromisoformat(text)
        return True
    except ValueError:
        return False


def money(value):
    code, number = value.split(" ")
    return code, Decimal(number)


def show(value):
    if isinstance(value, tuple):
        code, number = value
        digits = CURRENCIES.get(code, 2)
        return f"{code} {number:.0f}" if number == number.to_integral() else f"{code} {number:.{digits}f}"
    return str(value)


CURRENCIES = load_list("currencies.json", "digits")
COUNTRIES = load_list("countries.json", "codes")
MONEY = re.compile(r"[A-Z]{3} -?(0|[1-9][0-9]*)(\.[0-9]+)?")


def right_meaning(kind, value):
    """What a pattern cannot say about a value."""
    if kind == "date":
        return real_day(value)
    if kind == "period":
        first, last = value.split("/")
        return real_day(first) and real_day(last) and first <= last
    if kind == "time":
        return not value.endswith(":00") or len(value) == 5
    if kind == "money":
        code, number = value.split(" ")
        if code not in CURRENCIES or number == "-0":
            return False
        decimals = number.partition(".")[2]
        return not decimals or (len(decimals) == CURRENCIES[code] and set(decimals) != {"0"})
    if kind == "percent":
        return value != "-0%"
    if kind == "country":
        return value in COUNTRIES
    if kind in ("text", "ref"):
        return value.strip() == value
    if kind == "evidence":
        return len(value) <= 200 and not any(part.endswith(".") for part in value.split("/"))
    return True


class Checker:
    def __init__(self, schema, document, attachments):
        self.schema = schema
        self.document = document
        self.attachments = attachments
        self.errors = []

    def add(self, where, message):
        if (where, message) not in self.errors:
            self.errors.append((where, message))

    # The part of JSON Schema that the schemas use.
    def shape(self, schema, value, where):
        kind = None
        if "$ref" in schema:
            kind = schema["$ref"].rsplit("/", 1)[1]
            schema = self.schema["$defs"][kind]
        if "const" in schema:
            if value != schema["const"] or isinstance(value, bool):
                self.add(where, f"This must be {json.dumps(schema['const'])}.")
            return
        if "enum" in schema:
            if value not in schema["enum"]:
                self.add(where, f"`{value}` is not a right value. Use one of: {', '.join(schema['enum'])}.")
            return
        if "anyOf" in schema:
            if not any(self.fits(option, value) for option in schema["anyOf"]):
                self.add(where, f"This is not right. {HINTS[kind]}.")
            return
        if schema["type"] == "object":
            return self.object(schema, value, where)
        if schema["type"] == "array":
            return self.array(schema, value, where)
        if not self.fits(schema, value) or not right_meaning(kind, value):
            self.add(where, f"`{show_json(value)}` is not a right `{kind}`. {HINTS[kind]}.")

    def fits(self, schema, value):
        kind = schema["type"]
        if kind == "string":
            return (isinstance(value, str) and len(value) >= schema.get("minLength", 0)
                    and len(value) <= schema.get("maxLength", len(value))
                    and re.search(schema.get("pattern", "").replace("$", r"\Z"), value) is not None)
        if kind == "integer":
            return isinstance(value, int) and not isinstance(value, bool)
        if kind == "boolean":
            return isinstance(value, bool)
        if kind == "array":
            return (isinstance(value, list) and len(value) >= schema.get("minItems", 0)
                    and all(self.fits(schema["items"], item) for item in value))
        raise ValueError(kind)

    def object(self, schema, value, where):
        if not isinstance(value, dict):
            self.add(where, "This must be an object: { \"key\": value }.")
            return
        known = schema.get("properties", {})
        for key in schema.get("required", []):
            if is_blank(value.get(key)):
                target = f"{where}.{key}" if where else key
                part = known[key]
                if not where and (part.get("type") in ("array", "object") or part.get("$ref") == "#/$defs/prose"):
                    self.add(target, f"The section `{key}` is needed. Add the section.")
                else:
                    self.add(target, f"`{key}` is needed. Add the value.")
        for key, item in value.items():
            target = f"{where}.{key}" if where else key
            if key in known:
                if is_blank(item):
                    continue  # a needed value was reported above
                self.shape(known[key], item, target)
            elif schema.get("additionalProperties") is False:
                self.add(target, f"`{key}` is not known. Check the spelling of the key"
                         + (", or use `other_sections`." if not where else "."))

    def array(self, schema, value, where):
        if not isinstance(value, list):
            self.add(where, "This must be a list: [ ... ].")
            return
        rows = [item for item in value if not (isinstance(item, dict) and "subtotal" in item)]
        if len(rows) < schema.get("minItems", 0):
            self.add(where, f"{schema['minItems']} rows are needed, but there are {len(rows)}. Add more.")
        for number, item in enumerate(value):
            if isinstance(item, dict) and "subtotal" in item:
                continue
            self.shape(schema["items"], item, f"{where}[{number}]")

    # What JSON Schema cannot say.
    def rows(self, section):
        found = self.document.get(section)
        path = section
        if isinstance(found, dict):
            found, path = found.get("rows"), f"{section}.rows"
        if not isinstance(found, list):
            return []
        return [(f"{path}[{n}]", row) for n, row in enumerate(found) if isinstance(row, dict)]

    @staticmethod
    def number(value):
        """The exact value of a count or money cell, or None if it is blank or wrong."""
        if isinstance(value, int) and not isinstance(value, bool):
            return value
        if isinstance(value, str) and MONEY.fullmatch(value) and right_meaning("money", value):
            return money(value)
        return None

    def rules(self):
        names = {}
        for section in self.document:
            for where, row in self.rows(section):
                if "subtotal" in row:
                    continue
                self.untagged_total(where, row, section)
                for key in ("id", "term") if section != "other_sections" else ():
                    name = row.get(key)
                    if isinstance(name, str) and name:
                        if name in names:
                            self.add(f"{where}.{key}", f"`{name}` is used twice. Give each id and term its own name.")
                        names[name] = where
                evidence = row.get("evidence")
                for n, name in enumerate(evidence if isinstance(evidence, list) else []):
                    at = f"{where}.evidence[{n}]"
                    if isinstance(name, str) and name and not (self.attachments / name).is_file():
                        self.add(at, f"`{name}` is not attached. Attach the file with exactly this name.")
        for where, row in self.rows("defects"):
            test = row.get("test")
            if isinstance(test, str) and test and test not in names:
                self.add(f"{where}.test", f"Nothing is named `{test}`. Point at an id or a term that exists once.")
        for rule in self.schema["x-rules"]:
            getattr(self, "rule_" + rule["kind"].replace("-", "_"))(rule)

    def untagged_total(self, where, row, section):
        holder = self.document.get(section)
        if not isinstance(holder, dict):
            return
        for key, value in row.items():
            if isinstance(value, str):
                words = " ".join(value.lower().split()).rstrip(":").strip()
                first = words.split(" ")[0].rstrip(":") if words else ""
                has_money = any(isinstance(v, str) and re.match(r"[A-Z]{3} -?\d", v) for v in row.values())
                if words in TOTAL_WORDS or (has_money and first in ("total", "totals", "subtotal", "jumlah")
                                            and value is next(iter(row.values()))):
                    self.add(f"{where}.{key}", "This row looks like a total. Put a total in `total`, or write {\"subtotal\": ...}.")

    def rule_required_when(self, rule):
        for where, row in self.rows(rule["section"]):
            if row.get(rule["when"]["column"]) in rule["when"]["in"] and is_blank(row.get(rule["column"])):
                self.add(f"{where}.{rule['column']}", f"`{rule['column']}` is needed when `{rule['when']['column']}` is "
                         f"{' or '.join(rule['when']['in'])}. Add the value.")

    def rule_unique(self, rule):
        seen = set()
        for where, row in self.rows(rule["section"]):
            value = row.get(rule["column"])
            if isinstance(value, str) and value:
                if value in seen:
                    self.add(f"{where}.{rule['column']}", "This value is there twice. Use a different value.")
                seen.add(value)

    def rule_product(self, rule):
        for where, row in self.rows(rule["section"]):
            first, second, result = (self.number(row.get(c)) for c in rule["factors"] + [rule["result"]])
            if isinstance(first, int) and isinstance(second, tuple) and isinstance(result, tuple):
                right = (second[0], first * second[1])
                if right != result:
                    self.add(f"{where}.{rule['result']}", f"The product is {show(right)}. Check the factors and the result.")

    def rule_total(self, rule):
        section = self.document.get(rule["section"])
        if not isinstance(section, dict) or not isinstance(section.get("rows"), list):
            return
        column, path = rule["column"], rule["section"]
        cells, since, unit = [], [], None
        for where, row in self.rows(path):
            if "subtotal" in row:
                self.compare(f"{where}.subtotal", since, row["subtotal"])
                since = []
                continue
            if is_blank(row.get(column)):
                continue
            value = self.number(row.get(column))
            if value is None:
                return
            if isinstance(value, tuple):
                if unit and value[0] != unit:
                    self.add(f"{where}.{column}", "Use one currency in a column that is added up.")
                    return
                unit = value[0]
            cells.append(value)
            since.append(value)
        self.compare(f"{path}.total", cells, section.get("total"))

    def compare(self, where, cells, stated):
        value = self.number(stated)
        if value is None:
            if where.endswith(".subtotal"):
                self.add(where, f"`{show_json(stated)}` is not a right sum. {HINTS['money']}, or a whole number for points.")
            return
        if not cells:
            self.add(where, "There is nothing to add here. Put rows before it.")
            return
        right = (cells[0][0], sum(c[1] for c in cells)) if isinstance(cells[0], tuple) else sum(cells)
        if value != right:
            self.add(where, f"The rows add up to {show(right)}, but `{where.rsplit('.', 1)[1]}` says {show(value)}. Check the rows and the total.")

    def rule_total_equals(self, rule):
        section = self.document.get(rule["section"])
        if not isinstance(section, dict):
            return
        total = self.number(section.get("total"))
        field = self.number(self.document.get(rule["field"]))
        if total is not None and field is not None and total != field:
            self.add(rule["field"], f"`{rule['field']}` is {show(field)}, but the total of `{rule['section']}` is {show(total)}. "
                     "Make the total and this value the same.")


def show_json(value):
    return value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)


def no_repeats(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"The key `{key}` is there twice. Keep one.")
        result[key] = value
    return result


def check(text, attachments):
    """A list of (path, message). Empty means the document is right."""
    try:
        document = json.loads(text, object_pairs_hook=no_repeats)
    except json.JSONDecodeError as error:
        return [(f"line {error.lineno}, column {error.colno}", f"This is not valid JSON: {error.msg}.")]
    except ValueError as error:
        return [("the document", str(error))]
    if not isinstance(document, dict):
        return [("the document", "The document must be one object: { ... }.")]
    kind = document.get("kind")
    if kind not in KINDS:
        return [("kind", f"`kind` is needed. Use one of: {', '.join(KINDS)}.")]
    schema = json.loads((HERE / "schemas" / f"{kind}.json").read_text(encoding="utf-8"))
    checker = Checker(schema, document, attachments)
    checker.object(schema, document, "")
    checker.rules()
    return checker.errors


def main():
    parser = argparse.ArgumentParser(description="Check a JSON business document.")
    parser.add_argument("file", type=pathlib.Path)
    parser.add_argument("--attachments", type=pathlib.Path, help="the folder of the attached files [default: the folder of the document]")
    options = parser.parse_args()
    try:
        text = options.file.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        print(f"{options.file}: cannot be read: {error}", file=sys.stderr)
        return 2
    errors = check(text, options.attachments or options.file.parent)
    for where, message in errors:
        print(f"{options.file}: {where}: error: {message}")
    print(f"{options.file}: {len(errors)} errors.")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
