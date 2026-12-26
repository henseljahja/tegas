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
  the front matter fields are not in the workbook. A document that has any of
  these is an error unless `tables_only` is set.
- Links, bold and italic in a cell become plain text.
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
  rule is not. A total over a value that was written as text is a plain value,
  because a formula would skip that value.

## Import is extraction

The result is a draft with `profile: record@1.0`, a list of guessed column types
with a confidence, and a list of what was dropped. A person must confirm it.
The draft may still have errors against its profile.

- A guess is used from confidence 80. A mark with two readings, such as `1.500`
  without a language, stays text.
- Word totals are not found. Excel totals are found by their formula.
- Files with macros, a DTD, XML entities, unsafe part names, too many or too
  large parts are refused. So is a file that grows too much when it is read:
  over 16 MB of cell or link text or 64 MB of pictures, counting each use, or
  tables of over a million cells.
- A paragraph or list item over 65536 characters is wrapped at spaces, where
  a line break means the same. A code span, a link and a formula stay on one
  line.
- A file is also refused if its draft would be over a limit of the format: a
  word (or code span, link or formula), heading, table row or line of code over
  65536 characters, or over 10 MB of text. The message says where.
- A formula with `\|` in a table cell is written with `\Vert`, because the cell
  cannot hold `\|` in code.
- Text that is bold and italic at once keeps only the bold.

## Comparing an embedded source

The source is exported again and both files are compared by content: text,
headings, lists, tables, pictures, links, bold, italic, struck-out and hidden
text, headers, footers, notes, and for Excel cell values, formulas, number
formats and hidden rows. Text made invisible by hiding it, by a size under 4 pt,
or by the colour of what is behind it counts as hidden. In Word, a field in the
body, a change of text direction and an element that is not known count as
differences. If anything differs, the source is not given back.

**Pictures are not proven.** The source does not hold the picture bytes. A
picture is checked only against a SHA-256 kept inside the file, and anyone who
can edit the file can change both. Look at each picture.

Not compared: other colours, sizes and fonts, the numbering style of lists,
column widths that are not near zero, and the parts of the source that the file
does not show. Ways to hide text that are not listed above are not found, such
as moving it off the page, covering it with a shape, or conditions in a theme
or style that this library does not read. A match is not a signature and does
not prove who wrote the file.
