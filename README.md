<h1>
<picture>
<source media="(prefers-color-scheme: dark)" srcset="brand/tegas-logo-dark.svg">
<img src="brand/tegas-logo.svg" alt="Tegas" width="206" height="60">
</picture>
</h1>

<a href="https://straventa.com">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="brand/by-straventa-dark.svg">
<img src="brand/by-straventa.svg" alt="An open source project by Straventa" width="327" height="60">
</picture>
</a>

[Web site](https://straventa.github.io/tegas/) (English and Indonesian)

One strict document format. A `.tegas` file reads like Markdown, but every value is typed and checked.

The promise: **one checked source for every output, which people can sign.** The same file gives PDF, Word, Excel, API and config files, and several people can sign it with no server of ours in between.

**Status: early work, built in public. Signatures are previews. Do not use them for real sign-offs.**

```text
| Item {text}     | Qty {count} | Unit price {money} | Amount {money sum} |
|-----------------|-------------|--------------------|--------------------|
| Setup           | 1           | IDR 1000000        | IDR 1000000        |
| Testing         | 2           | IDR 250000         | IDR 500000         |
| [Jumlah]{total} |             |                    | IDR 1500000        |
```

A wrong total is an error, not a surprise after signing.

## Install

Each [release](https://github.com/straventa/tegas/releases) holds the program for Linux (x86_64 and arm64, any distribution), macOS (arm64 and x86_64) and Windows (x86_64).

On macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/straventa/tegas/main/install.sh | sh
```

The [script](install.sh) downloads the latest release, checks its SHA-256 sum and puts `tegas` in `~/.local/bin`, without `sudo`. `TEGAS_VERSION=v0.2.0` before `sh` picks a release, and `TEGAS_BIN=DIR` another folder.

On Windows, in PowerShell:

```powershell
& {
  $ErrorActionPreference = 'Stop'
  $release = 'https://github.com/straventa/tegas/releases/latest/download'
  $file = 'tegas-windows-x86_64.exe'
  try {
    Invoke-WebRequest "$release/$file" -OutFile $file
    Invoke-WebRequest "$release/SHA256SUMS" -OutFile SHA256SUMS
    $line = Select-String -Path SHA256SUMS -SimpleMatch "  $file"
    if (-not $line -or (Get-FileHash $file -Algorithm SHA256).Hash -ne $line.Line.Split(' ')[0]) { throw 'wrong or missing SHA-256 sum' }
  } catch {
    Remove-Item $file -ErrorAction SilentlyContinue
    throw
  }
  Move-Item $file tegas.exe -Force
}
```

A file that a browser downloaded on macOS is held back, as Apple did not sign it. After you have checked it, run `xattr -d com.apple.quarantine FILE` and `chmod +x FILE`. Files from `curl` have no such mark.

In GitHub Actions, this checks every `.tegas` file of a repository and marks the lines of a pull request:

```yaml
- uses: actions/checkout@v7
- uses: straventa/tegas@v0.2.0
  with:
    files: "**/*.tegas" # the default
```

For [Python](bindings/python/README.md) and [Node](bindings/node/README.md), the release also holds wheels and an npm package file.

### Check where a file came from

The sums only catch a damaged download. With the [GitHub CLI](https://cli.github.com), this confirms that the release workflow of this repository built a file of a release:

```sh
gh attestation verify FILE --repo straventa/tegas
```

### Build from source

You need Git and Rust. [rustup](https://rustup.rs) installs Rust, and `rust-toolchain.toml` picks the version.

```sh
git clone https://github.com/straventa/tegas
cd tegas
cargo install --path crates/tegas-cli
```

`tegas help COMMAND` lists every option. The [quickstart](docs/quickstart.md) walks through the first commands with example files.

## Guides

- [Sign a contract with several people](docs/guides/contract-signatures.md)
- [Host the signing page for your company](docs/guides/host-signing-page.md)
- [Make an invoice as PDF and Excel](docs/guides/invoice-to-pdf-and-excel.md)
- [Check documents in GitHub](docs/guides/check-in-github.md)
- [Make your own document type](docs/guides/own-document-type.md)

For editors and AI tools:

- [VS Code extension](editors/vscode/README.md): colours, problems as you type, safe fixes, format and preview.
- [Guide for AI tools](skills/tegas/SKILL.md): use it as an Agent Skill, or paste it into the chat.

## Check and export

The file names stand for your own documents. `conformance/samples` has examples.

```sh
tegas check report.tegas
tegas fmt report.tegas
tegas export pdf report.tegas -o report.pdf
tegas export html report.tegas -o report.html
tegas export docx report.tegas -o report.docx
tegas export xlsx report.tegas --tables-only -o report.xlsx
tegas export json config.tegas          # also yaml, toml, env, properties, compose
tegas export k8s config.tegas
tegas export openapi api.tegas          # also openapi-yaml
tegas export json-schema api.tegas --record Order
tegas export proto api.tegas            # needs `package` in the {api} section
tegas export md report.tegas            # GitHub Flavored Markdown
tegas export csv report.tegas --section costs   # one table
tegas export latex report.tegas -o report.tex   # its PDF is not the signed PDF
tegas check response.json --against Order --schema api.tegas
```

If a document has several data sections, name one for `json`, `yaml` and the like: `--section KEY`. `response.json` is your own file.

A target that cannot say something in your document stops with an error. `--allow NAME` accepts a loss by its name. No file is replaced without `--force`.

## Styles

Eleven ready-made styles change how a document looks and leave its words as they are. Name one in the front matter, such as `theme: formal@1.0`, or choose it in the Style tab of the editor. A document without `theme` uses `straventa@1.0`.

```sh
tegas themes                            # the styles, and with --theme-dir your own themes
```

PDF shows all of a style. HTML and Word show it in a simpler way. The [web site](https://straventa.github.io/tegas/styles/) has a picture of each.

## Import

```sh
tegas import report.docx -o draft.tegas   # also .xlsx, .md, .yaml, .json, .toml
```

The result is a draft with a list of what was guessed or dropped. Check it yourself.

## Use from other languages

[Python](bindings/python/README.md), [Node](bindings/node/README.md) and [C](bindings/c/README.md) (also Java) bindings check, format, export, import and verify. They do not sign.

## Sign

Signing uses the login of each person at Google, Microsoft or another OpenID Connect provider. No server of ours is involved.

**No login registration is built in.** Someone must register an app with the provider and use it for Tegas signing only. Either publish a company file at `https://your.domain/.well-known/tegas-company.json` ([format](spec/SEAL.md)), or give the settings to each person:

```sh
tegas trust add client.example            # fetch the company file of a domain
tegas trust import company.json --domain client.example --fingerprint HEX
tegas trust register --issuer https://login.vendor.example --client-id ID --domain vendor.example
tegas trust list
```

For a provider other than Google, register a public client (code flow with PKCE, no secret) with the redirect address `http://127.0.0.1/callback`. For Google, register a web application with `http://localhost:PORT/callback` and add `--redirect-host localhost --redirect-port PORT` when you sign. An internal provider with its own certificate authority needs `--ca-file`.

```sh
tegas seal report.tegas --author 'Hana <hana@vendor.example>' \
  --signer 'Budi <budi@client.example>' --signer 'Rina <rina@client.example>' -o report.tegasx
tegas sign report.tegasx --as budi@client.example -o budi.tegasx
tegas reject report.tegasx --as budi@client.example --reason 'Total is wrong' -o no.tegasx
tegas status budi.tegasx
tegas merge --check-logins budi.tegasx rina.tegasx -o signed.tegasx
tegas finalize signed.tegasx -o final.pdf      # --attach puts the sealed file inside
tegas verify signed.tegasx
tegas verify final.pdf signed.tegasx
```

`seal`, `sign` and `reject` open a browser and wait for the login on this computer (`--no-browser` only prints the address). Read `document.pdf` inside the sealed file first; the file is a zip.

`seal`, `sign` and `reject` also take `--timestamp-url URL` for an optional [time stamp](docs/timestamps.md).

`status`, and `merge` without `--check-logins`, show claims only. `verify` is what counts.

The exit code of `verify` is 0 if everything passed, 1 if something failed, 2 if it could not run, and 3 if something could not be checked.

## In the browser

Try it: <https://straventa.github.io/tegas/app/> (a demo with no login set up, so do not sign there). The [web site](https://straventa.github.io/tegas/) around it is made from the Markdown of this repository.

A static web app, with no server of ours, has two pages. The signing page opens, reads, signs, merges, checks and finalizes sealed files. The editor checks a `.tegas` text as you type, previews it and exports one block, or the whole document as Markdown or LaTeX. Both speak English and Indonesian; the checker's own messages are in English. No login registration is built in, so read [web/README.md](web/README.md) to build and host it.

## e-Meterai

```sh
tegas stamp final.pdf signed.tegasx -o stamped.pdf \
  --program ./my-stamp --provider-name 'Your Provider (provider.example)' --yes
```

`my-stamp` is a program that you write for your own provider account. The provider sees the content of the PDF, and stamping costs money. **Not tested with a real provider.** Read [e-Meterai](docs/e-meterai.md) first.

## Keys and settings

To check a login you need the key of the provider from the time of signing. `sign` notes it for the signer. A verifier collects keys or takes them from someone:

```sh
tegas keys fetch                          # providers in your trusted list
tegas keys import keys.json --from company:client.example   # keys that client.example publishes
tegas keys list
```

Your lists are `trusted.json` and `keys.json` in `~/.config/tegas`, or in `--home DIR` or `TEGAS_HOME`. Optional `config.json` there:

```json
{"client-ids": {"https://login.vendor.example": "ID"}, "redirect-host": "127.0.0.1", "redirect-port": 8400, "browser": "firefox"}
```

Tegas itself uses the network only in `seal`, `sign`, `reject`, `trust add` and `keys fetch`. `stamp` runs your program, which does.

## Not proven yet

- **Tegas does not claim to make AI more accurate.** In our own [test](bench/RESULTS.md), documents written in Tegas had more errors than plain Markdown or checked JSON. In a small [second test](bench/second/RESULTS.md) with a new [guide](skills/tegas/SKILL.md) they had fewer than Markdown, but the author of the guide also wrote the test, and each task ran once. The checks still refuse a wrong table total, whoever wrote it.
- Signatures are previews. Do not use them for real sign-offs.
- No lawyer has reviewed this. Tegas makes no legal claim.
- No outside security review has been done.
- A second [verifier](conformance/verifier/verify.py) was written from the spec by the same project (with an AI), not by an outsider. It is partial and never gives a full pass: it does not check the document rules, the profile rules or released engine versions, and it does not rebuild the document.
- Nobody outside the project has tested signing on a phone.
- Login has been tested only against a fake provider, by tests that CI runs on Linux, Windows and macOS. No real Google, Microsoft or other registration has been tried.
- The final PDF, with and without the attached file, passes veraPDF 1.30.4 as PDF/A-3b for the small document of the signing test. No other document in final form and no other validator was tried.
- Time stamps from two real authorities, DigiCert and freeTSA, were confirmed on 2026-12-25, one stamp each, for a made-up sample. No other authority was tried. See [time stamps](docs/timestamps.md).
- e-Meterai stamping is not tested with a real provider, and Tegas has no adapter for one.

## Release notes

0.2.0:

- The first release with programs to download, `install.sh`, a GitHub Action, Python wheels and a Node package. The Node package is now WebAssembly, one for every system, instead of a native add-on.
- The engine is now 0.2.0 and makes other PDF bytes than 0.1.1. A file sealed with 0.1.1 gets S3007 (not checked) for its PDF, and this version does not finalize it. Finish such files with a program built from the git tag `engine-0.1.1`.
- Ten new styles: `bold`, `form`, `formal`, `grid`, `guide`, `ink-saver`, `large-print`, `paper`, `report` and `technical`, each at version 1.0.
- These ten names are now names of released themes. If you have your own theme under one of them, give it another name. A sealed file with your own `report@1.0`, say, was checked as `custom` before and is now a changed copy of a released theme: `verify` fails it with S3004.
- A program from before this change does not know the new styles. It answers S3004 for a file sealed with one of them. Update it to check such a file.
- A document shown in the Indonesian locale, which is also the default without `lang`, shows a span in Indonesian: `45 days` is shown as `45 hari` and `2 years` as `2 tahun`, in PDF, HTML, Word, Markdown and LaTeX. Excel keeps the written value in a `span` cell and in a text cell; only a cell with a list of spans shows them in Indonesian. The source and CSV keep the written value.
- A Word file that an older program exported and that shows such a span, or an Excel file with such a list, is now reported by `tegas import` as different from its source, so `--use-source` does not write that source.

## Read more

- [Design](docs/specs/2026-12-23-tegas-design.md)
- [Scope update](docs/specs/2026-12-24-scope-update.md)
- [Format](spec/SPEC.md), [sealed files](spec/SEAL.md), [target files](spec/TARGETS.md)

Licence: Apache 2.0.

## Names and logos

The licence covers the code. It gives no right to the names and logos of Tegas and Straventa beyond saying where the work comes from. See [TRADEMARKS.md](TRADEMARKS.md).
