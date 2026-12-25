#!/usr/bin/env bash
# Compiles the LaTeX export of three samples and of a document of hostile text
# with lualatex and xelatex.
# Usage: check-latex.sh TEGAS OUTDIR
set -euo pipefail
cd "$(dirname "$0")/.."
tegas=$1
out=$2

build() { # name, document, more arguments
  local name=$1 document=$2
  shift 2
  for engine in lualatex xelatex; do
    local dir=$out/$engine-$name
    mkdir -p "$dir"
    "$tegas" export latex "$document" -o "$dir/$name.tex" --force "$@"
    if ! (cd "$dir" && "$engine" -no-shell-escape -halt-on-error -interaction=nonstopmode "$name.tex" >/dev/null); then
      tail -n 60 "$dir/$name.log"
      echo "$engine cannot compile $name" >&2
      return 1
    fi
    grep 'Missing character' "$dir/$name.log" | sort -u | head -n 5 || true
    echo "$engine compiled $name"
  done
}

build record conformance/samples/record-sensor-calibration-en.tegas
build contract conformance/samples/contract-pengadaan-id.tegas
build guide conformance/samples/user-guide-invoice-en.tegas --attachments web/src/examples
build hostile crates/tegas-render/tests/latex/hostile.tegas
