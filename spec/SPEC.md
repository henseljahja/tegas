# Tegas format 1

Status: draft. Nothing here is frozen until spec version 1.0 is declared.

Tegas is a strict text format for documents. A `.tegas` file reads like Markdown. Every value that matters has a type, and a program can check it.

This spec is the authority. If a program and this spec disagree, the program is wrong. You need no other source to write a Tegas program.

| File | Holds |
|---|---|
| `SPEC.md` | The format, this file |
| [`RULES.md`](RULES.md) | Every rule, with its code and examples |
| [`TREE.md`](TREE.md) | The document tree as JSON |
| [`TARGETS.md`](TARGETS.md) | How data and models are written as JSON, YAML, TOML, env, Kubernetes, Compose, OpenAPI and protocol buffers |
| [`REVIEW.md`](REVIEW.md) | What reviewers found, and what was done. Not part of the spec |
| [`SEAL.md`](SEAL.md) | Sealed files and signatures. The format does not depend on it |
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

1. **Bytes.** T1001, T1009 for file size or line length, and T1105. Any of these stops all work. It is then the only diagnostic, except for T1002, and for T1003 and T1004 on an earlier line. Here T1004 is always a warning.
2. **Syntax.** All other T10xx, T11xx, T13xx and T14xx.
3. **Values and tables.** T15xx and T16xx, on every block that is not broken. T1504 for keys waits for stage 4.
4. **Whole document.** T12xx, T17xx, T18xx, T19xx and T20xx. This stage runs only if stages 1 and 2 found no error. Warnings do not stop it.

**Broken blocks.** When a T13xx or T14xx error is found in a block, that block is broken. Reading goes on after the block. At most one T13xx or T14xx error is reported for each top-level block. T1303 does not break its heading.

Which one: first check the shape of the whole block (T13xx, and T1009 for nesting), from top to bottom. Only if the shape is right, read the inline content (T14xx), from left to right and from top to bottom. The first error met is the one reported. A mark that is never closed is met only at the end of its paragraph or cell. So `*a <b>` is T1403, not T1401. T1302 for emphasis or a link in a heading comes after the T14xx errors of that heading.

A broken heading ends the section before it. What follows it, up to the next heading, belongs to no tagged section. The next heading is not checked for T1303 against it.

The end of a broken block is:

- heading, image: its line;
- paragraph: the last text line before a blank line or a line that starts another block;
- table: the last line in the unbroken run of lines that start with `|`;
- code block: the end of its code region (section 3);
- a line that is not allowed (T1301): the last line in the unbroken run of such lines. A code region that starts with four or more spaces is one such line;
- list: the line before the next line that has no indentation and is either a text line after a blank line, or the start of a heading, table, code block, image or T1301 line. Lines inside a code region do not count here.

T1005 and T1008 are about characters. They are reported once per line, at the first such character, and do not break a block. For the rest of the reading, also for T1006, a tab counts as a space.

**Diagnostics.** Each has a code, a severity, a line, a column and a kind of fix (`safe` or `meaning`). They are sorted by line, then column, then code. One T1901 or other error does not hide another, unless this spec says so. A program should add a plain message that says what is wrong, where, and what to do. The words of the message are not part of this spec.

**Positions.** Lines and columns count from 1. Columns count characters, not bytes. They count in the *clean text*: the text after the byte order mark is removed, line endings are LF, and each line is in NFC. Trailing spaces still count. So a CRLF file and its LF copy give the same positions.

## 3. Bytes and characters

1. The file is UTF-8. Bytes that are not valid UTF-8 are an error (T1001), at the first bad byte. The column counts the valid characters before it.
2. There is no byte order mark. One at the start is a warning at 1:1 (T1002).
3. Lines end with LF. CRLF and a lone CR each count as one line ending and are a warning (T1003). It is reported once, at the first such line, one column after its last character.
4. The text is in Unicode normal form NFC, as defined by Unicode 16.0. A line that is not gives a warning (T1004), at the first character where the line and its NFC form differ. On a line of a `{data}` section it is an error and `fmt` refuses the file, because a silent repair could change a file name, a key or a script. The heading line of the section is one of its lines.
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

**Code regions.** Points 6 and 7 need to know what is inside a code block. One pass over the lines after the front matter decides it, for the whole file and before anything else:

- A line outside a region that starts with *k* spaces and then three or more backticks opens a region. *k* may be 0.
- The region is closed by the next line that has at most *k* + 3 spaces, then only backticks, at least as many as the opening line, then nothing but spaces. Without such a line the region goes on to the end of the file.
- A line that starts with spaces and `~~~` opens a region too. The next line that starts with spaces and `~~~` closes it.
- The lines between are the content. A line of backticks with more spaces than that is content.

If the closing `---` of the front matter is missing, the pass starts at line 2. Without front matter it starts at line 1.

**Trailing spaces.** Outside the content of code regions, spaces at the end of a line are removed before the line is used for anything else. So `--- ` in line 1 opens the front matter, `--- ` closes it, and `-- ` in the body is T1301. Each is also T1006.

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
- The value is the rest of the line without the spaces around it. It is plain text. There are no quotes, escapes, comments or lists. A comma is only a comma. `title: "A"` has the quotes in the title.
- A line that does not fit, an empty value or a blank line is T1102, at column 1 of that line. If such a line still starts with a key and `:`, the key counts as there for T1103 and T1104. So `title:` is only T1102, but `title A` is also T1104. If the closing `---` is missing, it is T1102 at 1:1 and nothing else is read.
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

Outside lists, a line may have 1 to 3 spaces before it. That is a safe fix. Four or more is T1301, whatever the line is. T1301 is at the first character of the line that is not a space. An opening fence with four or more spaces outside a list is T1301 and not T1306. Its whole code region is broken with it.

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
- A numbered list starts at 1 and goes up by 1 (T1305, at the number). A zero in front, as in `01.`, is T1305 too. There is no automatic fix, because the text may mention a number.
- After the marker come 1 to 4 spaces, then text. The column where the text starts is the item's **content column**. An item without text is T1304, at the marker.
- The first block of an item is a paragraph. More blocks may follow: paragraphs, code blocks, images and nested lists. Any other block inside an item is T1304: headings, tables, `~~~`, and lines that would be T1301 outside a list.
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

- The fence is three or more backticks. The closing fence is a line with only backticks, at least as many as the opening one, and at most 3 spaces more in front than the opening one has. Section 3 says it exactly. If the closing fence has less indentation than the content column of its item, it still closes the block, and it is T1304.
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
- In the standard form, `~` and `<` are judged by the next character of the *text*, not of the source: every `~` that is followed by another `~` in the text is escaped. So `~~~` in a sentence is written `\~\~~`.
- An unescaped `<` or `&` from the table is T1403, and `!` is T1405. The other characters are T1401. All are at the character.
- Runs of spaces mean one space. That is a safe fix. In a value text (6.5) they are kept.

### 6.2 Inline code

One backtick, text, one backtick, on one line. The text is not empty, holds no backtick, and does not start or end with a space. Nothing in it is markup, and a backslash is just a backslash. One exception: in a table cell, `\|` means `|`. Two or more backticks in a row, or a missing end, is T1401 at the first backtick.

### 6.3 Emphasis and strong

- The opening mark is followed by a character that is not a space. The closing mark comes after a character that is not a space. A mark with a space on the wrong side is T1401.
- Outside the marks, the neighbour is not a letter or digit. `un*real*` is T1406.
- Strong may hold emphasis and emphasis may hold strong. Neither may hold itself.
- Three or more `*` in a row is T1406.
- A mark that is never closed in its paragraph or cell is T1401, at the opening mark.
- Emphasis may cross a line break in a paragraph.

Reading goes from left to right. For each run of `*`, take the first of these that fits:

