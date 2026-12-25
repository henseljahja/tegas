#!/usr/bin/env bash
# Compiles the LaTeX export of samples, of a document of hostile text and of a
# document of hard pages with lualatex and xelatex. A missing character fails.
# Needs pdftotext (poppler).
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
    # The compiler only writes this to its log, and the text is gone.
    if grep 'Missing character' "$dir/$name.log" | sort -u | head -n 5 | grep .; then
      echo "$engine: $name lost characters" >&2
      return 1
    fi
    echo "$engine compiled $name"
  done
}

build record conformance/samples/record-sensor-calibration-en.tegas
build contract conformance/samples/contract-pengadaan-id.tegas
build guide conformance/samples/user-guide-invoice-en.tegas --attachments web/src/examples
build hostile crates/tegas-render/tests/latex/hostile.tegas
build tables conformance/samples/uat-warehouse-en.tegas --attachments web/src/examples
build invoice conformance/samples/invoice-kasir-id.tegas --attachments web/src/examples

# No table may run into the next cell or past the page, and the letters must be
# the ones of the source.
build pages crates/tegas-render/tests/latex/pages.tegas
for engine in lualatex xelatex; do
  dir=$out/$engine-pages
  if grep -A2 'Overfull \\hbox' "$dir/pages.log"; then
    echo "$engine: something is wider than its place in pages" >&2
    exit 1
  fi
  text=$(pdftotext -enc UTF-8 "$dir/pages.pdf" - | tr -d '[:space:]')
  for wanted in 𝟙𝟚 𝟘𝟙𝟚𝟛𝟜𝟝𝟞𝟟𝟠𝟡 𝕒𝕓𝕔𝕩𝕪𝕫 𝒶𝒷 'Rp150.000.000' 'Rp5.000'; do
    if ! grep -qF -- "$wanted" <<<"$text"; then
      echo "$engine: \`$wanted\` is not in the PDF of pages" >&2
      exit 1
    fi
  done
done

# What the export cannot show stops it, and says why.
refused() { # text to find in the message, body of the document
  local file=$out/refused.tegas
  printf -- '---\nformat: 1\nprofile: record@1.0\ntitle: A\ndate: 2026-12-24\nowner: B\nstatus: accepted\n---\n\n## Context\n\n%s\n\n## Decision\n\nC.\n\n## Consequences\n\nD.\n' "$2" >"$file"
  "$tegas" check "$file" >/dev/null
  if "$tegas" export latex "$file" -o "$out/refused.tex" --force 2>"$out/refused.log"; then
    echo "the export of \`$2\` must stop" >&2
    exit 1
  fi
  grep -F -- "$1" "$out/refused.log"
}
refused 'U+2713' $'| Result {text} |\n|---|\n| \xe2\x9c\x93 |'
refused 'too wide' $'| A {money} | B {money} | C {money} | D {money} | E {money} | F {money} |\n|---|---|---|---|---|---|\n| IDR 150000000 | IDR 150000000 | IDR 150000000 | IDR 150000000 | IDR 150000000 | IDR 150000000 |'
