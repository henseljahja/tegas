---
title: Tegas: a checked document format you can sign
description: Tegas is a strict, typed document format that reads like Markdown. It is checked once, exported to many formats, and signed with your own login.
headline: One checked source for every output, which people can sign.
lead: Tegas (Indonesian for firm and clear) is a strict, typed document format. A .tegas file reads like Markdown, but every value is typed and checked. Open source, Apache 2.0, written in Rust.
try: Try the editor
install: Install
open: Open a sealed file
status: Early work, built in public. Signatures are previews. Do not use them for real sign-offs.
status-link: What is not proven yet
demo: A wrong total is an error. Try it.
demo-amount: Total written in the file, IDR
demo-break: Write a wrong total
demo-fix: Put the right total back
demo-source: The source: the table in quote.tegas
demo-document: The document
demo-ok: No errors. The rows add up. Facts, names and legal terms were not checked.
demo-bad: The check refuses this file.
demo-none: No document is made. Tegas does not export a file with an error.
demo-wait: Checking
demo-old: This browser cannot unpack the checker. Use a newer version of Safari, Chrome, Edge or Firefox.
demo-failed: The checker could not be loaded.
demo-noscript: This example needs JavaScript to run the checker. With the total changed to IDR 1600000 it says:
picture-alt: First page of the sample
word-title: Website work, December
word-costs: Price
word-decision: Decision
word-decision-text: We accept this quote.
word-after: Consequences
word-after-text: Work starts in January.
word-item: Item
word-amount: Amount
word-setup: Setup
word-testing: Testing
word-total: Total
---

## One source, many outputs

The same file gives documents, data files and API files.

| What you get | Formats |
|---|---|
| Documents | PDF, HTML, Word, Excel (tables) |
| Data and settings | JSON, YAML, TOML, env, properties, Compose, Kubernetes |
| API descriptions | OpenAPI, JSON Schema, proto |

```sh
tegas export pdf report.tegas -o report.pdf
tegas export docx report.tegas -o report.docx
tegas export xlsx report.tegas --tables-only -o report.xlsx
tegas export k8s config.tegas
tegas export openapi api.tegas
```

A target that cannot say something in your document stops with an error. Data and API files need data or API sections. The checks cover types, totals and required sections, not whether a statement is true.

[See the document types](../../profiles)

## Styles, formulas and other files

Eleven ready-made styles change how a document looks and leave its words as they are. [See the styles](../../themes)

Tegas now has formulas in LaTeX notation, imports and exports Markdown, and exports tables as CSV and documents as `.tex`.

## Sign with your own login

Several people can sign with their login at Google, Microsoft or another OpenID Connect provider. No server of ours is involved in signing.

| Person | Part | State |
|---|---|---|
| `hana@vendor.example` | author | **signed** |
| `budi@client.example` | signer | **signed** |
| `rina@client.example` | signer | *waiting* |

This is an example with made-up people. No login registration is built in: someone must register one with the provider. Login has been tested only against a fake provider.

[How signing works](../../README.md#sign)

## In the browser

The signing page opens, reads, signs, merges, checks and finalizes sealed files. The editor checks a `.tegas` text as you type, previews it and exports one block. No file is uploaded and there are no analytics. The demo here has no login set up, so do not sign on it.

## What Tegas does not claim

- It does not claim to make AI more accurate. In [our own test](../../bench/RESULTS.md), documents written in Tegas had more errors than plain Markdown or checked JSON.
- It makes no legal claim. No lawyer has reviewed it.
- No outside security review has been done.

[The whole list of what is not proven](../../README.md#not-proven-yet)

## Install

On macOS and Linux, this installs the program of the latest release and checks its SHA-256 sum:

```sh
curl -fsSL https://raw.githubusercontent.com/straventa/tegas/main/install.sh | sh
```

The guide has Windows, GitHub Actions, the Python and Node packages, and how to build from source.

[Install and use it](../../README.md#install)

## Help build it

Read [how to contribute](../../CONTRIBUTING.md), sign off your commits (DCO), and report security problems [in private](../../SECURITY.md).
