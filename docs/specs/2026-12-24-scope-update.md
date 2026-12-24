# Scope update, 2026-12-24

The owner approved the design and asked for all of it to be built, in public, without stopping between phases. This page records what changed. It wins over the design where they differ.

## Decided by the owner

1. Build everything. Do not wait at the phase gates.
2. Bring forward: contracts, e-Meterai, Word, Excel, OpenAPI and proto.
3. Tegas can now replace configuration files. This reverses "does not replace YAML, JSON or TOML".
4. Add more typed values.
5. Work in a public repository.

## What this does not change

- The people tests (stop test 2), the lawyer's answers, the outside security review and the independent verifier have **not** happened. Code can't replace them. Until they do:
  - every signature is marked "preview";
  - nothing says "certified", "legally valid" or "court-proof";
  - the README lists each one as open.
- Stop test 1 (does it help AI?) can be run without people. Run it and publish the result, good or bad.
  **Result: it failed.** The work goes on with a different promise. See [decision 0003](../decisions/0003-promise-after-test-1.md).
- No server in the middle. No real client data. No secrets in the repository.

## Our calls

### Parts

| Crate or folder | Holds |
|---|---|
| `crates/tegas-core` | Parser, document tree, typed values, rules, profiles, errors, `fmt`. No file or network access. Builds for the browser |
| `crates/tegas-render` | HTML and PDF, themes |
| `crates/tegas-data` | Data tables to JSON, YAML, TOML, env, Kubernetes YAML, JSON Schema, OpenAPI, proto; checking those files against a Tegas schema |
| `crates/tegas-office` | Word and Excel export and import |
| `crates/tegas-seal` | Sealed file, statement, signatures, logins, merge, finalize, verify, stamp checks |
| `crates/tegas-cli` | The `tegas` command, and all file and network access |
| `crates/tegas-wasm`, `web/` | Signing page and editor |
| `crates/tegas-api` | The engine with JSON in and out, for other languages. No rules of its own, no file or network access, no signing |
| `bindings/` | Python, Node and C bindings of `tegas-api`, each its own workspace. `bindings/c` is the one exception to the ban on `unsafe` |
| `spec/`, `conformance/` | The authority: spec, rule list, shared test files |

### Rules for every part

- `spec/SPEC.md` is the authority. If code needs something the spec lacks, change the spec in the same commit.
- Values keep their exact text and an exact decimal. Never use floating point for money, totals or decimals.
- A lossy export is an error by default. Each target has a page listing what it can't express.
- Proto field numbers are always written by the author. Removing or changing one against a baseline is an error.
- Configuration may hold a reference to a secret, never the secret.
- Imports are extraction. Guesses are listed in a report and confirmed by the user. An edited Office file never silently restores its embedded source, and never keeps a seal.
- `unsafe` code is forbidden in our crates, except in `bindings/c`. Malformed input must never panic.
- Plain English in every message: what is wrong, where, and what to do.

### e-Meterai

A stamping add-on in the command line only, behind one interface, using the user's own provider account. Keys come from the environment. Provider details come only from the provider's published documentation. It is tested against a local fake, and stays marked "not tested with a real provider" until the owner supplies an account.

### Contracts

`contract@1.0` checks structure: parties, dates, defined terms, clauses, amounts, signers. It gives no legal advice. Verify reports any certified (PSrE) signature found on the final PDF as information, and accepts it only for profiles that allow it.
