# Checking a file against a record

`tegas check response.json --against PaymentResponse` checks a JSON, YAML or TOML file against a record of a Tegas document. Problems are shown with the line and column in the checked file.

Not checked:

- Secrets. The checked file is not a Tegas document.
- Anything a record cannot say, such as "end is after start".

YAML is read strictly: one document, no anchors, aliases, tags or merge keys, and words such as `yes` or `0755` are text. TOML `inf` and `nan` are refused. See [`spec/TARGETS.md`](../../spec/TARGETS.md), section 11.