1. Three or more: T1406.
2. It equals the innermost open mark, and the character before is not a space: it closes that mark. If the next character is a letter or digit, it is T1406.
3. The next character is a space, or there is none: T1401.
4. The character before is a letter or digit: T1406. So `2*3` is T1406.
5. The same mark is already open, at any depth: T1406. So `**a **b** c**` is T1406 at the second `**`.
6. It opens a new mark.

A line break counts as a space here. All are at the first `*` of the run.

### 6.4 Links

```text
link    = "[" text "](" address ")"
address = "#" key / ("https://" / "http://" / "mailto:") 1*uchar
uchar   = any ASCII character from "!" to "~" except ( ) < > [ ] { } \ " | and the backtick
```

- The text holds plain text and inline code, on one line, and is not empty.
- `#key` points at a section key (section 9).
  It never points at an `id` or `term` value, also when one has the same text.
- There is no link title. Write `(` and `)` in an address as `%28` and `%29`.
- A bad address is T1404, at the `[`.
- A bare address in text is only text.

### 6.5 Inline typed values

```text
value    = "[" content "]{" type [":" argument] "}"
type     = slug
argument = 1*(alnum / "_" / "-")
```

- It is on one line. There are no spaces inside the braces, and no options.
- `[` that is not followed by a full link or typed value is T1401, at the `[`. This also holds when only the braces are wrong: `[x]{Date}`, `[x]{date optional}`, `[x]{}`, `[x]{text:}` and `[x]{ date }`. If the shape is right, a type that does not exist is T1501, and an argument that does not belong there is T1503.
- `type` and `argument` have this shape everywhere: in header cells, tags, Type cells and profiles.

`content` is a **value text**. It has two spellings:

1. **Plain**: text with the escapes of section 6.1. Runs of spaces are kept, so that no value changes. Spaces at the ends do not count.
2. **Code**: one inline code span and nothing else. Its content is the value.

The standard form uses plain if the value needs no escape and has no double spaces. Otherwise it uses code. A `math` value is always code (7.9), and stays code. If code cannot hold it (a backtick, or in a table cell a backslash right before `|`), it uses plain with escapes, and double spaces stay. So you may write either one, and `fmt` picks:

```text
[2026-12-31]{date}
[`*/15 * * * *`]{cron}
```

Marks for bold, links and other values are not allowed in a value text. They are T1401, at the first mark, also for `***`. Code together with other text is T1401, at the backtick.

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

Enum lists come from the document (section 13) or the profile. A list of the profile cannot be replaced: an `{enum}` section of the document with the same name is T1904, at its heading, and the list of the profile is the one in use. A list value is `1*(alnum / "_" / "-" / ".")`.

### 7.2 Money and measures

**money** = `code " " ["-"] dec`

- `code` is in [`data/currencies.json`](data/currencies.json), an ISO 4217 list with a date. The list belongs to the spec version.
- Decimals are written only when they are not zero, and then with all the digits the currency has. IDR has 2, JPY has 0, KWD has 3. So the `frac` rule of `dec` is different here: with 2 digits, `1500000.50` is right and `1500000.5` is wrong.
- The minus goes right before the digits. There is no plus sign, no minus zero and no grouping, because `1.500` means different amounts in English and Indonesian.

| Valid | Not valid |
|---|---|
| `IDR 1500000`, `IDR 1500000.50`, `IDR -500000`, `USD 0`, `JPY 900` | `IDR 1,500,000`, `IDR 1.500`, `Rp 1500000`, `IDR 1500000.00`, `IDR 1500000.5`, `JPY 9.50`, `-IDR 5`, `idr 5` |

Meaning: the currency code and the exact decimal without zeros at the end. `IDR 1500000.50` means IDR and 1500000.5.

**quantity** = `number " " unit`, so not `-0 kg`. Units are a closed list, and there is no conversion:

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
- `host` in an email is `label 1*("." label)`. `label` is 1 to 63 characters of `lower`, `digit` and `-`, not starting or ending with `-`. The whole host is at most 253 characters. The last label is not only digits, so an IP address is not a mail host.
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

If the last label of `uhost` is only digits, the whole host must be a valid IPv4 address as in `ip`. So `https://10.0.0.999/` and `https://10.0.0.01/` are wrong. A user name or password is never allowed. The usual port is not written: 80 for `http` and `ws`, 443 for `https` and `wss`. `https://a.example` and `https://a.example/` are both valid and are different values, because some programs treat them differently.

**version** = `int "." int ["." int [pre] [build]]`, with `pre = "-" ident *("." ident)`, `build = "+" 1*(alnum / "-") *("." 1*(alnum / "-"))`. An `ident` is `1*(alnum / "-")`, and has no zero in front if it is only digits.

**hash** = `"sha256:" 64hex / "sha384:" 96hex / "sha512:" 128hex`. MD5 and SHA-1 are left out because they are broken.

**ip**: IPv4 is four `int` from 0 to 255 with dots. IPv6 is written as RFC 5952 says: lower case, no zeros in front, `::` for the longest run of two or more zero groups, the first one if equal. No zone and no IPv4 part.

**cidr** = `ip "/" int`, up to 32 or 128. All bits after the prefix are zero.

**port** = `int` from 1 to 65535.

**path** = `"/"`, or `["/"] seg *("/" seg)`. A `seg` is one or more characters except `/` and `\`, and is not `.` or `..`. A Windows path such as `C:\app` is `text`.

**route** = `"/"`, or `1*("/" rseg)`. An `rseg` is `1*(alnum / "-" / "_" / "." / "~")`, or `"{" name "}"`. Each name appears once. `route` is added because an API path is not a file path.

**cron** = five fields with one space between them: minute 0-59, hour 0-23, day 1-31, month 1-12, weekday 0-6 with 0 for Sunday.

```text
field = "*" ["/" int] / item *("," item)
item  = int ["-" int ["/" int]]
```

A range goes up. A step is at least 1. Numbers have no zeros in front.

**regex** is a small set that the common engines can read:

```text
regex  = branch *("|" branch)
branch = *(atom [repeat])
atom   = "." / "^" / "$" / "(" ["?:"] regex ")" / class / escape / char
repeat = "*" / "+" / "?" / "{" int ["," [int]] "}"
class  = "[" ["^"] 1*(citem ["-" citem]) "]"
escape = "\" (d / w / s / D / W / S / t / n / r / one of \ . + * ? ( ) [ ] { } ^ $ | /)
char   = any character except \ . + * ? ( ) [ ] { } ^ $ |
citem  = escape / "\-" / any character except \ [ ] ^ -
```

`-` stands for itself in a class only as `\-`. Outside a class it is written plain, because `\-` there is an error in some engines. A class may not hold `&&` or `~~`, which some engines read as set operations. A range goes up, and neither end is one of `\d \w \s \D \W \S`. `^` and `$` take no repeat. In `{m,n}`, m is not above n, and both are at most 1000. Groups nest up to 16 deep. `\d` is `[0-9]`, `\w` is `[0-9A-Za-z_]`, `\s` is `[ \t\n\r]`. There is no look-ahead, no back reference and no lazy repeat. A regex is not empty.

Engines still differ in one way: for many, `\d`, `\w` and `\s` match more than the ASCII sets above. An export must write them as plain ASCII classes (see [`TARGETS.md`](TARGETS.md)).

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

In `quoted`, the only escapes are `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, and `\u` with four `hex` for all other characters that section 3 forbids. Above U+FFFF, write two `\u` escapes, a surrogate pair. Those characters must be escaped, and no others may be. `/` is not escaped. These three types are added because many configuration files need them, and guessing from blank cells would be unsafe. Text that is not in NFC cannot be written, also not here.

### 7.8 Where types are used

