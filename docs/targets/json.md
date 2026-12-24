# JSON

Cannot express:

- The Tegas types. Money, dates, sizes and the like become text, spelled as in the document.
- Secret references. The export stops.
- Comments and notes.

Numbers keep their exact digits. An integer beyond 53 bits, or a number with more than 15 digits, stops the export because many JSON readers change it. You can allow this with `big-numbers`.
