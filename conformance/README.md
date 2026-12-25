# Conformance files

These files test any Tegas program, in any language. They need no Tegas code. The authority is [`../spec/SPEC.md`](../spec/SPEC.md). If a file here disagrees with the spec, the file is wrong. Please report it.

Every expected result was worked out by hand from the spec. None was written by a Tegas program. Afterwards a small throwaway checker, which is not in this repository, was used to find slips. Each difference was settled by reading the spec. The checker and the cases have the same author, so they can share a wrong reading. If you change a result, work it out by hand too.

The cases for the nine types from `quotation` to `payment-receipt` are different: a script computed their positions from the spec, and a release build of Tegas gave the same lists, except for one difference, which was settled from the spec: a repeated line id in a purchase order is also T1701 (SPEC section 9).

Not tested yet: the protocol buffer output was not compiled, and the OpenAPI output was not run through a validator. The YAML and TOML outputs were read back with one Python reader each.

## Folders

| Folder | Holds |
|---|---|
| `cases/rules` | At least one good and one bad case for each rule code |
| `cases/types` | A good and a bad case for each value type. `term` and `ref` share one |
| `cases/hard` | Awkward input: odd bytes, escapes, limits, large numbers, nesting |
| `cases/targets` | Export to JSON, YAML, TOML, env, Kubernetes, Compose, OpenAPI and protocol buffers |
| `samples` | Full documents for every profile, in English and Indonesian |
| `profiles` | Profiles that only the tests use |
| `seal` | Sealed files and what `verify` must say. See [its own page](seal/README.md) |
| `verifier` | A second, partial verifier of sealed files, written in Python from the spec |

In a good case for a rule, that rule is not broken, and nothing else is.

## One case

Each case is a folder:

| File | There | Holds |
|---|---|---|
| `case.json` | always | How to run the case |
| `input.tegas` | always | The input. Read it as bytes |
| `diagnostics.json` | always | All expected diagnostics. An empty list means none |
| `formatted.tegas` | if the format changes the file | The exact expected output of `fmt` |
| `tree.json` | sometimes | The expected tree, as in [`../spec/TREE.md`](../spec/TREE.md) |
| `data.json` | sometimes | The expected data, as in the last part of `TREE.md` |
| `model.json` | sometimes | The expected model, SPEC section 13.7 |
| `baseline.tegas` | sometimes | The older version, for the baseline check in SPEC section 13.3 |
| `out.*` | sometimes | The expected output of one target |

`case.json`:

| Member | Holds |
|---|---|
| `about` | What the case shows |
| `spec` | The section of the spec it comes from. `TARGETS 3` is section 3 of `TARGETS.md` |
| `attachments` | The names of the attached files. If it is not there, there are none |
| `format` | `unchanged`: `fmt` gives back the input, byte for byte. `changed`: it gives `formatted.tegas`. `refused`: it gives no output, because of a syntax error |
| `tree-positions` | Only with `tree.json`. If false, `pos` is left out everywhere and is not compared |
| `targets` | For each target that the case tests: `written`, or `stops` if the export must refuse. Losses are never allowed by the user in these cases |

The files for `written`: `out.json`, `out.yaml`, `out.toml`, `out.env`, `out.kubernetes.yaml`, `out.compose.yaml`, `out.openapi.json` and `out.proto`.

`diagnostics.json` is a list, sorted by line, column and code:

```json
[
  {"code": "T1502", "severity": "error", "line": 7, "column": 2, "fix": "meaning"}
]
```

Lines and columns count from 1. Columns count Unicode scalar values, in the clean text of SPEC section 2. `fix` is `safe` or `meaning`.

## How to run a case

1. Read `input.tegas` as bytes. Find the profile named in it, first in `conformance/profiles`, then in `profiles`. Give the checker the `attachments`, and the baseline if there is one.
2. Compare the diagnostics: the same list, with the same five members. Messages are not compared.
3. Run `fmt` and compare by `format`. If there is output, run `fmt` on it again. The result must be the same bytes.
4. If there is a `tree.json`, `data.json` or `model.json`, compare it. The order of JSON members does not matter for the tree and the model. It does matter for data. Numbers in data are compared by their exact text, so do not read them as floating point.
5. If there are `targets`, export to each. For `stops`, there must be an error and no output. For `written`, compare `out.json` and `out.openapi.json` as JSON, with the exact text of numbers. Compare all others byte for byte.

A program passes only if it passes every case. A program that skips a part, such as models, should say which cases it skipped.

## Check the test files

```text
python3 conformance/lint.py
```

This checks the suite itself, not a Tegas program. It needs only Python. It finds a rule without a good or a bad case, a code that is not in `RULES.md`, a position outside its file, JSON that does not parse, and files that are missing or left over. Run it after every change.

## The second verifier

```text
python3 -m pip install cryptography
python3 conformance/verifier/test.py
```

It needs Python 3.12 or later. It runs `verifier/verify.py` over every case in `seal`. `verify.py` has no document engine, so it never gives a full pass, and `test.py` says how that changes the expected codes.

## Samples

`samples/samples.json` lists each document with its profile, language and attachments. The attachments are only names. The files do not exist. For each sample the expected result is: no diagnostics, and `fmt` gives back the same bytes. Where `data` is given, it names a file with the expected data.

All people, companies, numbers and addresses are made up. Domains end in `.example`.

## Notes for editors

Some files hold CRLF, a byte order mark or hidden characters on purpose. `.gitattributes` keeps Git from changing them. Your editor may still do so.

The files `profiles/bad-kind@1.0.json`, `profiles/bad-member@1.0.json` and `profiles/bad-field@1.0.json` are wrong on purpose.
