# Protocol buffers (proto3)

It needs `package` in `{api}`, and numbers on every record field and enum value. A changed or reused number against an older version (the baseline) is an error, so nothing is written.

Cannot express:

- `nullable`. The export stops; `nullable` allows writing `optional`.
- HTTP operations. The export stops; `operations` allows leaving them out.
- Limits, `required` and defaults. They become comments.
- An empty list or map and a missing one are the same.
- Record and enum names that are words of protocol buffers, such as `repeated` or `stream`.
- A `oneof` group or reserved name that is not a plain identifier, an enum with no values, and two field names that differ only in `_` or case.
- Names with `-`. A field or group with the name of a type that the message uses.
- Enums of a profile, which have no numbers.
- Enum values that collide: the values of all enums share one set of names with the types, and two values of one enum must still differ in camel case without the prefix.
- A `count` or `number` without `wire`. The width is not guessed.
- What Tegas models do not have: see SPEC 13.10.
