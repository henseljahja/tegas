# JSON Schema 2020-12

One record, with the records and enums it needs in `$defs`.

Cannot express:

- Field numbers, `wire` types and reserved numbers.
- Operations and services. They are not part of this target.
- `format` is only an annotation in 2020-12: a validator checks dates, emails and URIs only if asked.
- Tegas types such as `money` or `size` are strings with `x-tegas-type`. Their spelling and limits are not checked by a JSON Schema validator. Use [`check --against`](check.md) for that.
