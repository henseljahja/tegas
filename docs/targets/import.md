# Importing a file

A YAML, JSON or TOML file becomes a `config@1.0` document, with a list of guesses to confirm.

Not kept:

- Comments, layout and the order of keys in some places.
- Anchors, aliases, tags and merge keys: the file is refused.
- Secrets, and everything below a secret key. They are replaced by a reference, and listed. The rules find common mistakes and do not prove that a file has no secrets.
- Types: apart from TOML dates and times, nothing is guessed from a text.

Refused: a root that is not a map, an empty map, text that is not in Unicode form NFC in some places, and very deep nesting.
