# The document tree

This file defines the document tree as JSON. Every Tegas program can write it. Test files use it. Read [`SPEC.md`](SPEC.md) first.

## General rules

- A member without a value is **left out**. `null` and empty lists are never written, with one exception: `blocks`, `columns` and `rows` are always there.
- All numbers from the document are text, so that no digit is lost. Only positions, levels and the two version members are JSON numbers.
- Text is what the reader sees: escapes are resolved, runs of spaces are one space (but kept in value texts), and it is in NFC.
- The order of members does not matter. The order of lists does.
- A tree can be made for a file with errors. A broken block becomes a `broken` node.

## Positions

`pos` is `[line, column, endLine, endColumn]`. It counts as section 2 of the spec says. The end is the place right after the last character, without a line ending.

| Node | From, to |
|---|---|
| block | its first character that is not a space, to the end of its last line without trailing spaces |
| inline node | its first mark, to right after its last mark |
| list item | its marker, to the end of its last block |
| cell | its content without the spaces around it. A blank cell starts and ends right after its opening bar |
| front matter field | the key, to the end of the value |

Every node has `pos`, except where a test file leaves all of them out.

## Document

```text
{ "tree": 1, "format": 1, "front": [ field ], "blocks": [ block ] }
field: { "key", "raw", "value", "pos" }
```

`tree` is the version of this file. `value` follows the value table below, by the type of the key. It is left out if the type is not known or the text is wrong.

Blocks are a flat list. Headings do not contain what follows them.

## Blocks

Each has `kind` and `pos`.

| `kind` | Members |
|---|---|
| `heading` | `level` (2 to 6), `key` (the section key, left out if empty), `id` (only if written), `tag`, `argument`, `options` (list of text), `content` (inline), `path` (list of parts, only for headings with a key path) |
| `paragraph` | `content` (inline) |
| `image` | `alt`, `path` |
| `list` | `ordered` (true or false), `items`: list of `{ "pos", "blocks" }` |
| `code` | `language`, `text`. Each line of the content ends with a line feed. Left out if there are no lines |
| `table` | `columns`, `rows` |
| `broken` | `text`: the lines as in the clean text, joined by line feeds, without one at the end |

A heading level that is wrong (T1303) is still a heading, and `level` can then be 1.

```text
column: { "name", "key", "type", "argument", "options", "pos" }
row:    { "kind": "data" / "subtotal" / "total", "cells": [ cell ], "pos" }
cell:   { "pos" }                               a blank cell
        { "content": [ inline ], "pos" }        a cell with rich text
        { "raw", "value", "pos" }               a cell with a value text
        { "raw", "items": [ { "raw", "value" } ], "pos" }    a `list` cell
        { "label", "pos" }                      the marker of a total or subtotal
```

`options` is in the order `list`, `sum`, `optional`. In `list` cells, `raw` is the items with `, ` between them. An item can hold a comma, so use `items` to tell them apart. An item with a wrong comma (SPEC 8.1) is one item. In data and model sections, cells of columns without a type have only `raw`, except `note`, which has `content`. The cell in a Value column of a key table also has `value` or `items`, by the type in its row.

## Inline nodes

| `kind` | Members |
|---|---|
| `text` | `text` |
| `softbreak` | none: a line break inside a paragraph |
| `code` | `text` |
| `emphasis`, `strong` | `content` (inline) |
| `link` | `address`, `content` (inline) |
| `value` | `type`, `argument`, `raw`, `value` |

A heading with a key path, and a bullet of a `{values}` list, hold one value text (SPEC 6.5). Their `content` is one `text` node with that text, in either spelling.

Neighbouring `text` nodes are always joined. There is no text node without text. `raw` is the value text after escapes and code marks are resolved. If it does not fit the type, `value` is left out.

The `pos` of a `softbreak` starts right after the last character of the line and ends at the first character of the next line that is not a space.

## Values

| Type | `value` |
|---|---|
| `count`, `number`, `percent`, `port` | the decimal as text, such as `"-2.5"` |
| `bool` | `"true"` or `"false"` |
| `money` | `{ "currency": "IDR", "amount": "1500000.5" }`, no zeros at the end of the amount |
| `quantity` | `{ "number": "12.5", "unit": "kg" }` |
| `size` | `{ "bytes": "536870912" }` |
| `duration` | `{ "nanoseconds": "5400000000000" }` |
| `span` | `{ "number": "30", "unit": "day" }`, unit without the `s` |
| `period` | `{ "from": "2026-01-01", "to": "2026-03-31" }` |
| `quoted` | the text it means |
| `math` | the formula as written, the same as `raw`. The `argument` is `block` for a formula on its own line |
| all others | the same as `raw` |

## Data and models

Two more results come from the same document. They are not part of the tree.

- **Data**: a list with one entry for each `{data}` section, in order: `{ "title", "key", "value" }`. `title` is the heading text, `key` is its section key, `value` is the JSON value of section 12.4.
- **Model**: the object of section 13.7.

They exist only if the document has no error.

## Example

```text
---
format: 1
profile: blank@1.0
title: Small
---

## Cost

Pay [IDR 500]{money} *now*.

| Item | Cost {money sum} |
|------|------------------|
| A \| B | IDR 500        |
| [Total]{total} | IDR 500 |
```

<!-- example: tree -->
```json
{
  "tree": 1,
  "format": 1,
  "front": [
    { "key": "format", "raw": "1", "value": "1", "pos": [2, 1, 2, 10] },
    { "key": "profile", "raw": "blank@1.0", "value": "blank@1.0", "pos": [3, 1, 3, 19] },
    { "key": "title", "raw": "Small", "value": "Small", "pos": [4, 1, 4, 13] }
  ],
  "blocks": [
    { "kind": "heading", "level": 2, "key": "cost", "content": [{ "kind": "text", "text": "Cost", "pos": [7, 4, 7, 8] }], "pos": [7, 1, 7, 8] },
    {
      "kind": "paragraph",
      "content": [
        { "kind": "text", "text": "Pay ", "pos": [9, 1, 9, 5] },
        { "kind": "value", "type": "money", "raw": "IDR 500", "value": { "currency": "IDR", "amount": "500" }, "pos": [9, 5, 9, 21] },
        { "kind": "text", "text": " ", "pos": [9, 21, 9, 22] },
        { "kind": "emphasis", "content": [{ "kind": "text", "text": "now", "pos": [9, 23, 9, 26] }], "pos": [9, 22, 9, 27] },
        { "kind": "text", "text": ".", "pos": [9, 27, 9, 28] }
      ],
      "pos": [9, 1, 9, 28]
    },
    {
      "kind": "table",
      "columns": [
        { "name": "Item", "key": "item", "pos": [11, 3, 11, 7] },
        { "name": "Cost", "key": "cost", "type": "money", "options": ["sum"], "pos": [11, 10, 11, 26] }
      ],
      "rows": [
        {
          "kind": "data",
          "cells": [
            { "content": [{ "kind": "text", "text": "A | B", "pos": [13, 3, 13, 9] }], "pos": [13, 3, 13, 9] },
            { "raw": "IDR 500", "value": { "currency": "IDR", "amount": "500" }, "pos": [13, 12, 13, 19] }
          ],
          "pos": [13, 1, 13, 28]
        },
        {
          "kind": "total",
          "cells": [
            { "label": "Total", "pos": [14, 3, 14, 17] },
            { "raw": "IDR 500", "value": { "currency": "IDR", "amount": "500" }, "pos": [14, 20, 14, 27] }
          ],
          "pos": [14, 1, 14, 29]
        }
      ],
      "pos": [11, 1, 14, 29]
    }
  ]
}
```
