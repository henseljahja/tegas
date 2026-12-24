# tegas-office

Word (.docx) and Excel (.xlsx) output and import. The library reads no files or
clock: the caller gives the bytes.

```text
export_docx(source, &ExportOptions)  -> bytes
export_xlsx(source, &ExportOptions)  -> bytes
import_docx(bytes, &ImportOptions)   -> Import
import_xlsx(bytes, &ImportOptions)   -> Import
```

Only a document without errors is exported. The source is put inside a file only
with `embed_source`. Anyone who gets such a file can read the whole source.

## What Word cannot express

- Column types, column options, heading ids and tags are not in the file.
- Front matter fields are a table under the title. `format`, `profile`, `lang`
  and `theme` are not shown.
- Fonts are named, not embedded. Without Host Grotesk and JetBrains Mono the
  reader's program picks another font.
- Images must be PNG or JPEG.
- A table that is too wide for the page gets smaller letters, down to 7 pt.
  A very wide one may still wrap a value onto two lines.
- There is no formula. Totals are plain text.

## What Excel cannot express

- **Only tables.** Headings become sheet names. All other text, the images and
  the front matter fields are not in the workbook.
- A number with more than 15 significant digits stops the export. With
  `allow_long_numbers` it is written as text.
- A number with more than 30 decimal places, a date before 1 March 1900, a
  date with a time zone (`datetime`), and `size`, `duration`, `span`, `month`
  and `period` values are written as text.
- Data and model tables are text only, as written.
- Dates are shown as `yyyy-mm-dd`. Numbers use the marks of the computer that
  opens the file, not of the theme. A true or false value shows as TRUE or
  FALSE.
- Only `{total}` and `{subtotal}` rows are formulas (`SUBTOTAL`). The `product`
  rule is not.

## Import is extraction

The result is a draft with `profile: record@1.0`, a list of guessed column types
with a confidence, and a list of what was dropped. A person must confirm it.
The draft may still have errors against its profile.

- A guess is used from confidence 80. A mark with two readings, such as `1.500`
  without a language, stays text.
- Word totals are not found. Excel totals are found by their formula.
- Files with macros, a DTD, XML entities, unsafe part names, too many or too
  large parts are refused.

## Comparing an embedded source

The source is exported again and both files are compared by content: text,
headings, lists, tables, pictures, links, bold, italic, struck-out and hidden
text, headers, footers, notes, and for Excel cell values, formulas, number
formats and hidden rows. If anything differs, the source is not given back.

Not compared: colours, sizes and fonts (except white or tiny text), column
widths, and the parts of the source that the file does not show. A match is not
a signature and does not prove who wrote the file.
