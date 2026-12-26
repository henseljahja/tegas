#!/usr/bin/env bash
# The checks that every change must pass.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
python3 -I scripts/check-guides.py target/debug/tegas
python3 -I -m unittest discover -s scripts/tests
python3 conformance/lint.py
python3 conformance/seal/lint.py
wasm=(-p tegas-core -p tegas-theme -p tegas-render -p tegas-seal)
[ -d crates/tegas-wasm ] && wasm+=(-p tegas-wasm)
cargo build --locked --target wasm32-unknown-unknown "${wasm[@]}"
scripts/web.sh