- `sum`, `list` and `optional` are column options (section 8). In a Type column, only `list` and `map` may follow.
- `total` and `subtotal` look like types but mark a row (section 8). As the type of a column they are T1501.
- `term`, `ref`, `evidence` and `math` are not allowed in data and model sections (T1503). Section 7.9 says where else `math` is not allowed.
- An unknown type, or an enum list or record that does not exist, is T1501. In a Type cell, text that does not have the shape of a type is also T1501. `enum` without a list, or an argument on a type that takes none, is T1503. Both are at the first character of the type.

### 7.9 Maths

A formula is written in a part of LaTeX maths notation. This is not LaTeX: the list below is closed, nothing is defined or expanded, and nothing is computed. `$` is ordinary text.

```text
The energy is [`E = mc^2`]{math}.

[`\int_0^1 x^2 \, dx = \frac{1}{3}`]{math:block}
```

**Where.**

- `{math}` is a formula in a line of text. It may stand in a paragraph, in a cell of rich text, and as the type of a column: `{math}`.
- `{math:block}` is a formula on its own line. It must be the whole text of a paragraph, at the top level or in a list item. `block` is the only argument.
- The value MUST be written as inline code, so that `\` and braces need no Tegas escapes. A plain value is T1502. In a table cell `\|` in the code means `|`.
- T1503: `math` in a heading, in a `list` or `sum` column, in a data or model section, or as the type in a Type cell; an argument other than `block`; a `math:block` that is not a whole paragraph, also in a column. A profile cannot give a front matter field or a column the type `math` (T2002).

**What.** The formula is ASCII, except inside `\text{}`. It is one line, so the rows of an environment are divided by `\\` on that line.

| Part | Accepted |
|---|---|
| Characters | ASCII letters and digits, `+ - * / = < > ( ) [ ] \| , . ; : ! ? '`, spaces (they mean nothing), `{ }` groups, `^` and `_` |
| Literals | `\{ \} \% \# \_ \& \$` |
| Structures | `\frac{}{}`, `\sqrt{}`, `\sqrt[n]{}`, `\binom{}{}` |
| Greek | `\alpha` to `\omega` as in LaTeX without `\omicron`, also `\varepsilon \vartheta \varphi`, and `\Gamma \Delta \Theta \Lambda \Xi \Pi \Sigma \Upsilon \Phi \Psi \Omega` |
| Signs | `\cdot \times \div \pm \mp \le \ge \ne \approx \equiv \sim \propto \to \leftarrow \Rightarrow \Leftrightarrow \mapsto \infty \partial \nabla \forall \exists \in \notin \subset \subseteq \supset \supseteq \cup \cap \emptyset \setminus \land \lor \neg \ldots \cdots \circ \angle \perp \parallel \mid \Vert` |
| Large operators | `\sum \prod \int \oint \bigcup \bigcap` |
| Functions | `\sin \cos \tan \log \ln \exp \lim \max \min \sup \inf \det \gcd \Pr`, and `\operatorname{}` with 1 to 32 letters |
| Delimiters | `\left` and `\right`, each followed by one of `( ) [ ] \{ \} \| \Vert \langle \rangle .` |
| Styles | `\mathbb{} \mathbf{} \mathrm{}` with letters and digits, `\mathcal{}` with letters, and `\text{}` |
| Accents | `\hat \bar \vec \tilde \dot \ddot \overline \underline` |
| Spaces | `\, \; \quad \qquad` |
| Environments | `\begin{…}` and `\end{…}` with `matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix cases aligned` |

Everything else is an error, T1502, also `\def \newcommand \input \include \href \url \write \csname \|`, comments, `~`, `#` and `$`.

- `^` and `_` follow a base, at most one of each. `'` is a prime; up to 4 primes may stand before `^`. Write `{}^{14}C` for a script without a base.
- An argument without braces is one letter, one digit, one sign or one command that stands for a sign. So `x^12` raises only the 1.
- The arguments of `\frac`, `\binom`, `\sqrt`, an accent and a style are not empty.
- In `\text{}` a sign with a meaning in LaTeX is written with a backslash: `\{ \} \% \# \_ \& \$`. No other command, and no `^` or `~`, may stand there.
- `&` divides cells and `\\` divides rows, only in an environment. All rows have the same number of cells, one `\\` may follow the last row, and `cases` has at most 2 cells in a row.
- `aligned` must be the whole formula of a `{math:block}`. Its cells are aligned to the right and to the left in turn.

The limits are in section 16. T1502 is at the character of the formula that is wrong. Where a limit is passed, the message names the limit.

A program shows a formula as maths. It does not compare or compute it. Where a program cannot show maths, such as a spreadsheet, it shows the text of the formula.

## 8. Tables

### 8.1 Header cells

```text
header = name [space "{" spec "}"]
spec   = "#" slug / type [":" argument] *(space option) [space "#" slug]
option = "list" / "sum" / "optional"
```

- The name is plain text with escapes. An empty name is T1601.
- Every column has a **column key**: the `#slug`, or else made from the name as for headings. Two columns with the same name or key are T1601, at the second one. Typed columns of a `{list}` table are not compared here: their names are key paths, and section 12.3 compares those. If the key would be empty, the column has none.
- A header with a bad shape, such as a name with bold text, is T1601, at the start of the cell. The column then counts as one without a type. An unknown or repeated option, or `list` with `sum`, is T1503.

A column without a type holds **rich text**: any inline content. Its cells may be blank. A column with a type holds value texts (section 6.5). `{text}` is plain text without looks.

- `list`: the cell holds one or more values, called items.
  - A comma that is followed by a space or by the end of the cell ends an item. A comma inside inline code or after a backslash never does.
  - Each item is a value text of its own, plain or code. So `` `a{1,3}`, x `` holds the two items `a{1,3}` and `x`.
  - Any other comma is T1502, at the start of its item. `--opts=a,b` is therefore an error, and never silently two items. Write `` `--opts=a,b` `` for one item, and `--opts=a, b` for two.
  - A wrong or empty item is T1502, at the start of that item. An empty item starts at the comma that ends it, or right after the last character of the cell.
  - The standard form has `, ` between items. An item that holds a comma is written as code. If code cannot hold it, it is plain with `\,`. An item with a T1502 for its comma stays plain, and keeps that comma without a backslash.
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
- In a marked row, each summed column has a value, and each other cell is blank (T1605). If all the cells to add are blank, the sum is blank too, and a value there is T1605 and not T1602.
- A sum that does not match is T1602, at the sum. The message shows both numbers. There is never an automatic fix, because a row could be changed to make the sum work.
- T1606, at the marker: a total that is not the last row; a marker with no data rows to add; a marker in a table without `sum`; a marker outside the first cell or outside a table. The sums of that row are then not checked.
- If a value in a column is wrong (T1502, T1604 or T1607), the sums in that column are not checked.

A tax row is an ordinary data row. A usual invoice has data rows, a `{subtotal}`, a tax row, and a `{total}`.

### 8.3 Untagged totals

A row that looks like a total but has no tag is T1603. Otherwise a wrong total could be hidden by deleting its tag.

A cell **holds money** if its plain text is a right `money` value, whatever the type of its column. The rule looks at data rows in tables that have a `money`, `count`, `number`, `percent`, `quantity`, `size` or `duration` column, or a cell that holds money. In each such row it looks at the first cell, whatever its type, and at each other cell in `text` and rich text columns. Take the plain text, lower-case the ASCII letters, turn each run of spaces into one space, drop spaces at both ends, drop one `:` at the end, and then spaces at the end. It is T1603, at the cell, if the result is one of:

```text
total, totals, grand total, total amount, total price, total cost, sum,
subtotal, sub total, sub-total, jumlah, jumlah total, total jumlah,
total harga, total biaya, total keseluruhan, subjumlah, sub jumlah, sub-jumlah
```

