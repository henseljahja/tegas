#!/bin/sh
# Builds the two WebAssembly modules into src/wasm: `core` for every page, and
# `engine` (core plus the PDF engine), which a page loads only when needed.
# `build-wasm.sh node DIR` builds only `core`, for Node, into DIR: the VS Code
# extension.
set -eu
web=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$web/.." && pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/wasm}"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort
export CARGO_PROFILE_RELEASE_STRIP=true
# The released files must not hold the folders of the computer that built them.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$root=tegas --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"

version=0.2.130
bindgen="$web/.tools/bin/wasm-bindgen"
if [ ! -x "$bindgen" ]; then
  cargo install wasm-bindgen-cli --version "$version" --locked --root "$web/.tools" -j"${CARGO_BUILD_JOBS:-4}"
fi

build() {
  cargo build --manifest-path "$root/Cargo.toml" -p tegas-wasm --release \
    --target wasm32-unknown-unknown -j"${CARGO_BUILD_JOBS:-4}" "$@"
}
emit() {
  "$bindgen" --target web --omit-default-module-path --out-dir "$web/src/wasm/$1" --out-name "$1" \
    "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/tegas_wasm.wasm"
}
if [ "${1:-}" = node ]; then
  build
  exec "$bindgen" --target nodejs --no-typescript --out-dir "$2" --out-name tegas \
    "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/tegas_wasm.wasm"
fi
rm -rf "$web/src/wasm"
build
emit core
build --features engine
emit engine
node "$web/scripts/gzip-wasm.mjs"
