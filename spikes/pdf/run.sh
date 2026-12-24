#!/bin/sh
# Build every target, run every case, compare bytes. Run from this folder.
# Usage: ./run.sh <output folder>
set -eu
out=${1:?output folder}
mkdir -p "$out/native1" "$out/native2" "$out/native-small" "$out/wasip1" "$out/unknown"
cargo build --release -j4
cargo build --profile small -j4
cargo build --release -j4 --target wasm32-wasip1
cargo build --profile small -j4 --target wasm32-wasip1
cargo build --release -j4 --target wasm32-unknown-unknown --lib
bin=target/release/pdf-spike
$bin list > "$out/cases.txt"
i=0
while read -r c; do
  if $bin "$c" > "$out/native1/$i.pdf" 2> "$out/native1/$i.err"; then
    (cd / && TZ=Asia/Jakarta LANG=id_ID.UTF-8 RAYON_NUM_THREADS=1 "$OLDPWD/$bin" "$c") > "$out/native2/$i.pdf" 2>/dev/null
    target/small/pdf-spike "$c" > "$out/native-small/$i.pdf" 2>/dev/null
    node wasi.mjs target/wasm32-wasip1/release/pdf-spike.wasm "$c" > "$out/wasip1/$i.pdf" 2> "$out/wasip1/$i.err"
  fi
  i=$((i+1))
done < "$out/cases.txt"
node unknown.mjs target/wasm32-unknown-unknown/release/pdf_spike.wasm "$out"
node report.mjs "$out"
