#!/bin/sh
# Checks the outputs with LibreOffice, python-docx and openpyxl.
# Needs soffice and uv. Usage: sh crates/tegas-office/tests/interop.sh [keep-dir]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=${1:-$(mktemp -d)}
mkdir -p "$work/out" "$work/pdf" "$work/again" "$work/profile"
(cd "$here/../../.." && TEGAS_OFFICE_OUT="$work/out" cargo test -q -j4 -p tegas-office --test samples)
[ -d "$work/venv" ] || uv venv -q "$work/venv"
VIRTUAL_ENV="$work/venv" uv pip install -q python-docx openpyxl
"$work/venv/bin/python" -I "$here/interop.py" "$work/out"
office() {
  soffice "-env:UserInstallation=file://$work/profile" --headless --convert-to "$1" --outdir "$2" "$3" >/dev/null
}
for file in "$work"/out/*.docx "$work"/out/*.xlsx; do
  name=$(basename "$file")
  office pdf "$work/pdf/${name##*.}" "$file"
  test -s "$work/pdf/${name##*.}/${name%.*}.pdf" || { echo "no PDF for $name"; exit 1; }
  # Saved again by LibreOffice, for the import test.
  office "${name##*.}" "$work/again" "$file"
done
echo "LibreOffice opened every file. Results are in $work"
# A file saved again by another program still shows the same content.
(cd "$here/../../.." && TEGAS_OFFICE_AGAIN="$work/again" TEGAS_OFFICE_OUT="$work/out" cargo test -q -j4 -p tegas-office --test resaved -- --ignored --nocapture)