In a table with a cell that holds money, the first cell of a row is also T1603 if the result starts with `grand total `, or if its first word, without `:` at the end, is `total`, `totals`, `subtotal` or `jumlah`. Elsewhere `Total users` is an ordinary label.

The profile decides whether it is an error or a warning. If the profile is not known, it is an error.

Sections 8.2 and 8.3 are for ordinary tables. In data and model sections, a marker is T1606, and T1603 is not checked.

## 9. Names and references

**Names** come from three places: explicit heading ids `{#x}`, `id` values and `term` values. This holds for inline values and for ordinary tables, not for data and model sections. All names in a document are different, compared exactly. A second one is T1701, at that name, or at column 1 for a heading.

- A `ref` must equal a name (T1702, at the value). In a table: `Requirement {ref}` with `REQ-12`.
- A link `[text](#key)` must equal a section key (T1702, at the `[`). An explicit id wins over a key made from text. If two headings without explicit ids have the same key, a link to it is T1702. Give one of them an id.
- A `term` that no `ref` uses is a warning (T1703, at the term).
- An `evidence` value and the path of an image must be in the list of attached files (T1704, at the value, or at the `!`). The list is given to the checker by its caller. The format does not say where files are. Two attached files whose names differ only by ASCII case are both treated as missing, also when the document names only one of them. A program that takes the files from a folder or from a larger set therefore gives the checker every file whose name equals a named one without regard to ASCII case.

Defined terms in a contract:

```text
[Services]{term} means the work in [Scope](#scope).

The Vendor delivers the [Services]{ref} on time.
```

A program that shows a `ref` shows its text as written. It may add a link. It must not replace the text.

## 10. Standard form

`fmt` turns a document into its standard form. It works on the text alone. It does not need the profile or the attachments. For the same input it always gives the same output, and `fmt(fmt(x)) = fmt(x)`. It never changes a value, a word or the order of anything. The one repair inside words is NFC, and only outside `{data}` sections.

`fmt` refuses a file with an error from T1001 to T1499. It then gives no output. Errors with higher codes do not stop it.

If the clean text without trailing spaces and extra final blank lines differs from the standard form, that is **one** warning for the whole file, T1201. Its position is the first line that differs, at the first character that differs. If one line is the start of the other, it is one column after the shorter one.

If the standard form itself would be over the limit for file size or line length (section 16), that is T1009 at 1:1 instead of T1201, and `fmt` gives no output. It is found together with T1201. The other checks still run. A program can add up the size before it writes anything.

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
10. **Table**: each line is `|`, then for each cell a space, the content, spaces up to the width of the column, a space, and `|`. The width is the largest number of characters in that column's header and cells, and at least 1. In the divider, each cell is as many `-` as the width plus 2, with no spaces. **Wide tables**: if such a line would be longer than 1000 characters, the table is not lined up. Every column then has the width 1: a cell longer than that is followed by one space, a blank cell is three spaces, and each divider cell is `---`.
11. **Header cell**: the name, and if there is a spec, one space and `{type:argument list sum optional #key}` in that order. A header cell with T1601 or T1503 stays as written.
12. **Inline**: no needless escapes and all needed ones (6.1). One space between words, but not inside value texts. Code, links and emphasis as written.
13. **Value text**: plain or code as section 6.5 says, but a `math` value stays code. In a `list` cell, each item by itself, as 8.1 says.

In the table of a tagged data or model section, all columns except `note` hold value texts, also when the header has no type. In `{list}` tables, columns without a type are rich text. In `{values}` lists, each item is a value text.

Widths count characters, not how wide they look. Tables with wide characters may look uneven in an editor. The result is still the same everywhere.

## 11. Tagged headings

One small mechanism covers configuration, schemas and APIs: a **tag** on a heading says what the section holds, and a **table** with known columns holds the content. The result still reads as a normal document.

```text
tags   = "#" slug / tag [":" argument] *(space option) [space "#" slug]
```

| Tag | Heading text | Holds | Section |
|---|---|---|---|
| `{data}`, `{data:Record}` | a title | the root of one data tree | 12 |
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

- `trim` is the only option. `values` needs an argument, a type. `data` may have one, the name of a record (12.7). No other tag takes one. An argument in a tag may also hold `:`, as in `{values:enum:Level}`.
- T1804, at column 1: an unknown tag; a wrong argument or option; a tag in the wrong place. The places:
  - `map`, `item`, `list`, `values`, `string` and `json` are inside a `data`, `map` or `item` section, directly under it. Every heading inside a `data` section has one of these tags.
  - `reserved` is directly under `record` or `enum`. The parts of an operation are directly under `operation`, each at most once.
  - `data`, `enum`, `record`, `api`, `operation` and `service` are not inside a section with any tag.
  - Every heading inside a section with a tag has a tag itself. So `### Examples` under a `{record}` is T1804. Put it under an untagged heading of its own.
- After a T1804, the body of that heading and the headings below it are not checked by sections 12 and 13. The places of the headings below are.
- A heading is **inside** a section if it is below its heading, at any depth. "Directly under" means that the nearest heading above with a lower level has that tag.
- Column names of the tables below are column keys. A document in another language can write `Kolom {#field}`. Only the key matters. These headers have no type (T1901, or T1803 in data).

The **body** of a section is what comes before its next heading. Paragraphs in the body of a tagged section are notes for people. They are not data.

## 12. Data

A `{data}` section describes one tree of maps, lists and plain values: the same things that JSON can hold. One document can have several, such as several Kubernetes manifests. Which one goes into which file is chosen at export, by the section key ([`TARGETS.md`](TARGETS.md)).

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
- **Value** is a value text of that type, or for a `list` its items as in 8.1. It is never blank (T1607). For an empty text use `quoted`.
- **Note** is rich text for people.

### 12.2 Key paths

```text
path   = part *("." part)
part   = bare / quoted
bare   = 1*(alnum / "_" / "-")
```

- `quoted` is a JSON string as in section 7.7. It is used only when the part is not `bare`: `metadata.labels."app.kubernetes.io/name"`.
- A path always starts at the map of the section it is in. For a heading, that is the map of the nearest tagged heading above it with a lower level. So `#### env {list}` below `### containers {item}` is the `env` of that container, and `### env {list}` is not.
- Each dot goes one map deeper. Maps on the way are made when they are first needed.
- In a heading, the path is a value text that takes the whole heading. In a list table, the column name is a path.
- A path has at most 32 parts. A bad path is T1805, at the cell, or at column 1 for a heading.

### 12.3 The tags

- `### path {map}` opens the map at `path`. Its table and sub-headings fill it. The map may already exist because a dotted key made it, but one map is opened by a heading only once.
- `### path {item}` adds a new map to the end of the list at `path`, and fills it. The first one makes the list. Use it when items have nested content.
- `### path {list}` makes a list of maps from one table. Each column with a type is a key path. Each row is one map. A blank `optional` cell leaves its key out. Columns without a type are notes. `sum` is not allowed (T1503). The table has at least one typed column and one row. Columns are compared by their path: two different paths are never T1601, and the same path twice is T1801.
- `### path {values:type}` makes a list from one bullet list. Each bullet is one value text of that type, with no nested blocks. The type can have an argument: `{values:enum:Level}`. `quoted`, `null` and `empty` are T1804 here. An unknown type is T1501, at the heading.
- `### path {string}` makes a text from one code block. Each line ends with a line feed, also the last one. With `trim`, the last line feed is left out. An empty block is an empty text. The language after the fence is ignored.
- `### path {json}` takes the JSON value in one code block with the language `json`. It is for what the other tags cannot say, such as a list in a list. A repeated key or bad JSON is T1806, at the fence. Numbers keep their exact text. Nesting goes up to 64 levels.

A section must hold something. For `data`, `map` and `item`, a table or at least one sub-heading is enough. For an empty map or list, use the type `empty`.

