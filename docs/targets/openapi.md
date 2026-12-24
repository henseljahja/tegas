# OpenAPI 3.1

JSON or YAML. It needs an `{api}` section, and `auth` on every operation.

Cannot express:

- Services. The export stops; `services` allows leaving them out.
- Field numbers, `wire` types and reserved numbers. They are dropped.
- Notes of enum values. Enum numbers.
- `money` and other Tegas types: they are strings with `x-tegas-type`. Their `min`, `max` and `currency` are in `x-tegas-limits`, which most tools ignore.
- Different presence for the request media types of one operation, and header parameters named `Accept`, `Content-Type` or `Authorization`. The export stops.
- What Tegas models do not have: see SPEC 13.10.

In a `pattern`, `\d`, `\w` and `\s` become ASCII classes; `\D`, `\W` and `\S` inside `[...]` stop the export.
