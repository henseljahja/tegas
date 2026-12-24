# Profiles

A profile says what one kind of document must have. Section 14 of [`../spec/SPEC.md`](../spec/SPEC.md) defines the file format.

These files are drafts until the first release. After a release, a file here never changes. A fix gets a new version number. `SHA256SUMS` holds the hash of each file.

Sections are found by id, not by their words. In an English document, `## Summary` has the id `summary` by itself. In another language, write the id: `## Ringkasan {#summary}`. Columns work the same way: `Hasil {enum:result #result}`.

| Profile | For | Needs these front matter keys | Needs these sections |
|---|---|---|---|
| `uat@1.0` | Test report that a client signs | client, project, version, date | summary, results, signers |
| `deliverable@1.0` | Handover of finished work | client, project, version, date | summary, deliverables, acceptance, signers |
| `contract@1.0` | The structure of a contract | number, date, effective-date, value | parties, definitions, scope, payment, term, termination, disputes, signers |
| `sprint@1.0` | Sprint report | team, sprint, period | goal, items |
| `user-guide@1.0` | Guide for users | product, version | overview, getting-started, troubleshooting |
| `minutes@1.0` | Meeting minutes | date, start, end, place | attendees, agenda, decisions, actions |
| `record@1.0` | Record of one decision | date, owner, status | context, decision, consequences |
| `api@1.0` | HTTP or remote-call API | none | one `{api}`, and at least one `{operation}` or `{service}` |
| `config@1.0` | Configuration files | none | at least one `{data}` |

Notes:

- In `uat@1.0`, each test marked `pass` needs at least one evidence file.
- In `deliverable@1.0`, a `cost` section is optional. If it is there, quantity times unit price must be the amount, and a total is needed.
- `contract@1.0` checks structure only. It gives no legal advice. The total of the payment table must equal `value`, so `value` includes whatever the table includes, such as tax.
- An untagged "Total" row is an error in `uat`, `deliverable`, `contract` and `sprint`, and a warning in the others.

To make your own, copy a file, give it another name, and change it. Tegas shows it as "custom".