| Code | When | Where |
|---|---|---|
| T1801 | the same path is set twice, or opened twice | the key cell, the header cell, or the heading |
| T1802 | a path goes through something that is not a map, or `item` meets something that is not a list of items | the same |
| T1803 | wrong or missing content: a block that is not allowed, a missing block, wrong columns | the block, or the heading if something is missing |

A map made by `empty` or `json` is closed: nothing can be added to it (T1802).

T1801 and T1802 differ like this: if the full path already has a value, it is T1801; if a part on the way is not a map, or if an `item` heading meets a value that was not made by `item`, it is T1802.

**After an error:**

- If the path of a heading fails (T1801, T1802 or T1805), what is below it is checked as usual, but in a new map of its own that is not part of the tree. So keys under a second `### b {map}` never clash with those under the first.
- A key with a wrong or blank value, or with a wrong type or content, still counts as set. A path that goes through it gives no further error.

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

This is the form for tests and for other programs. A `secret-ref` appears in it as its own text. How a file for a real program is written, and what is refused, is in [`TARGETS.md`](TARGETS.md). There a secret reference is never written as if it were the value.

### 12.5 No secrets

A file holds a reference to a secret, never the secret (T1504, an error, meaning change).

1. **By key.** Take the last part of a key path. Split it into words at `-`, `_`, `.`, `/`, spaces and where a lower-case letter or digit meets an upper-case letter. Lower-case the words, and drop one `s` at the end of the last one. The key is a **secret key** if the last word then ends with `password`, `passwd`, `passphrase`, `secret`, `token`, `apikey` or `credential`, or if the last two words are `api`, `private`, `access`, `secret`, `signing` or `encryption` followed by `key`.

   A secret key may hold only these: a `secret-ref`, a `bool`, `null`, `empty`, the empty text, a map, or a list of these. Every other value is T1504, whatever its type is. One exception: if the last word is exactly `tokens`, a number is fine, as in `max_tokens`.
2. **By name.** If a map has a text member `name` and a member `value`, and the name is a secret key by point 1, then `value` follows the rule of point 1. This is the shape of Kubernetes environment variables. It holds for every map in the data, however it was written: `{list}`, `{item}`, dotted keys or `{json}`. The name must be made only of ASCII letters, digits, `_`, `-`, `.` and `/`, so a label such as `Reset password` is not meant.
3. **By value.** A text in a data section, of any type except `secret-ref`, may not be
   - `NAME=x`, also with one or two `-` in front, where `NAME` is 1*(alnum / `_` / `-` / `.`) and a secret key, and `x` is not empty and does not start with `$`. For a last word `tokens`, `x` may be digits;
   - a text with `://`, a user name or nothing, `:`, a password and `@`, where the password does not start with `$`. No `/` or space may be in the user name and password, and no `?`, `#`, `:` or `@` in the user name.

   For `{string}` only the second one is checked, on the whole text.
4. **By content.** Anywhere in a document, a line with `-----BEGIN `, then any words of upper-case letters and digits, then `PRIVATE KEY-----`. It is at the first `-`.

The position for points 1 to 3 is the value cell, or for point 3 the list item or bullet; the heading for `string`, and for `values` in point 1; and the fence for `json`. T1504 is reported once at one position. A value that is already T1502 is not looked at again.

A map under a secret key is not itself a fault, and points 1 and 2 look at its members by their own keys. So `db: x` in a map under `secrets` passes the check, because such maps often hold names and paths, as in a Kubernetes volume `secret: {secretName: web}`. Import is stricter and copies no value below a secret key (TARGETS 12).

`secretName` and `token_url` are fine, because the last word is another one. This rule finds common mistakes. It does not prove that a file has no secrets. For example, it does not see `PASSWORD=x` inside a `{string}`, or a secret under a key such as `pin`.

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

### 12.7 Data that follows a record

`## App {data:AppSettings}` says that the tree must fit the record `AppSettings` (section 13.2) of the same document. If there is no such record, it is T1501, at the heading. Everything that does not fit is T1807, once at one position:

| Fault | Where |
|---|---|
| a key that is not a field of the record | the place that sets the key: its key cell, header cell or heading. In JSON, the fence |
| a `required` or `nullable` field that is not there | the place that made the map: its heading, the key cell that first needed it, the first cell of its row in a `{list}`, or the fence |
| a value of another type | the value: its cell, the heading, or the fence |
| a value outside the `limits` of the field | the value |
| a second field of one `oneof` group | the place that sets the second key |

A value fits a field in these cases:

- Its type, argument and `list` are the same as in the record.
- For a field of type `text`, also `quoted`, `{string}` and `secret-ref`. Limits are not checked on a `secret-ref`.
- `null` fits a `nullable` field. `empty` fits a list, a map or a record, by its kind.
- A map fits a `record` field if it fits that record, and a `map` field if each value fits. A list of maps fits a `list` of a record in the same way.
- A value inside `{json}` has no Tegas type. true and false fit `bool`, and a string fits any type other than `count`, `number`, `port` and `bool`, if the text is a right spelling of that type.
- A JSON number fits `count`, `number` and `port` by its exact value, not its spelling: `1.0`, `1.50` and `1e2` are numbers. `count` needs a whole number, `port` a whole number from 1 to 65535. The value is then checked against the limits. The limit on digits (section 16) counts for the value written without an exponent. An exponent below -1000 or above 1000 fits no type, unless the number is zero.

A key with a wrong value (T1502) counts as there and is not checked again. A program can check a JSON, YAML or TOML file against a record in the same way, as if the whole file were in one `{json}`.

This also finds a section at the wrong heading level, because its key is then unknown in that place.

### 12.8 What data cannot express

- A root that is not a map.
- A list in a list, or a list that mixes maps and plain values, except inside `{json}`.
- More than four `{item}` headings inside each other, because headings stop at level 6. A `{list}` table or `{json}` can go on from there.
- Comments that survive export, anchors, aliases, merge keys and custom YAML tags.
- NaN, infinity, and the difference between `1`, `1.0` and `1e0`, except inside `{json}`.
- Keys that are not text. In YAML, `1: a` and `true: a` have other keys.
- Text that is not in NFC. Bytes that are not text.
- Templates, variables and conditions.

## 13. Models

Model sections describe the shape of data and of APIs. The body of each holds paragraphs, untagged lists and exactly one table. `operation` and `api` tables have `Key` and `Value`. A missing table, a second table, another kind of block, a missing or unknown column, a missing key, or cells that do not fit together is T1901. It is at the block or the first `|` of the table, or at the heading if something is missing that is not in a table. If the columns or keys of a table are wrong, its rows are not checked, but everything outside that table is. So an operation without `path` and without responses has two errors. Blank cells are allowed only where this section says so. Otherwise T1607. A cell with a word or number that does not fit is T1502, at the cell. A type cell follows the same rules as in 12.1.

A record name, enum name, operation name, service name, field name or method name is a `name` (T1502). Within their kind, names are different: records and enums share one set, operations and services share another, and fields, enum values, methods and parameters are compared in their own table (T1904, at the second one). Record names are used as `record:Name` and enum names as `enum:Name`. The order in the document does not matter. A record may refer to itself.

### 13.1 Enums

Columns: `value`, optional `number`, optional `note`.

### 13.2 Records

| Column | Needed | Holds |
|---|---|---|
| `field` | yes | the field name |
| `type` | yes | `type [":" argument] [" list" / " map"]`. Any type from 7.1 to 7.5, `id`, or `record:Name`. For names that others give out, such as numbers or keys of another system, use `text` or `uuid`, because `id` starts with a letter |
| `number` | no | the field number, for protocol buffers |
| `presence` | yes | `required`, `optional`, `nullable` (there, but may be null) or `optional nullable` |
| `limits` | no | see below. May be blank |
| `default` | no | a value of the type, only for `optional` fields that are not a list, map or record (T1901, at the table). It must fit the type (T1502) and the limits (T1903). May be blank |
| `oneof` | no | the name of a group. May be blank |
| `wire` | no | the exact protocol buffer type. May be blank |
| `note` | no | rich text. May be blank |

