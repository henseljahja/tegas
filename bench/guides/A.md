# How to write the document in Markdown

You write one plain Markdown file.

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

Start with the title and the facts at the top, one on each line. Then write one `##` heading for each section. Use a table where the section has rows, and normal text or a list elsewhere.

```text
# Website handover

- **Client:** Example Client
- **Vendor:** Example Vendor
- **Project:** Company website
- **Version:** 1.0
- **Date:** 2026-09-14
- **Contract number:** EC/2026/017

## Summary

The website is live. The second language is not done.

## Deliverables

| ID | Name | Status | Evidence |
|---|---|---|---|
| D-01 | Website | delivered | speed.png, handover.pdf |
| D-02 | Second language | not-delivered | |

## Acceptance

The client accepts a deliverable when it is on the live site.

## Cost

| Item | Qty | Unit price | Amount |
|---|---:|---:|---:|
| Design, per page | 12 | IDR 1,500,000 | IDR 18,000,000 |
| Training | 2 | IDR 1,750,000 | IDR 3,500,000 |
| **Total** | | | **IDR 21,500,000** |

## Signers

| Name | Organisation | Email |
|---|---|---|
| Rina Contoh | Example Client | rina@client.example |

## Open questions

- The email of the second signer is not given.
```

**Values**

- Money has a currency and a number: `IDR 1,500,000` in an English document, `Rp 1.500.000` in an Indonesian one. Use one style in the whole document.
- A date is clear in any style that names the day, the month and the year: `14 September 2026` or `2026-09-14`. A period has a first and a last day.
- A time is `09:30`. Yes and no are words. A version is a number such as `2.1.3`.

**Tables**

- Put a line of dashes under the header. Give every row the same number of cells.
- Leave a cell empty if the value is not known. Write `\|` for a bar inside a cell.
- Put the total in the last row, under the column it adds up. A subtotal gets its own row and is not added again.

**Text**

- Use `##` for a section and `###` for a part of it. Use `-` for a list and `1.` for steps.
- In an Indonesian document, write the headings and the column names in Indonesian.
- In a contract, make a defined term bold where it is defined, and use it with the same capital letters after that.
- An item in Definitions says what one term means.
- Results that belong to a defect are named by their test id, such as `UAT-05`.

**Before you hand in**

There is no checker for this format. Read your document again next to the brief, and correct what you find:

1. Is every row of the brief there, with its own values?
2. Is each amount the product of its row, and each total the sum of its rows?
3. Does each result marked `pass`, and each item marked `delivered`, have its evidence, if the brief gives one?
4. Is each section of the list above there?
5. Is everything that the brief leaves open under "Open questions"?
