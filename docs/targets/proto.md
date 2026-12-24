# Protocol buffers (proto3)

It needs `package` in `{api}`, and numbers on every record field and enum value. A changed or reused number against an older version (the baseline) is an error, so nothing is written.

Cannot express:

- `nullable`. The export stops; `nullable` allows writing `optional`.
- HTTP operations. The export stops; `operations` allows leaving them out.
- Limits, `required` and defaults. They become comments.
- An empty list or map and a missing one are the same.
- Names with `-`. A field or group with the name of a type that the message uses.
- Enums of a profile, which have no numbers.
- A `count` or `number` without `wire`. The width is not guessed.
- What Tegas models do not have: see SPEC 13.10.
