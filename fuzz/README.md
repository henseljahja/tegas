# Fuzzing

These targets give made-up and changed input to the code that reads files from strangers. This folder is its own workspace, so the build and the lock file of Tegas stay as they are.

| Target | Input | It must hold, beside no panic |
|---|---|---|
| `text` | a `.tegas` text | `fmt` is stable and keeps the meaning |
| `sealed` | the bytes of a `.tegasx` file | a file that opens has only one form of bytes; a file that passes in full holds what one good case holds: a changed one never passes, but for a signature file that lost its time stamp, or has one that the crate confirms in place of another. The second right form of an ES256 login token (SEAL section 15) would show here as a crash, and is none |
| `sealed_entries` | the files inside a `.tegasx` file, put in a good zip, each signature file named after its bytes | the same |
| `final_pdf` | a final PDF, or a PDF signature in one | only the final PDF that was made matches |
| `office` | a Word, Excel or Markdown file | the draft has no error of syntax |
| `office_entries` | the parts of a Word or Excel file, put in a good zip | the same |
| `lists` | trusted list, key list, company file, key set, login token and more | a list that is read writes the same list again |

The bodies are in `src/`. The sealed targets use the lists and the made-up keys of `conformance/seal`, and a stand-in for the PDF engine.

## Run a target

GitHub runs every target each week, and on a push to a `ci/**` branch that changes this folder (`.github/workflows/fuzz.yml`).

On your computer, from the root of the repository, with nightly Rust and `cargo install cargo-fuzz`:

```sh
cargo run --release --manifest-path fuzz/Cargo.toml --example seeds -- fuzz/seeds
mkdir -p fuzz/corpus/sealed
cargo +nightly fuzz run sealed fuzz/corpus/sealed fuzz/seeds/sealed
```

Without nightly Rust, this runs every body on the first inputs and on simple random changes of them, here for 60 seconds each. It finds only the cheap faults.

```sh
cargo run --release --manifest-path fuzz/Cargo.toml --example smoke -- fuzz/seeds 60
```

## A crash

A failed job names the target and the commit. It prints no input and keeps none, because this repository is public and the input may show a fault that is not fixed. Find the crash again on your own computer: check out that commit and run the target as above, with `-max_len` as in `.github/workflows/fuzz.yml`:

```sh
cargo +nightly fuzz run sealed fuzz/corpus/sealed fuzz/seeds/sealed -- -max_len=131072 -timeout=30 -rss_limit_mb=2048
```

It can take longer than on GitHub, which starts from what earlier runs found. cargo-fuzz writes the input to `fuzz/artifacts/sealed/`. Run it again with:

```sh
cargo +nightly fuzz run sealed PATH/TO/crash-file
```

Report it in private, as [`SECURITY.md`](../SECURITY.md) says. Do not put the input or what it does in a public issue, pull request or commit before it is fixed.

Each crash becomes a normal test in the crate that it belongs to, in the same commit as the fix. Make the input as small as you can (`cargo +nightly fuzz tmin sealed PATH/TO/crash-file`), and put it in the test as bytes. Then `scripts/check.sh` keeps it fixed.
