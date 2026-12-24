# YAML

Every text is in double quotes, so YAML 1.1 and 1.2 readers agree.

Cannot express:

- The Tegas types. They become text, spelled as in the document.
- Secret references. The export stops.
- Comments, anchors, aliases, tags.
- The key `<<`, which some readers take as a merge. The export stops.
- A key longer than 1024 characters as written. The export stops.
- Numbers beyond 64 bits, or with more than 15 digits. The export stops.
