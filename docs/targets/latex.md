# LaTeX

`tegas export latex report.tegas -o report.tex` writes a file for LuaLaTeX or XeLaTeX, and the pictures beside it. Compile it with `lualatex report.tex` or `xelatex report.tex`.

**A PDF compiled from this file is not the signed PDF.** Its layout, its fonts and its bytes differ, and no signature or seal covers it.

- The font is the default of LaTeX (Latin Modern). A character that it does not have is missing in the PDF, and the log of the compiler says so.
- The theme is not used. Column types and tags are not kept.
- A GIF picture stops the export: LaTeX cannot show it. No file that is there is replaced without `--force`.
- Wide code lines, long words and wide formulas can run past the margin. LaTeX reports them as overfull boxes.

All document text is escaped, and formulas are written from the parsed formula, so a document cannot add LaTeX commands. Still, compile files from people you do not trust without shell escape, which is the default of most installations.
