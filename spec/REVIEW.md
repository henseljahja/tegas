# Review of the format 1 draft

Reviewers read the draft and the test files on 2026-12-24. This page lists what they found and what was done. It is a record. The rules are in [`SPEC.md`](SPEC.md), [`TREE.md`](TREE.md), [`RULES.md`](RULES.md) and [`TARGETS.md`](TARGETS.md).

Each issue was checked against the files first. All of them pointed at a real gap. For some, only a part of the proposed fix was taken, or another one. The issues where we chose another way are listed first.

## Rejected, or solved in another way

| Issue | What we did instead, and why |
|---|---|
| Two spaces in a plain data value should be an error | Not an error. The spaces are now part of the value, in every value text, and `fmt` writes such a value as code. Nothing is lost, so there is nothing to refuse |
| Text that is not NFC in data should be an error | Done for all lines of a `{data}` section (T1004 as an error). Not done outside data: there it stays a warning, and `fmt` repairs it. Names in models are ASCII, but a pattern or a default text in a record could still change this way. We accept that for now |
| A T1301 fence should open nothing | It opens a code region, and the whole region is broken with it. Otherwise each line of the code inside gives an error of its own |
| Forbid `letter:` at the start of a path | Only the backslash is forbidden. `C:/app` stays a valid path, because a colon is a normal character in a file name on many systems |
| Ban `--` in a regex class | The grammar already bans it, since `-` must be written `\-` there. A test shows it |
| A comma inside code in a list should be an error | It is allowed, and it is the way to write an item with a comma. Any other comma without a space after it is an error |
| Say whether limits are allowed on lists and maps | All limits except the two for items now apply to each item of a list and each value of a map. That is more useful than an error |
| Refuse every value under a plural secret name | One exception: `max_tokens` and other keys that end in `tokens` may hold a number. This is a very common setting and not a secret |
| `NAME=value` in any text | Not checked inside `{string}`. A script often has lines such as `TOKEN=$(...)`, and we found no rule that is right often enough. SPEC 12.5 says so |
| Secret references in YAML, TOML, JSON and env files | There is no form that all readers know, so the export stops. This may not be allowed by the user |
| `size` and `duration` should stop in every target | They are converted for Kubernetes and Compose. JSON, YAML, TOML and env keep the Tegas spelling, because the program that reads the file is not known. `TARGETS.md` 1.3 says it, and advises `text` if the program needs another spelling |
| A `default` response, imports and timestamps for protocol buffers, OAuth | Not added. Listed in SPEC 13.10 as things that models cannot say |
| Names with `-`, and names that clash only in protocol buffers, as errors in the check | They are errors of the `proto` export, not of the document. A document that is only for OpenAPI may use `order-id` |
| Unlimited `count` in OpenAPI | Only a `count` with a 64-bit `wire` becomes text. Without `wire` it is an `integer`, and nothing in the file is narrower than the source |

## Accepted

| Issue | Where |
|---|---|
| Two T1901 in one operation | SPEC 2, 13; case `T1901-bad` |
| IP addresses as hosts, for `url` and `email` | SPEC 7.4, 7.5; cases `url-bad`, `email-bad` |
| Backslash in a path | SPEC 7.5; case `path-bad` |
| Wide tables, and a standard form over a limit | SPEC 10 rule 10, 16; cases `table-wide`, `table-width-1000`, `table-width-1001`, `T1009-bad-standard-form` |
| Reserved numbers in the older version | SPEC 13.3; case `T1907-bad-reserved` |
| Commas in lists | SPEC 8.1; cases `list-commas`, `list-bad`, `list-good` |
| `-0 kg` | SPEC 7.2; case `quantity-bad` |
| Which line closes a code block | SPEC 3; cases `fence-*`, `T1301-bad-fence` |
| Trailing spaces before a line is classified | SPEC 3; cases `T1006-bad-front`, `T1006-bad-fence`, `T1006-bad-mark` |
| T1401 or T1406, and which error comes first | SPEC 2, 6.3; cases `T1406-bad-product`, `first-error` |
| The shape of a type in braces | SPEC 6.5; case `T1401-bad-type` |
| Content below a heading that failed | SPEC 12.3; cases `failed-heading`, `wrong-value-is-set` |
| Headings without a tag inside a tagged section | SPEC 11; case `T1804-bad-inside` |
| Limits and defaults for each type | SPEC 13.2; cases `T1903-good-kinds`, `T1903-bad-kinds`, `parameter-default` |
| Column names of `{list}` tables | SPEC 8.1, 12.3; cases `list-table-keys`, `T1801-bad` |
| A malformed line with a readable key | SPEC 4; cases `T1102-bad-empty-title`, `T1102-bad-no-colon` |
| What "before" means when checking stops | SPEC 2; case `T1105-bad-early` |
| Three tildes in a sentence | SPEC 6.1; case `tilde-run` |
| Regex sets, `\-` and ASCII classes | SPEC 7.5, TARGETS 9.3; cases `regex-bad`, `openapi` |
| Lists in front matter | SPEC 14.1; case `T2002-bad-field` |
| Counting values in list cells | SPEC 14.3; cases `T2008-good-list`, `T2008-bad-list` |
| `01.` as a list number | SPEC 5.4; case `T1305-bad-zero` |
| Secrets: an allow list, plurals, names in any map, `NAME=value`, passwords in addresses | SPEC 12.5; cases `T1504-*` |
| Secret references in target files | TARGETS 1.1; cases `env-secret`, `compose`, `kubernetes` |
| Exact YAML, TOML and env output | TARGETS 3 to 5; cases in `cases/targets` |
| What a heading path is relative to | SPEC 12.2; case `heading-paths` |
| Data that follows a record | SPEC 12.7, new rule T1807; cases `T1807-*`, `T1501-bad-record` |
| Which `wire` fits which type | TARGETS 10.1, SPEC 13.2; case `wire-types` |
| Names, presence and expected losses in protocol buffers | TARGETS 8, 10; cases `proto*` |
| Changes that break old programs, also for APIs without numbers | SPEC 13.3; cases `T1907-bad-type`, `T1907-bad-api`, `T1907-good-api` |
| `auth` as a closed set, never dropped | SPEC 13.5, TARGETS 9.1; cases `auth`, `openapi`, `openapi-no-auth` |
| Repeated answers, media types, headers and paths | SPEC 13.5; cases `T1904-bad-answers`, `T1904-bad-path`, `T1904-good-answers` |
| Patterns that must match the whole value | TARGETS 9.3; case `openapi` |
| Which section goes into which file, and what counts as content | TARGETS 1, SPEC 12.3; case `two-sections` |
| `empty` messages and `N to max` | SPEC 13.3, 13.6; cases `service-empty`, `reserved-to-max` |

## Found on the way

- A broken heading now ends the section before it (SPEC 2, case `broken-heading`). Before, the spec did not say which section the next table belongs to.
- `T1902-bad-spelling` expected T1502, not T1902. It is now `hard/field-number-spelling`.
- The API sample used free text for `auth`. It now uses `bearer`.

## Not settled

- No case covers a standard form over the file size limit, because the test file would be about 10 MB.
- The protocol buffer output was not compiled, and the OpenAPI output was not validated.
- There is no case for the `json-schema` target.
- The expected results and the throwaway checker used to compare them have the same author. A second reader has not checked them yet.
