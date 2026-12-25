#!/usr/bin/env bash
# Makes the picture of each style that the editor and the web site show: the
# first page of one sample, from the PDF engine, 240 by 339 pixels with at most
# 32 colours. web/public/styles/SHA256SUMS holds the hash of the PDF each came
# from, and the test `tests/pictures.rs` of tegas-render fails when a style gives
# another PDF. Run it then. It needs pdftoppm (poppler) and magick
# (ImageMagick).
set -euo pipefail
cd "$(dirname "$0")/.."
sample=uat-payment-page-en
out=web/public/styles
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo run --locked -j3 -p tegas-render --example dump_outputs -- "$work/files"
rm -rf "$out"
mkdir -p "$out"
for theme in themes/*@*.json; do
  style=$(basename "$theme")
  style=${style%@*}
  pdf=$style-$sample.pdf
  # The default style has no name in front.
  if [ "$style" = straventa ]; then pdf=$sample.pdf; fi
  pdftoppm -f 1 -l 1 -singlefile -r 96 -png "$work/files/$pdf" "$work/page"
  magick "$work/page.png" -resize '240x339!' -strip -dither None -colors 32 "PNG8:$out/$style.png"
  (cd "$work/files" && shasum -a 256 "$pdf") >>"$out/SHA256SUMS"
done
ls -l "$out"
