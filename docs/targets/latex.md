# LaTeX

`tegas export latex report.tegas -o report.tex` writes a file for LuaLaTeX or XeLaTeX, and the pictures beside it. Compile it with `lualatex report.tex` or `xelatex report.tex`.

**A PDF compiled from this file is not the signed PDF.** Its layout, its fonts and its bytes differ, and no signature or seal covers it.

- Text is in the default font of LaTeX (Latin Modern). A character that it does not have, such as `✓`, a Greek small letter or Chinese writing, stops the export with its name. The PDF export may show it.
- A document with formulas needs `unicode-math` and the font STIX Two Math, both in TeX Live (on Debian and Ubuntu in `texlive-latex-recommended` and `texlive-fonts-extra`).
- A table stays inside the text. Columns get the room that their longest word needs. A long word may break, as in the PDF. A number, an amount of money or a date never breaks: the text of the table gets smaller, and when that is not enough the export stops and names the columns. The widths are estimated on the safe side, so a table that would only just fit can be refused.
- The theme is not used. Column types and tags are not kept.
- A GIF picture stops the export: LaTeX cannot show it. No file that is there is replaced without `--force`; a picture that is there with the same bytes is left as it is.
- Wide code lines, long words outside tables and wide formulas can run past the margin. LaTeX reports them as overfull boxes.

All document text is escaped, and formulas are written from the parsed formula, so a document cannot add LaTeX commands. Still, compile files from people you do not trust without shell escape, which is the default of most installations.
