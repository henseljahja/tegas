# How to write the document in Tegas

You write one `.tegas` file. It looks like Markdown, but values have a type. A checker says if its form is right.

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

Start with the facts at the top between two `---` lines: first `format`, `profile` and `title`. The profile is `uat@1.0`, `deliverable@1.0`, `contract@1.0`, `sprint@1.0` or `minutes@1.0`. Then write one `##` heading for each section.

```text
---
format: 1
profile: deliverable@1.0
title: Website handover
lang: en
client: Example Client
vendor: Example Vendor
project: Company website
version: 1.0
date: 2026-09-14
contract-number: EC/2026/017
---

## Summary

The website is live. The second language is not done.

## Deliverables

| ID {id} | Name | Status {enum:delivery-status} | Evidence {evidence list optional} |
|---|---|---|---|
| D-01 | Website | delivered | speed.png, handover.pdf |
| D-02 | Second language | not-delivered | |

## Acceptance

The client accepts a deliverable when it is on the live site.

## Cost

| Item {text} | Qty {count} | Unit price {money} | Amount {money sum} |
|---|---|---|---|
| Design, per page | 12 | IDR 1500000 | IDR 18000000 |
| Training | 2 | IDR 1750000 | IDR 3500000 |
| [Total]{total} | | | IDR 21500000 |

## Signers

| Name {text} | Organisation {text} | Email {email optional} |
|---|---|---|
| Rina Contoh | Example Client | rina@client.example |

## Open questions

- The email of the second signer is not given.
```

**Values**

- Money is `IDR 1500000` or `USD 42.50`. No separators, and decimals only if they are not zero.
- A date is `2026-12-31`, a time `09:30`, a period `2026-01-01/2026-03-31`, a version `2.1.3`, an NPWP 16 digits (put `0` before an older one with 15).

**Columns and sections**

- Other typed columns: `Result {enum:result}`, `Severity {enum:severity}`, defect `Status {enum:defect-status}`, `Test {ref}`, `Points {count sum}`, item `Status {enum:item-status}`, `Present {bool}` with `true` or `false`, `Due {date}`, action `Status {enum:action-status}`, `NPWP {npwp}`. Columns without a type hold free text.
- Add `optional` to a type if a cell may be empty. A `list` has commas between its values.
- A `[Subtotal]{subtotal}` row is not added again. The first cell of the last row is `[Total]{total}`.
- In another language, add the English id: `## Ringkasan {#summary}`, `Hasil {enum:result #result}`, `Alasan {#reason}`.
- In Definitions, write `[Services]{term} means ...`, and use it later as `[Services]{ref}`.
- An id is used once. Not allowed: a `#` title, block quotes, HTML and horizontal lines. Write `\[`, `\*` and `\{` for the plain characters.

**Before you hand in**

Run the checker and correct what it finds. Each message says where the problem is and what to do. `bench/bin/tegas fmt document.tegas` corrects spacing.

```text
bench/bin/tegas check --attachments ATTACHMENTS document.tegas
```

The checker sees form, not truth. Read your document again next to the brief too. If the only errors left are about a fact that the brief does not give, hand it in with those errors.
