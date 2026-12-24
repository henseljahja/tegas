# Conformance files for sealed files

These files test any program that verifies sealed Tegas files, in any language. The authority is [`../../spec/SEAL.md`](../../spec/SEAL.md). If a file here disagrees with it, the file is wrong. Please report it.

The expected results were written by hand from the spec, not taken from a program. The sealed files were made by the test kit in `crates/tegas-seal/tests`, which does not use the writers of the crate. The spec, the crate, the test kit and the expected results have the same author, so they can share a wrong reading. Nobody outside the project has written a verifier yet.

All people, companies, providers and keys are made up. The keys come from fixed words, so that the files are the same on every run. **Never trust them.** The address `adi@gmail.com` is too short to be a real Gmail address. The PDFs are tiny and only for these tests.

## Files

| File | Holds |
|---|---|
| `parts.json` | One example each of the DSSE bytes, the login nonce and the hash for a time stamp. Binary values are in hex |
| `lists.json` | Company files, trusted lists, key lists, key sets and discovery documents. `code` is the expected code, or `null` if the text is good. `from` is the domain or issuer that it was fetched for |
| `common/` | The trusted list, the key list and the PDF that most cases use |
| `cases/NAME/` | One case: `case.json`, `expected.json` and the files they name |

`case.json`. All paths start at this folder:

| Member | Holds |
|---|---|
| `about`, `spec` | What the case shows, and the section of `SEAL.md` |
| `now` | The present time for this case. Do not use the clock |
| `sealed` | The file to verify |
| `trusted`, `keys` | The lists of the person who verifies |
| `engine` | `null` if the program must act as if it had no PDF engine. Else its `version`, the `released` versions, and what it makes: `pdf` from the source (`null` if the engine fails), `final` as the final PDF. Use these files in place of your own engine |
| `roots` | Root certificates in DER, for each use |
| `final` | The final PDF to verify, or `null` |
| `others` | Files that may be newer versions |
| `expect-author`, `require-profile` | What the user asked for, or `null` |

`expected.json` has the `exit-code`, all `codes` in order (one for each problem, so a code can be there twice), and `fields`: members of the JSON output in `SEAL.md` section 12.4 with their exact values. Members that are not listed are not compared. Neither are messages.

If a container breaks several rules of section 2.2, any code that fits is right.

A program that skips a part should say which cases it skipped.

## Check the files

```text
python3 conformance/seal/lint.py
```

It needs only Python. It checks the files, not a Tegas program. It works out the hashes, the nonces and all signatures of the good cases again with its own code.

## Not covered

- Most limits of S1001, because the files would be large. Two small ones have a case.
- S4014, S4015, S6004, S6009, S6010, S6011, S7001 and S8001. They belong to commands other than `verify`. The tests of the crate cover them.
- Real tokens of Google, Microsoft, Okta or Keycloak, real time stamps, and real e-Meterai or PSrE signatures. None was available.
