#!/usr/bin/env bash
# Builds the `tegas` program for this computer and writes it, with its SHA-256
# sum, to dist/. Usage: scripts/release-build.sh NAME (such as linux-x86_64)
set -euo pipefail
cd "$(dirname "$0")/.."
name=tegas-${1:?name the system}
rustc -vV
cargo build --locked --release -p tegas-cli
target=${CARGO_TARGET_DIR:-target}
exe=""
[ -f "$target/release/tegas.exe" ] && exe=.exe
mkdir -p dist
cp "$target/release/tegas$exe" "dist/$name$exe"
"dist/$name$exe" --version
python3 -c 'import hashlib,pathlib,sys; p=pathlib.Path(sys.argv[1]); pathlib.Path(sys.argv[2]).write_bytes(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n".encode())' "dist/$name$exe" "dist/$name.sha256"