The columns are in this order. A `map` has text keys and values of the type.

**Limits** are `limit *("; " limit)`, in the order of this table, each at most once. Anything else is T1903, at the cell.

| Limit | For | Meaning |
|---|---|---|
| `min V`, `max V` | `count`, `number`, `percent`, `money`, `quantity`, `size`, `duration` | V is a value of the field's type, such as `min IDR 1`. For `percent` it is a `number` without the `%` |
| `currency C` | `money` | one or more currency codes with one space between, such as `currency IDR USD` |
| `min-length N`, `max-length N` | `text` | the number of characters |
| `min-items N`, `max-items N` | any `list` or `map` | the number of items or keys |
| `pattern R` | `text` | a `regex` that must match the whole value. It is last, so it may hold `;` |

- `N` is a `count` that is not negative. A minimum is not above its maximum.
- A pattern is not larger than the size limit of section 16. A larger one is T1903.
- For a `list` or `map`, all limits except `min-items` and `max-items` are for each item, or for each value of the map.
- `min`, `max` and `currency` of one field have the same currency, and `min` and `max` the same unit. A value with another currency or unit is then outside the limits.
- An amount above zero is `min` with the smallest amount, such as `min IDR 0.01`.

**Oneof**: at most one field of a group is present. Each field in it is `optional`, is not a list or map, and the group has at least two fields. Otherwise T1906, at the `oneof` cell.

**Wire** is one of `double`, `float`, `int32`, `int64`, `uint32`, `uint64`, `sint32`, `sint64`, `fixed32`, `fixed64`, `sfixed32`, `sfixed64`, `bool`, `string`, `bytes`. It must fit the type, by the table in [`TARGETS.md`](TARGETS.md). Otherwise T1502, at the cell. `double` and `float` fit only `number`, so money, counts and percentages can never become floating point. If a target needs to know a width and `wire` is blank, it must stop and say so. It must not guess.

### 13.3 Field numbers

Numbers are always written by the author. No program gives them out.

- If a table has the column `number`, every row has one. It is a `count`. In a record it is 1 to 536870911, but not 19000 to 19999. In an enum it is -2147483648 to 2147483647, and the first value has 0.
- `### Not used again {reserved}` under the record or enum has the columns `number` and `name`, and optionally `note`. A number is `N`, `N to M` with M above N, or `N to max`, where `max` is the highest number allowed (T1502). One of the two may be blank, not both (T1901).
- T1902, at the number: a number twice, out of range, or reserved. For a reserved name it is at the name of the field.

**Baseline check.** A program can compare a document with an older version of it. The older one must have no errors, other than T1704: only the models are compared, so its attached files are not needed. Things are matched by kind and name. Each fault below is T1907, once at one position.

| Compared with the old version | Where |
|---|---|
| a record, enum, operation or service is gone | 1:1 |
| **records and enums** | |
| a field or value has another number, or none | at the number, or at the heading if there is none |
| its number belongs to another name now | at the number |
| it is gone, and its number is not reserved. Without numbers: it is gone | at the heading |
| a number that was reserved is used | at the number |
| a name that was reserved is used | at the name |
| a number or name that was reserved is neither used nor reserved | at the heading |
| a field has another type, argument, `list`, `map`, `wire` or `oneof`. A blank `wire` counts as the default of its type | at the field name |
| a field became `required` or `nullable`, or is new and is so, in an old record that a request holds, directly or through other records | at the field name |
| **operations** | |
| another `method` or `path` | at the heading |
| a parameter, a media type of the request, or a response is gone | at the heading |
| one of these has another type | at its first cell |
| a parameter or request became `required`, or a parameter is new and `required` | at its first cell |
| **services** | |
| a method is gone | at the heading |
| a method has another request or response | at the method |

Parameters are matched by `in` and `name`, responses by `status` and `media-type`. Changes to limits, defaults, errors, `auth` and notes are not compared.

### 13.4 API facts

An `{api}` section, at most one in a document (T1804), has these keys:

| Key | Type | Needed |
|---|---|---|
| `version` | version | yes |
| `server` | url | no |
| `package` | text: `pseg *("." pseg)` with `pseg = lower *(lower / digit / "_")` (T1502) | no |
| `summary` | text | no |

### 13.5 Operations

The table of an `{operation}` has the keys `method` and `path`, and optionally `summary`, `auth` and `deprecated`, in this order. `method` is `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD` or `OPTIONS`. `path` is a `route`. `deprecated` is a `bool`. `auth` says how a caller proves who they are, and is one of `none`, `bearer`, `basic`, `api-key header NAME` and `api-key cookie NAME`, where the name is `1*(alnum / "_" / "-")` (T1502). Without `auth` the document does not say it, and the OpenAPI export stops. Rights and roles belong in a paragraph.

Two operations with the same method and path are T1904, at the path. Names in braces do not make a path different: `/orders/{id}` and `/orders/{order-id}` are one path. Two spellings of one path are T1904 too, also with other methods.

| Part | Columns, in order | Rules |
|---|---|---|
| `parameters` | `name`, `in`, `type`, `presence`, optional `limits`, `default` and `note` | `in` is `path`, `query`, `header` or `cookie`. The name is `1*(alnum / "_" / "-")`. The same name may appear once for each `in`. Header names are compared without ASCII case. `presence` is `required` or `optional`. `limits` and `default` are as in 13.2 |
| `request` | `media-type`, `type`, `presence`, optional `note` | `presence` is `required` or `optional`. Each media type once (T1904) |
| `responses` | `status`, `media-type`, `type`, optional `note` | `status` is 100 to 599. `media-type` and `type` are both there or both blank (T1901, at the table). Each status and media type once, and a status without a media type only once and alone (T1904, at the status) |
| `errors` | `status`, `code`, `type`, optional `note` | `status` is 400 to 599. `code` is an `id`, once in the table. `type` may be blank. Several codes may share a status, but not one that is in `responses` (T1904, at the status) |

- `responses` is needed (T1901, at the heading of the operation).
- The names in the route and the `path` parameters are the same set, and each is `required`. Otherwise T1905: at the parameter name, or at the `path` value if a parameter is missing.
- A media type is `1*mc "/" 1*mc`, where `mc` is `lower`, `digit`, `.`, `+` or `-`.

### 13.6 Services

The table of a `{service}` has the columns `method`, `request`, `response` and optional `note`. `request` and `response` are `record:Name`, `stream record:Name`, or `empty` for a message without fields.

### 13.7 The JSON model

A program gives one JSON object for the whole document. Names and order are as below. Lists are in document order. A member without content is left out. Notes are plain text: marks are dropped, and values and links give their text.

```text
model     { api, enums, records, operations, services }
api       { version, server, package, summary }
enum      { name, values: [ { value, number, note } ], reserved }
record    { name, fields: [ field ], reserved }
field     { name, type, number, presence, limits, default, oneof, wire, note }
type      { name, argument, list: true, map: true }
limits    { min, max, currency: [ text ], min-length, max-length, min-items, max-items, pattern }
reserved  { numbers: [ [first, last] ], names: [ text ] }
operation { name, method, path, summary, auth, deprecated,
            parameters: [ { name, in, type, presence, limits, default, note } ],
            request:    [ { media-type, type, presence, note } ],
            responses:  [ { status, media-type, type, note } ],
            errors:     [ { status, code, type, note } ] }
service   { name, methods: [ { name, request, response, note } ] }
           request and response: { record, stream: true } or { empty: true }
```

