# Tegas

One strict document format. A `.tegas` file reads like Markdown, but every value is typed and checked.

**Status: early work, built in public. Nothing here is ready to use yet.**

```text
| Item {text}     | Qty {count} | Unit price {money} | Amount {money sum} |
|-----------------|-------------|--------------------|--------------------|
| Setup           | 1           | IDR 1000000        | IDR 1000000        |
| Testing         | 2           | IDR 250000         | IDR 500000         |
| [Jumlah]{total} |             |                    | IDR 1500000        |
```

A wrong total is an error, not a surprise after signing.

## What we are building

- A checker with clear errors that people and AI can act on.
- Output to PDF, HTML, Word, Excel, OpenAPI, proto and configuration files, all from one source.
- A sealed file that several people can sign, with no server in the middle. Any later change shows.

## Not proven yet

- Signatures are previews. Do not use them for real sign-offs.
- No lawyer has reviewed this. Tegas makes no legal claim.
- No outside security review has been done.
- Nobody outside the project has tested signing on a phone.

## Read more

- [Design](docs/specs/2026-12-23-tegas-design.md)
- [Scope update](docs/specs/2026-12-24-scope-update.md)

Licence: Apache 2.0.
