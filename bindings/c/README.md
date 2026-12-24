# Tegas for C and other languages

Three functions: `tegas_call`, `tegas_answer`, `tegas_free`. JSON in, JSON out.
The rules for using them are in [`include/tegas.h`](include/tegas.h), and the
requests are in [`tegas-api`](../../crates/tegas-api/README.md): check, fmt,
tree, export, import and verify. Signing is not here.
**Signatures are previews. Do not use them for real sign-offs.**

```sh
cargo build --release --manifest-path bindings/c/Cargo.toml
```

This makes a shared and a static library (`libtegas_c`) in
`bindings/c/target/release`.

This is the only part of Tegas with `unsafe` code, in `src/lib.rs`.

## Java

[`java/Check.java`](java/Check.java) calls the library with the foreign function
API. It needs a 64-bit platform and Java 22 or newer:

```sh
java --enable-native-access=ALL-UNNAMED \
  -Dtegas.library="$PWD/bindings/c/target/release/libtegas_c.dylib" \
  bindings/c/java/Check.java report.tegas
```

(`.so` on Linux.) On Java 21 the API is still a preview: add
`--enable-preview --source 21`. The example was run only on Java 21 on macOS,
not on 22 or newer.

## Test

```sh
cargo test --manifest-path bindings/c/Cargo.toml
cargo build -p tegas-cli
python3 bindings/c/tests/conformance.py \
  bindings/c/target/release/libtegas_c.dylib target/debug/tegas
```
