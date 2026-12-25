# Importing a file

A YAML, JSON or TOML file becomes a `config@1.0` document, with a list of guesses to confirm.

Not kept:

- Comments, layout and the order of keys in some places.
- Anchors, aliases, tags and merge keys: the file is refused.
- Secrets, and everything below a secret key. They are replaced by a reference, and listed. The rules find common mistakes and do not prove that a file has no secrets.
- Types: apart from TOML dates and times, nothing is guessed from a text.

Refused: a root that is not a map, an empty map, text that is not in Unicode form NFC in some places, and very deep nesting.

## Markdown

A `.md` file (GitHub Flavored Markdown) becomes a `record@1.0` draft, with a list of guesses for the types of table columns and a list of what was dropped or changed. The first `#` heading is the title. `$…$`, `` $`…`$ `` and `math` code blocks become formulas when Tegas maths can say them, and otherwise stay code.

Inside a line, `<br>` becomes a space and another HTML tag stays as text. Not kept: HTML blocks and comments, the metadata block at the top, the link of a linked picture, a link with no text, the title of a link or picture, anything after the language on the line that opens a code block, the link of a formula, quote marks, horizontal lines, the alignment of table columns, links that are not `https`, `http` or `mailto`, links in the title, in header cells and in columns that get a type, code marks in the title and in those places, and pictures that are not alone in their paragraph. A picture that is alone keeps its relative name; attach its file yourself. Addresses on the web are never fetched.

## LaTeX

There is no `.tex` import. Turn the file into Markdown with [Pandoc](https://pandoc.org/) and import that:

```sh
pandoc -f latex -t gfm report.tex -o report.md
tegas import report.md -o draft.tegas
```

