# Java properties

Nested keys are joined with `.`, so `server.port=8080`.

Cannot express:

- Lists, `null` and empty maps. The export stops.
- A key that holds `.`, because it could not be told from a nested key.
- Types. Every value is text to the program that reads it.
- Secret references. The export stops.
