# env

Cannot express:

- Maps, lists and `null`. The export stops. Nothing is joined or flattened.
- Keys other than letters, digits and `_`. The export stops.
- A value with `'`, `\`, `${` or a line break, because programs read these in different ways.
- Types. Every value is text to the program that reads it.
- Secret references. The export stops. Use the `compose` target to pass `env:NAME` on.
