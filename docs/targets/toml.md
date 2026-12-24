# TOML

Cannot express:

- `null`. The export stops.
- The Tegas types, also dates. They are written as text.
- Secret references. The export stops.
- The order of keys: plain values of a table come before its sub-tables. TOML gives the order no meaning.
- Numbers beyond 64 bits, or with more than 15 digits. The export stops.
