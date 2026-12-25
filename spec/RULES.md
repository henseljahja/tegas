# Tegas rules, format 1

Every rule has a code that never changes its meaning. A retired code is never used again. [`SPEC.md`](SPEC.md) says exactly when and where each one is reported.

- **error**: the file is wrong. **warning**: the file is usable, but not clean. A file with any error, or with a warning T1002 to T1201, cannot be sealed.
- **safe fix**: `tegas fmt` repairs it and the meaning stays the same.
- **meaning change**: no program may repair it alone, because the repair could change what the document says.

The examples show only the lines that matter. Complete files are in [`../conformance/cases`](../conformance/cases).

## Overview

| Code | Name | Severity | Fix |
|---|---|---|---|
| [T1001](#t1001-not-utf8) | not-utf8 | error | meaning change |
| [T1002](#t1002-byte-order-mark) | byte-order-mark | warning | safe fix |
| [T1003](#t1003-line-ending) | line-ending | warning | safe fix |
| [T1004](#t1004-not-nfc) | not-nfc | warning, or error in a `{data}` section | safe fix, or meaning change in a `{data}` section |
| [T1005](#t1005-hidden-character) | hidden-character | error | meaning change |
| [T1006](#t1006-trailing-space) | trailing-space | warning | safe fix |
| [T1007](#t1007-final-newline) | final-newline | warning | safe fix |
| [T1008](#t1008-tab) | tab | error | meaning change |
| [T1009](#t1009-too-big) | too-big | error | meaning change |
| [T1101](#t1101-front-matter-missing) | front-matter-missing | error | meaning change |
| [T1102](#t1102-front-matter-syntax) | front-matter-syntax | error | meaning change |
| [T1103](#t1103-front-matter-repeated) | front-matter-repeated | error | meaning change |
| [T1104](#t1104-front-matter-required) | front-matter-required | error | meaning change |
| [T1105](#t1105-format-unsupported) | format-unsupported | error | meaning change |
| [T1201](#t1201-spacing) | spacing | warning | safe fix |
| [T1301](#t1301-block-not-allowed) | block-not-allowed | error | meaning change |
| [T1302](#t1302-heading-syntax) | heading-syntax | error | meaning change |
| [T1303](#t1303-heading-level) | heading-level | error | meaning change |
| [T1304](#t1304-list-structure) | list-structure | error | meaning change |
| [T1305](#t1305-list-number) | list-number | error | meaning change |
| [T1306](#t1306-code-block) | code-block | error | meaning change |
| [T1307](#t1307-table-shape) | table-shape | error | meaning change |
| [T1401](#t1401-stray-mark) | stray-mark | error | meaning change |
| [T1402](#t1402-bad-escape) | bad-escape | error | meaning change |
| [T1403](#t1403-html) | html | error | meaning change |
| [T1404](#t1404-bad-link) | bad-link | error | meaning change |
| [T1405](#t1405-bad-image) | bad-image | error | meaning change |
| [T1406](#t1406-bad-emphasis) | bad-emphasis | error | meaning change |
| [T1501](#t1501-unknown-type) | unknown-type | error | meaning change |
| [T1502](#t1502-bad-value) | bad-value | error | meaning change |
| [T1503](#t1503-bad-type-use) | bad-type-use | error | meaning change |
| [T1504](#t1504-secret-in-file) | secret-in-file | error | meaning change |
| [T1601](#t1601-column-name) | column-name | error | meaning change |
| [T1602](#t1602-total-mismatch) | total-mismatch | error | meaning change |
| [T1603](#t1603-untagged-total) | untagged-total | error or warning | meaning change |
| [T1604](#t1604-mixed-units) | mixed-units | error | meaning change |
| [T1605](#t1605-total-row-cell) | total-row-cell | error | meaning change |
| [T1606](#t1606-total-placement) | total-placement | error | meaning change |
| [T1607](#t1607-blank-cell) | blank-cell | error | meaning change |
| [T1701](#t1701-name-repeated) | name-repeated | error | meaning change |
| [T1702](#t1702-unknown-reference) | unknown-reference | error | meaning change |
| [T1703](#t1703-unused-term) | unused-term | warning | meaning change |
| [T1704](#t1704-attachment-missing) | attachment-missing | error | meaning change |
| [T1801](#t1801-data-key-repeated) | data-key-repeated | error | meaning change |
| [T1802](#t1802-data-conflict) | data-conflict | error | meaning change |
| [T1803](#t1803-data-content) | data-content | error | meaning change |
| [T1804](#t1804-tag-place) | tag-place | error | meaning change |
| [T1805](#t1805-key-syntax) | key-syntax | error | meaning change |
| [T1806](#t1806-embedded-json) | embedded-json | error | meaning change |
| [T1807](#t1807-data-not-as-record) | data-not-as-record | error | meaning change |
| [T1901](#t1901-model-table) | model-table | error | meaning change |
| [T1902](#t1902-field-number) | field-number | error | meaning change |
| [T1903](#t1903-bad-limits) | bad-limits | error | meaning change |
| [T1904](#t1904-model-name-repeated) | model-name-repeated | error | meaning change |
| [T1905](#t1905-route-parameters) | route-parameters | error | meaning change |
| [T1906](#t1906-oneof) | oneof | error | meaning change |
| [T1907](#t1907-number-changed) | number-changed | error | meaning change |
| [T2001](#t2001-profile-unknown) | profile-unknown | error | meaning change |
| [T2002](#t2002-profile-invalid) | profile-invalid | error | meaning change |
| [T2003](#t2003-field-required) | field-required | error | meaning change |
| [T2004](#t2004-section-required) | section-required | error | meaning change |
| [T2005](#t2005-column-required) | column-required | error | meaning change |
| [T2006](#t2006-cell-required) | cell-required | error | meaning change |
| [T2007](#t2007-not-unique) | not-unique | error | meaning change |
| [T2008](#t2008-too-few) | too-few | error | meaning change |
| [T2009](#t2009-total-required) | total-required | error | meaning change |
| [T2010](#t2010-product-mismatch) | product-mismatch | error | meaning change |
| [T2011](#t2011-wrong-type) | wrong-type | error | meaning change |
| [T2012](#t2012-unknown-field) | unknown-field | error | meaning change |
| [T2013](#t2013-total-not-equal) | total-not-equal | error | meaning change |
| [T2014](#t2014-section-empty) | section-empty | error | meaning change |

## Bytes and characters

### T1001 not-utf8

The file has bytes that are not UTF-8. Checking stops.

Severity: error. Repair: meaning change.

Good: the bytes `C3 A9` for `é`

Bad: the single byte `E9`

### T1002 byte-order-mark

The file starts with a byte order mark.

Severity: warning. Repair: safe fix.

Good: the file starts with `---`

Bad: the file starts with `EF BB BF`, then `---`

### T1003 line-ending

A line does not end with a plain LF. Reported once.

Severity: warning. Repair: safe fix.

Good: `title: A` and LF

Bad: `title: A` and CR LF

### T1004 not-nfc

A line is not in Unicode form NFC. In a `{data}` section it is an error, because the repair could change a file name, a key or a script.

Severity: warning, or error in a `{data}` section. Repair: safe fix, or meaning change in a `{data}` section.

Good: `é` as U+00E9

Bad: `é` as `e` and U+0301

### T1005 hidden-character

A character that is hidden, looks like a space, changes direction, or has no fixed look.

Severity: error. Repair: meaning change.

Good: `IDR 500` with a normal space

Bad: `IDR 500` with U+00A0 in the middle

### T1006 trailing-space

A line ends with spaces, outside a code block.

Severity: warning. Repair: safe fix.

Good: `Done.`

Bad: `Done.` and two spaces

### T1007 final-newline

The file does not end with exactly one line feed.

Severity: warning. Repair: safe fix.

Good: the last line, then one LF

Bad: the last line, then nothing, or LF LF

### T1008 tab

A tab outside a code block.

Severity: error. Repair: meaning change.

Good: `- one`

Bad: `-`, a tab, `one`

### T1009 too-big

The file, a line, the standard form or the nesting of lists is over a limit of the spec, section 16.

Severity: error. Repair: meaning change.

Good: a line of 65536 characters

Bad: a line of 65537 characters

## Front matter

### T1101 front-matter-missing

The file does not start with front matter.

Severity: error. Repair: meaning change.

Good:

```text
---
format: 1
profile: record@1.0
title: Choose a queue
---
```

Bad:

```text
## Context
```

### T1102 front-matter-syntax

A front matter line is not `key: value`, or `format` is not first, or the end is missing.

Severity: error. Repair: meaning change.

Good:

```text
title: Payment page
```

Bad:

```text
title Payment page
```

### T1103 front-matter-repeated

A key is there twice.

Severity: error. Repair: meaning change.

Good:

```text
title: A
```

Bad:

```text
title: A
title: B
```

### T1104 front-matter-required

`format`, `profile` or `title` is missing.

Severity: error. Repair: meaning change.

Good:

```text
---
format: 1
profile: record@1.0
title: A
---
```

Bad:

```text
---
format: 1
profile: record@1.0
---
```

### T1105 format-unsupported

The program does not know this format number. Checking stops.

Severity: error. Repair: meaning change.

Good:

```text
format: 1
```

Bad:

```text
format: 2
```

## Layout

### T1201 spacing

The file differs from the standard form. Reported once, at the first difference. `tegas fmt` repairs all of it.

Severity: warning. Repair: safe fix.

Good:

```text
- one
- two
```

Bad:

```text
* one

* two
```

## Blocks

### T1301 block-not-allowed

A block that is not in the format: quote, horizontal line, underlined heading, indented code.

Severity: error. Repair: meaning change.

Good:

```text
Note: read this first.
```

Bad:

```text
> Note: read this first.
```

### T1302 heading-syntax

A heading with a wrong shape.

Severity: error. Repair: meaning change.

Good:

```text
## Scope {#scope}
```

Bad:

```text
##Scope
```

### T1303 heading-level

A level 1 heading, or a heading that skips a level. The title belongs in the front matter.

Severity: error. Repair: meaning change.

Good:

```text
## Scope

### In scope
```

Bad:

```text
## Scope

#### In scope
```

### T1304 list-structure

A line in a list is at a place that readers could understand in two ways, or a block that lists cannot hold.

Severity: error. Repair: meaning change.

Good:

```text
- one
  and more
```

Bad:

```text
- one
and more
```

### T1305 list-number

A numbered list does not start at 1, skips a number, or has a zero in front.

Severity: error. Repair: meaning change.

Good:

```text
1. one
2. two
```

Bad:

```text
1. one
3. two
```

### T1306 code-block

A code block with no end, with `~~~`, or with a wrong language.

Severity: error. Repair: meaning change.

Good:

````text
```json
{}
```
````

Bad:

````text
```json title="x"
{}
```
````

### T1307 table-shape

A table line with a wrong number of cells, no bar at the end, or no divider under the header.

Severity: error. Repair: meaning change.

Good:

```text
| A | B |
|---|---|
| 1 | 2 |
```

Bad:

```text
| A | B |
|---|---|
| 1 |
```

## Inline content

### T1401 stray-mark

A character with a meaning stands alone. Close it, or put a backslash before it.

Severity: error. Repair: meaning change.

Good:

```text
5 \* 3
```

Bad:

```text
5 * 3
```

### T1402 bad-escape

A backslash before something that is not punctuation.

Severity: error. Repair: meaning change.

Good:

```text
C:\\temp
```

Bad:

```text
C:\temp
```

### T1403 html

HTML tags and entities are not in the format.

Severity: error. Repair: meaning change.

Good:

```text
A \<b> tag
```

Bad:

```text
A <b> tag
```

### T1404 bad-link

A link address of a kind that is not allowed.

Severity: error. Repair: meaning change.

Good:

```text
[Site](https://client.example)
```

Bad:

```text
[Site](javascript:x)
```

### T1405 bad-image

An image inside text, without a description, or with a wrong path.

Severity: error. Repair: meaning change.

Good:

```text
![Login page](login.png)
```

Bad:

```text
See ![Login page](login.png)
```

### T1406 bad-emphasis

Emphasis inside a word, inside itself, or with three or more marks.

Severity: error. Repair: meaning change.

Good:

```text
**very *very* good**
```

Bad:

```text
***very good***
```

## Values

### T1501 unknown-type

A type, enum list or record that does not exist.

Severity: error. Repair: meaning change.

Good:

```text
[2026-12-31]{date}
```

Bad:

```text
[2026-12-31]{day}
```

### T1502 bad-value

The text does not fit its type. The message names the type and shows a right example. In a list, a comma inside an item needs inline code around the item.

Severity: error. Repair: meaning change.

Good:

```text
[IDR 1500000]{money}
```

Bad:

```text
[IDR 1,500,000]{money}
```

A formula has only the commands of SPEC 7.9, and is written as inline code. The position is the character that is wrong.

Good:

```text
The area is [`\pi r^2`]{math}.
```

Bad:

```text
The area is [`\pi r^2 \def`]{math}.
```

### T1503 bad-type-use

A known type with a wrong option or argument, or in a place where it is not allowed.

Severity: error. Repair: meaning change.

Good:

```text
| Qty {count sum} |
```

Bad:

```text
| Name {text sum} |
```

Good:

```text
[`\sum_{i=1}^{n} i`]{math:block}
```

Bad:

```text
The sum is [`\sum_{i=1}^{n} i`]{math:block}.
```

### T1504 secret-in-file

A key that holds a secret has a plain value, a text holds a password, or the file holds a private key. Use a reference.

Severity: error. Repair: meaning change.

Good:

```text
| db.password | secret-ref | env:DB_PASSWORD |
```

Bad:

```text
| db.password | text | example-only |
```

## Tables

### T1601 column-name

A column without a name, with the name or key of another column, or with a wrong header. If two names give the same key, add a key of your own: `Max size {count #max-size-2}`.

Severity: error. Repair: meaning change.

Good:

```text
| Qty {count} | Price {money} |
```

Bad:

```text
| Price {count} | Price {money} |
```

### T1602 total-mismatch

A total or subtotal is not the sum. The message shows both numbers. Check the rows as well as the total.

Severity: error. Repair: meaning change.

Good:

```text
| A | IDR 100 |
| B | IDR 200 |
| [Total]{total} | IDR 300 |
```

Bad:

```text
| A | IDR 100 |
| B | IDR 200 |
| [Total]{total} | IDR 400 |
```

### T1603 untagged-total

A row is called "Total" or similar (SPEC 8.3), but has no tag. The profile chooses the severity.

Severity: error or warning. Repair: meaning change.

Good:

```text
| [Total]{total} | IDR 300 |
```

Bad:

```text
| Total | IDR 300 |
```

### T1604 mixed-units

A summed column has two currencies or two units.

Severity: error. Repair: meaning change.

Good:

```text
| A | IDR 100 |
| B | IDR 200 |
```

Bad:

```text
| A | IDR 100 |
| B | USD 200 |
```

### T1605 total-row-cell

In a total row, a summed cell is blank, or another cell is not blank, or a sum has a value and there is nothing to add.

Severity: error. Repair: meaning change.

Good:

```text
| [Total]{total} | | IDR 300 |
```

Bad:

```text
| [Total]{total} | 3 items | IDR 300 |
```

### T1606 total-placement

A total tag is at a wrong place, or has nothing to add.

Severity: error. Repair: meaning change.

Good:

```text
| A | IDR 100 |
| [Total]{total} | IDR 100 |
```

Bad:

```text
| [Total]{total} | IDR 100 |
| A | IDR 100 |
```

### T1607 blank-cell

A cell must have a value. Mark the column `optional` if a blank is right.

Severity: error. Repair: meaning change.

Good:

```text
| Due {date optional} |
|---|
|  |
```

Bad:

```text
| Due {date} |
|---|
|  |
```

## Names and references

### T1701 name-repeated

Two things have the same name: `id`, `term` or explicit heading id.

Severity: error. Repair: meaning change.

Good:

```text
| UAT-01 |
| UAT-02 |
```

Bad:

```text
| UAT-01 |
| UAT-01 |
```

### T1702 unknown-reference

A `ref` or a `#` link points at nothing, or at two headings with the same text.

Severity: error. Repair: meaning change.

Good:

```text
See [Scope](#scope).

## Scope
```

Bad:

```text
See [Scope](#scop).

## Scope
```

### T1703 unused-term

A term is defined but no `ref` uses it.

Severity: warning. Repair: meaning change.

Good:

```text
[Services]{term} are listed below. [Services]{ref} start in May.
```

Bad:

```text
[Services]{term} are listed below. Services start in May.
```

### T1704 attachment-missing

A file is named but not attached.

Severity: error. Repair: meaning change.

Good: `[login.png]{evidence}`, and `login.png` is attached

Bad: `[login.png]{evidence}`, and only `Login.png` is attached

## Data

### T1801 data-key-repeated

A key path has two values, or a map is opened twice.

Severity: error. Repair: meaning change.

Good:

```text
| port | port | 80 |
| host | text | a |
```

Bad:

```text
| port | port | 80 |
| port | port | 81 |
```

### T1802 data-conflict

A key path goes through something that is not an open map.

Severity: error. Repair: meaning change.

Good:

```text
| db.host | text | a |
| db.port | port | 5432 |
```

Bad:

```text
| db | text | a |
| db.port | port | 5432 |
```

### T1803 data-content

A data section holds the wrong kind of block, or nothing.

Severity: error. Repair: meaning change.

Good:

```text
### args {values:text}

- --verbose
```

Bad:

````text
### args {values:text}

```
--verbose
```
````

### T1804 tag-place

A heading tag that is unknown or at a wrong place, or a heading without a tag inside a tagged section.

Severity: error. Repair: meaning change.

Good:

```text
## Settings {data}

### log {map}
```

Bad:

```text
## log {map}
```

### T1805 key-syntax

A key path with a wrong spelling.

Severity: error. Repair: meaning change.

Good:

```text
labels."app.example/name"
```

Bad:

```text
labels.app/name
```

### T1806 embedded-json

A `{json}` block is not valid JSON, or repeats a key.

Severity: error. Repair: meaning change.

Good:

```text
{ "a": 1 }
```

Bad:

```text
{ "a": 1, "a": 2 }
```

### T1807 data-not-as-record

The data does not fit the record that its heading names: an unknown key, a missing one, another type, or a value outside the limits.

Severity: error. Repair: meaning change.

Good:

```text
## App {data:Settings}

| Key  | Type | Value |
|------|------|-------|
| port | port | 80    |
```

Bad: `prot` instead of `port`, when the record `Settings` has only `port`

## Models

### T1901 model-table

The table of a model section is missing, or has wrong columns or keys. An operation needs `{responses}`.

Severity: error. Repair: meaning change.

Good:

```text
| Field | Type | Presence |
```

Bad:

```text
| Field | Type |
```

### T1902 field-number

A field number is used twice, out of range, or reserved. Tegas never picks a number for you.

Severity: error. Repair: meaning change.

Good:

```text
| id | id | 1 | required |
| name | text | 2 | required |
```

Bad:

```text
| id | id | 1 | required |
| name | text | 1 | required |
```

### T1903 bad-limits

Limits with a wrong spelling, a wrong order, or for a wrong type, or a default outside them. Also a pattern that is too large, or too much pattern work in one document (SPEC 16).

Severity: error. Repair: meaning change.

Good:

```text
min 1; max 9
```

Bad:

```text
max 9; min 1
```

### T1904 model-name-repeated

Two records, fields, operations or other parts have the same name, or two answers of one operation have the same status. Also an `{enum}` section with the name of an enum list of the profile.

Severity: error. Repair: meaning change.

Good:

```text
## Order {record}

## Line {record}
```

Bad:

```text
## Order {record}

## Order {enum}
```

### T1905 route-parameters

The names in the path and the `path` parameters are not the same.

Severity: error. Repair: meaning change.

Good: path `/orders/{id}` with parameter `id`

Bad: path `/orders/{id}` with parameter `order`

### T1906 oneof

A `oneof` group with one field, or with a field that is required, a list or a map.

Severity: error. Repair: meaning change.

Good:

```text
| email | email | optional | contact |
| phone | phone | optional | contact |
```

Bad:

```text
| email | email | required | contact |
| phone | phone | optional | contact |
```

### T1907 number-changed

Compared with the older version, something changed that breaks old programs: a field number, a type, a reserved number, or a part of the API that is gone. An old program would fail or read the wrong field.

Severity: error. Repair: meaning change.

Good: field 4 is removed and 4 is in `{reserved}`

Bad: field 4 is removed and nothing else changes

## Profile rules

### T2001 profile-unknown

The program does not have this profile. Its rules were not checked.

Severity: error. Repair: meaning change.

Good:

```text
profile: uat@1.0
```

Bad:

```text
profile: uat@9.9
```

### T2002 profile-invalid

The profile file is wrong, uses a type where it is not allowed, holds a rule kind that the program does not know, or is a changed copy of a released one.

Severity: error. Repair: meaning change.

Good:

```text
"kind": "unique"
```

Bad:

```text
"kind": "looks-nice"
```

### T2003 field-required

The profile needs a front matter key that is not there.

Severity: error. Repair: meaning change.

Good:

```text
client: Client Example
```

Bad: (no `client` line, with `uat@1.0`)

### T2004 section-required

The profile needs a section that is not there. The text may be in any language if the id is given.

Severity: error. Repair: meaning change.

Good:

```text
## Ringkasan {#summary}
```

Bad:

```text
## Ringkasan
```

### T2005 column-required

The profile needs a table or a column that is not there.

Severity: error. Repair: meaning change.

Good:

```text
| Hasil {enum:result #result} |
```

Bad:

```text
| Hasil {enum:result} |
```

### T2006 cell-required

The profile needs a value in this cell, always or because of another cell in the row.

Severity: error. Repair: meaning change.

Good:

```text
| UAT-01 | pass | login.png |
```

Bad:

```text
| UAT-01 | pass |  |
```

### T2007 not-unique

Two rows have the same value in a column where the profile wants different ones.

Severity: error. Repair: meaning change.

Good:

```text
| rina@client.example |
| budi@client.example |
```

Bad:

```text
| rina@client.example |
| rina@client.example |
```

### T2008 too-few

There are fewer rows, values or tagged headings than the profile needs.

Severity: error. Repair: meaning change.

Good: a contract with two parties

Bad: a contract with one party

### T2009 total-required

The profile needs a tagged total row in this table, or a column that it must add up has no `sum` or a blank total.

Severity: error. Repair: meaning change.

Good:

```text
| [Total]{total} | IDR 300 |
```

Bad: (the table ends without it)

### T2010 product-mismatch

A cell is not the product of two others in its row.

Severity: error. Repair: meaning change.

Good:

```text
| 2 | IDR 250 | IDR 500 |
```

Bad:

```text
| 2 | IDR 250 | IDR 600 |
```

### T2011 wrong-type

The profile fixes the type of this column, and it has another one.

Severity: error. Repair: meaning change.

Good:

```text
| Result {enum:result} |
```

Bad:

```text
| Result {text} |
```

### T2012 unknown-field

A front matter key that neither the format nor the profile knows. It is often a typing error.

Severity: error. Repair: meaning change.

Good:

```text
client: Client Example
```

Bad:

```text
cleint: Client Example
```

### T2013 total-not-equal

A total is not the same as the front matter value it must match, or the column cannot be compared: it has no `sum` or its total is blank.

Severity: error. Repair: meaning change.

Good: `value: IDR 300` and a total of `IDR 300`

Bad: `value: IDR 300` and a total of `IDR 200`

### T2014 section-empty

The profile needs this section, and there is a heading with nothing under it. Headings alone do not count (SPEC 14.3).

Severity: error. Repair: meaning change.

Good:

```text
## Summary

All tests ran.
```

Bad:

```text
## Summary

## Results
```
