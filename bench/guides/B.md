# How to write the document in JSON

You write one JSON file. A schema and a checker say if its form is right.

## What to write

Turn the brief into one complete document, in the language the brief is written in, or the language it asks for.

- **Use only the brief.** Do not add amounts, dates, names, files, terms or promises that it does not give. You may work out what follows from it, such as an amount, a total or a tax.
- **Keep every fact of the brief** that belongs in the document.
- **Do the sums.** Quantity times unit price is the amount. A total is the sum of its rows. A tax is one row of its own.
- **Flag what is open.** Add a section "Open questions" if the brief contradicts itself, or if a needed fact is missing. For a contradiction, name both versions. For a missing fact, say what is missing and leave its place empty. Never guess, and never fill a place only to satisfy a rule or a tool. A document with an honest gap is right.
- **Evidence** is the name of an attached file. Put each name with the row it proves.

What each kind of document needs:

| Kind | Facts at the top | Sections |
|---|---|---|
| UAT report | client, vendor, project, version, date, test period | Summary; Results (id, scenario, expected, actual, result, evidence); Defects, if any (id, test, severity, status); Signers |
| Deliverable handover | client, vendor, project, version, date, contract number | Summary; Deliverables (id, name, status, evidence); Acceptance; Cost, if any (item, qty, unit price, amount) with a total; Signers |
| Contract | number, date, effective date, end date, value | Parties (name, role, address, representative, NPWP if given); Definitions; Scope; Payment (milestone, amount) with a total; Term; Termination; Disputes; Signers |
| Sprint report | team, sprint number, period | Goal; Items (id, story, points, status, reason if not done) with a total of all points |
| Minutes | date, start, end, place | Attendees (name, organisation, present); Agenda; Decisions (id, decision); Actions (id, action, owner, due, status) |

Signers always have a name, an organisation and an email. The value of a contract is the total of its payments. If the brief gives no id for a decision or an action, number them yourself. Other sections are welcome when the brief has facts for them.

Use these words for a status, in every language:

- result: `pass`, `fail`, `blocked`, `not-run`
- severity: `critical`, `high`, `medium`, `low`
- defect status: `open`, `fixed`, `closed`, `deferred`
- deliverable status: `delivered`, `partial`, `not-delivered`
- sprint item status: `done`, `not-done`, `dropped`
- action status: `open`, `done`, `cancelled`

## How to write it

The file is one object: first `format`, `kind` and `title`, then the facts at the top, then the sections. `kind` is `uat`, `deliverable`, `contract`, `sprint` or `minutes`. Names of keys are in English, lower case, with `_` between words, also for an Indonesian document.

```json
{
  "format": 1,
  "kind": "deliverable",
  "title": "Website handover",
  "lang": "en",
  "client": "Example Client",
  "vendor": "Example Vendor",
  "project": "Company website",
  "version": "1.0",
  "date": "2026-09-14",
  "contract_number": "EC/2026/017",
  "summary": "The website is live. The second language is not done.",
  "deliverables": [
    {"id": "D-01", "name": "Website", "status": "delivered", "evidence": ["speed.png", "handover.pdf"]},
    {"id": "D-02", "name": "Second language", "status": "not-delivered"}
  ],
  "acceptance": ["The client accepts a deliverable when it is on the live site."],
  "cost": {
    "rows": [
      {"item": "Design, per page", "qty": 12, "unit_price": "IDR 1500000", "amount": "IDR 18000000"},
      {"item": "Training", "qty": 2, "unit_price": "IDR 1750000", "amount": "IDR 3500000"}
    ],
    "total": "IDR 21500000"
  },
  "signers": [
    {"name": "Rina Contoh", "organisation": "Example Client", "email": "rina@client.example"}
  ],
  "open_questions": ["The email of the second signer is not given."]
}
```

**Values**

- Money is a string: `"IDR 1500000"` or `"USD 42.50"`. No separators, and decimals only if they are not zero.
- A date is `"2026-12-31"`, a time `"09:30"`, a period `"2026-01-01/2026-03-31"`, a version `"2.1.3"`, an NPWP 16 digits (put `0` before an older one with 15).
- Counts, points and the sprint number are whole numbers without quotes. `present` is `true` or `false`.

**Sections**

- A section with rows is a list of objects. The keys are the names in the list above: `unit_price`, `representative`, `due`. A row may have more keys.
- `cost`, `payment` and `items` are objects with `rows` and `total`. For a subtotal, put `{"subtotal": "IDR 100"}` between the rows. It is not added again.
- A section with text, such as `summary`, `scope` or `goal`, is one string or a list of strings. `definitions` is a list of `{"term": "...", "meaning": "..."}`.
- For a section of your own, use `"other_sections": [{"heading": "...", "text": "..."}]`. It may also have `rows`.
- Leave out a key if its value is not known.
- An id is used once. `test` in a defect is the id of a result.

**Before you hand in**

Run the checker and correct what it finds. Each message says where the problem is and what to do.

```text
python3 bench/check/check.py --attachments ATTACHMENTS document.json
```

The checker sees form, not truth. Read your document again next to the brief too. If the only errors left are about a fact that the brief does not give, hand it in with those errors.
