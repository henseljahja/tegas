# CSV

One table of a document: `tegas export csv report.tegas --section costs`. Without `--section` the document must have only one table. The rules are in [TARGETS 15](../../spec/TARGETS.md).

Values are written in the standard form of the document (`IDR 5000000`, `2026-12-24`), not as the theme shows them. Not kept: total and subtotal rows, column names (the keys are written), types, marks and links.

A text that starts with `=`, `+`, `-`, `@` and a few like them may run as a formula in a spreadsheet. It stops the export. `--allow formula-cells` writes it as it is; Tegas never changes a value. Numbers, also negative ones, are written. Do not allow this for a file from a person you do not trust.

A spreadsheet may still guess a type when it opens a CSV file, and change how a value looks. Use `xlsx` for a spreadsheet, and CSV for programs.

The editor on the web writes its tables with the same writer and the same rule. When a text may be a formula, it says so and lets you export anyway.
