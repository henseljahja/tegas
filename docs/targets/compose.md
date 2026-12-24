# Docker Compose

The output was checked with a YAML reader, not with Docker Compose itself.

Cannot express:

- A document without the map `services` at its root, or with a root name that Compose refuses (`x-` names are fine). The export stops.
- `money`, `quantity`, `span` and `period`, and a duration in `ns`. The export stops.
- A secret reference other than `env:NAME`.
- Variables in ordinary text: `$` is written as `$$`. To use a variable, write a `secret-ref`.
- Sizes in `kB`, `MB`, `GB`, `TB`, `PB` keep their value but are written as bytes.