`number`, `status` and the numbers in `reserved` are JSON numbers. `max` in `reserved` is written as its number. `deprecated` is a JSON true or false. Everything else is text, also limits and defaults, so that no digit is lost.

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
| auth    | bearer                |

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
      "auth": "bearer",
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
- Of OpenAPI: callbacks, webhooks, links, examples, several servers, OAuth and OpenID security, keys in the query, two ways to log in for one operation, a `default` response, ranges of status codes such as `4XX`, the media type of errors, headers of responses, multipart encoding, and `$ref` to other files.
- Of protocol buffers: imports such as `google.protobuf.Timestamp` or `google.type.Money`, custom options, extensions, groups, nested messages, map keys other than string, proto2 defaults, and HTTP mapping of services.

An export that would lose something must stop with an error, unless the user allows it. [`TARGETS.md`](TARGETS.md) says which small losses are expected and written as comments.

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
| `labels` | no | for a language tag, the words shown for front matter keys (14.4) |
| `rules` | yes | a list of rules. It may be empty |

A type in `columns` is `type [":" argument] [" list"]`, with any type from 7.1 to 7.6. A type in `fields` is `type [":" argument]`, with any type from 7.1 to 7.5 or `id`. It has no `list`, because front matter has no lists. An `id` there is checked for its spelling only. It gives no name. An enum must be in the same file.

A program finds the profile by the exact name and version. If it does not have it, that is T2001, at the `profile` value. The other T20xx rules are then not checked, and neither is a type `enum:list` whose list the document does not define.

### 14.2 Declared types

- A front matter value that does not fit the type in `fields` is T1502.
- A profile cannot declare the type `math` for a field or a column (T2002).
- A column in a named section with a key in `columns` must have exactly that type, argument and `list` (T2011, at the type in the header, or at the header cell if it has no type). `sum` and `optional` do not matter.

"Tables of a section" always means all ordinary tables in it, also under its sub-headings. If several headings share a section key made from their text, a rule applies to each of them.

### 14.3 Rule kinds

This set is closed. A new kind needs a new `rule-set` number.

| Kind | Members | Rule |
|---|---|---|
| `required` | `field` | The front matter has the key. T2003, at the closing `---` |
| `required` | `section` | A heading has this section key. T2004, at the `profile` value. Each such heading has content under it. T2014, at the heading |
| `required` | `section`, `column` | The section has at least one table (T2005, at the heading). Each table has the column (T2005, at the table). No cell of it in a data row is blank (T2006, at the cell) |
| `required-when` | `field`, `when: {field, in}` | If the other field has one of the values, this field is there. T2003 |
| `required-when` | `section`, `column`, `when: {column, in}` | In each data row where the other column has one of the values, this cell is not blank. T2006, at the cell. If a row needs the cell but the table does not have the column, T2005, at the table |
| `unique` | `section`, `column` | No two data rows in one section have the same value. T2007, at the second one. Blank cells do not count |
| `min-count` | `section`, `min` | The tables of the section have at least `min` data rows together. T2008, at the heading |
| `min-count` | `type`, `min` | The document has at least `min` values of this type, inline or in ordinary tables. Each item of a `list` cell counts as one. A value with an error counts as none. T2008, at the `profile` value |
| `min-count` | `tags`, `min` | At least `min` headings have one of these tags. T2008, at the `profile` value |
| `total-required` | `section`, and optionally `column` | Each table has a `{total}` row. T2009, at the table. The `column`, and a column that is the `result` of a `product` rule of the same section, is added up (see below), else T2009 |
| `product` | `section`, `factors: [a, b]`, `result` | In each data row where all three cells have a value, a times b is the result, exactly. T2010, at the result |
| `total-equals` | `section`, `column`, `field` | The column is added up (see below), and its `{total}` equals the front matter field. T2013 |

- A rule about a section that is not in the document does nothing. Add `required` to demand the section.
- **Content** of a section is anything from its heading to the next heading of its level or above, other than headings: a paragraph, a list, an image, a table with at least one row, or a code block with a character that is not white space. So headings alone, a table that is only a header, and an empty code block are not content. Content under a sub-heading counts.
- In `sprint@1.0`, the total row of `items` adds up `points`: all points of the table, also of items that are not done or dropped.
- In `in`, values are compared as text with the value text in the cell or field.
- In `product`, one factor is a `count` and the other is `count`, `number`, `money` or `quantity`. The result has the type of the other factor, and the same currency or unit. If a table has other types, T2010 is at the table. A table without one of the three columns is not checked. Because one factor is a whole number, the product is always exact, and there is no rounding.
- **Added up** means: a table that has the column has `sum` on it, else the error is at the type in the header, or at the header cell if it has no type. In each `{total}` row of the table the cell of that column is not blank, else the error is at the cell. A table without the column is not checked. For `total-required`, a table without a `{total}` row has only that one error.
- `total-equals` was added because a contract whose payments do not add up to its value is a common and costly mistake. If the front matter field is missing, it does nothing. A table without a `{total}` row is not compared. Use `total-required` to demand the row.

### 14.4 Labels

A program that shows the front matter to people, as HTML, PDF and Word do, shows a label for each key and never the key itself. The label is the first of:

1. `labels` of the profile for the `lang` of the document, such as `en-GB`,
2. `labels` for its language alone, such as `en`,
3. the key with a space for each `-` and its first letter in upper case: `effective-date` is `Effective date`.

A document without `lang` uses the default locale of the theme (section 15). A label is one line of text, not blank, of at most 80 characters, for a key of `fields` or for `profile`. Another key, a tag that is not a `language` (7.4) or a wrong label is T2002. A label changes only what is shown. The source, data exports and checks always use the key.

### 14.5 Released and custom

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

- All members are needed, except `layout` and its members, `fonts.headings`, `sizes.footer`, `symbols`, `bool` and the locales beyond the first. Unknown members are an error. The file is at most 65536 bytes. `name` is a `slug`, `version` is `int "." int`, and `title` is not empty.
- A document without `theme` in its front matter uses `straventa@1.0`.
- `size` is `A4`, `A5`, `Letter` or `Legal`. A length is `dec " mm"` or `dec " pt"`. `line-height` is a `dec`. A colour is `#` and six `hex`. `headings` has five sizes, for levels 2 to 6.
- `fonts` may also have `headings`, the font of the title and the headings. Without it, that is the text font. `sizes` may also have `footer`, the size of the page foot. Without it, that is 8 pt.
- `layout` is optional, and so is each of its members. Each has one of these values. The first is used when the member is missing:

| Member | Values |
|---|---|
| `title` | `plain`, `band`, `centered`, `side`, `cover` |
| `facts` | `list`, `form`, `columns` |
| `headings` | `plain`, `ruled`, `marker`, `band`, `centered`, `hanging` |
| `tables` | `rows`, `grid`, `open`, `stripes` |
| `edge` | `none`, `top`, `side`, `frame` |
| `footer` | `split`, `ruled`, `centered` |
| `wide` | `shrink`, `turn` |

A layout changes only where things stand and which lines and colours are behind them. It adds no character, and leaves the reading order as it is in the source. An output may show a choice in a simpler way, but never leaves content out.
- Fonts are names. A program must have the font. If it does not, it stops. It does not use another one silently. The built-in fonts are `Host Grotesk`, `JetBrains Mono`, `STIX Two Text`, `Archivo Narrow` and `Atkinson Hyperlegible Next`, in [`../themes/fonts`](../themes/fonts).

**Nothing may be hidden.** A theme that breaks one of these is wrong.

