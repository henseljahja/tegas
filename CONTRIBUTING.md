# Contributing

## Spec first

[`spec/`](spec/) and [`conformance/`](conformance/) are the authority. If code needs something that the spec lacks, change the spec, the test files and the code in the same commit. Never change an expected result only because the code gives another one.

## Sign off your commits

Every commit needs a sign-off under the [Developer Certificate of Origin](https://developercertificate.org/):

```sh
git commit -s
```

It adds `Signed-off-by: Your Name <you@example.com>` and says that you may give this work under the licence of the project, Apache 2.0.

## Run the tests

You need Rust (the version file `rust-toolchain.toml` picks the tools) and Python 3.11 or newer.

```sh
scripts/check.sh
```

It runs `fmt`, `clippy`, the tests, the checks of the test files, the wasm build and, when `web/` exists, the web build and tests (which need Node). On Windows, run it in Git Bash.

The checks on GitHub also compare the PDF bytes of four systems (`scripts/pdf-bytes.sh`), run outside validators on the output, check dependency licences and advisories (`cargo deny check`) and scan for secrets.

## Rules for changes

- No `unsafe` code. Malformed input must never cause a panic.
- Few dependencies, with permissive licences only.
- Plain English in every message: what is wrong, where, and what to do.
- No secrets, real people or real companies in files. Use `.example` domains.

Security problems: see [SECURITY.md](SECURITY.md).
