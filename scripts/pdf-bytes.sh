#!/usr/bin/env bash
# Makes the PDF and HTML of every sample, and one PDF with a signature page,
# then writes their SHA-256 sums. Usage: scripts/pdf-bytes.sh OUTDIR
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:?name a folder}
cargo run --locked --release -p tegas-render --example dump_outputs -- "$out/files"
python3 scripts/hashes.py write "$out/files" "$out/SHA256SUMS"
