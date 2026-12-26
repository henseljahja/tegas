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

It runs `fmt`, `clippy`, the tests, the tests of `scripts/`, the checks of the test files, the wasm build and, when `web/` exists, the web build and tests (which need Node). On Windows, run it in Git Bash.

The checks on GitHub also compare the PDF bytes of four systems (`scripts/pdf-bytes.sh`), run outside validators on the output, check dependency licences and advisories (`cargo deny check` for Rust, `npm audit` and `scripts/check-npm-licences.py` for npm) and scan for secrets. The Rust version is fixed in `rust-toolchain.toml`; raise it in a commit of its own.

## Rules for changes

- No `unsafe` code. Malformed input must never cause a panic.
- Few dependencies, with permissive licences only. The exceptions are the fonts (OFL-1.1) and the build tool lightningcss (MPL-2.0), which is used to build the web pages and is not part of them. A person deploys `deploy/cloudflare` by hand with `npx wrangler@4.177.0`, a tool that no build or release holds and that this repository does not lock; it brings libvips (LGPL-3.0). The packaging tool of the VS Code extension, `@vscode/vsce`, brings `@vscode/vsce-sign` (Microsoft licence); it builds the `.vsix` and is not part of it. The fuzz targets use libfuzzer-sys (NCSA in part); no release holds them.
- Never edit `keys/provider-keys.json`. Only the daily job changes it, and the checks refuse any other change.
- Plain English in every message: what is wrong, where, and what to do.
- No secrets, real people or real companies in files. Use `.example` domains.

## Names and logos

The licence covers the code, not the names and logos of Tegas and Straventa: see [TRADEMARKS.md](TRADEMARKS.md).

Security problems: see [SECURITY.md](SECURITY.md).
