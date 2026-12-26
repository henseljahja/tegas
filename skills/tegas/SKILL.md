---
name: tegas
description: Write or fix a Tegas document (.tegas), a strict Markdown-like format with typed values, checked totals and profiles. Use when asked for a .tegas file, or for a test (UAT) report, handover, contract, sprint report, meeting minutes, quotation or invoice in Tegas, or to fix errors from `tegas check`. Explains how to write facts that are missing, vague or contradicting without guessing.
license: Apache-2.0
---

# Write a Tegas document

A Tegas file looks like Markdown, but values have types and a checker reads them. The checker sees **form, not truth**. It cannot see a wrong fact or a contradiction in your source. That part is your job.

## 1. The rules that matter most: what is open

- **Never guess.** Use only what the source gives, and what follows from it for certain, such as a sum or a product.
- **Never make a vague date exact.** "By 3 October" is the day `2026-10-03`, if the source tells you the year. "Before 3 October", "around the 3rd", "early autumn", "in a few weeks" and "soon" are **not** a day. Keep the words of the source in the text, such as `Send the files (before 3 October)`, leave the typed date cell empty, and name it under Open questions. The same holds for amounts ("about 5 million"), times and lengths of time.
- **Never leave a needed section empty.** If the source says nothing about it, write one sentence that says so: "Who pays for travel is not agreed." Do not invent the rule.
- **Name each contradiction.** Two dates for one event, a stated total that is not the sum of its lines, a length of time that does not fit the start and end dates. Give both versions. If the source itself corrects a value ("change that to 12"), use the new one: that is not a contradiction.
- **Name each missing fact** that the document needs: an email, an owner, a date, the file that proves a result.
- **A right document may keep a checker error.** A needed fact that the source does not give stays empty, and the checker says so. Keep the error and say why. Never fill a place to make the checker quiet.

Put these in a section at the end, one line each:

```text
## Open questions

- The phone number of Budi Contoh is not given.
- The source gives two different names for the new printer.
```

In another language, write the heading in that language, such as `## Pertanyaan terbuka`.

Before you finish, read the source once more, line by line. For each fact ask: is it in the document, or named as open?

## 2. The shape of a document

```tegas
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
---

## Summary

The website is live. The photo gallery is not done.

## Deliverables

| ID {id} | Name          | Status {enum:delivery-status} | Evidence {evidence list optional} |
|---------|---------------|-------------------------------|-----------------------------------|
| D-01    | Website       | delivered                     | speed.png, handover.pdf           |
| D-02    | Photo gallery | not-delivered                 |                                   |

## Acceptance

The client accepts a deliverable when it is on the live site.

## Cost

| Item {text}          | Qty {count} | Unit price {money} | Amount {money sum} |
|----------------------|-------------|--------------------|--------------------|
| Design, per page     | 12          | IDR 1500000        | IDR 18000000       |
| Hosting, per year    | 2           | IDR 1750000        | IDR 3500000        |
| [Subtotal]{subtotal} |             |                    | IDR 21500000       |
| Discount             | 1           | IDR -1500000       | IDR -1500000       |
| [Total]{total}       |             |                    | IDR 20000000       |

## Signers

| Name {text} | Organisation {text} | Email {email optional} |
|-------------|---------------------|------------------------|
| Rina Contoh | Example Client      | rina@client.example    |
| Budi Contoh | Example Vendor      | budi@vendor.example    |

## Open questions

- The source does not say when the photo gallery will be ready.
```

- The file starts with `---`, then `format: 1`, `profile` and `title`, then the other facts of the profile, then `---`. The values have no quotes.
- Sections are `##` headings. Do not write a `#` title: the title is in the front matter.
- Not allowed: HTML, block quotes, horizontal lines, task lists. Every table line starts and ends with `|`.
- Write `\[`, `\]`, `\{`, `\}`, `\*` and `` \` `` to get these characters as plain text.

## 3. Profiles: what each kind of document needs

The profile says which facts, sections and columns are needed. Do not work from memory.

- `tegas profiles` lists the profiles, such as `uat@1.0`, `deliverable@1.0`, `contract@1.0`, `sprint@1.0`, `minutes@1.0`, `quotation@1.0` and `invoice@1.0`.
- In the Tegas repository, `conformance/samples/` has right documents to copy the shape from (`uat-*`, `contract-*`, `quotation-*` and more), and `profiles/NAME@1.0.json` lists what one profile needs.
- Or write the front matter and your sections, and run the check: it names every needed part that is not there.

Sections and columns are found by their **id**, not by their words. In English, `## Summary` has the id `summary` and a column `Unit price` has the id `unit-price`. In another language, write the id yourself: `#summary` in braces.