- Each font size is from 6 pt to 72 pt. Each margin is at most 50 mm. `line-height` is from 1 to 3. A millimetre is exactly 360/127 pt.
- The luma of a colour is (299 R + 587 G + 114 B) / 1000, with R, G and B from 0 to 255. The luma of `text`, `muted` and `accent` differs by at least 100 from that of `background` and of `fill`. `line` carries no content and may be any colour.
- Text on the accent colour is in the background colour.
- `edge` needs room. With `top` the top margin is at least 12 mm. With `side` the left margin is at least 15 mm. With `frame` the bottom margin is at least 20 mm and the others at least 14 mm.
- If the title has more than 120 characters, or the labels and values of the front matter together have more than 600, `title` is `plain` and `facts` is `list`. Without front matter to show, `side` is `plain`.
- The signature page has no layout choices. It always has the first value of each.

**Locale.** Take the `lang` of the document. Use the locale with the same tag, else the one with only its language part, else `default-locale`.

An HTML or PDF export of a document without `lang` is tagged with `default-locale`, the language its values are written in.

**Characters.** A character the fonts of a theme do not have is taken from the built-in symbols font, DejaVu Sans Mono, in a PDF. It has common marks such as `✓` and `✗`, and the currency signs of the table below. A character no built-in font has, such as Chinese or Japanese writing, passes the check, but the PDF export stops with an error.

**Numbers.** `group` is put between groups of three digits before the decimal mark. It is empty, or one of `.`, `,`, `'`, a space, U+00A0, U+2009 or U+202F. `decimal` is `.` or `,` and differs from `group`. This is used for `count`, `number`, `percent`, `money`, `quantity` and `size`. Never for `port`, `id`, `version`, code or data sections.

**Money.** `{symbol}` is the entry in `symbols`, or else the currency code. `{amount}` is the number without its sign. `negative` puts the sign on the whole text. `money` holds `{symbol}` and `{amount}` once each, and nothing else but spaces, U+00A0 and U+202F. `negative` is `-{money}`, `({money})`, or `{money}` after a U+2212 minus sign. `money-decimals` is `when-needed` (only when not zero) or `always`. Decimals that are not zero are always shown. There is no rounding and no setting that hides them. A symbol is the currency code itself or one from this list, so no two currencies share a symbol and no amount can look like another currency:

| Code | Symbols | Code | Symbols |
|---|---|---|---|
| IDR | `Rp` | MYR | `RM` |
| USD | `$`, `US$` | AUD | `A$` |
| EUR | `€` | NZD | `NZ$` |
| GBP | `£` | HKD | `HK$` |
| JPY | `¥`, `JP¥` | INR | `₹` |
| CNY | `CN¥` | KRW | `₩` |
| SGD | `S$` | THB | `฿` |
| PHP | `₱` | VND | `₫` |

So `IDR 1500000` prints as `Rp 1.500.000` here, and `IDR -500000.50` as `-Rp 500.000,50`.

**Dates.** The placeholders are `{d}`, `{dd}`, `{month}` (from `months`), `{mm}` and `{yyyy}`. The pattern has the day, the month and the year once each. Between two of them there is at least one of space, `-`, `/`, `.` or `,`, and the pattern holds no other text. `months` has twelve different words without digits. In a locale whose language is `id` or `en`, they are the full month names of that language, as in the example and in `straventa@1.0`. Dates in `period` use the pattern too, with ` – ` (U+2013 between two spaces) between the two dates. `time`, `datetime` and all types that this section does not name are printed as written.

**Bool.** Without `bool`, the words are `true` and `false`. With it, the two words differ and hold no digits. In a locale whose language is `id` they are `Ya` and `Tidak`, or `true` and `false`. For `en` they are `Yes` and `No`, or `true` and `false`.

**Spans.** In a locale whose language is `id`, the units of a `span` are shown as `hari`, `hari kerja`, `minggu`, `bulan` and `tahun`, the same for one and for more: `1 day` is shown as `1 hari`, `45 days` as `45 hari` and `10 working days` as `10 hari kerja`. The number is as written. In every other locale a `span` is shown as written. A theme has no setting for this.

In data and model sections every value is printed as written.

A theme cannot add, remove or rename any label or heading. Labels of front matter keys come from the profile (14.4). A theme file may be released in the same way as a profile (14.5). The released themes are in [`../themes`](../themes), with their hashes in [`../themes/SHA256SUMS`](../themes/SHA256SUMS). A file with a released name but another hash is wrong. A theme that a program does not know as released is shown as "custom".

## 16. Limits

| Limit | Value | Code |
|---|---|---|
| File size, also of the standard form | 10485760 bytes | T1009 at 1:1 |
| Line length | 65536 characters, without the line ending | T1009 at character 65537, or at 1:1 for the standard form |
| Lined-up table lines | 1000 characters | none, see section 10 |
| Nested lists | 6 levels | T1009 at the marker |
| Heading levels | 2 to 6 | T1303 |
| Digits in a number | 100 before and 100 after the point | T1502 |
| Parts in a key path | 32 | T1805 |
| Nested JSON | 64 levels | T1806 |
| Nested regex groups | 16 | T1502 |
| Size of a `pattern` | 20000 | T1903 at the `limits` cell |
| Pattern work in one document | 200000000 | T1903, once |
| Characters in a formula | 4096 | T1502 |
| Nested groups, commands and environments in a formula | 32 | T1502 |
| Rows, and columns, of an environment in a formula | 32 | T1502 |

The **size** of a pattern is the sum of the sizes of its atoms, plus one for each `|`. An atom is one character, `.`, class, escape, `^` or `$` and has the size 1. A group has the size 1 plus the size of what it holds. An atom with a repeat counts several times: `?` once, `*` once, `+` twice, `{m}` m times, `{m,}` m + 1 times and `{m,n}` n times, but never less than once. So `[a-z]{1,63}` has the size 63.

The **pattern work** of one value is the size of the pattern times one more than the number of characters of the value. It is added up once for each different pair of pattern and value, first for the defaults in document order, then for the data in the order of section 12.4. At the value that takes the sum over the limit, a program reports T1903 and checks no pattern on a new pair from there on. Such a value is never reported as outside its limits because of the pattern.

In a formula, a command and the braces of its argument are two nested levels, so `\frac` nests 16 deep and `\begin{matrix}` 32. A formula within these limits can still be too big for a page: binomials 16 deep are taller than any, and the PDF export then stops.

A list nested too deep breaks its block like a T13xx error. A program must accept everything within these limits and must never crash on anything outside them.

**PDF export.** A PDF takes much more memory than a check, so it has lower limits. A program stops with an error, and makes no PDF, when:

- the document has more than 10000 blocks, list items, table cells and line breaks in code, counted together,
- it has more than 500000 characters of text,
- its different pictures have more than 80 million pixels together,
- a table is too wide, or
- a formula is wider than its page, or
- any text would be outside its page.

A wide table gets smaller text, never below 6 pt, and then a landscape page of its own. With `wide` set to `turn`, it is first tried on a landscape page at its full size, and then at 12 pt if its size is larger. A heading right before such a table goes to the same page. A table is never cut: if it still does not fit, it is an error. The signature page has the same limits.

## 17. What format 1 cannot express

- Merged table cells, multi-line cells, and tables inside lists or cells.
- Computed formulas, other than `{total}`, `{subtotal}` and the `product` rule. Maths notation (7.9) is shown, never computed.
- LaTeX beyond the list of section 7.9.
- Footnotes, comments, block quotes, page breaks, colours, fonts and alignment.
- Right-to-left marks and joiners (section 3).
- A check of amounts written in sentences. `The price is IDR 5` is only text. `[IDR 5]{money}` is checked for its spelling, not compared with anything.
- Some untagged totals. Section 8.3 does not find a label with look-alike letters, such as a Cyrillic `о` in `Total`, one in another language or wording such as `Amount due` or `Total-due`, a label that is not in the first cell and has more words, or a total in a table with no amounts.
- A check that facts, names or legal terms are right. A clean check must end with: "0 format errors. Facts, names and legal terms were not checked."

"Sealed" and "signed" are never something a document says about itself. [`SEAL.md`](SEAL.md) defines them.
