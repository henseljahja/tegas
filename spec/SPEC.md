# Tegas format 1

Status: draft. Nothing here is frozen until spec version 1.0 is declared.

Tegas is a strict text format for documents. A `.tegas` file reads like Markdown. Every value that matters has a type, and a program can check it.

This spec is the authority. If a program and this spec disagree, the program is wrong. You need no other source to write a Tegas program.

| File | Holds |
|---|---|
| `SPEC.md` | The format, this file |
| [`RULES.md`](RULES.md) | Every rule, with its code and examples |
| [`TREE.md`](TREE.md) | The document tree as JSON |
| `SEAL.md` | Sealed files and signatures. A later file. Nothing here depends on it |
| [`data/`](data) | Dated lists of currencies, countries and languages |
| [`../profiles/`](../profiles) | The profile files |
| [`../conformance/`](../conformance) | Test files for any program |

Contents: [1 Words](#1-words-used-here), [2 Checking order](#2-the-order-of-checking), [3 Bytes](#3-bytes-and-characters), [4 Front matter](#4-front-matter), [5 Blocks](#5-blocks), [6 Inline](#6-inline-content), [7 Values](#7-typed-values), [8 Tables](#8-tables), [9 Names](#9-names-and-references), [10 Standard form](#10-standard-form), [11 Tagged headings](#11-tagged-headings), [12 Data](#12-data), [13 Models](#13-models), [14 Profiles](#14-profiles), [15 Themes](#15-themes), [16 Limits](#16-limits), [17 Not in format 1](#17-what-format-1-cannot-express)

## 1. Words used here

- **Character**: one Unicode scalar value.
- **Letter or digit** (without "ASCII"): a character with the Unicode property Alphabetic, or in general category N.
- **Error**: the file is wrong. **Warning**: the file is usable but should be changed.
- **Safe fix**: a change to spacing or spelling that keeps the meaning. `tegas fmt` makes it. **Meaning change**: any repair could change what the document says, so a person or an AI must choose.
- **Standard form**: the one accepted spelling of a document. Section 10 defines it.
- **Section**: a heading and everything after it, up to the next heading of the same or a higher level.

Codes such as T1502 are rules in `RULES.md`.

Grammar notation: `"x"` is exact text, `a b` is a then b, `a / b` is a or b, `[a]` is optional, `*a` is zero or more, `1*a` is one or more, `3a` is exactly three. These names are used everywhere:

```text
digit  = "0" to "9"
nz     = "1" to "9"
lower  = "a" to "z"
upper  = "A" to "Z"
alnum  = lower / upper / digit
int    = "0" / nz *digit
frac   = "." *digit nz
dec    = int [frac]
hex    = digit / "a" to "f"
slug   = lower *(lower / digit) *("-" 1*(lower / digit))
name   = (lower / upper) *(alnum / "_" / "-")
```

## 2. The order of checking

A program checks in four stages. The stages make the result the same in every program.

1. **Bytes.** T1001, T1009 for file size or line length, and T1105. Any of these stops all work. It is then the only diagnostic, except for warnings T1002 to T1004 already found before it.
2. **Syntax.** All other T10xx, T11xx, T13xx and T14xx.
3. **Values and tables.** T15xx and T16xx, on every block that is not broken. T1504 for keys waits for stage 4.
4. **Whole document.** T12xx, T17xx, T18xx, T19xx and T20xx. This stage runs only if stages 1 and 2 found no error. Warnings do not stop it.

**Broken blocks.** When a T13xx or T14xx error is found in a block, that block is broken. Reading goes on after the block. At most one T13xx or T14xx error is reported for each top-level block: the first one in reading order. T1303 does not break its heading. The end of a broken block is:

- heading, image: its line;
- paragraph: the last text line before a blank line or a line that starts another block;
- table: the last line in the unbroken run of lines that start with `|`;
- code block: its closing fence, or the end of the file. For `~~~`, the next line that starts with `~~~`, or the end of the file;
- a line that is not allowed (T1301): the last line in the unbroken run of such lines;
- list: the line before the next line that has no indentation and is either a text line after a blank line, or the start of a heading, table, code block, image or T1301 line.

T1005 and T1008 are about characters. They are reported once per line, at the first such character, and do not break a block. For the rest of the reading, a tab counts as a space.

**Diagnostics.** Each has a code, a severity, a line, a column and a kind of fix (`safe` or `meaning`). They are sorted by line, then column, then code. A program should add a plain message that says what is wrong, where, and what to do. The words of the message are not part of this spec.

**Positions.** Lines and columns count from 1. Columns count characters, not bytes. They count in the *clean text*: the text after the byte order mark is removed, line endings are LF, and each line is in NFC. Trailing spaces still count. So a CRLF file and its LF copy give the same positions.

## 3. Bytes and characters

1. The file is UTF-8. Bytes that are not valid UTF-8 are an error (T1001), at the first bad byte. The column counts the valid characters before it.
2. There is no byte order mark. One at the start is a warning at 1:1 (T1002).
3. Lines end with LF. CRLF and a lone CR each count as one line ending and are a warning (T1003). It is reported once, at the first such line, one column after its last character.
4. The text is in Unicode normal form NFC, as defined by Unicode 16.0. A line that is not gives a warning (T1004), at the first character where the line and its NFC form differ.
5. No hidden or look-alike characters, also not in code (T1005). They could make text read differently from what it says. The list:

```text
U+0000 to U+0008, U+000B to U+001F, U+007F to U+009F
U+00A0, U+00AD, U+034F, U+061C, U+115F, U+1160, U+1680
U+17B4, U+17B5, U+180B to U+180F
U+2000 to U+200F, U+2028 to U+202F, U+205F to U+206F
U+3000, U+3164, U+FE00 to U+FE0F, U+FEFF, U+FFA0
U+FFF0 to U+FFFB, U+E0000 to U+E0FFF
U+E000 to U+F8FF, U+F0000 to U+10FFFF
U+FDD0 to U+FDEF, and every code point ending in FFFE or FFFF
```

   This also rejects the joiners used in some emoji and in Persian and some Indian scripts. That is a known limit of format 1.
6. A tab is allowed only inside a code block (T1008).
7. No spaces at the end of a line, except inside a code block (T1006). It is reported on each such line, at the first trailing space. A line of only spaces counts.
8. The file ends with exactly one LF (T1007). If it is missing, the position is one column after the last character. If there are extra blank lines, it is column 1 of the first one. An extra blank line is reported only as T1007.

For points 6 and 7, "inside a code block" means after a line that starts with optional spaces and three or more backticks, up to its closing fence.

## 4. Front matter

Every file starts with front matter.

```text
---
format: 1
profile: uat@1.0
title: Payment page UAT
---
```

```text
front = "---" LF 1*(key ":" 1*space value LF) "---" LF
key   = slug
```

- The first line is exactly `---`. If it is not, the file has no front matter (T1101 at 1:1), and reading of blocks starts at line 1.
- The value is the rest of the line without the spaces around it. It is plain text. There are no quotes, escapes, comments or lists. `title: "A"` has the quotes in the title.
- A line that does not fit, an empty value or a blank line is T1102, at column 1 of that line. If the closing `---` is missing, it is T1102 at 1:1 and nothing else is read.
- A key appears once (T1103, at the second one).
- `format`, `profile` and `title` must be there (T1104, at the closing `---`). `format` must be the first key (T1102, at the first key).
- `format` must be `1` (T1105, at the value). A program must refuse a format number it does not know.

These keys belong to the format. A value of the wrong type is T1502.

| Key | Type | Needed |
|---|---|---|
| `format` | `1` | yes |
| `profile` | `slug "@" int "." int` | yes |
| `title` | text | yes |
| `lang` | language | no |
| `theme` | same shape as `profile` | no |

All other keys come from the profile (section 14). A key that neither declares is T2012. The order of the other keys is free and is kept.

## 5. Blocks

After the front matter, the file is a run of blocks. The kind of a line depends on its first characters, never on the line before it. Only code blocks and lists look at more. Take away the indentation, then use the first match:

| Line starts with | Kind |
|---|---|
| nothing (blank) | blank line |
| three or more backticks | code block |
| `~~~` | not allowed, T1306 |
| `#` | heading |
| `>` | not allowed, T1301 |
| a vertical bar | table row |
| the whole line is two or more `-`, one or more `=`, or three or more `*` or `_` | not allowed, T1301 |
| `-`, `*` or `+`, then a space or the end | bullet item |
| 1 to 9 digits, then `.` or `)`, then a space or the end | numbered item |
| `![` | image |
| anything else | text |

To start a text line with one of these, escape it: `\# not a heading`, `2026\. That year`.

A new kind of line ends a paragraph, even without a blank line between them. The missing blank line is a safe fix (T1201).

Outside lists, a line may have 1 to 3 spaces before it. That is a safe fix. Four or more is T1301. T1301 is at the first character of the line that is not a space.

### 5.1 Headings

```text
heading = 2*6"#" 1*space text [space "{" tags "}"]
```

- Levels are 2 to 6. Level 1 is the title, and the title lives in the front matter. A level 1 heading is T1303.
- A heading is at most one level deeper than the heading before it. The first heading is level 2. Otherwise T1303, at column 1. The next heading is compared with the level as written, also after a T1303.
- The text holds plain text, inline code and typed values. Emphasis, links, a missing space after `#`, seven or more `#`, an empty heading, and a closing run of `#` are T1302, at column 1.
- `{tags}` at the end holds an id, a tag or both: `{#payment}`, `{data}`, `{values:text #args}`. Section 11 gives the grammar. A wrong shape is T1302.

Every heading has a **section key**. It is the explicit id if there is one. Otherwise it is made from the plain text: lower-case the ASCII letters, turn each run of other characters than `a` to `z` and `0` to `9` into one `-`, and drop `-` at both ends. `## Test results` has the key `test-results`.

### 5.2 Paragraphs

Text lines in a row are one paragraph. Line breaks inside it are kept as written and mean a space. There is no forced line break.

### 5.3 Images

```text
image = "![" alt "](" path ")"
```

An image stands alone on its line. It is its own block. `path` is an attachment path (type `evidence`, section 7). `alt` is plain text and is not empty. Anything else is T1405, at the `!`.

### 5.4 Lists

Bullet items start with `- `. Numbered items start with `1. `, `2. ` and so on.

- `*` and `+` are read as `-`. That is a safe fix.
- `1)` is T1304.
- A numbered list starts at 1 and goes up by 1 (T1305, at the number). There is no automatic fix, because the text may mention a number.
- After the marker come 1 to 4 spaces, then text. The column where the text starts is the item's **content column**. An item without text is T1304, at the marker.
- The first block of an item is a paragraph. More blocks may follow: paragraphs, code blocks, images and nested lists. Headings and tables inside an item are T1304.
- Lists nest up to 6 levels (T1009, at the marker).

How a line inside a list is placed. Let *i* be the column of its first character that is not a space.

1. **An item line** with *i* equal to the marker column of an open list continues that list. If the kind differs (bullet or number), it starts a new list at the same level. If *i* is 0 to 3 more than the content column of the innermost open item, it starts a nested list there. Otherwise T1304.
2. **A text line right after a text line** continues that paragraph. *i* must be 0 to 3 more than the content column. Otherwise T1304. In particular, a line that is not indented is an error, because readers and programs disagree about where it belongs.
3. **Any other line** belongs to the innermost open item whose content column is at most *i* and at least *i* - 3.
4. **A line without indentation** that is a heading, table row, code block, image or a line that section 5 does not allow, or a text line after a blank line, ends the list.
5. Anything else is T1304.

T1304 is at the first character that is not a space.

Two lists of the same kind cannot follow each other directly. They are one list.

A list is **loose** if one of its own items holds a paragraph, code block or image after its first paragraph. Otherwise it is **tight**. Blank lines in the source do not matter.

### 5.5 Code blocks

````text
```rust
fn main() {}
```
````

- The fence is three or more backticks. The closing fence is a line with only backticks, at least as many as the opening one.
- After the opening fence there may be a language: `1*(lower / digit / "+" / "#" / "." / "-")`. Anything else there is T1306.
- The content is kept exactly. Nothing in it is markup. In a list, the content column's indentation is removed from each line. A line with less is T1304, unless it holds only spaces; then it is empty.
- A missing closing fence is T1306, at the opening fence.

### 5.6 Tables

```text
| Item {text} | Qty {count} |
|-------------|-------------|
| Setup       | 1           |
```

- Lines in a row that start with `|` are one table. Every line also ends with `|`.
- Line 1 is the header. Line 2 is the divider: each cell is one or more `-`, with an optional `:` at each end. The colons mean nothing here and are removed (safe fix), because looks belong to the theme.
- All rows have as many cells as the header. A table may have no other rows.
- To find the cells, read from left to right. A backslash and the character after it are one unit. Every `|` that is not in such a unit is a cell border. This also holds inside inline code.
- Spaces around the content of a cell do not count. A cell with only spaces is blank.
- A wrong shape is T1307, at the first `|` of the wrong line. If the divider is missing, it is the header line.

Section 8 says what tables mean.

### 5.7 Not allowed

Block quotes, horizontal lines, underlined headings, indented code, HTML, footnotes, link definitions and task lists are not in format 1. The reason for horizontal lines: they are looks, and `---` is easy to confuse with front matter.

## 6. Inline content

Paragraphs, headings and some table cells hold inline content.

| Written | Means |
|---|---|
| `*text*` | emphasis |
| `**text**` | strong |
| a backtick, text, a backtick | inline code |
| `[text](address)` | link |
| `[value]{type}` | typed value |

### 6.1 Characters with a meaning

In plain text these characters must be escaped with a backslash. "Next" and "neighbour" mean the characters in the source, also if they belong to a mark or an escape. The start and the end of the text count as neither letter nor digit.

| Character | Must be escaped |
|---|---|
| `\` `` ` `` `*` `[` `]` `{` `}` | always |
| `_` | unless both neighbours are ASCII letters or digits |
| `<` | when the next character is an ASCII letter, `/`, `!` or `?` |
| `&` | when it starts something like an HTML entity: `&`, optional `#`, one or more ASCII letters or digits, `;` |
| `~` | when the next character is `~` |
| `!` | when the next character is `[` |
| the vertical bar | in a table cell |
| the start of a text line or list item | as section 5 says. The backslash goes before the first character, or before the `.` or `)` of a number |
| `#` | in a heading, before the first `#` of a closing run: a space, then only `#` to the end of the heading text |

- A backslash works before any ASCII punctuation character. Before anything else, or at the end of a line, it is T1402, at the backslash.
- An escape that is not needed is a safe fix.
- An unescaped `<` or `&` from the table is T1403, and `!` is T1405. The other characters are T1401. All are at the character.
- Runs of spaces mean one space. That is a safe fix.

### 6.2 Inline code

One backtick, text, one backtick, on one line. The text is not empty, holds no backtick, and does not start or end with a space. Nothing in it is markup, and a backslash is just a backslash. One exception: in a table cell, `\|` means `|`. Two or more backticks in a row, or a missing end, is T1401 at the first backtick.

### 6.3 Emphasis and strong

- The opening mark is followed by a character that is not a space. The closing mark comes after a character that is not a space. A mark with a space on the wrong side is T1401.
- Outside the marks, the neighbour is not a letter or digit. `un*real*` is T1406.
- Strong may hold emphasis and emphasis may hold strong. Neither may hold itself.
- Three or more `*` in a row is T1406.
- A mark that is never closed in its paragraph or cell is T1401, at the opening mark.
- Emphasis may cross a line break in a paragraph.

Reading goes from left to right. A run of one or two `*` closes the innermost open mark if they are equal and the character before is not a space. Otherwise it opens a new one.

### 6.4 Links

```text
link    = "[" text "](" address ")"
address = "#" key / ("https://" / "http://" / "mailto:") 1*uchar
uchar   = any ASCII character from "!" to "~" except ( ) < > [ ] { } \ " | and the backtick
```

- The text holds plain text and inline code, on one line, and is not empty.
- `#key` points at a section key (section 9).
- There is no link title. Write `(` and `)` in an address as `%28` and `%29`.
- A bad address is T1404, at the `[`.
- A bare address in text is only text.

### 6.5 Inline typed values

```text
value = "[" content "]{" type [":" argument] "}"
```

- It is on one line. There are no spaces inside the braces, and no options.
- `[` that is not followed by a full link or typed value is T1401, at the `[`.

`content` is a **value text**. It has two spellings:

1. **Plain**: text with the escapes of section 6.1. Runs of spaces mean one space.
2. **Code**: one inline code span and nothing else. Its content is the value.

The standard form uses plain if the value needs no escape and has no double spaces. Otherwise it uses code. If code cannot hold it (a backtick, or in a table cell a backslash right before `|`), it uses plain with escapes. So you may write either one, and `fmt` picks:

```text
[2026-12-31]{date}
[`*/15 * * * *`]{cron}
```

Marks for bold, links and other values are not allowed in a value text. They are T1401, at the first mark. Code together with other text is T1401, at the backtick.

The same two spellings are used in typed table cells.

## 7. Typed values

Every type has exactly one spelling for each value, unless the table says otherwise. A wrong spelling is T1502, at the first character of the content. A program may suggest a spelling but must not change it by itself.

Numbers are exact decimals. A program must never use floating point for them. A number has at most 100 digits before the point and 100 after it. More is T1502.

No type accepts an empty value.

### 7.1 Plain words and numbers

| Type | Grammar | Valid | Not valid | Normalised meaning |
|---|---|---|---|---|
| `text` | any characters, no space at the ends | `Setup fee` | (empty) | the text |
| `count` | `["-"] int`, not `-0` | `12`, `-3`, `0` | `012`, `12.0`, `1,000`, `+1`, `-0` | the integer |
| `number` | `["-"] dec`, not `-0` | `1.5`, `-0.25`, `7` | `1.50`, `.5`, `1e3`, `1,5` | the decimal |
| `percent` | `number "%"` | `11%`, `2.5%`, `-3%` | `11 %`, `11.0%`, `0,5%` | the decimal before `%` |
| `bool` | `"true" / "false"` | `true` | `yes`, `True`, `1` | true or false |
| `enum:list` | one value of the list | `pass` | `Pass` | the value |

Enum lists come from the document (section 13) or the profile. The document is looked at first. A list value is `1*(alnum / "_" / "-" / ".")`.

### 7.2 Money and measures

**money** = `code " " ["-"] dec`

- `code` is in [`data/currencies.json`](data/currencies.json), an ISO 4217 list with a date. The list belongs to the spec version.
- Decimals are written only when they are not zero, and then with all the digits the currency has. IDR has 2, JPY has 0, KWD has 3. So the `frac` rule of `dec` is different here: with 2 digits, `1500000.50` is right and `1500000.5` is wrong.
- The minus goes right before the digits. There is no plus sign, no minus zero and no grouping, because `1.500` means different amounts in English and Indonesian.

| Valid | Not valid |
|---|---|
| `IDR 1500000`, `IDR 1500000.50`, `IDR -500000`, `USD 0`, `JPY 900` | `IDR 1,500,000`, `IDR 1.500`, `Rp 1500000`, `IDR 1500000.00`, `IDR 1500000.5`, `JPY 9.50`, `-IDR 5`, `idr 5` |

Meaning: the currency code and the exact decimal without zeros at the end. `IDR 1500000.50` means IDR and 1500000.5.

**quantity** = `["-"] dec " " unit`. Units are a closed list, and there is no conversion:

```text
mm cm m km  mm2 cm2 m2 km2 ha  ml l m3  mg g kg t
mA A V W kW MW Wh kWh MWh  Hz kHz MHz GHz  kbps Mbps Gbps  degC
pcs unit set lot page user point person-hour person-day person-month
```

Valid: `12.5 kg`, `40 person-day`. Not valid: `12.5kg`, `12,5 kg`, `3 boxes`. Meaning: the decimal and the unit.

**size** = `int " " unit`, a number of bytes.

- Units: `B`, `kB`, `MB`, `GB`, `TB`, `PB` (steps of 1000) and `KiB`, `MiB`, `GiB`, `TiB`, `PiB` (steps of 1024).
- Use the largest unit in the same family that gives a whole number. `1024 MiB` is wrong, `1 GiB` is right. `1000 MB` is wrong, `1 GB` is right. Zero is `0 B`. `B` is only for sizes that are not a multiple of 1000 or 1024.
- One size can have a spelling in both families, such as `128 kB` and `125 KiB`. This is the one exception to "one spelling", because people choose the family on purpose.

Valid: `512 MiB`, `10 GB`, `17 B`. Not valid: `512MiB`, `0.5 GiB`, `512 mb`, `1024 KiB`. Meaning: the number of bytes.

### 7.3 Dates and times

Dates use the Gregorian calendar, also before 1582. Years are 0001 to 9999.

| Type | Grammar | Valid | Not valid | Meaning |
|---|---|---|---|---|
| `date` | `YYYY-MM-DD`, a real day | `2026-12-31`, `2028-02-29` | `31/12/2026`, `2026-02-29`, `2026-1-5` | the day |
| `time` | `HH:MM`, or `HH:MM:SS` when the seconds are not zero | `09:30`, `23:59:59` | `9:30`, `24:00`, `09:30:00` | the time of day, with no zone |
| `datetime` | `date "T" HH:MM:SS [frac] zone` | `2026-12-31T09:30:00+07:00`, `2026-12-31T02:30:00Z` | `2026-12-31 09:30`, `2026-12-31T09:30:00`, `...+00:00` | that time in that zone |
| `month` | `YYYY-MM` | `2026-12` | `Dec 2026`, `2026-13` | the month |
| `period` | `date "/" date`, first not after last | `2026-01-01/2026-03-31` | `2026-03-31/2026-01-01`, `Q1 2026` | both days and all days between |
| `duration` | see below | `1h30m`, `45s`, `0s` | `90m`, `1.5h`, `1 h` | an exact length of time |
| `span` | see below | `30 days`, `1 month` | `30 day`, `1 months`, `0 days`, `30d` | a length on the calendar |

- In `datetime`, `frac` has 1 to 9 digits and does not end in 0. `zone` is `Z`, or `+HH:MM` or `-HH:MM` up to 14:00. Zero is always `Z`. The zone is part of the value. Seconds go up to 59.
- **duration** = `1*(int unit)` with units in the order `h`, `m`, `s`, `ms`, `us`, `ns`, each at most once. Parts that are zero are left out. `m` and `s` are below 60, `ms`, `us` and `ns` below 1000. `h` has no limit. Zero is `0s`. A day is not a unit, because a day is not always 24 hours.
- **span** = `int " " unit`, from 1. Units: `day`, `working day`, `week`, `month`, `year`, with an `s` when the number is not 1. Which days are working days is for the text to say. `span` is added to the wanted list, because payment terms such as "30 days" are neither a duration nor a period.

### 7.4 People and places

| Type | Grammar | Valid | Not valid |
|---|---|---|---|
| `email` | `local "@" host` | `rina@client.example` | `Rina@Client.example`, `rina@client`, `rina..s@client.example` |
| `phone` | `"+" nz 6*14digit` | `+6281200000000` | `0812-0000-0000`, `+62 812 0000` |
| `country` | in [`data/countries.json`](data/countries.json) | `ID` | `id`, `IDN`, `XX` |
| `currency` | in `data/currencies.json` | `IDR` | `Rp`, `idr` |
| `language` | see below | `id`, `en-GB`, `zh-Hant-TW` | `ID`, `in`, `english` |
| `npwp` | 16 digits | `0012345678901000` | `01.234.567.8-901.000`, 15 digits |

- `local` is 1 to 64 characters: `part *("." part)` with `part = 1*(alnum / "_" / "%" / "+" / "-")`. Upper case is allowed in `local`, because some mail systems tell it apart. It is not allowed in the host.
- `host` in an email is `label 1*("." label)`. `label` is 1 to 63 characters of `lower`, `digit` and `-`, not starting or ending with `-`. The whole host is at most 253 characters.
- `language` is a code in [`data/languages.json`](data/languages.json), then optionally `-` and a script (one upper-case and three lower-case letters), then optionally `-` and a code in `countries.json`.
- `npwp` is the Indonesian tax number in its 16-digit form. An older 15-digit number is written with `0` in front. Tegas checks only the shape, not that the number exists.
- The meaning of each is the text itself.

### 7.5 Technical values

| Type | Valid | Not valid |
|---|---|---|
| `url` | `https://client.example/a?b=1`, `postgres://db.example:5432/app` | `client.example`, `https://Client.example`, `https://user:pw@client.example`, `https://client.example:443` |
| `version` | `1.0`, `2.1.3`, `1.4.0-rc.1` | `v1.0`, `1`, `1.02` |
| `hash` | `sha256:` and 64 of `hex` | `md5:...`, upper-case letters, a short hash |
| `ip` | `10.0.0.1`, `2001:db8::1` | `10.0.0.01`, `2001:DB8::1`, `2001:db8:0:0:0:0:0:1` |
| `cidr` | `10.0.0.0/8`, `2001:db8::/32` | `10.0.0.1/8`, `10.0.0.0`, `10.0.0.0/33` |
| `port` | `5432` | `0`, `65536`, `080` |
| `path` | `/var/log/app.log`, `config/app.toml` | `/var/log/`, `../secret`, `/a//b`, `C:\app` |
| `route` | `/orders/{order-id}` | `orders`, `/orders/`, `/orders/{}` |
| `cron` | `*/15 * * * *`, `0 7 1-5 * 1,3` | `@daily`, `0 7 * *`, `0 7 * * MON` |
| `regex` | `^[A-Z]{3}$` | `(?=a)`, `a++`, `[z-a]` |
| `uuid` | `123e4567-e89b-42d3-a456-426614174000` | upper-case letters, braces |
| `secret-ref` | `env:DB_PASSWORD` | the secret itself |

The meaning of each is the text itself, except `port`, which is an integer. Exact rules:

**url**

```text
url    = scheme "://" uhost [":" port] ["/" *pchar] ["?" *qchar] ["#" *qchar]
scheme = lower *(lower / digit / "+" / "." / "-")
uhost  = label *("." label) / IPv4 / "[" IPv6 "]"
pchar  = alnum / one of - . _ ~ ! $ & ' ( ) * + , ; = : @ / / "%" 2(digit / "A" to "F")
qchar  = pchar / "?"
```

A user name or password is never allowed. The usual port is not written: 80 for `http` and `ws`, 443 for `https` and `wss`. `https://a.example` and `https://a.example/` are both valid and are different values, because some programs treat them differently.

**version** = `int "." int ["." int [pre] [build]]`, with `pre = "-" ident *("." ident)`, `build = "+" 1*(alnum / "-") *("." 1*(alnum / "-"))`. An `ident` is `1*(alnum / "-")`, and has no zero in front if it is only digits.

**hash** = `"sha256:" 64hex / "sha384:" 96hex / "sha512:" 128hex`. MD5 and SHA-1 are left out because they are broken.

**ip**: IPv4 is four `int` from 0 to 255 with dots. IPv6 is written as RFC 5952 says: lower case, no zeros in front, `::` for the longest run of two or more zero groups, the first one if equal. No zone and no IPv4 part.

**cidr** = `ip "/" int`, up to 32 or 128. All bits after the prefix are zero.

**port** = `int` from 1 to 65535.

**path** = `"/"`, or `["/"] seg *("/" seg)`. A `seg` is one or more characters except `/`, and is not `.` or `..`. A Windows path is `text`.

**route** = `"/"`, or `1*("/" rseg)`. An `rseg` is `1*(alnum / "-" / "_" / "." / "~")`, or `"{" name "}"`. Each name appears once. `route` is added because an API path is not a file path.

**cron** = five fields with one space between them: minute 0-59, hour 0-23, day 1-31, month 1-12, weekday 0-6 with 0 for Sunday.

```text
field = "*" ["/" int] / item *("," item)
item  = int ["-" int ["/" int]]
```

A range goes up. A step is at least 1. Numbers have no zeros in front.

**regex** is a small set that every common engine reads the same way:

```text
regex  = branch *("|" branch)
branch = *(atom [repeat])
atom   = "." / "^" / "$" / "(" ["?:"] regex ")" / class / escape / char
repeat = "*" / "+" / "?" / "{" int ["," [int]] "}"
class  = "[" ["^"] 1*(citem ["-" citem]) "]"
escape = "\" (d / w / s / D / W / S / t / n / r / one of \ . + * ? ( ) [ ] { } ^ $ | - /)
char   = any character except \ . + * ? ( ) [ ] { } ^ $ |
citem  = escape / any character except \ [ ] ^ -
```

`-` stands for itself in a class only as `\-`. A range goes up, and neither end is one of `\d \w \s \D \W \S`. `^` and `$` take no repeat. In `{m,n}`, m is not above n, and both are at most 1000. Groups nest up to 16 deep. `\d` is `[0-9]`, `\w` is `[0-9A-Za-z_]`, `\s` is `[ \t\n\r]`. There is no look-ahead, no back reference and no lazy repeat. A regex is not empty.

**uuid** = `8hex "-" 4hex "-" 4hex "-" 4hex "-" 12hex`. Any version.

**secret-ref** says where a secret is. It never holds the secret.

```text
secret-ref = "env:" (upper / "_") *(upper / digit / "_")
           / "file:" path          (starting with "/")
           / "vault:" seg *("/" seg) "#" name
           / "k8s:" label *("." label) "/" 1*(alnum / "-" / "_" / ".")
```

### 7.6 Names and files

| Type | Grammar | Use |
|---|---|---|
| `id` | `(lower / upper) *alnum *(("." / "_" / "-") 1*alnum)`, at most 64 | Gives a name to a row or a thing: `UAT-01` |
| `term` | same as `text` | Defines a word: `[Services]{term}` |
| `ref` | same as `text` | Points at an `id`, a `term` or a heading id |
| `evidence` | `fseg *("/" fseg)`, at most 200 | Names an attached file: `uat-01.png` |

`fseg` is `(alnum / "_") *(alnum / "_" / "-" / ".")` and does not end with `.`. Section 9 says how names work. The meaning of each is the text itself.

### 7.7 Types only for data

These are used only in the Type column of a key table (section 12). Elsewhere they are T1503.

| Type | Grammar | Meaning |
|---|---|---|
| `quoted` | a JSON string on one line | Text that `text` cannot hold: empty, spaces at the ends, line breaks, hidden characters |
| `null` | `null` | JSON null |
| `empty` | `map` or `list` | An empty map or an empty list |

In `quoted`, the only escapes are `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, and `\u` with four `hex` for all other characters that section 3 forbids. Above U+FFFF, write two `\u` escapes, a surrogate pair. Those characters must be escaped, and no others may be. `/` is not escaped. These three types are added because many configuration files need them, and guessing from blank cells would be unsafe.

### 7.8 Where types are used

- `sum`, `list` and `optional` are column options (section 8). In a Type column, only `list` and `map` may follow.
- `total` and `subtotal` look like types but mark a row (section 8). As the type of a column they are T1501.
- `term`, `ref` and `evidence` are not allowed in data and model sections (T1503).
- An unknown type, or an enum list or record that does not exist, is T1501. `enum` without a list, or an argument on a type that takes none, is T1503. Both are at the first character of the type.

## 8. Tables

### 8.1 Header cells

```text
header = name [space "{" spec "}"]
spec   = "#" slug / type [":" argument] *(space option) [space "#" slug]
option = "list" / "sum" / "optional"
```

- The name is plain text with escapes. An empty name is T1601.
- Every column has a **column key**: the `#slug`, or else made from the name as for headings. Two columns with the same name or key are T1601, at the second one. If the key would be empty, the column has none.
- A header with a bad shape, such as a name with bold text, is T1601, at the start of the cell. The column then counts as one without a type. An unknown or repeated option, or `list` with `sum`, is T1503.

A column without a type holds **rich text**: any inline content. Its cells may be blank. A column with a type holds value texts (section 6.5). `{text}` is plain text without looks.

- `list`: the cell holds one or more values with `,` between them. The standard form has one space after each comma. A value with a comma cannot be in such a list. A bad item is T1502, at the start of that item.
- `optional`: the cell may be blank. Without it, a blank cell in a typed column is T1607. A blank cell means "not given". It never means zero.
- `sum`: the column is added up.

The position of a cell is its first character that is not a space. The position of a blank cell is the character after its opening `|`.

### 8.2 Totals

A total is marked by a tag in the first cell, not by a word.

```text
| Item {text}     | Qty {count} | Unit price {money} | Amount {money sum} |
|-----------------|-------------|--------------------|--------------------|
| Setup           | 1           | IDR 1000000        | IDR 1000000        |
| Testing         | 2           | IDR 250000         | IDR 500000         |
| [Jumlah]{total} |             |                    | IDR 1500000        |
```

- `[label]{total}` marks a total row and `[label]{subtotal}` a subtotal row. The label is a value text and may be in any language. The marker is the only content of the first cell, whatever the type of that column. All other rows are **data rows**.
- A **total** is the exact sum of all data rows above it. It skips subtotal rows.
- A **subtotal** is the exact sum of the data rows since the subtotal before it, or since the start.
- `sum` works on `money`, `count`, `number`, `percent` and `quantity`. On another type it is T1503. The first column cannot have `sum` (T1503).
- All values in a summed column have the same currency or unit. The first one that differs from the first value in the column is T1604.
- In a marked row, each summed column has a value, and each other cell is blank (T1605). If all the cells to add are blank, the sum is blank too.
- A sum that does not match is T1602, at the sum. The message shows both numbers. There is never an automatic fix, because a row could be changed to make the sum work.
- T1606, at the marker: a total that is not the last row; a marker with no data rows to add; a marker in a table without `sum`; a marker outside the first cell or outside a table. The sums of that row are then not checked.
- If a value in a column is wrong (T1502, T1604 or T1607), the sums in that column are not checked.

A tax row is an ordinary data row. A usual invoice has data rows, a `{subtotal}`, a tax row, and a `{total}`.

### 8.3 Untagged totals

A row that looks like a total but has no tag is T1603. Otherwise a wrong total could be hidden by deleting its tag. The rule looks at data rows in tables that have a `money`, `count`, `number`, `percent` or `quantity` column. It looks at each cell in `text` and rich text columns. Take the plain text, lower-case the ASCII letters, and drop one `:` at the end. It is T1603, at the cell, if the result is one of:

```text
total, totals, grand total, total amount, total price, total cost, sum,
subtotal, sub total, sub-total, jumlah, jumlah total, total jumlah,
total harga, total biaya, total keseluruhan, subjumlah, sub jumlah, sub-jumlah
```

The profile decides whether it is an error or a warning. If the profile is not known, it is an error.

Sections 8.2 and 8.3 are for ordinary tables. In data and model sections, a marker is T1606, and T1603 is not checked.

## 9. Names and references

**Names** come from three places: explicit heading ids `{#x}`, `id` values and `term` values. This holds for inline values and for ordinary tables, not for data and model sections. All names in a document are different, compared exactly. A second one is T1701, at that name, or at column 1 for a heading.

- A `ref` must equal a name (T1702, at the value). In a table: `Requirement {ref}` with `REQ-12`.
- A link `[text](#key)` must equal a section key (T1702, at the `[`). An explicit id wins over a key made from text. If two headings without explicit ids have the same key, a link to it is T1702. Give one of them an id.
- A `term` that no `ref` uses is a warning (T1703, at the term).
- An `evidence` value and the path of an image must be in the list of attached files (T1704, at the value, or at the `!`). The list is given to the checker by its caller. The format does not say where files are. Two attached files whose names differ only by ASCII case are both treated as missing.

Defined terms in a contract:

```text
[Services]{term} means the work in [Scope](#scope).

The Vendor delivers the [Services]{ref} on time.
```

A program that shows a `ref` shows its text as written. It may add a link. It must not replace the text.

## 10. Standard form

`fmt` turns a document into its standard form. It works on the text alone. It does not need the profile or the attachments. For the same input it always gives the same output, and `fmt(fmt(x)) = fmt(x)`. It never changes a value, a word or the order of anything.

`fmt` refuses a file with an error from T1001 to T1499. It then gives no output. Errors with higher codes do not stop it.

If the clean text without trailing spaces and extra final blank lines differs from the standard form, that is **one** warning for the whole file, T1201. Its position is the first line that differs, at the first character that differs. If one line is the start of the other, it is one column after the shorter one.

The rules:

1. **Bytes**: as in section 3.
2. **Front matter**: `key: value` with one space. One blank line after it, if a block follows.
3. **Between blocks**: exactly one blank line. No blank line at the end.
4. **Heading**: the `#` marks, one space, the text, and if there are tags, one space and `{...}`. In the braces the order is tag, options, id, with one space between them. A heading that holds a key path (section 11) is a value text.
5. **Paragraph**: the lines as they were broken by the author, without indentation.
6. **Bullet**: `- `. **Number**: the number, `. `. Exactly one space.
7. **Inside an item**: every line after the first is indented to the content column. That is the column of the list's own marker plus the length of the item's marker and its space: 2 more for `- `, 3 more for `1. `, 4 more for `10. `. Blank lines and empty code lines have no indentation.
8. **Tight list**: no blank lines between items or blocks. **Loose list**: one blank line between items and between the blocks of an item. Each list, nested or not, is judged on its own.
9. **Code block**: the shortest fence of three or more backticks that is longer than every run of backticks that starts a line of the content (after spaces). The language follows without a space.
10. **Table**: each line is `|`, then for each cell a space, the content, spaces up to the width of the column, a space, and `|`. The width is the largest number of characters in that column's header and cells, and at least 1. In the divider, each cell is as many `-` as the width plus 2, with no spaces.
11. **Header cell**: the name, and if there is a spec, one space and `{type:argument list sum optional #key}` in that order. A header cell with T1601 or T1503 stays as written.
12. **Inline**: no needless escapes and all needed ones (6.1). One space between words. Code, links and emphasis as written.
13. **Value text**: plain or code as section 6.5 says. In a `list` cell, `, ` between items.

In data and model sections, all columns except `note` hold value texts, also when the header has no type. In `{list}` tables, columns without a type are rich text. In `{values}` lists, each item is a value text.

Widths count characters, not how wide they look. Tables with wide characters may look uneven in an editor. The result is still the same everywhere.

## 11. Tagged headings

One small mechanism covers configuration, schemas and APIs: a **tag** on a heading says what the section holds, and a **table** with known columns holds the content. The result still reads as a normal document.

```text
tags   = "#" slug / tag [":" argument] *(space option) [space "#" slug]
```

| Tag | Heading text | Holds | Section |
|---|---|---|---|
| `{data}` | a title | the root of one data tree | 12 |
| `{map}` | key path | a map | 12 |
| `{item}` | key path of a list | one more item, a map, in that list | 12 |
| `{list}` | key path | a list of maps, as a table | 12 |
| `{values:type}` | key path | a list of plain values, as bullets | 12 |
| `{string}`, `{string trim}` | key path | text with line breaks, as a code block | 12 |
| `{json}` | key path | any JSON, as a code block | 12 |
| `{enum}` | name | a list of allowed values | 13 |
| `{record}` | name | a record, also called schema or message | 13 |
| `{reserved}` | free text | numbers and names not to use again | 13 |
| `{api}` | a title | facts about the API | 13 |
| `{operation}` | name | one HTTP operation | 13 |
| `{parameters}`, `{request}`, `{responses}`, `{errors}` | free text | parts of an operation | 13 |
| `{service}` | name | a set of remote calls | 13 |

- `trim` is the only option. Only `values` takes an argument.
- T1804, at column 1: an unknown tag; a wrong argument or option; a tag in the wrong place. The places:
  - `map`, `item`, `list`, `values`, `string` and `json` are inside a `data`, `map` or `item` section, directly under it. Every heading inside a `data` section has one of these tags.
  - `reserved` is directly under `record` or `enum`. The parts of an operation are directly under `operation`, each at most once.
  - `data`, `enum`, `record`, `api`, `operation` and `service` are not inside a section with any tag.
- "Directly under" means that the nearest heading above with a lower level has that tag.
- Column names of the tables below are column keys. A document in another language can write `Kolom {#field}`. Only the key matters. These headers have no type (T1901, or T1803 in data).

The **body** of a section is what comes before its next heading. Paragraphs in the body of a tagged section are notes for people. They are not data.

## 12. Data

A `{data}` section describes one tree of maps, lists and plain values: the same things that JSON can hold. One document can have several, such as several Kubernetes manifests.

### 12.1 Key tables

The body of `data`, `map` and `item` holds at most one table, and no other blocks than paragraphs. The table has the columns `key`, `type` and `value`, and optionally `note`, in this order.

```text
| Key       | Type  | Value               |
|-----------|-------|---------------------|
| host      | text  | db.internal.example |
| pool.size | count | 20                  |
```

- **Key** is a key path from the section's own map.
- **Type** is `type [":" argument] [" list"]`, with any type from section 7 except `term`, `ref` and `evidence`. A `list` holds values with commas, as in 8.1. An unknown type is T1501. Another word after the type, or `list` after `quoted`, `null` or `empty`, is T1503. Both are at the cell.
- **Value** is a value text of that type. It is never blank (T1607). For an empty text use `quoted`.
- **Note** is rich text for people.

### 12.2 Key paths

```text
path   = part *("." part)
part   = bare / quoted
bare   = 1*(alnum / "_" / "-")
```

- `quoted` is a JSON string as in section 7.7. It is used only when the part is not `bare`: `metadata.labels."app.kubernetes.io/name"`.
- Each dot goes one map deeper. Maps on the way are made when they are first needed.
- In a heading, the path is a value text that takes the whole heading. In a list table, the column name is a path.
- A path has at most 32 parts. A bad path is T1805, at the cell, or at column 1 for a heading.

### 12.3 The tags

- `### path {map}` opens the map at `path`. Its table and sub-headings fill it. The map may already exist because a dotted key made it, but one map is opened by a heading only once.
- `### path {item}` adds a new map to the end of the list at `path`, and fills it. The first one makes the list. Use it when items have nested content.
- `### path {list}` makes a list of maps from one table. Each column with a type is a key path. Each row is one map. A blank `optional` cell leaves its key out. Columns without a type are notes. `sum` is not allowed (T1503). The table has at least one typed column and one row.
- `### path {values:type}` makes a list from one bullet list. Each bullet is one value text of that type, with no nested blocks. The type can have an argument: `{values:enum:Level}`. `quoted`, `null` and `empty` are T1804 here. An unknown type is T1501, at the heading.
- `### path {string}` makes a text from one code block. Each line ends with a line feed, also the last one. With `trim`, the last line feed is left out. An empty block is an empty text. The language after the fence is ignored.
- `### path {json}` takes the JSON value in one code block with the language `json`. It is for what the other tags cannot say, such as a list in a list. A repeated key or bad JSON is T1806, at the fence. Numbers keep their exact text. Nesting goes up to 64 levels.

A section must hold something. For an empty map or list, use the type `empty`.

| Code | When | Where |
|---|---|---|
| T1801 | the same path is set twice, or opened twice | the key cell, the header cell, or the heading |
| T1802 | a path goes through something that is not a map, or `item` meets something that is not a list of items | the same |
| T1803 | wrong or missing content: a block that is not allowed, a missing block, wrong columns | the block, or the heading if something is missing |

A map made by `empty` or `json` is closed: nothing can be added to it (T1802).

T1801 and T1802 differ like this: if the full path already has a value, it is T1801; if a part on the way is not a map, or if an `item` heading meets a value that was not made by `item`, it is T1802.

### 12.4 The JSON value

The order of keys is the order in which they first appear in the document.

| Type | JSON |
|---|---|
| `count`, `number`, `port` | number, with exactly the written digits |
| `bool` | true or false |
| `null` | null |
| `empty` | `{}` or `[]` |
| `quoted` | the string it means |
| `list` of a type | an array |
| all others | a string with the value text, such as `"IDR 1500000"`, `"512 MiB"` |

Section 12 stops at JSON. How a target such as TOML or Kubernetes YAML writes it, and what it refuses, is on the page of that target.

### 12.5 No secrets

A file holds a reference to a secret, never the secret (T1504, an error, meaning change).

1. **By key.** Take the last part of a key path. Split it into words at `-`, `_`, `.`, `/` and where a lower-case letter or digit meets an upper-case letter. Lower-case the words. The key is a secret key if the last word ends with `password`, `passwd`, `passphrase`, `secret`, `token`, `apikey`, `credential` or `credentials`, or if the last two words are `api`, `private`, `access`, `secret`, `signing` or `encryption` followed by `key`. A secret key may not have a value of type `text`, or `quoted` that is not empty, nor be a `string`, `list` or `values` of `text`. Use `secret-ref`. In `{json}`, a secret key may not have a string that is not empty. It is at the value, or at the heading, or at the fence for `json`.
2. **By name.** In a `list` table with the keys `name` and `value`, both `text`, a row whose name is a secret key by point 1 may not have a `value`. This is the shape of Kubernetes environment variables.
3. **By content.** Anywhere in a document, a line with `-----BEGIN `, then any words of upper-case letters and digits, then `PRIVATE KEY-----`. It is at the first `-`.

`secretName` and `token_url` are fine, because the last word is another one. This rule finds common mistakes. It does not prove that a file has no secrets.

### 12.6 Worked example: a Kubernetes manifest

<!-- example: data -->
````text
## Web deployment {data}

Two copies, so that one can restart.

| Key                                             | Type  | Value      |
|-------------------------------------------------|-------|------------|
| apiVersion                                      | text  | apps/v1    |
| kind                                            | text  | Deployment |
| metadata.name                                   | text  | web        |
| metadata.labels."app.kubernetes.io/name"        | text  | web        |
| spec.replicas                                   | count | 2          |
| spec.selector.matchLabels.app                   | text  | web        |
| spec.template.metadata.labels.app               | text  | web        |

### spec.template.spec.containers {item}

| Key                     | Type      | Value                      |
|-------------------------|-----------|----------------------------|
| name                    | text      | web                        |
| image                   | text      | registry.example/web:1.4.2 |
| args                    | text list | --port=8080, --verbose     |
| resources.limits.memory | text      | 512Mi                      |

#### ports {list}

| name {text} | containerPort {port} |
|-------------|----------------------|
| http        | 8080                 |

#### env {list}

| name {text} | value {text optional} | valueFrom.secretKeyRef.name {text optional} | valueFrom.secretKeyRef.key {text optional} |
|-------------|-----------------------|---------------------------------------------|--------------------------------------------|
| LOG_LEVEL   | info                  |                                             |                                            |
| DB_PASSWORD |                       | web-db                                      | password                                   |

### spec.template.spec.volumes {item}

| Key      | Type  | Value |
|----------|-------|-------|
| name     | text  | tmp   |
| emptyDir | empty | map   |

## Web settings {data}

| Key           | Type | Value        |
|---------------|------|--------------|
| apiVersion    | text | v1           |
| kind          | text | ConfigMap    |
| metadata.name | text | web-settings |

### data."start.sh" {string}

```sh
#!/bin/sh
exec web --config /etc/web.toml
```
````

The first `{data}` means exactly:

<!-- example: data json 1 -->
```json
{
  "apiVersion": "apps/v1",
  "kind": "Deployment",
  "metadata": {
    "name": "web",
    "labels": { "app.kubernetes.io/name": "web" }
  },
  "spec": {
    "replicas": 2,
    "selector": { "matchLabels": { "app": "web" } },
    "template": {
      "metadata": { "labels": { "app": "web" } },
      "spec": {
        "containers": [
          {
            "name": "web",
            "image": "registry.example/web:1.4.2",
            "args": ["--port=8080", "--verbose"],
            "resources": { "limits": { "memory": "512Mi" } },
            "ports": [{ "name": "http", "containerPort": 8080 }],
            "env": [
              { "name": "LOG_LEVEL", "value": "info" },
              {
                "name": "DB_PASSWORD",
                "valueFrom": { "secretKeyRef": { "name": "web-db", "key": "password" } }
              }
            ]
          }
        ],
        "volumes": [{ "name": "tmp", "emptyDir": {} }]
      }
    }
  }
}
```

The second means exactly:

<!-- example: data json 2 -->
```json
{
  "apiVersion": "v1",
  "kind": "ConfigMap",
  "metadata": { "name": "web-settings" },
  "data": { "start.sh": "#!/bin/sh\nexec web --config /etc/web.toml\n" }
}
```

(In the example, the tables of the first section are wider than the standard form needs. `fmt` makes them narrower.)

### 12.7 What data cannot express

- A root that is not a map.
- A list in a list, or a list that mixes maps and plain values, except inside `{json}`.
- More than four `{item}` headings inside each other, because headings stop at level 6. A `{list}` table or `{json}` can go on from there.
- Comments that survive export, anchors, aliases, merge keys and custom YAML tags.
- NaN, infinity, and the difference between `1`, `1.0` and `1e0`, except inside `{json}`.
- Keys that are not text. In YAML, `1: a` and `true: a` have other keys.
- Text that is not in NFC. Bytes that are not text.
- Templates, variables and conditions.

## 13. Models

Model sections describe the shape of data and of APIs. The body of each holds paragraphs, untagged lists and exactly one table. `operation` and `api` tables have `Key` and `Value`. A missing table, a second table, a missing or unknown column, a missing key, or columns that do not fit together is T1901. It is at the first `|` of the table, or at the heading if there is no table. Blank cells are allowed only where this section says so. Otherwise T1607. A cell with a word or number that does not fit is T1502, at the cell. A type cell follows the same rules as in 12.1.

A record name, enum name, operation name, service name, field name or method name is a `name` (T1502). Within their kind, names are different: records and enums share one set, operations and services share another, and fields, enum values, methods and parameters are compared in their own table (T1904, at the second one). Record names are used as `record:Name` and enum names as `enum:Name`. The order in the document does not matter. A record may refer to itself.

### 13.1 Enums

Columns: `value`, optional `number`, optional `note`.

### 13.2 Records

| Column | Needed | Holds |
|---|---|---|
| `field` | yes | the field name |
| `type` | yes | `type [":" argument] [" list" / " map"]`. Any type from 7.1 to 7.5, `id`, or `record:Name` |
| `number` | no | the field number, for protocol buffers |
| `presence` | yes | `required`, `optional`, `nullable` (there, but may be null) or `optional nullable` |
| `limits` | no | see below. May be blank |
| `default` | no | a value of the type, only for `optional` fields that are not a list or map (T1901). May be blank |
| `oneof` | no | the name of a group. May be blank |
| `wire` | no | the exact protocol buffer type. May be blank |
| `note` | no | rich text. May be blank |

The columns are in this order. A `map` has text keys and values of the type.

**Limits** are `limit *("; " limit)`, in this order, each at most once: `min N`, `max N`, `min-length N`, `max-length N`, `min-items N`, `max-items N`, `pattern R`. `min` and `max` are for `count`, `number` and `percent` and take a `number`. The lengths count characters and are for `text`. The items are for lists. `pattern` is a `regex` for `text` and must match the whole value. It is the last one, so it may hold `;`. A minimum is not above its maximum. Otherwise T1903, at the cell.

**Oneof**: at most one field of a group is present. Each field in it is `optional`, is not a list or map, and the group has at least two fields. Otherwise T1906, at the `oneof` cell.

**Wire** is one of `double`, `float`, `int32`, `int64`, `uint32`, `uint64`, `sint32`, `sint64`, `fixed32`, `fixed64`, `sfixed32`, `sfixed64`, `bool`, `string`, `bytes` (T1502). If a target needs to know a width and `wire` is blank, it must stop and say so. It must not guess.

### 13.3 Field numbers

Numbers are always written by the author. No program gives them out.

- If a table has the column `number`, every row has one. It is a `count`. In a record it is 1 to 536870911, but not 19000 to 19999. In an enum it is -2147483648 to 2147483647, and the first value has 0.
- `### Not used again {reserved}` under the record or enum has the columns `number` and `name`, and optionally `note`. A number is `N` or `N to M`. One of the two may be blank, not both (T1901).
- T1902, at the number: a number twice, out of range, or reserved. For a reserved name it is at the name of the field.
- **Baseline check.** A program can compare a document with an older version of it. For each name and number in the old table, the first of these that fits is T1907: the name has another number now (at the number); the number belongs to another name now (at the number); the number is gone and is not reserved (at the heading of the record or enum). If a whole record or enum with numbers is gone, that is one T1907 at 1:1.

### 13.4 API facts

An `{api}` section, at most one in a document (T1804), has these keys:

| Key | Type | Needed |
|---|---|---|
| `version` | version | yes |
| `server` | url | no |
| `package` | text: `pseg *("." pseg)` with `pseg = lower *(lower / digit / "_")` (T1502) | no |
| `summary` | text | no |

### 13.5 Operations

The table of an `{operation}` has the keys `method` and `path`, and optionally `summary`, `auth` and `deprecated`, in this order. `method` is `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD` or `OPTIONS`. `path` is a `route`. `auth` is text. `deprecated` is a `bool`. Two operations with the same method and path are T1904, at the path.

| Part | Columns, in order | Rules |
|---|---|---|
| `parameters` | `name`, `in`, `type`, `presence`, optional `limits`, optional `note` | `in` is `path`, `query`, `header` or `cookie`. The name is `1*(alnum / "_" / "-")`. The same name may appear once for each `in` |
| `request` | `media-type`, `type`, `presence`, optional `note` | `presence` is `required` or `optional` |
| `responses` | `status`, `media-type`, `type`, optional `note` | `status` is 100 to 599. `media-type` and `type` are both there or both blank |
| `errors` | `status`, `code`, `type`, optional `note` | `status` is 400 to 599. `code` is an `id`, once in the table. `type` may be blank |

- `responses` is needed (T1901, at the heading of the operation).
- The names in the route and the `path` parameters are the same set, and each is `required`. Otherwise T1905: at the parameter name, or at the `path` value if a parameter is missing.
- A media type is `1*mc "/" 1*mc`, where `mc` is `lower`, `digit`, `.`, `+` or `-`.

### 13.6 Services

The table of a `{service}` has the columns `method`, `request`, `response` and optional `note`. `request` and `response` are `record:Name` or `stream record:Name`.

### 13.7 The JSON model

A program gives one JSON object for the whole document. Names and order are as below. Lists are in document order. A member without content is left out. Notes are plain text: marks are dropped, and values and links give their text.

```text
model     { api, enums, records, operations, services }
api       { version, server, package, summary }
enum      { name, values: [ { value, number, note } ], reserved }
record    { name, fields: [ field ], reserved }
field     { name, type, number, presence, limits, default, oneof, wire, note }
type      { name, argument, list: true, map: true }
limits    { min, max, min-length, max-length, min-items, max-items, pattern }
reserved  { numbers: [ [first, last] ], names: [ text ] }
operation { name, method, path, summary, auth, deprecated,
            parameters: [ { name, in, type, presence, limits, note } ],
            request:    [ { media-type, type, presence, note } ],
            responses:  [ { status, media-type, type, note } ],
            errors:     [ { status, code, type, note } ] }
service   { name, methods: [ { name, request, response, note } ] }
           request and response: { record, stream: true }
```

`number`, `status` and the numbers in `reserved` are JSON numbers. `deprecated` is a JSON true or false. Everything else is text, also limits and defaults, so that no digit is lost.

### 13.8 Worked example: records and a service

<!-- example: records -->
```text
## Status {enum}

| Value   | Number | Note            |
|---------|--------|-----------------|
| unknown | 0      | Not set         |
| open    | 1      |                 |
| paid    | 2      | Money received  |

## Order {record}

One order from one buyer.

| Field  | Type             | Number | Presence | Limits                          | Oneof   | Wire  | Note         |
|--------|------------------|--------|----------|---------------------------------|---------|-------|--------------|
| id     | id               | 1      | required |                                 |         |       |              |
| status | enum:Status      | 2      | required |                                 |         |       |              |
| lines  | record:Line list | 3      | required | min-items 1                     |         |       |              |
| email  | email            | 5      | optional |                                 | contact |       | Use *one* of |
| phone  | phone            | 6      | optional |                                 | contact |       | these two    |

### Not used again {reserved}

| Number   | Name     |
|----------|----------|
| 4        | buyer    |
| 10 to 19 |          |

## Line {record}

| Field | Type  | Number | Presence | Limits                               | Oneof | Wire   | Note |
|-------|-------|--------|----------|--------------------------------------|-------|--------|------|
| sku   | text  | 1      | required | `max-length 20; pattern ^[A-Z0-9]+$` |       |        |      |
| qty   | count | 2      | required | min 1; max 999                       |       | uint32 |      |

## OrderService {service}

| Method      | Request      | Response            | Note            |
|-------------|--------------|---------------------|-----------------|
| CreateOrder | record:Order | record:Order        |                 |
| WatchOrders | record:Order | stream record:Order | Ends after 1 h  |
```

This means exactly:

<!-- example: records json -->
```json
{
  "enums": [
    {
      "name": "Status",
      "values": [
        { "value": "unknown", "number": 0, "note": "Not set" },
        { "value": "open", "number": 1 },
        { "value": "paid", "number": 2, "note": "Money received" }
      ]
    }
  ],
  "records": [
    {
      "name": "Order",
      "fields": [
        { "name": "id", "type": { "name": "id" }, "number": 1, "presence": "required" },
        { "name": "status", "type": { "name": "enum", "argument": "Status" }, "number": 2, "presence": "required" },
        { "name": "lines", "type": { "name": "record", "argument": "Line", "list": true }, "number": 3, "presence": "required", "limits": { "min-items": "1" } },
        { "name": "email", "type": { "name": "email" }, "number": 5, "presence": "optional", "oneof": "contact", "note": "Use one of" },
        { "name": "phone", "type": { "name": "phone" }, "number": 6, "presence": "optional", "oneof": "contact", "note": "these two" }
      ],
      "reserved": { "numbers": [[4, 4], [10, 19]], "names": ["buyer"] }
    },
    {
      "name": "Line",
      "fields": [
        { "name": "sku", "type": { "name": "text" }, "number": 1, "presence": "required", "limits": { "max-length": "20", "pattern": "^[A-Z0-9]+$" } },
        { "name": "qty", "type": { "name": "count" }, "number": 2, "presence": "required", "limits": { "min": "1", "max": "999" }, "wire": "uint32" }
      ]
    }
  ],
  "services": [
    {
      "name": "OrderService",
      "methods": [
        { "name": "CreateOrder", "request": { "record": "Order" }, "response": { "record": "Order" } },
        { "name": "WatchOrders", "request": { "record": "Order" }, "response": { "record": "Order", "stream": true }, "note": "Ends after 1 h" }
      ]
    }
  ]
}
```

### 13.9 Worked example: an HTTP operation

<!-- example: api -->
```text
## About this API {api}

| Key     | Value                        |
|---------|------------------------------|
| version | 1.2.0                        |
| server  | https://api.vendor.example   |

## getOrder {operation}

| Key     | Value                 |
|---------|-----------------------|
| method  | GET                   |
| path    | `/orders/{order-id}`  |
| summary | Read one order        |

### Parameters {parameters}

| Name     | In    | Type | Presence | Limits        | Note             |
|----------|-------|------|----------|---------------|------------------|
| order-id | path  | id   | required |               |                  |
| fields   | query | text | optional | max-length 80 | Names with `,`   |

### Responses {responses}

| Status | Media type       | Type         | Note        |
|--------|------------------|--------------|-------------|
| 200    | application/json | record:Order | The order   |
| 304    |                  |              | Not changed |

### Errors {errors}

| Status | Code            | Type           | Note |
|--------|-----------------|----------------|------|
| 404    | order-not-found | record:Problem |      |

## Order {record}

| Field | Type  | Presence |
|-------|-------|----------|
| id    | id    | required |
| total | money | required |

## Problem {record}

| Field   | Type | Presence          |
|---------|------|-------------------|
| code    | id   | required          |
| message | text | optional nullable |
```

This means exactly:

<!-- example: api json -->
```json
{
  "api": { "version": "1.2.0", "server": "https://api.vendor.example" },
  "records": [
    {
      "name": "Order",
      "fields": [
        { "name": "id", "type": { "name": "id" }, "presence": "required" },
        { "name": "total", "type": { "name": "money" }, "presence": "required" }
      ]
    },
    {
      "name": "Problem",
      "fields": [
        { "name": "code", "type": { "name": "id" }, "presence": "required" },
        { "name": "message", "type": { "name": "text" }, "presence": "optional nullable" }
      ]
    }
  ],
  "operations": [
    {
      "name": "getOrder",
      "method": "GET",
      "path": "/orders/{order-id}",
      "summary": "Read one order",
      "parameters": [
        { "name": "order-id", "in": "path", "type": { "name": "id" }, "presence": "required" },
        { "name": "fields", "in": "query", "type": { "name": "text" }, "presence": "optional", "limits": { "max-length": "80" }, "note": "Names with ," }
      ],
      "responses": [
        { "status": 200, "media-type": "application/json", "type": { "name": "record", "argument": "Order" }, "note": "The order" },
        { "status": 304, "note": "Not changed" }
      ],
      "errors": [
        { "status": 404, "code": "order-not-found", "type": { "name": "record", "argument": "Problem" } }
      ]
    }
  ]
}
```

### 13.10 What models cannot express

- Records that inherit, records inside a record's table, unions other than `oneof`, and tuples. Give the inner record its own heading.
- Rules between fields, such as "end is after start". Write them in a note.
- Maps whose keys are not text. Lists of lists.
- Of OpenAPI: callbacks, webhooks, links, examples, several servers, security scheme details, ranges of status codes such as `4XX`, headers of responses, multipart encoding, and `$ref` to other files.
- Of protocol buffers: imports, custom options, extensions, groups, nested messages, map keys other than string, proto2 defaults, and HTTP mapping of services.

An export that would lose something must stop with an error, unless the user allows it.

## 14. Profiles

A profile says what a kind of document must have. It is a data file, never code. Anyone can write one.

### 14.1 The file

A profile is a JSON file (RFC 8259) in UTF-8 without a byte order mark. The name of the file is `name@version.json`, such as `uat@1.0.json`.

Why JSON and not Tegas: a program must read the profile before it can check a document, so a profile in Tegas would need a profile first. A sealed file also carries its profile, and a verifier in any language can read JSON without a Tegas parser.

The JSON is strict: no repeated members, no unknown members, no numbers except integers. Anything else is T2002, at the `profile` value in the front matter. A rule kind that a program does not know is also T2002. A program must never skip it.

```json
{
  "profile-format": 1,
  "rule-set": 1,
  "name": "delivery-note",
  "version": "1.0",
  "title": "Delivery note",
  "untagged-total": "error",
  "fields": { "client": "text", "date": "date" },
  "enums": { "state": ["complete", "partial"] },
  "columns": {
    "goods": { "item": "text", "qty": "count", "state": "enum:state" }
  },
  "rules": [
    { "kind": "required", "field": "client" },
    { "kind": "required", "section": "goods" },
    { "kind": "required", "section": "goods", "column": "item" },
    { "kind": "min-count", "section": "goods", "min": 1 }
  ]
}
```

| Member | Needed | Holds |
|---|---|---|
| `profile-format` | yes | `1` |
| `rule-set` | yes | `1`, the version of the closed set of rule kinds below |
| `name` | yes | a `slug` |
| `version` | yes | `int "." int` |
| `title` | yes | text |
| `untagged-total` | yes | `"error"` or `"warning"`, for T1603 |
| `fields` | no | front matter keys and their types. Not one of the keys in section 4 |
| `enums` | no | enum lists: a `slug` and its values |
| `columns` | no | for a section key, the column keys that have a fixed type |
| `rules` | yes | a list of rules. It may be empty |

A type is `type [":" argument] [" list"]`, with any type from 7.1 to 7.6. An enum must be in the same file.

A program finds the profile by the exact name and version. If it does not have it, that is T2001, at the `profile` value. The other T20xx rules are then not checked, and neither is a type `enum:list` whose list the document does not define.

### 14.2 Declared types

- A front matter value that does not fit the type in `fields` is T1502.
- A column in a named section with a key in `columns` must have exactly that type, argument and `list` (T2011, at the type in the header, or at the header cell if it has no type). `sum` and `optional` do not matter.

"Tables of a section" always means all ordinary tables in it, also under its sub-headings. If several headings share a section key made from their text, a rule applies to each of them.

### 14.3 Rule kinds

This set is closed. A new kind needs a new `rule-set` number.

| Kind | Members | Rule |
|---|---|---|
| `required` | `field` | The front matter has the key. T2003, at the closing `---` |
| `required` | `section` | A heading has this section key. T2004, at the `profile` value |
| `required` | `section`, `column` | The section has at least one table (T2005, at the heading). Each table has the column (T2005, at the table). No cell of it in a data row is blank (T2006, at the cell) |
| `required-when` | `field`, `when: {field, in}` | If the other field has one of the values, this field is there. T2003 |
| `required-when` | `section`, `column`, `when: {column, in}` | In each data row where the other column has one of the values, this cell is not blank. T2006, at the cell. If a row needs the cell but the table does not have the column, T2005, at the table |
| `unique` | `section`, `column` | No two data rows in one section have the same value. T2007, at the second one. Blank cells do not count |
| `min-count` | `section`, `min` | The tables of the section have at least `min` data rows together. T2008, at the heading |
| `min-count` | `type`, `min` | The document has at least `min` values of this type, inline or in ordinary tables. T2008, at the `profile` value |
| `min-count` | `tags`, `min` | At least `min` headings have one of these tags. T2008, at the `profile` value |
| `total-required` | `section` | Each table has a `{total}` row. T2009, at the table |
| `product` | `section`, `factors: [a, b]`, `result` | In each data row where all three cells have a value, a times b is the result, exactly. T2010, at the result |
| `total-equals` | `section`, `column`, `field` | The `{total}` of the column equals the front matter field. T2013, at the total |

- A rule about a section that is not in the document does nothing. Add `required` to demand the section.
- In `in`, values are compared as text with the value text in the cell or field.
- In `product`, one factor is a `count` and the other is `count`, `number`, `money` or `quantity`. The result has the type of the other factor, and the same currency or unit. If a table has other types, T2010 is at the table. A table without one of the three columns is not checked. Because one factor is a whole number, the product is always exact, and there is no rounding.
- `total-equals` was added because a contract whose payments do not add up to its value is a common and costly mistake. If the field or the total is missing, it does nothing.

### 14.4 Released and custom

A released profile never changes. A fix gets a new version. A program knows the SHA-256 of the bytes of each released profile. A file with a released name but another hash is T2002. A profile that the program does not know as released is shown as "custom". The hashes are in [`../profiles/SHA256SUMS`](../profiles/SHA256SUMS). While this spec is a draft, they may still change.

## 15. Themes

A theme says how a document looks. It never hides, replaces or relabels content, and it cannot hold code.

A theme is a JSON file with the same strict rules as a profile, named `name@version.json`. Lengths and sizes are text with an exact decimal, such as `"10.5 pt"`, so there is no floating point.

```json
{
  "theme-format": 1,
  "name": "plain",
  "version": "1.0",
  "title": "Plain",
  "page": { "size": "A4", "margin": { "top": "25 mm", "right": "20 mm", "bottom": "25 mm", "left": "20 mm" } },
  "fonts": { "text": "Host Grotesk", "code": "JetBrains Mono" },
  "sizes": { "text": "10.5 pt", "code": "9.5 pt", "table": "9.5 pt", "title": "22 pt", "headings": ["16 pt", "13 pt", "11.5 pt", "10.5 pt", "10.5 pt"] },
  "line-height": "1.45",
  "colors": { "text": "#1f2429", "muted": "#5b6670", "line": "#d5dae0", "fill": "#f3f5f7", "accent": "#2f5d8a", "background": "#ffffff" },
  "locales": {
    "id": {
      "group": ".",
      "decimal": ",",
      "money": "{symbol} {amount}",
      "negative": "-{money}",
      "money-decimals": "when-needed",
      "symbols": { "IDR": "Rp" },
      "date": "{d} {month} {yyyy}",
      "months": ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"],
      "bool": { "true": "Ya", "false": "Tidak" }
    }
  },
  "default-locale": "id"
}
```

- All members are needed, except `symbols`, `bool` and the locales beyond the first. Unknown members are an error.
- `size` is `A4`, `A5`, `Letter` or `Legal`. A length is `dec " mm"` or `dec " pt"`. `line-height` is a `dec`. A colour is `#` and six `hex`. `headings` has five sizes, for levels 2 to 6.
- Fonts are names. A program must have the font. If it does not, it stops. It does not use another one silently.

**Locale.** Take the `lang` of the document. Use the locale with the same tag, else the one with only its language part, else `default-locale`.

**Numbers.** `group` is put between groups of three digits before the decimal mark. It is one character or empty. `decimal` is one character and differs from `group`. This is used for `count`, `number`, `percent`, `money`, `quantity` and `size`. Never for `port`, `id`, `version`, code or data sections.

**Money.** `{symbol}` is the entry in `symbols`, or else the currency code. `{amount}` is the number without its sign. `negative` puts the sign on the whole text. `money` and `negative` each hold every placeholder once. `money-decimals` is `when-needed` (only when not zero) or `always`. Decimals that are not zero are always shown. There is no rounding and no setting that hides them. Two currencies must not have the same symbol. So `IDR 1500000` prints as `Rp 1.500.000` here, and `IDR -500000.50` as `-Rp 500.000,50`.

**Dates.** The placeholders are `{d}`, `{dd}`, `{month}` (from `months`), `{mm}` and `{yyyy}`. The pattern has the day, the month and the year once each. Dates in `period` use it too. `time`, `datetime` and all other types are printed as written.

**Bool.** Without `bool`, the words are `true` and `false`.

In data and model sections every value is printed as written. A theme file may be released in the same way as a profile (14.4).

## 16. Limits

| Limit | Value | Code |
|---|---|---|
| File size | 10485760 bytes | T1009 at 1:1 |
| Line length | 65536 characters, without the line ending | T1009 at character 65537 |
| Nested lists | 6 levels | T1009 at the marker |
| Heading levels | 2 to 6 | T1303 |
| Digits in a number | 100 before and 100 after the point | T1502 |
| Parts in a key path | 32 | T1805 |
| Nested JSON | 64 levels | T1806 |
| Nested regex groups | 16 | T1502 |

A list nested too deep breaks its block like a T13xx error. A program must accept everything within these limits and must never crash on anything outside them.

## 17. What format 1 cannot express

- Merged table cells, multi-line cells, and tables inside lists or cells.
- Formulas, other than `{total}`, `{subtotal}` and the `product` rule.
- Footnotes, comments, block quotes, page breaks, colours, fonts and alignment.
- Right-to-left marks and joiners (section 3).
- A check of amounts written in sentences. `The price is IDR 5` is only text. `[IDR 5]{money}` is checked for its spelling, not compared with anything.
- A check that facts, names or legal terms are right. A clean check must end with: "0 format errors. Facts, names and legal terms were not checked."

"Sealed" and "signed" are never something a document says about itself. `SEAL.md` will define them.