```tegas
---
format: 1
profile: change-request@1.0
title: Perubahan penyiraman kebun warga
lang: id
number: PP-07
date: 2026-06-08
client: Paguyuban Kebun Contoh
project: Penyiraman kebun
reference: SPK/2026/03
requested-by: Joko Contoh
status: proposed
new-value: IDR 20000000
---

## Alasan {#reason}

Bedeng di sisi timur sering kering.

## Perubahan {#changes}

| ID {id #id} | Saat ini {#current} | Usulan {#proposed} |
|-------------|---------------------|--------------------|
| U-1         | Keran diputar warga | Sensor tanah basah |

## Dampak {#impact}

Pemasangan bertambah satu hari.

## Biaya {#cost}

| Uraian {#item}      | Nilai {money sum #amount} |
|---------------------|---------------------------|
| Nilai SPK           | IDR 18000000              |
| Sensor              | IDR 2500000               |
| Pipa batal dipasang | IDR -500000               |
| [Nilai baru]{total} | IDR 20000000              |

## Penandatangan {#signers}

| Nama {text #name} | Organisasi {text #organisation} | Surel {email #email} | Peran {enum:signer-role #role} |
|-------------------|---------------------------------|----------------------|--------------------------------|
| Joko Contoh       | Paguyuban Kebun Contoh          | joko@kebun.example   | requested-by                   |
| Mira Sampel       | CV Sampel Tirta                 | mira@tirta.example   | approved-by                    |
```

## 4. Typed values

Give a column a type in its header, `Due {date}`, or a value in the text, `[IDR 750000]{money}`. Each type has one spelling.

| Type | Right | Wrong |
|---|---|---|
| `money` | `IDR 1500000`, `USD 42.50` | `Rp 1.500.000`, `IDR 1,500,000`, `IDR 1.5 juta` |
| `count` | `12` | `12.0`, `1,000` |
| `date` | `2026-12-31` | `31/12/2026`, `31 December 2026` |
| `time` | `09:30` | `9:30`, `09.30` |
| `period` | `2026-01-01/2026-03-31` | `Q1 2026` |
| `percent` | `11%`, `2.5%` | `11 %`, `2,5%` |
| `span` | `30 days`, `1 month` | `30 day`, `30d` |
| `version` | `2.1.3` | `v2.1` |
| `email` | `rina@client.example` | `rina@client` |
| `npwp` | `0012345678901000` | `01.234.567.8-901.000` |

- Change the spelling of the source, never its value: "750rb" is `IDR 750000`, "2,25 jt" is `IDR 2250000`. `rb` and `ribu` are thousands, `jt` and `juta` are millions.
- Money decimals are written only when they are not zero.
- In the text you may write amounts and dates as normal words.
- A column of yes or no, such as `present` in the minutes, is `{bool}` with `true` or `false`.
- A column of words from a list is `{enum:LIST}`, and the words are English in every language. The common lists are `result`, `severity` and `defect-status` (UAT), `delivery-status`, `item-status` (sprint), `action-status` (minutes), `line-kind` (quotation, invoice) and `signer-role` (signers, where the profile has roles). To find the words of a list, write `?` in one of its cells and run the check: the message says `Use one of:` and the words.
- For a front matter key with a list, the check does not name the words (the message ends at `Use one of: .`). `payment-method` is `transfer`, `cash`, `card` or `other`. For another key, look under `enums` in `profiles/NAME@1.0.json`.
- `optional` lets a cell be empty: `{date optional}`. If the profile needs the value anyway, the checker still says so, and that is right. `list` puts several values in one cell, with commas.
- A file that proves a row goes in an `{evidence list}` column by its name, as in the source.
- `ref` points at an `id` that exists: `[BUG-01]{ref}`. Each id is used once.

## 5. Totals

- Mark the column with `sum`: `Amount {money sum}`, `Points {count sum}`.
- The total is the last row, `[Total]{total}`. It adds all data rows above it.
- `[Subtotal]{subtotal}` adds the rows since the subtotal before it. The total does not add subtotals again.
- A tax or a discount is a data row of its own. A discount is negative: `IDR -500000`.
- Always tag a total row. A plain "Total" row without the tag is an error in most profiles and only a warning in some (`minutes`, `record`, `api`, `config`, `user-guide`), and it is not checked as a total.
- Calculate every product and sum again, row by row. If the source states another total, write the right sum in the table and name both under Open questions.

## 6. Check and fix

```sh
tegas check --format json document.tegas
```

Add `--attachments FOLDER` if the named files are in another folder. The result lists, for each file, `errors`, `warnings` and `diagnostics` with `code`, `line`, `column` and `message`. The exit code is 0 only if there are no errors.

1. Fix each message that you can fix **from the source**. `tegas fmt document.tegas` fixes spacing.
2. Run the check again. Stop after about 5 rounds.
3. Errors that remain because a fact is not in the source stay. Check that each is under Open questions.
4. Never change a value, delete a row or remove `sum` or a type just to silence an error.

Then read the document next to the source. A clean check does not mean that the facts are right.

## 7. Using this guide without skills

With any AI tool, paste this whole file at the start of the chat, then your source and the sample of your kind of document, and say: "Write this as a Tegas document. Follow the guide." If the tool cannot run programs, run `tegas check --format json` yourself and paste the result back.
