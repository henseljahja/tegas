# Fuzzing

These targets give made-up and changed input to the code that reads files from strangers. This folder is its own workspace, so the build and the lock file of Tegas stay as they are.

| Target | Input | It must hold, beside no panic |
|---|---|---|
| `text` | a `.tegas` text | `fmt` is stable and keeps the meaning |
| `sealed` | the bytes of a `.tegasx` file | a file that opens has only one form of bytes; a changed file never passes in full |
| `sealed_entries` | the files inside a `.tegasx` file, put in a good zip | the same |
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

A failed job holds the input as the artifact `fuzz-crash-TARGET`. Run the same input again with:

```sh
cargo +nightly fuzz run sealed PATH/TO/crash-file
```

Each crash becomes a normal test in the crate that it belongs to, in the same commit as the fix. Make the input as small as you can (`cargo +nightly fuzz tmin sealed PATH/TO/crash-file`), and put it in the test as bytes. Then `scripts/check.sh` keeps it fixed.
